fn main() {
    if let Err(error) = sankasi_settings::autologin::helper_main(std::env::args().skip(1).collect())
    {
        eprintln!("sankasi-set-autologin: {error}");
        std::process::exit(1);
    }
}
