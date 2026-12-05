//! `sankasi-print-dialog --render DIR`: draws the dialog's states (normal, empty, unavailable) to PNGs for review.
use sankasi_print::dialog::PrintDialog;
use sankasi_print::ipp::Endpoint;
use sankasi_print_dialog::{paint, view::DialogView};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--portal") {
        env_logger::init();
        let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
        let req: sankasi_print_dialog::view::Request = arg("--request").and_then(|r| serde_json::from_str(&r).ok()).unwrap_or_default();
        let Some(result) = arg("--result") else {
            eprintln!("--portal needs --result FILE");
            std::process::exit(2);
        };
        match sankasi_print_dialog::window::run(&req) {
            Ok(answer) => {
                std::fs::write(&result, serde_json::to_string(&answer).unwrap()).expect("the result file");
                return;
            }
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
    }
    let dir = match args.iter().position(|a| a == "--render") {
        Some(i) => args.get(i + 1).cloned().unwrap_or_else(|| "print-dialog".into()),
        None => {
            eprintln!("usage: sankasi-print-dialog --render DIR   (the window is opened by the session's print request)");
            std::process::exit(2);
        }
    };
    std::fs::create_dir_all(&dir).expect("the output directory");
    let theme = sankasi_ui::theme::current_theme();
    let view = DialogView::new(PrintDialog::open(Endpoint::system()));
    let path = std::path::Path::new(&dir).join("print-dialog.png");
    paint::render_png(&view, &theme, &path).expect("the PNG");
    println!("{}", path.display());
}
