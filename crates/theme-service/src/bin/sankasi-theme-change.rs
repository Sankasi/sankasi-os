//! sankasi-theme-change — CLI tool to request live theme changes via the theme service socket.
//!
//! Usage: sankasi-theme-change --accent '#CC0000'
//!        sankasi-theme-change --tile-colour app-grid '#FF6600'
//!        sankasi-theme-change --variant dark
//!
//! Sends a JSON-RPC-style request to /run/sankasi/theme.sock. The theme service
//! re-materializes the cache and emits theme.changed for the compositor.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;

const THEME_SOCKET_PATH: &str = "/run/sankasi/theme.sock";

fn main() {
    let args: Vec<String> = std::env::args().collect();

    if args.len() < 3 {
        eprintln!(
            "Usage: {} <--accent|--tile-colour|--variant> <value> [extra-key extra-value...]",
            args[0]
        );
        eprintln!();
        eprintln!("Examples:");
        eprintln!("  {} --accent '#CC0000'", args[0]);
        eprintln!("  {} --tile-colour app-grid '#FF6600'", args[0]);
        eprintln!("  {} --variant dark", args[0]);
        eprintln!(
            "  {} --accent '#0066CC' --surface-primary '#FAFAFA'",
            args[0]
        );
        std::process::exit(1);
    }

    let mut colours = serde_json::Map::new();
    let mut variant: Option<String> = None;
    let mut tile_colours = serde_json::Map::new();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--accent" => {
                i += 1;
                if i < args.len() {
                    colours.insert("accent".into(), serde_json::Value::String(args[i].clone()));
                }
            }
            "--surface-primary" => {
                i += 1;
                if i < args.len() {
                    colours.insert(
                        "surface_primary".into(),
                        serde_json::Value::String(args[i].clone()),
                    );
                }
            }
            "--surface-secondary" => {
                i += 1;
                if i < args.len() {
                    colours.insert(
                        "surface_secondary".into(),
                        serde_json::Value::String(args[i].clone()),
                    );
                }
            }
            "--text-primary" => {
                i += 1;
                if i < args.len() {
                    colours.insert(
                        "text_primary".into(),
                        serde_json::Value::String(args[i].clone()),
                    );
                }
            }
            "--text-secondary" => {
                i += 1;
                if i < args.len() {
                    colours.insert(
                        "text_secondary".into(),
                        serde_json::Value::String(args[i].clone()),
                    );
                }
            }
            "--border" => {
                i += 1;
                if i < args.len() {
                    colours.insert("border".into(), serde_json::Value::String(args[i].clone()));
                }
            }
            "--tile-colour" => {
                i += 1;
                if i + 1 < args.len() {
                    tile_colours.insert(
                        args[i].clone(),
                        serde_json::Value::String(args[i + 1].clone()),
                    );
                    i += 1;
                }
            }
            "--variant" => {
                i += 1;
                if i < args.len() {
                    variant = Some(args[i].clone());
                }
            }
            other => {
                eprintln!("Unknown option: {}", other);
                std::process::exit(1);
            }
        }
        i += 1;
    }

    // Build the request payload.
    let mut params = serde_json::Map::new();
    if !colours.is_empty() {
        params.insert("colours".into(), serde_json::Value::Object(colours));
    }
    if !tile_colours.is_empty() {
        params.insert(
            "tile_colours".into(),
            serde_json::Value::Object(tile_colours),
        );
    }
    if let Some(v) = variant {
        params.insert("variant".into(), serde_json::Value::String(v));
    }

    if params.is_empty() {
        eprintln!("No changes specified.");
        std::process::exit(1);
    }

    let request = serde_json::json!({
        "method": "theme.apply_override",
        "params": serde_json::Value::Object(params)
    });

    let payload = serde_json::to_string(&request).expect("serialize request");

    // Connect to the theme service socket.
    if !Path::new(THEME_SOCKET_PATH).exists() {
        eprintln!(
            "Error: theme service socket not found at {}",
            THEME_SOCKET_PATH
        );
        eprintln!("Is sankasi-theme.service running?");
        std::process::exit(1);
    }

    match UnixStream::connect(THEME_SOCKET_PATH) {
        Ok(mut stream) => {
            if let Err(e) = stream.write_all(payload.as_bytes()) {
                eprintln!("Error sending request: {}", e);
                std::process::exit(1);
            }
            // Read response (if any).
            let mut response = String::new();
            match stream.read_to_string(&mut response) {
                Ok(_) if !response.is_empty() => {
                    println!("{}", response);
                }
                Ok(_) => {
                    println!("OK: theme change request sent");
                }
                Err(e) => {
                    // Socket closed without response is fine — fire-and-forget.
                    eprintln!("Warning: could not read response: {}", e);
                    println!("OK: theme change request sent (no response)");
                }
            }
        }
        Err(e) => {
            eprintln!("Error connecting to theme service: {}", e);
            std::process::exit(1);
        }
    }
}
