//! `sankasi-wifi-enterprise --ssid NAME`: the WPA-Enterprise connection dialog for one network. `--render DIR` draws it to PNGs instead.
use sankasi_network::eap::EapMethod;
use sankasi_wifi_enterprise::{paint, view::DialogView, window};

fn main() {
    env_logger::init();
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    if let Some(dir) = arg("--render") {
        std::fs::create_dir_all(&dir).expect("the output directory");
        let theme = sankasi_ui::theme::current_theme();
        for m in EapMethod::ALL {
            let mut v = DialogView::new(&arg("--ssid").unwrap_or_else(|| "Corporate".into()));
            v.choose_method(m);
            let path = std::path::Path::new(&dir).join(format!("wifi-enterprise-{}.png", m.label().to_lowercase()));
            paint::render_png(&v, &theme, &path).expect("the PNG");
            println!("{}", path.display());
        }
        return;
    }
    let Some(ssid) = arg("--ssid") else {
        eprintln!("usage: sankasi-wifi-enterprise --ssid NAME   (or --render DIR)");
        std::process::exit(2);
    };
    match window::run(&ssid) {
        Ok(true) => {}
        Ok(false) => std::process::exit(1),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
