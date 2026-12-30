# Changelog

## 2.5.0 (2026-12-30)

- Fixed: the settings window didn't open on PengVIn's newest nightly builds.
- **D-pad for cruise control** replaces Easy cruise control and has a third choice, **Cruise only**: left sets your speed or lowers it, right resumes or raises it, each with a single press and no waiting. The D-pad never blinks then. Your old choice is kept.
- **Page Up** and **Page Down** change the set speed while cruise control is off, too. End then takes that speed.
- The set speed is dimmed while cruise control isn't holding it.
- Below 14 mph, a message says that cruise control needs more speed.
- Cruise control holds the speed more closely, and no longer overshoots when it resumes.

## 2.4.1 (2026-12-27)

- In the settings window, Enter or A turns an on or off setting. Left and right still change positions, units, and the other rows that are not on or off.
- Restore All stays on that page. Hold Y or Delete to put the speedometer settings back to the defaults.

![The speedometer with the current settings](docs/speedometer.png)

## 2.4.0 (2026-12-27)

- **Cruise Control / Tempomat**, off at first. Switch it on in Pause → PengVIn → Mods → SE Speedometer, then press End (or a key you choose) while driving to hold the current speed. Press it again, or the brake, to let go.
- The set speed stays saved after the brake or End. Press End again to take that same speed. Getting out of the car clears it.
- While it is holding, **Page Up** raises the set speed by 1 and **Page Down** lowers it by 1. Both keys can be changed in the same settings page.
- While the Cruise Control / Tempomat setting is on and you are driving, even after the hold lets go, one **D-pad** press blinks and a double press works cruise. **Easy cruise control** swaps that: one press works cruise, and a double press blinks. **D-pad left** sets the current speed, or lowers the set speed if cruise is on. **D-pad right** takes the set speed again, or raises it if cruise is on. Those buttons stay the blinkers when the setting is off. A hold still opens the radio wheel or the character wheel.
- **Cruise controls** puts the cruise binds back to those defaults. The change applies the next time the game starts.
- **Cruise speed step** sets how many mph or km/h each press raises or lowers the set speed. It starts at 1, and can go up to 20.
- **Settings** opens a menu that lists only the options for the current setup, drawn like the PengVIn settings page. **Show speedometer** stays on the PengVIn page. **Settings menu** chooses Dynamic, that window, or Compatible, every setting on the PengVIn page. A change applies the next time the game starts. With the dial on, each enabled line has a position around the dial. With the dial off, the bottom-right readouts are a vertical list, and **Bottom-right speed** can hide the digital speed. **Fine adjustments** opens size and offset for the lines that are on.
- **Transparent background** puts a see-through plate behind the lines. The plate grows with the text and leaves a bezel around the letters. With the dial off, each line has its own plate. **Background around the speedometer** draws that background as one ring around the dial, and only when the dial is on.
- The lines above the dial sit a little higher, so the lowest one no longer lies on the dial.
- **Wrap around the speedometer**, off at first, curves the car name, model, gear and cruise lines around the dial. It is only offered when the dial is on. The position rows still choose the spot. Wrapped lines sit close to the dial. With **Transparent background** on, the plate reaches the speedometer.
- **Fine adjustments** holds size 10 to 32 for a line, the compass number size when that readout is Digital, and left / right and up / down from -120 to 120. With wrap off they move the line. With wrap on, left and right slide it around the speedometer, and up and down move it away or toward the speedometer. Esc or B goes back.
- On the SE Speedometer settings page, the corner speedometer stays up, so a change there shows straight away. On foot it uses a stand-in car so the layout can still be placed. The rest of the pause menu leaves it hidden.
- The F8 note now includes Webshooters. With the round dial off, the car name, model, gear and cruise lines can sit in the same corner as the other Speedometer mod, so leave those off if you run both.
- Looking up the car name or model now happens only when one of those is shown. A full 64-bit model hash is no longer matched by its low half alone.
- If the car goes over the set speed, it slows down gradually. If it drops under, it speeds up gradually.
- A crash, or getting stuck so the wheels just spin, turns cruise control off. The set speed stays until you leave the car.
- Cruise control works on cars and motorcycles. It stays off on bicycles.
- With the dial off, the car name, model, gear, cruise and speed lines are centered. Each one has a spot: Spot 1 is the top line, Spot 2 is below it, and a spot with nothing in it leaves a gap.
- The cruise readout stays **Cruise** and the saved speed. It does not switch to a separate Set line when the hold lets go.

## 2.3.0 (2026-12-27)

- **Car name, model and current gear**, above the dial. Each one has its own on/off in the pause menu, and they start off.
- The name and model come from the car you're in. The gear is R, N, or 1 and up, read the same way Villain-FPV reads it.

## 2.2.1 (2026-12-25)

- Fixed: when F8 turned the speedometer off, the menu still said it was on, and it was back on after a restart. The setting now changes along with the key.

## 2.2.0 (2026-12-25)

- **New name: SE Speedometer.** Another mod is called Speedometer and has the same folder, so you could only have one of the two.
- **You have an older version?** Delete its folder, `speedometer`, or switch it off. Your settings come along; only a key you changed yourself has to be set again.
- **It can be installed in the PengVIn Launcher now** (Mods → Browse), and has an icon there.

## 2.1.1 (2026-12-25)

- Fixed: on the km/h dial, 120 and 140 ran into each other. The dial now has a number every 40 km/h, as big as the ones on the mph dial, and goes up to 280.

## 2.1.0 (2026-12-24)

- **Your speed at the compass**, at the top of the screen (off by default). Two looks:
  - **Digital:** a small number, like "82 MPH". Its size is a setting.
  - **Analog wheel:** a small wheel on its side that turns along the compass, with a pointer at your speed.
- It sits under the compass, or up at the edge of the screen if you play without the compass.
- **The dial in the corner can be switched off**, so you can use the compass speed alone.
- The on/off key is now **F8** (was F6). A key you chose yourself stays.
- Fixed: the speedometer stayed on the screen in the first-person car view. Now it's hidden there, as it should be.

## 2.0.0 (2026-12-20)

First public release, rewritten for PengVIn's native mod system (ABI v1).

- **Analog speedometer** in the bottom-right corner while you drive: needle, digital readout, red zone near the top end.
- **mph or km/h** (0–160 mph or 0–260 km/h dial).
- **Stays out of the way:** hidden on foot, in the first-person car view (the dashboard has its own), while the pause menu or phone is open, and on loading and faded screens.
- **Toggle hotkey** F6, rebindable in Pause → PengVIn → Mods.
- **Settings** in Pause → PengVIn → Mods → Speedometer: show/hide and units.
