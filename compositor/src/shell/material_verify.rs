//! BL1869: the material verifier (docs/design/fluid.md section 16 Tooling, Appendix C). Compares the table in the design document with the
//! compositor's runtime table (`material_tokens::MATERIALS`), cell by cell, and names every drift: the material and the column. A material
//! in code that the table lacks, or the other way round, is a drift too.
use super::material_tokens::{Blending, BlurClass, DefaultState, MaterialToken, MATERIALS};

/// The columns of Appendix C after the name.
pub const COLUMNS: [&str; 4] = ["Blur class", "Blending", "Default state", "Cost class"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drift {
    pub material: String,
    /// the column, or "row" when the material is in only one of the two tables
    pub column: String,
    pub table: String,
    pub runtime: String,
}

impl std::fmt::Display for Drift {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} / {}: table says {}, runtime says {}", self.material, self.column, self.table, self.runtime)
    }
}

/// The rows of Appendix C in `text`: name and the four cells.
pub fn parse_appendix_c(text: &str) -> Result<Vec<(String, [String; 4])>, String> {
    let start = text.find("## Appendix C").ok_or("no Appendix C in the document")?;
    let mut rows = Vec::new();
    for line in text[start..].lines().skip(1) {
        if line.starts_with("## ") || line.starts_with("### ") {
            break;
        }
        if !line.starts_with("| `") {
            continue;
        }
        let cells: Vec<String> = line.trim().trim_matches('|').split('|').map(|c| c.trim().trim_matches('`').to_string()).collect();
        if cells.len() != 5 {
            return Err(format!("a row of Appendix C has {} cells, not 5: {line}", cells.len()));
        }
        rows.push((cells[0].clone(), [cells[1].clone(), cells[2].clone(), cells[3].clone(), cells[4].clone()]));
    }
    if rows.is_empty() {
        return Err("Appendix C has no material rows".into());
    }
    Ok(rows)
}

fn cells(t: &MaterialToken) -> [String; 4] {
    let blur = match t.blur_class() {
        BlurClass::None => "None",
        BlurClass::Light => "Light",
        BlurClass::Medium => "Medium",
        BlurClass::Heavy => "Heavy",
    };
    let blending = match t.blending {
        Blending::BehindWindow => "Behind window",
        Blending::WithinWindow => "Within window",
        Blending::NotApplicable => "-", // BL9061: Appendix C writes a hyphen, as material_tokens::all_fourteen_rows_equal_appendix_c reads it
    };
    let state = match t.default_state {
        DefaultState::FollowsActive => "Follows active",
        DefaultState::Active => "Active",
        DefaultState::Inactive => "Inactive",
        DefaultState::NotApplicable => "-", // BL9061: Appendix C writes a hyphen, as material_tokens::all_fourteen_rows_equal_appendix_c reads it
    };
    [blur.into(), blending.into(), state.into(), t.cost_class.to_string()]
}

/// Every difference between the document and `runtime`.
pub fn compare(text: &str, runtime: &[MaterialToken]) -> Result<Vec<Drift>, String> {
    let table = parse_appendix_c(text)?;
    let mut drift = Vec::new();
    for t in runtime {
        match table.iter().find(|(n, _)| n == t.name) {
            None => drift.push(Drift { material: t.name.into(), column: "row".into(), table: "missing".into(), runtime: "present".into() }),
            Some((_, row)) => {
                for (i, rt) in cells(t).into_iter().enumerate() {
                    if row[i] != rt {
                        drift.push(Drift { material: t.name.into(), column: COLUMNS[i].into(), table: row[i].clone(), runtime: rt });
                    }
                }
            }
        }
    }
    for (name, _) in &table {
        if !runtime.iter().any(|t| t.name == name) {
            drift.push(Drift { material: name.clone(), column: "row".into(), table: "present".into(), runtime: "missing".into() });
        }
    }
    Ok(drift)
}

/// The columns of Appendix C.2 after the name, and the token each one is (`material.<name>.<path>`).
pub const GLASS_COLUMNS: [(&str, &[&str]); 8] = [
    ("Blur (px)", &["blur"]),
    ("Saturation", &["saturate"]),
    ("Tint dark", &["tint_alpha", "dark"]),
    ("Tint light", &["tint_alpha", "light"]),
    ("Noise dark", &["noise", "dark"]),
    ("Noise light", &["noise", "light"]),
    ("Edge dark", &["edge_definition", "dark"]),
    ("Edge light", &["edge_definition", "light"]),
];

/// The rows of the glass parameter table (Appendix C.2): material name and the eight cells.
pub fn parse_glass_parameters(text: &str) -> Result<Vec<(String, Vec<String>)>, String> {
    let start = text.find("### C.2").ok_or("no Appendix C.2 (glass parameters) in the document")?;
    let mut rows = Vec::new();
    for line in text[start..].lines().skip(1) {
        if line.starts_with("## ") || line.starts_with("### ") {
            break;
        }
        if !line.starts_with("| `") {
            continue;
        }
        let cells: Vec<String> = line.trim().trim_matches('|').split('|').map(|c| c.trim().trim_matches('`').to_string()).collect();
        if cells.len() != 9 {
            return Err(format!("a row of Appendix C.2 has {} cells, not 9: {line}", cells.len()));
        }
        rows.push((cells[0].clone(), cells[1..].to_vec()));
    }
    if rows.is_empty() {
        return Err("Appendix C.2 has no material rows".into());
    }
    Ok(rows)
}

/// Every difference between the glass parameter table and the design tokens (`tokens`: the parsed design/tokens.json).
pub fn compare_glass_parameters(text: &str, tokens: &serde_json::Value) -> Result<Vec<Drift>, String> {
    let mut drift = Vec::new();
    for (name, cells) in parse_glass_parameters(text)? {
        let material = &tokens["material"][name.as_str()];
        if material.is_null() {
            drift.push(Drift { material: name, column: "row".into(), table: "present".into(), runtime: "missing from the tokens".into() });
            continue;
        }
        for ((column, path), cell) in GLASS_COLUMNS.iter().zip(&cells) {
            let mut v = material;
            for k in *path {
                v = &v[*k];
            }
            // BL4201: blur and saturation are {dark, light}; the documents' tables (depth-text-glass) are the light look, the dark one is in glass-dark-transmission.md
        let token = v.as_f64().or_else(|| v["light"].as_f64());
            let same = match (cell.as_str(), token) {
                ("\u{2014}", None) => true,
                (c, Some(t)) => c.parse::<f64>().is_ok_and(|c| (c - t).abs() < 1e-9),
                _ => false,
            };
            if !same {
                drift.push(Drift { material: name.clone(), column: (*column).into(), table: cell.clone(), runtime: token.map_or("\u{2014}".into(), |t| t.to_string()) });
            }
        }
    }
    Ok(drift)
}

/// The materials of docs/design/depth-text-glass.md section 4.1, in the table's row order, by their `design/tokens.json` name.
pub const SPEC_41_ORDER: [&str; 7] = ["chrome", "popover", "launcher", "hud", "notification", "bar", "switcher"];
/// The materials of section 3.1, in its row order.
pub const SPEC_31_ORDER: [&str; 7] = ["popover", "chrome", "launcher", "hud", "notification", "bar", "switcher"];

fn table_rows(md: &str, heading: &str, cells: usize) -> Result<Vec<Vec<String>>, String> {
    let start = md.find(heading).ok_or(format!("no {heading} in the spec"))?;
    let mut rows = Vec::new();
    for line in md[start..].lines().skip(1) {
        if line.starts_with("#") {
            break;
        }
        if !line.starts_with('|') || line.starts_with("|---") || line.starts_with("| Material") {
            continue;
        }
        let c: Vec<String> = line.trim().trim_matches('|').split('|').map(|c| c.trim().to_string()).collect();
        if c.len() != cells {
            return Err(format!("a row of {heading} has {} cells, not {cells}: {line}", c.len()));
        }
        rows.push(c);
    }
    Ok(rows)
}

/// Every difference between the section 4.1 and 3.1 tables of depth-text-glass.md (`md`) and the design tokens: material and field named.
pub fn compare_spec(md: &str, rev: &str, tokens: &serde_json::Value) -> Result<Vec<Drift>, String> {
    let mut drift = Vec::new();
    let mut check = |material: &str, field: &str, cell: &str, path: &[&str]| {
        let mut v = &tokens["material"][material];
        for k in path {
            v = &v[*k];
        }
        // BL4201: blur and saturation are {dark, light} pairs; this table's single column is the light look (the dark one is in glass-dark-transmission.md)
        let token = v.as_f64().or_else(|| v["light"].as_f64());
        let same = match (cell, token) {
            ("\u{2014}", None) | ("none", None) => true,
            (c, Some(t)) => c.parse::<f64>().is_ok_and(|c| (c - t).abs() < 1e-9),
            _ => false,
        };
        if !same {
            drift.push(Drift { material: material.into(), column: field.into(), table: cell.into(), runtime: token.map_or("none".into(), |t| t.to_string()) });
        }
    };
    // the revision (depth-text-glass-rev1.md): blur, saturation and tint in section 2.1, the luminance noise in section 1.1
    let r21 = table_rows(rev, "### 2.1", 6)?;
    if r21.len() != SPEC_41_ORDER.len() {
        return Err(format!("revision section 2.1 has {} material rows, expected {}", r21.len(), SPEC_41_ORDER.len()));
    }
    for (name, c) in SPEC_41_ORDER.iter().zip(&r21) {
        check(name, "Blur (px)", &c[1], &["blur"]);
        check(name, "Saturation", &c[2], &["saturate"]);
        check(name, "Tint dark", &c[3], &["tint_alpha", "dark"]);
        check(name, "Tint light", &c[4], &["tint_alpha", "light"]);
    }
    let r11 = table_rows(rev, "### 1.1", 5)?;
    if r11.len() != SPEC_41_ORDER.len() {
        return Err(format!("revision section 1.1 has {} material rows, expected {}", r11.len(), SPEC_41_ORDER.len()));
    }
    for (name, c) in SPEC_41_ORDER.iter().zip(&r11) {
        check(name, "Noise dark", &c[1], &["noise", "dark"]);
        check(name, "Noise light", &c[2], &["noise", "light"]);
    }
    // the edges: depth-text-glass.md section 3.1, the switcher's lowered to 0.10 / 0.14 by the revision's section 4.2
    let r31 = table_rows(md, "### 3.1", 6)?;
    if r31.len() != SPEC_31_ORDER.len() {
        return Err(format!("section 3.1 has {} material rows, expected {}", r31.len(), SPEC_31_ORDER.len()));
    }
    for (name, c) in SPEC_31_ORDER.iter().zip(&r31) {
        let (d, l) = if *name == "switcher" { ("0.10", "0.14") } else { (c[2].as_str(), c[3].as_str()) };
        check(name, "Edge dark", d, &["edge_definition", "dark"]);
        check(name, "Edge light", l, &["edge_definition", "light"]);
    }
    Ok(drift)
}

/// The document against the compositor's own tables: the material classes (Appendix C) and the glass parameters (Appendix C.2) against
/// the design tokens the compositor reads.
pub fn verify(text: &str) -> Result<Vec<Drift>, String> {
    let mut drift = compare(text, &MATERIALS)?;
    drift.extend(compare_glass_parameters(text, sankasi_ui::theme::tokens())?);
    Ok(drift)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> String {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/design/fluid.md")).unwrap()
    }

    #[test]
    fn bl1869_the_document_and_the_runtime_table_agree() {
        assert_eq!(verify(&doc()).unwrap(), vec![]);
    }

    #[test]
    fn bl1869_an_altered_cell_names_the_material_and_the_column() {
        let altered = doc().replacen("| `popover` | Light |", "| `popover` | Heavy |", 1);
        let d = verify(&altered).unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].material.as_str(), d[0].column.as_str()), ("popover", "Blur class"));
    }

    #[test]
    fn glass_parameters_in_the_document_match_the_tokens_and_an_altered_cell_names_material_and_column() {
        assert_eq!(compare_glass_parameters(&doc(), sankasi_ui::theme::tokens()).unwrap(), vec![]);
        // BL9061: the popover row now carries the tokens' values (light blur 48, saturation 1.6, dark tint 0.30 per BL9059)
        let altered = doc().replacen("| `popover` | 48 | 1.8 | 0.25 |", "| `popover` | 48 | 1.8 | 0.85 |", 1); // BL9151 values
        let d = compare_glass_parameters(&altered, sankasi_ui::theme::tokens()).unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].material.as_str(), d[0].column.as_str()), ("popover", "Tint dark"));
    }

    fn rev() -> String {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/design/depth-text-glass-rev1.md")).unwrap()
    }

    fn spec() -> String {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/design/depth-text-glass.md")).unwrap()
    }

    /// BL2255: the one data file (design/tokens.json) holds every value of the spec's sections 4.1 and 3.1, for both themes.
    #[test]
    fn bl2255_the_tokens_equal_the_spec_tables_and_a_mutated_value_fails_naming_material_and_field() {
        let tokens = sankasi_ui::theme::tokens();
        assert_eq!(compare_spec(&spec(), &rev(), tokens).unwrap(), vec![]);
        let mut mutated = tokens.clone();
        mutated["material"]["popover"]["noise"]["dark"] = serde_json::json!(0.05);
        mutated["material"]["switcher"]["edge_definition"]["light"] = serde_json::json!(0.2);
        let d = compare_spec(&spec(), &rev(), &mutated).unwrap();
        let named: Vec<(&str, &str)> = d.iter().map(|d| (d.material.as_str(), d.column.as_str())).collect();
        assert_eq!(named, vec![("popover", "Noise dark"), ("switcher", "Edge light")]);
        // and a changed spec cell fails too
        let altered = rev().replacen("| `material.hud` (OSD) | 24 | 0.8 | 0.78 |", "| `material.hud` (OSD) | 24 | 0.8 | 0.90 |", 1);
        let d = compare_spec(&spec(), &altered, tokens).unwrap();
        assert_eq!((d[0].material.as_str(), d[0].column.as_str()), ("hud", "Tint dark"));
    }

    /// Every cell of depth-text-glass.md section 4.5 (both looks) against the tokens, and every token glass material present in it.
    fn compare_current(md: &str, tokens: &serde_json::Value) -> Result<Vec<Drift>, String> {
        let rows = table_rows(md, "### 4.5", 7)?;
        let mut drift = Vec::new();
        let mut seen = Vec::new();
        for c in &rows {
            let m = c[0].trim_matches('`').to_string();
            let t = &tokens["material"][m.as_str()];
            let get = |f: &str, look: &str| t[f].as_f64().or_else(|| t[f][look].as_f64());
            for (i, (f, look, col)) in [("blur", "dark", "Blur dark"), ("blur", "light", "Blur light"), ("saturate", "dark", "Saturation dark"),
                ("saturate", "light", "Saturation light"), ("tint_alpha", "dark", "Tint dark"), ("tint_alpha", "light", "Tint light")].iter().enumerate() {
                let tv = get(f, look);
                if !matches!((c[i + 1].parse::<f64>(), tv), (Ok(a), Some(b)) if (a - b).abs() < 1e-9) {
                    drift.push(Drift { material: m.clone(), column: col.to_string(), table: c[i + 1].clone(), runtime: tv.map_or("none".into(), |v| v.to_string()) });
                }
            }
            seen.push(m);
        }
        for (name, v) in tokens["material"].as_object().unwrap() {
            if v["tint_alpha"].is_object() && !v["blur"].is_null() && !seen.contains(name) {
                drift.push(Drift { material: name.clone(), column: "row".into(), table: "none".into(), runtime: "token".into() });
            }
        }
        Ok(drift)
    }

    /// BL9061: depth-text-glass.md section 4.5 is the tokens, both looks (BL9003, BL9024, BL9019, BL9059 values); a changed token or cell
    /// fails naming the material and the column, and a new glass material must be added to the table.
    #[test]
    fn bl9061_section_4_5_equals_the_tokens_in_both_looks() {
        let tokens = sankasi_ui::theme::tokens();
        assert_eq!(compare_current(&spec(), tokens).unwrap(), vec![]);
        let mut mutated = tokens.clone();
        mutated["material"]["popover"]["tint_alpha"]["dark"] = serde_json::json!(0.4);
        let d = compare_current(&spec(), &mutated).unwrap();
        assert_eq!(d.iter().map(|d| (d.material.as_str(), d.column.as_str())).collect::<Vec<_>>(), vec![("popover", "Tint dark")]);
        mutated["material"]["newglass"] = serde_json::json!({"blur": 40, "saturate": 1.5, "tint_alpha": {"dark": 0.3, "light": 0.3}});
        let d = compare_current(&spec(), &mutated).unwrap();
        assert!(d.iter().any(|d| d.material == "newglass" && d.column == "row"), "{d:?}");
    }

    #[test]
    fn bl1869_a_material_in_code_but_not_in_the_table_is_a_drift() {
        let mut runtime = MATERIALS.to_vec();
        runtime.push(super::super::material_tokens::m("newGlass", BlurClass::Light, Blending::BehindWindow, DefaultState::Active, 2));
        let d = compare(&doc(), &runtime).unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].material.as_str(), d[0].column.as_str()), ("newGlass", "row"));
        // and the table's row the code lacks
        let d = compare(&doc(), &MATERIALS[..13]).unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].material, "under");
    }

    // ---- BL2256: deprecated values lint (depth-text-glass.md Appendix B) ----

    /// One deprecated-value finding: the file, line number, and which rule matched.
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct DeprecatedHit {
        file: String,
        line: usize,
        rule: &'static str,
        snippet: String,
    }

    impl std::fmt::Display for DeprecatedHit {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "{}:{} [{}]: {}", self.file, self.line, self.rule, self.snippet.trim())
        }
    }

    /// Scan `text` for deprecated material values per depth-text-glass.md Appendix B.
    /// Returns every match as a `DeprecatedHit`. Lines inside comments (`//`, `///`, `//!`)
    /// and string literals containing the spec document path are skipped — those are
    /// references to the old values, not uses of them.
    fn scan_deprecated(text: &str, filename: &str) -> Vec<DeprecatedHit> {
        let mut hits = Vec::new();
        for (i, line) in text.lines().enumerate() {
            let trimmed = line.trim();
            // Skip comment-only lines (references to old values in docs/comments).
            if trimmed.starts_with("//") || trimmed.starts_with("///") || trimmed.starts_with("//!") {
                continue;
            }
            // Skip lines referencing the spec document itself.
            if trimmed.contains("depth-text-glass") || trimmed.contains("Appendix B") {
                continue;
            }
            // Skip JSON $comment lines (documentation, not material definitions).
            if trimmed.starts_with("\"$comment\"") {
                continue;
            }
            // Skip lines that are part of this lint's own source (rule names, fixture strings).
            if filename.ends_with("material_verify.rs") && (trimmed.contains("rule:") || trimmed.contains("must fail") || trimmed.contains("fixture")) {
                continue;
            }
            // Skip test files that reference old values for comparison (e.g., bl2243_spec_tests).
            if filename.contains("_spec_tests") || filename.contains("_verify") {
                continue;
            }

            // Rule 1: chrome tint 0.88 dark / 0.90 light
            // Match patterns like `tint_alpha.*0.88`, `0.88.*tint`, `TINT_ALPHA.*=.*0.88`
            if (trimmed.contains("0.88") || trimmed.contains("0.90"))
                && (trimmed.contains("tint") || trimmed.contains("chrome") || trimmed.contains("TINT_ALPHA"))
                && !trimmed.contains("0.72") && !trimmed.contains("0.78")
            {
                // Exclude lines that are comparing against old values (e.g., `assert!(x < 0.88)`)
                // or documenting the change (e.g., `from 0.88 to 0.72`).
                if !trimmed.contains("< 0.88") && !trimmed.contains("< 0.90")
                    && !trimmed.contains("from 0.88") && !trimmed.contains("from 0.90")
                    && !trimmed.contains("old 0.88") && !trimmed.contains("old 0.90")
                    && !trimmed.contains("was 0.88") && !trimmed.contains("was 0.90")
                {
                    hits.push(DeprecatedHit {
                        file: filename.to_string(),
                        line: i + 1,
                        rule: "chrome-tint-0.88/0.90",
                        snippet: line.to_string(),
                    });
                }
            }

            // Rule 2: hud tint 0.92 dark / 0.94 light
            if (trimmed.contains("0.92") || trimmed.contains("0.94"))
                && (trimmed.contains("tint") || trimmed.contains("hud") || trimmed.contains("osd") || trimmed.contains("OSD"))
                && !trimmed.contains("0.78") && !trimmed.contains("0.82")
            {
                if !trimmed.contains("< 0.92") && !trimmed.contains("< 0.94")
                    && !trimmed.contains("from 0.92") && !trimmed.contains("from 0.94")
                    && !trimmed.contains("old 0.92") && !trimmed.contains("old 0.94")
                {
                    hits.push(DeprecatedHit {
                        file: filename.to_string(),
                        line: i + 1,
                        rule: "hud-tint-0.92/0.94",
                        snippet: line.to_string(),
                    });
                }
            }

            // Rule 3: popover saturation 0.7
            if trimmed.contains("0.7")
                && (trimmed.contains("saturation") || trimmed.contains("saturate") || trimmed.contains("popover"))
                && !trimmed.contains("0.9")
            {
                // Exclude 0.70, 0.72, 0.78 etc. — only exact 0.7 or 0.70 as saturation value.
                let has_sat_07 = trimmed.contains("saturation\")") && trimmed.contains(": 0.7")
                    || trimmed.contains("saturate") && trimmed.contains("0.7")
                    || trimmed.contains("saturation.*0.7");
                // More precise: look for saturation field assignment with value 0.7
                let is_sat_assignment = (trimmed.contains("\"saturation\"") || trimmed.contains("\"saturate\""))
                    && (trimmed.ends_with("0.7") || trimmed.ends_with("0.7,") || trimmed.contains(": 0.7 ") || trimmed.contains(": 0.7,"));
                if has_sat_07 || is_sat_assignment {
                    hits.push(DeprecatedHit {
                        file: filename.to_string(),
                        line: i + 1,
                        rule: "popover-saturation-0.7",
                        snippet: line.to_string(),
                    });
                }
            }

            // Rule 4: accent used as small text colour (≤13px)
            // This catches patterns like `accent` in text-colour contexts with small sizes.
            // Exclude: accent_fg/accent2 token names, palette const definitions, near() comparisons.
            if trimmed.contains("accent")
                && (trimmed.contains("text") || trimmed.contains("font") || trimmed.contains("label") || trimmed.contains("fg"))
                && (trimmed.contains("13") || trimmed.contains("12") || trimmed.contains("11") || trimmed.contains("10"))
                && !trimmed.contains("text_link") && !trimmed.contains("on_glass")
                && !trimmed.contains("accent_fg") && !trimmed.contains("accent2")
                && !trimmed.contains("const PAL") && !trimmed.contains("near(")
            {
                hits.push(DeprecatedHit {
                    file: filename.to_string(),
                    line: i + 1,
                    rule: "accent-small-text",
                    snippet: line.to_string(),
                });
            }
        }
        hits
    }

    /// Recursively collect `.rs` and `.json` files under `dir`, skipping `target/` and fixtures.
    fn collect_source_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(_) => return,
        };
        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            if path.is_dir() {
                let fname = entry.file_name();
                let name = fname.to_string_lossy();
                if name == "target" || name == ".git" {
                    continue;
                }
                collect_source_files(&path, out);
            } else if path.is_file() {
                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
                if ext == "rs" || ext == "json" {
                    let rel = path.to_string_lossy();
                    if !rel.contains("fixture") && !rel.contains("bl2256") {
                        out.push(path);
                    }
                }
            }
        }
    }

    /// Scan a directory tree for `.rs` and `.json` files, running the deprecated-value
    /// scanner on each. Skips test fixtures and target directories.
    fn scan_directory(root: &std::path::Path) -> Vec<DeprecatedHit> {
        let mut hits = Vec::new();
        if !root.exists() {
            return hits;
        }
        let mut files = Vec::new();
        collect_source_files(root, &mut files);
        for path in files {
            let rel = path.strip_prefix(root).unwrap_or(&path);
            let rel_str = rel.to_string_lossy().to_string();
            if let Ok(text) = std::fs::read_to_string(&path) {
                hits.extend(scan_deprecated(&text, &rel_str));
            }
        }
        hits
    }

    #[test]
    fn bl2256_fixture_with_chrome_tint_0_88_fails() {
        let fixture = r#"
pub const TINT_ALPHA: f32 = 0.88;
let chrome_tint = 0.90;
"#;
        let hits = scan_deprecated(fixture, "fixture.rs");
        assert!(
            hits.iter().any(|h| h.rule == "chrome-tint-0.88/0.90"),
            "BL2256: fixture with chrome tint 0.88/0.90 must fail: {:?}",
            hits
        );
    }

    #[test]
    fn bl2256_fixture_with_hud_tint_0_92_fails() {
        let fixture = r#"
let hud_tint_alpha = 0.92;
let osd_tint = 0.94;
"#;
        let hits = scan_deprecated(fixture, "fixture.rs");
        assert!(
            hits.iter().any(|h| h.rule == "hud-tint-0.92/0.94"),
            "BL2256: fixture with hud tint 0.92/0.94 must fail: {:?}",
            hits
        );
    }

    #[test]
    fn bl2256_fixture_with_popover_saturation_0_7_fails() {
        let fixture = r#"
"saturate": 0.7,
"#;
        let hits = scan_deprecated(fixture, "fixture.json");
        assert!(
            hits.iter().any(|h| h.rule == "popover-saturation-0.7"),
            "BL2256: fixture with popover saturation 0.7 must fail: {:?}",
            hits
        );
    }

    #[test]
    fn bl2256_fixture_with_accent_small_text_fails() {
        let fixture = r#"
let text_colour = theme.accent; // 12px label
"#;
        let hits = scan_deprecated(fixture, "fixture.rs");
        assert!(
            hits.iter().any(|h| h.rule == "accent-small-text"),
            "BL2256: fixture with accent as small text colour must fail: {:?}",
            hits
        );
    }

    #[test]
    fn bl2256_comment_references_to_old_values_do_not_fail() {
        let fixture = r#"
// The old tint was 0.88 dark / 0.90 light, now replaced by 0.72 / 0.78.
/// BL1316: changed from 0.92 to 0.78 for hud tint alpha.
//! See depth-text-glass.md Appendix B for deprecated values including 0.88.
let current_tint = 0.72;
"#;
        let hits = scan_deprecated(fixture, "fixture.rs");
        assert!(
            hits.is_empty(),
            "BL2256: comment references to old values must not trigger the lint: {:?}",
            hits
        );
    }

    #[test]
    fn bl2256_repository_has_no_deprecated_material_values() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut all_hits = Vec::new();
        // Scan compositor src
        all_hits.extend(scan_directory(&root.join("src")));
        // Scan shell/top-bar-native src
        let shell_root = root.join("../shell/top-bar-native/src");
        all_hits.extend(scan_directory(&shell_root));
        // Scan sankasi-ui crate
        let ui_root = root.join("../../crates/sankasi-ui/src");
        all_hits.extend(scan_directory(&ui_root));
        // Scan design tokens
        let tokens_path = root.join("../design/tokens.json");
        if let Ok(text) = std::fs::read_to_string(&tokens_path) {
            all_hits.extend(scan_deprecated(&text, "design/tokens.json"));
        }

        assert!(
            all_hits.is_empty(),
            "BL2256: repository contains deprecated material values:\n{}",
            all_hits.iter().map(|h| format!("  {h}")).collect::<Vec<_>>().join("\n")
        );
    }

    /// BL5587 (design/design-glass-decisions): structural proof that the design
    /// glass decisions note exists in design/reviews/ and covers all six
    /// discrepancies from BL5581 triage. Tests and spec docs must cite this
    /// note when asserting values it governs.
    #[test]
    fn bl5587_astra_glass_decisions_note_exists_and_covers_all_discrepancies() {
        let note = include_str!("../../../design/reviews/bl5587-design-glass-decisions.md");
        // All six discrepancies from BL5581 triage must be addressed.
        assert!(note.contains("depth-text-glass-rev1.md"),
            "BL5587 §1: note must address depth-text-glass-rev1.md vs tokens discrepancy");
        assert!(note.contains("popover transmission") || note.contains("2/255") || note.contains("bl1220"),
            "BL5587 §2: note must address popover transmission measurement discrepancy");
        assert!(note.contains("elevation") && (note.contains("bl4257") || note.contains("bl679")),
            "BL5587 §3: note must address elevation levels for bl4257/bl679");
        assert!(note.contains("bar tint") || note.contains("[20,23,29]") || note.contains("bl1339"),
            "BL5587 §4: note must address bar tint over black vs bl1339 tint+lift");
        assert!(note.contains("bl4724") && note.contains("0.55"),
            "BL5587 §5: note must address bl4724 38% vs 0.55 token discrepancy");
        assert!(note.contains("bl3562") && note.contains("force_frost"),
            "BL5587 §6: note must address bl3562 opaque assumption vs BL5151 force_frost");
        // Citation format must be documented so tests can reference it.
        assert!(note.contains("BL5587:") || note.contains("bl5587-design-glass-decisions"),
            "BL5587: note must document its own citation format for test references");
    }
}
