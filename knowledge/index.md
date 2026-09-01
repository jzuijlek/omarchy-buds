---
type: index
title: Platform facts behind this plugin
description: Machine-readable index of the facts this plugin depends on
tags: [omarchy, galaxy-buds, spp, quickshell]
---

# Knowledge bundle

An [Open Knowledge Format](https://github.com/GoogleCloudPlatform/knowledge-catalog/blob/main/okf/SPEC.md)
bundle, following the same shape [omapods](https://github.com/thisisgm/omarchy-pods)
uses for its AirPods facts.

Protocol bytes are sourced from MagicPodsCore's `src/tests/TestsSgb.cpp`,
which is full of real Galaxy Buds 3 Pro frames, from its per-model helper
and watcher tables, and from the published Samsung SPP layout in
GalaxyBudsClient. 360 Audio and Quick connect message ids and offsets
were reimplemented from the same SPP layout, independently of the
MIT-licensed galaxy-buds-control helper that first showed them in an
Omarchy panel. This plugin reimplements those facts rather than vendoring
any of those trees.

| Fact | Why it matters |
|---|---|
| [spp-protocol](spp-protocol.md) | which SPP message gives which field |
| [status-schema](status-schema.md) | the wire format the panel parses and the verbs the control socket accepts |
| [ipc-socket-location](ipc-socket-location.md) | why the control socket lives under `XDG_RUNTIME_DIR` |
| [plugin-design-decisions](plugin-design-decisions.md) | what this panel owns, and where it differs from omapods and omarchpods |
