//! BL1862: motion family enforcement (docs/design/fluid.md section 10 rule 1). A property is either a light property (opacity,
//! tint, blur radius, colour) or a geometry property (position, size, corner radius, layout); the runtime refuses to animate one
//! with the other family's token, so a fade never travels. The check is over every property and every token.

use sankasi_motion::fluid::{self, resolve, Family, Property, Settings};

const LIGHT: [Property; 4] = [Property::Opacity, Property::Color, Property::Tint, Property::BlurRadius];
const GEOMETRY: [Property; 4] = [Property::Position, Property::Size, Property::CornerRadius, Property::Layout];

#[test]
fn opacity_with_geometry_standard_and_position_with_light_fade_are_refused_naming_property_and_token() {
    let s = Settings::default();
    let e = resolve("geometry.standard", Property::Opacity, &s).unwrap_err();
    assert!(e.contains("Opacity") && e.contains("geometry.standard"), "{e}");
    let e = resolve("light.fade", Property::Position, &s).unwrap_err();
    assert!(e.contains("Position") && e.contains("light.fade"), "{e}");
    // the valid pairings succeed
    assert!(resolve("light.fade", Property::Opacity, &s).is_ok());
    assert!(resolve("geometry.standard", Property::Position, &s).is_ok());
}

#[test]
fn every_light_property_refuses_every_geometry_and_direct_token_and_every_geometry_property_refuses_every_light_token() {
    let s = Settings::default();
    for t in fluid::tokens() {
        for p in LIGHT {
            let r = resolve(&t.name, p, &s);
            match t.family {
                Family::Geometry | Family::Direct => {
                    let e = r.unwrap_err();
                    assert!(e.contains(&format!("{p:?}")) && e.contains(&t.name), "{p:?} with {}: {e}", t.name);
                }
                Family::Light | Family::None => assert!(r.is_ok(), "{p:?} with {} must resolve", t.name),
            }
        }
        for p in GEOMETRY {
            let r = resolve(&t.name, p, &s);
            match t.family {
                Family::Light => {
                    let e = r.unwrap_err();
                    assert!(e.contains(&format!("{p:?}")) && e.contains(&t.name), "{p:?} with {}: {e}", t.name);
                }
                Family::Geometry | Family::Direct | Family::None => assert!(r.is_ok(), "{p:?} with {} must resolve", t.name),
            }
        }
    }
}

#[test]
fn the_refusal_holds_under_reduce_motion_too() {
    let reduce = Settings { reduce_motion: true, ..Settings::default() };
    assert!(resolve("geometry.standard", Property::Opacity, &reduce).is_err());
    assert!(resolve("light.fade", Property::Position, &reduce).is_err());
}
