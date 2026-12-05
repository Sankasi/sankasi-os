//! The stopwatch (BL2891): elapsed time to 10 ms (MM:SS.cc), laps with their split and total, reset, and the laps as CSV for the
//! clipboard. Times come from a monotonic clock given as milliseconds.

pub type Millis = u64;

/// "MM:SS.cc" (minutes grow past 59 as they are: 61:05.20), to 10 ms.
pub fn format(ms: Millis) -> String {
    let cs = ms / 10 % 100;
    let s = ms / 1000;
    format!("{:02}:{:02}.{:02}", s / 60, s % 60, cs)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lap {
    pub index: usize,
    /// since the previous lap (or the start)
    pub split: Millis,
    /// since the start
    pub total: Millis,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stopwatch {
    running_since: Option<Millis>,
    banked: Millis,
    pub laps: Vec<Lap>,
}

impl Stopwatch {
    pub fn new() -> Stopwatch {
        Stopwatch::default()
    }

    pub fn running(&self) -> bool {
        self.running_since.is_some()
    }

    pub fn start(&mut self, now: Millis) {
        if self.running_since.is_none() {
            self.running_since = Some(now);
        }
    }

    pub fn stop(&mut self, now: Millis) {
        if let Some(t) = self.running_since.take() {
            self.banked += now.saturating_sub(t);
        }
    }

    /// Elapsed, aligned to the 10 ms the display shows.
    pub fn elapsed(&self, now: Millis) -> Millis {
        let e = self.banked + self.running_since.map(|t| now.saturating_sub(t)).unwrap_or(0);
        e / 10 * 10
    }

    /// Record a lap without stopping (only while running).
    pub fn lap(&mut self, now: Millis) -> Option<Lap> {
        if !self.running() {
            return None;
        }
        let total = self.elapsed(now);
        let split = total - self.laps.last().map(|l| l.total).unwrap_or(0);
        let lap = Lap { index: self.laps.len() + 1, split, total };
        self.laps.push(lap);
        Some(lap)
    }

    /// Clear the time and the laps (and stop).
    pub fn reset(&mut self) {
        *self = Stopwatch::default();
    }

    /// The laps as CSV for a spreadsheet: a header row and a row per lap.
    pub fn laps_csv(&self) -> String {
        let mut s = String::from("Lap,Split,Total\n");
        for l in &self.laps {
            s.push_str(&format!("{},{},{}\n", l.index, format(l.split), format(l.total)));
        }
        s
    }
}

/// BL3152: Generate the export filename from a Unix timestamp (seconds since epoch).
/// Format: `stopwatch-YYYYMMDD-HHmmss.csv`
pub fn export_filename(secs_since_epoch: u64) -> String {
    let days = secs_since_epoch / 86400;
    let day_secs = secs_since_epoch % 86400;
    let hours = day_secs / 3600;
    let minutes = (day_secs % 3600) / 60;
    let seconds = day_secs % 60;

    // Civil from days (Howard Hinnant's algorithm).
    let z = days as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };

    format!(
        "stopwatch-{:04}{:02}{:02}-{:02}{:02}{:02}.csv",
        y, m, d, hours, minutes, seconds
    )
}

/// BL3152: stopwatch CSV export — headless tests verify the CSV format
/// matches the spec: header row, centisecond-precision times, correct
/// split and cumulative values, and timestamped filename convention.
#[cfg(test)]
mod bl3152_tests {
    use super::*;

    /// Build a stopwatch with 3 recorded laps at known millisecond values.
    fn three_lap_stopwatch() -> Stopwatch {
        let mut sw = Stopwatch::new();
        // Simulate laps: lap 1 split=1500ms total=1500ms,
        // lap 2 split=2300ms total=3800ms, lap 3 split=700ms total=4500ms.
        sw.laps.push(Lap { index: 1, split: 1500, total: 1500 });
        sw.laps.push(Lap { index: 2, split: 2300, total: 3800 });
        sw.laps.push(Lap { index: 3, split: 700, total: 4500 });
        sw
    }

    /// BL3152: CSV output starts with the exact header row "Lap,Split,Total".
    #[test]
    fn bl3152_csv_has_correct_header_row() {
        let sw = three_lap_stopwatch();
        let csv = sw.laps_csv();
        assert!(csv.starts_with("Lap,Split,Total\n"),
            "BL3152: CSV must start with header 'Lap,Split,Total\\n', got: {}",
            csv.lines().next().unwrap_or(""));
    }

    /// BL3152: CSV contains exactly one header row plus one data row per lap.
    #[test]
    fn bl3152_csv_has_correct_row_count() {
        let sw = three_lap_stopwatch();
        let csv = sw.laps_csv();
        let lines: Vec<&str> = csv.trim_end().lines().collect();
        assert_eq!(lines.len(), 4,
            "BL3152: CSV must have 4 lines (1 header + 3 data rows), got {}",
            lines.len());
    }

    /// BL3152: each data row has exactly 3 comma-separated fields
    /// (lap index, split time, cumulative total).
    #[test]
    fn bl3152_csv_rows_have_three_fields() {
        let sw = three_lap_stopwatch();
        let csv = sw.laps_csv();
        for (i, line) in csv.lines().skip(1).enumerate() {
            let fields: Vec<&str> = line.split(',').collect();
            assert_eq!(fields.len(), 3,
                "BL3152: data row {} must have 3 fields, got {}: {:?}",
                i + 1, fields.len(), fields);
        }
    }

    /// BL3152: split and total times are formatted to centisecond precision
    /// (MM:SS.cc format), matching the UI display.
    #[test]
    fn bl3152_csv_times_use_centisecond_precision() {
        let sw = three_lap_stopwatch();
        let csv = sw.laps_csv();
        let lines: Vec<&str> = csv.trim_end().lines().collect();

        // Lap 1: split=1500ms → "00:01.50", total=1500ms → "00:01.50"
        let fields1: Vec<&str> = lines[1].split(',').collect();
        assert_eq!(fields1[1], "00:01.50",
            "BL3152: lap 1 split must be '00:01.50', got '{}'", fields1[1]);
        assert_eq!(fields1[2], "00:01.50",
            "BL3152: lap 1 total must be '00:01.50', got '{}'", fields1[2]);

        // Lap 2: split=2300ms → "00:02.30", total=3800ms → "00:03.80"
        let fields2: Vec<&str> = lines[2].split(',').collect();
        assert_eq!(fields2[1], "00:02.30",
            "BL3152: lap 2 split must be '00:02.30', got '{}'", fields2[1]);
        assert_eq!(fields2[2], "00:03.80",
            "BL3152: lap 2 total must be '00:03.80', got '{}'", fields2[2]);

        // Lap 3: split=700ms → "00:00.70", total=4500ms → "00:04.50"
        let fields3: Vec<&str> = lines[3].split(',').collect();
        assert_eq!(fields3[1], "00:00.70",
            "BL3152: lap 3 split must be '00:00.70', got '{}'", fields3[1]);
        assert_eq!(fields3[2], "00:04.50",
            "BL3152: lap 3 total must be '00:04.50', got '{}'", fields3[2]);
    }

    /// BL3152: lap indices in the CSV match the recorded lap order (1-based).
    #[test]
    fn bl3152_csv_lap_indices_are_sequential() {
        let sw = three_lap_stopwatch();
        let csv = sw.laps_csv();
        for (i, line) in csv.lines().skip(1).enumerate() {
            let expected_index = i + 1;
            let actual_index: usize = line.split(',').next()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            assert_eq!(actual_index, expected_index,
                "BL3152: row {} must have lap index {}, got {}",
                i + 1, expected_index, actual_index);
        }
    }

    /// BL3152: empty stopwatch (no laps) produces only the header row.
    #[test]
    fn bl3152_empty_stopwatch_produces_header_only() {
        let sw = Stopwatch::new();
        let csv = sw.laps_csv();
        assert_eq!(csv, "Lap,Split,Total\n",
            "BL3152: empty stopwatch CSV must be header-only");
    }

    /// BL3152: the format function produces centisecond-precision strings
    /// that round-trip correctly through CSV parsing.
    #[test]
    fn bl3152_format_roundtrips_through_csv() {
        let ms: Millis = 65430; // 01:05.43
        let formatted = format(ms);
        assert_eq!(formatted, "01:05.43",
            "BL3152: format(65430) must produce '01:05.43'");

        // Verify it appears correctly in CSV context.
        let mut sw = Stopwatch::new();
        sw.laps.push(Lap { index: 1, split: ms, total: ms });
        let csv = sw.laps_csv();
        assert!(csv.contains("01:05.43"),
            "BL3152: CSV must contain formatted time '01:05.43'");
    }

    /// BL3152: export filename uses stopwatch-YYYYMMDD-HHmmss.csv format.
    #[test]
    fn bl3152_export_filename_format() {
        // Unix epoch 0 → 1970-01-01 00:00:00 UTC.
        let name = export_filename(0);
        assert_eq!(name, "stopwatch-19700101-000000.csv",
            "BL3152: epoch 0 filename");
    }

    /// BL3152: export filename for a known timestamp.
    #[test]
    fn bl3152_export_filename_known_timestamp() {
        // 2024-01-15 08:30:00 UTC = 1705307400 seconds since epoch.
        let name = export_filename(1705307400);
        assert_eq!(name, "stopwatch-20240115-083000.csv",
            "BL3152: known timestamp filename");
    }

    /// BL3152: export filename starts with correct prefix and ends with .csv.
    #[test]
    fn bl3152_export_filename_prefix_and_extension() {
        let name = export_filename(1000000);
        assert!(name.starts_with("stopwatch-"),
            "BL3152: filename must start with 'stopwatch-'");
        assert!(name.ends_with(".csv"),
            "BL3152: filename must end with '.csv'");
    }
}
