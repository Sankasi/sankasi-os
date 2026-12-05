//! BL503: separate native repository settings window; workers keep polkit/GPG off the UI thread.
use crate::repos::{self, AptSource, SourceKind};
use sankasi_toolkit::{
    render::Renderer,
    text::{draw_text_baseline, FontCache},
    window::{Window, WindowConfig, WindowEvent},
};
use sankasi_ui::theme::Theme;
use serde_json::{json, Value};
use std::sync::mpsc;

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Reload,
    Toggle(usize),
    Field(usize),
    Inspect,
    Add,
}
type Rect = (i32, i32, i32, i32);

#[derive(Default)]
pub struct Settings {
    pub sources: Vec<AptSource>,
    pub fields: [String; 2],
    pub focus: usize,
    pub fingerprint: Option<String>,
    pub key: Option<String>,
    pub notice: String,
    pub busy: bool,
    pub offset: usize,
}
impl Settings {
    pub fn reload(&mut self) {
        match repos::list_sources(std::path::Path::new("/etc/apt")) {
            Ok(s) => {
                self.sources = s;
                self.offset = 0;
            }
            Err(e) => self.notice = e,
        }
    }
    pub fn edit(&mut self, text: &str, backspace: bool) {
        if self.busy {
            return;
        }
        if backspace {
            self.fields[self.focus].pop();
        } else if !text.chars().any(char::is_control)
            && self.fields[self.focus].len() + text.len() <= 4096
        {
            self.fields[self.focus].push_str(text);
        }
        self.fingerprint = None;
        self.key = None;
    }
    fn controls(&self, width: u32) -> Vec<(Rect, Action)> {
        let mut hits = vec![
            ((24, 44, 120, 28), Action::Reload),
            (
                (24, 390, width.saturating_sub(48) as i32, 32),
                Action::Field(0),
            ),
            (
                (24, 454, width.saturating_sub(48) as i32, 32),
                Action::Field(1),
            ),
            ((24, 500, 190, 32), Action::Inspect),
        ];
        for (i, _) in self.sources.iter().enumerate().skip(self.offset).take(4) {
            hits.push((
                (
                    width as i32 - 124,
                    90 + (i - self.offset) as i32 * 60,
                    100,
                    30,
                ),
                Action::Toggle(i),
            ));
        }
        if self.fingerprint.is_some() {
            hits.push(((24, 602, 260, 34), Action::Add));
        }
        hits
    }
    pub fn hits(&self, width: u32) -> Vec<(Rect, Action)> {
        if self.busy {
            vec![]
        } else {
            let mut controls = self.controls(width);
            controls.sort_by_key(|(r,_)| (r.1,r.0));
            controls
        }
    }
    pub fn hit(&self, width: u32, x: i32, y: i32) -> Option<Action> {
        self.hits(width)
            .into_iter()
            .find(|((a, b, w, h), _)| x >= *a && x < a + w && y >= *b && y < b + h)
            .map(|(_, a)| a)
    }
    pub fn toggle(&self, index: usize) -> Value {
        let source = &self.sources[index];
        json!({"op":"toggle", "file":source.file, "line_number":source.line_number, "raw":source.raw_line, "enabled":!source.enabled})
    }
    pub fn add(&self) -> Result<Value, String> {
        Ok(
            json!({"op":"add", "line":self.fields[0], "key":self.key.as_ref().ok_or("Review the key first")?, "confirmed":self.fingerprint.as_ref().ok_or("Confirm the key first")?}),
        )
    }
    pub fn draw(&self, r: &mut Renderer, font: &mut FontCache, theme: &Theme) {
        let (width, _) = r.size();
        r.clear(theme.panel);
        let mut label = |r: &mut Renderer, x: i32, y: i32, text: &str| {
            let max = (width as i32 - x - 24).max(0) as f32;
            let mut shown = text.replace('\n', " · ");
            while font.measure(&shown) > max && !shown.is_empty() {
                shown.pop();
            }
            draw_text_baseline(r, font, x, y, &shown, theme.fg);
        };
        label(r, 24, 28, "Repository settings");
        label(
            r,
            24,
            349,
            "Scroll to see more sources. Changes require administrator authentication.",
        );
        label(
            r,
            24,
            380,
            "Third-party repository: deb https://host/path suite component",
        );
        label(r, 24, 444, "Public signing key file (ASCII armored .asc)");
        label(
            r,
            24,
            564,
            "Verify this fingerprint with the publisher through a trusted channel:",
        );
        label(
            r,
            24,
            588,
            self.fingerprint
                .as_deref()
                .unwrap_or("Review a key to see its full fingerprint"),
        );
        label(
            r,
            24,
            670,
            if self.busy {
                "Working…"
            } else {
                &self.notice
            },
        );
        if self.sources.is_empty() {
            label(r, 24, 110, "No apt sources configured");
        }
        for (i, source) in self.sources.iter().enumerate().skip(self.offset).take(4) {
            let y = 106 + (i - self.offset) as i32 * 60;
            let kind = match source.kind {
                SourceKind::Sankasi => "Sankasi",
                SourceKind::Debian => "Debian",
                SourceKind::ThirdParty => "Third party",
            };
            let signed = source.raw_line.lines().any(|line| {
                line.split_once(':').is_some_and(|(key, value)| {
                    key.eq_ignore_ascii_case("Signed-By") && !value.trim().is_empty()
                })
            }) || source
                .raw_line
                .split('#')
                .next()
                .unwrap_or("")
                .split_whitespace()
                .any(|part| {
                    part.trim_start_matches('[')
                        .strip_prefix("signed-by=")
                        .is_some_and(|value| !value.trim_end_matches(']').is_empty())
                });
            label(
                r,
                24,
                y,
                &format!(
                    "{kind} · {}:{} · {}",
                    source.file,
                    source.line_number,
                    if signed {
                        "Scoped signing key"
                    } else {
                        "System apt trust"
                    }
                ),
            );
            // Keep source text clear of its toggle.
            let text = source
                .raw_line
                .lines()
                .find(|l| l.starts_with("URIs:"))
                .unwrap_or(&source.raw_line);
            let short: String = text
                .chars()
                .take((width.saturating_sub(180) / 9) as usize)
                .collect();
            label(r, 24, y + 22, &short);
        }
        for ((x, y, w, h), action) in self.controls(width) {
            r.fill_rect(x, y, w as u32, h as u32, theme.line);
            let text = match action {
                Action::Reload => "Reload sources".into(),
                Action::Toggle(i) => if self.sources[i].enabled {
                    "Disable"
                } else {
                    "Enable"
                }
                .into(),
                Action::Field(i) => format!(
                    "{}{}",
                    self.fields[i],
                    if self.focus == i { "│" } else { "" }
                ),
                Action::Inspect => "Review signing key".into(),
                Action::Add => "Confirm fingerprint and add".into(),
            };
            label(r, x + 6, y + 21, &text);
        }
    }
}

pub fn run() {
    let mut model = Settings::default();
    model.reload();
    let Ok(mut window) = Window::new_with_size_limits(
        WindowConfig {
            title: "Repository settings — App Store".into(),
            width: 920,
            height: 720,
            app_id: "sankasi-store-repositories".into(),
        },
        (640, 700),
        (0, 0),
    ) else {
        return;
    };
    let mut renderer = Renderer::new_scaled_f(920, 720, window.scale_f());
    let mut font = FontCache::new(13.0);
    let (tx, rx) = mpsc::channel::<(bool, Result<String, String>)>();
    let mut pointer = (0, 0);
    let mut keyboard = 1usize;
    loop {
        if let Ok((inspect, result)) = rx.try_recv() {
            model.busy = false;
            match result {
                Ok(message) if inspect => {
                    model.fingerprint = Some(message);
                    model.notice = "Confirm only after checking the publisher's fingerprint".into();
                }
                Ok(message) => {
                    model.notice = message;
                    model.fingerprint = None;
                    model.key = None;
                    model.reload();
                }
                Err(error) => {
                    model.notice = error;
                    model.fingerprint = None;
                    model.key = None;
                }
            }
        }
        let theme = sankasi_ui::theme::current_theme();
        model.draw(&mut renderer, &mut font, &theme);
        if let Some(((x, y, w, h), _)) = model.hits(renderer.size().0).get(keyboard) {
            renderer.fill_rect(*x, y + h - 2, *w as u32, 2, theme.accent);
        }
        window.present(renderer.pixels());
        for event in window.wait_events_or_fds(&[], if model.busy { 100 } else { 60_000 }) {
            renderer.press.event(&event);
            let action = match event {
                WindowEvent::Closed => return,
                WindowEvent::Resized { width, height } => {
                    renderer.resize(width, height);
                    None
                }
                WindowEvent::PointerMotion { x, y } => {
                    pointer = (x as i32, y as i32);
                    None
                }
                WindowEvent::PointerButton {
                    button: 0x110,
                    pressed: true,
                } => model.hit(renderer.size().0, pointer.0, pointer.1),
                WindowEvent::Scroll { dy, .. } if !model.busy => {
                    if dy > 0.0 {
                        model.offset = model.offset.saturating_sub(1);
                    } else {
                        model.offset =
                            (model.offset + 1).min(model.sources.len().saturating_sub(4));
                    }
                    None
                }
                WindowEvent::TextInput { text } => {
                    if matches!(
                        model.hits(renderer.size().0).get(keyboard),
                        Some((_, Action::Field(_)))
                    ) {
                        model.edit(&text, false);
                    }
                    None
                }
                WindowEvent::Key {
                    keycode,
                    pressed: true,
                    modifiers,
                } => {
                    let controls = model.hits(renderer.size().0);
                    match keycode {
                        1 => return,
                        14 => {
                            if matches!(controls.get(keyboard), Some((_, Action::Field(_)))) {
                                model.edit("", true);
                            }
                            None
                        }
                        15 if !controls.is_empty() => {
                            keyboard = if modifiers.shift {
                                (keyboard + controls.len() - 1) % controls.len()
                            } else {
                                (keyboard + 1) % controls.len()
                            };
                            if let Action::Field(i) = controls[keyboard].1 {
                                model.focus = i;
                            }
                            None
                        }
                        28 | 96 => controls.get(keyboard).map(|(_, a)| a.clone()),
                        _ => None,
                    }
                }
                _ => None,
            };
            if let Some(ref action) = action {
                if let Some(index) = model
                    .hits(renderer.size().0)
                    .iter()
                    .position(|(_, a)| a == action)
                {
                    keyboard = index;
                }
            }
            let request = match action {
                Some(Action::Reload) => {
                    model.reload();
                    None
                }
                Some(Action::Field(i)) => {
                    model.focus = i;
                    None
                }
                Some(Action::Toggle(i)) => Some(model.toggle(i)),
                Some(Action::Add) => model.add().map_err(|e| model.notice = e).ok(),
                Some(Action::Inspect) => {
                    match std::fs::metadata(&model.fields[1]).and_then(|m| {
                        if !m.is_file() || m.len() > 1024 * 1024 {
                            return Err(std::io::Error::other(
                                "Select a regular public key file of at most 1 MiB",
                            ));
                        }
                        std::fs::read(&model.fields[1])
                    }) {
                        Ok(bytes) if bytes.len() <= 1024 * 1024 => match String::from_utf8(bytes) {
                            Ok(key) => {
                                model.key = Some(key.clone());
                                Some(json!({"op":"inspect","key":key}))
                            }
                            Err(_) => {
                                model.notice = "Select an ASCII armored public key".into();
                                None
                            }
                        },
                        Ok(_) => {
                            model.notice = "Public key is too large".into();
                            None
                        }
                        Err(e) => {
                            model.notice = format!("Cannot read public key: {e}");
                            None
                        }
                    }
                }
                None => None,
            };
            if let Some(request) = request {
                let inspect = request["op"] == "inspect";
                model.busy = true;
                let tx = tx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send((inspect, repos::request(&request)));
                });
            }
        }
    }
}

#[cfg(test)]
mod bl1374_tests {
    use super::*;
    #[test]
    fn bl1374_repository_keyboard_targets_follow_the_real_source_controls() {
        let mut model=Settings::default();
        model.sources=vec![repos::parse_source_line("fixture.list",1,"deb https://deb.debian.org/debian trixie main").unwrap()];
        let theme=Theme::dark();let mut image=Renderer::new(800,700);
        model.draw(&mut image,&mut FontCache::new(13.0),&theme);
        let controls=model.hits(800);
        assert!(matches!(controls[1].1,Action::Toggle(0)),"visible source toggle precedes lower text fields");
        for pair in controls.windows(2) {assert!((pair[0].0.1,pair[0].0.0)<=(pair[1].0.1,pair[1].0.0));}
        for ((x,y,w,h),action) in controls {
            assert_eq!(model.hit(800,x+w/2,y+h/2),Some(action));
            assert_ne!(image.pixels()[(y as u32*800+(x+w/2) as u32) as usize],sankasi_toolkit::render::rgb_to_u32(theme.bg),"real rendered control edge");
        }
    }
}
