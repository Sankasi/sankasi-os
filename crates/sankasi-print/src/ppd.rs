//! The defaults a PPD declares (`*DefaultPageSize: Letter/US Letter`), the fallback for a printer whose IPP attributes do not say.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PpdDefaults {
    pub page_size: Option<String>,
    pub page_region: Option<String>,
}

pub fn parse(text: &str) -> PpdDefaults {
    let mut d = PpdDefaults::default();
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("*Default") else { continue };
        let Some((key, value)) = rest.split_once(':') else { continue };
        let value = value.trim().split('/').next().unwrap_or("").trim().to_string();
        match key.trim() {
            "PageSize" => d.page_size = Some(value),
            "PageRegion" => d.page_region = Some(value),
            _ => {}
        }
    }
    d
}

/// The paper size the person reads ("Letter") for a PWG media name ("na_letter_8.5x11in") or a PPD one ("Letter"); unknown names as they are.
pub fn media_label(name: &str) -> String {
    let n = name.trim();
    let known = [
        ("na_letter_8.5x11in", "Letter"),
        ("na_legal_8.5x14in", "Legal"),
        ("na_executive_7.25x10.5in", "Executive"),
        ("na_ledger_11x17in", "Tabloid"),
        ("iso_a3_297x420mm", "A3"),
        ("iso_a4_210x297mm", "A4"),
        ("iso_a5_148x210mm", "A5"),
        ("iso_a6_105x148mm", "A6"),
        ("iso_b5_176x250mm", "B5"),
        ("iso_dl_110x220mm", "Envelope DL"),
    ];
    known.iter().find(|(k, _)| *k == n).map(|(_, v)| v.to_string()).unwrap_or_else(|| n.to_string())
}

/// IPP `orientation-requested` values.
pub const PORTRAIT: u32 = 3;
pub const LANDSCAPE: u32 = 4;
pub const REVERSE_LANDSCAPE: u32 = 5;
pub const REVERSE_PORTRAIT: u32 = 6;
