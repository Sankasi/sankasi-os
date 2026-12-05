//! BL3498: Terminal profile import and export. A profile file is one JSON object that conforms to
//! `sankasi-terminal-profile.schema.json`; it is checked against that schema before anything is applied, and a file that
//! fails changes nothing. Import replaces a profile of the same name and adds any other (16 profiles at most).
use crate::config::{ProfileStore, TerminalProfile, MAX_PROFILES};
use serde_json::Value;

/// The schema, shipped next to the app and compiled in so the validator and the file cannot drift apart.
pub const SCHEMA: &str = include_str!("../sankasi-terminal-profile.schema.json");

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Imported {
    Added(String),
    Replaced(String),
}

impl Imported {
    pub fn name(&self) -> &str {
        match self {
            Self::Added(n) | Self::Replaced(n) => n,
        }
    }
}

fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
    }
}

fn resolve<'a>(root: &'a Value, schema: &'a Value) -> &'a Value {
    match schema.get("$ref").and_then(|r| r.as_str()).and_then(|r| r.strip_prefix('#')) {
        Some(ptr) => root.pointer(ptr).unwrap_or(schema),
        None => schema,
    }
}

/// Check `value` against `schema` (the JSON Schema subset the profile schema uses); push one message per problem.
fn check(root: &Value, schema: &Value, value: &Value, at: &str, errs: &mut Vec<String>) {
    let schema = resolve(root, schema);
    let label = if at.is_empty() { "profile".to_string() } else { at.to_string() };
    if let Some(t) = schema.get("type").and_then(|t| t.as_str()) {
        let ok = match t {
            "object" => value.is_object(),
            "array" => value.is_array(),
            "string" => value.is_string(),
            "number" => value.is_number(),
            "integer" => value.is_i64() || value.is_u64() || value.as_f64().is_some_and(|f| f.fract() == 0.0),
            "boolean" => value.is_boolean(),
            _ => true,
        };
        if !ok {
            let want = match t {
                "object" => "an object",
                "array" => "a list",
                "string" => "text",
                "number" => "a number",
                "integer" => "a whole number",
                _ => t,
            };
            errs.push(format!("{label} must be {want}, not {}", type_name(value)));
            return;
        }
    }
    if let Some(options) = schema.get("enum").and_then(|e| e.as_array()) {
        if !options.contains(value) {
            let list: Vec<String> = options.iter().filter_map(|o| o.as_str().map(str::to_string)).collect();
            errs.push(format!("{label} must be one of: {}", list.join(", ")));
        }
    }
    if let (Some(n), Some(min)) = (value.as_f64(), schema.get("minimum").and_then(|m| m.as_f64())) {
        if n < min {
            errs.push(format!("{label} must be at least {min}"));
        }
    }
    if let (Some(n), Some(max)) = (value.as_f64(), schema.get("maximum").and_then(|m| m.as_f64())) {
        if n > max {
            errs.push(format!("{label} must be at most {max}"));
        }
    }
    if let Some(s) = value.as_str() {
        let len = s.chars().count() as u64;
        if schema.get("minLength").and_then(|m| m.as_u64()).is_some_and(|m| len < m) {
            errs.push(format!("{label} must not be empty"));
        }
        if let Some(m) = schema.get("maxLength").and_then(|m| m.as_u64()) {
            if len > m {
                errs.push(format!("{label} must be at most {m} characters"));
            }
        }
    }
    if let Some(items) = value.as_array() {
        let n = items.len() as u64;
        if let Some(m) = schema.get("minItems").and_then(|m| m.as_u64()) {
            if n < m {
                errs.push(format!("{label} must have {m} entries"));
            }
        }
        if let Some(m) = schema.get("maxItems").and_then(|m| m.as_u64()) {
            if n > m {
                errs.push(format!("{label} must have {m} entries"));
            }
        }
        if let Some(item_schema) = schema.get("items") {
            for (i, it) in items.iter().enumerate() {
                check(root, item_schema, it, &format!("{at}[{i}]"), errs);
            }
        }
    }
    if let Some(obj) = value.as_object() {
        if let Some(req) = schema.get("required").and_then(|r| r.as_array()) {
            for k in req.iter().filter_map(|k| k.as_str()) {
                if !obj.contains_key(k) {
                    errs.push(format!("{k} is missing"));
                }
            }
        }
        let props = schema.get("properties").and_then(|p| p.as_object());
        for (k, v) in obj {
            let sub = if at.is_empty() { k.clone() } else { format!("{at}.{k}") };
            match props.and_then(|p| p.get(k)) {
                Some(s) => check(root, s, v, &sub, errs),
                None if schema.get("additionalProperties") == Some(&Value::Bool(false)) => {
                    errs.push(format!("{sub} is not a profile setting"));
                }
                None => {}
            }
        }
    }
}

/// Validate profile JSON text against the schema. Err holds the first problem, worded for the inline error line.
pub fn validate(text: &str) -> Result<Value, String> {
    let value: Value = serde_json::from_str(text).map_err(|_| "Not a valid JSON file".to_string())?;
    let schema: Value = serde_json::from_str(SCHEMA).expect("the bundled schema is valid JSON");
    let mut errs = Vec::new();
    check(&schema, &schema, &value, "", &mut errs);
    match errs.into_iter().next() {
        Some(first) => Err(format!("Not a valid profile: {first}")),
        None => Ok(value),
    }
}

/// Parse validated text into a profile.
pub fn parse_profile(text: &str) -> Result<TerminalProfile, String> {
    let value = validate(text)?;
    TerminalProfile::from_json(&value.to_string()).ok_or_else(|| "Not a valid profile".to_string())
}

/// Apply profile text to `store`: replace the profile of the same name, otherwise add it. Nothing changes on Err.
pub fn import_text(store: &mut ProfileStore, text: &str) -> Result<Imported, String> {
    let profile = parse_profile(text)?;
    let name = profile.name.clone();
    if let Some(slot) = store.profiles.iter_mut().find(|p| p.name == name) {
        *slot = profile;
        return Ok(Imported::Replaced(name));
    }
    if store.profiles.len() >= MAX_PROFILES {
        return Err(format!("Profile limit reached ({MAX_PROFILES}); remove one first"));
    }
    store.profiles.push(profile);
    Ok(Imported::Added(name))
}

/// Read `path`, import it into the saved store and save; the saved store is untouched when anything fails.
pub fn import_file(path: &str) -> Result<Imported, String> {
    let path = path.trim();
    if path.is_empty() {
        return Err("Enter the path of a profile file".into());
    }
    let text = std::fs::read_to_string(path).map_err(|_| format!("Cannot read {path}"))?;
    let mut store = ProfileStore::load();
    let done = import_text(&mut store, &text)?;
    store.save().map_err(|_| "Cannot save the profile list".to_string())?;
    Ok(done)
}

/// The profile as the pretty-printed JSON an export writes.
pub fn export_text(profile: &TerminalProfile) -> String {
    let v: Value = serde_json::from_str(&profile.to_json()).unwrap_or(Value::Null);
    let mut s = serde_json::to_string_pretty(&v).unwrap_or_default();
    s.push('\n');
    s
}

/// Write the saved profile `name` to `path`.
pub fn export_file(name: &str, path: &str) -> Result<(), String> {
    let path = path.trim();
    if path.is_empty() {
        return Err("Enter the path to write the profile to".into());
    }
    let store = ProfileStore::load();
    let profile = store.profiles.iter().find(|p| p.name == name).ok_or_else(|| "No profile is selected".to_string())?;
    std::fs::write(path, export_text(profile)).map_err(|_| format!("Cannot write {path}"))
}
