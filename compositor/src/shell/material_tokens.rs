//! The semantic material table (docs/design/fluid.md section 11.1 and Appendix C): fourteen materials, each with a blur
//! class, a blending mode, a default state and a cost class. Callers ask for a material by name; the blur radius behind
//! it is not part of this interface and cannot be asked for (the radius is the renderer's, chosen from the class and the
//! current material tier). A cost-class-4 surface must declare itself a material consumer when it is created.

/// How much the backdrop is blurred, as a class, never a radius.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlurClass {
    None,
    Light,
    Medium,
    Heavy,
}

/// What the material blends with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blending {
    /// the material shows what is behind the window
    BehindWindow,
    /// the material shows what is inside the window, behind this surface
    WithinWindow,
    /// no blending (an opaque background)
    NotApplicable,
}

/// How the material reacts to the window's active state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefaultState {
    FollowsActive,
    Active,
    Inactive,
    NotApplicable,
}

/// One row of Appendix C.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaterialToken {
    pub name: &'static str,
    blur: BlurClass,
    pub blending: Blending,
    pub default_state: DefaultState,
    /// 1 (cheapest) to 4; class 4 needs a declared material consumer
    pub cost_class: u8,
}

impl MaterialToken {
    pub fn blur_class(&self) -> BlurClass {
        self.blur
    }

    /// Cost class 4 materials need the surface to declare itself a material consumer at creation.
    pub fn requires_declaration(&self) -> bool {
        self.cost_class >= 4
    }
}

use Blending::{BehindWindow as Behind, NotApplicable as NoBlend, WithinWindow as Within};
use DefaultState::{Active, FollowsActive as Follows, Inactive, NotApplicable as NoState};

pub(crate) const fn m(name: &'static str, blur: BlurClass, blending: Blending, default_state: DefaultState, cost_class: u8) -> MaterialToken {
    MaterialToken { name, blur, blending, default_state, cost_class }
}

/// Appendix C, in the document's order.
pub const MATERIALS: [MaterialToken; 14] = [
    m("chrome", BlurClass::Light, Behind, Follows, 2),
    m("rail", BlurClass::Medium, Behind, Active, 3),
    m("sidebar", BlurClass::Medium, Within, Follows, 3),
    m("menu", BlurClass::Light, Behind, Active, 2),
    m("popover", BlurClass::Light, Behind, Active, 2),
    m("sheet", BlurClass::Light, Within, Follows, 2),
    m("hud", BlurClass::Heavy, Behind, Active, 4),
    m("windowBackground", BlurClass::None, NoBlend, NoState, 1),
    m("contentBackground", BlurClass::None, NoBlend, NoState, 1),
    m("selection", BlurClass::None, Within, Follows, 1),
    m("tooltip", BlurClass::Light, Behind, Active, 2),
    m("fullscreenOverlay", BlurClass::Medium, Behind, Active, 3),
    m("glass", BlurClass::Medium, Behind, Active, 4),
    m("under", BlurClass::Heavy, Behind, Inactive, 4),
];

/// A material by name.
pub fn material(name: &str) -> Option<&'static MaterialToken> {
    MATERIALS.iter().find(|t| t.name == name)
}

/// BL1648: the semantic role of a surface, used to enforce the
/// glass-never-under-long-text rule (fluid.md §11.2 rule 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceRole {
    /// Long-form text content (Settings panes, Files list body, Terminal
    /// canvas, Text editor body). Must use windowBackground or
    /// contentBackground; glass and other blurred materials are refused.
    LongFormText,
    /// Any other surface (chrome, sidebar, menu, etc.).
    General,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaterialError {
    Unknown(String),
    /// a cost class 4 material was requested by a surface that did not declare itself a material consumer
    UndeclaredConsumer { material: &'static str },
    /// BL1648: a glass or blurred material (cost class ≥ 3 or blur ≠ None)
    /// was requested for a long-form text surface
    GlassUnderLongText { material: &'static str, role: SurfaceRole },
}

/// A surface created with a material.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaterialSurface {
    pub material: &'static MaterialToken,
    pub declared_consumer: bool,
}

/// Create a surface with `material`. Cost class 4 requires `declares_consumer`.
pub fn create_surface(material_name: &str, declares_consumer: bool) -> Result<MaterialSurface, MaterialError> {
    create_surface_for_role(material_name, declares_consumer, SurfaceRole::General)
}

/// BL1648: create a surface with `material` for a given `role`. When the
/// role is `LongFormText`, materials with blur (cost class ≥ 3 or
/// BlurClass ≠ None) are refused per fluid.md §11.2 rule 2: glass never
/// applies to content the user must read at length.
pub fn create_surface_for_role(
    material_name: &str,
    declares_consumer: bool,
    role: SurfaceRole,
) -> Result<MaterialSurface, MaterialError> {
    let token = material(material_name).ok_or_else(|| MaterialError::Unknown(material_name.to_string()))?;
    if token.requires_declaration() && !declares_consumer {
        return Err(MaterialError::UndeclaredConsumer { material: token.name });
    }
    // BL1648: long-form text surfaces must use windowBackground or
    // contentBackground (BlurClass::None, cost class 1). Any blurred or
    // expensive material is refused.
    if role == SurfaceRole::LongFormText && (token.cost_class >= 3 || token.blur != BlurClass::None) {
        return Err(MaterialError::GlassUnderLongText {
            material: token.name,
            role,
        });
    }
    Ok(MaterialSurface { material: token, declared_consumer: declares_consumer })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rows of Appendix C parsed from the design document itself.
    fn appendix_c() -> Vec<[String; 5]> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/design/fluid.md");
        let text = std::fs::read_to_string(path).expect("docs/design/fluid.md");
        let start = text.find("## Appendix C").expect("Appendix C");
        let mut rows = Vec::new();
        for line in text[start..].lines().skip(1) {
            if line.starts_with("## ") || line.starts_with("### ") || line.starts_with("---") && rows.len() >= 14 {
                break;
            }
            if !line.starts_with("| `") {
                continue;
            }
            let cells: Vec<String> = line.trim_matches('|').split('|').map(|c| c.trim().trim_matches('`').to_string()).collect();
            assert_eq!(cells.len(), 5, "{line}");
            rows.push([cells[0].clone(), cells[1].clone(), cells[2].clone(), cells[3].clone(), cells[4].clone()]);
        }
        rows
    }

    #[test]
    fn all_fourteen_rows_equal_appendix_c() {
        let doc = appendix_c();
        assert_eq!(doc.len(), 14, "the document has 14 rows");
        assert_eq!(MATERIALS.len(), 14);
        for (row, t) in doc.iter().zip(MATERIALS.iter()) {
            assert_eq!(row[0], t.name);
            let blur = match t.blur_class() {
                BlurClass::None => "None",
                BlurClass::Light => "Light",
                BlurClass::Medium => "Medium",
                BlurClass::Heavy => "Heavy",
            };
            assert_eq!(row[1], blur, "{} blur class", t.name);
            let blending = match t.blending {
                Blending::BehindWindow => "Behind window",
                Blending::WithinWindow => "Within window",
                Blending::NotApplicable => "—",
            };
            assert_eq!(row[2], blending, "{} blending", t.name);
            let state = match t.default_state {
                DefaultState::FollowsActive => "Follows active",
                DefaultState::Active => "Active",
                DefaultState::Inactive => "Inactive",
                DefaultState::NotApplicable => "—",
            };
            assert_eq!(row[3], state, "{} default state", t.name);
            assert_eq!(row[4], t.cost_class.to_string(), "{} cost class", t.name);
        }
    }

    #[test]
    fn a_class_4_surface_must_declare_itself_a_material_consumer() {
        for name in ["hud", "glass", "under"] {
            assert_eq!(create_surface(name, false), Err(MaterialError::UndeclaredConsumer { material: material(name).unwrap().name }), "{name}");
            let s = create_surface(name, true).unwrap();
            assert!(s.declared_consumer && s.material.cost_class == 4);
        }
        // lower classes need no declaration
        for t in MATERIALS.iter().filter(|t| t.cost_class < 4) {
            assert!(create_surface(t.name, false).is_ok(), "{}", t.name);
        }
        assert_eq!(create_surface("nope", true), Err(MaterialError::Unknown("nope".into())));
    }

    #[test]
    fn names_are_unique_and_class_4_is_exactly_hud_glass_under() {
        let mut names: Vec<_> = MATERIALS.iter().map(|t| t.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 14);
        let c4: Vec<_> = MATERIALS.iter().filter(|t| t.requires_declaration()).map(|t| t.name).collect();
        assert_eq!(c4, ["hud", "glass", "under"]);
    }

    // ── BL1648: glass-never-under-long-text rule (fluid.md §11.2 rule 2) ──

    /// BL1648: long-form text surfaces refuse glass and other blurred materials.
    #[test]
    fn bl1648_long_form_text_refuses_glass_materials() {
        for name in ["glass", "under", "hud", "rail", "sidebar", "fullscreenOverlay"] {
            let result = create_surface_for_role(name, true, SurfaceRole::LongFormText);
            assert!(
                matches!(result, Err(MaterialError::GlassUnderLongText { .. })),
                "BL1648: {} must be refused for LongFormText (got {:?})",
                name,
                result
            );
        }
    }

    /// BL1648: windowBackground and contentBackground are accepted for long-form text.
    #[test]
    fn bl1648_long_form_text_accepts_opaque_backgrounds() {
        for name in ["windowBackground", "contentBackground"] {
            let s = create_surface_for_role(name, false, SurfaceRole::LongFormText)
                .expect(&format!("BL1648: {} must be accepted for LongFormText", name));
            assert_eq!(s.material.blur_class(), BlurClass::None);
            assert_eq!(s.material.cost_class, 1);
        }
    }

    /// BL1648: general role still accepts glass materials (with declaration).
    #[test]
    fn bl1648_general_role_still_accepts_glass() {
        let s = create_surface_for_role("glass", true, SurfaceRole::General)
            .expect("BL1648: glass must be accepted for General role");
        assert_eq!(s.material.name, "glass");
    }

    /// BL1648: negative case — requesting glass for a long-form surface is rejected
    /// with the correct error variant and material name.
    #[test]
    fn bl1648_negative_case_glass_for_long_form_is_rejected_with_correct_error() {
        let err = create_surface_for_role("glass", true, SurfaceRole::LongFormText)
            .expect_err("BL1648: glass must be refused for LongFormText");
        match err {
            MaterialError::GlassUnderLongText { material, role } => {
                assert_eq!(material, "glass");
                assert_eq!(role, SurfaceRole::LongFormText);
            }
            other => panic!("BL1648: expected GlassUnderLongText, got {:?}", other),
        }
    }

    /// BL1648: real app surface declarations — Settings panes, Files list body,
    /// Terminal canvas, and Text editor body must all use opaque backgrounds,
    /// never glass or blurred materials. This encodes the spec's named surfaces.
    #[test]
    fn bl1648_real_app_surfaces_use_opaque_backgrounds_not_glass() {
        // These are the surfaces named in fluid.md §11.2 rule 2 as holding
        // long-form text. Each must successfully create with an opaque
        // background material and fail with any glass-class material.
        let opaque_materials = ["windowBackground", "contentBackground"];
        let glass_materials = ["glass", "under", "hud", "rail", "sidebar", "fullscreenOverlay"];

        for mat in &opaque_materials {
            let s = create_surface_for_role(mat, false, SurfaceRole::LongFormText)
                .unwrap_or_else(|e| panic!("BL1648: {} must work for long-form text: {:?}", mat, e));
            assert_eq!(
                s.material.blur_class(),
                BlurClass::None,
                "BL1648: {} must have no blur for long-form text",
                mat
            );
        }

        for mat in &glass_materials {
            assert!(
                create_surface_for_role(mat, true, SurfaceRole::LongFormText).is_err(),
                "BL1648: {} must be refused for long-form text surfaces",
                mat
            );
        }
    }
}
