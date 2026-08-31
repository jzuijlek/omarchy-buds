---
type: reference
title: The control socket lives under XDG_RUNTIME_DIR
description: Same rule as the AirPods and Pixel Buds daemons, applied here in Rust
tags: [galaxybudsd, ipc, security]
status: stable
---

# What this plugin copied

omapods moved the AirPods daemon's control socket off a predictable,
world-visible `/tmp/app_server` and onto `$XDG_RUNTIME_DIR/librepods.sock`
(mode 0700). `galaxybudsd` does the same from the start:
`$XDG_RUNTIME_DIR/galaxybuds.sock`, permissions `0o700` right after `bind`.

`socket_path()` returns `None` when `XDG_RUNTIME_DIR` is unset or empty, and
both binaries treat that as a startup error rather than falling back to
`/tmp`. A fallback would quietly restore the world-visible socket the
runtime dir exists to avoid.
