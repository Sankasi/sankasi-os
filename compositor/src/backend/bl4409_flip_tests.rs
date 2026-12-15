//! BL4409 (owner's the test laptop, Intel UHD 620, legacy KMS page flips, GPU frames of ~26 ms): a dragged window flickered and
//! jumped. The page-flip bookkeeping is driven here against a model of the kernel: the flip events come through a real
//! pipe and `wait_flip` reads them with the same poll/read it uses on the DRM fd.
//!
//! A flip that completes a vblank late made the pre-composition wait give up: the next frame was drawn into the buffer
//! the flip was about to show (flicker), its flip was refused (EBUSY), and after waiting for the late event the retry
//! re-read the back buffer, which the event had just swapped, so the display showed the frame before the previous one:
//! the window went back to an older position and forward again.

use super::*;
use std::cell::RefCell;
use std::os::fd::RawFd;
use std::rc::Rc;
use std::time::{Duration, Instant};

fn output(fd: RawFd) -> DrmOutput {
    DrmOutput {
        fd,
        crtc_id: 2,
        connector_id: 3,
        primary_plane_id: 4,
        atomic_props: Default::default(),
        crtc_active_prop: 0,
        crtc_mode_id_prop: 0,
        conn_crtc_id_prop: 0,
        mode_blob_id: 0,
        saved_mode: Default::default(),
        mode: Default::default(),
        atomic: false,
        page_flip: true,
        page_flip_allowed: true,
        page_flip_failures: 0,
        setcrtc_frames: 0,
        setcrtc_permanently_failed: false,
        flip_pending: false,
        modeset_pending: false,
        buffers: std::array::from_fn(|i| DrmBuffer {
            handle: 0,
            fb_id: 101 + i as u32,
            mmap_offset: 0,
            mapped: std::ptr::null_mut(),
            size: 0,
            pitch: 0,
            width: 0,
            height: 0,
        }),
        gbm_scanout: Vec::new(),
        gpu_presenting: false,
        back_idx: 0,
        queued_slot: None,
        flip_overdue_since: None,
    }
}

/// The display: the framebuffer it scans out, the one a flip asked for (until the vblank), and the event pipe.
struct Kernel {
    shown: u32,
    queued: Option<u32>,
    events: RawFd,
    sequence: u32,
    /// The next refused flip lets the vblank come while the compositor waits (what a late flip does on the test laptop).
    vblank_during_wait: bool,
}

impl Kernel {
    fn page_flip(&mut self, pf: &mut DrmModeCrtcPageFlip) -> i32 {
        if self.queued.is_some() {
            if std::mem::take(&mut self.vblank_during_wait) {
                self.vblank();
            }
            return libc::EBUSY;
        }
        self.queued = Some(pf.fb_id);
        0
    }

    fn vblank(&mut self) {
        if let Some(fb) = self.queued.take() {
            self.shown = fb;
            self.sequence += 1;
            let ev = DrmEventVBlank {
                type_: 0x03,
                length: std::mem::size_of::<DrmEventVBlank>() as u32,
                user_data: 0,
                tv_sec: 1,
                tv_usec: self.sequence,
                sequence: self.sequence,
                crtc_id: 2,
            };
            let n = unsafe {
                libc::write(
                    self.events,
                    &ev as *const DrmEventVBlank as *const libc::c_void,
                    std::mem::size_of::<DrmEventVBlank>(),
                )
            };
            assert_eq!(n as usize, std::mem::size_of::<DrmEventVBlank>());
        }
    }
}

struct Rig {
    out: DrmOutput,
    kernel: Rc<RefCell<Kernel>>,
    /// The frame number each slot holds.
    contents: [u64; 2],
    /// The frame number on the screen after each vblank.
    seen: Vec<u64>,
    now: Instant,
}

impl Rig {
    fn new() -> Self {
        let mut fds = [0; 2];
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        let mut out = output(fds[0]);
        out.back_idx = 1; // the first frame (slot 0) was set with SETCRTC: slot 1 is the back buffer
        Rig {
            out,
            kernel: Rc::new(RefCell::new(Kernel { shown: 101, queued: None, events: fds[1], sequence: 0, vblank_during_wait: false })),
            contents: [0, 0],
            seen: vec![0],
            now: Instant::now(),
        }
    }

    fn slot_of(&self, fb: u32) -> usize {
        (fb - 101) as usize
    }

    /// One pass of present_frame's page-flip path; returns whether a frame was drawn.
    fn pass(&mut self, frame: u64) -> bool {
        self.now += Duration::from_millis(17);
        if self.out.flip_pending {
            // the pre-composition wait (no time passes in the model: what is not in the pipe has not come)
            if unsafe { self.out.wait_flip(0) }.is_none() {
                let on = Some(self.kernel.borrow().shown);
                if self.out.flip_overdue(on, self.now) == FlipOverdue::Skip {
                    return false;
                }
            }
        }
        let slot = self.out.back_idx;
        {
            let k = self.kernel.borrow();
            let fb = self.out.framebuffer_id(slot);
            assert_ne!(fb, k.shown, "frame {frame} was drawn into the buffer on the screen");
            assert_ne!(Some(fb), k.queued, "frame {frame} was drawn into the buffer a queued flip is about to show");
        }
        self.contents[slot] = frame;
        let kernel = self.kernel.clone();
        let (errno, _) = unsafe { self.out.queue_page_flip(slot, &mut |pf| kernel.borrow_mut().page_flip(pf)) };
        assert_eq!(errno, 0, "frame {frame}'s flip was refused");
        true
    }

    fn vblank(&mut self) {
        self.kernel.borrow_mut().vblank();
        let shown = self.slot_of(self.kernel.borrow().shown);
        self.seen.push(self.contents[shown]);
    }
}

#[test]
fn bl4409_a_flip_a_vblank_late_never_shows_an_older_frame_or_draws_into_a_buffer_the_display_owns() {
    let mut rig = Rig::new();
    let mut frame = 0;
    let mut late = 0;
    // a window drag: a new frame every pass; every fourth flip completes a vblank late (its event is not there when the
    // next pass waits; it comes while that pass is in the kernel)
    for pass in 0..40 {
        if pass % 4 == 3 {
            late += 1;
            rig.kernel.borrow_mut().vblank_during_wait = true;
        } else {
            rig.vblank();
        }
        if rig.pass(frame + 1) {
            frame += 1;
        }
        if std::mem::take(&mut rig.kernel.borrow_mut().vblank_during_wait) {
            // the late flip comes in now, after the pass
            rig.vblank();
        }
    }
    rig.vblank();
    assert!(late >= 9 && frame >= 30, "the drag ran: {frame} frames, {late} late flips");
    for w in rig.seen.windows(2) {
        assert!(w[1] >= w[0], "the display went back from frame {} to frame {}: {:?}", w[0], w[1], rig.seen);
    }
    assert_eq!(*rig.seen.last().unwrap(), frame, "the last frame drawn reached the screen");
}

#[test]
fn bl4409_a_refused_flip_retried_after_the_late_event_shows_the_frame_just_drawn() {
    let mut rig = Rig::new();
    // frame 1 in slot 1 is queued; the flip is late
    assert!(rig.pass(1));
    // a refused flip (EBUSY) for slot 1 again (a frame drawn where the late flip goes, as the old timeout made it) is
    // retried after the event: it must show slot 1, the frame drawn, not slot 0 (frame 0)
    rig.contents[1] = 2;
    rig.kernel.borrow_mut().vblank_during_wait = true;
    let kernel = rig.kernel.clone();
    let (errno, caught) = unsafe { rig.out.queue_page_flip(1, &mut |pf| kernel.borrow_mut().page_flip(pf)) };
    assert_eq!(errno, 0);
    assert!(caught.is_some(), "the wait caught the late event");
    assert_eq!(rig.kernel.borrow().queued, Some(102), "the retry asked for the slot drawn, not the older one");
    rig.vblank();
    assert_eq!(rig.seen.last(), Some(&2));
    assert_eq!(rig.out.back_idx, 0, "the next frame goes to the other slot");
}

#[test]
fn bl4409_a_flip_whose_event_never_comes_is_given_up_after_a_while_without_stalling_the_desktop() {
    let mut rig = Rig::new();
    assert!(rig.pass(1));
    // the flip is shown but its event is lost: the plane says so, drawing goes on at once into the other slot
    {
        let mut k = rig.kernel.borrow_mut();
        k.shown = k.queued.take().unwrap();
    }
    assert_eq!(rig.out.flip_overdue(Some(102), rig.now), FlipOverdue::Draw);
    assert_eq!(rig.out.back_idx, 0);
    assert!(!rig.out.flip_pending);
    // a flip that stays queued: passes wait (draw nothing) up to FLIP_LOST_AFTER, then draw into the slot not shown
    assert!(rig.pass(2));
    let t0 = rig.now;
    assert_eq!(rig.out.flip_overdue(Some(102), t0), FlipOverdue::Skip);
    assert_eq!(rig.out.flip_overdue(Some(102), t0 + FLIP_LOST_AFTER / 2), FlipOverdue::Skip);
    assert_eq!(rig.out.flip_overdue(Some(102), t0 + FLIP_LOST_AFTER), FlipOverdue::Draw);
    assert_eq!(rig.out.back_idx, 0, "the slot the plane does not show");
    assert!(!rig.out.flip_pending && rig.out.queued_slot.is_none());
}

/// BL9796: input that arrives while the loop waits for a page flip is read at once, and the wait goes on for the flip.
#[test]
fn bl9796_f_the_flip_wait_reads_input_as_it_comes() {
    use std::os::fd::AsRawFd;
    let (flip_r, mut flip_w) = std::os::unix::net::UnixStream::pair().unwrap();
    let (input_r, mut input_w) = std::os::unix::net::UnixStream::pair().unwrap();
    use std::io::{Read, Write};
    input_w.write_all(b"x").unwrap();
    let writer = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(40));
        flip_w.write_all(b"f").unwrap();
        flip_w
    });
    let t = std::time::Instant::now();
    let mut reads = Vec::new();
    let mut input_r2 = input_r.try_clone().unwrap();
    let got = super::wait_readable_reading_input(flip_r.as_raw_fd(), 500, Some(input_r.as_raw_fd()), || {
        let mut b = [0u8; 8];
        let n = input_r2.read(&mut b).unwrap();
        reads.push((t.elapsed(), n));
    });
    let _w = writer.join().unwrap();
    assert!(got, "the flip came");
    assert_eq!(reads.len(), 1, "the input was read once");
    assert!(reads[0].0 < std::time::Duration::from_millis(20), "at once, not after the flip: {:?}", reads[0].0);
    assert!(t.elapsed() >= std::time::Duration::from_millis(35), "and the wait went on for the flip");
    // nothing comes: false at the timeout; an input descriptor that stays readable is not a busy wait
    let (quiet, _keep) = std::os::unix::net::UnixStream::pair().unwrap();
    let (noisy, mut noisy_w) = std::os::unix::net::UnixStream::pair().unwrap();
    noisy_w.write_all(b"never read").unwrap();
    let mut n = 0;
    assert!(!super::wait_readable_reading_input(quiet.as_raw_fd(), 30, Some(noisy.as_raw_fd()), || n += 1));
    assert!(n <= 16, "a descriptor left readable is polled at most 16 times: {n}");
}
