//! `sankasi-motion-check-data`: validate the embedded motion.json at build time.
//! Parses every token, curve, event and numeric field; exits 0 on success,
//! 1 with a diagnostic on any malformed entry. Run by image/build-deb.sh
//! after building sankasi-compositor so a bad motion.json never ships.

fn main() {
    match sankasi_motion::validate_data() {
        Ok(n) => {
            println!(
                "motion.json: {} tokens, {} curves, {} events — all valid",
                n.tokens, n.curves, n.events
            );
        }
        Err(e) => {
            eprintln!("motion.json validation failed: {e}");
            std::process::exit(1);
        }
    }
}
