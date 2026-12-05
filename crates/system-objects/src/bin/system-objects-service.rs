//! System Objects HTTP Service (row 690 wiring).
//!
//! Minimal HTTP API exposing the system-objects crate for platform integration.
//! Runs as a standalone service on the VM, providing object registry queries,
//! type introspection, and stub object operations over HTTP/JSON.

use sankasi_system_objects::{ObjectRegistry, WindowObject, WorkspaceObject};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let addr = std::env::var("SYSTEM_OBJECTS_BIND").unwrap_or_else(|_| "127.0.0.1:8795".into());
    let listener = TcpListener::bind(&addr).await?;
    eprintln!("system-objects-service listening on {}", addr);

    let registry = ObjectRegistry::new();
    registry.register(WindowObject).await;
    registry.register(WorkspaceObject).await;

    let state = Arc::new(registry);

    loop {
        let (mut stream, peer) = listener.accept().await?;
        // S1: the caller is the process the kernel names for this connection, and this user's; nothing in the
        // request says who is calling
        if sankasi_caller_identity::CallerIdentity::admit_tcp(
            stream.local_addr(),
            stream.peer_addr(),
        )
        .is_err()
        {
            continue;
        }
        let state = state.clone();
        tokio::spawn(async move {
            let mut buf = vec![0u8; 8192];
            let n = match stream.read(&mut buf).await {
                Ok(n) if n > 0 => n,
                _ => return,
            };
            let request = String::from_utf8_lossy(&buf[..n]);
            let first_line = request.lines().next().unwrap_or("");
            let parts: Vec<&str> = first_line.split_whitespace().collect();
            let (method, path) = match parts.as_slice() {
                [m, p, ..] => (*m, *p),
                _ => {
                    let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").await;
                    return;
                }
            };

            let response = handle_request(method, path, &state).await;
            let body_bytes = response.body.as_bytes();
            let http = format!(
                "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                response.status_code, response.status_text, response.content_type, body_bytes.len()
            );
            let _ = stream.write_all(http.as_bytes()).await;
            let _ = stream.write_all(body_bytes).await;
            eprintln!("{} {} {} -> {}", peer, method, path, response.status_code);
        });
    }
}

struct HttpResponse {
    status_code: u16,
    status_text: &'static str,
    content_type: &'static str,
    body: String,
}

async fn handle_request(method: &str, path: &str, registry: &ObjectRegistry) -> HttpResponse {
    match (method, path) {
        ("GET", "/health") => HttpResponse {
            status_code: 200,
            status_text: "OK",
            content_type: "application/json",
            body: serde_json::json!({"status": "ok", "service": "system-objects"}).to_string(),
        },

        ("GET", "/types") => {
            let names = registry.type_names().await;
            HttpResponse {
                status_code: 200,
                status_text: "OK",
                content_type: "application/json",
                body: serde_json::json!({"types": names, "count": names.len()}).to_string(),
            }
        }

        ("GET", "/types/Window") => match registry.type_info("Window").await {
            Ok(info) => {
                let fields: Vec<_> = info
                    .fields
                    .iter()
                    .map(|f| {
                        serde_json::json!({
                            "name": f.name,
                            "description": f.description,
                            "indexed": f.indexed,
                            "sensitive": f.sensitive,
                        })
                    })
                    .collect();
                let actions: Vec<_> = info
                    .actions
                    .iter()
                    .map(|a| {
                        serde_json::json!({
                            "name": a.name,
                            "description": a.description,
                            "requires_confirmation": a.requires_confirmation,
                            "undoable": a.undoable,
                        })
                    })
                    .collect();
                HttpResponse {
                    status_code: 200,
                    status_text: "OK",
                    content_type: "application/json",
                    body: serde_json::json!({
                        "type": info.type_name,
                        "fields": fields,
                        "actions": actions,
                    })
                    .to_string(),
                }
            }
            Err(e) => HttpResponse {
                status_code: 404,
                status_text: "Not Found",
                content_type: "application/json",
                body: serde_json::json!({"error": e.to_string()}).to_string(),
            },
        },

        ("GET", "/objects/Window/stub-1") => match registry.get("Window", "stub-1").await {
            Ok(val) => HttpResponse {
                status_code: 200,
                status_text: "OK",
                content_type: "application/json",
                body: val.to_string(),
            },
            Err(e) => HttpResponse {
                status_code: 404,
                status_text: "Not Found",
                content_type: "application/json",
                body: serde_json::json!({"error": e.to_string()}).to_string(),
            },
        },

        _ => HttpResponse {
            status_code: 404,
            status_text: "Not Found",
            content_type: "application/json",
            body: serde_json::json!({"error": "not found", "path": path}).to_string(),
        },
    }
}
