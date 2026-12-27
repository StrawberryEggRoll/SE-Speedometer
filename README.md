# SE Speedometer

Shows your speed while you drive the steely wheely automobiley (the car game): on a **round dial** in the corner, **at the compass**, or both. A mod for [PengVIn](https://app.radicle.xyz/nodes/seed.radicle.garden/rad:z2K8fticzSEZb5PF9YDFk2GHY3V3b).

![Driving with the round dial in the bottom-right corner](docs/driving.jpg)

![Speedometer wrapped](docs/speedometer.png)

- **Round dial** in the bottom-right corner: a needle, your speed as a number, and a red zone. Up to 160 mph or 280 km/h
- **At the compass**, at the top of the screen: a number, or a little wheel that turns along the compass. With the dial, or instead of it. It's off at first
- **mph or km/h**
- **Car name, model and current gear**, if you want them. Each one can be shown or hidden. With the dial on, a position puts it above, below, or around the dial. With the dial off, each line is centered and sits in a numbered spot. They're off at first
- **Settings** opens a menu that lists only the options for the current setup. **Show speedometer** stays on the PengVIn page. Enter or A turns an on or off setting. Left and right change the other rows. Hold **Y** or **Delete** to put these settings back to the defaults. With the dial off, Spot 1 is the top line, Spot 2 is below it, and a spot with nothing in it leaves a gap. **Bottom-right speed** can hide the digital speed. **Fine adjustments** opens size and offset for the lines that are on
- **Transparent background**, off at first: a see-through plate behind those lines. The plate grows with the text and leaves a bezel around the letters. With the dial off, each line has its own plate
- **Background around the speedometer**, off at first, and only when the dial is on: with the transparent background on, one see-through ring around the speedometer instead of a plate on each line. The ring is the same thickness all the way around, as thick as the largest line's background
- **Wrap around the speedometer**, off at first, and only when the dial is on: curves those lines around the dial. The position rows still choose the spot. With the transparent background on, the plate reaches the speedometer
- **Fine adjustments**: size is 10 to 32. Left / right and up / down run from -120 to 120. With wrap off they move the line right or down. With wrap on, left and right slide it around the speedometer, and up and down move it away or toward the speedometer. Esc or B goes back
- **Cruise Control / Tempomat**, off at first. **End** holds the current speed: the car speeds up and slows down gradually to keep it. **Page Up** raises the set speed, **Page Down** lowers it. **Cruise speed step** sets how many mph or km/h each press changes it, from 1 to 20. Brake or End lets go, and the set speed stays until you get out of the car. End again takes that same speed. A crash or getting stuck also lets go. Cruise control works on cars and motorcycles, and stays off on bicycles. While this setting is on and you are driving, even after the hold lets go, one **D-pad** press blinks and a double press works cruise. **Easy cruise control** swaps that: one press works cruise, and a double press blinks. **D-pad left** sets the current speed, or lowers the set speed if cruise is on. **D-pad right** takes the set speed again, or raises it if cruise is on. Those two buttons are the blinkers again when Cruise Control is off. A hold still opens the radio wheel or the character wheel. **Cruise controls** puts those defaults back. The keys can be changed in the same settings page
- **The number's size**: 11 steps, from small to huge
- **Without the compass?** Then your speed can sit right at the top edge
- **Out of the way** on foot, in the first-person car view (the dashboard has its own), on the phone and on loading screens
- **On the SE Speedometer settings page** the corner speedometer stays up, so a settings change shows straight away. On foot it uses a stand-in car. The rest of the pause menu leaves it hidden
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
| Settings menu | Dynamic / Compatible. Dynamic opens the settings window. Compatible puts every setting on this page. A change applies the next time the game starts |
| Settings | opens the menu for the current setup. Dynamic only. Enter or A turns an on or off setting. Hold Y or Delete to put these settings back to the defaults |

The Settings menu lists only what applies now. With the speedometer on:

| | |
|---|---|
| Units | mph / km/h |
| Dial in the corner | on / off |
| Bottom-right speed | on / off. Only when the dial is off |
| Speed at the compass | off / digital / analog wheel |
| Compass speed position | under the compass / top edge, when compass speed is on |
| Car name | on / off |
| Car name position | around the dial when the dial is on. Spot 1 to Spot 8 when the dial is off |
| Car model | on / off |
| Car model position | the same spots |
| Current gear | on / off |
| Gear position | the same spots |
| Cruise control position | the same spots. Only when cruise control is on |
| Speed position | Spot 1 to Spot 8. Only when the dial is off and Bottom-right speed is on |
| Transparent background | off / on |
| Background around the speedometer | off / on. Only when the dial and transparent background are on |
| Wrap around the speedometer | off / on. Only when the dial is on |
| Cruise Control / Tempomat | on / off |
| Easy cruise control | on / off. Only when cruise control is on. On: one D-pad press works cruise, and a double press blinks. Off: one press blinks, and a double press works cruise |
| Cruise speed step | 1 to 20, default 1 |
| Cruise controls | Set to default. End, Page Up, Page Down, and the D-pad cruise controls. Applies the next time the game starts |
| Fine adjustments | size and offset for the lines that are on, and the compass number size when that is Digital |
| Toggle speedometer | the key, default F8 |
| Cruise Control / Tempomat | the key, default End |
| Cruise control faster | the key, default Page Up |
| Cruise control slower | the key, default Page Down |

ViceDrive, Uno com Escada, FasterMP, Menu Mouse and Webshooters use F8 too: if you have one of them, give one of the two another key. The mod that's just called Speedometer draws in the same corner: to have both, switch the dial off here and keep your speed at the compass. If you do that, leave the car name, model, gear and cruise lines off as well, because with the dial off those sit in the bottom-right corner too.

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
