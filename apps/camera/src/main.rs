//! Sankasi OS Camera: a live preview, photos (JPEG quality 92 with an EXIF timestamp) and video (H.264 baseline and AAC in MP4), the mirror
//! toggle for the front camera, permission through the Permission Broker. `sankasi-camera --version` prints the version.

mod app;
mod backend;
mod exif;
mod permission;
mod portal;
mod v4l2;
mod ui;
#[cfg(test)]
mod ui_tests;
#[cfg(test)]
mod bl3144_tests;

/// The maximum bitrate as the string ffmpeg's `-maxrate` takes.
pub fn main_max_rate() -> String {
    sankasi_camera::MAX_BITRATE_BPS.to_string()
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("sankasi-camera {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    app::run();
}

#[cfg(test)]
mod bl3444_tests;
#[cfg(test)]
mod bl9721_tests;
#[cfg(test)]
mod bl9753_tests;
