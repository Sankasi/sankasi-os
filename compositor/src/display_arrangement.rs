//! BL2573: the arrangement of an external display that was just plugged in. A new output goes to the right of the others at its native
//! resolution and matching scale (`output_hotplug::apply`); this module identifies it by its EDID (vendor and model), keeps the proposal
//! until the user confirms it, and says when it must be reverted. The proposal shows as a preview toast ("Keep Changes", "Revert", a countdown) for the
//! whole [`REVERT_AFTER`] (docs/design/sysui-gpu-hotplug-storage.md section 2.5: the countdown runs from 15 and a pointer interaction with a button resets it);
//! an unconfirmed arrangement is reverted when the countdown ends (single output again, toast dismissed). The row's "5 seconds" is the design spec's
//! 15 second toast. [`Arrangement::preview`], [`Arrangement::keep`], [`Arrangement::revert`], [`Arrangement::interact`] and [`Arrangement::due`]
//! are the API the drawing and the input use (shell/sysui.rs).
use std::time::{Duration, Instant};

/// An unconfirmed arrangement is reverted this long after it was proposed.
pub const REVERT_AFTER: Duration = Duration::from_secs(15);
/// The toast, logical px.
pub const TOAST_SIZE: (u32, u32) = (400, 200);
pub const KEEP_LABEL: &str = "Keep Changes";
pub const REVERT_LABEL: &str = "Revert";

/// A display as its EDID names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayIdent {
    /// The three-letter PNP manufacturer id ("DEL", "SAM").
    pub vendor: String,
    /// The product name from the monitor-name descriptor, or the product code in hex when there is none ("0x4142").
    pub model: String,
    pub product_code: u16,
    pub serial: u32,
}

impl DisplayIdent {
    /// "DEL DELL U2720Q": what the toast calls the display.
    pub fn label(&self) -> String {
        format!("{} {}", self.vendor, self.model).trim().to_string()
    }
}

/// Read the vendor and model from the base block of an EDID. None for a blob that is not an EDID (header, length) or whose id is not three letters.
pub fn identify(edid: &[u8]) -> Option<DisplayIdent> {
    const HEADER: [u8; 8] = [0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0];
    if edid.len() < 128 || edid[..8] != HEADER {
        return None;
    }
    // bytes 8-9: big-endian, 0 + three 5-bit letters (1 = A)
    let m = u16::from_be_bytes([edid[8], edid[9]]);
    let letter = |v: u16| ((v & 0x1f) as u8).checked_sub(1).filter(|n| *n < 26).map(|n| (b'A' + n) as char);
    let vendor: String = [letter(m >> 10)?, letter(m >> 5)?, letter(m)?].iter().collect();
    let product_code = u16::from_le_bytes([edid[10], edid[11]]);
    let serial = u32::from_le_bytes([edid[12], edid[13], edid[14], edid[15]]);
    // four 18-byte descriptors from byte 54: a monitor-name descriptor is 00 00 00 FC 00 then up to 13 characters ended by a newline
    let name = (0..4).map(|i| &edid[54 + 18 * i..72 + 18 * i]).find(|d| d[..3] == [0, 0, 0] && d[3] == 0xfc).map(|d| {
        let text = &d[5..18];
        let end = text.iter().position(|b| *b == 0x0a).unwrap_or(text.len());
        String::from_utf8_lossy(&text[..end]).trim().to_string()
    });
    let model = name.filter(|n| !n.is_empty()).unwrap_or_else(|| format!("0x{product_code:04x}"));
    Some(DisplayIdent { vendor, model, product_code, serial })
}

/// One output in the previewed layout, logical px.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub primary: bool,
    /// The output that was just plugged in.
    pub new: bool,
}

/// What the toast shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Preview {
    pub display: DisplayIdent,
    pub places: Vec<Place>,
    pub revert_in_ms: u64,
}

#[derive(Debug, Clone)]
struct Pending {
    output: String,
    display: DisplayIdent,
    proposed_at: Instant,
}

/// The pending proposal, if any (one at a time: a newer connection replaces an unconfirmed one, which is kept).
#[derive(Debug, Default, Clone)]
pub struct Arrangement {
    pending: Option<Pending>,
}

impl Arrangement {
    /// A new output was placed at `now`: start the proposal. An output that cannot be identified is named by its connector.
    pub fn propose(&mut self, output: &str, display: Option<DisplayIdent>, now: Instant) {
        let display = display.unwrap_or_else(|| DisplayIdent { vendor: String::new(), model: output.to_string(), product_code: 0, serial: 0 });
        self.pending = Some(Pending { output: output.to_string(), display, proposed_at: now });
    }

    /// A pointer interaction with a button: the countdown starts again from 15 s.
    pub fn interact(&mut self, now: Instant) {
        if let Some(p) = self.pending.as_mut() {
            p.proposed_at = now;
        }
    }

    /// How long the countdown has run.
    pub fn age(&self, now: Instant) -> Duration {
        self.pending.as_ref().map_or(Duration::ZERO, |p| now.saturating_duration_since(p.proposed_at))
    }

    /// "Keep Changes": the arrangement stays, the toast is dismissed.
    pub fn keep(&mut self) -> bool {
        let had = self.pending.take().is_some();
        if had {
            crate::live_regions::dismiss();
        }
        had
    }

    /// "Revert": returns the output to take away again, the toast is dismissed. The caller removes it from the desktop.
    pub fn revert(&mut self) -> Option<String> {
        let out = self.pending.take().map(|p| p.output);
        if out.is_some() {
            crate::live_regions::dismiss();
        }
        out
    }

    /// The output to revert now because nothing confirmed the arrangement within [`REVERT_AFTER`]; the proposal is over when it is returned.
    pub fn due(&mut self, now: Instant) -> Option<String> {
        if self.pending.as_ref().is_some_and(|p| now.saturating_duration_since(p.proposed_at) >= REVERT_AFTER) {
            return self.revert();
        }
        None
    }

    /// The output that is still unconfirmed.
    pub fn pending_output(&self) -> Option<&str> {
        self.pending.as_ref().map(|p| p.output.as_str())
    }

    /// The preview toast at `now` over the live layout: None when there is no proposal.
    pub fn preview(&self, outputs: &[crate::state::OutputInfo], now: Instant) -> Option<Preview> {
        let p = self.pending.as_ref()?;
        let age = now.saturating_duration_since(p.proposed_at);
        let mut places: Vec<Place> = outputs
            .iter()
            .map(|o| {
                let (w, h) = o.config.logical_size();
                Place { name: o.config.name.clone(), x: o.position.0, y: o.position.1, width: w, height: h, scale: o.config.scale, primary: o.primary, new: o.config.name == p.output }
            })
            .collect();
        places.sort_by_key(|pl| (pl.x, pl.y));
        Some(Preview {
            display: p.display.clone(),
            places,
            revert_in_ms: REVERT_AFTER.saturating_sub(age).as_millis() as u64,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{CompositorState, OutputConfig};

    /// A 128-byte base EDID: vendor "DEL" (0x10AC), product 0xA0C5, serial 1, and the name "DELL U2720Q".
    pub(crate) fn dell_edid() -> Vec<u8> {
        let mut e = vec![0u8; 128];
        e[..8].copy_from_slice(&[0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0]);
        let id = ((b'D' - b'A' + 1) as u16) << 10 | ((b'E' - b'A' + 1) as u16) << 5 | (b'L' - b'A' + 1) as u16;
        e[8..10].copy_from_slice(&id.to_be_bytes());
        e[10..12].copy_from_slice(&0xA0C5u16.to_le_bytes());
        e[12..16].copy_from_slice(&1u32.to_le_bytes());
        let d = 54 + 18; // the second descriptor
        e[d + 3] = 0xfc;
        let name = b"DELL U2720Q\n";
        e[d + 5..d + 5 + name.len()].copy_from_slice(name);
        e
    }

    #[test]
    fn the_edid_names_the_vendor_and_the_model() {
        let id = identify(&dell_edid()).unwrap();
        assert_eq!((id.vendor.as_str(), id.model.as_str(), id.product_code, id.serial), ("DEL", "DELL U2720Q", 0xA0C5, 1));
        assert_eq!(id.label(), "DEL DELL U2720Q");
    }

    #[test]
    fn a_display_without_a_name_descriptor_is_named_by_its_product_code() {
        let mut e = dell_edid();
        e[54 + 18 + 3] = 0x10;
        assert_eq!(identify(&e).unwrap().model, "0xa0c5");
    }

    #[test]
    fn what_is_not_an_edid_is_not_identified() {
        assert!(identify(&[]).is_none());
        assert!(identify(&[0u8; 128]).is_none(), "no header");
        let mut e = dell_edid();
        e[8] = 0;
        e[9] = 0;
        assert!(identify(&e).is_none(), "no letters in the manufacturer id");
    }

    fn two_outputs() -> CompositorState {
        let mut s = CompositorState::new(OutputConfig { name: "HDMI-A-1".into(), physical_size: (1920, 1080), scale: 1.0, refresh_hz: 60, ..Default::default() });
        s.register_secondary_output(OutputConfig { name: "HDMI-A-2".into(), physical_size: (2560, 1440), scale: 1.5, refresh_hz: 60, ..Default::default() }, (1920, 0));
        s
    }

    #[test]
    fn the_preview_lays_the_new_output_to_the_right_of_the_primary_and_marks_it() {
        let s = two_outputs();
        let mut a = Arrangement::default();
        let t0 = Instant::now();
        a.propose("HDMI-A-2", identify(&dell_edid()), t0);
        let p = a.preview(&s.outputs, t0).unwrap();
        assert_eq!(p.display.label(), "DEL DELL U2720Q");
        assert_eq!(p.places.len(), 2);
        assert!(p.places[0].primary && !p.places[0].new && p.places[0].x == 0);
        let n = &p.places[1];
        assert!(n.new && n.x == 1920 && n.scale == 1.5 && (n.width, n.height) == (1707, 960), "{n:?}");
        assert_eq!(p.revert_in_ms, 15_000);
    }

    #[test]
    fn the_countdown_runs_fifteen_seconds_and_an_unconfirmed_arrangement_reverts_when_it_ends() {
        let s = two_outputs();
        let mut a = Arrangement::default();
        let t0 = Instant::now();
        a.propose("HDMI-A-2", None, t0);
        let p = a.preview(&s.outputs, t0 + Duration::from_secs(5)).unwrap();
        assert_eq!(p.revert_in_ms, 10_000, "the toast stays up for the whole countdown");
        assert_eq!(p.display.label(), "HDMI-A-2", "an unidentified display is named by its connector: {:?}", p.display);
        assert_eq!(a.due(t0 + Duration::from_millis(14_999)), None);
        assert_eq!(a.due(t0 + Duration::from_secs(15)).as_deref(), Some("HDMI-A-2"));
        assert!(a.preview(&s.outputs, t0 + Duration::from_secs(16)).is_none(), "the toast is dismissed with the revert");
        assert_eq!(a.due(t0 + Duration::from_secs(60)), None, "reverted once");
    }

    #[test]
    fn an_interaction_with_a_button_starts_the_countdown_again() {
        let mut a = Arrangement::default();
        let t0 = Instant::now();
        a.propose("DP-1", None, t0);
        a.interact(t0 + Duration::from_secs(10));
        assert_eq!(a.due(t0 + Duration::from_secs(20)), None, "10 s after the reset, not 20 after the start");
        assert_eq!(a.due(t0 + Duration::from_secs(25)).as_deref(), Some("DP-1"));
    }

    #[test]
    fn keep_confirms_and_revert_returns_the_output_to_remove() {
        let mut a = Arrangement::default();
        let t0 = Instant::now();
        a.propose("DP-1", None, t0);
        assert!(a.keep());
        assert_eq!(a.due(t0 + Duration::from_secs(20)), None, "confirmed: nothing to revert");
        assert!(!a.keep());
        a.propose("DP-2", None, t0);
        assert_eq!(a.revert().as_deref(), Some("DP-2"));
        assert_eq!(a.pending_output(), None);
    }
}
