---
type: reference
title: Samsung SPP messages this daemon actually uses
description: Frame layout, message ids, and payload offsets for Galaxy Buds 3 Pro
tags: [galaxybudsd, spp, protocol]
status: stable
verified:
  - by: cargo test against MagicPodsCore's Buds 3 Pro vectors in TestsSgb.cpp, then a live SPP session against Jonathan's Buds3 Pro (A0:56:2C:CD:D7:4B) that round-tripped anc:anc / anc:off / anc:adaptive
    at: 2026-08-31
---

# The channel

Galaxy Buds 2 and later, including Buds 3 Pro, expose a Serial Port Profile
on UUID `2e73a4ad-332d-41fc-90e2-16bef06523f2`. Colour is a second UUID,
`d908aab5-7a90-4cbe-8641-86a553db` plus four hex digits: 0154 silver, 0155
white (model ids 340 and 341). Discovery prefers those, then a device whose
BlueZ alias contains `buds3 pro`.

# Frame

```
0xFD | size_lo | size_hi | msg_id | payload... | crc_lo | crc_hi | 0xDD
```

`size` is little-endian with fragment/type flags in the high bits;
`size & 0x3FF` is msgid + payload + CRC (2). CRC-16/XMODEM, poly 0x1021,
covers msgid and payload, stored little-endian.

# Messages this daemon reads

| Id | Name | What we take |
|---|---|---|
| 96 | STATUS_UPDATED | battery left [1], right [2], case [6], charging [7], wear [5] |
| 97 | EXTENDED_STATUS_UPDATED | battery left [2], right [3], case [7], charging [42], wear [6], ANC [12] |
| 119 | NOISE_CONTROLS_UPDATE | ANC at [0] |
| 66 | ACK | ANC at [1] if [0] is 120 |

Wear is nibble-packed: high nibble left, low nibble right. 1 wearing, 2 idle,
3 in case, 4 closed case. Charging flags: bit 4 left, bit 2 right, bit 0 case.
A battery byte of 0 (or 255 for the case) means the unit has not been heard
from; the panel draws `--`.

# Message this daemon writes

Id 120, `NOISE_CONTROLS`, payload one byte: Off=0, ANC=1, Ambient=2,
Adaptive=3. Those are Samsung's values, unrenumbered. Buds 3 Pro has all
four; plain Buds 3 only Off and ANC, which is why this plugin is the Pro.

# Credits

The reverse-engineering is not this daemon's. MagicPodsCore (Aleksandr
Maslov, Andrei Litvintsev) measured the Buds 3 Pro frames this crate tests
against. GalaxyBudsClient (Tim Schneeberger) documented the same SPP
layout independently. Neither tree is vendored here.
