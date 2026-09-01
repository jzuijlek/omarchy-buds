//! Shared between `galaxybudsd` and `galaxybudsctl`, so the status schema,
//! SPP framing and the two paths that matter (state file, control socket)
//! have exactly one definition.

mod codec;
mod models;
mod protocol;

pub use codec::{card_name, read_codecs, CodecOption, CodecStatus};
pub use models::{
    identify, looks_like_galaxy_buds_name, model_from_colored_id, model_from_name, Framing, Model,
    SppKind, DEVICE_ID_PREFIX, EOM, LEGACY_EOM, LEGACY_SOM, SOM, SPP_LEGACY, SPP_NEW, SPP_SMEP,
    SPP_STANDARD, SPP_UUID,
};
pub use protocol::{
    apply_frame, crc16_xmodem, decode_frame, encode, encode_for_model, feed_frames,
    feed_frames_for_model, AncMode, Placement, MSG_EXTENDED_STATUS, MSG_NOISE_CONTROLS,
    MSG_NOISE_CONTROLS_UPDATE, MSG_SET_SEAMLESS_CONNECTION, MSG_SET_SPATIAL_AUDIO, MSG_STATUS,
};

use std::env;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Highest schema version this crate writes. Bump this, and the version this
/// plugin's `Model.js` reads, together.
pub const SCHEMA_VERSION: u32 = 1;

/// Wire values for ANC mode. These are Samsung's own noise-control bytes,
/// unrenumbered, so the panel never has to guess what a raw int meant.
pub mod anc {
    pub const UNKNOWN: i32 = -1;
    pub const OFF: i32 = 0;
    pub const ANC: i32 = 1;
    pub const AMBIENT: i32 = 2;
    pub const ADAPTIVE: i32 = 3;
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct BudStatus {
    pub available: bool,
    pub level: i32,
    pub charging: bool,
    pub in_case: bool,
    pub wearing: bool,
}

impl BudStatus {
    pub fn unknown() -> Self {
        Self {
            available: false,
            level: -1,
            charging: false,
            in_case: false,
            wearing: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct CaseStatus {
    pub available: bool,
    pub level: i32,
    pub charging: bool,
}

impl CaseStatus {
    pub fn unknown() -> Self {
        Self {
            available: false,
            level: -1,
            charging: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Status {
    pub schema_version: u32,
    pub connected: bool,
    pub device_name: String,
    pub model: Model,
    pub model_name: String,
    #[serde(default)]
    pub anc_modes: Vec<i32>,
    #[serde(default = "default_has_case")]
    pub has_case: bool,
    pub anc_mode: i32,
    pub left: BudStatus,
    pub right: BudStatus,
    pub case: CaseStatus,
    /// 360 Audio. Omitted when this pair has no measured offset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spatial: Option<bool>,
    /// Seamless Connection (Quick connect). Omitted when unreported.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seamless: Option<bool>,
    /// PipeWire A2DP/headset profiles for this pair's card. Omitted without pactl.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codec: Option<CodecStatus>,
}

fn default_has_case() -> bool {
    true
}

impl Default for Status {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            connected: false,
            device_name: String::new(),
            model: Model::Unknown,
            model_name: String::new(),
            anc_modes: Vec::new(),
            has_case: true,
            anc_mode: anc::UNKNOWN,
            left: BudStatus::unknown(),
            right: BudStatus::unknown(),
            case: CaseStatus::unknown(),
            spatial: None,
            seamless: None,
            codec: None,
        }
    }
}

impl Status {
    pub fn apply_model(&mut self, model: Model) {
        self.model = model;
        self.model_name = model.display_name().to_string();
        self.anc_modes = model.anc_modes().to_vec();
        self.has_case = model.has_case_battery();
        if !model.has_spatial() {
            self.spatial = None;
        }
        if !model.has_seamless() {
            self.seamless = None;
        }
    }

    pub fn supports_anc(&self, mode: i32) -> bool {
        self.anc_modes.contains(&mode)
    }

    /// One line of compact JSON, the whole wire format. `Model.js` parses
    /// this by key, not by position, so field order here is not load-bearing.
    pub fn render(&self) -> String {
        serde_json::to_string(self).expect("Status always serializes")
    }
}

/// `$XDG_STATE_HOME/galaxybuds/status.json`, falling back to
/// `$HOME/.local/state` the same way the XDG base directory spec does.
pub fn state_path() -> PathBuf {
    let base = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = env::var_os("HOME").expect("HOME must be set");
            PathBuf::from(home).join(".local/state")
        });
    base.join("galaxybuds").join("status.json")
}

/// `$XDG_RUNTIME_DIR/galaxybuds.sock`. Returns `None` when
/// `XDG_RUNTIME_DIR` is unset rather than falling back to `/tmp`.
pub fn socket_path() -> Option<PathBuf> {
    let dir = env::var_os("XDG_RUNTIME_DIR")?;
    if dir.is_empty() {
        return None;
    }
    Some(PathBuf::from(dir).join("galaxybuds.sock"))
}

/// A verb sent over the control socket, one line, newline-terminated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verb {
    Anc(i32),
    Spatial(bool),
    Seamless(bool),
    Codec(String),
    Refresh,
}

pub fn parse_verb(raw: &str) -> Result<Verb, String> {
    let raw = raw.trim();
    if raw == "refresh" {
        return Ok(Verb::Refresh);
    }

    let (name, payload) = raw
        .split_once(':')
        .ok_or_else(|| format!("malformed verb (expected \"name:value\"): {raw:?}"))?;

    match name {
        "anc" => match payload {
            "off" => Ok(Verb::Anc(anc::OFF)),
            "anc" | "active" => Ok(Verb::Anc(anc::ANC)),
            "ambient" | "aware" | "transparency" => Ok(Verb::Anc(anc::AMBIENT)),
            "adaptive" => Ok(Verb::Anc(anc::ADAPTIVE)),
            other => Err(format!("unknown anc mode: {other:?}")),
        },
        "spatial" => parse_on_off(payload).map(Verb::Spatial),
        "seamless" => parse_on_off(payload).map(Verb::Seamless),
        "codec" => {
            if payload.is_empty() {
                Err("malformed verb (expected \"codec:<profile>\"): empty profile".into())
            } else {
                Ok(Verb::Codec(payload.to_string()))
            }
        }
        other => Err(format!("unknown verb: {other:?}")),
    }
}

fn parse_on_off(payload: &str) -> Result<bool, String> {
    match payload {
        "on" => Ok(true),
        "off" => Ok(false),
        other => Err(format!("unknown on/off value: {other:?}")),
    }
}

pub fn encode_verb(verb: Verb) -> Option<Vec<u8>> {
    match verb {
        Verb::Anc(mode) => AncMode::from_wire(mode).map(|m| encode(MSG_NOISE_CONTROLS, &[m as u8])),
        Verb::Spatial(on) => Some(encode(MSG_SET_SPATIAL_AUDIO, &[u8::from(on)])),
        Verb::Seamless(on) => Some(encode(MSG_SET_SEAMLESS_CONNECTION, &[u8::from(!on)])),
        Verb::Codec(_) | Verb::Refresh => None,
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn status_round_trips_through_json() {
        let status = Status {
            connected: true,
            device_name: "Jonathan's Buds3 Pro".into(),
            model: Model::Buds3Pro,
            model_name: "Galaxy Buds 3 Pro".into(),
            anc_modes: Model::Buds3Pro.anc_modes().to_vec(),
            has_case: true,
            anc_mode: anc::AMBIENT,
            left: BudStatus {
                available: true,
                level: 74,
                charging: false,
                in_case: false,
                wearing: true,
            },
            ..Default::default()
        };

        let line = status.render();
        let back: Status = serde_json::from_str(&line).unwrap();
        assert_eq!(status, back);
    }

    #[test]
    fn parses_anc_verbs() {
        assert_eq!(parse_verb("anc:off").unwrap(), Verb::Anc(anc::OFF));
        assert_eq!(
            parse_verb("anc:adaptive").unwrap(),
            Verb::Anc(anc::ADAPTIVE)
        );
        assert_eq!(parse_verb("anc:ambient").unwrap(), Verb::Anc(anc::AMBIENT));
        assert_eq!(parse_verb("anc:anc").unwrap(), Verb::Anc(anc::ANC));
        assert_eq!(
            parse_verb("anc:transparency").unwrap(),
            Verb::Anc(anc::AMBIENT)
        );
        assert!(parse_verb("anc:sideways").is_err());
    }

    #[test]
    fn parses_refresh_with_no_payload() {
        assert_eq!(parse_verb("refresh").unwrap(), Verb::Refresh);
    }

    #[test]
    fn parses_spatial_seamless_and_codec_verbs() {
        assert_eq!(parse_verb("spatial:on").unwrap(), Verb::Spatial(true));
        assert_eq!(parse_verb("spatial:off").unwrap(), Verb::Spatial(false));
        assert_eq!(parse_verb("seamless:on").unwrap(), Verb::Seamless(true));
        assert_eq!(
            parse_verb("codec:a2dp-sink-sbc").unwrap(),
            Verb::Codec("a2dp-sink-sbc".into())
        );
        assert!(parse_verb("spatial:sideways").is_err());
        assert!(parse_verb("codec:").is_err());
    }

    #[test]
    fn omitted_spatial_and_codec_stay_off_the_wire() {
        let line = Status::default().render();
        assert!(!line.contains("spatial"));
        assert!(!line.contains("seamless"));
        assert!(!line.contains("codec"));
        let back: Status = serde_json::from_str(&line).unwrap();
        assert_eq!(back.spatial, None);
        assert_eq!(back.codec, None);
    }

    #[test]
    fn encode_verb_inverts_seamless() {
        let frame = encode_verb(Verb::Seamless(true)).unwrap();
        let decoded = decode_frame(&frame).unwrap();
        assert_eq!(decoded.msg_id, MSG_SET_SEAMLESS_CONNECTION);
        assert_eq!(decoded.payload, vec![0]);
        let off = decode_frame(&encode_verb(Verb::Spatial(false)).unwrap()).unwrap();
        assert_eq!(off.payload, vec![0]);
    }

    #[test]
    fn rejects_verbs_with_no_colon() {
        assert!(parse_verb("anc").is_err());
        assert!(parse_verb("").is_err());
    }

    #[test]
    fn socket_path_refuses_to_fall_back() {
        // SAFETY: test-only mutation of the process environment, single-threaded test.
        unsafe { env::remove_var("XDG_RUNTIME_DIR") };
        assert_eq!(socket_path(), None);

        unsafe { env::set_var("XDG_RUNTIME_DIR", "/run/user/1000") };
        assert_eq!(
            socket_path(),
            Some(PathBuf::from("/run/user/1000/galaxybuds.sock"))
        );
    }
}
