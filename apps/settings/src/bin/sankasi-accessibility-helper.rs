fn main() {
    if let Err(error) = sankasi_settings::a11y_system::helper_main(std::env::args().skip(1).collect()) {
        eprintln!("sankasi-set-accessibility: {error}");
        std::process::exit(1);
    }
}
