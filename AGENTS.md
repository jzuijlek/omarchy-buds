# AGENTS.md

This repo is two things in one tree.

- **The plugin.** QML that runs inside the Quickshell process drawing the
  Omarchy bar. It is strictly a display: it reads a state file and sends
  commands. It never talks to Bluetooth itself.
- **The daemon**, under `daemon/`. It owns the SPP RFCOMM socket and
  publishes one line of JSON to `$XDG_STATE_HOME/galaxybuds/status.json` on
  every change.

If a change would have the plugin reach the outside world, it belongs in the
daemon instead.

## Build and test

```bash
omarchy plugin validate .
deno run --allow-read tests/model.test.js
cd daemon && cargo test --workspace
```

`omarchy plugin validate` is the authoring contract from
`/usr/share/omarchy/shell/README.md`. It refuses reserved `omarchy.*` ids,
unsafe entry points, missing kind entry points, and any symlink inside the
plugin folder. Do not install this tree by symlink into
`~/.config/omarchy/plugins/`; that copy fails validate. Users install with
`omarchy plugin add <git-url> --enable` then `setup`.

Do not offer a green suite as proof a Bluetooth fix works; that needs the
pair on the box.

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
