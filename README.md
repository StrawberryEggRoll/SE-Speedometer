# SE Speedometer

Shows your speed while you drive the steely wheely automobiley (the car game): on a **round dial** in the corner, **at the compass**, or both. A mod for [PengVIn](https://app.radicle.xyz/nodes/seed.radicle.garden/rad:z2K8fticzSEZb5PF9YDFk2GHY3V3b).

![Driving with the round dial in the bottom-right corner](docs/driving.jpg)

- **Round dial** in the bottom-right corner: a needle, your speed as a number, and a red zone. Up to 160 mph or 280 km/h
- **At the compass**, at the top of the screen: a number, or a little wheel that turns along the compass. With the dial, or instead of it. It's off at first
- **mph or km/h**
- **Car name, model and current gear**, above the dial if you want them. Each one can be shown or hidden. They're off at first
- **The number's size**: 11 steps, from small to huge
- **Without the compass?** Then your speed can sit right at the top edge
- **Out of the way** on foot, in the first-person car view (the dashboard has its own), in the pause menu, on the phone and on loading screens
- **F8** turns it on and off, or any other key you choose
- **Everything is set in the pause menu**, and counts at once

![Your speed at the compass: as a number, and on the wheel](docs/compass.jpg)

## Install

**In the PengVIn Launcher:** Mods → Browse, search for SE Speedometer and press Install. If it isn't in the list, add the link of this page under Sources there.

**By hand:**

1. Close the game.
2. Extract the zip from **Releases** on this page into `~/.local/share/PengVIn/mods/`. Make the `mods` folder if it's missing.
3. Switch SE Speedometer on in the PengVIn Launcher, under Mods.

**Requires** PengVIn stable 0.3.1 (2aba0df) or newer, or unstable 00ca019 or newer, and game version 1.0.2.1.

## Settings

Pause → PengVIn → Mods → SE Speedometer:

| | |
|---|---|
| Show speedometer | on / off |
| Units | mph / km/h |
| Dial in the corner | on / off |
| Speed at the compass | off / digital / analog wheel |
| Digital number size | 10 to 48, default 12 |
| Compass speed position | under the compass / top edge |
| Car name | on / off |
| Car model | on / off |
| Current gear | on / off |
| Toggle speedometer | the key, default F8 |

ViceDrive, Uno com Escada, FasterMP and Menu Mouse use F8 too: if you have one of them, give one of the two another key. The mod that's just called Speedometer draws in the same corner: to have both, switch the dial off here and keep your speed at the compass.

## Uninstall

Remove it in the PengVIn Launcher, or delete the `se-speedometer` folder.

## Building

```sh
cargo build --release --locked   # target/release/libse_speedometer.so
cargo test --release --locked
```

The release's library comes out byte for byte the same with:

```sh
docker run --rm -v "$PWD":/src -w /src rust:1-bookworm cargo build --release --locked
```

`crates/pengvin-mod` is a copy of PengVIn's mod library (ABI v1).

## License

GPL-3.0-or-later (see `LICENSE`), because it includes PengVIn's mod library. Not affiliated with the game's makers or PengVIn.
