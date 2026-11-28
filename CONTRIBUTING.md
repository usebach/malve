# Contributing to Malve

## Layout

```
crates/core      everything that behaves the same on every system
  settings/      the config file, its defaults and saving it
  buffer/        the replay buffer, in memory or on disk
  mp4/           writes, reads, trims and streams clips without re-encoding
  engine/        owns the buffer on its own thread, saves and records
  ipc.rs         what the window and the recorder say to each other
  nal.rs         H.264 and HEVC byte streams
crates/windows   capture, encoding, tray, hotkeys, control pipe (Windows only)
crates/app       `malve`, the background recorder
crates/ui        `malve-ui`, the window and the menu (GPUI)
```

## How a frame travels

1. The capture thread wakes once per frame and takes the newest picture from
   Windows Graphics Capture.
2. The GPU's video processor converts it to NV12, scaling if asked.
3. The GPU's hardware encoder compresses it. Raw frames never leave video
   memory.
4. The compressed frame goes to the buffer thread, which keeps groups that
   each start on a keyframe and drops the oldest.
5. Saving takes a snapshot of those groups (references, not copies) and writes
   an MP4 header followed by the footage.

## Adding a platform

A platform crate provides what `crates/windows` exports: capture sessions that
send `CaptureEvent`s into the engine's sink, the shell (hotkeys, tray,
notifications), the control channel and the desktop helpers the interface
uses (`crates/ui/src/platform.rs` lists them). Frames are Annex B, with
parameter sets on keyframes. Everything else is shared.

## Rules

- Malve never touches games: no injection, no hooks, no reading their memory.
- Performance claims come with measurements. Use `--stats` for dropped frames
  and `cargo run --release -p malve-windows --example gpuload` for the cost to
  a busy GPU.
- `cargo fmt`, `cargo clippy --workspace --all-targets` without warnings and
  `cargo test --workspace` before a pull request.
- Keep files small, errors readable for people, and every buffer bounded.
- Never block the interface thread, and take colours from `theme.rs`.

## Commits

- Commit early and often: every fix, every finished slice of a feature and
  every rename gets its own commit as soon as it builds and its tests pass.
- Many small commits are wanted, filler commits are not. Each one is a real
  change that stands on its own.
- The subject is imperative ("Add the clip library", "Fix a crash when capture
  restarts"); a short body says why.
- Every commit must build.

By contributing you agree that your work is released under both the MIT and
the Apache 2.0 license.
