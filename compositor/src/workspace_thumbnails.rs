//! BL548: on-demand, damage-cached workspace images for the trusted native bar.
use crate::state::{CompositorState, OutputId};
use base64::Engine;
use std::{
    cell::RefCell,
    collections::HashMap,
    hash::{Hash, Hasher},
    sync::{mpsc, Mutex},
    time::Duration,
};
// BL4507: 192×108 matches the 16:9 output aspect (1920×1080) and provides sharp
// previews at @2x (the bar displays tiles at 124×70 logical → 248×140 physical,
// so 192×108 is a ~1.3× source that avoids the previous 3.4× upscale from 64×40).
pub const WIDTH: u32 = 192;
pub const HEIGHT: u32 = 108;
pub const MAX_WORKSPACES: usize = 128;
type Request = (Option<OutputId>, mpsc::SyncSender<String>);
static REQUESTS: Mutex<Vec<Request>> = Mutex::new(Vec::new());
thread_local! { static CACHE:RefCell<HashMap<Option<OutputId>,(u64,String)>>=RefCell::new(HashMap::new()); }

/// Called by the launch-socket worker; pixels are read only on the compositor thread.
pub fn request(line: &str, trusted: bool) -> String {
    if !trusted {
        return "error workspace images require a trusted shell client".into();
    }
    let words: Vec<_> = line.split_whitespace().collect();
    let output = match words.as_slice() {
        ["ws-thumbs"] => None,
        ["ws-thumbs", slot] => match slot.parse() {
            Ok(slot) => Some(slot),
            Err(_) => return "error invalid output".into(),
        },
        _ => return "error malformed thumbnail request".into(),
    };
    let output = match output {
        Some(slot) => match crate::output_workspaces::output_id_for_slot(slot) {
            Some(id) => Some(id),
            None => return "error unknown output".into(),
        },
        None => None,
    };
    let (send, receive) = mpsc::sync_channel(1);
    {
        let mut q = REQUESTS.lock().unwrap();
        if q.len() >= 8 {
            return "error thumbnail requests busy".into();
        }
        q.push((output, send));
    }
    receive
        .recv_timeout(Duration::from_millis(750))
        .unwrap_or_else(|_| "error thumbnail request timed out".into())
}

pub fn tick(state: &CompositorState) {
    let requests = std::mem::take(&mut *REQUESTS.lock().unwrap());
    for (slot, reply) in requests {
        let output = match slot {
            Some(id) => match state.outputs.iter().position(|o| o.id == id && o.active) {
                Some(i) => i,
                None => {
                    let _ = reply.send("error unknown output".into());
                    continue;
                }
            },
            None => 0,
        };
        let Some(out) = state.outputs.get(output).filter(|o| o.active) else {
            let _ = reply.send("error unknown output".into());
            continue;
        };
        let ids = if slot.is_some() {
            crate::output_workspaces::snapshot(state, output)
                .map(|s| s.ids)
                .unwrap_or_default()
        } else {
            (0..state.pane.workspaces().len()).collect()
        };
        if ids.is_empty() || ids.len() > MAX_WORKSPACES {
            let _ = reply.send("error unsupported workspace count".into());
            continue;
        }
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        (
            out.id.0,
            out.position,
            out.config.logical_size(),
            &ids,
            locked(state),
            crate::shell::ground_colour(state),
        )
            .hash(&mut hash);
        for id in crate::windows::stacking_order(state) {
            let Some(w) = state.windows.get(&id) else {
                continue;
            };
            if crate::output_workspaces::window_output(state, id) != output {
                continue;
            }
            let g = w.geometry;
            (
                id.0,
                crate::windows::window_workspace(state, id),
                g.x,
                g.y,
                g.width,
                g.height,
                w.client_seq,
                w.minimized || state.layout.is_hidden(id),
                w.protection as u8,
                crate::window_opacity::for_window(state, id).to_bits(),
                w.client_dest,
            )
                .hash(&mut hash);
        }
        let key = hash.finish();
        let answer = CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            if let Some((_, answer)) = cache.get(&slot).filter(|(old, _)| *old == key) {
                return answer.clone();
            }
            let bytes: Vec<_> = ids.iter().flat_map(|i| render(state, output, *i)).collect();
            let answer = format!(
                "ok {} {}",
                ids.len(),
                base64::engine::general_purpose::STANDARD.encode(bytes)
            );
            // The number of active monitors is small; bound cached responses after hotplug churn.
            if cache.len() >= 16 {
                cache.clear();
            }
            cache.insert(slot, (key, answer.clone()));
            answer
        });
        let _ = reply.send(answer);
    }
}
fn locked(state: &CompositorState) -> bool {
    crate::session::idle_lock::is_locked(state)
        || state.session_lock_state != crate::state::SessionLockState::Unlocked
}
/// Paint actual premultiplied client pixels into the output's logical viewport.
pub fn render(state: &CompositorState, output: usize, workspace: usize) -> Vec<u8> {
    let mut image = crate::shell::ground_colour(state).repeat((WIDTH * HEIGHT) as usize);
    if locked(state) {
        return image;
    }
    let Some(out) = state.outputs.get(output).filter(|o| o.active) else {
        return image;
    };
    let (ow, oh) = out.config.logical_size();
    if ow == 0 || oh == 0 {
        return image;
    }
    for id in crate::windows::stacking_order(state) {
        let Some(w) = state
            .windows
            .get(&id)
            .filter(|w| !w.minimized && !state.layout.is_hidden(id))
        else {
            continue;
        };
        if crate::windows::window_workspace(state, id) != workspace
            || crate::output_workspaces::window_output(state, id) != output
        {
            continue;
        }
        let g = w.geometry;
        if g.width == 0 || g.height == 0 {
            continue;
        }
        let Some(cp) = crate::or10::guarded_window_pixels(state, w, crate::or10::CaptureRequester::WorkspaceThumbnail) else {
            continue;
        };
        if cp.width == 0
            || cp.height == 0
            || cp.pixels.len() != (cp.width as usize * cp.height as usize * 4)
        {
            continue;
        }
        let opacity = crate::window_opacity::for_window(state, id);
        for y in 0..HEIGHT {
            let ly = (y as f64 + 0.5) * oh as f64 / HEIGHT as f64 + out.position.1 as f64;
            if ly < g.y as f64 || ly >= g.y as f64 + g.height as f64 {
                continue;
            }
            let sy = (((ly - g.y as f64) * cp.height as f64 / g.height as f64) as u32)
                .min(cp.height - 1);
            for x in 0..WIDTH {
                let lx = (x as f64 + 0.5) * ow as f64 / WIDTH as f64 + out.position.0 as f64;
                if lx < g.x as f64 || lx >= g.x as f64 + g.width as f64 {
                    continue;
                }
                let sx = (((lx - g.x as f64) * cp.width as f64 / g.width as f64) as u32)
                    .min(cp.width - 1);
                let source = ((sy * cp.width + sx) * 4) as usize;
                let dest = ((y * WIDTH + x) * 4) as usize;
                let alpha = cp.pixels[source + 3] as f64 / 255.0 * opacity;
                for c in 0..3 {
                    image[dest + c] = (cp.pixels[source + c] as f64 * opacity
                        + image[dest + c] as f64 * (1.0 - alpha))
                        .round()
                        .clamp(0.0, 255.0) as u8;
                }
                image[dest + 3] = 255;
            }
        }
    }
    image
}
