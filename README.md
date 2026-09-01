# Galaxy Buds for Omarchy

Battery for each bud and the case, the listening modes the pair actually
has, wear state, 360 Audio, Quick connect, and the Bluetooth codec
PipeWire offers for that card, drawn in Omarchy's own panel idiom.

<p align="center">
  <img src="preview.png" alt="The Galaxy Buds panel open in the Omarchy bar" width="380">
</p>

Follows the shape of [omarchy-pods](https://github.com/thisisgm/omarchy-pods),
the AirPods panel for Omarchy, adapted to what Galaxy Buds expose over
Samsung's SPP channel. The protocol facts come from
[MagicPodsCore](https://github.com/steam3d/MagicPodsCore) (the backend of
[omarchpods](https://github.com/tomycostantino/omarchpods)), reimplemented
rather than wrapped: omarchpods is a TUI, not a bar widget.

## Supported pairs

The same Galaxy Buds line MagicPodsCore lists, plus the later models its
source already knows how to identify:

| Model | Battery | Listening modes |
|---|---|---|
| Galaxy Buds | left / right | — |
| Galaxy Buds+ | left / right / case | — |
| Galaxy Buds Live | left / right / case | — |
| Galaxy Buds Pro | left / right / case | Off, Ambient, ANC |
| Galaxy Buds 2 | left / right / case | Off, Ambient, ANC |
| Galaxy Buds 2 Pro | left / right / case | Off, Ambient, ANC |
| Galaxy Buds FE | left / right / case | Off, Ambient, ANC |
| Galaxy Buds Core | left / right / case | Off, Ambient, ANC |
| Galaxy Buds 3 | left / right / case | Off, ANC |
| Galaxy Buds 3 Pro | left / right / case | Off, Ambient, Adaptive, ANC |
| Galaxy Buds 3 FE | left / right / case | Off, Ambient, ANC |
| Galaxy Buds 4 | left / right / case | Off, Ambient, Adaptive, ANC |
| Galaxy Buds 4 Pro | left / right / case | Off, Ambient, Adaptive, ANC |

Listening mode is hidden when the pair has none, or when MagicPodsCore
disabled it (Live: the ANC switch did not round-trip). Only Buds 3 Pro has
been live-tested here; the rest follows MagicPodsCore's measured offsets
and coloured model ids.

The daemon picks the connected pair, then any identified Galaxy Buds. Pass
`--device <MAC>` if more than one pair is paired.

## What it shows

- **Battery** for the left bud, the right bud and the case, each with a
  charging hint and, for the buds, whether they are in the case or in-ear.
  Nothing else on a Linux box knows these numbers: this comes from the SPP
  RFCOMM channel, not `org.bluez.Battery1`.
- **Listening mode** — the subset that pair actually has, from Off / Ambient
  / Adaptive / Noise Cancellation. The panel does not offer a mode the
  firmware will ignore.
- **360 Audio and Quick connect** when that pair reports them over SPP.
  Quick connect is Samsung Seamless Connection (roam to another paired
  host), not BlueZ connect. 360 Audio is the buds-side flag; it may not
  spatialize PipeWire output on Linux.
- **Codec** — the A2DP (or headset) profiles PipeWire offers for this
  pair's card. Auto is `a2dp-sink`. Hidden when `pactl` is missing.

The hero title is the BlueZ alias (`device_name`), falling back to the
model name.

## Deliberately absent

- **Volume and output device** live in the stock Audio panel.
- **Connect, disconnect and forget** live in the stock Bluetooth panel, and
  in `omarchy bluetooth device`.
- **Voice Detect, Siren Detect, EQ, Blade Lights, pinch mapping**
  are real Wearable-app settings this daemon does not speak. See
  [knowledge/plugin-design-decisions.md](knowledge/plugin-design-decisions.md).

## Requirements

- **The daemon in [`daemon/`](daemon), built and running.** See
  [daemon/README.md](daemon/README.md).
- A supported Galaxy Buds pair paired to the machine through the usual
  Bluetooth flow.

## How it works

The plugin does not poll. The daemon writes its status to
`$XDG_STATE_HOME/galaxybuds/status.json` whenever that status changes, and
removes the file when it stops. The panel watches it with a `FileView`, so an
idle desktop runs no processes at all on its behalf. `galaxybudsctl` is
spawned only when you actually change something, over a control socket at
`$XDG_RUNTIME_DIR/galaxybuds.sock`.

The plugin never talks to Bluetooth itself. If `galaxybudsctl` is missing or
the daemon is not running, the panel says so in one line instead of drawing
an empty surface.

## Install

Omarchy clones the plugin into `~/.config/omarchy/plugins/`. It never runs
`setup` for you, and it refuses a plugin folder that contains symlinks.

```
omarchy plugin add https://github.com/jzuijlek/omarchy-buds --enable
~/.config/omarchy/plugins/io.github.jzuijlek.omarchybuds/setup
```

`--enable` places the widget in `barWidget.defaultSection` (right). `omarchy
bar move` only works once the widget is already on the bar. After a later
`git push`, `omarchy plugin update io.github.jzuijlek.omarchybuds` fast-forwards
that checkout.

`setup` installs `rust`, `dbus` and `pkgconf` if they are missing, builds the
daemon into `~/.local`, and enables `galaxybudsd.service`. The icon stays
hidden until the buds are connected (`hideWhenDisconnected`). To keep it
visible:

```
omarchy bar set io.github.jzuijlek.omarchybuds hideWhenDisconnected false --json
```

To build the daemon by hand instead of running `setup`:

```
omarchy pkg add rust dbus pkgconf
cd ~/.config/omarchy/plugins/io.github.jzuijlek.omarchybuds/daemon
cargo build --release
install -Dm755 target/release/galaxybudsd "$HOME/.local/bin/galaxybudsd"
install -Dm755 target/release/galaxybudsctl "$HOME/.local/bin/galaxybudsctl"
install -Dm644 galaxybudsd.service "$HOME/.config/systemd/user/galaxybudsd.service"
systemctl --user daemon-reload
systemctl --user enable galaxybudsd.service
systemctl --user restart galaxybudsd.service
```

`~/.local` is the prefix the unit expects, because it runs
`%h/.local/bin/galaxybudsd`, and Omarchy already puts `~/.local/bin` on
`PATH`, which is where the panel finds `galaxybudsctl`. The unit is bound to
`graphical-session.target`, so the daemon comes back after a reboot.

## Remove

```
systemctl --user disable --now galaxybudsd.service
rm -f ~/.local/bin/galaxybudsd ~/.local/bin/galaxybudsctl ~/.config/systemd/user/galaxybudsd.service
rm -rf ~/.local/state/galaxybuds
omarchy plugin remove io.github.jzuijlek.omarchybuds
```

## Keyboard

| Key | Action |
|---|---|
| `j` / `k`, `↓` / `↑` | move between rows |
| `enter` / `space` | activate the current row |
| `o` | Off |
| `t` | Ambient |
| `a` | Adaptive |
| `n` | Noise Cancellation |
| `r` | refresh |
| `tab` | move to the next panel |
| `esc` | close |

Left click opens the panel. Right click cycles the listening mode without
opening anything. Shortcuts for a mode the pair does not have are ignored.

## Settings

| Setting | Default | Notes |
|---|---|---|
| Hide when disconnected | on | Leaves the bar entirely rather than sitting there with nothing to say. |
| Path to galaxybudsctl | empty | Leave empty to find it on `PATH`. |

## Tests

The same checks Omarchy runs at load time, plus the panel parser and the SPP
codec:

```
omarchy plugin validate .
deno run --allow-read tests/model.test.js
cd daemon && cargo test --workspace
```

## Credits

The hard part is not this panel. It is the Samsung SPP reverse-engineering in
[MagicPodsCore](https://github.com/steam3d/MagicPodsCore) by **Aleksandr
Maslov** and **Andrei Litvintsev**, and independently in
[GalaxyBudsClient](https://github.com/timschneeb/GalaxyBudsClient) by **Tim
Schneeberger**. `galaxybudsd` is a thin SPP client written against packets
those projects already measured, including the per-model coloured ids and
EXTENDED_STATUS charging offsets.

[omarchpods](https://github.com/tomycostantino/omarchpods) is Tomas
Costantino's MagicPodsCore TUI for Omarchy. This plugin does not wrap it;
see [knowledge/plugin-design-decisions.md](knowledge/plugin-design-decisions.md)
for why.

## Licence

MIT, see [LICENSE](LICENSE). Galaxy Buds is a trademark of Samsung
Electronics, which does not sponsor or endorse this plugin.
