# Contributing to Malve

## Layout

```
crates/core      everything that behaves the same on every system
  settings/      the config file and its defaults
  buffer/        the replay buffer, in memory or on disk
  mp4/           writes clips without re-encoding
  engine.rs      owns the buffer on its own thread and saves clips
  nal.rs         H.264 and HEVC byte streams
crates/windows   capture, hardware encoding, hotkey (Windows only)
crates/app       the `malve` program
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

A platform crate provides what `crates/windows` exports: `init`, `displays`,
a `Session` that sends `CaptureEvent`s into the engine's sink, an event loop
for the global hotkey and a single-instance guard. Frames are Annex B, with
parameter sets on keyframes. Everything after that is shared.

## Rules

- Malve never touches games: no injection, no hooks, no reading their memory.
- Performance claims come with measurements. Use `--stats` for dropped frames
  and `cargo run --release -p malve-windows --example gpuload` for the cost to
  a busy GPU.
- `cargo fmt`, `cargo clippy --workspace --all-targets` without warnings and
  `cargo test --workspace` before a pull request.
- Keep files small, errors readable for people, and every buffer bounded.

By contributing you agree that your work is released under both the MIT and
the Apache 2.0 license.
