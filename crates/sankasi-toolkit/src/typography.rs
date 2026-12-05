//! §5 semantic typography. Shared by all native app FontCache consumers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Display,
    LargeTitle,
    Title1,
    Title2,
    Title3,
    Headline,
    Body,
    Callout,
    Caption,
    Overline,
    Mono,
    Figure,
}
impl Role {
    pub const ALL: [Self; 12] = [
        Self::Display,
        Self::LargeTitle,
        Self::Title1,
        Self::Title2,
        Self::Title3,
        Self::Headline,
        Self::Body,
        Self::Callout,
        Self::Caption,
        Self::Overline,
        Self::Mono,
        Self::Figure,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Display => "display",
            Self::LargeTitle => "large_title",
            Self::Title1 => "title1",
            Self::Title2 => "title2",
            Self::Title3 => "title3",
            Self::Headline => "headline",
            Self::Body => "body",
            Self::Callout => "callout",
            Self::Caption => "caption",
            Self::Overline => "overline",
            Self::Mono => "mono",
            Self::Figure => "figure",
        }
    }
    pub fn size(self) -> f32 {
        self.number("size")
    }
    pub fn line(self) -> f32 {
        self.number("line")
    }
    pub fn weight(self) -> u16 {
        self.number("weight") as u16
    }
    fn number(self, key: &str) -> f32 {
        sankasi_ui::theme::tokens()["type"]["scale"][self.name()][key]
            .as_f64()
            .expect("typography role token") as f32
    }
    /// Compatibility for existing apps that already request a canonical size/weight.
    /// Custom sizes and editor/Terminal fonts are not guessed or clamped.
    pub(crate) fn matching(size: f32, weight: u16) -> Option<Self> {
        Self::ALL
            .into_iter()
            .filter(|r| *r != Self::Mono)
            .find(|r| (size - r.size()).abs() < 0.01 && (weight == r.weight()))
    }
}
thread_local! {
    // A small per-key pool permits nested role scopes (including a button inside
    // a headline scope) without holding a RefCell borrow while app code draws.
    static FONTS: std::cell::RefCell<std::collections::HashMap<(Role,u32),Vec<crate::text::FontCache>>> = Default::default();
}
pub fn with_role<R>(role: Role, f: impl FnOnce(&mut crate::text::FontCache) -> R) -> R {
    with_role_scaled(role, 1.0, f)
}
pub fn with_role_scaled<R>(
    role: Role,
    scale: f32,
    f: impl FnOnce(&mut crate::text::FontCache) -> R,
) -> R {
    assert!(scale.is_finite() && scale > 0.0);
    let key = (role, (scale * 1024.0).round() as u32);
    let mut font = FONTS
        .with(|cache| cache.borrow_mut().entry(key).or_default().pop())
        .unwrap_or_else(|| crate::text::FontCache::for_role_scaled(role, scale));
    font.set_size(role.size() * scale);
    let result = f(&mut font);
    FONTS.with(|cache| cache.borrow_mut().entry(key).or_default().push(font));
    result
}
