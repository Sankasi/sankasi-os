//! BL2029: the transition catalogue (docs/design/fluid.md section 9.1). Transitions are a closed set of types, each resolving
//! to a named Appendix B token pair for the way in and the way out; an unknown name is an error, never a default.
//!
//! The pairs follow the families of section 10: what changes light (opacity, blur, content, glass) takes a light token,
//! what moves or resizes takes a geometry token, a symbol swap takes `micro.symbol`, and identity is `instant`.

use crate::fluid::{self, Family};

/// The closed set of transition types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransitionType {
    Opacity,
    Move,
    Scale,
    Slide,
    Push,
    BlurReplace,
    Identity,
    Asymmetric,
    Content,
    Symbol,
    Glass,
}

/// The token a transition plays in with and the token it plays out with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenPair {
    pub enter: String,
    pub exit: String,
}

impl TransitionType {
    pub const ALL: [TransitionType; 11] = [
        TransitionType::Opacity,
        TransitionType::Move,
        TransitionType::Scale,
        TransitionType::Slide,
        TransitionType::Push,
        TransitionType::BlurReplace,
        TransitionType::Identity,
        TransitionType::Asymmetric,
        TransitionType::Content,
        TransitionType::Symbol,
        TransitionType::Glass,
    ];

    /// The name a component writes.
    pub fn name(self) -> &'static str {
        match self {
            TransitionType::Opacity => "opacity",
            TransitionType::Move => "move",
            TransitionType::Scale => "scale",
            TransitionType::Slide => "slide",
            TransitionType::Push => "push",
            TransitionType::BlurReplace => "blur-replace",
            TransitionType::Identity => "identity",
            TransitionType::Asymmetric => "asymmetric",
            TransitionType::Content => "content",
            TransitionType::Symbol => "symbol",
            TransitionType::Glass => "glass",
        }
    }

    /// The type of a name; None for a name outside the set.
    pub fn parse(name: &str) -> Option<TransitionType> {
        Self::ALL.iter().copied().find(|t| t.name() == name)
    }

    /// The token pair of the type. `Asymmetric` has no pair of its own: it takes the two tokens given.
    fn pair(self) -> Option<(&'static str, &'static str)> {
        Some(match self {
            TransitionType::Opacity | TransitionType::Content => ("light.fade", "light.fade"),
            TransitionType::Move | TransitionType::Slide | TransitionType::Push => ("geometry.standard", "geometry.standard"),
            // a window or panel scaling in and out is the standard geometry spring (fluid.md 12.3)
            TransitionType::Scale => ("geometry.standard", "geometry.standard"),
            TransitionType::BlurReplace | TransitionType::Glass => ("light.settle", "light.fade"),
            TransitionType::Identity => ("instant", "instant"),
            TransitionType::Symbol => ("micro.symbol", "micro.symbol"),
            TransitionType::Asymmetric => return None,
        })
    }
}

/// Resolve a transition by name to its token pair. `asymmetric` needs `enter` and `exit` (distinct tokens); the other types
/// take none. Every token must exist in Appendix B.
pub fn resolve(name: &str, asymmetric: Option<(&str, &str)>) -> Result<TokenPair, String> {
    let t = TransitionType::parse(name).ok_or_else(|| format!("unknown transition '{name}': the types are {}", TransitionType::ALL.map(|t| t.name()).join(", ")))?;
    let (enter, exit) = match (t, asymmetric) {
        (TransitionType::Asymmetric, Some((i, o))) if i != o => (i.to_string(), o.to_string()),
        (TransitionType::Asymmetric, Some(_)) => return Err("asymmetric takes two different tokens, one in and one out".into()),
        (TransitionType::Asymmetric, None) => return Err("asymmetric needs an in token and an out token".into()),
        (_, Some(_)) => return Err(format!("'{name}' has its own token pair and takes none")),
        (t, None) => {
            let (i, o) = t.pair().expect("every type but asymmetric has a pair");
            (i.to_string(), o.to_string())
        }
    };
    for tok in [&enter, &exit] {
        if fluid::token(tok).is_none() {
            return Err(format!("transition '{name}': unknown motion token '{tok}'"));
        }
    }
    Ok(TokenPair { enter, exit })
}

/// The family of the pair's tokens (a transition moves geometry or changes light, never both with one token).
pub fn family(pair: &TokenPair) -> Option<Family> {
    let a = fluid::token(&pair.enter)?.family;
    (fluid::token(&pair.exit)?.family == a).then_some(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_type_resolves_to_its_token_pair_and_asymmetric_takes_distinct_tokens() {
        let table: [(&str, &str, &str); 10] = [
            ("opacity", "light.fade", "light.fade"),
            ("move", "geometry.standard", "geometry.standard"),
            ("scale", "geometry.standard", "geometry.standard"),
            ("slide", "geometry.standard", "geometry.standard"),
            ("push", "geometry.standard", "geometry.standard"),
            ("blur-replace", "light.settle", "light.fade"),
            ("identity", "instant", "instant"),
            ("content", "light.fade", "light.fade"),
            ("symbol", "micro.symbol", "micro.symbol"),
            ("glass", "light.settle", "light.fade"),
        ];
        for (name, i, o) in table {
            let p = resolve(name, None).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!((p.enter.as_str(), p.exit.as_str()), (i, o), "{name}");
        }
        // asymmetric: distinct in and out tokens
        let p = resolve("asymmetric", Some(("geometry.emphasis", "geometry.quick"))).unwrap();
        assert_eq!((p.enter.as_str(), p.exit.as_str()), ("geometry.emphasis", "geometry.quick"));
        assert!(resolve("asymmetric", Some(("light.fade", "light.fade"))).is_err(), "the same token twice is symmetric");
        assert!(resolve("asymmetric", None).is_err());
        assert!(resolve("asymmetric", Some(("geometry.standard", "no.such.token"))).unwrap_err().contains("no.such.token"));
        // the set is closed
        let e = resolve("wobble", None).unwrap_err();
        assert!(e.contains("unknown transition 'wobble'") && e.contains("blur-replace"), "{e}");
        assert!(resolve("opacity", Some(("light.fade", "light.settle"))).is_err());
        assert_eq!(TransitionType::ALL.len(), 11);
    }

    #[test]
    fn every_pair_is_made_of_one_family() {
        for t in TransitionType::ALL {
            if t == TransitionType::Asymmetric {
                continue;
            }
            let p = resolve(t.name(), None).unwrap();
            let (a, b) = (fluid::token(&p.enter).unwrap().family, fluid::token(&p.exit).unwrap().family);
            assert_eq!(a, b, "{}: in and out are the same family", t.name());
        }
    }
}
