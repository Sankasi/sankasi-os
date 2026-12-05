//! BL1869: sk-material-verify [DOC]. Compares the material table of docs/design/fluid.md Appendix C (or DOC) with the compositor's runtime
//! table and exits 1, naming the material and the column, on any drift. Exit 0 when they agree, 2 when the document cannot be read.
use sankasi_compositor::shell::material_verify::verify;

fn main() {
    let path = std::env::args().nth(1).unwrap_or_else(|| "docs/design/fluid.md".into());
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| { eprintln!("sk-material-verify: {path}: {e}"); std::process::exit(2) });
    match verify(&text) {
        Err(e) => { eprintln!("sk-material-verify: {e}"); std::process::exit(2) }
        Ok(d) if d.is_empty() => println!("sk-material-verify: the 14 materials agree with the runtime table"),
        Ok(d) => {
            for x in &d {
                eprintln!("DRIFT {x}");
            }
            std::process::exit(1)
        }
    }
}
