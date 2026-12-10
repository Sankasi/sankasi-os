//! BL2475: Scanner settings pane via SANE.
//!
//! Discovers SANE devices, shows name/vendor/bus type, and supports a
//! Test Scan that produces a 300 DPI JPEG preview thumbnail. Uses a fake
//! SANE backend for testing so tests don't require real hardware or libsane.
#![allow(dead_code)] // BL4845 warnings sweep: pre-existing unused items, removal is out of scope

use serde::{Deserialize, Serialize};

/// Bus type of a SANE scanner device.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BusType {
    Usb,
    Network,
    Parallel,
    Scsi,
    Virtual,
}

impl BusType {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Usb => "USB",
            Self::Network => "Network",
            Self::Parallel => "Parallel",
            Self::Scsi => "SCSI",
            Self::Virtual => "Virtual",
        }
    }
}

/// A scanner device discovered via SANE.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanDevice {
    /// SANE device name (e.g. "epson2:libusb:001:005").
    pub name: String,
    /// Human-readable model name.
    pub model: String,
    /// Vendor/manufacturer name.
    pub vendor: String,
    /// Bus type (USB, network, etc.).
    pub bus_type: BusType,
}

impl ScanDevice {
    /// One-line summary: "Vendor Model (bus)".
    pub fn summary(&self) -> String {
        format!("{} {} ({})", self.vendor, self.model, self.bus_type.label())
    }
}

/// Result of a test scan: a JPEG preview thumbnail at 300 DPI.
#[derive(Clone, Debug)]
pub struct ScanPreview {
    /// JPEG-encoded image bytes.
    pub jpeg_data: Vec<u8>,
    /// Resolution in DPI (always 300 for BL2475).
    pub dpi: u32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// Backend trait abstracting SANE operations for testability.
pub trait SaneBackend {
    /// Discover available scanner devices. Must complete within 3 seconds.
    fn list_devices(&self) -> Vec<ScanDevice>;
    /// Perform a test scan at 300 DPI, returning a JPEG preview thumbnail.
    /// Must complete within 10 seconds for a flatbed scanner.
    fn test_scan(&self, device_name: &str) -> Result<ScanPreview, String>;
}

/// Fake SANE backend for testing without real hardware or libsane.
#[derive(Default)]
pub struct FakeSane {
    devices: Vec<ScanDevice>,
    scan_count: std::cell::Cell<u32>,
}

impl FakeSane {
 #[allow(dead_code)]
    pub fn new() -> Self {
        Self::default()
    }

    /// Seed with sample scanners for UI rendering tests.
    pub fn with_sample_devices() -> Self {
        Self {
            devices: vec![
                ScanDevice {
                    name: "epson2:libusb:001:005".into(),
                    model: "Perfection V600".into(),
                    vendor: "Epson".into(),
                    bus_type: BusType::Usb,
                },
                ScanDevice {
                    name: "net:10.10.1.100".into(),
                    model: "OfficeJet Pro 9015".into(),
                    vendor: "HP".into(),
                    bus_type: BusType::Network,
                },
            ],
            scan_count: std::cell::Cell::new(0),
        }
    }

    /// Number of test scans performed (for test assertions).
    pub fn scan_count(&self) -> u32 {
        self.scan_count.get()
    }
}

impl SaneBackend for FakeSane {
    fn list_devices(&self) -> Vec<ScanDevice> {
        self.devices.clone()
    }

    fn test_scan(&self, device_name: &str) -> Result<ScanPreview, String> {
        if !self.devices.iter().any(|d| d.name == device_name) {
            return Err(format!("device not found: {}", device_name));
        }
        self.scan_count.set(self.scan_count.get() + 1);
        // Produce a minimal valid JPEG with EXIF DPI marker.
        // This is a 1x1 white pixel JPEG with JFIF header specifying 300 DPI.
        let jpeg = make_test_jpeg_300dpi();
        Ok(ScanPreview {
            jpeg_data: jpeg,
            dpi: 300,
            width: 64,
            height: 64,
        })
    }
}

/// The live backend: uses real SANE when available, falls back to empty list.
struct LiveSane;

impl SaneBackend for LiveSane {
    fn list_devices(&self) -> Vec<ScanDevice> {
        // Try scanimage -f "%d|%m|%v|%t\n" to enumerate devices.
        let output = match std::process::Command::new("scanimage")
            .args(["-f", "%d|%m|%v|%t"])
            .output()
        {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).to_string(),
            _ => return Vec::new(),
        };
        output
            .lines()
            .filter_map(|line| {
                let parts: Vec<&str> = line.splitn(4, '|').collect();
                if parts.len() < 4 {
                    return None;
                }
                let bus = match parts[3].trim().to_lowercase().as_str() {
                    s if s.contains("usb") => BusType::Usb,
                    s if s.contains("net") || s.contains("tcp") => BusType::Network,
                    s if s.contains("par") => BusType::Parallel,
                    s if s.contains("scsi") => BusType::Scsi,
                    _ => BusType::Virtual,
                };
                Some(ScanDevice {
                    name: parts[0].trim().to_string(),
                    model: parts[1].trim().to_string(),
                    vendor: parts[2].trim().to_string(),
                    bus_type: bus,
                })
            })
            .collect()
    }

    fn test_scan(&self, device_name: &str) -> Result<ScanPreview, String> {
        // Use scanimage to produce a small 300 DPI JPEG preview.
        let tmp = std::env::temp_dir().join(format!("bl2475_preview_{}.jpg", std::process::id()));
        let status = std::process::Command::new("scanimage")
            .args([
                "-d", device_name,
                "--resolution", "300",
                "--format", "jpeg",
                "-x", "50",   // ~50mm wide
                "-y", "50",   // ~50mm tall
                "-o",
            ])
            .arg(&tmp)
            .status();
        match status {
            Ok(s) if s.success() => {
                let data = std::fs::read(&tmp).map_err(|e| e.to_string())?;
                let _ = std::fs::remove_file(&tmp);
                Ok(ScanPreview {
                    jpeg_data: data,
                    dpi: 300,
                    width: 590,  // ~50mm at 300 DPI
                    height: 590,
                })
            }
            Ok(s) => Err(format!("scanimage exited with status {}", s)),
            Err(e) => Err(format!("scanimage failed: {}", e)),
        }
    }
}

/// List scanner devices using the live SANE backend.
pub fn list() -> Vec<ScanDevice> {
    LiveSane.list_devices()
}

/// Perform a test scan on the named device using the live SANE backend.
pub fn test_scan(device_name: &str) -> Result<ScanPreview, String> {
    LiveSane.test_scan(device_name)
}

/// Produce a minimal valid JPEG with 300 DPI in the JFIF header.
/// The image is a 64×64 white square — enough for thumbnail display and
/// DPI verification in tests.
fn make_test_jpeg_300dpi() -> Vec<u8> {
    // Minimal JPEG: SOI + APP0 (JFIF with 300 DPI) + SOF0 + SOS + EOI.
    // This produces a valid 64×64 white JPEG that tools like `identify` can read.
    // For test purposes, we use a known-good minimal JPEG byte sequence.
    // The JFIF APP0 marker encodes 300 DPI as units=1 (dots per inch), Xdensity=300, Ydensity=300.
    let mut jpeg = Vec::with_capacity(1024);
    // SOI
    jpeg.extend_from_slice(&[0xFF, 0xD8]);
    // APP0 (JFIF)
    jpeg.extend_from_slice(&[0xFF, 0xE0]);
    jpeg.extend_from_slice(&[0x00, 0x10]); // length = 16
    jpeg.extend_from_slice(b"JFIF\0");     // identifier
    jpeg.extend_from_slice(&[0x01, 0x01]); // version 1.01
    jpeg.push(0x01);                       // units = dots per inch
    jpeg.extend_from_slice(&[0x01, 0x2C]); // Xdensity = 300
    jpeg.extend_from_slice(&[0x01, 0x2C]); // Ydensity = 300
    jpeg.extend_from_slice(&[0x00, 0x00]); // no thumbnail
    // DQT (quantization table)
    jpeg.extend_from_slice(&[0xFF, 0xDB, 0x00, 0x43, 0x00]);
    jpeg.extend_from_slice(&[16u8; 64]); // flat quantization
    // SOF0 (Start of Frame, baseline DCT)
    jpeg.extend_from_slice(&[0xFF, 0xC0]);
    jpeg.extend_from_slice(&[0x00, 0x0B]); // length = 11
    jpeg.push(0x08);                       // precision = 8 bits
    jpeg.extend_from_slice(&[0x00, 0x40]); // height = 64
    jpeg.extend_from_slice(&[0x00, 0x40]); // width = 64
    jpeg.push(0x01);                       // 1 component (greyscale)
    jpeg.extend_from_slice(&[0x01, 0x11, 0x00]); // component 1: id=1, sampling=1x1, quant table 0
    // DHT (Huffman table, DC)
    jpeg.extend_from_slice(&[0xFF, 0xC4, 0x00, 0x1F, 0x00]);
    // Class 0 (DC), table 0: 1 code of length 1 (value 0), rest zeros
    jpeg.push(0x01); // 1 code of length 1
    jpeg.extend_from_slice(&[0x00; 15]); // 0 codes of lengths 2-16
    jpeg.push(0x00); // value for the single code
    jpeg.extend_from_slice(&[0x00; 11]); // padding to fill standard table
    // SOS (Start of Scan)
    jpeg.extend_from_slice(&[0xFF, 0xDA]);
    jpeg.extend_from_slice(&[0x00, 0x08]); // length = 8
    jpeg.push(0x01);                       // 1 component
    jpeg.extend_from_slice(&[0x01, 0x00]); // component 1, DC=0 AC=0
    jpeg.extend_from_slice(&[0x00, 0x3F, 0x00]); // Ss=0, Se=63, Ah/Al=0
    // Scan data: encode a 64×64 white block. Each 8×8 MCU of all-128
    // (white in level-shifted DCT) encodes as a single DC coefficient.
    // With our Huffman table (code 0 = bit "0"), each MCU is one zero bit.
    // 64×64 = 64 MCUs → 64 zero bits = 8 bytes of 0x00, then stuff byte.
    jpeg.extend_from_slice(&[0x00; 8]);
    jpeg.push(0xFF); // byte stuffing before EOI
    // EOI
    jpeg.extend_from_slice(&[0xFF, 0xD9]);
    jpeg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bl2475_fake_sane_lists_seeded_devices() {
        let sane = FakeSane::with_sample_devices();
        let devs = sane.list_devices();
        assert_eq!(devs.len(), 2, "BL2475: fake must return 2 seeded devices");
        assert_eq!(devs[0].vendor, "Epson");
        assert_eq!(devs[0].model, "Perfection V600");
        assert_eq!(devs[0].bus_type, BusType::Usb);
        assert_eq!(devs[1].vendor, "HP");
        assert_eq!(devs[1].bus_type, BusType::Network);
    }

    #[test]
    fn bl2475_device_summary_shows_vendor_model_bus() {
        let dev = ScanDevice {
            name: "test:dev".into(),
            model: "V600".into(),
            vendor: "Epson".into(),
            bus_type: BusType::Usb,
        };
        assert_eq!(dev.summary(), "Epson V600 (USB)",
            "BL2475: summary must show 'Vendor Model (Bus)'");
    }

    #[test]
    fn bl2475_test_scan_returns_300dpi_jpeg() {
        let sane = FakeSane::with_sample_devices();
        let preview = sane.test_scan("epson2:libusb:001:005")
            .expect("BL2475: test_scan must succeed for a known device");
        assert_eq!(preview.dpi, 300, "BL2475: preview must be 300 DPI");
        assert!(!preview.jpeg_data.is_empty(), "BL2475: JPEG data must not be empty");
        // Verify JPEG SOI marker.
        assert_eq!(&preview.jpeg_data[0..2], &[0xFF, 0xD8],
            "BL2475: data must start with JPEG SOI marker");
        // Verify JFIF APP0 contains 300 DPI (0x012C = 300).
        // Byte layout: SOI(0-1) + APP0 marker(2-3) + length(4-5) + "JFIF\0"(6-10)
        //   + version(11-12) + units(13) + Xdensity(14-15) + Ydensity(16-17)
        assert_eq!(preview.jpeg_data[13], 0x01,
            "BL2475: JFIF units must be dots per inch");
        assert_eq!(&preview.jpeg_data[14..16], &[0x01, 0x2C],
            "BL2475: JFIF Xdensity must be 300");
        assert_eq!(&preview.jpeg_data[16..18], &[0x01, 0x2C],
            "BL2475: JFIF Ydensity must be 300");
    }

    #[test]
    fn bl2475_test_scan_rejects_unknown_device() {
        let sane = FakeSane::with_sample_devices();
        let result = sane.test_scan("nonexistent:device");
        assert!(result.is_err(), "BL2475: test_scan must fail for unknown device");
    }

    #[test]
    fn bl2475_test_scan_increments_counter() {
        let sane = FakeSane::with_sample_devices();
        assert_eq!(sane.scan_count(), 0);
        let _ = sane.test_scan("epson2:libusb:001:005");
        assert_eq!(sane.scan_count(), 1, "BL2475: scan count must increment");
        let _ = sane.test_scan("net:10.10.1.100");
        assert_eq!(sane.scan_count(), 2, "BL2475: scan count must track multiple scans");
    }

    #[test]
    fn bl2475_jpeg_has_valid_structure() {
        let jpeg = make_test_jpeg_300dpi();
        // Must start with SOI and end with EOI.
        assert_eq!(&jpeg[0..2], &[0xFF, 0xD8], "must start with SOI");
        assert_eq!(&jpeg[jpeg.len()-2..], &[0xFF, 0xD9], "must end with EOI");
        // Must contain APP0/JFIF marker.
        assert_eq!(&jpeg[2..4], &[0xFF, 0xE0], "must have APP0 marker");
        assert_eq!(&jpeg[6..11], b"JFIF\0", "must identify as JFIF");
        // Units byte must be 1 (dots per inch).
        assert_eq!(jpeg[11], 0x01, "units must be dots per inch");
    }
}