---
type: reference
title: The galaxybudsd status file and control verbs, key by key
description: The exact wire format Model.js parses, and every verb galaxybudsctl accepts
tags: [galaxybudsd, ipc, schema]
status: stable
---

# Where it comes from

`galaxybudsd` writes the whole status object, one line of compact JSON,
through a temp-file-plus-rename, so a reader never sees a half-written line.

- **It writes only on change.** A control verb the buds ignored produces no write.
- **It is removed on shutdown**, from the `main()` cleanup path after the
  signal-or-task-exit select, for both `SIGINT` and `SIGTERM`. An absent
  state file is how `Service.qml`'s `FileView` learns the daemon stopped.

Every field arrives over the same SPP session, so `connected: false` means
every other field is stale, not just silent.

# The keys the panel reads

| Key | Type | Meaning |
|---|---|---|
| `schema_version` | int | currently 1, gates incompatible bumps |
| `connected` | bool | the SPP RFCOMM session, not the A2DP audio link |
| `device_name` | string | the BlueZ alias |
| `model` | string | kebab slug, e.g. `buds3-pro` |
| `model_name` | string | display name, e.g. `"Galaxy Buds 3 Pro"` |
| `anc_modes` | int[] | listening modes this pair accepts; empty hides the section |
| `has_case` | bool | original Buds have no case battery; omitted means true |
| `anc_mode` | int | -1 unknown, 0 off, 1 ANC, 2 ambient, 3 adaptive |
| `left`, `right` | object | `{available, level, charging, in_case, wearing}` |
| `case` | object | `{available, level, charging}` |
| `spatial` | bool | 360 Audio; omitted hides the row |
| `seamless` | bool | Quick connect; omitted hides the row |
| `codec` | object | PipeWire card `{card, active, codec, mode, options}`; omitted or one option hides the row |

An omitted `anc_modes` is the old Buds 3 Pro-only schema, so the panel
falls back to all four modes. An explicit empty array means hide listening
mode.

# Control verbs

Sent as one line to `$XDG_RUNTIME_DIR/galaxybuds.sock`, newline-terminated,
answered with one line back (`ok` or `error: ...`):

```
anc:off  anc:ambient  anc:adaptive  anc:anc
spatial:on  spatial:off
seamless:on  seamless:off
codec:a2dp-sink  codec:a2dp-sink-sbc
refresh
```

`anc:transparency`, `anc:aware` and `anc:active` are accepted as aliases.
The daemon still refuses a mode the identified pair does not support.
`spatial` and `seamless` are refused when the model has no offset.
`codec:` is a PipeWire card profile, not an SPP frame: the daemon runs
`pactl set-card-profile` and refreshes the `codec` object. The generic
`a2dp-sink` profile is labeled Auto unless PipeWire names a codec in its
description, which is how AAC shows up on this pair: there is no
`a2dp-sink-aac` profile to pin.
`refresh` re-publishes the daemon's current in-memory status and does not
touch the buds. The panel itself never sends it: pressing `r` reloads the
file locally, exactly like omapods.
