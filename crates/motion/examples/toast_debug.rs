use sankasi_motion::shell::{ToastEdge, ToastGlide};
use sankasi_motion::Settings;

fn main() {
    let s = Settings::default();
    println!("preset: {:?}, effective: {:?}", s.preset, s.effective());
    let p = sankasi_motion::plan("toast.enter", &s);
    println!(
        "plan: mode={:?} duration={}ms curve={:?}",
        p.mode, p.duration_ms, p.curve
    );

    let mut toast = ToastGlide::new();
    toast.set_visible(0.0, true, ToastEdge::Bottom, &s);
    println!("opacity(0.0) = {}", toast.opacity(0.0));
    println!("translate_px(0.0) = {}", toast.translate_px(0.0));
    println!("opacity(90.0) = {}", toast.opacity(90.0));
    println!("translate_px(90.0) = {}", toast.translate_px(90.0));
    println!("opacity(180.0) = {}", toast.opacity(180.0));
    println!("translate_px(180.0) = {}", toast.translate_px(180.0));
    println!("settled(180.0) = {}", toast.settled(180.0));
}
