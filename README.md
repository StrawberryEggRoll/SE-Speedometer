# Speedometer for PengVIn

A native [PengVIn](https://app.radicle.xyz/nodes/seed.radicle.garden/rad:z2K8fticzSEZb5PF9YDFk2GHY3V3b) mod for the steely wheely automobiley (the car game): an analog speedometer in the bottom-right corner while you drive, and your speed under the compass if you like.

- Needle dial with a digital readout, **mph or km/h**
- **Speed at the compass** (off by default): a small number, or a little wheel that turns along the compass. Use it with the corner dial or without
- Hidden on foot, in the first-person car view, while the pause menu or phone is open, and on loading screens
- **F8** turns it on and off (rebindable)

![Speedometer while driving](docs/driving.jpg)

At the compass, digital and analog:

![Speed at the compass](docs/compass.jpg)

What's new: see [CHANGELOG.md](CHANGELOG.md).

## Download

Get `speedometer-<version>.zip` from [Releases](../../releases).

## Requirements

- PengVIn stable 0.3.1 (2aba0df) or newer, or unstable 00ca019 or newer (mod ABI v1). Tested on PengVIn unstable ea32483.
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
| Dial in the corner | on / off |
| Speed at the compass | off / digital / analog wheel |
| Digital number size | 10 to 48, default **12** |
| Compass speed position | under the compass / top edge |
| Hotkey | **Toggle speedometer**, default **F8** |

## Uninstall

Delete the `speedometer` folder.

## Building

```sh
cargo build --release   # target/release/libspeedometer.so
```

Put `libspeedometer.so` next to `mod.toml` in a folder named `speedometer`. `vendor/pengvin-mod` is a copy of PengVIn's mod library (ABI v1).

## License

GPL-3.0-or-later (see `LICENSE`), because it includes PengVIn's mod library. Not affiliated with the game's makers or PengVIn.
