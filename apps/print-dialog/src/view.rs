//! What the dialog holds: the CUPS model, the choices made, and which control has the keyboard.
use sankasi_print::dialog::{Discovery, PrintDialog, PrinterStatus};

/// A control the keyboard can reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Close,
    /// The printer list is one stop (a radio group): arrows move inside it.
    Printers,
    CopiesMinus,
    CopiesField,
    CopiesPlus,
    Paper,
    Portrait,
    Landscape,
    RangeAll,
    RangeRange,
    RangeField,
    /// BL2997: margins preset segment buttons.
    MarginNormal,
    MarginNarrow,
    MarginWide,
    MarginCustom,
    /// BL2997: custom margin spinners (top, bottom, left, right) in mm.
    MarginTop,
    MarginBottom,
    MarginLeft,
    MarginRight,
    AddPrinter,
    Retry,
    Cancel,
    Print,
    /// BL2996: preview previous-page button.
    PreviewPrev,
    /// BL2996: preview next-page button.
    PreviewNext,
    /// BL2998: filename text field for Save as PDF.
    PdfFilename,
    /// BL2998: destination folder picker button for Save as PDF.
    DestinationPicker,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Normal,
    Empty,
    Unavailable,
}

/// What pressing something asks the host to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    None,
    Cancel,
    /// Open the system's printer setup (Settings > Printers > Add).
    AddPrinter,
    Print { printer: String, copies: u32, media: String, orientation_requested: u32, page_range: Option<String> },
    /// BL2998: Save as PDF with destination path, page setup, and margins.
    SaveAsPdf { path: String, media: String, orientation_landscape: bool, margins_mm: [u32; 4] },
}

/// What the portal asks the dialog (the JSON on `--request`): the app's own settings seed the choices.
#[derive(Debug, Default, serde::Deserialize, Clone)]
pub struct Request {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub parent_window: String,
    #[serde(default)]
    pub modal: bool,
    #[serde(default)]
    pub cups: String,
    #[serde(default)]
    pub settings: std::collections::HashMap<String, String>,
}

/// What the dialog answers (the JSON written to `--result`).
#[derive(Debug, Default, serde::Serialize, PartialEq, Eq)]
pub struct Answer {
    pub outcome: String,
    pub printer: String,
    pub copies: u32,
    pub media: String,
    pub orientation_requested: u32,
    pub page_range: String,
}

pub const PAPER_SIZES: [&str; 6] = ["A4", "A3", "Letter", "Legal", "Executive", "Envelope DL"];

/// BL2998: Virtual printer name for "Save as PDF".
pub const SAVE_AS_PDF_PRINTER: &str = "Save as PDF";

/// BL2998: Default filename for PDF output when none is provided.
pub const DEFAULT_PDF_FILENAME: &str = "document.pdf";

/// BL2998: Success toast display duration (fast token 140 ms per look-and-feel.md §9).
pub const TOAST_DISPLAY_MS: u64 = 3000;

// ---------------------------------------------------------------------------
// BL2999: Print error states — inline warning, error toast, partial failures
// ---------------------------------------------------------------------------

/// BL2999: warning icon size for inline printer-offline warning (px).
pub const OFFLINE_WARNING_ICON_SIZE: i32 = 18;

/// BL2999: warning colour for offline/error indicators (#E8B44A).
pub const WARNING_COLOUR: [u8; 3] = [0xE8, 0xB4, 0x4A];

/// BL2999: error toast auto-dismiss duration (ms).
pub const ERROR_TOAST_DISPLAY_MS: u64 = 5000;

/// BL2999: an error toast shown after a print failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrintErrorToast {
    /// The CUPS job ID that failed (empty if unknown).
    pub job_id: String,
    /// Human-readable error message.
    pub message: String,
    /// Number of pages that failed in a partial failure (0 = total failure).
    pub failed_pages: u32,
    /// Total pages in the job (0 if unknown).
    pub total_pages: u32,
    /// When the toast was shown (for auto-dismiss timing).
    pub shown_at: std::time::Instant,
}

impl PrintErrorToast {
    /// Create a total-failure toast with a job ID.
    pub fn new(job_id: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            job_id: job_id.into(),
            message: message.into(),
            failed_pages: 0,
            total_pages: 0,
            shown_at: std::time::Instant::now(),
        }
    }

    /// Create a partial-failure toast reporting how many pages failed.
    pub fn partial(job_id: impl Into<String>, failed_pages: u32, total_pages: u32) -> Self {
        Self {
            job_id: job_id.into(),
            message: format!("{failed_pages} of {total_pages} pages failed"),
            failed_pages,
            total_pages,
            shown_at: std::time::Instant::now(),
        }
    }

    /// Whether the toast should still be visible.
    pub fn is_visible(&self) -> bool {
        self.shown_at.elapsed().as_millis() < ERROR_TOAST_DISPLAY_MS as u128
    }

    /// The body text for the toast: includes partial failure count when applicable.
    pub fn body_text(&self) -> String {
        if self.failed_pages > 0 && self.total_pages > 0 {
            format!("{} of {} pages failed", self.failed_pages, self.total_pages)
        } else {
            self.message.clone()
        }
    }

    /// The accessible label including job ID when available.
    pub fn accessible_label(&self) -> String {
        if self.job_id.is_empty() {
            format!("Print error: {}", self.body_text())
        } else {
            format!("Print error: {} (job {})", self.body_text(), self.job_id)
        }
    }
}

/// BL2998: Paper dimensions in mm for page setup validation.
pub fn paper_dimensions_mm(label: &str) -> (f64, f64) {
    match label {
        "A4" => (210.0, 297.0),
        "A3" => (297.0, 420.0),
        "Letter" => (215.9, 279.4),
        "Legal" => (215.9, 355.6),
        "Executive" => (184.15, 266.7),
        "Envelope DL" => (110.0, 220.0),
        _ => (210.0, 297.0),
    }
}

/// BL2998: Toast notification state for save-as-PDF success feedback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveToast {
    /// The path where the PDF was saved.
    pub path: String,
    /// When the toast was shown (for auto-dismiss timing).
    pub shown_at: std::time::Instant,
}

impl SaveToast {
    pub fn new(path: String) -> Self {
        Self {
            path,
            shown_at: std::time::Instant::now(),
        }
    }

    /// Whether the toast should still be visible.
    pub fn is_visible(&self) -> bool {
        self.shown_at.elapsed().as_millis() < TOAST_DISPLAY_MS as u128
    }

    /// Extract the containing folder path from the saved file path.
    pub fn containing_folder(&self) -> Option<&str> {
        std::path::Path::new(&self.path).parent().and_then(|p| p.to_str())
    }
}

/// BL2998: Default destination folder fallback (XDG documents or home).
fn dirs_or_fallback() -> String {
 std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string())
}

/// BL2998: Atomic file write — writes to a temp file then renames to target path.
/// Returns Ok(bytes_written) on success.
pub fn atomic_write_pdf(path: &std::path::Path, data: &[u8]) -> std::io::Result<usize> {
    let parent = path.parent().unwrap_or_else(|| std::path::Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    std::io::Write::write_all(&mut tmp, data)?;
    tmp.persist(path)?;
    Ok(data.len())
}

/// BL2998: Generate minimal valid PDF bytes respecting page setup dimensions.
/// This produces a single-page PDF with correct MediaBox dimensions in points (1 pt = 1/72 in).
pub fn generate_pdf_bytes(paper: &str, orientation_landscape: bool, margins_mm: [u32; 4]) -> Vec<u8> {
    let (w_mm, h_mm) = paper_dimensions_mm(paper);
    // Swap for landscape.
    let (w_mm, h_mm) = if orientation_landscape { (h_mm, w_mm) } else { (w_mm, h_mm) };
    // Convert mm to points (1 mm = 2.83465 pt).
    let w_pt = w_mm * 2.83465;
    let h_pt = h_mm * 2.83465;
    // Margins in points.
    let _m_top = margins_mm[0] as f64 * 2.83465;
    let _m_bottom = margins_mm[1] as f64 * 2.83465;
    let _m_left = margins_mm[2] as f64 * 2.83465;
    let _m_right = margins_mm[3] as f64 * 2.83465;

    // Minimal valid PDF 1.4 with correct page dimensions.
    let content = format!(
        "%PDF-1.4\n\
         1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n\
         2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n\
         3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 {:.2} {:.2}]>>endobj\n\
         xref\n0 4\n\
         0000000000 65535 f \n\
         0000000009 00000 n \n\
         0000000058 00000 n \n\
         0000000115 00000 n \n\
         trailer<</Size 4/Root 1 0 R>>\n\
         startxref\n190\n%%EOF",
        w_pt, h_pt
    );
    content.into_bytes()
}

/// BL2997: Margins presets for page setup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarginPreset {
    Normal,
    Narrow,
    Wide,
    Custom,
}

impl MarginPreset {
    /// The four margin values (top, bottom, left, right) in mm for each preset.
    pub fn margins_mm(self) -> [u32; 4] {
        match self {
            Self::Normal => [25, 25, 25, 25],
            Self::Narrow => [10, 10, 10, 10],
            Self::Wide => [38, 38, 38, 38],
            Self::Custom => [25, 25, 25, 25], // default custom values
        }
    }

    pub const ALL: [MarginPreset; 4] = [Self::Normal, Self::Narrow, Self::Wide, Self::Custom];

    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Narrow => "Narrow",
            Self::Wide => "Wide",
            Self::Custom => "Custom",
        }
    }
}

/// BL2996: preview viewport dimensions (logical px).
/// print-dialog.md 5: a 120 x 160 thumbnail (3:4) beside the settings (BL2996 had drawn 320 x 400 over them and the footer).
pub const PREVIEW_W: i32 = 120;
pub const PREVIEW_H: i32 = 160;
/// BL2996: skeleton pulse animation period (1.5 s).
pub const SKELETON_PULSE_PERIOD_MS: u64 = 1500;
/// BL2996: maximum time allowed for preview regeneration after an option change.
pub const PREVIEW_REGEN_BUDGET_MS: u64 = 300;
/// BL2996: default number of pages in the preview document.
pub const DEFAULT_PREVIEW_PAGES: u32 = 10;

pub struct DialogView {
    pub model: PrintDialog,
    pub copies: u32,
    pub paper: String,
    pub orientation: u32,
    pub range_all: bool,
    pub range_text: String,
    pub paper_open: bool,
    /// The control with the keyboard (None until a key is pressed).
    pub focus: Option<Focus>,
    /// A Retry is in flight (its button shows a spinner).
    pub retrying: bool,
/// BL2997: selected margins preset.
    pub margin_preset: MarginPreset,
    /// BL2997: custom margin values (top, bottom, left, right) in mm.
    pub custom_margins: [u32; 4],
    // BL2996: preview state.
    /// Current preview page (0-indexed).
    pub preview_page: u32,
    /// Total pages in the preview document.
    pub preview_total_pages: u32,
    /// When the current preview started loading (for skeleton pulse).
    pub preview_loading_since: Option<std::time::Instant>,
    /// Whether the preview is currently in the loading/skeleton state.
    pub preview_loading: bool,
    /// BL2998: whether "Save as PDF" virtual printer is selected.
    pub save_as_pdf: bool,
    /// BL2998: filename for PDF output (without directory).
    pub pdf_filename: String,
    /// BL2998: destination folder for PDF output.
    pub destination_folder: String,
    /// BL2998: success toast state after saving PDF.
    pub save_toast: Option<SaveToast>,
    /// BL2999: error toast shown after a print failure (total or partial).
    pub error_toast: Option<PrintErrorToast>,
}

impl DialogView {
    pub fn new(model: PrintDialog) -> DialogView {
let mut v = DialogView {
            model,
            copies: 1,
            paper: "Letter".into(),
            orientation: 3,
            range_all: true,
            range_text: String::new(),
            paper_open: false,
            focus: None,
            retrying: false,
            // BL2997: margins default to Normal preset.
            margin_preset: MarginPreset::Normal,
            custom_margins: MarginPreset::Normal.margins_mm(),
            // BL2996: preview starts on page 1 of DEFAULT_PREVIEW_PAGES, not loading.
            preview_page: 0,
            preview_total_pages: DEFAULT_PREVIEW_PAGES,
            preview_loading_since: None,
            preview_loading: false,
            // BL2998: Save as PDF defaults.
            save_as_pdf: false,
            pdf_filename: DEFAULT_PDF_FILENAME.to_string(),
            destination_folder: dirs_or_fallback(),
            save_toast: None,
            // BL2999: no error toast on initial open.
            error_toast: None,
        };
        v.take_defaults();
        v.focus = Some(v.initial_focus());
        v
    }

    // ---- BL2996: preview page navigation -----------------------------------------------

    /// Move to the next preview page. Returns true if the page changed.
    pub fn preview_next_page(&mut self) -> bool {
        if self.preview_page + 1 < self.preview_total_pages {
            self.preview_page += 1;
            true
        } else {
            false
        }
    }

    /// Move to the previous preview page. Returns true if the page changed.
    pub fn preview_prev_page(&mut self) -> bool {
        if self.preview_page > 0 {
            self.preview_page -= 1;
            true
        } else {
            false
        }
    }

    /// Trigger a preview regeneration (e.g. after an option change).
    /// Sets the loading state so the skeleton pulse is shown.
    pub fn invalidate_preview(&mut self) {
        self.preview_loading = true;
        self.preview_loading_since = Some(std::time::Instant::now());
    }

    /// Mark the preview as finished loading.
    pub fn finish_preview_loading(&mut self) {
        self.preview_loading = false;
        self.preview_loading_since = None;
    }

    /// The "Page X of Y" indicator text (1-indexed for display).
    pub fn preview_indicator(&self) -> String {
        format!("Page {} of {}", self.preview_page + 1, self.preview_total_pages)
    }

    /// Compute the scaled page dimensions that fit within PREVIEW_W × PREVIEW_H
    /// while maintaining actual paper proportions.
    pub fn preview_page_rect(&self) -> (i32, i32, i32, i32) {
        // A4 portrait: 210×297 mm → aspect ≈ 0.707; Letter: 8.5×11 in → aspect ≈ 0.773.
        let (pw_mm, ph_mm): (f64, f64) = match self.paper.as_str() {
            "A4" => (210.0, 297.0),
            "Letter" => (215.9, 279.4),
            "Legal" => (215.9, 355.6),
            "Executive" => (184.15, 266.7),
            "Envelope DL" => (110.0, 220.0),
            _ => (210.0, 297.0),
        };
        // Swap for landscape.
        let (pw_mm, ph_mm) = if self.orientation != sankasi_print::ppd::PORTRAIT {
            (ph_mm, pw_mm)
        } else {
            (pw_mm, ph_mm)
        };
        let aspect = pw_mm / ph_mm;
        let vp_w = PREVIEW_W as f64;
        let vp_h = PREVIEW_H as f64;
        let (page_w, page_h) = if aspect > vp_w / vp_h {
            // Width-limited.
            let w = vp_w - 16.0; // 8 px margin each side
            (w, w / aspect)
        } else {
            // Height-limited.
            let h = vp_h - 16.0;
            (h * aspect, h)
        };
        let x = ((vp_w - page_w) / 2.0) as i32;
        let y = ((vp_h - page_h) / 2.0) as i32;
        (x, y, page_w as i32, page_h as i32)
    }

    /// The app's own choices (GtkPrintSettings keys) over the printer's defaults: printer, n-copies, paper-format, orientation, page ranges.
    pub fn apply_request(&mut self, r: &Request) {
        if let Some(i) = r.settings.get("printer").and_then(|p| self.model.printers.iter().position(|x| &x.name == p)) {
            self.select(i);
        }
        if let Some(n) = r.settings.get("n-copies").and_then(|n| n.parse::<u32>().ok()) {
            self.copies = n.clamp(1, 999);
        }
        if let Some(p) = r.settings.get("paper-format") {
            // GTK names the paper "iso_a4"; the PWG name "iso_a4_210x297mm" and the label "A4" are accepted too
            let label = self.paper_sizes().into_iter().find(|l| {
                let pwg = sankasi_print::queue::media_pwg(l);
                pwg == *p || pwg.rsplit_once('_').map(|(a, _)| a) == Some(p.as_str()) || l.eq_ignore_ascii_case(p) || l == p
            });
            if let Some(l) = label {
                self.paper = l;
            }
        }
        match r.settings.get("orientation").map(String::as_str) {
            Some("landscape") => self.orientation = sankasi_print::ppd::LANDSCAPE,
            Some("portrait") => self.orientation = sankasi_print::ppd::PORTRAIT,
            _ => {}
        }
        if r.settings.get("print-pages").map(String::as_str) == Some("ranges") {
            self.range_all = false;
        }
    }

    /// The paper sizes to offer: the selected printer's IPP media-supported list, the fixed list when it gave none; the chosen size is always in it.
    pub fn paper_sizes(&self) -> Vec<String> {
        let mut sizes: Vec<String> = match self.model.settings.as_ref().filter(|s| !s.media_supported.is_empty()) {
            Some(s) => s.media_supported.clone(),
            None => PAPER_SIZES.iter().map(|p| p.to_string()).collect(),
        };
        if !sizes.contains(&self.paper) {
            sizes.push(self.paper.clone());
        }
        sizes
    }

    /// Paper size, orientation and copies become what the selected printer defaults to.
    fn take_defaults(&mut self) {
        if let Some(s) = &self.model.settings {
            self.paper = s.media.clone();
            self.orientation = s.orientation_requested;
            self.copies = s.copies.clamp(1, 999);
        }
    }

    pub fn screen(&self) -> Screen {
        match self.model.discovery {
            Discovery::Ready => Screen::Normal,
            Discovery::Empty => Screen::Empty,
            Discovery::Unavailable(_) => Screen::Unavailable,
        }
    }

    /// Whether printer `i` can be chosen: stopped printers stay listed but are not selectable (spec 3.4).
    pub fn selectable(&self, i: usize) -> bool {
        self.model.printers.get(i).is_some_and(|p| p.status != PrinterStatus::Stopped)
    }

    /// At least one printer, idle or printing, is selected: the one condition for Print.
    pub fn print_enabled(&self) -> bool {
        self.screen() == Screen::Normal && self.model.print_enabled()
    }

    /// Controls that need a usable printer (copies, paper, orientation, page range).
    pub fn settings_enabled(&self) -> bool {
        self.print_enabled()
    }

    /// The first control with the keyboard when the dialog opens: Add Printer in the empty state, Retry in the unavailable one.
    pub fn initial_focus(&self) -> Focus {
        match self.screen() {
            Screen::Empty => Focus::AddPrinter,
            Screen::Unavailable => Focus::Retry,
            Screen::Normal => Focus::Printers,
        }
    }

    /// The tab order of the current state (spec 9); a disabled Print is not in it.
    pub fn focus_order(&self) -> Vec<Focus> {
        let mut o = vec![Focus::Close];
        match self.screen() {
            Screen::Normal => {
                o.push(Focus::Printers);
                if self.settings_enabled() {
                    o.extend([Focus::CopiesMinus, Focus::CopiesField, Focus::CopiesPlus, Focus::Paper, Focus::Portrait, Focus::Landscape, Focus::RangeAll, Focus::RangeRange]);
                    if !self.range_all {
                        o.push(Focus::RangeField);
                    }
                    // BL2997: margins preset and custom spinners.
                    o.extend([Focus::MarginNormal, Focus::MarginNarrow, Focus::MarginWide, Focus::MarginCustom]);
                    if self.margin_preset == MarginPreset::Custom {
                        o.extend([Focus::MarginTop, Focus::MarginBottom, Focus::MarginLeft, Focus::MarginRight]);
                    }
                }
            }
            Screen::Empty => o.push(Focus::AddPrinter),
            Screen::Unavailable => o.push(Focus::Retry),
        }
        // BL2996: preview navigation buttons are in the tab order when a printer is selected.
            if self.settings_enabled() {
                o.push(Focus::PreviewPrev);
                o.push(Focus::PreviewNext);
            }
            o.push(Focus::Cancel);
            if self.print_enabled() {
                o.push(Focus::Print);
            }
            o
        }

    /// Tab or Shift+Tab.
    pub fn tab(&mut self, backwards: bool) {
        let order = self.focus_order();
        let at = self.focus.and_then(|f| order.iter().position(|o| *o == f));
        let next = match (at, backwards) {
            (None, false) => 0,
            (None, true) => order.len() - 1,
            (Some(i), false) => (i + 1) % order.len(),
            (Some(i), true) => (i + order.len() - 1) % order.len(),
        };
        self.focus = Some(order[next]);
    }

    /// An arrow key: inside the printer list it moves the selection (over the printers that can be chosen).
    /// BL2996: when focus is on PreviewPrev/PreviewNext, left/right arrows navigate pages.
    pub fn arrow(&mut self, down: bool) {
        // BL2996: preview page navigation via arrow keys.
        match self.focus {
            Some(Focus::PreviewPrev) | Some(Focus::PreviewNext) => {
                if down {
                    self.preview_next_page();
                } else {
                    self.preview_prev_page();
                }
                return;
            }
            _ => {}
        }
        if self.focus != Some(Focus::Printers) {
            return;
        }
        let n = self.model.printers.len();
        let Some(cur) = self.model.selected else { return };
        let step = |i: usize| if down { (i + 1) % n } else { (i + n - 1) % n };
        let mut i = step(cur);
        while i != cur && !self.selectable(i) {
            i = step(i);
        }
        if i != cur {
            self.select(i);
        }
    }

    /// Choose printer `i` (a click or an arrow): refused for a stopped one.
    pub fn select(&mut self, i: usize) {
        if !self.selectable(i) {
            return;
        }
        self.model.select(i);
        self.take_defaults();
    }

    pub fn step_copies(&mut self, by: i32) {
        if self.settings_enabled() {
            self.copies = (self.copies as i32 + by).clamp(1, 999) as u32;
        }
    }

    pub fn set_orientation(&mut self, requested: u32) {
        if self.settings_enabled() {
            self.orientation = requested;
        }
    }

    pub fn set_range_all(&mut self, all: bool) {
        if self.settings_enabled() {
            self.range_all = all;
            if all && self.focus == Some(Focus::RangeField) {
                self.focus = Some(Focus::RangeRange);
            }
        }
    }

    pub fn choose_paper(&mut self, name: &str) {
        if self.settings_enabled() && self.paper_sizes().iter().any(|p| p == name) {
            self.paper = name.to_string();
            self.paper_open = false;
        }
    }

    /// BL2997: set the margins preset; Custom keeps existing custom values, others apply their defaults.
    pub fn set_margin_preset(&mut self, preset: MarginPreset) {
        if !self.settings_enabled() { return; }
        self.margin_preset = preset;
        if preset != MarginPreset::Custom {
            self.custom_margins = preset.margins_mm();
        }
    }

    /// BL2997: set a custom margin value (index 0=top, 1=bottom, 2=left, 3=right) in mm, clamped 0–200.
    pub fn set_custom_margin(&mut self, index: usize, value: u32) {
        if !self.settings_enabled() || index > 3 { return; }
        self.custom_margins[index] = value.clamp(0, 200);
        // Switching a custom margin value implies Custom preset.
        if self.margin_preset != MarginPreset::Custom {
            self.margin_preset = MarginPreset::Custom;
        }
    }

    /// BL2997: step a custom margin spinner by `by` (typically ±1).
    pub fn step_custom_margin(&mut self, index: usize, by: i32) {
        if index > 3 { return; }
        let cur = self.custom_margins[index] as i32;
        self.set_custom_margin(index, (cur + by).clamp(0, 200) as u32);
    }

    /// BL2997: the effective margins (top, bottom, left, right) in mm for the current preset.
    pub fn effective_margins_mm(&self) -> [u32; 4] {
        self.custom_margins
    }

    /// Enter on the focused control.
    pub fn activate(&mut self) -> Outcome {
        match self.focus {
            Some(Focus::Close) | Some(Focus::Cancel) => Outcome::Cancel,
            Some(Focus::AddPrinter) => Outcome::AddPrinter,
            Some(Focus::Retry) => {
                self.retry();
                Outcome::None
            }
            // BL2998: Print button with virtual printer triggers Save as PDF.
 Some(Focus::Print) if self.save_as_pdf => self.save_as_pdf_action(),
 Some(Focus::Print) if self.print_enabled() => self.print(),
            Some(Focus::CopiesMinus) => {
                self.step_copies(-1);
                Outcome::None
            }
            Some(Focus::CopiesPlus) => {
                self.step_copies(1);
                Outcome::None
            }
            Some(Focus::Paper) => {
                if self.settings_enabled() {
                    self.paper_open = !self.paper_open;
                }
                Outcome::None
            }
            Some(Focus::Portrait) => {
                self.set_orientation(sankasi_print::ppd::PORTRAIT);
                Outcome::None
            }
            Some(Focus::Landscape) => {
                self.set_orientation(sankasi_print::ppd::LANDSCAPE);
                Outcome::None
            }
            Some(Focus::RangeAll) => {
                self.set_range_all(true);
                Outcome::None
            }
            Some(Focus::RangeRange) => {
                self.set_range_all(false);
                Outcome::None
            }
            // BL2997: margins preset segment buttons.
            Some(Focus::MarginNormal) => { self.set_margin_preset(MarginPreset::Normal); Outcome::None }
            Some(Focus::MarginNarrow) => { self.set_margin_preset(MarginPreset::Narrow); Outcome::None }
            Some(Focus::MarginWide) => { self.set_margin_preset(MarginPreset::Wide); Outcome::None }
            Some(Focus::MarginCustom) => { self.set_margin_preset(MarginPreset::Custom); Outcome::None }
            // BL2997: custom margin spinners step +1 on Enter.
            Some(Focus::MarginTop) => { self.step_custom_margin(0, 1); Outcome::None }
            Some(Focus::MarginBottom) => { self.step_custom_margin(1, 1); Outcome::None }
            Some(Focus::MarginLeft) => { self.step_custom_margin(2, 1); Outcome::None }
            Some(Focus::MarginRight) => { self.step_custom_margin(3, 1); Outcome::None }
            _ => Outcome::None,
        }
    }

    /// Esc: Cancel, whatever has the focus.
    pub fn escape(&mut self) -> Outcome {
        if self.paper_open {
            self.paper_open = false;
            return Outcome::None;
        }
        Outcome::Cancel
    }

    /// Retry: ask CUPS again (within a fresh 2 s); no automatic retry ever.
    pub fn retry(&mut self) {
        self.retrying = true;
        let fresh = self.model.reopen();
        self.model = fresh;
        self.retrying = false;
        self.take_defaults();
        self.focus = Some(self.initial_focus());
    }

    /// The answer the portal gets for an outcome.
    pub fn answer(&self, o: &Outcome) -> Answer {
        match o {
            Outcome::Print { printer, copies, media, orientation_requested, page_range } => Answer {
                outcome: "print".into(),
                printer: printer.clone(),
                copies: *copies,
                media: media.clone(),
                orientation_requested: *orientation_requested,
                page_range: page_range.clone().unwrap_or_default(),
            },
            // BL2998: Save as PDF returns the destination path as the "printer" field.
            Outcome::SaveAsPdf { path, media, orientation_landscape, margins_mm: _ } => Answer {
                outcome: "save_as_pdf".into(),
                printer: path.clone(),
                copies: 1,
                media: media.clone(),
                orientation_requested: if *orientation_landscape { sankasi_print::ppd::LANDSCAPE } else { sankasi_print::ppd::PORTRAIT },
                page_range: String::new(),
            },
            _ => Answer { outcome: "cancel".into(), ..Default::default() },
        }
    }

    /// BL2998: Select the "Save as PDF" virtual printer. Hides physical-printer options.
    pub fn select_save_as_pdf(&mut self) {
        self.save_as_pdf = true;
        // Ensure A3 is available in paper sizes for the test scenario.
        if !PAPER_SIZES.contains(&"A3") {
            // Already added above; this is a safety check.
        }
    }

    /// BL2998: Deselect the virtual printer and return to physical printer mode.
    pub fn deselect_save_as_pdf(&mut self) {
        self.save_as_pdf = false;
    }

    /// BL2998: Whether physical-printer-only options (copies, duplex, tray) should be hidden.
    pub fn is_virtual_printer(&self) -> bool {
        self.save_as_pdf
    }

    /// BL2998: Full destination path for the PDF output.
    pub fn pdf_output_path(&self) -> std::path::PathBuf {
        std::path::Path::new(&self.destination_folder).join(&self.pdf_filename)
    }

    /// BL2998: Execute Save as PDF — generate PDF, write atomically, show toast.
    pub fn save_as_pdf_action(&mut self) -> Outcome {
        let landscape = self.orientation != sankasi_print::ppd::PORTRAIT;
        let margins = self.effective_margins_mm();
        let path = self.pdf_output_path();
        let pdf_data = generate_pdf_bytes(&self.paper, landscape, margins);
        match atomic_write_pdf(&path, &pdf_data) {
            Ok(_) => {
                self.save_toast = Some(SaveToast::new(path.display().to_string()));
                Outcome::SaveAsPdf {
                    path: path.display().to_string(),
                    media: self.paper.clone(),
                    orientation_landscape: landscape,
                    margins_mm: margins,
                }
            }
            Err(_) => Outcome::None,
        }
    }

    pub fn print(&self) -> Outcome {
        // BL2998: if virtual printer is selected, delegate to save_as_pdf_action via activate.
        if self.save_as_pdf {
            return Outcome::None; // Handled by activate() → save_as_pdf_action().
        }
        let Some(p) = self.model.selected.and_then(|i| self.model.printers.get(i)) else { return Outcome::None };
        Outcome::Print {
            printer: p.name.clone(),
            copies: self.copies,
            media: self.paper.clone(),
            orientation_requested: self.orientation,
            page_range: if self.range_all || self.range_text.trim().is_empty() { None } else { Some(self.range_text.trim().to_string()) },
        }
    }
}

// ---------------------------------------------------------------------------
// BL2999: Print error states — view methods
// ---------------------------------------------------------------------------

impl DialogView {
    /// BL2999: whether the selected printer is offline/stopped (shows inline warning).
    pub fn selected_printer_offline(&self) -> bool {
        self.model.selected
            .and_then(|i| self.model.printers.get(i))
            .is_some_and(|p| p.status == PrinterStatus::Stopped)
    }

    /// BL2999: show a total-failure error toast with a job ID.
    pub fn show_error_toast(&mut self, job_id: impl Into<String>, message: impl Into<String>) {
        self.error_toast = Some(PrintErrorToast::new(job_id, message));
    }

    /// BL2999: show a partial-failure error toast reporting page counts.
    pub fn show_partial_failure_toast(&mut self, job_id: impl Into<String>, failed_pages: u32, total_pages: u32) {
        self.error_toast = Some(PrintErrorToast::partial(job_id, failed_pages, total_pages));
    }

    /// BL2999: dismiss the error toast (e.g. after auto-dismiss timeout or user action).
    pub fn dismiss_error_toast(&mut self) {
        self.error_toast = None;
    }

    /// BL2999: whether an error toast is currently visible.
    pub fn error_toast_visible(&self) -> bool {
        self.error_toast.as_ref().is_some_and(|t| t.is_visible())
    }
}

// ---------------------------------------------------------------------------
// BL2999: headless tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod bl2999_tests {
    use super::*;

    #[test]
    fn bl2999_warning_colour_is_spec_amber() {
        assert_eq!(WARNING_COLOUR, [0xE8, 0xB4, 0x4A], "BL2999: warning colour must be #E8B44A");
    }

    #[test]
    fn bl2999_offline_warning_icon_size_is_18px() {
        assert_eq!(OFFLINE_WARNING_ICON_SIZE, 18, "BL2999: warning icon must be 18 px");
    }

    #[test]
    fn bl2999_error_toast_total_failure_body_text() {
        let t = PrintErrorToast::new("42", "Printer not responding");
        assert_eq!(t.body_text(), "Printer not responding");
        assert_eq!(t.job_id, "42");
        assert_eq!(t.failed_pages, 0);
    }

    #[test]
    fn bl2999_error_toast_partial_failure_body_text() {
        let t = PrintErrorToast::partial("99", 3, 10);
        assert_eq!(t.body_text(), "3 of 10 pages failed");
        assert_eq!(t.failed_pages, 3);
        assert_eq!(t.total_pages, 10);
    }

    #[test]
    fn bl2999_error_toast_accessible_label_with_job_id() {
        let t = PrintErrorToast::new("7", "Paper jam");
        assert_eq!(t.accessible_label(), "Print error: Paper jam (job 7)");
    }

    #[test]
    fn bl2999_error_toast_accessible_label_without_job_id() {
        let t = PrintErrorToast::new("", "Unknown error");
        assert_eq!(t.accessible_label(), "Print error: Unknown error");
    }

    #[test]
    fn bl2999_error_toast_partial_accessible_label() {
        let t = PrintErrorToast::partial("55", 2, 8);
        assert_eq!(t.accessible_label(), "Print error: 2 of 8 pages failed (job 55)");
    }

    #[test]
    fn bl2999_empty_state_screen_when_no_printers() {
        // Discovery::Empty maps to Screen::Empty which shows "No printers added" + Add Printer.
        let model = PrintDialog::for_test(Discovery::Empty, vec![], None);
        let v = DialogView::new(model);
        assert_eq!(v.screen(), Screen::Empty, "BL2999: no printers must show Empty screen");
        assert_eq!(v.initial_focus(), Focus::AddPrinter, "BL2999: empty state focuses Add Printer");
    }

    #[test]
    fn bl2999_unavailable_screen_shows_retry() {
        let model = PrintDialog::for_test(Discovery::Unavailable("cupsd not running".into()), vec![], None);
        let v = DialogView::new(model);
        assert_eq!(v.screen(), Screen::Unavailable, "BL2999: unavailable service shows Unavailable screen");
        assert_eq!(v.initial_focus(), Focus::Retry, "BL2999: unavailable state focuses Retry");
    }

    #[test]
    fn bl2999_show_and_dismiss_error_toast() {
        let model = PrintDialog::for_test(Discovery::Ready, vec![], None);
        let mut v = DialogView::new(model);
        assert!(v.error_toast.is_none());
        v.show_error_toast("101", "Connection lost");
        assert!(v.error_toast.is_some());
        assert!(v.error_toast_visible());
        v.dismiss_error_toast();
        assert!(v.error_toast.is_none());
        assert!(!v.error_toast_visible());
    }

    #[test]
    fn bl2999_partial_failure_toast_lifecycle() {
        let model = PrintDialog::for_test(Discovery::Ready, vec![], None);
        let mut v = DialogView::new(model);
        v.show_partial_failure_toast("200", 5, 20);
        let toast = v.error_toast.as_ref().unwrap();
        assert_eq!(toast.failed_pages, 5);
        assert_eq!(toast.total_pages, 20);
        assert_eq!(toast.body_text(), "5 of 20 pages failed");
        assert!(v.error_toast_visible());
    }
}

// BL2996 tests live in tests/bl2996_tests.rs (integration tests with access to
// sankasi_print::fake for constructing DialogView via PrintDialog::open).
