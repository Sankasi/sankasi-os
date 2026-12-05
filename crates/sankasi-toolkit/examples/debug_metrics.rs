use fontdue::{Font, FontSettings};
fn main() {
    let data = std::fs::read("crates/sankasi-toolkit/fonts/Inter-Regular.ttf").unwrap();
    let font = Font::from_bytes(data.as_slice(), FontSettings::default()).unwrap();
    let size = 13.0;
    let hm = font.horizontal_line_metrics(size).unwrap();
    println!("LineMetrics: ascent={}, descent={}, line_gap={}, new_line_size={}", hm.ascent, hm.descent, hm.line_gap, hm.new_line_size);
    for ch in ['D', 'i', 's', 'p', 'l', 'a', 'y', ' ', 'N', 'g', 'h', 't', 'T', 'o', 'r', 'e'] {
        let m = font.metrics(ch, size);
        println!("'{}': xmin={} ymin={} w={} h={} adv_w={} adv_h={}", ch, m.xmin, m.ymin, m.width, m.height, m.advance_width, m.advance_height);
    }
}