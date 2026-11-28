# Malve

An open-source game clip recorder. It records in the background the whole
time, like the PS5 does. Press a hotkey and the last moments are saved as an
ordinary MP4 file.

**Status: early.** Works on Windows: replay buffer, manual recording, a window
with library and settings, and a menu that opens over your game. It records
video only.

Not there yet: audio, autostart, installers, grouping clips by game, macOS and
Linux.

## Use it

```
cargo build --release
target\release\malve-ui.exe
```

The window starts the recorder if it is not running. The recorder is a small
program of its own with a tray icon; closing the window leaves it recording.

| Hotkey | What it does |
|---|---|
| **F8** | Save the replay buffer as a clip |
| **Ctrl+F8** | Start or stop recording into one file |
| **Shift+F8** | Open or close the menu over the game |

In the menu, `1` saves the whole buffer, `2` the last 15 seconds, `3` the last
30 seconds, `R` starts or stops recording and `Esc` closes it.

### The window

The window opens maximised, in English unless German is chosen in the
settings.

- **Record:** the replay buffer, drawn as a strip that fills up to its length
  (30 seconds to an hour), with buttons to save all of it or its last 15 or
  30 seconds. Beside it, recording into one file with a large record button.
  Below, the newest clip with its preview.
- **Library:** previews of your clips. Play (in your video player), show in
  folder, rename, trim without re-encoding, move to the recycle bin.
- **Settings:** everything in the config file, and how much room the replay
  buffer needs.

### The recorder alone

```
cargo run --release -p malve
malve displays            # list the displays
malve --config my.toml    # use another config file
malve --stats             # watch for dropped frames
malve --save-after 20     # record 20 seconds, save, quit
```

## Settings file

The first start writes `%APPDATA%\Malve\config.toml`, with every option
explained. The settings page changes the same file and keeps your comments.

At the default quality, 1440p60 averages about 44 Mbit/s and needs up to
about 8 MB per second of footage, so 60 seconds stay within about 500 MB.
Quiet pictures need far less. The replay buffer can be up to an hour long:
with `storage = "auto"`, the default, footage that would not fit in the
memory limit goes to files on disk, and only the newest second stays in
memory. The settings page shows how much room the chosen length needs.

## How it stays out of the way

- Windows Graphics Capture provides the picture. No injection, no hooks, no
  reading of game memory. Hotkeys use `RegisterHotKey`, which is not a hook.
- Colour conversion and encoding happen on the GPU, on its hardware encoder
  (NVENC, AMF or Quick Sync through Media Foundation).
- Only compressed video is kept. Saving never encodes again.
- The interface is a separate program. While it is closed, none of it is
  loaded.
- The menu is left out of your recordings.
- The window and the recorder talk over a named pipe that only your user
  account can open, and the window checks who owns it.

## Measurements

Windows 11, RTX 3060 Ti, i5-12400F, one 2560x1440 display at 164 Hz, recording
1440p60 H.264 at the default quality. Only this one machine so far. These were
taken on the recorder before the tray icon and interface were added.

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

With the interface (release build, same machine):

| | |
|---|---|
| Recorder alone, quiet desktop | 81 MB working set, 3 to 7% of one core |
| Main window open | another 64 MB, about 1% of one core |
| Menu window appears | 310 to 340 ms after its program starts |
| Program size | recorder 1.3 MB, interface 24 MB |

## Known limits

- The menu needs the game to run windowed or borderless. Over exclusive full
  screen, opening it takes the focus and the game may minimise.
- A recording that is interrupted by a crash or power cut stays a `.part` file
  and cannot be played.
- NVIDIA's encoder crashes if it is released while its threads are busy.
  Malve drains it and waits 250 ms first; about 400 restarts in testing then
  passed without a crash. Each restart (switching replay off and on, changing
  settings) leaves about five handles behind.
- HDR displays are not handled and have not been tried.
- The recorded size is fixed when recording starts. A resized window is fitted
  into it.
- If recording has to restart, the replay buffer starts over.
- AMD and Intel encoders use the same code path but have not been tested.
- Another recorder may already use F8. Change it in the settings.

## Working on Malve

**Commit often, in many small steps.** Every fix and every finished slice of a
feature is its own commit, as soon as it builds and its tests pass: not one
large commit, and not five or so for a day of work either. No filler commits:
each one has to be a real change with a clear subject in the imperative and a
short note on why. More in [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), at your choice.
