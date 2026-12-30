//! SE Speedometer for PengVIn: your speed while you drive, on a dial in the bottom-right corner, at the compass, or both.
//!
//! The script tick asks the title (natives) whether the player is in a vehicle and how fast it goes;
//! the overlay draws it (`dial.rs`): the round dial in the corner, and on request the speed under
//! the title's compass, as a number or on a small wheel. Hidden in the first-person car view (the dashboard has its own),
//! while the phone is open, on loading and faded screens, and while the title reports
//! a cutscene or a character switch. On the SE Speedometer settings page the corner speedometer
//! stays up, so a layout change can be seen straight away.
//! On request it also shows the car's name, its model, and the current gear (`vehicles.rs`, `gear.rs`).
//! On request it can hold a set speed (`cruise.rs`): the throttle eases up when the car is slow, and
//! the brake eases on when it is fast.
//! Settings (Pause > PengVIn > Mods > SE Speedometer): Show speedometer stays on that page.
//! Settings opens a menu that lists only the options for the current setup. With the dial off,
//! the bottom-right readouts are a centered vertical list, and each line has a numbered spot.
//! Fine adjustments open from that menu.
//! Hotkey "Toggle speedometer"
//! (default F8, rebindable there), "Cruise Control / Tempomat" (default End), and the keys that
//! raise or lower the set speed (default Page Up and Page Down, rebindable there).
//! While that setting is on and you are driving, D-pad left and right work cruise too (`cruise::PadMode`):
//! left sets the current speed, or lowers it if cruise is on. Right takes the set speed again, or raises it.
//! The set speed stays after a brake, and End takes it again. Leaving the car clears it.
//! "Cruise speed step" sets how many mph or km/h each press changes the set speed.
//! Vehicle Controls can show the same Cruise Control toggle on its card.
//! `moved.rs`: what's left of the versions before 2.2.0, which were called Speedometer.

mod adjust;
mod cruise;
mod dial;
mod gear;
mod menu;
mod moved;
mod tempomat;
#[rustfmt::skip]
mod vehicles;
mod wrap;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use pengvin_mod::actions::{ActionId, KeyChord};
use pengvin_mod::config::ConfigId;
use pengvin_mod::input as inp;
use pengvin_mod::overlay::Overlay;
use pengvin_mod::{Host, LogLevel, NativeMod, declare_mod};

use adjust::{FIELDS, Field, Kind, Settings};
use dial::Compass;

// The title's natives by their 64-bit hashes, named as in PengVIn's own catalog.
const PLAYER_PED_ID: u64 = 0x6471_F11F_F69D_8A77;
const IS_PED_IN_ANY_VEHICLE: u64 = 0xE2DA_35F4_6685_4298;
const GET_VEHICLE_PED_IS_USING: u64 = 0xE5D1_5782_9F6B_52FE;
const GET_ENTITY_SPEED: u64 = 0x5ACC_207E_0494_5AEF;
const GET_ENTITY_MODEL: u64 = 0x6DEF_2C9A_2589_560C;
// _IS_IN_FULL_FIRST_PERSON_MODE: true exactly in the first-person view, looking back included (checked in the game).
// IS_CINEMATIC_FIRST_PERSON_VEHICLE_INTERIOR_CAM_RENDERING, which 2.0.0 asked, is never true there.
const FIRST_PERSON: u64 = 0x6BA5_5EF6_A2A1_54F5;
const IS_SCREEN_FADED_OUT: u64 = 0x20D0_07B8_0AB8_D37F;
const IS_CUTSCENE_PLAYING: u64 = 0x5729_0336_25ED_A6F2;
const IS_PLAYER_SWITCH_IN_PROGRESS: u64 = 0xAD68_86E2_12DF_34E0;

/// The PE timestamp of the title build 1.0.2.1, the only one `PAUSED` is known for.
const BUILD: u32 = 1_794_606_036;
/// A byte in the title's image, the one PengVIn's Villain Wear reads too: 0 running, 1 pause menu or phone, 2 loading.
const PAUSED: usize = 0x0744_6278;

const OLD_ONE: &str = "SE Speedometer: switch the old Speedometer off.";

#[derive(Clone, Default)]
struct Shown {
    visible: bool,
    /// The pause menu is open and these values are the layout preview.
    preview: bool,
    at: Option<Instant>, // last script tick; the title stops ticking while paused
    needle: f32,         // smoothed, in display units
    drive: Drive,
    cruise: String,
    /// Cruise control is holding, not just remembering a speed.
    holding: bool,
}

#[derive(Clone, Default)]
struct Drive {
    speed_ms: f32,
    name: String,
    model: String,
    gear: String,
}

struct Speedo {
    host: Host,
    /// Every setting. PengVIn itself only keeps the ones on its page.
    settings: Mutex<Settings>,
    /// The settings that are on PengVIn's page, by the id it gave them.
    fields: Mutex<Vec<(ConfigId, &'static Field)>>,
    /// All ids on that page, buttons included, so it can be recognised.
    setting_ids: Mutex<Vec<ConfigId>>,
    /// PengVIn's page shows all settings this time: chosen, or because this build has no window for them.
    compatible: OnceLock<bool>,
    /// The open settings menu, if one is open.
    page: Mutex<adjust::Page>,
    /// The player closed the menu while still on the SE Speedometer page.
    menu_dismissed: AtomicBool,
    cruise: tempomat::Tempomat,
    shown: Mutex<Shown>,
    last_reason: AtomicU32,
    /// For pictures and tests: `<data dir>/demo`, if it was there at the start. The speed in it, in mph, is shown instead.
    demo: Option<PathBuf>,
    demo_speed: Mutex<Option<f32>>,
    /// The version from before the new name is still switched on: it does the drawing, and the player is told.
    old_one_runs: bool,
    since: OnceLock<Instant>,
    told: AtomicU32,
}

impl Speedo {
    fn set(&self) -> Settings {
        *self.settings.lock().unwrap()
    }
    fn call1(&self, hash: u64, args: &[u64]) -> Option<u64> {
        // SAFETY: called from `tick`, i.e. on the title's script thread; args are plain values.
        unsafe { self.host.natives().call::<1>(hash, args) }.map(|r| r[0])
    }
    fn call2(&self, hash: u64, args: &[u64]) -> Option<[u64; 2]> {
        // SAFETY: as in `call1`.
        unsafe { self.host.natives().call::<2>(hash, args) }
    }
    fn flag(&self, hash: u64, args: &[u64]) -> bool {
        hash != 0 && self.call1(hash, args).is_some_and(|r| r & 0xff != 0)
    }

    fn pause_state(&self) -> u8 {
        let base = self.host.title_base();
        let mut state = [0u8; 1];
        if base != 0 && self.host.title_timestamp() == BUILD && self.host.memory().read(base + PAUSED, &mut state) {
            state[0]
        } else {
            0
        }
    }

    fn paused(&self) -> bool {
        self.pause_state() != 0
    }

    /// The SE Speedometer settings page. The rest of the pause menu, and the phone, stay hidden.
    fn menu_preview(&self) -> bool {
        if self.pause_state() != 1 {
            return false;
        }
        let ids = self.setting_ids.lock().unwrap();
        menu::settings_page_open(&self.host, &ids)
    }

    fn identify(&self, veh: [u64; 2]) -> (String, String) {
        let hash = self.call1(GET_ENTITY_MODEL, &[veh[0], veh[1]]).unwrap_or(0);
        match vehicles::vehicle_by_key(hash) {
            Some(v) => (v.name.to_owned(), v.model.to_owned()),
            None if hash != 0 => (String::new(), format!("{hash:016X}")),
            None => (String::new(), String::new()),
        }
    }

    fn extras_for(&self, veh: Option<[u64; 2]>, demo: bool) -> (String, String, String) {
        let Settings { show_name: want_name, show_model: want_model, show_gear: want_gear, .. } = self.set();
        if !(want_name || want_model || want_gear) {
            return (String::new(), String::new(), String::new());
        }
        let (name, model) = if !(want_name || want_model) {
            (String::new(), String::new())
        } else if demo {
            ("Bravado Banshee".into(), "banshee".into())
        } else if let Some(veh) = veh {
            self.identify(veh)
        } else {
            (String::new(), String::new())
        };
        let gear = if !want_gear {
            String::new()
        } else if demo {
            "Gear 3".into()
        } else {
            gear::label(self.host).map(|g| format!("Gear {g}")).unwrap_or_default()
        };
        (if want_name { name } else { String::new() }, if want_model { model } else { String::new() }, gear)
    }

    /// What the dial should show this frame: `Ok(speed and extras)` or `Err(reason it's hidden)`.
    fn sample(&self) -> Result<Drive, u32> {
        if !self.set().show {
            return Err(1);
        }
        if self.paused() {
            return Err(2);
        }
        let ped = self.call2(PLAYER_PED_ID, &[]).ok_or(3u32)?;
        if !self.flag(IS_PED_IN_ANY_VEHICLE, &[ped[0], ped[1], 0, 0, 0]) {
            return Err(4);
        }
        let veh = self.call2(GET_VEHICLE_PED_IS_USING, &[ped[0], ped[1], 0]).ok_or(5u32)?;
        if veh == [0, 0] {
            return Err(5);
        }
        if self.flag(FIRST_PERSON, &[]) {
            return Err(6);
        }
        if self.flag(IS_SCREEN_FADED_OUT, &[]) {
            return Err(7);
        }
        if self.flag(IS_CUTSCENE_PLAYING, &[]) || self.flag(IS_PLAYER_SWITCH_IN_PROGRESS, &[]) {
            return Err(8);
        }
        let speed = self.call1(GET_ENTITY_SPEED, &[veh[0], veh[1]]).map_or(0.0, |r| f32::from_bits(r as u32));
        let (name, model, gear) = self.extras_for(Some(veh), false);
        Ok(Drive { speed_ms: if speed.is_finite() { speed.abs() } else { 0.0 }, name, model, gear })
    }

    fn draw(&self, o: &Overlay) {
        let set = self.set();
        let u = dial::units(set.kmh);
        if self.menu_preview() {
            self.draw_menu(o, &set, u);
            return;
        }
        if self.paused() {
            return;
        }
        let mut st = self.shown.lock().unwrap();
        if st.at.is_none_or(|t| t.elapsed() >= Duration::from_millis(250)) {
            st.needle = 0.0;
            return;
        }
        if st.visible {
            st.needle += (st.drive.speed_ms * u.per_ms - st.needle) * 0.25; // ease so it doesn't jitter
        }
        let st = st.clone();
        if !st.visible {
            if !st.cruise.is_empty() {
                draw_extras(o, &set, &Drive::default(), &st.cruise, st.holding, None);
            }
            return;
        }
        let value = st.needle;
        if set.corner {
            dial::corner(o, u, value);
        }
        draw_extras(o, &set, &st.drive, &st.cruise, st.holding, Some(value));
        match Compass::from_choice(set.compass) {
            Compass::Off => {}
            Compass::Digital => dial::digital(o, u, value, dial::size(set.layout.digital_size), set.at_edge),
            Compass::Wheel => dial::wheel(o, u, value, set.at_edge),
        }
    }

    /// The corner dial and its lines, kept up on the SE Speedometer settings page so a change shows at once.
    fn draw_menu(&self, o: &Overlay, set: &Settings, u: &dial::Units) {
        if !set.show {
            return;
        }
        let st = self.shown.lock().unwrap().clone();
        let (drive, value) = if st.preview {
            let value = st.drive.speed_ms * u.per_ms;
            (st.drive, value)
        } else {
            (Drive::stand_in(), 42.0)
        };
        let cruise = if st.cruise.is_empty() && set.tempomat { format!("Cruise 62 {}", u.name) } else { st.cruise };
        if set.corner {
            dial::corner(o, u, value);
        }
        draw_extras(o, set, &drive, &cruise, true, Some(value));
    }

    /// What the menu preview shows: the car you are in, or a stand-in if you are on foot.
    fn preview_drive(&self) -> Drive {
        let placeholder = Drive::stand_in();
        let Some(ped) = self.call2(PLAYER_PED_ID, &[]) else { return placeholder };
        if !self.flag(IS_PED_IN_ANY_VEHICLE, &[ped[0], ped[1], 0, 0, 0]) {
            return placeholder;
        }
        let Some(veh) = self.call2(GET_VEHICLE_PED_IS_USING, &[ped[0], ped[1], 0]) else { return placeholder };
        if veh == [0, 0] {
            return placeholder;
        }
        let speed = self.call1(GET_ENTITY_SPEED, &[veh[0], veh[1]]).map_or(0.0, |r| f32::from_bits(r as u32));
        let (name, model, gear) = self.extras_for(Some(veh), false);
        Drive { speed_ms: if speed.is_finite() { speed.abs() } else { 0.0 }, name, model, gear }
    }

    /// Take new settings: save them, and tell whoever else shows them.
    fn apply_settings(&self, new: Settings) {
        let old = std::mem::replace(&mut *self.settings.lock().unwrap(), new);
        if old.tempomat != new.tempomat {
            self.write_cruise_link();
        }
        if old.show != new.show {
            self.show_in_config("show");
        }
        if old.compatible != new.compatible {
            self.show_in_config("settings_menu");
            self.host.toast("Settings menu changes the next time the game starts.", 6_000);
        }
        if let Err(why) = new.save(Path::new(self.host.data_dir())) {
            self.host.log(LogLevel::Warn, &format!("can't save the speedometer settings: {why}"));
        }
    }

    /// Put a setting on PengVIn's own page and note its id.
    fn register_field(&self, field: &'static Field) {
        let user = std::ptr::from_ref(self) as usize;
        let cfg = self.host.config();
        let now = (field.get)(&self.set());
        let Field { key, label, help, .. } = *field;
        let id = match field.kind {
            Kind::Bool => cfg.register_bool(key, label, help, now != 0, Some(on_bool), user),
            Kind::Choice(names) => cfg.register_choice(key, label, help, names, now as u32, Some(on_choice), user),
            Kind::Int(lo, hi) => cfg.register_int(key, label, help, now, lo, hi, 1, Some(on_int), user),
        };
        if let Some(id) = id {
            self.fields.lock().unwrap().push((id, field));
            self.setting_ids.lock().unwrap().push(id);
        }
    }

    fn field_id(&self, key: &str) -> Option<(ConfigId, &'static Field)> {
        self.fields.lock().unwrap().iter().copied().find(|(_, f)| f.key == key)
    }

    /// Make PengVIn's page say what the setting is now, if it's on there.
    fn show_in_config(&self, key: &str) {
        let Some((id, field)) = self.field_id(key) else { return };
        let now = (field.get)(&self.set());
        let cfg = self.host.config();
        match field.kind {
            Kind::Bool if cfg.get_bool(id) != (now != 0) => _ = cfg.set_bool(id, now != 0),
            Kind::Choice(_) if i64::from(cfg.get_choice(id)) != now => _ = cfg.set_choice(id, now as u32),
            Kind::Int(..) if cfg.get_int(id) != now => _ = cfg.set_int(id, now),
            _ => {}
        }
    }

    /// PengVIn's page changed a setting.
    fn config_changed(&self, id: ConfigId, value: i64) {
        let field = self.fields.lock().unwrap().iter().find(|(i, _)| *i == id).map(|(_, f)| *f);
        if let Some(field) = field {
            self.edit_settings(|s| field.put(s, value));
        }
    }

    fn register_button(&self, key: &str, label: &str, help: &str, f: unsafe extern "C" fn(usize, ConfigId)) {
        let user = std::ptr::from_ref(self) as usize;
        if let Some(id) = self.host.config().register_button(key, label, help, f, user) {
            self.setting_ids.lock().unwrap().push(id);
        }
    }

    fn register_key(&self, key: &str, label: &str, help: &str, vk: u8, f: unsafe extern "C" fn(usize, ActionId)) {
        let user = std::ptr::from_ref(self) as usize;
        let action = self.host.actions().action(key, label).description(help).default_key(KeyChord::new(vk, 0));
        if action.on_trigger(f, user).is_none() {
            self.host.log(LogLevel::Warn, &format!("couldn't register the {label} hotkey"));
        }
    }

    fn restore_settings(&self) {
        self.apply_settings(Settings::defaults());
        self.host.toast("Speedometer settings are back to the defaults.", 6_000);
    }

    fn restore_cruise_controls(&self) {
        match adjust::restore_cruise_hotkeys(Path::new(self.host.data_dir())) {
            Ok(()) => self.host.toast("Cruise controls return to the defaults the next time the game starts.", 6_000),
            Err(why) => {
                self.host.log(LogLevel::Warn, &format!("can't restore the cruise controls: {why}"));
                self.host.toast("Couldn't restore the cruise controls.", 6_000);
            }
        }
    }

    fn take_nav(&self, nav: adjust::Nav) {
        match nav {
            adjust::Nav::Close => {
                self.menu_dismissed.store(true, Ordering::Relaxed);
                self.close_sheet();
            }
            adjust::Nav::RestoreCruise => self.restore_cruise_controls(),
            adjust::Nav::RestoreSettings => self.restore_settings(),
            adjust::Nav::Stay => {}
        }
    }

    fn edit_settings(&self, edit: impl FnOnce(&mut Settings)) {
        let old = self.set();
        let mut new = old;
        edit(&mut new);
        if new != old {
            self.apply_settings(new);
        }
    }

    fn open_menu(&self) {
        self.menu_dismissed.store(false, Ordering::Relaxed);
        self.page.lock().unwrap().show();
        self.host.input().focus(true);
    }

    fn close_sheet(&self) {
        let mut page = self.page.lock().unwrap();
        if page.open {
            page.hide();
            self.host.input().focus(false);
        }
    }

    fn sheet_open(&self) -> bool {
        self.page.lock().unwrap().open
    }

    fn sheet_input(&self) {
        if !self.menu_preview() {
            self.menu_dismissed.store(false, Ordering::Relaxed);
            self.close_sheet();
            return;
        }
        if self.compatible.get() == Some(&true) {
            self.close_sheet();
            return;
        }
        if !self.sheet_open() {
            if self.menu_dismissed.load(Ordering::Relaxed) {
                return;
            }
            self.open_menu();
        }
        let input = self.host.input();
        input.block_title(inp::BLOCK_KEYBOARD | inp::BLOCK_ALL_PAD | inp::BLOCK_MOUSE);
        let pads: Vec<inp::Pad> = (0..4).filter_map(|slot| input.pad_state(slot)).collect();
        let mut page = self.page.lock().unwrap();
        let mut settings = self.set();
        let before = settings;
        let nav = page.pad(&pads, &mut settings);
        let nav = if matches!(nav, adjust::Nav::Stay) {
            let held = input.is_key_down(inp::VK_DELETE)
                || input.is_key_down(inp::VK_Y)
                || pads.iter().any(|pad| pad.buttons & inp::PAD_Y != 0);
            page.restore_hold(held)
        } else {
            nav
        };
        drop(page);
        if settings != before {
            self.apply_settings(settings);
        }
        self.take_nav(nav);
    }
}

impl NativeMod for Speedo {
    const HAS_OVERLAY: bool = true;
    const HAS_KEY_LISTENER: bool = true;
    const HAS_GAMEPAD_LISTENER: bool = true;
    const HAS_MOUSE_LISTENER: bool = true;

    fn init(host: Host) -> Result<Self, String> {
        let data = Path::new(host.data_dir());
        let old_one_runs = moved::old_one_runs(data);
        if old_one_runs {
            host.log(LogLevel::Warn, OLD_ONE);
        } else {
            match moved::bring_settings(data) {
                Ok(false) => {}
                Ok(true) => host.log(LogLevel::Info, "the settings of the old version, Speedometer, are here now"),
                Err(why) => host.log(LogLevel::Warn, &format!("can't bring the settings of the old version along: {why}")),
            }
        }
        let demo = Some(data.join("demo")).filter(|f| f.is_file());
        Ok(Self {
            host,
            settings: Mutex::new(Settings::load(data)),
            fields: Mutex::default(),
            setting_ids: Mutex::default(),
            compatible: OnceLock::new(),
            page: Mutex::new(adjust::Page::new()),
            menu_dismissed: AtomicBool::new(false),
            cruise: tempomat::Tempomat::new(data.join("cruise-log").is_file()),
            shown: Mutex::default(),
            last_reason: AtomicU32::new(u32::MAX),
            demo,
            demo_speed: Mutex::new(None),
            old_one_runs,
            since: OnceLock::new(),
            told: AtomicU32::new(0),
        })
    }

    fn register(&self, host: Host) -> Result<(), String> {
        // These two are PengVIn's to remember; the rest is in our own file.
        for field in &FIELDS[..2] {
            self.register_field(field);
            if let Some((id, _)) = self.field_id(field.key) {
                let cfg = host.config();
                let kept =
                    if matches!(field.kind, Kind::Bool) { i64::from(cfg.get_bool(id)) } else { i64::from(cfg.get_choice(id)) };
                field.put(&mut self.settings.lock().unwrap(), kept);
            }
        }
        let window = menu::available();
        if !window {
            host.log(LogLevel::Warn, "this PengVIn build's settings page isn't known: all settings are on that page itself");
        }
        let compatible = *self.compatible.get_or_init(|| self.set().compatible || !window);
        if compatible {
            for field in &FIELDS[2..] {
                self.register_field(field);
                self.show_in_config(field.key);
            }
            self.register_button("cruise_defaults", "Cruise controls", "Puts the cruise keys back to the defaults: End sets, resumes, or turns cruise off. Page Up and Page Down change the set speed. The change applies the next time the game starts.", on_cruise_defaults);
        } else {
            self.register_button("settings", "Settings", "Opens the speedometer settings for the current setup. Up and down move. Enter or A turns an on or off setting. Left and right change the other rows. Hold Y or Delete to put these settings back to the defaults. Esc closes.", on_settings);
        }
        self.write_cruise_link();
        self.register_key("toggle-speedometer", "Toggle speedometer", "Shows or hides the speedometer.", inp::VK_F8, on_toggle);
        self.register_key(
            "tempomat",
            "Cruise Control / Tempomat",
            "Sets the current speed, takes the saved speed again, or turns cruise control off.",
            inp::VK_END,
            on_tempomat_key,
        );
        self.register_key(
            "cruise-faster",
            "Cruise control faster",
            "Raises the set speed by the cruise speed step, also while cruise control isn't holding.",
            inp::VK_PRIOR,
            on_cruise_faster,
        );
        self.register_key(
            "cruise-slower",
            "Cruise control slower",
            "Lowers the set speed by the cruise speed step, also while cruise control isn't holding.",
            inp::VK_NEXT,
            on_cruise_slower,
        );
        if !host.natives().exists(PLAYER_PED_ID) {
            host.log(LogLevel::Warn, "this isn't title build 1.0.2.1: there's no speed to show");
        }
        Ok(())
    }

    fn tick(&self, frame: u32, dt: f64, player_ready: bool) {
        self.sheet_input();
        if frame.is_multiple_of(15) {
            self.take_cruise_request();
        }
        if self.old_one_runs {
            // The character is there before the loading screen is gone, so it's said a few times.
            let told = self.told.load(Ordering::Relaxed);
            if player_ready && told < 4 && self.since.get_or_init(Instant::now).elapsed().as_secs() >= u64::from(told) * 30 {
                self.told.store(told + 1, Ordering::Relaxed);
                self.host.toast(OLD_ONE, 15_000);
            }
            return;
        }
        if let Some(file) = self.demo.as_ref().filter(|_| frame.is_multiple_of(30)) {
            *self.demo_speed.lock().unwrap() = std::fs::read_to_string(file).ok().and_then(|t| t.trim().parse().ok());
        }
        let demo = *self.demo_speed.lock().unwrap();
        if demo.is_some() {
            self.drop_hold("demo");
        } else {
            self.tick_hold(dt as f32, player_ready);
        }
        let set = self.set();
        let preview = set.show && self.menu_preview();
        let res = if preview {
            Ok(self.preview_drive())
        } else {
            match (player_ready, demo) {
                (false, _) => Err(9),
                (true, Some(mph)) if set.show && !self.paused() => {
                    let (name, model, gear) = self.extras_for(None, true);
                    Ok(Drive { speed_ms: mph / dial::MPH.per_ms, name, model, gear })
                }
                (true, _) => self.sample(),
            }
        };
        let reason = if preview {
            10
        } else {
            match res {
                Ok(_) => 0,
                Err(r) => r,
            }
        };
        if self.last_reason.swap(reason, Ordering::Relaxed) != reason {
            let why = [
                "shown",
                "turned off",
                "pause menu",
                "no player",
                "on foot",
                "no vehicle",
                "first-person car view",
                "screen faded",
                "cutscene/switch",
                "not in the world",
                "settings preview",
            ];
            self.host.log(LogLevel::Info, &format!("speedometer: {}", why.get(reason as usize).unwrap_or(&"?")));
        }
        let (cruise, holding) = self.cruise_label();
        let mut st = self.shown.lock().unwrap();
        st.at = Some(Instant::now());
        st.preview = preview;
        st.visible = res.is_ok();
        st.drive = res.unwrap_or_default();
        st.cruise = cruise;
        st.holding = holding;
    }

    fn overlay(&self, surface: &Overlay) {
        self.draw(surface);
        if self.sheet_open() {
            let page = self.page.lock().unwrap();
            page.draw(surface, &self.set());
        }
    }

    fn on_key(&self, vk: u8, down: bool, _repeats: u16, _modifiers: u8) -> bool {
        if self.sheet_open() {
            if down {
                let mut page = self.page.lock().unwrap();
                let mut settings = self.set();
                let before = settings;
                let nav = page.key(vk, &mut settings);
                drop(page);
                if settings != before {
                    self.apply_settings(settings);
                }
                self.take_nav(nav);
            }
            return true;
        }
        self.cruise_key(vk, down)
    }

    fn on_gamepad(&self, slot: u32, connected: bool, pad: &mut inp::Pad) -> u32 {
        if self.sheet_open() {
            pad.buttons = 0;
            pad.left_x = 0.0;
            pad.left_y = 0.0;
            pad.right_x = 0.0;
            pad.right_y = 0.0;
            return 0;
        }
        self.cruise_pad(slot as usize, connected, pad);
        0
    }

    fn on_mouse(&self, _buttons: u8, _dx: i32, _dy: i32, _wheel: i32) -> bool {
        self.sheet_open()
    }

    fn shutdown(&self) {
        self.release_drive();
    }
}

impl Drive {
    /// For the layout preview while the player is on foot.
    fn stand_in() -> Self {
        Self { speed_ms: 42.0 / dial::MPH.per_ms, name: "Bravado Banshee".into(), model: "banshee".into(), gear: "Gear 3".into() }
    }
}

/// The lines around the dial, or the list in its place. A cruise speed that is only remembered is dimmer.
fn draw_extras(o: &Overlay, set: &Settings, drive: &Drive, cruise: &str, holding: bool, speed: Option<f32>) {
    let l = &set.layout;
    let line = |text, size: u32, color, spot, slot, ox: i32, oy: i32| dial::Extra {
        text,
        size: size as f32,
        color,
        spot: dial::Spot::from_choice(spot),
        slot,
        ox: ox as f32,
        oy: oy as f32,
    };
    let mut lines = Vec::with_capacity(5);
    if set.show_name {
        lines.push(line(drive.name.as_str(), l.name_size, dial::NAME_COLOR, set.name_spot, set.name_slot, l.name_ox, l.name_oy));
    }
    if set.show_model {
        lines.push(line(&drive.model, l.model_size, dial::MODEL_COLOR, set.model_spot, set.model_slot, l.model_ox, l.model_oy));
    }
    if set.show_gear {
        lines.push(line(&drive.gear, l.gear_size, dial::GEAR_COLOR, set.gear_spot, set.gear_slot, l.gear_ox, l.gear_oy));
    }
    let mut color = dial::CRUISE_COLOR;
    if !holding {
        color[3] *= 0.7;
    }
    lines.push(line(cruise, l.cruise_size, color, set.cruise_spot, set.cruise_slot, l.cruise_ox, l.cruise_oy));
    let number = speed.filter(|_| !set.corner && set.corner_speed).map(|v| dial::speed_line(dial::units(set.kmh), v));
    if let Some((text, color)) = &number {
        lines.push(dial::Extra {
            text,
            size: dial::SPEED_SIZE,
            color: *color,
            spot: dial::Spot::Center,
            slot: set.speed_slot,
            ox: 0.0,
            oy: 0.0,
        });
    }
    dial::extras(o, &lines, set.corner, set.hud_panel, set.hud_wrap, set.hud_ring);
}

fn with(user: usize, f: impl FnOnce(&Speedo)) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if user != 0 {
            // SAFETY: `user` is the live mod registered in `register`.
            f(unsafe { &*(user as *const Speedo) })
        }
    }));
}
unsafe extern "C" fn on_bool(user: usize, id: ConfigId, value: bool) {
    with(user, |m| m.config_changed(id, i64::from(value)));
}
unsafe extern "C" fn on_choice(user: usize, id: ConfigId, index: u32) {
    with(user, |m| m.config_changed(id, i64::from(index)));
}
unsafe extern "C" fn on_int(user: usize, id: ConfigId, value: i64) {
    with(user, |m| m.config_changed(id, value));
}
unsafe extern "C" fn on_settings(user: usize, _id: ConfigId) {
    with(user, |m| m.open_menu());
}
unsafe extern "C" fn on_cruise_defaults(user: usize, _id: ConfigId) {
    with(user, |m| m.restore_cruise_controls());
}
unsafe extern "C" fn on_tempomat_key(user: usize, _id: ActionId) {
    with(user, |m| m.cruise.toggle());
}
unsafe extern "C" fn on_cruise_faster(user: usize, _id: ActionId) {
    with(user, |m| m.cruise.step(1));
}
unsafe extern "C" fn on_cruise_slower(user: usize, _id: ActionId) {
    with(user, |m| m.cruise.step(-1));
}
unsafe extern "C" fn on_toggle(user: usize, _id: ActionId) {
    with(user, |m| {
        // The menu then says the same, and it stays that way after a restart.
        m.edit_settings(|s| s.show = !s.show);
        m.host.log(LogLevel::Info, if m.set().show { "speedometer on (hotkey)" } else { "speedometer off (hotkey)" });
    });
}

declare_mod!(Speedo);
