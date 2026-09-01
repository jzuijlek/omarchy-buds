//! PipeWire / Pulse card profiles for a Galaxy Buds MAC, parsed from
//! `pactl -f json` output. The buds are not asked: this is the host codec.

use serde::{Deserialize, Serialize};

const A2DP_PREFIX: &str = "a2dp-sink";
const HEADSET_PREFIX: &str = "headset-head-unit";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CodecOption {
    pub value: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CodecStatus {
    pub card: String,
    pub active: String,
    pub codec: String,
    pub mode: String,
    pub options: Vec<CodecOption>,
}

pub fn card_name(address: &str) -> String {
    format!("bluez_card.{}", address.replace(':', "_"))
}

fn pretty_codec(codec: &str) -> String {
    let lower = codec.to_ascii_lowercase();
    match lower.as_str() {
        "sbc" => "SBC".into(),
        "sbc_xq" => "SBC-XQ".into(),
        "aac" => "AAC".into(),
        "ldac" => "LDAC".into(),
        "aptx" => "aptX".into(),
        "aptx_hd" => "aptX HD".into(),
        "aptx_ll" => "aptX LL".into(),
        "aptx_ll_duplex" => "aptX LL duplex".into(),
        "aptx_duplex" => "aptX duplex".into(),
        "faststream" => "FastStream".into(),
        "faststream_duplex" => "FastStream duplex".into(),
        "lc3" => "LC3".into(),
        "opus_05" => "Opus".into(),
        "opus_05_duplex" => "Opus duplex".into(),
        "opus_05_pro" => "Opus Pro".into(),
        "msbc" => "mSBC".into(),
        "cvsd" => "CVSD".into(),
        "lc3_swb" => "LC3-SWB".into(),
        _ => lower.replace('_', "-").to_ascii_uppercase(),
    }
}

fn codec_label(profile_name: &str, description: &str) -> String {
    for prefix in [format!("{A2DP_PREFIX}-"), format!("{HEADSET_PREFIX}-")] {
        if let Some(rest) = profile_name.strip_prefix(&prefix) {
            return pretty_codec(rest);
        }
    }
    // PipeWire often puts AAC only on the generic a2dp-sink profile, named
    // in the description, with no a2dp-sink-aac to pin. Read that before
    // falling back to Auto.
    if let Some(after) = find_codec_word(description) {
        return pretty_codec(&after);
    }
    if profile_name == A2DP_PREFIX {
        "Auto".into()
    } else {
        String::new()
    }
}

fn find_codec_word(description: &str) -> Option<String> {
    // Sample: "Headset Head Unit (HSP/HFP, codec MSBC)"
    let lower = description.to_ascii_lowercase();
    let idx = lower.find("codec ")?;
    let rest = &description[idx + 6..];
    let word = rest
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-'))
        .next()
        .unwrap_or("");
    if word.is_empty() {
        None
    } else {
        Some(word.trim_end_matches(')').to_string())
    }
}

fn active_codec(sinks: &serde_json::Value, address: &str) -> String {
    let Some(list) = sinks.as_array() else {
        return String::new();
    };
    let address = address.to_ascii_uppercase();
    for sink in list {
        let props = sink.get("properties").and_then(|v| v.as_object());
        let Some(props) = props else {
            continue;
        };
        let sink_addr = props
            .get("api.bluez5.address")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_uppercase();
        if sink_addr != address {
            continue;
        }
        return props
            .get("api.bluez5.codec")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
    }
    String::new()
}

/// Parse `pactl -f json list cards` plus `list sinks` for one MAC.
/// Sample cards JSON: a `bluez_card.40_35_E6_0C_B4_A1` object whose
/// `profiles` map has `a2dp-sink`, `a2dp-sink-sbc`, and headset entries
/// with `available` / `description`.
pub fn read_codecs(cards_json: &str, sinks_json: &str, address: &str) -> Option<CodecStatus> {
    let cards: serde_json::Value = serde_json::from_str(cards_json).ok()?;
    let sinks: serde_json::Value = serde_json::from_str(if sinks_json.trim().is_empty() {
        "[]"
    } else {
        sinks_json
    })
    .unwrap_or(serde_json::json!([]));

    let want = card_name(&address.to_ascii_uppercase());
    let list = cards.as_array()?;
    for card in list {
        if card.get("name").and_then(|v| v.as_str()) != Some(want.as_str()) {
            continue;
        }
        let active = card
            .get("active_profile")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let family = if active.starts_with(HEADSET_PREFIX) {
            HEADSET_PREFIX
        } else {
            A2DP_PREFIX
        };
        let profiles = card.get("profiles").and_then(|v| v.as_object());
        let mut options = Vec::new();
        if let Some(profiles) = profiles {
            for (name, info) in profiles {
                if !name.starts_with(family) {
                    continue;
                }
                if info.get("available").and_then(|v| v.as_str()) == Some("no") {
                    continue;
                }
                let description = info
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let label = codec_label(name, description);
                if label.is_empty() {
                    continue;
                }
                options.push(CodecOption {
                    value: name.clone(),
                    label,
                });
            }
        }
        options.sort_by(|a, b| {
            let a_auto = a.value != family;
            let b_auto = b.value != family;
            a_auto.cmp(&b_auto).then_with(|| a.label.cmp(&b.label))
        });
        let codec = pretty_codec(&active_codec(&sinks, address));
        let active_in_family = if active.starts_with(family) {
            active
        } else {
            String::new()
        };
        return Some(CodecStatus {
            card: want,
            active: active_in_family,
            codec,
            mode: if family == HEADSET_PREFIX {
                "headset".into()
            } else {
                "a2dp".into()
            },
            options,
        });
    }
    None
}

#[cfg(test)]
mod test {
    use super::*;

    const CARDS: &str = r#"[
      {"name": "alsa_card.pci", "profiles": {}},
      {"name": "bluez_card.40_35_E6_0C_B4_A1",
       "active_profile": "a2dp-sink",
       "profiles": {
         "a2dp-sink": {"available": "yes"},
         "a2dp-sink-sbc": {"available": "yes"},
         "a2dp-sink-sbc_xq": {"available": "yes"},
         "a2dp-sink-ldac": {"available": "no"},
         "headset-head-unit": {"available": "yes",
                               "description": "Headset Head Unit (HSP/HFP, codec MSBC)"},
         "headset-head-unit-cvsd": {"available": "yes"}
       }}
    ]"#;

    const SINKS: &str = r#"[
      {"name": "bluez_output.40_35_E6_0C_B4_A1.1",
       "properties": {"api.bluez5.address": "40:35:E6:0C:B4:A1", "api.bluez5.codec": "aac"}}
    ]"#;

    #[test]
    fn offers_auto_and_the_pinned_profiles() {
        let codecs = read_codecs(CARDS, SINKS, "40:35:E6:0C:B4:A1").unwrap();
        let labels: Vec<_> = codecs.options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels, ["Auto", "SBC", "SBC-XQ"]);
        assert_eq!(codecs.mode, "a2dp");
        assert_eq!(codecs.options[0].value, "a2dp-sink");
        assert!(!labels.contains(&"LDAC"));
        assert!(read_codecs(CARDS, SINKS, "AA:BB:CC:DD:EE:FF").is_none());
    }

    #[test]
    fn codec_in_use_comes_from_the_sink() {
        let codecs = read_codecs(CARDS, SINKS, "40:35:E6:0C:B4:A1").unwrap();
        assert_eq!(codecs.active, "a2dp-sink");
        assert_eq!(codecs.codec, "AAC");
    }

    #[test]
    fn generic_a2dp_sink_with_aac_in_the_description_is_aac() {
        let mut cards: serde_json::Value = serde_json::from_str(CARDS).unwrap();
        for card in cards.as_array_mut().unwrap() {
            if card["name"].as_str().unwrap().starts_with("bluez_card") {
                card["profiles"]["a2dp-sink"]["description"] =
                    serde_json::json!("High Fidelity Playback (A2DP Sink, codec AAC)");
            }
        }
        let codecs = read_codecs(&cards.to_string(), SINKS, "40:35:E6:0C:B4:A1").unwrap();
        let labels: Vec<_> = codecs.options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels, ["AAC", "SBC", "SBC-XQ"]);
        assert_eq!(codecs.options[0].value, "a2dp-sink");
    }

    #[test]
    fn codec_labels_are_written_the_way_people_say_them() {
        assert_eq!(codec_label("a2dp-sink-sbc_xq", ""), "SBC-XQ");
        assert_eq!(codec_label("a2dp-sink-aptx_hd", ""), "aptX HD");
        assert_eq!(codec_label("a2dp-sink-ldac", ""), "LDAC");
        assert_eq!(codec_label("a2dp-sink-brand_new", ""), "BRAND-NEW");
        assert_eq!(codec_label("a2dp-sink", ""), "Auto");
        assert_eq!(
            codec_label("a2dp-sink", "High Fidelity Playback (A2DP Sink, codec AAC)"),
            "AAC"
        );
    }

    #[test]
    fn call_codecs_replace_the_music_ones_while_the_mic_is_open() {
        let mut cards: serde_json::Value = serde_json::from_str(CARDS).unwrap();
        for card in cards.as_array_mut().unwrap() {
            if card["name"].as_str().unwrap().starts_with("bluez_card") {
                card["active_profile"] = serde_json::json!("headset-head-unit");
            }
        }
        let codecs = read_codecs(&cards.to_string(), SINKS, "40:35:E6:0C:B4:A1").unwrap();
        let labels: Vec<_> = codecs.options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels, ["mSBC", "CVSD"]);
        assert_eq!(codecs.mode, "headset");
        assert_eq!(codecs.active, "headset-head-unit");
    }
}
