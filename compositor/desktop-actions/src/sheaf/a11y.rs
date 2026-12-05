//! Sheaf accessibility tree (desktop-sheaf.md section 10). Pure model.

use super::cap::{CapPlan, CardKind};

/// Card shadow alpha at rest (section 4.1) and its floor (section 10.3).
pub const CARD_SHADOW_ALPHA: f32 = 0.22;
pub const CARD_SHADOW_ALPHA_FLOOR: f32 = 0.16;
/// The count chip is a monochrome template, so it inverts with the appearance (section 10.3).
pub const COUNT_CHIP_MONOCHROME_TEMPLATE: bool = true;

/// Shadow alpha actually drawn: never below the separation floor.
pub fn card_shadow_alpha(requested: f32) -> f32 {
    requested.max(CARD_SHADOW_ALPHA_FLOOR)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Group,
    Button,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct A11yNode {
    pub role: Role,
    pub label: String,
    pub value: Option<String>,
    pub actions: Vec<&'static str>,
    pub children: Vec<A11yNode>,
}

fn count_text(count: usize) -> String {
    if count == 1 { "1 item".to_string() } else { format!("{count} items") }
}

/// Gathered: one group, labelled with the folder name, value item count (plus stale),
/// actions Open and Expand, no children.
pub fn gathered(folder_name: &str, count: usize, stale: bool) -> A11yNode {
    let value = if stale { format!("{}, stale", count_text(count)) } else { count_text(count) };
    A11yNode {
        role: Role::Group,
        label: folder_name.to_string(),
        value: Some(value),
        actions: vec!["Open", "Expand"],
        children: Vec::new(),
    }
}

/// Unfurled: container "expanded, k of n items"; one child per card in arc order,
/// innermost first, "name, item i of k"; the overflow card reads "n - k more items".
/// `names` are the names of the visible items in arc order.
pub fn unfurled(folder_name: &str, plan: &CapPlan, names: &[String]) -> A11yNode {
    let k = plan.visible_items();
    let children = plan
        .cards
        .iter()
        .map(|c| match c {
            CardKind::Item(i) => A11yNode {
                role: Role::Button,
                label: format!("{}, item {} of {}", names.get(*i).map(String::as_str).unwrap_or(""), i + 1, k),
                value: None,
                actions: vec!["Open"],
                children: Vec::new(),
            },
            CardKind::Overflow { hidden } => A11yNode {
                role: Role::Button,
                label: format!("{hidden} more items"),
                value: None,
                actions: vec!["Open folder"],
                children: Vec::new(),
            },
        })
        .collect();
    A11yNode {
        role: Role::Group,
        label: plan.container_label(),
        value: Some(folder_name.to_string()),
        actions: vec!["Collapse"],
        children,
    }
}

/// Text dump, one node per line, children indented (the apps/files a11y_tree pattern).
pub fn dump(node: &A11yNode) -> String {
    fn go(n: &A11yNode, depth: usize, out: &mut String) {
        out.push_str(&format!(
            "{}{:?} \"{}\"{}{}\n",
            "  ".repeat(depth),
            n.role,
            n.label,
            n.value.as_ref().map(|v| format!(" value=\"{v}\"")).unwrap_or_default(),
            if n.actions.is_empty() { String::new() } else { format!(" actions=[{}]", n.actions.join(",")) },
        ));
        for c in &n.children {
            go(c, depth + 1, out);
        }
    }
    let mut s = String::new();
    go(node, 0, &mut s);
    s
}

#[cfg(test)]
mod tests {
    use super::super::cap::plan;
    use super::*;

    fn names(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("file{i}")).collect()
    }

    #[test]
    fn gathered_is_one_group_with_no_children() {
        let n = gathered("Downloads", 172, false);
        assert_eq!(n.role, Role::Group);
        assert_eq!(n.label, "Downloads");
        assert_eq!(n.value.as_deref(), Some("172 items"));
        assert_eq!(n.actions, vec!["Open", "Expand"]);
        assert!(n.children.is_empty());
        assert_eq!(gathered("Downloads", 3, true).value.as_deref(), Some("3 items, stale"));
    }

    #[test]
    fn unfurled_172_item_sheaf_dump_has_exact_labels_in_arc_order() {
        let p = plan(172).unwrap();
        let tree = unfurled("Downloads", &p, &names(172));
        assert_eq!(tree.label, "expanded, 11 of 172 items");
        assert_eq!(tree.children.len(), 12);
        for i in 0..11 {
            assert_eq!(tree.children[i].label, format!("file{i}, item {} of 11", i + 1));
        }
        assert_eq!(tree.children[11].label, "161 more items");
        let dump = dump(&tree);
        let lines: Vec<&str> = dump.lines().collect();
        assert_eq!(lines.len(), 13);
        assert_eq!(lines[0], "Group \"expanded, 11 of 172 items\" value=\"Downloads\" actions=[Collapse]");
        assert_eq!(lines[1], "  Button \"file0, item 1 of 11\" actions=[Open]");
        assert_eq!(lines[11], "  Button \"file10, item 11 of 11\" actions=[Open]");
        assert_eq!(lines[12], "  Button \"161 more items\" actions=[Open folder]");
    }

    #[test]
    fn small_sheaf_has_no_overflow_label() {
        let tree = unfurled("Docs", &plan(3).unwrap(), &names(3));
        assert_eq!(tree.label, "expanded, 3 of 3 items");
        assert_eq!(tree.children[2].label, "file2, item 3 of 3");
        assert!(!dump(&tree).contains("more items"));
    }

    #[test]
    fn card_shadow_never_drops_below_floor() {
        assert!(CARD_SHADOW_ALPHA >= 0.16);
        assert_eq!(card_shadow_alpha(CARD_SHADOW_ALPHA), 0.22);
        assert_eq!(card_shadow_alpha(0.05), 0.16);
        assert_eq!(card_shadow_alpha(0.0), 0.16);
        assert!(COUNT_CHIP_MONOCHROME_TEMPLATE);
    }
}
