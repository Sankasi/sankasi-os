//! sankasi-permissions: the consent service (SEC4, SEC15). See `service.rs`.
fn main() {
    if let Err(e) =
        sankasi_permissions::service::Config::from_args().and_then(sankasi_permissions::service::run)
    {
        eprintln!("sankasi-permissions: {e}");
        std::process::exit(1);
    }
}
