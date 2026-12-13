//! BL3436: the launcher's accessibility tree for AT-SPI (`sankasi-a11y`): the search field, the category chips, the `Recent` group of its
//! tiles and the other results, each with the bounds it is drawn at, so Orca reads the launcher and a press from it launches the app.
use super::*;
use sankasi_a11y::{Node, NodeMeta, TextContent, Tree};
use sankasi_toolkit::focus::Role;
use sankasi_toolkit::Rect;

pub const CATEGORIES: [CategoryFilter; 5] = [CategoryFilter::All, CategoryFilter::Apps, CategoryFilter::Files, CategoryFilter::Settings, CategoryFilter::Calculator];

pub fn app_key(app_id: &str) -> String {
    format!("app:{app_id}")
}

pub fn chip_key(c: CategoryFilter) -> String {
    format!("chip:{}", c.label())
}

fn node(key: String, role: Role, name: String, b: (i32, i32, u32, u32), focused: bool, selected: bool, parent: Option<&str>) -> Node {
    Node {
        key,
        role,
        name,
        bounds: Rect { x: b.0 as f32, y: b.1 as f32, w: b.2 as f32, h: b.3 as f32 },
        enabled: true,
        focused,
        text: None,
        parent: parent.map(str::to_string),
        selected,
        value: None,
    }
}

/// The launcher as assistive technology sees it. `size` is the window's logical size; `selected` the highlighted result.
pub fn tree(apps: &[AppEntry], query: &str, uses: &std::collections::HashMap<String, u64>, size: (u32, u32), selected: usize, region: FocusRegion, category: CategoryFilter) -> Tree {
    let g = grid_geom(size.0, size.1, query, 6, 6);
    let (bar_margin, bar_h) = (12i32, 32u32);
    let (card_w, card_h) = (size.0.min(360), size.1.min(400));
    let card_y = ((size.1 as i32) - (card_h as i32)) / 2;
    let (bar_x, bar_y) = (g.card_x + bar_margin, card_y + bar_margin);
    let bar_w = card_w - bar_margin as u32 * 2;
    let mut t = Tree { app_id: "sankasi-launcher".into(), window_title: "Launcher".into(), nodes: Vec::new(), meta: Default::default() };
    let mut search = node("search".into(), Role::TextField, "Search apps".into(), (bar_x, bar_y, bar_w, bar_h), false, false, None);
    search.text = Some(TextContent { text: query.to_string(), caret: query.chars().count(), selection: None });
    t.nodes.push(search);
    // the category chips, laid out as they are drawn
    let (chip_y, chip_h, gap) = (bar_y + bar_h as i32 + 4, 22u32, 6i32);
    let mut x = bar_x;
    for c in CATEGORIES {
        let w = (c.label().len() as u32 * 7 + 16).min(80);
        t.nodes.push(node(chip_key(c), Role::Tab, c.label().to_string(), (x, chip_y, w, chip_h), region == FocusRegion::Categories && c == category, c == category, None));
        x += w as i32 + gap;
    }
    // the results: the recent group (its header is its label, not a node of its own) and then the rest
    let shown = grid_apps(apps, query, uses);
    let recent = if query.is_empty() { recent_apps(apps, uses).len().min(RECENT_LIMIT) } else { 0 };
    let sectioned = recent > 0 && shown.len() > recent;
    let n = shown.len();
    let rows = (recent as u32).div_ceil(g.cols.max(1));
    if sectioned {
        let sec = recent_section(g.grid_y, g.cols, g.tile, recent);
        let w = g.cols.min(recent as u32) * g.tile;
        t.nodes.push(node("recent".into(), Role::Group, RECENT_A11Y_LABEL.into(), (g.card_x + g.pad as i32, sec.header_y, w, (sec.recent_y - sec.header_y) as u32 + rows * g.tile), false, false, None));
    }
    for (i, a) in shown.iter().enumerate() {
        // BL5277: removed unnecessary parentheses around last argument.
        let (tx, ty) = tile_origin(g.card_x, g.pad, g.grid_y, g.cols, g.tile, if sectioned { recent } else { 0 }, n, i, g.cols * g.tile);
        if ty + g.tile as i32 > g.limit_y {
            break;
        }
        let parent = (sectioned && i < recent).then_some("recent");
        let key = app_key(&a.app_id);
        let is_sel = i == selected.min(n.saturating_sub(1));
        t.nodes.push(node(key.clone(), Role::ListItem, a.name.clone(), (tx, ty, g.tile, g.tile), is_sel && region == FocusRegion::Results, is_sel, parent));
        t.meta.insert(key, NodeMeta { position: Some((i + 1, n)), ..Default::default() });
    }
    if let Some(calc) = try_calc(query) {
        t.nodes.push(node("calc".into(), Role::Label, calc.row_label(), (bar_x, bar_y + bar_h as i32 + 4, bar_w, 28), false, false, None));
    }
    t
}

/// What a request from assistive technology asks of the launcher.
pub enum Act {
    Launch(String),
    Category(CategoryFilter),
    Select(usize),
}

/// The action for `key` (a tile, a chip) in the current results.
pub fn act_for(key: &str, apps: &[AppEntry], query: &str, uses: &std::collections::HashMap<String, u64>, activate: bool) -> Option<Act> {
    if let Some(label) = key.strip_prefix("chip:") {
        return CATEGORIES.iter().find(|c| c.label() == label).map(|c| Act::Category(*c));
    }
    let id = key.strip_prefix("app:")?;
    let shown = grid_apps(apps, query, uses);
    let i = shown.iter().position(|a| a.app_id == id)?;
    Some(if activate { Act::Launch(id.to_string()) } else { Act::Select(i) })
}
