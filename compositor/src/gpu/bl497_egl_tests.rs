use super::*;
use std::os::fd::AsFd;

// A C-ABI EGL driver fixture. It refuses a null num_modifiers instead of
// dereferencing it, making the old swapped-output-pointer bug fail safely.
unsafe extern "C" fn driver_query(
    _: *mut c_void,
    format: i32,
    max: i32,
    modifiers: *mut u64,
    external_only: *mut u32,
    count: *mut i32,
) -> u32 {
    if count.is_null() || format as u32 != FOURCC_XRGB8888 {
        return 0;
    }
    if max == 0 {
        *count = 3;
        return 1;
    }
    if max != 3 || modifiers.is_null() || external_only.is_null() {
        return 0;
    }
    for (i, (modifier, external)) in [
        (0, 0),
        (0x0300_0000_0000_0010, 1),
        (0x0300_0000_0000_0020, 0),
    ]
    .into_iter()
    .enumerate()
    {
        *modifiers.add(i) = modifier;
        *external_only.add(i) = external;
    }
    *count = 3;
    1
}

#[test]
fn bl497_egl_query_uses_the_real_abi_and_excludes_external_only_layouts() {
    assert_eq!(
        query_renderable_modifiers(driver_query, std::ptr::null_mut(), FOURCC_XRGB8888),
        vec![0, 0x0300_0000_0000_0020]
    );
}

pub(crate) fn fixture_buffer() -> (GbmDisplayBuffer, tempfile::TempDir, libloading::Library) {
    let dir = tempfile::tempdir().unwrap();
    let source = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/bl497_gbm.c");
    let path = dir.path().join("libgbm-test.so");
    let result = std::process::Command::new("cc")
        .args(["-shared", "-fPIC", "-Wall", "-Werror", source, "-o"])
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    unsafe {
        let observer = libloading::Library::new(&path).unwrap();
        let lib = libloading::Library::new(&path).unwrap();
        let original = std::fs::File::open("/dev/null").unwrap();
        let fd = original.as_fd().try_clone_to_owned().unwrap();
        let create = lib
            .get::<unsafe extern "C" fn(i32) -> *mut c_void>(b"gbm_create_device\0")
            .unwrap();
        let dev = create(fd.as_raw_fd());
        let device = Rc::new(GbmDevice { lib, dev, _fd: fd });
        drop(original);
        let buffer = allocate_gbm_buffer(device, 32, 24, 0x0300_0000_0000_0020).unwrap();
        (buffer, dir, observer)
    }
}

#[test]
fn bl497_bo_keeps_device_fd_and_export_alive_and_rejects_multiplane_without_leaks() {
    let (buffer, _directory, observer) = fixture_buffer();
    unsafe {
        let devices = observer
            .get::<unsafe extern "C" fn() -> u32>(b"test_live_devices\0")
            .unwrap();
        let bos = observer
            .get::<unsafe extern "C" fn() -> u32>(b"test_live_bos\0")
            .unwrap();
        assert_eq!(
            (devices(), bos()),
            (1, 1),
            "the BO retains its allocator after the local device reference is gone"
        );
        assert!(libc::fcntl(buffer.fd.as_raw_fd(), libc::F_GETFD) >= 0);
        assert_eq!(
            (buffer.handle, buffer.stride, buffer.offset),
            (73, 144, 4096)
        );
        let device = buffer.device.clone();
        observer
            .get::<unsafe extern "C" fn(u32)>(b"test_plane_count\0")
            .unwrap()(2);
        assert!(allocate_gbm_buffer(device.clone(), 32, 24, 0).is_err());
        assert_eq!(
            (devices(), bos()),
            (1, 1),
            "a rejected multi-plane allocation must be destroyed"
        );
        drop(device);
        drop(buffer);
        assert_eq!(
            (devices(), bos()),
            (0, 0),
            "BO and device have independent, bounded lifetimes"
        );
    }
}

#[test]
fn bl497_client_layout_preserves_explicit_linear_implicit_and_nonlinear_metadata() {
    let (buffer, _directory, _observer) = fixture_buffer();
    let mut client = crate::state::ClientDmabuf {
        fd: buffer.fd.try_clone().unwrap(),
        width: 32,
        height: 24,
        stride: 144,
        offset: 4096,
        fourcc: FOURCC_XRGB8888,
        modifier: 0,
        inode: 0,
    };
    let value = |attrs: &[egl::Attrib], key| {
        attrs
            .chunks_exact(2)
            .find(|pair| pair[0] == key)
            .map(|pair| pair[1])
    };
    let linear = client_dmabuf_attributes(&client, true).unwrap();
    assert_eq!(value(&linear, DMA_BUF_PLANE0_MODIFIER_LO_EXT), Some(0));
    assert_eq!(value(&linear, DMA_BUF_PLANE0_MODIFIER_HI_EXT), Some(0));
    assert_eq!(value(&linear, DMA_BUF_PLANE0_OFFSET_EXT), Some(4096));
    assert_eq!(value(&linear, DMA_BUF_PLANE0_PITCH_EXT), Some(144));
    client.modifier = MOD_INVALID;
    assert_eq!(
        value(
            &client_dmabuf_attributes(&client, true).unwrap(),
            DMA_BUF_PLANE0_MODIFIER_LO_EXT
        ),
        None,
        "implicit layout must never be guessed to be linear"
    );
    client.modifier = 0x0300_0000_0000_0020;
    let tiled = client_dmabuf_attributes(&client, true).unwrap();
    assert_eq!(value(&tiled, DMA_BUF_PLANE0_MODIFIER_LO_EXT), Some(0x20));
    assert_eq!(
        value(&tiled, DMA_BUF_PLANE0_MODIFIER_HI_EXT),
        Some(0x0300_0000)
    );
    assert!(client_dmabuf_attributes(&client, false).is_err());
}
