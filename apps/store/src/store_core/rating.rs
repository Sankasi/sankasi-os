//! BL2218: the content rating of an app (AppStream OARS) as an age and a line of text. Each attribute that is not "none" sets a
//! minimum age by its severity (mild 7, moderate 12, intense 18); the app's age is the highest, at least 3. An app that declares
//! no rating at all is Not rated: it is shown (a missing rating is not a reason to hide an app) and labelled so.
use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct ContentAttribute {
    #[serde(rename = "@id", default)]
    pub id: String,
    #[serde(rename = "$value", default)]
    pub level: String,
}

/// `<content_rating type="oars-1.1">` with its `<content_attribute id="...">level</content_attribute>` children.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct ContentRating {
    #[serde(rename = "content_attribute", default)]
    pub attributes: Vec<ContentAttribute>,
}

fn age_of(level: &str) -> u8 {
    match level.trim() {
        "mild" => 7,
        "moderate" => 12,
        "intense" => 18,
        _ => 3,
    }
}

impl ContentRating {
    /// The age from which the app is suitable; None when the app has no rating.
    pub fn age(&self) -> Option<u8> {
        (!self.attributes.is_empty()).then(|| self.attributes.iter().map(|a| age_of(&a.level)).max().unwrap_or(3))
    }

    /// "Ages 12 and up: moderate violence cartoon, mild language profanity" or "Not rated".
    pub fn text(&self) -> String {
        let Some(age) = self.age() else { return "Not rated".into() };
        let mut why: Vec<(u8, String)> = self
            .attributes
            .iter()
            .filter(|a| age_of(&a.level) > 3)
            .map(|a| (age_of(&a.level), format!("{} {}", a.level.trim(), a.id.replace('-', " "))))
            .collect();
        why.sort_by(|a, b| b.0.cmp(&a.0));
        if why.is_empty() {
            format!("Ages {age} and up: nothing of concern declared")
        } else {
            format!("Ages {age} and up: {}", why.iter().map(|(_, s)| s.as_str()).collect::<Vec<_>>().join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rating(attrs: &[(&str, &str)]) -> ContentRating {
        ContentRating { attributes: attrs.iter().map(|(i, l)| ContentAttribute { id: i.to_string(), level: l.to_string() }).collect() }
    }

    #[test]
    fn the_age_is_the_highest_severity_and_no_rating_is_not_rated() {
        assert_eq!(rating(&[("violence-cartoon", "none")]).age(), Some(3));
        assert_eq!(rating(&[("violence-cartoon", "mild"), ("language-profanity", "moderate")]).age(), Some(12));
        assert_eq!(rating(&[("drugs-alcohol", "intense")]).age(), Some(18));
        assert_eq!(ContentRating::default().age(), None);
        assert_eq!(ContentRating::default().text(), "Not rated");
        assert_eq!(rating(&[("language-profanity", "moderate"), ("violence-cartoon", "mild")]).text(), "Ages 12 and up: moderate language profanity, mild violence cartoon");
    }
}
