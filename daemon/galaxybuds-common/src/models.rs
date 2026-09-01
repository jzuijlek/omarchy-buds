//! Galaxy Buds models this daemon can identify and talk to.
//!
//! Coloured model ids, SPP UUIDs, listening-mode sets and EXTENDED_STATUS
//! charging offsets match MagicPodsCore's GalaxyBudsHelper / AncWatcher /
//! BatteryWatcher. Original Buds use the legacy 0xFE..0xEE frame; everything
//! from Buds+ onward uses 0xFD..0xDD.

use serde::{Deserialize, Serialize};

use crate::anc;

pub const SPP_NEW: &str = "2e73a4ad-332d-41fc-90e2-16bef06523f2";
pub const SPP_STANDARD: &str = "00001101-0000-1000-8000-00805f9b34fb";
pub const SPP_LEGACY: &str = "00001102-0000-1000-8000-00805f9b34fd";
pub const SPP_SMEP: &str = "f8620674-a1ed-41ab-a8b9-de9ad655729d";
/// Buds 2 and later, including Buds 3 Pro. Prefer `Model::preferred_spp_uuid`.
pub const SPP_UUID: &str = SPP_NEW;
pub const HANDSFREE: &str = "0000111e-0000-1000-8000-00805f9b34fb";
pub const LE_AUDIO: &str = "0000184e-0000-1000-8000-00805f9b34fb";

/// Prefix BlueZ puts on the 16-bit coloured model id as a 128-bit UUID.
pub const DEVICE_ID_PREFIX: &str = "d908aab5-7a90-4cbe-8641-86a553db";

pub const SOM: u8 = 0xFD;
pub const EOM: u8 = 0xDD;
pub const LEGACY_SOM: u8 = 0xFE;
pub const LEGACY_EOM: u8 = 0xEE;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Model {
    #[default]
    Unknown,
    Buds,
    BudsPlus,
    BudsLive,
    BudsPro,
    Buds2,
    Buds2Pro,
    BudsFe,
    BudsCore,
    Buds3,
    Buds3Pro,
    Buds3Fe,
    Buds4,
    Buds4Pro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Framing {
    Modern,
    Legacy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SppKind {
    New,
    Standard,
    Legacy,
}

impl Model {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Unknown => "Galaxy Buds",
            Self::Buds => "Galaxy Buds",
            Self::BudsPlus => "Galaxy Buds+",
            Self::BudsLive => "Galaxy Buds Live",
            Self::BudsPro => "Galaxy Buds Pro",
            Self::Buds2 => "Galaxy Buds 2",
            Self::Buds2Pro => "Galaxy Buds 2 Pro",
            Self::BudsFe => "Galaxy Buds FE",
            Self::BudsCore => "Galaxy Buds Core",
            Self::Buds3 => "Galaxy Buds 3",
            Self::Buds3Pro => "Galaxy Buds 3 Pro",
            Self::Buds3Fe => "Galaxy Buds 3 FE",
            Self::Buds4 => "Galaxy Buds 4",
            Self::Buds4Pro => "Galaxy Buds 4 Pro",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Buds => "buds",
            Self::BudsPlus => "buds-plus",
            Self::BudsLive => "buds-live",
            Self::BudsPro => "buds-pro",
            Self::Buds2 => "buds2",
            Self::Buds2Pro => "buds2-pro",
            Self::BudsFe => "buds-fe",
            Self::BudsCore => "buds-core",
            Self::Buds3 => "buds3",
            Self::Buds3Pro => "buds3-pro",
            Self::Buds3Fe => "buds3-fe",
            Self::Buds4 => "buds4",
            Self::Buds4Pro => "buds4-pro",
        }
    }

    pub fn framing(self) -> Framing {
        if self == Self::Buds {
            Framing::Legacy
        } else {
            Framing::Modern
        }
    }

    pub fn som(self) -> u8 {
        match self.framing() {
            Framing::Legacy => LEGACY_SOM,
            Framing::Modern => SOM,
        }
    }

    pub fn eom(self) -> u8 {
        match self.framing() {
            Framing::Legacy => LEGACY_EOM,
            Framing::Modern => EOM,
        }
    }

    pub fn spp_kind(self) -> SppKind {
        match self {
            Self::Buds => SppKind::Legacy,
            Self::BudsPlus | Self::BudsLive | Self::BudsPro => SppKind::Standard,
            _ => SppKind::New,
        }
    }

    pub fn preferred_spp_uuid(self) -> &'static str {
        match self.spp_kind() {
            SppKind::Legacy => SPP_LEGACY,
            SppKind::Standard => SPP_STANDARD,
            SppKind::New => SPP_NEW,
        }
    }

    /// Off / Ambient / Adaptive / ANC this model actually exposes.
    /// Empty means the panel should hide listening mode: original Buds and
    /// Buds+ have no NOISE_CONTROLS, and MagicPodsCore disabled Live after
    /// the ANC switch failed to round-trip.
    pub fn anc_modes(self) -> &'static [i32] {
        match self {
            Self::Buds3 => &[anc::OFF, anc::ANC],
            Self::BudsPro
            | Self::Buds2
            | Self::Buds2Pro
            | Self::BudsFe
            | Self::BudsCore
            | Self::Buds3Fe => &[anc::OFF, anc::AMBIENT, anc::ANC],
            Self::Buds3Pro | Self::Buds4 | Self::Buds4Pro => {
                &[anc::OFF, anc::AMBIENT, anc::ADAPTIVE, anc::ANC]
            }
            _ => &[],
        }
    }

    pub fn supports_anc(self, mode: i32) -> bool {
        self.anc_modes().contains(&mode)
    }

    pub fn has_case_battery(self) -> bool {
        !matches!(self, Self::Buds)
    }

    pub fn uses_legacy_wear(self) -> bool {
        self == Self::Buds
    }

    /// Byte index of charging flags in an EXTENDED_STATUS payload, if this
    /// revision carries them. `revision` is payload[0].
    pub fn extended_charging_offset(self, revision: u8) -> Option<usize> {
        match self {
            Self::Buds2 if revision >= 10 => Some(36),
            Self::Buds2Pro if revision >= 11 => Some(43),
            Self::BudsFe | Self::BudsCore => Some(43),
            Self::Buds3
            | Self::Buds3Pro
            | Self::Buds3Fe
            | Self::Buds4
            | Self::Buds4Pro
            | Self::Unknown => Some(42),
            _ => None,
        }
    }

    /// Whether this model has a 360 Audio byte at all. Unknown and later
    /// unmeasured models hide the toggle rather than reading a byte that
    /// means something else.
    pub fn has_spatial(self) -> bool {
        matches!(
            self,
            Self::BudsLive
                | Self::BudsPro
                | Self::Buds2
                | Self::Buds2Pro
                | Self::BudsFe
                | Self::Buds3
                | Self::Buds3Pro
        )
    }

    /// Byte index of the 360 Audio flag in an EXTENDED_STATUS payload.
    /// `revision` is payload[0]. 1 means on.
    pub fn spatial_offset(self, revision: u8) -> Option<usize> {
        let (offset, min_revision) = match self {
            Self::BudsLive => (24, 9),
            Self::BudsPro => (28, 2),
            Self::Buds2 => (35, 8),
            Self::Buds2Pro => (35, 1),
            Self::BudsFe | Self::Buds3 | Self::Buds3Pro => (35, 0),
            _ => return None,
        };
        gated_offset(offset, min_revision, revision)
    }

    /// Whether this model reports Seamless Connection (Quick connect).
    pub fn has_seamless(self) -> bool {
        matches!(
            self,
            Self::BudsPlus
                | Self::BudsLive
                | Self::BudsPro
                | Self::Buds2
                | Self::Buds2Pro
                | Self::BudsFe
                | Self::BudsCore
                | Self::Buds3
                | Self::Buds3Pro
                | Self::Buds3Fe
        )
    }

    /// Byte index of the Seamless Connection flag in an EXTENDED_STATUS
    /// payload. `revision` is payload[0]. 0 means on (the wire is inverted).
    pub fn seamless_offset(self, revision: u8) -> Option<usize> {
        let (offset, min_revision) = match self {
            Self::BudsPlus => (21, 11),
            Self::BudsLive
            | Self::BudsPro
            | Self::Buds2
            | Self::Buds2Pro
            | Self::BudsFe
            | Self::BudsCore
            | Self::Buds3
            | Self::Buds3Pro
            | Self::Buds3Fe => (19, 0),
            _ => return None,
        };
        gated_offset(offset, min_revision, revision)
    }
}

fn gated_offset(offset: usize, min_revision: u8, revision: u8) -> Option<usize> {
    if revision >= min_revision {
        Some(offset)
    } else {
        None
    }
}

/// Coloured model id from the `d908aab5-...` UUID suffix, as u16.
pub fn model_from_colored_id(id: u16) -> Option<Model> {
    Some(match id {
        257 | 14336 => Model::Buds,
        258..=266 => Model::BudsPlus,
        278..=284 => Model::BudsLive,
        298..=301 => Model::BudsPro,
        313..=321 | 14337 => Model::Buds2,
        322 | 323 => Model::BudsCore,
        325..=328 => Model::Buds2Pro,
        330 | 331 => Model::BudsFe,
        333 | 334 => Model::Buds3,
        340 | 341 => Model::Buds3Pro,
        347 | 348 => Model::Buds3Fe,
        355 | 356 => Model::Buds4,
        359..=361 => Model::Buds4Pro,
        _ => return None,
    })
}

/// Longer names first so "buds3 pro" does not collapse to "buds3".
pub fn model_from_name(name: &str) -> Option<Model> {
    let n = name.to_ascii_lowercase();
    const RULES: &[(&[&str], Model)] = &[
        (&["buds4 pro", "buds 4 pro"], Model::Buds4Pro),
        (&["buds4", "buds 4"], Model::Buds4),
        (&["buds3 pro", "buds 3 pro"], Model::Buds3Pro),
        (&["buds3 fe", "buds 3 fe"], Model::Buds3Fe),
        (&["buds3", "buds 3"], Model::Buds3),
        (&["buds2 pro", "buds 2 pro"], Model::Buds2Pro),
        (&["buds2", "buds 2"], Model::Buds2),
        (&["buds fe"], Model::BudsFe),
        (&["buds core"], Model::BudsCore),
        (&["buds live"], Model::BudsLive),
        (&["buds pro"], Model::BudsPro),
        (&["galaxy buds+ (", "buds+"], Model::BudsPlus),
        (&["galaxy buds ("], Model::Buds),
    ];
    for (needles, model) in RULES {
        if needles.iter().any(|needle| n.contains(needle)) {
            return Some(*model);
        }
    }
    None
}

/// Identify from BlueZ UUIDs the way MagicPodsCore's SearchModelColor does:
/// SPP-new colour UUID wins, else Handsfree+LE Audio is Buds 2 Pro, else a
/// bare SPP-new device is Buds 2. Name is only used when SPP-new is absent.
pub fn identify(uuids: impl IntoIterator<Item = impl AsRef<str>>, name: &str) -> Option<Model> {
    let mut has_new = false;
    let mut has_handsfree = false;
    let mut has_le_audio = false;
    let mut colored = None;

    for uuid in uuids {
        let lower = uuid.as_ref().to_ascii_lowercase();
        if lower == SPP_NEW {
            has_new = true;
        }
        if lower == HANDSFREE {
            has_handsfree = true;
        }
        if lower == LE_AUDIO {
            has_le_audio = true;
        }
        if let Some(hex) = lower.strip_prefix(DEVICE_ID_PREFIX) {
            if hex.len() >= 4 {
                if let Ok(id) = u16::from_str_radix(&hex[..4], 16) {
                    if let Some(model) = model_from_colored_id(id) {
                        colored = Some(model);
                    }
                }
            }
        }
    }

    if has_new {
        if let Some(model) = colored {
            return Some(model);
        }
        if has_handsfree && has_le_audio {
            return Some(Model::Buds2Pro);
        }
        return Some(Model::Buds2);
    }

    model_from_name(name)
}

pub fn looks_like_galaxy_buds_name(name: &str) -> bool {
    model_from_name(name).is_some()
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn coloured_ids_cover_the_magicpodscore_table() {
        assert_eq!(model_from_colored_id(340), Some(Model::Buds3Pro));
        assert_eq!(model_from_colored_id(341), Some(Model::Buds3Pro));
        assert_eq!(model_from_colored_id(333), Some(Model::Buds3));
        assert_eq!(model_from_colored_id(326), Some(Model::Buds2Pro));
        assert_eq!(model_from_colored_id(314), Some(Model::Buds2));
        assert_eq!(model_from_colored_id(330), Some(Model::BudsFe));
        assert_eq!(model_from_colored_id(299), Some(Model::BudsPro));
        assert_eq!(model_from_colored_id(257), Some(Model::Buds));
        assert_eq!(model_from_colored_id(359), Some(Model::Buds4Pro));
        assert_eq!(model_from_colored_id(0x0147), Some(Model::Buds2Pro));
        assert_eq!(model_from_colored_id(0x0154), Some(Model::Buds3Pro));
        assert_eq!(model_from_colored_id(0x0100), None);
    }

    #[test]
    fn name_order_does_not_collapse_pro_onto_base() {
        assert_eq!(
            model_from_name("Jonathan's Buds3 Pro"),
            Some(Model::Buds3Pro)
        );
        assert_eq!(model_from_name("Galaxy Buds3"), Some(Model::Buds3));
        assert_eq!(model_from_name("Buds2 Pro"), Some(Model::Buds2Pro));
        assert_eq!(model_from_name("Galaxy Buds2"), Some(Model::Buds2));
        assert_eq!(
            model_from_name("Galaxy Buds+ (Black)"),
            Some(Model::BudsPlus)
        );
        assert_eq!(model_from_name("Galaxy Buds (White)"), Some(Model::Buds));
        assert_eq!(model_from_name("Buds Live"), Some(Model::BudsLive));
        assert_eq!(model_from_name("someone's buds pro"), Some(Model::BudsPro));
        assert_eq!(model_from_name("AirPods Pro"), None);
    }

    #[test]
    fn spp_new_colour_uuid_wins_over_the_alias() {
        assert_eq!(
            identify(
                ["d908aab5-7a90-4cbe-8641-86a553db0154", SPP_NEW,],
                "renamed"
            ),
            Some(Model::Buds3Pro)
        );
    }

    #[test]
    fn spp_new_without_colour_falls_back_the_way_magicpodscore_does() {
        assert_eq!(
            identify([SPP_NEW, HANDSFREE, LE_AUDIO], "renamed"),
            Some(Model::Buds2Pro)
        );
        assert_eq!(identify([SPP_NEW], "renamed"), Some(Model::Buds2));
    }

    #[test]
    fn older_models_identify_from_the_alias() {
        assert_eq!(
            identify([SPP_STANDARD], "Galaxy Buds Pro"),
            Some(Model::BudsPro)
        );
        assert_eq!(
            identify([SPP_LEGACY], "Galaxy Buds (Black)"),
            Some(Model::Buds)
        );
        assert_eq!(identify([SPP_STANDARD], "WH-1000XM5"), None);
    }

    #[test]
    fn buds3_has_off_and_anc_only() {
        assert_eq!(Model::Buds3.anc_modes(), &[anc::OFF, anc::ANC]);
        assert!(!Model::Buds3.supports_anc(anc::ADAPTIVE));
        assert!(!Model::Buds3.supports_anc(anc::AMBIENT));
    }

    #[test]
    fn buds3_pro_has_all_four() {
        assert_eq!(
            Model::Buds3Pro.anc_modes(),
            &[anc::OFF, anc::AMBIENT, anc::ADAPTIVE, anc::ANC]
        );
    }

    #[test]
    fn original_buds_have_no_listening_mode_and_no_case() {
        assert!(Model::Buds.anc_modes().is_empty());
        assert!(!Model::Buds.has_case_battery());
        assert_eq!(Model::Buds.framing(), Framing::Legacy);
        assert_eq!(Model::BudsPlus.anc_modes(), &[] as &[i32]);
        assert_eq!(Model::BudsLive.anc_modes(), &[] as &[i32]);
    }

    #[test]
    fn spatial_and_seamless_offsets_are_firmware_gated() {
        assert_eq!(Model::Buds3Pro.spatial_offset(0), Some(35));
        assert_eq!(Model::Buds2.spatial_offset(7), None);
        assert_eq!(Model::Buds2.spatial_offset(8), Some(35));
        assert_eq!(Model::BudsPlus.seamless_offset(10), None);
        assert_eq!(Model::BudsPlus.seamless_offset(11), Some(21));
        assert!(!Model::Buds.has_spatial());
        assert!(!Model::Buds.has_seamless());
        assert!(!Model::Unknown.has_spatial());
        assert!(!Model::Buds4.has_spatial());
        assert!(!Model::Buds4.has_seamless());
        assert!(Model::Buds3Fe.has_seamless());
        assert!(!Model::Buds3Fe.has_spatial());
    }

    #[test]
    fn serde_slug_is_kebab() {
        let json = serde_json::to_string(&Model::Buds3Pro).unwrap();
        assert_eq!(json, "\"buds3-pro\"");
        let back: Model = serde_json::from_str("\"buds2-pro\"").unwrap();
        assert_eq!(back, Model::Buds2Pro);
    }
}
