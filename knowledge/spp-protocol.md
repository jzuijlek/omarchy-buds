---
type: reference
title: Samsung SPP messages this daemon actually uses
description: Frame layout, message ids, and per-model payload offsets for Galaxy Buds
tags: [galaxybudsd, spp, protocol]
status: stable
verified:
  - by: cargo test against MagicPodsCore's Buds 3 Pro vectors in TestsSgb.cpp, then a live SPP session against Jonathan's Buds3 Pro (A0:56:2C:CD:D7:4B) that round-tripped anc:anc / anc:off / anc:adaptive. Other models are identified and parsed from MagicPodsCore's helper/watcher tables, not live-tested here.
    at: 2026-08-31
---

# The channel

Three SPP UUIDs, depending on generation:

| UUID | Models |
|---|---|
| `00001102-0000-1000-8000-00805f9b34fd` | original Galaxy Buds |
| `00001101-0000-1000-8000-00805f9b34fb` | Buds+, Live, Pro |
| `2e73a4ad-332d-41fc-90e2-16bef06523f2` | Buds 2 and later |

Buds 2 and later also advertise a coloured model id as
`d908aab5-7a90-4cbe-8641-86a553db` plus four hex digits (340/341 = Buds 3
Pro silver/white). Discovery prefers that UUID, then Handsfree+LE Audio as
Buds 2 Pro, then a bare new-SPP device as Buds 2, then the BlueZ alias.

# Frame

Modern (Buds+ and later):

```
0xFD | size_lo | size_hi | msg_id | payload... | crc_lo | crc_hi | 0xDD
```

Original Buds:

```
0xFE | type | size | msg_id | payload... | crc_lo | crc_hi | 0xEE
```

`size` is msgid + payload + CRC (2). On modern frames the high bits of the
16-bit size word are fragment/type flags, so `size & 0x3FF` is the length.
CRC-16/XMODEM, poly 0x1021, covers msgid and payload, stored little-endian.

# Messages this daemon reads

| Id | Name | What we take |
|---|---|---|
| 96 | STATUS_UPDATED | battery left [1], right [2], case [6], charging [7] (Buds 2+), wear [5] |
| 97 | EXTENDED_STATUS_UPDATED | battery left [2], right [3], case [7], wear [6], ANC [12], charging per model, 360 Audio and Quick connect per model |
| 119 | NOISE_CONTROLS_UPDATE | ANC at [0] |
| 66 | ACK | ANC at [1] if [0] is 120; 360 Audio at [1] if [0] is 124; Quick connect at [1] if [0] is 175 |

Wear is nibble-packed on everything except the original Buds: high nibble
left, low nibble right. 1 wearing, 2 idle, 3 in case, 4 closed case.
Original Buds use a single enum: 0 none, 1 right, 16 left, 17 both.
Charging flags: bit 4 left, bit 2 right, bit 0 case. A battery byte of 0
(or 255 for the case) means the unit has not been heard from; the panel
draws `--`.

EXTENDED_STATUS charging offsets, from MagicPodsCore's BatteryWatcher:

| Model | Offset | Guard |
|---|---|---|
| Buds 2 | 36 | revision >= 10 |
| Buds 2 Pro | 43 | revision >= 11 |
| Buds FE, Core | 43 | |
| Buds 3 / 3 Pro / 3 FE / 4 / 4 Pro | 42 | |
| Buds+, Live, Pro | none in this frame | |

EXTENDED_STATUS optional flags, firmware-gated, omitted (hidden) when the
model has no offset:

| Field | Models | Offset | Min revision | On-wire |
|---|---|---|---|---|
| 360 Audio | Live, Pro, 2, 2 Pro, FE, 3, 3 Pro | 24 / 28 / 35 | per model | 1 = on |
| Quick connect | + (fw 11+), Live through 3 FE | 21 on +, else 19 | per model | 0 = on |

Buds 4 / 4 Pro / unknown hide both rather than guess.

# Messages this daemon writes

Id 120, `NOISE_CONTROLS`, payload one byte: Off=0, ANC=1, Ambient=2,
Adaptive=3. Those are Samsung's values, unrenumbered. The daemon refuses a
mode the identified pair does not list:

| Model | Modes |
|---|---|
| Buds 3 | Off, ANC |
| Buds Pro, 2, 2 Pro, FE, Core, 3 FE | Off, Ambient, ANC |
| Buds 3 Pro, 4, 4 Pro | Off, Ambient, Adaptive, ANC |
| original, +, Live | none (Live's ANC switch failed to round-trip in MagicPodsCore) |

Id 124, `SET_SPATIAL_AUDIO`, payload one byte: 1 on, 0 off.

Id 175, `SET_SEAMLESS_CONNECTION`, payload one byte, inverted: 0 on, 1 off.

# Credits

The reverse-engineering is not this daemon's. MagicPodsCore (Aleksandr
Maslov, Andrei Litvintsev) measured the frames this crate tests against
and tabulated the per-model offsets. GalaxyBudsClient (Tim Schneeberger)
documented the same SPP layout independently. 360 Audio and Quick connect
offsets follow the table in galaxy-buds-control (MIT). None of those
trees is vendored here.
