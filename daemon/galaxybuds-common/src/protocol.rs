//! Samsung Galaxy Buds SPP framing and the handful of messages this daemon
//! actually reads or writes.
//!
//! Frame layout (Buds2 and later, including Buds 3 Pro):
//!
//! ```text
//! 0xFD | size_lo | size_hi | msg_id | payload... | crc_lo | crc_hi | 0xDD
//! ```
//!
//! `size` is little-endian, with fragment/type flags in the high bits;
//! `size & 0x3FF` is msgid + payload + CRC. CRC-16/XMODEM covers msgid and
//! payload. Constants match what MagicPodsCore measured on Buds 3 Pro.

use crate::{BudStatus, CaseStatus, Status};

pub const SOM: u8 = 0xFD;
pub const EOM: u8 = 0xDD;

pub const MSG_STATUS: u8 = 96;
pub const MSG_EXTENDED_STATUS: u8 = 97;
pub const MSG_NOISE_CONTROLS_UPDATE: u8 = 119;
pub const MSG_NOISE_CONTROLS: u8 = 120;
pub const MSG_ACK: u8 = 66;

/// RFCOMM service UUID Galaxy Buds 2 and later advertise, including Buds 3 Pro.
pub const SPP_UUID: &str = "2e73a4ad-332d-41fc-90e2-16bef06523f2";

/// Prefix BlueZ puts on the 16-bit coloured model id as a 128-bit UUID.
pub const DEVICE_ID_PREFIX: &str = "d908aab5-7a90-4cbe-8641-86a553db";

pub const BUDS3_PRO_SILVER: u16 = 340;
pub const BUDS3_PRO_WHITE: u16 = 341;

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
    let size = 1 + payload.len() + 2;
    let mut frame = Vec::with_capacity(4 + payload.len() + 4);
    frame.push(SOM);
    frame.push((size as u16 & 0xFF) as u8);
    frame.push((size as u16 >> 8) as u8);
    frame.push(msg_id);
    frame.extend_from_slice(payload);

    let mut crc_input = Vec::with_capacity(1 + payload.len());
    crc_input.push(msg_id);
    crc_input.extend_from_slice(payload);
    let crc = crc16_xmodem(&crc_input);
    frame.push((crc & 0xFF) as u8);
    frame.push((crc >> 8) as u8);
    frame.push(EOM);
    frame
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub msg_id: u8,
    pub payload: Vec<u8>,
}

/// Decode one complete frame. Returns `None` if the buffer is not a valid
/// SPP packet (bad SOM/EOM, short, or CRC mismatch).
pub fn decode_frame(buffer: &[u8]) -> Option<Frame> {
    if buffer.len() < 6 || buffer[0] != SOM || buffer[buffer.len() - 1] != EOM {
        return None;
    }
    let header = u16::from_le_bytes([buffer[1], buffer[2]]);
    let size = (header & 0x3FF) as usize;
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

/// Accumulate RFCOMM bytes and yield complete frames as they arrive.
pub fn feed_frames(buf: &mut Vec<u8>, incoming: &[u8]) -> Vec<Frame> {
    buf.extend_from_slice(incoming);
    let mut frames = Vec::new();

    loop {
        let Some(start) = buf.iter().position(|&b| b == SOM) else {
            buf.clear();
            break;
        };
        if start > 0 {
            buf.drain(..start);
        }
        if buf.len() < 4 {
            break;
        }
        let header = u16::from_le_bytes([buf[1], buf[2]]);
        let size = (header & 0x3FF) as usize;
        let total = 4 + size;
        if buf.len() < total {
            break;
        }
        if buf[total - 1] != EOM {
            buf.drain(..1);
            continue;
        }
        let raw: Vec<u8> = buf.drain(..total).collect();
        if let Some(frame) = decode_frame(&raw) {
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
    let case_level = if payload.len() > 7 { payload[7] } else { 255 };
    // Buds 3 / Buds 3 Pro put charging flags at byte 42 of the extended body.
    let charging = if payload.len() > 42 { payload[42] } else { 0 };

    let mut left = battery_from(left_level, charging_left(charging));
    let mut right = battery_from(right_level, charging_right(charging));
    let case = case_from(case_level, charging_case(charging));

    if payload.len() > 6 {
        if let Some((place_l, place_r)) = parse_placement_byte(payload[6]) {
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
    if status.case != case {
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

    changed
}

fn apply_status(status: &mut Status, payload: &[u8]) -> bool {
    if payload.len() <= 3 {
        return false;
    }

    let left_level = payload[1];
    let right_level = payload[2];
    let case_level = if payload.len() > 6 { payload[6] } else { 255 };
    let charging = if payload.len() > 7 { payload[7] } else { 0 };

    let mut left = battery_from(left_level, charging_left(charging));
    let mut right = battery_from(right_level, charging_right(charging));
    let case = case_from(case_level, charging_case(charging));

    if payload.len() > 5 {
        if let Some((place_l, place_r)) = parse_placement_byte(payload[5]) {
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
    if status.case != case {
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
    if payload.len() <= 1 || payload[0] != MSG_NOISE_CONTROLS {
        return false;
    }
    apply_noise_update(status, &payload[1..])
}

/// True if a BlueZ UUID list identifies a Galaxy Buds 3 Pro by coloured model.
pub fn is_buds3_pro_uuids(uuids: impl IntoIterator<Item = impl AsRef<str>>) -> bool {
    for uuid in uuids {
        let lower = uuid.as_ref().to_ascii_lowercase();
        if let Some(hex) = lower.strip_prefix(DEVICE_ID_PREFIX) {
            if hex.len() >= 4 {
                if let Ok(id) = u16::from_str_radix(&hex[..4], 16) {
                    if id == BUDS3_PRO_SILVER || id == BUDS3_PRO_WHITE {
                        return true;
                    }
                }
            }
        }
    }
    false
}

pub fn looks_like_buds3_pro_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("buds3 pro") || lower.contains("buds 3 pro")
}

#[cfg(test)]
mod test {
    use super::*;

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
    fn identifies_buds3_pro_from_coloured_uuid() {
        assert!(is_buds3_pro_uuids([
            "d908aab5-7a90-4cbe-8641-86a553db0154",
            SPP_UUID,
        ]));
        assert!(is_buds3_pro_uuids(["D908AAB5-7A90-4CBE-8641-86A553DB0155"]));
        assert!(!is_buds3_pro_uuids(["d908aab5-7a90-4cbe-8641-86a553db0147"]));
        assert!(looks_like_buds3_pro_name("Jonathan's Buds3 Pro"));
        assert!(!looks_like_buds3_pro_name("Galaxy Buds3"));
    }
}
