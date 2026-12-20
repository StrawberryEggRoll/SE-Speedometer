# Speedometer for PengVIn

A native [PengVIn](https://app.radicle.xyz/nodes/seed.radicle.garden/rad:z2K8fticzSEZb5PF9YDFk2GHY3V3b) mod for the steely wheely automobiley (the car game): an analog speedometer in the bottom-right corner while you drive.

- Needle dial with a digital readout, **mph or km/h**
- Hidden on foot, in the first-person car view, while the pause menu or phone is open, and on loading screens
- **F6** turns it on and off (rebindable)

![Speedometer while driving](docs/driving.jpg)

What's new: see [CHANGELOG.md](CHANGELOG.md).

## Download

Get `speedometer-<version>.zip` from [Releases](../../releases).

## Requirements

- PengVIn from the **unstable** channel (the one with mod support): 00ca019 or newer, mod ABI v1. Tested on v0.3.0 (e67b305).
- Linux x86_64

## Install

1. Close the game.
2. Extract the zip into `~/.local/share/PengVIn/mods/`. Make the `mods` folder if it's missing.
3. Check that `~/.local/share/PengVIn/mods/speedometer/mod.toml` exists.
4. Start the game and get in a car.

## Settings

Pause → PengVIn → Mods → Speedometer:

| | |
|---|---|
| Show speedometer | on / off |
| Units | mph / km/h |
| Hotkey | **Toggle speedometer**, default **F6** |

## Uninstall

Delete the `speedometer` folder.

## Building

```sh
cargo build --release   # target/release/libspeedometer.so
```

Put `libspeedometer.so` next to `mod.toml` in a folder named `speedometer`. `vendor/pengvin-mod` is a copy of PengVIn's mod library (ABI v1).

## License

GPL-3.0-or-later (see `LICENSE`), because it includes PengVIn's mod library. Not affiliated with the game's makers or PengVIn.
