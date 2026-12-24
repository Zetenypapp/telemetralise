# Telemetralise

A free telemetry app and lap coach for **F1 25** on Windows. It shows your own car live while you drive, then shows where the time went.

![The Live page](docs/live.png)

## What it does

- **Live**: speed, gear, inputs, tyres, grip and battery, compared with your best lap.
- **Map**: your best lap as a ghost, and a line to drive with braking points.
- **Laps and Corners**: any two laps on top of each other, what each corner costs you and what to try.
- **Corner speeds**: learns a safe speed and a maximum for each corner from your own laps, for the setup you're running.
- **Race and Tyres**: stints, wear, fuel and gaps.
- **Setup**: things to test, based on what your tyres and floor did.
- **Overlay**: inputs, speed, gear and corner speeds in one see-through panel over the game.

![The Corners page](docs/corners.png)

## Get it

1. Download the zip from [Releases](https://github.com/Zetenypapp/telemetralise/releases/latest), unpack it and run `telemetralise.exe`. There is nothing to install.
2. In F1 25, open Settings, Telemetry Settings and set:

| Setting | Value |
|---|---|
| UDP Telemetry | On |
| UDP Broadcast Mode | Off |
| UDP IP Address | 127.0.0.1 (on a console: your PC's IP address) |
| UDP Port | 20777 |
| UDP Send Rate | 60 Hz |
| UDP Format | 2025, or 2026 with the Season Pack |

3. Drive. Laps save by themselves.

The exe isn't signed, so Windows may show a "Windows protected your PC" message the first time. Choose More info, then Run anyway.

For the overlay, run the game in borderless or windowed mode. If another telemetry app already uses port 20777, change the port on the Connect page and in the game.

## Good to know

- This is an early version. Corner speeds start as rough guesses and get better with more laps.
- Setup ideas are things to test, not guaranteed fixes.
- Maps for 26 tracks are included. The others draw themselves from your laps.
- The app only listens to the telemetry the game sends. It never touches the game, and nothing leaves your PC.
- Laps and settings are in `%APPDATA%\Telemetralise`.

## Build it yourself

With [Rust](https://rustup.rs) installed: `cargo build --release`. Tests: `cargo test`.

## Licence

[MIT](LICENSE). The Inter and Space Grotesk fonts are under the SIL Open Font License (see `assets/`).

Telemetralise is not affiliated with or endorsed by EA, Codemasters or Formula 1.
