//! BL1306: authored UI copy audit, parsed as Rust instead of truncated at tests.
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};
use syn::visit::{self, Visit};

fn test_only(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().is_ident("test")
            || matches!(&a.meta,
        syn::Meta::List(m) if m.path.is_ident("cfg") && m.tokens.to_string() == "test")
    })
}
fn attrs(item: &syn::Item) -> &[syn::Attribute] {
    use syn::Item::*;
    match item {
        Const(i) => &i.attrs,
        Enum(i) => &i.attrs,
        ExternCrate(i) => &i.attrs,
        Fn(i) => &i.attrs,
        ForeignMod(i) => &i.attrs,
        Impl(i) => &i.attrs,
        Macro(i) => &i.attrs,
        Mod(i) => &i.attrs,
        Static(i) => &i.attrs,
        Struct(i) => &i.attrs,
        Trait(i) => &i.attrs,
        TraitAlias(i) => &i.attrs,
        Type(i) => &i.attrs,
        Union(i) => &i.attrs,
        Use(i) => &i.attrs,
        _ => &[],
    }
}
#[derive(Default)]
struct Audit {
    seen: HashSet<PathBuf>,
    file: PathBuf,
    module_dir: PathBuf,
    bad: Vec<String>,
    strings: usize,
}
impl Audit {
    fn check(&mut self, value: &str) {
        self.strings += 1;
        if !value.to_ascii_lowercase().contains("linux") {
            return;
        }
        // Exact machine syntax, never translated or painted as product copy.
        let machine = match self.file.to_string_lossy().replace('\\',"/").as_str() {
            p if p.ends_with("apps/installer/src/install.rs") => matches!(value,
                "firmware-linux-free" | "firmware-linux-nonfree" |
                "sed -i '/^GRUB_CMDLINE_LINUX_DEFAULT=/d' /etc/default/grub && echo 'GRUB_CMDLINE_LINUX_DEFAULT=\"{}\"' >> /etc/default/grub")
// BL3586: recovery GRUB script uses LINUX as a shell variable and `linux` as a GRUB command.
                || value.contains("LINUX=") || value.contains("linux $LINUX"),
            p if p.ends_with("apps/installer/src/state.rs") => matches!(value,"gnu/linux"|"linux"), // display-name matching patterns
            p if p.ends_with("apps/camera/src/backend.rs") => value.contains("/sys/class/video4linux"), // BL3586: kernel sysfs path
            p if p.ends_with("apps/camera/src/v4l2.rs") => value.contains("/sys/class/video4linux"), // BL3586: kernel sysfs path
            p if p.ends_with("crates/sankasi-crash-dialog/src/lib.rs") => value == "Linux", // BL3586: uname kernel name check, not UI copy
            p if p.ends_with("compositor/src/wayland_socket.rs") => value == "zwp_linux_dmabuf_v1",
            // BL3586: /sys/class/video4linux is a kernel sysfs path, not UI copy.
            p if p.ends_with("apps/camera/src/backend.rs") => value.contains("/sys/class/video4linux/"),
            p if p.ends_with("apps/camera/src/v4l2.rs") => value.contains("/sys/class/video4linux/"),
            // BL3586: crash-dialog matches "Linux" in uname/backtrace output to extract system info.
            p if p.ends_with("crates/sankasi-crash-dialog/src/lib.rs") => value == "Linux",
            _=>false,
        };
        if !machine {
            self.bad.push(format!("{}: {value:?}", self.file.display()));
        }
    }
    fn file(&mut self, file: &Path, module_dir: PathBuf) {
        if !self.seen.insert(file.to_path_buf()) {
            return;
        }
        let tree = syn::parse_file(&fs::read_to_string(file).unwrap())
            .unwrap_or_else(|e| panic!("parse {}: {e}", file.display()));
        let saved = (self.file.clone(), self.module_dir.clone());
        self.file = file.to_path_buf();
        self.module_dir = module_dir;
        self.visit_file(&tree);
        (self.file, self.module_dir) = saved;
    }
    fn tokens(&mut self, ts: proc_macro2::TokenStream) {
        for t in ts {
            match t {
                proc_macro2::TokenTree::Group(g) => self.tokens(g.stream()),
                proc_macro2::TokenTree::Literal(l) => {
                    if let Ok(s) = syn::parse_str::<syn::LitStr>(&l.to_string()) {
                        self.check(&s.value());
                    }
                }
                _ => {}
            }
        }
    }
}
impl<'a> Visit<'a> for Audit {
    fn visit_attribute(&mut self, a: &'a syn::Attribute) {
        // Documentation/cfg/path metadata is not copy. Display attributes such
        // as thiserror's #[error("...")] are, and contain opaque token trees.
        if ["cfg", "cfg_attr", "derive", "doc", "path"]
            .iter()
            .any(|n| a.path().is_ident(n))
        {
            return;
        }
        match &a.meta {
            syn::Meta::List(m) => self.tokens(m.tokens.clone()),
            syn::Meta::NameValue(v) => self.visit_expr(&v.value),
            syn::Meta::Path(_) => {}
        }
    }
    fn visit_item(&mut self, item: &'a syn::Item) {
        if !test_only(attrs(item)) {
            visit::visit_item(self, item);
        }
    }
    fn visit_impl_item_fn(&mut self, f: &'a syn::ImplItemFn) {
        if !test_only(&f.attrs) {
            visit::visit_impl_item_fn(self, f);
        }
    }
    fn visit_item_mod(&mut self, m: &'a syn::ItemMod) {
        if test_only(&m.attrs) {
            return;
        }
        let dir = self.module_dir.join(m.ident.to_string());
        if let Some((_, items)) = &m.content {
            let saved = std::mem::replace(&mut self.module_dir, dir);
            for item in items {
                self.visit_item(item);
            }
            self.module_dir = saved;
        } else {
            let explicit = m.attrs.iter().find_map(|a| {
                if !a.path().is_ident("path") {
                    return None;
                }
                match &a.meta {
                    syn::Meta::NameValue(v) => match &v.value {
                        syn::Expr::Lit(l) => match &l.lit {
                            syn::Lit::Str(s) => Some(s.value()),
                            _ => None,
                        },
                        _ => None,
                    },
                    _ => None,
                }
            });
            let file = if let Some(p) = explicit {
                self.file.parent().unwrap().join(p)
            } else if self.module_dir.join(format!("{}.rs", m.ident)).exists() {
                self.module_dir.join(format!("{}.rs", m.ident))
            } else {
                dir.join("mod.rs")
            };
            assert!(
                file.exists(),
                "unresolved production module {} in {}",
                m.ident,
                self.file.display()
            );
            let next = if explicit_path(&m.attrs) {
                file.parent().unwrap().to_path_buf()
            } else {
                dir
            };
            self.file(&file, next);
        }
    }
    fn visit_lit_str(&mut self, s: &'a syn::LitStr) {
        self.check(&s.value());
    }
    fn visit_macro(&mut self, m: &'a syn::Macro) {
        let name = m.path.segments.last().unwrap().ident.to_string();
        // Logging, compiler diagnostics and include paths are not UI copy.
        if matches!(
            name.as_str(),
            "info"
                | "debug"
                | "warn"
                | "error"
                | "trace"
                | "include"
                | "include_str"
                | "include_bytes"
        ) {
            return;
        }
        if name == "concat" {
            let literals: Vec<_> = m
                .tokens
                .clone()
                .into_iter()
                .filter_map(|t| match t {
                    proc_macro2::TokenTree::Literal(l) => {
                        syn::parse_str::<syn::LitStr>(&l.to_string())
                            .ok()
                            .map(|s| s.value())
                    }
                    _ => None,
                })
                .collect();
            self.check(&literals.concat());
        }
        self.tokens(m.tokens.clone());
    }
}
fn explicit_path(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| a.path().is_ident("path"))
}
fn walk(dir: &Path, files: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            if !matches!(
                p.file_name().unwrap().to_str().unwrap(),
                "target" | "third_party" | "vendor" | "tests" | "fixtures" | "reviews"
            ) {
                walk(&p, files);
            }
        } else {
            files.push(p);
        }
    }
}
#[test]
fn bl1306_all_authored_ui_sources_and_resources_are_free_of_forbidden_copy() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut all = Vec::new();
    for dir in ["apps", "shell", "crates", "compositor/src", "design"] {
        walk(&root.join(dir), &mut all);
    }
    let mut a = Audit::default();
    // Enter every product crate at its actual roots, following only production
    // modules. A cfg(test) module does not suppress unrelated following items.
    for file in &all {
        let name = file.file_name().unwrap().to_string_lossy();
        let src = file.parent().unwrap();
        let entry =
            (name == "main.rs" || name == "lib.rs") && src.file_name().is_some_and(|n| n == "src");
        let bin = src.file_name().is_some_and(|n| n == "bin")
            && file.extension().is_some_and(|e| e == "rs");
        if entry || bin {
            a.file(file, src.to_path_buf());
        }
    }
    let mut resources = 0;
    for file in &all {
        if matches!(
            file.extension().and_then(|e| e.to_str()),
            Some("json" | "html" | "qml" | "ftl")
        ) {
            let s = fs::read_to_string(file).unwrap();
            resources += 1;
            if s.to_ascii_lowercase().contains("linux") {
                a.bad.push(format!("resource {}", file.display()));
            }
        } else if file.extension().is_some_and(|e| e == "desktop") {
            resources += 1;
            for line in fs::read_to_string(file).unwrap().lines().filter(|l| {
                l.starts_with("Name")
                    || l.starts_with("GenericName")
                    || l.starts_with("Comment")
                    || l.starts_with("Keywords")
            }) {
                if line.to_ascii_lowercase().contains("linux") {
                    a.bad.push(format!("{}: {line}", file.display()));
                }
            }
        }
    }
    println!(
        "BL1306 production Rust files={} literals={} resource files={resources}",
        a.seen.len(),
        a.strings
    );
    assert!(
        a.seen.len() > 500 && a.strings > 5000 && resources > 30,
        "audit coverage unexpectedly collapsed"
    );
    assert!(a.bad.is_empty(), "forbidden UI copy:\n{}", a.bad.join("\n"));
}
#[test]
fn bl1306_parser_catches_late_raw_escaped_and_macro_ui_copy() {
    let tree=syn::parse_file(r###"
        #[cfg(test)] mod early { const FIXTURE: &str = "Linux"; }
        // Linux in a comment is not UI copy.
        fn production() { show(r#"LINUX desktop"#); show("\u{4c}inux system"); label!("Linux"); concat!("Li", "nux"); }
        #[test] fn fixture() { show("Linux"); }
        enum Problem { #[error("Linux error")] Failed }
    "###).unwrap();
    let mut a = Audit::default();
    a.visit_file(&tree);
    assert_eq!(
        a.bad.len(),
        5,
        "later production, raw/escaped literals, macros/concat and error attributes must all be inspected"
    );
}
