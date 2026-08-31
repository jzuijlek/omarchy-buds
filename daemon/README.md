# galaxybudsd

The background half of this plugin. omapods vendors a fork of `librepods`
because there was no packaged library for the AirPods protocol on Linux.
Galaxy Buds 3 Pro are in between that and Pixel Buds: the protocol lives in
[MagicPodsCore](https://github.com/steam3d/MagicPodsCore) (and
[GalaxyBudsClient](https://github.com/timschneeb/GalaxyBudsClient)), but
those are full applications, GPL-3.0, and not a crate this daemon can depend
on. So `galaxybudsd` reimplements the handful of SPP messages the panel
needs, against the packets MagicPodsCore already measured on Buds 3 Pro.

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

Pair your Galaxy Buds 3 Pro first (`bluetoothctl` or the stock Omarchy
Bluetooth panel). `galaxybudsd` looks for a paired device advertising the
Samsung SPP UUID (or the coloured model UUID 340/341) and needs no further
configuration; pass `--device <MAC>` to skip discovery.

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
