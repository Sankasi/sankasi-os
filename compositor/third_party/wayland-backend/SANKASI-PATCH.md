wayland-backend 0.3.17 as published on crates.io, with one change in src/rs/server_impl/client.rs:
`handle_registry_request` posts a protocol error instead of `unreachable!()` when wl_registry.bind has a null interface
string. Licence unchanged (LICENSE.txt). Found by compositor/tests/fuzz_client_input_s27.rs. To report upstream.
