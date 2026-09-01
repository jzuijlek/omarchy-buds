# AGENTS.md

This repo is two things in one tree. Keep the split.

- **The plugin.** QML inside the Omarchy Quickshell process. It reads
  `$XDG_STATE_HOME/galaxybuds/status.json` and spawns `galaxybudsctl`. It
  never talks to Bluetooth.
- **The daemon**, under `daemon/`. It owns the SPP RFCOMM socket, identifies
  the pair, and publishes one line of JSON on every change.

If a change would have the plugin reach the outside world, it belongs in the
daemon instead.

Plugin id is `io.github.jzuijlek.omarchybuds`. Do not use an `omarchy.*` id.

## What this panel owns

Same division omapods drew for AirPods. See
[knowledge/plugin-design-decisions.md](knowledge/plugin-design-decisions.md).

| Control | Owner |
|---|---|
| Volume, output device, per-app mixer | stock `omarchy.audio` |
| Connect, disconnect, forget, pairing | stock `omarchy.bluetooth` |
| Per-bud and case battery, wear, listening mode | this plugin |
| 360 Audio, Quick connect (Seamless Connection) | this plugin, SPP, hidden when the model has no offset |
| Bluetooth codec | this plugin, host PipeWire via the daemon's `pactl` side channel |

Do not add Voice Detect, Siren Detect, EQ, Blade Lights, pinch mapping, or
an Adaptive intensity slider. A toggle that cannot round-trip is a lie.
360 Audio is the buds-side flag, not a Linux spatializer.

Do not wrap [omarchpods](https://github.com/tomycostantino/omarchpods) or
vendor MagicPodsCore / GalaxyBudsClient. Those trees are GPL-3.0. This daemon
reimplements the handful of SPP facts they measured.

## Models

The model table lives in `daemon/galaxybuds-common/src/models.rs`: coloured
ids, SPP UUIDs, framing, charging offsets, listening-mode sets, and the
360 Audio / Quick connect offsets. Those facts come from MagicPodsCore's
helper and watchers, plus measured SPP ids for spatial and seamless.
Do not hardcode Buds 3 Pro in discovery, the panel, or copy.

The panel draws whatever `anc_modes`, `has_case`, `spatial`, `seamless`
and `codec` the daemon published. An empty `anc_modes` hides listening
mode. Omitted `spatial` / `seamless` / `codec` hide those rows. Only
Buds 3 Pro has been live-tested here.

## Schema

`SCHEMA_VERSION` in `daemon/galaxybuds-common/src/lib.rs` and
`SUPPORTED_SCHEMA` in `Model.js` bump together. Additive keys may stay on
schema 1: `Model.js` must keep parsing an omitted `anc_modes` as the old
four-mode list, an omitted `has_case` as true, and omitted `spatial` /
`seamless` / `codec` as hidden.

`Model.js` has no QML imports, so `tests/model.test.js` can eval it. Keep
it that way.

## Build and test

```bash
omarchy plugin validate .
deno run --allow-read tests/model.test.js
cd daemon && cargo test --workspace
```

`omarchy plugin validate` is the authoring contract from
`/usr/share/omarchy/shell/README.md`. It refuses reserved `omarchy.*` ids,
unsafe entry points, missing kind entry points, and any symlink inside the
plugin folder.

Do not offer a green suite as proof a Bluetooth fix works; that needs the
pair on the box.

## Install and local copies

Users install with `omarchy plugin add <git-url> --enable` then `setup`.
`omarchy plugin add` never runs setup. `omarchy plugin update` fast-forwards
the checkout and does not rebuild the daemon.

Do not install this tree by symlink into `~/.config/omarchy/plugins/`; that
copy fails validate. The development repo is this workspace. The running
widget is `~/.config/omarchy/plugins/io.github.jzuijlek.omarchybuds`. After
a push, update that checkout with
`omarchy plugin update io.github.jzuijlek.omarchybuds`. After a daemon
change, rebuild and restart `galaxybudsd.service`; setup is the documented
path.

The unit runs `%h/.local/bin/galaxybudsd`. Binaries belong in `~/.local`.

## House style

Copied from omapods, because this panel is a clone of that one:

- Scope is the spec. Do the stated job and stop.
- One line per comment, stating the constraint.
- Comments state constraints, not mechanics.
- Name magic numbers.
- Every parser carries a sample-input comment showing the exact bytes or text it consumes.
- Fail loud and specific.
- No em dashes in comments, commit messages or PR text.
- No invented abbreviations.
- No `Co-Authored-By` for a tool, no "Generated with" line.

## Marketplace

Listing issue: https://github.com/omacom/omarchy-plugin-marketplace/issues/3953
Editing that issue retriggers validation against the current GitHub HEAD.
The listing name is Galaxy Buds; the plugin id does not change.
