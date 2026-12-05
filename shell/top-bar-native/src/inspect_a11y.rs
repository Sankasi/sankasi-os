//! Publish the bar's drawn accessibility tree through the compositor protocol.
use std::io::{self, Seek, Write};
use std::os::fd::{AsFd, FromRawFd};
use wayland_client::{globals::GlobalList, protocol::wl_surface::WlSurface, Dispatch, QueueHandle};

#[allow(non_upper_case_globals, non_camel_case_types, unused_imports, missing_docs, clippy::all)]
pub mod protocol {
    use wayland_client;
    use wayland_client::backend as wayland_backend;
    use wayland_client::protocol::*;
    pub mod __interfaces {
        use wayland_client::backend as wayland_backend;
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("../../compositor/protocols/sankasi-a11y-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("../../compositor/protocols/sankasi-a11y-v1.xml");
}
use protocol::sankasi_a11y_manager_v1::SankasiA11yManagerV1 as Manager;
use protocol::sankasi_surface_a11y_v1::SankasiSurfaceA11yV1 as Surface;

pub struct Export {
    manager: Manager,
    surface: Surface,
    last: String,
}
impl Export {
    /// Other compositors need not provide Sankasi's inspection extension.
    pub fn bind<D>(globals: &GlobalList, qh: &QueueHandle<D>, surface: &WlSurface) -> Option<Self>
    where D: Dispatch<Manager, ()> + Dispatch<Surface, ()> + 'static {
        let manager: Manager = globals.bind(qh, 1..=1, ()).ok()?;
        let surface = manager.get_a11y(surface, qh, ());
        Some(Self { manager, surface, last: String::new() })
    }

    pub fn publish(&mut self, tree: &sankasi_a11y::Tree) -> io::Result<()> {
        let json = tree.to_json();
        if json == self.last { return Ok(()); }
        // The server reads this descriptor from offset zero and closes its copy.
        let fd = unsafe { libc::memfd_create(c"sankasi-bar-a11y".as_ptr(), libc::MFD_CLOEXEC) };
        if fd < 0 { return Err(io::Error::last_os_error()); }
        let mut file = unsafe { std::fs::File::from_raw_fd(fd) };
        file.write_all(json.as_bytes())?;
        file.rewind()?;
        self.surface.set_tree(file.as_fd(), json.len() as u32);
        self.last = json;
        Ok(())
    }
}
impl Drop for Export {
    fn drop(&mut self) {
        self.surface.destroy();
        self.manager.destroy();
    }
}
