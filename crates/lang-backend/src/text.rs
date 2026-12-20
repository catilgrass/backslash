use mc_profile::{BackendProfile, TextEncoding};
use std::fmt::Write as _;

use super::json_string;

/// A resolved text component whose encoding depends on the backend profile.
pub enum TextComponent {
    /// A constant text component.
    Text(String),
    /// A scoreboard text component.
    Score {
        /// Score holder.
        holder: String,
        /// Scoreboard objective.
        objective: String,
    },
    /// An entity NBT text component.
    Nbt {
        /// NBT path in the current execution entity.
        path: String,
    },
}

impl TextComponent {
    /// Encodes this component with the profile's text-component format.
    pub fn encode(&self, profile: &BackendProfile) -> String {
        match profile.text.encoding {
            TextEncoding::Json => self.encode_json(),
            TextEncoding::Snbt => self.encode_snbt(),
        }
    }

    fn encode_json(&self) -> String {
        match self {
            Self::Text(text) => format!("{{\"text\":{}}}", json_string(text)),
            Self::Score { holder, objective } => format!(
                "{{\"score\":{{\"name\":{},\"objective\":{}}}}}",
                json_string(holder),
                json_string(objective)
            ),
            Self::Nbt { path } => format!(
                "{{\"nbt\":{},\"entity\":\"@s\",\"interpret\":false}}",
                json_string(path)
            ),
        }
    }

    fn encode_snbt(&self) -> String {
        match self {
            Self::Text(text) => format!("{{text:{}}}", snbt_string(text)),
            Self::Score { holder, objective } => format!(
                "{{score:{{name:{},objective:{}}}}}",
                snbt_string(holder),
                snbt_string(objective)
            ),
            Self::Nbt { path } => format!(
                "{{nbt:{},entity:\"@s\",interpret:false}}",
                snbt_string(path)
            ),
        }
    }
}

/// Quotes a string for SNBT while keeping a generated function line single-line.
fn snbt_string(text: &str) -> String {
    let mut output = String::with_capacity(text.len() + 2);
    output.push('"');
    for character in text.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\u{08}' => output.push_str("\\b"),
            '\u{0c}' => output.push_str("\\f"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            other if other.is_control() => {
                let _ = write!(&mut output, "\\u{:04x}", u32::from(other));
            }
            other => output.push(other),
        }
    }
    output.push('"');
    output
}

#[cfg(test)]
mod tests {
    use super::{TextComponent, snbt_string};
    use mc_profile::{ProfileId, profile};

    #[test]
    fn json_component_encoding_matches_the_existing_shapes() {
        let json = profile(ProfileId::V1_20_1);
        assert_eq!(
            TextComponent::Text("hi \"there\"\n".to_owned()).encode(json),
            "{\"text\":\"hi \\\"there\\\"\\n\"}"
        );
        assert_eq!(
            TextComponent::Score {
                holder: "@s".to_owned(),
                objective: "obj".to_owned(),
            }
            .encode(json),
            "{\"score\":{\"name\":\"@s\",\"objective\":\"obj\"}}"
        );
        assert_eq!(
            TextComponent::Nbt {
                path: "Health".to_owned(),
            }
            .encode(json),
            "{\"nbt\":\"Health\",\"entity\":\"@s\",\"interpret\":false}"
        );
    }

    #[test]
    fn snbt_component_encoding_uses_snbt_keys_and_strings() {
        let snbt = profile(ProfileId::V1_21_5);
        assert_eq!(
            TextComponent::Text("hi \"there\"\n".to_owned()).encode(snbt),
            "{text:\"hi \\\"there\\\"\\n\"}"
        );
        assert_eq!(
            TextComponent::Score {
                holder: "@s".to_owned(),
                objective: "obj".to_owned(),
            }
            .encode(snbt),
            "{score:{name:\"@s\",objective:\"obj\"}}"
        );
        assert_eq!(
            TextComponent::Nbt {
                path: "Health".to_owned(),
            }
            .encode(snbt),
            "{nbt:\"Health\",entity:\"@s\",interpret:false}"
        );
    }

    #[test]
    fn snbt_strings_escape_quotes_backslashes_and_controls() {
        assert_eq!(
            snbt_string("a\"b\\c\nd\te\u{08}f\u{0c}g\u{1}h"),
            "\"a\\\"b\\\\c\\nd\\te\\bf\\fg\\u0001h\""
        );
    }
}
