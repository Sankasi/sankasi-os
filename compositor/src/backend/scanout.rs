//! BL497: opt-in GBM allocations registered on the same DRM file description.
use super::*;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

pub(super) struct ScanoutBuffer {
    card: OwnedFd,
    pub fb_id: u32,
    // RMFB must run before the BO destroys its GEM handle. Its device/fd stays
    // alive even if a GPU error drops the EGL context while KMS still scans it.
    _buffer: crate::gpu::egl::GbmDisplayBuffer,
}

impl ScanoutBuffer {
    fn new(fd: RawFd, buffer: crate::gpu::egl::GbmDisplayBuffer) -> Result<Self> {
        Self::register(fd, buffer, |fd, request| {
            if unsafe { libc::ioctl(fd, DRM_IOCTL_MODE_ADDFB2, request) } != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        })
    }

    fn register(
        fd: RawFd,
        buffer: crate::gpu::egl::GbmDisplayBuffer,
        add: impl FnOnce(RawFd, &mut DrmModeFbCmd2) -> std::io::Result<()>,
    ) -> Result<Self> {
        let copied = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 0) };
        if copied < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let card = unsafe { OwnedFd::from_raw_fd(copied) };
        let mut request = framebuffer_request(&buffer);
        add(card.as_raw_fd(), &mut request)?;
        if request.fb_id == 0 {
            anyhow::bail!("ADDFB2 returned no framebuffer ID");
        }
        Ok(Self {
            card,
            fb_id: request.fb_id,
            _buffer: buffer,
        })
    }
}
impl Drop for ScanoutBuffer {
    fn drop(&mut self) {
        unsafe {
            libc::ioctl(self.card.as_raw_fd(), DRM_IOCTL_MODE_RMFB, &mut self.fb_id);
        }
    }
}

fn framebuffer_request(b: &crate::gpu::egl::GbmDisplayBuffer) -> DrmModeFbCmd2 {
    DrmModeFbCmd2 {
        width: b.width,
        height: b.height,
        pixel_format: b.fourcc,
        flags: DRM_MODE_FB_MODIFIERS,
        handles: [b.handle, 0, 0, 0],
        pitches: [b.stride, 0, 0, 0],
        offsets: [b.offset, 0, 0, 0],
        modifier: [b.modifier, 0, 0, 0],
        ..Default::default()
    }
}

pub(super) fn enabled() -> bool {
    std::env::var("SANKASI_GBM_SCANOUT").is_ok_and(|v| matches!(v.as_str(), "1" | "true" | "on"))
}

/// Whether `SANKASI_GBM_SCANOUT` says off (0, false, off).
fn forced_off() -> bool {
    std::env::var("SANKASI_GBM_SCANOUT").is_ok_and(|v| matches!(v.as_str(), "0" | "false" | "off"))
}

/// BL1792: whether GBM/KMS scan-out is attempted. Forced on or off by `SANKASI_GBM_SCANOUT`; otherwise automatic on the
/// proprietary NVIDIA driver (`nvidia_drm`), where the dumb-buffer PRIME import cannot work (EGL lists no LINEAR layout:
/// GL error 0x502, every frame read back), unless a previous start died while attempting it (`crashed_before`): then the
/// established fallback stays until the marker is removed.
pub(super) fn wanted(nvidia_drm: bool, crashed_before: bool) -> bool {
    if enabled() {
        return true;
    }
    !forced_off() && nvidia_drm && !crashed_before
}

/// The marker file written while a scan-out attempt is in flight: a crash inside the driver (a SIGSEGV in libEGL_nvidia
/// cannot be caught) leaves it, and the next start does not try again.
pub(super) fn attempt_marker() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/state")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("sankasi").join("gbm-scanout-attempt")
}

pub(super) fn crashed_before() -> bool {
    attempt_marker().exists()
}

pub(super) fn mark_attempt() {
    let p = attempt_marker();
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(&p, b"a GBM scan-out attempt was in flight; remove this file to try again\n");
}

pub(super) fn clear_attempt() {
    let _ = std::fs::remove_file(attempt_marker());
}

fn discard_targets(
    ctx: &crate::gpu::GlContext,
    targets: Vec<(glow::Framebuffer, Option<crate::gpu::egl::ImportedDmabuf>)>,
) {
    for (fb, view) in targets {
        if let Some(view) = view {
            ctx.release_dmabuf(view);
        }
        ctx.release_display_framebuffer(fb);
    }
}

/// Requires TEST_ONLY acceptance on the actual output/plane for BOTH slots.
/// This only validates KMS; it never changes what is currently on screen.
pub(super) fn gpu(output: &mut DrmOutput) -> Result<crate::gpu::GpuCompositor> {
    gpu_with(output, true)
}

/// BL1792: GBM scan-out without the atomic properties (a driver that does not list them, or refused DRM_CLIENT_CAP_ATOMIC): the
/// buffers are registered with ADDFB2 and their modifier (the kernel checks the layout against the planes' formats there), EGL
/// renders into them, and the established legacy SETCRTC / page flip presents them. Used after `gpu` refused for the missing
/// properties, before the CPU readback.
pub(super) fn gpu_legacy(output: &mut DrmOutput) -> Result<crate::gpu::GpuCompositor> {
    gpu_with(output, false)
}

fn gpu_with(output: &mut DrmOutput, require_atomic: bool) -> Result<crate::gpu::GpuCompositor> {
    if !output.gbm_scanout.is_empty() {
        anyhow::bail!("output still owns an earlier scan-out allocation");
    }
    // BL1792: say which property did not resolve. They are read after DRM_CLIENT_CAP_ATOMIC is on, so on a driver that lists the
    // atomic properties (nvidia-drm included) this is empty; where it is not, scan-out is refused rather than attempted unvalidated.
    let missing = output.missing_atomic();
    let atomic = missing.is_empty();
    if !atomic && require_atomic {
        anyhow::bail!("cannot validate GBM scan-out without complete KMS properties (missing: {})", missing.join(", "));
    }
    if !atomic {
        tracing::warn!(missing = ?missing, "BL1792: no atomic KMS properties; GBM scan-out validated by ADDFB2 and presented by the legacy page flip");
    }
    // Use the KMS fd, not an unrelated hard-coded renderD128. A duplicate of
    // this file description backs the EGL GBM device, BOs and KMS GEM handles.
    let ctx = crate::gpu::GlContext::new(Some(output.fd))?;
    let (w, h) = (output.buffers[0].width, output.buffers[0].height);
    // BL1792: the driver's own renderable layouts, in its order; LINEAR only when it listed it (never forced)
    let reported = ctx.query_dmabuf_modifiers(crate::state::FOURCC_XRGB8888);
    let negotiated = crate::gpu::egl::negotiate_modifiers(&reported);
    // and only layouts the scan-out plane lists for the format (its IN_FORMATS), in the EGL driver's order
    let plane = unsafe { super::kms::plane_format_modifiers(output.fd, output.primary_plane_id, crate::state::FOURCC_XRGB8888) };
    let modifiers = super::kms::scanout_candidates(&negotiated, plane.as_deref());
    tracing::info!(plane = ?plane, "BL1792: scan-out plane IN_FORMATS");
    tracing::info!(reported = ?reported, negotiated = ?modifiers, "BL1792: scan-out modifier negotiation");
    let mut last_error = String::from("no renderable XRGB8888 modifiers");
    for modifier in modifiers {
        let mut targets = Vec::new();
        let mut allocations = Vec::new();
        let made = (|| -> Result<()> {
            for _ in 0..2 {
                let buffer = ctx.alloc_gbm_display_buffer(w, h, modifier)?;
                // BL79: pass the buffer's actual modifier so NVIDIA's EGL interprets the tiling
                // correctly. gbm_framebuffer() passes None, which makes NVIDIA treat a tiled
                // buffer as linear, producing an incomplete framebuffer (0x8cd6) and forcing
                // CPU fallback. The modifier is already known from alloc_gbm_display_buffer.
                let fb = ctx.dmabuf_framebuffer_with_modifier(
                    buffer.fd.as_raw_fd(),
                    buffer.width,
                    buffer.height,
                    buffer.stride,
                    buffer.fourcc,
                    buffer.modifier,
                )?;
                // A texture view enables the existing direct layered renderer.
                // Failure is acceptable: its existing final GPU blit still
                // reaches this BO without a CPU glReadPixels copy.
                let view = buffer.fd.try_clone().ok().and_then(|fd| {
                    ctx.import_dmabuf(&crate::state::ClientDmabuf {
                        fd,
                        fourcc: buffer.fourcc,
                        modifier: buffer.modifier,
                        offset: buffer.offset,
                        stride: buffer.stride,
                        width: w,
                        height: h,
                        inode: 0,
                    })
                    .ok()
                });
                targets.push((fb, view));
                allocations.push(ScanoutBuffer::new(output.fd, buffer)?);
            }
            output.gbm_scanout = allocations.drain(..).collect();
            output.gpu_presenting = true;
            let tested = if atomic {
                (0..2).try_for_each(|i| unsafe {
                    output.atomic_commit(i, DRM_MODE_ATOMIC_TEST_ONLY | DRM_MODE_ATOMIC_ALLOW_MODESET)
                })
            } else {
                Ok(())
            };
            output.gpu_presenting = false;
            tested?;
            Ok(())
        })();
        if let Err(error) = made {
            output.gpu_presenting = false;
            // Release GL references before BOs and KMS registration.
            discard_targets(&ctx, targets);
            output.gbm_scanout.clear();
            last_error = error.to_string();
            continue;
        }
        let made = crate::gpu::GpuCompositor::new(
            ctx,
            crate::gpu::Target::Display(targets),
            (w, h),
            crate::gpu::allow_software(),
        );
        let made = made.map(|mut gpu| {
            gpu.scanout_needs_finish = true;
            gpu
        });
        if made.is_err() {
            output.gbm_scanout.clear();
        } else {
            tracing::info!(
                renderer=%made.as_ref().unwrap().ctx.renderer,
                modifier,
                width = w,
                height = h,
                "BL497: GBM/KMS scan-out ready; no CPU readback copy"
            );
        }
        return made;
    }
    anyhow::bail!("no GBM layout passed EGL rendering and KMS validation: {last_error}")
}

#[cfg(test)]
#[path = "bl497_tests.rs"]
mod tests;
