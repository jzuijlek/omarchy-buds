---
type: reference
title: What this panel owns, and where its shape differs from omapods and omarchpods
description: The split against the stock panels, and why this is not a MagicPodsCore frontend
tags: [omarchy, quickshell, design]
status: stable
---

# The split

Same division omapods drew for AirPods:

| Control | Owner |
|---|---|
| Volume, output device list, per-app mixer | stock `omarchy.audio` |
| Connect, disconnect, forget, pairing | stock `omarchy.bluetooth` |
| Per-bud and case battery | this plugin |
| Listening mode | this plugin |
| Wear / in-case | this plugin, as a hint on the battery row, not a setting |
| 360 Audio, Quick connect | this plugin, SPP flags, hidden when unmeasured |
| Bluetooth codec | this plugin, PipeWire card profiles via the daemon |
| Voice Detect, Siren Detect, EQ, Blade Lights | nobody here: see below |

# Why this is not omarchpods

[omarchpods](https://github.com/tomycostantino/omarchpods) is a MagicPodsCore
fork with a Python TUI. It lists the Galaxy Buds line, has only been tested
with AirPods, and integrates as a Waybar module plus a Hyprland bind.
Wrapping its WebSocket would pull connect/disconnect and a TUI the stock
Omarchy panels already cover. This plugin talks SPP itself and draws in
the bar, the way omapods and omarchy-pixelbuds do. Codec switching is the
PipeWire card for this pair, published by the daemon through `pactl`, not
a second Bluetooth client in QML. The model table, SPP UUIDs and
listening-mode sets are the same facts MagicPodsCore uses.

# Rows this plugin does not draw, on purpose

- **Voice Detect, Siren Detect, Adaptive ANC intensity.** Real Wearable-app
  settings. MagicPodsCore does not implement them for Galaxy Buds, and there
  is no measured packet on this pair to send. Adding a toggle that cannot
  round-trip would be a lie.
- **EQ, Blade Lights, pinch mapping.** One-time setup, not something
  reached for during a session the way listening mode is.
- **360 Audio** is a buds-side SPP flag (message 124). The panel shows it
  when the model table has an offset. On Linux it may not spatialize
  PipeWire output. Quick connect is Seamless Connection (message 175),
  not BlueZ connect.
- **Adaptive-level slider.** AirPods Adaptive has a separate 0–100 intensity.
  Samsung Adaptive is just one of four discrete states, so there is nothing
  to attach a slider to.
- **Three-way ear-detection cycle.** AirPods expose pause-when-one-out as a
  setting. Galaxy wear is read-only placement, so it is a battery-row hint.

# No polling in the plugin, same as omapods

`Service.qml` watches `$XDG_STATE_HOME/galaxybuds/status.json` with a
`FileView` and runs no process while idle; a click spawns `galaxybudsctl`
once and the process exits. The optimistic-state handling is copied from
omapods' `Service.qml` unchanged. The daemon's codec side channel is the
exception: it runs `pactl` every few seconds because PipeWire profiles
change without an SPP frame. SPP itself is still push-only.
