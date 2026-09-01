//! Samsung Galaxy Buds SPP framing and the handful of messages this daemon
//! actually reads or writes.
//!
//! Modern frame layout (Buds+ and later):
//!
//! ```text
//! 0xFD | size_lo | size_hi | msg_id | payload... | crc_lo | crc_hi | 0xDD
//! ```
//!
//! Original Buds use 0xFE / type / size / ... / 0xEE instead. `size` is
//! msgid + payload + CRC; on modern frames the high bits of the 16-bit
//! size word are fragment/type flags, so `size & 0x3FF` is the length.
//! CRC-16/XMODEM covers msgid and payload.

use crate::models::{Framing, Model, EOM, LEGACY_EOM, LEGACY_SOM, SOM};
use crate::{BudStatus, CaseStatus, Status};

pub const MSG_STATUS: u8 = 96;
pub const MSG_EXTENDED_STATUS: u8 = 97;
pub const MSG_NOISE_CONTROLS_UPDATE: u8 = 119;
pub const MSG_NOISE_CONTROLS: u8 = 120;
pub const MSG_SET_SPATIAL_AUDIO: u8 = 124;
pub const MSG_SET_SEAMLESS_CONNECTION: u8 = 175;
pub const MSG_ACK: u8 = 66;

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AncMode {
    Off = 0,
    Anc = 1,
    Ambient = 2,
    Adaptive = 3,
}

impl AncMode {
    pub fn from_wire(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Off),
            1 => Some(Self::Anc),
            2 => Some(Self::Ambient),
            3 => Some(Self::Adaptive),
            _ => None,
        }
    }

    pub fn from_u8(value: u8) -> Option<Self> {
        Self::from_wire(value as i32)
    }

    pub fn wire(self) -> i32 {
        self as i32
    }
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    Disconnected = 0,
    Wearing = 1,
    Idle = 2,
    Case = 3,
    ClosedCase = 4,
}

impl Placement {
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Disconnected),
            1 => Some(Self::Wearing),
            2 => Some(Self::Idle),
            3 => Some(Self::Case),
            4 => Some(Self::ClosedCase),
            _ => None,
        }
    }

    pub fn in_case(self) -> bool {
        matches!(self, Self::Case | Self::ClosedCase)
    }

    pub fn wearing(self) -> bool {
        matches!(self, Self::Wearing)
    }
}

/// CRC-16/XMODEM: poly 0x1021, init 0, no reflect, no xorout.
pub fn crc16_xmodem(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &byte in data {
        crc ^= (byte as u16) << 8;
        for _ in 0..8 {
            if crc & 0x8000 != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

pub fn encode(msg_id: u8, payload: &[u8]) -> Vec<u8> {
    encode_framed(Framing::Modern, msg_id, payload)
}

pub fn encode_for_model(model: Model, msg_id: u8, payload: &[u8]) -> Vec<u8> {
    encode_framed(model.framing(), msg_id, payload)
}

fn encode_framed(framing: Framing, msg_id: u8, payload: &[u8]) -> Vec<u8> {
    let size = 1 + payload.len() + 2;
    let mut frame = Vec::with_capacity(4 + payload.len() + 4);
    match framing {
        Framing::Modern => {
            frame.push(SOM);
            frame.push((size as u16 & 0xFF) as u8);
            frame.push((size as u16 >> 8) as u8);
        }
        Framing::Legacy => {
            frame.push(LEGACY_SOM);
            frame.push(0); // request
            frame.push(size as u8);
        }
    }
    frame.push(msg_id);
    frame.extend_from_slice(payload);

    let mut crc_input = Vec::with_capacity(1 + payload.len());
    crc_input.push(msg_id);
    crc_input.extend_from_slice(payload);
    let crc = crc16_xmodem(&crc_input);
    frame.push((crc & 0xFF) as u8);
    frame.push((crc >> 8) as u8);
    frame.push(match framing {
        Framing::Modern => EOM,
        Framing::Legacy => LEGACY_EOM,
    });
    frame
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub msg_id: u8,
    pub payload: Vec<u8>,
}

/// Decode one complete modern frame. Returns `None` if the buffer is not a
/// valid SPP packet (bad SOM/EOM, short, or CRC mismatch).
pub fn decode_frame(buffer: &[u8]) -> Option<Frame> {
    decode_framed(Framing::Modern, buffer)
}

pub fn decode_framed(framing: Framing, buffer: &[u8]) -> Option<Frame> {
    let (som, eom) = match framing {
        Framing::Modern => (SOM, EOM),
        Framing::Legacy => (LEGACY_SOM, LEGACY_EOM),
    };
    if buffer.len() < 6 || buffer[0] != som || buffer[buffer.len() - 1] != eom {
        return None;
    }
    let size = match framing {
        Framing::Modern => {
            let header = u16::from_le_bytes([buffer[1], buffer[2]]);
            (header & 0x3FF) as usize
        }
        Framing::Legacy => buffer[2] as usize,
    };
    if size < 3 {
        return None;
    }
    let expected_len = 4 + size;
    if buffer.len() != expected_len {
        return None;
    }

    let msg_id = buffer[3];
    let payload_size = size - 3;
    let payload = buffer[4..4 + payload_size].to_vec();
    let crc_lo = buffer[4 + payload_size];
    let crc_hi = buffer[4 + payload_size + 1];

    let mut crc_input = Vec::with_capacity(1 + payload_size + 2);
    crc_input.push(msg_id);
    crc_input.extend_from_slice(&payload);
    // Remainder check wants the CRC bytes swapped relative to the on-wire
    // little-endian pair; MagicPodsCore's Extract does the same.
    crc_input.push(crc_hi);
    crc_input.push(crc_lo);
    if crc16_xmodem(&crc_input) != 0 {
        return None;
    }

    Some(Frame { msg_id, payload })
}

/// Accumulate RFCOMM bytes and yield complete modern frames as they arrive.
pub fn feed_frames(buf: &mut Vec<u8>, incoming: &[u8]) -> Vec<Frame> {
    feed_framed(Framing::Modern, buf, incoming)
}

pub fn feed_frames_for_model(model: Model, buf: &mut Vec<u8>, incoming: &[u8]) -> Vec<Frame> {
    feed_framed(model.framing(), buf, incoming)
}

fn feed_framed(framing: Framing, buf: &mut Vec<u8>, incoming: &[u8]) -> Vec<Frame> {
    let (som, eom) = match framing {
        Framing::Modern => (SOM, EOM),
        Framing::Legacy => (LEGACY_SOM, LEGACY_EOM),
    };
    buf.extend_from_slice(incoming);
    let mut frames = Vec::new();

    loop {
        let Some(start) = buf.iter().position(|&b| b == som) else {
            buf.clear();
            break;
        };
        if start > 0 {
            buf.drain(..start);
        }
        if buf.len() < 4 {
            break;
        }
        let size = match framing {
            Framing::Modern => {
                let header = u16::from_le_bytes([buf[1], buf[2]]);
                (header & 0x3FF) as usize
            }
            Framing::Legacy => buf[2] as usize,
        };
        let total = 4 + size;
        if buf.len() < total {
            break;
        }
        if buf[total - 1] != eom {
            buf.drain(..1);
            continue;
        }
        let raw: Vec<u8> = buf.drain(..total).collect();
        if let Some(frame) = decode_framed(framing, &raw) {
            frames.push(frame);
        }
    }

    frames
}

fn battery_from(level: u8, charging: bool) -> BudStatus {
    if level == 0 {
        return BudStatus::unknown();
    }
    BudStatus {
        available: true,
        level: level as i32,
        charging,
        in_case: false,
        wearing: false,
    }
}

fn case_from(level: u8, charging: bool) -> CaseStatus {
    if level == 0 || level == 255 {
        return CaseStatus::unknown();
    }
    CaseStatus {
        available: true,
        level: level as i32,
        charging,
    }
}

fn apply_placement(bud: &mut BudStatus, placement: Placement) {
    if !bud.available {
        return;
    }
    bud.in_case = placement.in_case();
    bud.wearing = placement.wearing();
}

fn parse_placement_byte(b: u8) -> Option<(Placement, Placement)> {
    let left = Placement::from_u8((b & 0b1111_0000) >> 4)?;
    let right = Placement::from_u8(b & 0b0000_1111)?;
    Some((left, right))
}

/// Original Buds pack wear as a single enum, not two nibbles.
fn parse_legacy_wear(b: u8) -> Option<(Placement, Placement)> {
    match b {
        0 => Some((Placement::Idle, Placement::Idle)),
        1 => Some((Placement::Idle, Placement::Wearing)),
        16 => Some((Placement::Wearing, Placement::Idle)),
        17 => Some((Placement::Wearing, Placement::Wearing)),
        _ => None,
    }
}

fn parse_wear(model: Model, b: u8) -> Option<(Placement, Placement)> {
    if model.uses_legacy_wear() {
        parse_legacy_wear(b)
    } else {
        parse_placement_byte(b)
    }
}

fn charging_from_extended(model: Model, payload: &[u8]) -> u8 {
    let revision = payload[0];
    let Some(offset) = model.extended_charging_offset(revision) else {
        return 0;
    };
    if payload.len() > offset {
        payload[offset]
    } else {
        0
    }
}

fn charging_from_status(model: Model, payload: &[u8]) -> u8 {
    match model {
        Model::Buds2
        | Model::Buds2Pro
        | Model::BudsFe
        | Model::BudsCore
        | Model::Buds3
        | Model::Buds3Pro
        | Model::Buds3Fe
        | Model::Buds4
        | Model::Buds4Pro
        | Model::Unknown => {
            if payload.len() > 7 {
                payload[7]
            } else {
                0
            }
        }
        _ => 0,
    }
}

fn charging_left(flags: u8) -> bool {
    flags & 0b0001_0000 != 0
}

fn charging_right(flags: u8) -> bool {
    flags & 0b0000_0100 != 0
}

fn charging_case(flags: u8) -> bool {
    flags & 0b0000_0001 != 0
}

/// Merge one decoded SPP frame into `status`. Returns true if anything changed
/// that the panel would draw.
pub fn apply_frame(status: &mut Status, frame: &Frame) -> bool {
    match frame.msg_id {
        MSG_EXTENDED_STATUS => apply_extended_status(status, &frame.payload),
        MSG_STATUS => apply_status(status, &frame.payload),
        MSG_NOISE_CONTROLS_UPDATE => apply_noise_update(status, &frame.payload),
        MSG_ACK => apply_ack(status, &frame.payload),
        _ => false,
    }
}

fn apply_extended_status(status: &mut Status, payload: &[u8]) -> bool {
    if payload.len() <= 3 {
        return false;
    }

    let left_level = payload[2];
    let right_level = payload[3];
    let case_level = if status.model.has_case_battery() && payload.len() > 7 {
        payload[7]
    } else {
        255
    };
    let charging = charging_from_extended(status.model, payload);

    let mut left = battery_from(left_level, charging_left(charging));
    let mut right = battery_from(right_level, charging_right(charging));
    let case = case_from(case_level, charging_case(charging));

    if payload.len() > 6 {
        if let Some((place_l, place_r)) = parse_wear(status.model, payload[6]) {
            apply_placement(&mut left, place_l);
            apply_placement(&mut right, place_r);
        }
    }

    let mut changed = false;
    if status.left != left {
        status.left = left;
        changed = true;
    }
    if status.right != right {
        status.right = right;
        changed = true;
    }
    if status.has_case && status.case != case {
        status.case = case;
        changed = true;
    }

    if payload.len() > 12 {
        if let Some(mode) = AncMode::from_u8(payload[12]) {
            if status.anc_mode != mode.wire() {
                status.anc_mode = mode.wire();
                changed = true;
            }
        }
    }

    let revision = payload[0];
    changed |= apply_optional_flag(
        &mut status.spatial,
        status.model.has_spatial(),
        optional_byte(payload, status.model.spatial_offset(revision)).map(|b| b == 1),
    );
    changed |= apply_optional_flag(
        &mut status.seamless,
        status.model.has_seamless(),
        optional_byte(payload, status.model.seamless_offset(revision)).map(|b| b == 0),
    );

    changed
}

fn optional_byte(payload: &[u8], offset: Option<usize>) -> Option<u8> {
    payload.get(offset?).copied()
}

/// Merge a firmware-gated bool into status. `reported` is None when this
/// frame is too short or the revision is too old; that leaves the last
/// value. A model with no offset clears the field so the panel hides it.
fn apply_optional_flag(slot: &mut Option<bool>, supported: bool, reported: Option<bool>) -> bool {
    if !supported {
        if slot.is_some() {
            *slot = None;
            return true;
        }
        return false;
    }
    let Some(value) = reported else {
        return false;
    };
    if *slot == Some(value) {
        return false;
    }
    *slot = Some(value);
    true
}

fn apply_status(status: &mut Status, payload: &[u8]) -> bool {
    if payload.len() <= 3 {
        return false;
    }

    let left_level = payload[1];
    let right_level = payload[2];
    let case_level = if status.model.has_case_battery() && payload.len() > 6 {
        payload[6]
    } else {
        255
    };
    let charging = charging_from_status(status.model, payload);

    let mut left = battery_from(left_level, charging_left(charging));
    let mut right = battery_from(right_level, charging_right(charging));
    let case = case_from(case_level, charging_case(charging));

    if payload.len() > 5 {
        if let Some((place_l, place_r)) = parse_wear(status.model, payload[5]) {
            apply_placement(&mut left, place_l);
            apply_placement(&mut right, place_r);
        }
    }

    let mut changed = false;
    if status.left != left {
        status.left = left;
        changed = true;
    }
    if status.right != right {
        status.right = right;
        changed = true;
    }
    if status.has_case && status.case != case {
        status.case = case;
        changed = true;
    }
    changed
}

fn apply_noise_update(status: &mut Status, payload: &[u8]) -> bool {
    if payload.is_empty() {
        return false;
    }
    let Some(mode) = AncMode::from_u8(payload[0]) else {
        return false;
    };
    if status.anc_mode == mode.wire() {
        return false;
    }
    status.anc_mode = mode.wire();
    true
}

fn apply_ack(status: &mut Status, payload: &[u8]) -> bool {
    // Sample: msgid 66, payload [120, 1] is ACK of NOISE_CONTROLS = ANC.
    // Spatial ACK is [124, 1]; seamless ACK is [175, 0] (0 means on).
    if payload.len() <= 1 {
        return false;
    }
    match payload[0] {
        MSG_NOISE_CONTROLS => apply_noise_update(status, &payload[1..]),
        MSG_SET_SPATIAL_AUDIO => {
            if !status.model.has_spatial() {
                return false;
            }
            apply_optional_flag(&mut status.spatial, true, Some(payload[1] == 1))
        }
        MSG_SET_SEAMLESS_CONNECTION => {
            if !status.model.has_seamless() {
                return false;
            }
            apply_optional_flag(&mut status.seamless, true, Some(payload[1] == 0))
        }
        _ => false,
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::models::{Framing, Model, LEGACY_EOM, LEGACY_SOM};

    // MagicPodsCore TestsSgb::TestChecksum2: CRC of msgid 120, payload [3].
    #[test]
    fn crc_matches_magicpodscore_adaptive_set() {
        let crc = crc16_xmodem(&[MSG_NOISE_CONTROLS, 3]);
        assert_eq!(crc & 0xFF, 147);
        assert_eq!(crc >> 8, 177);
    }

    #[test]
    fn encodes_adaptive_like_magicpodscore() {
        assert_eq!(
            encode(MSG_NOISE_CONTROLS, &[3]),
            vec![253, 4, 0, 120, 3, 147, 177, 221]
        );
    }

    #[test]
    fn encodes_ambient_like_magicpodscore() {
        assert_eq!(
            encode(MSG_NOISE_CONTROLS, &[2]),
            vec![253, 4, 0, 120, 2, 178, 161, 221]
        );
    }

    #[test]
    fn encodes_off() {
        assert_eq!(
            encode(MSG_NOISE_CONTROLS, &[0]),
            vec![253, 4, 0, 120, 0, 240, 129, 221]
        );
    }

    // TestsSgb::TestExtract1, a real Buds 3 Pro EXTENDED_STATUS_UPDATED frame.
    fn extended_off_wearing() -> Vec<u8> {
        vec![
            253, 61, 0, 97, 2, 8, 100, 100, 1, 1, 17, 0, 0, 0, 255, 34, 0, 0, 84, 1, 84, 1, 7, 0,
            4, 221, 0, 4, 4, 16, 0, 1, 0, 0, 17, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0,
            0, 2, 0, 1, 0, 0, 255, 1, 1, 0, 15, 84, 221,
        ]
    }

    #[test]
    fn extracts_extended_status() {
        let frame = decode_frame(&extended_off_wearing()).expect("valid frame");
        assert_eq!(frame.msg_id, MSG_EXTENDED_STATUS);
        assert_eq!(
            frame.payload,
            vec![
                2, 8, 100, 100, 1, 1, 17, 0, 0, 0, 255, 34, 0, 0, 84, 1, 84, 1, 7, 0, 4, 221, 0, 4,
                4, 16, 0, 1, 0, 0, 17, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 2, 0,
                1, 0, 0, 255, 1, 1, 0
            ]
        );
    }

    #[test]
    fn extended_status_is_battery_100_wearing_anc_off() {
        let frame = decode_frame(&extended_off_wearing()).unwrap();
        let mut status = Status::default();
        assert!(apply_frame(&mut status, &frame));
        assert_eq!(status.left.level, 100);
        assert_eq!(status.right.level, 100);
        assert!(!status.left.charging);
        assert!(status.left.wearing);
        assert!(status.right.wearing);
        assert!(!status.left.in_case);
        assert!(!status.case.available);
        assert_eq!(status.anc_mode, AncMode::Off.wire());
    }

    // TestsSgb::TestAnc1, Ambient at payload[12].
    #[test]
    fn extended_status_reads_ambient() {
        let raw = vec![
            253, 61, 192, 97, 2, 8, 100, 100, 1, 1, 33, 0, 0, 0, 255, 34, 2, 0, 84, 1, 84, 1, 7, 0,
            4, 221, 0, 4, 4, 16, 0, 1, 0, 0, 17, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0,
            0, 2, 0, 1, 0, 0, 255, 1, 1, 0, 212, 72, 221,
        ];
        let frame = decode_frame(&raw).unwrap();
        let mut status = Status::default();
        apply_frame(&mut status, &frame);
        assert_eq!(status.anc_mode, AncMode::Ambient.wire());
    }

    // TestsSgb::TestAnc4, NOISE_CONTROLS_UPDATE with ANC on.
    #[test]
    fn noise_controls_update_sets_anc() {
        let raw = vec![253, 10, 64, 119, 1, 17, 1, 0, 13, 13, 1, 44, 30, 221];
        let frame = decode_frame(&raw).unwrap();
        assert_eq!(frame.msg_id, MSG_NOISE_CONTROLS_UPDATE);
        let mut status = Status::default();
        apply_frame(&mut status, &frame);
        assert_eq!(status.anc_mode, AncMode::Anc.wire());
    }

    // TestsSgb::TestAnc3, NOISE_CONTROLS_UPDATE Off.
    #[test]
    fn noise_controls_update_sets_off() {
        let raw = vec![253, 10, 0, 119, 0, 17, 1, 0, 13, 13, 1, 77, 166, 221];
        let frame = decode_frame(&raw).unwrap();
        let mut status = Status::default();
        apply_frame(&mut status, &frame);
        assert_eq!(status.anc_mode, AncMode::Off.wire());
    }

    // TestsSgb::TestEarDetection3, short STATUS both in case.
    #[test]
    fn short_status_both_in_case() {
        let raw = vec![253, 11, 8, 96, 1, 100, 99, 1, 1, 51, 87, 4, 110, 203, 221];
        let frame = decode_frame(&raw).unwrap();
        let mut status = Status::default();
        apply_frame(&mut status, &frame);
        assert!(status.left.in_case);
        assert!(status.right.in_case);
        assert!(!status.left.wearing);
        assert_eq!(status.left.level, 100);
        assert_eq!(status.right.level, 99);
        assert!(status.right.charging);
        assert_eq!(status.case.level, 87);
    }

    // TestsSgb::TestBattery2, short STATUS 99/99/33.
    #[test]
    fn short_status_battery() {
        let raw = vec![253, 11, 64, 96, 1, 99, 99, 1, 0, 17, 33, 0, 67, 174, 221];
        let frame = decode_frame(&raw).unwrap();
        let mut status = Status::default();
        apply_frame(&mut status, &frame);
        assert_eq!(status.left.level, 99);
        assert_eq!(status.right.level, 99);
        assert_eq!(status.case.level, 33);
        assert!(status.left.wearing);
        assert!(status.right.wearing);
    }

    #[test]
    fn feed_frames_splits_two_and_holds_a_partial() {
        let one = encode(MSG_NOISE_CONTROLS, &[1]);
        let two = encode(MSG_NOISE_CONTROLS, &[2]);
        let mut buf = Vec::new();
        let mut got = feed_frames(&mut buf, &one);
        got.extend(feed_frames(&mut buf, &two[..3]));
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].payload, vec![1]);
        let rest = feed_frames(&mut buf, &two[3..]);
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].payload, vec![2]);
    }

    #[test]
    fn legacy_round_trip() {
        let raw = encode_for_model(Model::Buds, MSG_STATUS, &[1, 80, 81]);
        assert_eq!(raw[0], LEGACY_SOM);
        assert_eq!(raw[raw.len() - 1], LEGACY_EOM);
        let frame = decode_framed(Framing::Legacy, &raw).expect("valid legacy frame");
        assert_eq!(frame.msg_id, MSG_STATUS);
        assert_eq!(frame.payload, vec![1, 80, 81]);
    }

    #[test]
    fn buds2_extended_status_reads_charging_at_36() {
        let mut payload = vec![10u8; 44];
        payload[0] = 10;
        payload[2] = 50;
        payload[3] = 60;
        payload[7] = 70;
        payload[36] = 0b0001_0101; // left + right + case charging
        let frame = Frame {
            msg_id: MSG_EXTENDED_STATUS,
            payload,
        };
        let mut status = Status::default();
        status.apply_model(Model::Buds2);
        assert!(apply_frame(&mut status, &frame));
        assert_eq!(status.left.level, 50);
        assert_eq!(status.right.level, 60);
        assert_eq!(status.case.level, 70);
        assert!(status.left.charging);
        assert!(status.right.charging);
        assert!(status.case.charging);
    }

    #[test]
    fn original_buds_ignore_case_battery() {
        let mut status = Status::default();
        status.apply_model(Model::Buds);
        let frame = Frame {
            msg_id: MSG_STATUS,
            payload: vec![1, 80, 81, 0, 0, 17, 40, 0],
        };
        apply_frame(&mut status, &frame);
        assert!(!status.has_case);
        assert!(!status.case.available);
        assert_eq!(status.left.level, 80);
        assert!(status.left.wearing);
        assert!(status.right.wearing);
    }

    #[test]
    fn buds3_pro_extended_status_reads_spatial_off_and_seamless_on() {
        let frame = decode_frame(&extended_off_wearing()).unwrap();
        let mut status = Status::default();
        status.apply_model(Model::Buds3Pro);
        apply_frame(&mut status, &frame);
        assert_eq!(status.spatial, Some(false));
        assert_eq!(status.seamless, Some(true));
    }

    #[test]
    fn unknown_model_hides_spatial_and_seamless() {
        let frame = decode_frame(&extended_off_wearing()).unwrap();
        let mut status = Status::default();
        apply_frame(&mut status, &frame);
        assert_eq!(status.spatial, None);
        assert_eq!(status.seamless, None);
    }

    #[test]
    fn encodes_spatial_on() {
        // msgid 124, payload [1]
        assert_eq!(
            encode(MSG_SET_SPATIAL_AUDIO, &[1])[3],
            MSG_SET_SPATIAL_AUDIO
        );
        let frame = decode_frame(&encode(MSG_SET_SPATIAL_AUDIO, &[1])).unwrap();
        assert_eq!(frame.payload, vec![1]);
    }

    #[test]
    fn encodes_seamless_on_as_zero() {
        let frame = decode_frame(&encode(MSG_SET_SEAMLESS_CONNECTION, &[0])).unwrap();
        assert_eq!(frame.msg_id, MSG_SET_SEAMLESS_CONNECTION);
        assert_eq!(frame.payload, vec![0]);
    }

    #[test]
    fn spatial_ack_sets_on() {
        let raw = encode(MSG_ACK, &[MSG_SET_SPATIAL_AUDIO, 1]);
        let frame = decode_frame(&raw).unwrap();
        let mut status = Status::default();
        status.apply_model(Model::Buds3Pro);
        apply_frame(&mut status, &frame);
        assert_eq!(status.spatial, Some(true));
    }

    #[test]
    fn seamless_ack_zero_means_on() {
        let raw = encode(MSG_ACK, &[MSG_SET_SEAMLESS_CONNECTION, 0]);
        let frame = decode_frame(&raw).unwrap();
        let mut status = Status::default();
        status.apply_model(Model::Buds3Pro);
        apply_frame(&mut status, &frame);
        assert_eq!(status.seamless, Some(true));
    }
}
