# Billet

Per-app gamepad profile editor for Niello Handheld: a standalone
Rust + GTK4 app over the Tongs profile store.

Billet is a front-end over the `tongs` CLI — it never edits profile
files or `tongs.toml` directly. The daemon notices the file changes
and re-resolves the focused app's profile.

## What it does

- **Profiles** — list (Yours / Shipped, class-badged Game / Tuned /
  Generic, with a "modified" marker where your copy shadows a
  shipped profile), create (blank), copy, rename (associations are
  rewritten), delete (with the affected-apps confirm; deleting your
  copy of a shipped profile is the factory restore). Internal
  daemon profiles (niello-osk, niello-panel, niello-capture) are
  filtered out and never offered for editing.
- **Bindings** — the 23-control scheme grid for the selected
  profile. Editing a binding opens the action catalogue picker
  (`tongs binds actions`, searchable, grouped by category) with
  chord building ('+'-joined specs), press-to-capture, and Clear;
  writes go through `tongs binds set` (copy-on-write for shipped
  profiles).
- **Associations** — every app → profile association (yours and
  shipped, marked), assign / unassign / reassign, and unassociated
  known apps with their current resolution. The app picker offers
  running apps (niri), installed apps (.desktop files), and manual
  app-id entry.

## Deep link

```
billet --app <app_id> --profile <name>
```

opens on the Associations view with that app armed (and the profile
selected). Plain `billet` opens on the profile list. The Noctalia
switcher panel launches Billet this way.

## Pad story

Billet deliberately has **no association** for `org.blueak.billet`:
it resolves to Generic Desktop, so the tool that fixes profile
problems works under Generic alone. Everything in the UI is
reachable by keyboard focus navigation (arrows / Tab / Enter / Esc).

## Build

```
cargo build --release
cargo test
```

Requires GTK 4 development libraries (`libgtk-4-dev`).

## Install (Niello Handheld)

```
brew install akinus21/tap/billet
```
