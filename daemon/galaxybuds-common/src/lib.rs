//! Shared between `galaxybudsd` and `galaxybudsctl`, so the status schema,
//! SPP framing and the two paths that matter (state file, control socket)
//! have exactly one definition.

mod protocol;

pub use protocol::{
    apply_frame, crc16_xmodem, decode_frame, encode, feed_frames, is_buds3_pro_uuids,
    looks_like_buds3_pro_name, AncMode, Placement, MSG_EXTENDED_STATUS, MSG_NOISE_CONTROLS,
    MSG_NOISE_CONTROLS_UPDATE, MSG_STATUS, SPP_UUID,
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
    pub model_name: String,
    pub anc_mode: i32,
    pub left: BudStatus,
    pub right: BudStatus,
    pub case: CaseStatus,
}

impl Default for Status {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            connected: false,
            device_name: String::new(),
            model_name: String::new(),
            anc_mode: anc::UNKNOWN,
            left: BudStatus::unknown(),
            right: BudStatus::unknown(),
            case: CaseStatus::unknown(),
        }
    }
}

impl Status {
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    Anc(i32),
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
        other => Err(format!("unknown verb: {other:?}")),
    }
}

pub fn encode_verb(verb: Verb) -> Option<Vec<u8>> {
    match verb {
        Verb::Anc(mode) => AncMode::from_wire(mode).map(|m| encode(MSG_NOISE_CONTROLS, &[m as u8])),
        Verb::Refresh => None,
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
            model_name: "Galaxy Buds 3 Pro".into(),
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
        assert_eq!(parse_verb("anc:adaptive").unwrap(), Verb::Anc(anc::ADAPTIVE));
        assert_eq!(parse_verb("anc:ambient").unwrap(), Verb::Anc(anc::AMBIENT));
        assert_eq!(parse_verb("anc:anc").unwrap(), Verb::Anc(anc::ANC));
        assert_eq!(parse_verb("anc:transparency").unwrap(), Verb::Anc(anc::AMBIENT));
        assert!(parse_verb("anc:sideways").is_err());
    }

    #[test]
    fn parses_refresh_with_no_payload() {
        assert_eq!(parse_verb("refresh").unwrap(), Verb::Refresh);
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
