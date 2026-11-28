# Malve

An open-source game clip recorder. It records in the background the whole
time, like the PS5 does. Press a hotkey and the last moments are saved as an
ordinary MP4 file.

**Status: the foundation.** On Windows, Malve records the screen, keeps the
replay buffer and saves clips. It runs in a console window and records video
only.

Not there yet: audio, tray icon, notifications, the clip library and trimming,
a settings window, autostart, installers, other languages, macOS and Linux.

## Use it

```
cargo run --release -p malve
```

Press **F8** to save the last 60 seconds to `Videos/Malve`. **Ctrl+C** quits.

```
malve displays            # list the displays
malve --config my.toml    # use another config file
malve --stats             # watch for dropped frames
malve --save-after 20     # record 20 seconds, save, quit
```

## Settings

The first start writes `%APPDATA%\Malve\config.toml`, with every option
explained: what to record (a display or a window), frame rate, resolution,
H.264 or HEVC, quality, replay length, memory or disk buffer, memory limit,
output folder, file name and hotkey.

At the default quality, 1440p60 needs up to about 3.6 MB per second of
footage, so 60 seconds stay within about 220 MB. Quiet pictures need far
less. In disk mode the footage goes to files, and only the newest second stays
in memory.

## How it stays out of the way

- Windows Graphics Capture provides the picture. No injection, no hooks, no
  reading of game memory.
- Colour conversion and encoding happen on the GPU, on its hardware encoder
  (NVENC, AMF or Quick Sync through Media Foundation).
- Only compressed video is kept.
- Saving writes what is already encoded. Nothing is encoded again.

## Measurements

Windows 11, RTX 3060 Ti, i5-12400F, one 2560x1440 display at 164 Hz, recording
1440p60 H.264 at the default quality. Only this one machine so far.

Cost to a busy GPU, using the `gpuload` example (a full screen window keeping
the GPU at 100%, a synthetic load and not a real game), three runs of 15 s
each:

| | Malve off | Malve on |
|---|---|---|
| Average frame rate | 880 to 889 fps | 827 to 829 fps (about 6% lower) |
| Median frame time | 1.13 to 1.14 ms | 1.14 to 1.15 ms |
| 99th percentile frame time | 1.46 to 1.50 ms | 1.86 to 1.96 ms |
| Frames Malve dropped | | 0 |

About half of that cost appears already at 10 fps recording (856 fps), so it
comes from screen capture being active; recording at 1080p did not reduce it
noticeably (833 fps). Bringing it down is open work.

During these runs Malve used 1 to 3% of one CPU core and about 125 MB of
memory (working set, 15 s of footage).

A 150 s run on an otherwise quiet desktop with the default 60 s buffer:

- memory levelled off at about 102 MB working set, 165 MB private, with 27 MB
  of footage
- about 2% of one CPU core
- 37 of about 9,000 frames dropped (0.4%), two at a time every several
  seconds; the cause is not known yet
- the 61 s clip was written in 26 ms and decoded without errors

"Quiet" is not free yet: Malve encodes 60 frames a second even when nothing
changes. With the GPU at its idle clocks, `nvidia-smi` showed about 60%
encoder and 35% GPU utilisation during that run.

To get no dropped frames next to a busy GPU, Malve asks Windows for the
"realtime" GPU scheduling class. With the "high" class it lost about 45% of
frames.

To reproduce:

```
cargo run --release -p malve-windows --example gpuload -- 15 150
```

## Known limits

- HDR displays are not handled and have not been tried.
- The recorded size is fixed when recording starts. A resized window is fitted
  into it.
- If recording has to restart (for example after a driver reset), the buffer
  starts over.
- AMD and Intel encoders use the same code path but have not been tested.
- F8 may be taken by another recorder. Change it in the config file.

## License

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), at your choice.
