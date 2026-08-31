# galaxybudsd

The background half of this plugin. omapods vendors a fork of `librepods`
because there was no packaged library for the AirPods protocol on Linux.
Galaxy Buds are in between that and Pixel Buds: the protocol lives in
[MagicPodsCore](https://github.com/steam3d/MagicPodsCore) (and
[GalaxyBudsClient](https://github.com/timschneeb/GalaxyBudsClient)), but
those are full applications, GPL-3.0, and not a crate this daemon can depend
on. So `galaxybudsd` reimplements the handful of SPP messages the panel
needs, against the packets and per-model tables MagicPodsCore already
measured.

Two binaries:

- **`galaxybudsd`** — connects to the Samsung SPP RFCOMM channel, reads
  battery, case-placement and ANC updates, and publishes them as one line of
  JSON to `$XDG_STATE_HOME/galaxybuds/status.json` on every change. Also
  opens a control socket at `$XDG_RUNTIME_DIR/galaxybuds.sock`.
- **`galaxybudsctl`** — sends one verb to that socket and prints the reply.
  This is what the panel's `Service.qml` spawns for every control.

See `../knowledge/spp-protocol.md` for where each published field comes from
on the wire, and `../knowledge/status-schema.md` for the file format and
verb list.

## Building

```bash
cd daemon
cargo build --release
```

Requires a Rust toolchain (edition 2021) and, transitively through `bluer`,
D-Bus development headers:

```bash
# Arch Linux
omarchy pkg add rust dbus pkgconf
```

## Installing

```bash
install -Dm755 target/release/galaxybudsd "$HOME/.local/bin/galaxybudsd"
install -Dm755 target/release/galaxybudsctl "$HOME/.local/bin/galaxybudsctl"
install -Dm644 galaxybudsd.service "$HOME/.config/systemd/user/galaxybudsd.service"
systemctl --user daemon-reload
systemctl --user enable --now galaxybudsd.service
```

Pair your Galaxy Buds first (`bluetoothctl` or the stock Omarchy Bluetooth
panel). `galaxybudsd` looks for a paired device advertising a Galaxy Buds
SPP UUID or coloured model id, and needs no further configuration; pass
`--device <MAC>` to skip discovery or to pick among several pairs.

## Running by hand

```bash
RUST_LOG=galaxybudsd=debug cargo run -- --device AA:BB:CC:DD:EE:FF
```

```bash
galaxybudsctl anc:ambient
galaxybudsctl anc:anc
galaxybudsctl anc:adaptive
galaxybudsctl anc:off
galaxybudsctl refresh
```

## What is not here

Voice Detect, Siren Detect, Adaptive ANC intensity, EQ, 360 Audio, Blade
Lights and pinch mapping are real Wearable-app settings. MagicPodsCore does
not speak them for Galaxy Buds, and none has a row in this panel. Same
reasoning as omapods' mic-mode omission: a bar widget is not the place to
reproduce the whole companion app.
