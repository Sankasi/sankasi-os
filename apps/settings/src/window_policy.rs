//! BL1226: Settings keeps its content and sidebar within one fixed-width window.
use sankasi_toolkit::window::{Window, WindowConfig};
pub const WIDTH: u32 = 900;
pub const MIN_HEIGHT: u32 = 480;
pub fn config(height: u32) -> WindowConfig {
    WindowConfig {
        title: "Settings — Sankasi OS".into(),
        app_id: "sankasi-settings".into(),
        width: WIDTH,
        height: height.max(MIN_HEIGHT),
    }
}
pub fn open(height: u32) -> Result<Window, Box<dyn std::error::Error>> {
    Window::new_with_size_limits(config(height), (WIDTH, MIN_HEIGHT), (WIDTH, 0))
}
