//! The SE Speedometer settings menu.
//!
//! PengVIn draws every registered setting on one page and cannot hide a row.
//! Show stays on that page. Settings opens this menu, which lists only the
//! options that match the current setup. Fine adjustments are a page of their own.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use pengvin_mod::input::{self as inp, Pad};
use pengvin_mod::overlay::Overlay;

use crate::dial;

const SIZE_MIN: i32 = 10;
const SIZE_MAX: i32 = 32;
/// The settings page's Restore All prompt is a hold, not a tap.
const RESTORE_HOLD: Duration = Duration::from_millis(750);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub digital_size: u32,
    pub name_size: u32,
    pub model_size: u32,
    pub gear_size: u32,
    pub cruise_size: u32,
    pub name_ox: i32,
    pub name_oy: i32,
    pub model_ox: i32,
    pub model_oy: i32,
    pub gear_ox: i32,
    pub gear_oy: i32,
    pub cruise_ox: i32,
    pub cruise_oy: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub show: bool,
    pub kmh: bool,
    pub corner: bool,
    pub corner_speed: bool,
    pub compass: u32,
    pub at_edge: bool,
    pub show_name: bool,
    pub show_model: bool,
    pub show_gear: bool,
    pub name_spot: u32,
    pub model_spot: u32,
    pub gear_spot: u32,
    pub cruise_spot: u32,
    pub name_slot: u32,
    pub model_slot: u32,
    pub gear_slot: u32,
    pub cruise_slot: u32,
    pub speed_slot: u32,
    pub hud_panel: bool,
    pub hud_ring: bool,
    pub hud_wrap: bool,
    pub tempomat: bool,
    pub easy_cruise: bool,
    pub cruise_step: u32,
    /// Compatible lists every setting on the PengVIn page. Dynamic uses this window.
    pub compatible: bool,
    pub layout: Layout,
}

impl Layout {
    pub fn defaults() -> Self {
        Self {
            digital_size: dial::DEFAULT_SIZE,
            name_size: dial::NAME_SIZE as u32,
            model_size: dial::MODEL_SIZE as u32,
            gear_size: dial::GEAR_SIZE as u32,
            cruise_size: dial::CRUISE_SIZE as u32,
            name_ox: 0,
            name_oy: 0,
            model_ox: 0,
            model_oy: 0,
            gear_ox: 0,
            gear_oy: 0,
            cruise_ox: 0,
            cruise_oy: 0,
        }
    }
}

impl Settings {
    pub fn defaults() -> Self {
        Self {
            show: true,
            kmh: false,
            corner: true,
            corner_speed: true,
            compass: 0,
            at_edge: false,
            show_name: false,
            show_model: false,
            show_gear: false,
            name_spot: 0,
            model_spot: 0,
            gear_spot: 0,
            cruise_spot: 0,
            name_slot: 0,
            model_slot: 1,
            gear_slot: 2,
            cruise_slot: 3,
            speed_slot: 4,
            hud_panel: false,
            hud_ring: false,
            hud_wrap: false,
            tempomat: false,
            easy_cruise: false,
            cruise_step: 1,
            compatible: false,
            layout: Layout::defaults(),
        }
    }

    pub fn load(data: &Path) -> Self {
        let saved = data.join("settings.toml");
        if let Ok(text) = fs::read_to_string(&saved) {
            return parse(&text);
        }
        let mut settings = Self::defaults();
        if let Some(config) = pengvin_config(data)
            && let Ok(text) = fs::read_to_string(config)
        {
            settings = parse(&text);
        }
        let layout_file = data.join("layout.toml");
        if let Ok(text) = fs::read_to_string(layout_file) {
            settings.layout = parse(&text).layout;
        }
        let _ = settings.save(data);
        settings
    }

    pub fn save(&self, data: &Path) -> std::io::Result<()> {
        fs::create_dir_all(data)?;
        fs::write(data.join("settings.toml"), self.text())
    }

    fn text(&self) -> String {
        let l = self.layout;
        format!(
            "show = {}\nunits = {}\ncorner = {}\ncorner_speed = {}\ncompass = {}\ncompass_position = {}\ncar_name = {}\ncar_model = {}\ngear = {}\nname_spot = {}\nmodel_spot = {}\ngear_spot = {}\ncruise_spot = {}\nname_slot = {}\nmodel_slot = {}\ngear_slot = {}\ncruise_slot = {}\nspeed_slot = {}\nhud_panel = {}\nhud_ring = {}\nhud_wrap = {}\ntempomat = {}\neasy_cruise = {}\ncruise_step = {}\nsettings_menu = {}\ndigital_size = {}\nname_size = {}\nmodel_size = {}\ngear_size = {}\ncruise_size = {}\nname_ox = {}\nname_oy = {}\nmodel_ox = {}\nmodel_oy = {}\ngear_ox = {}\ngear_oy = {}\ncruise_ox = {}\ncruise_oy = {}\n",
            bit(self.show),
            u8::from(self.kmh),
            bit(self.corner),
            bit(self.corner_speed),
            self.compass,
            u8::from(self.at_edge),
            bit(self.show_name),
            bit(self.show_model),
            bit(self.show_gear),
            self.name_spot,
            self.model_spot,
            self.gear_spot,
            self.cruise_spot,
            self.name_slot,
            self.model_slot,
            self.gear_slot,
            self.cruise_slot,
            self.speed_slot,
            u8::from(self.hud_panel),
            u8::from(self.hud_ring),
            u8::from(self.hud_wrap),
            bit(self.tempomat),
            bit(self.easy_cruise),
            self.cruise_step,
            u8::from(self.compatible),
            l.digital_size,
            l.name_size,
            l.model_size,
            l.gear_size,
            l.cruise_size,
            l.name_ox,
            l.name_oy,
            l.model_ox,
            l.model_oy,
            l.gear_ox,
            l.gear_oy,
            l.cruise_ox,
            l.cruise_oy,
        )
    }
}

const CRUISE_ACTIONS: [&str; 3] = [
    "se-speedometer:tempomat",
    "se-speedometer:cruise-faster",
    "se-speedometer:cruise-slower",
];

/// PengVIn's hotkeys file, from this mod's data directory.
pub fn hotkeys_path(data: &Path) -> Option<std::path::PathBuf> {
    Some(data.parent()?.parent()?.join("hotkeys.toml"))
}

fn cruise_hotkey_section(line: &str) -> bool {
    let line = line.trim();
    let Some(inner) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
        return false;
    };
    let Some(rest) = inner.trim().strip_prefix("actions.") else {
        return false;
    };
    let key = rest.trim().trim_matches('"').trim_matches('\'');
    CRUISE_ACTIONS.contains(&key)
}

/// Drop only the three cruise action sections. Other mods keep their binds.
pub fn strip_cruise_hotkeys(text: &str) -> String {
    let mut out = String::new();
    let mut drop = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            drop = cruise_hotkey_section(trimmed);
        }
        if !drop {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Remove saved cruise binds so the next launch uses End, Page Up, and Page Down.
pub fn restore_cruise_hotkeys(data: &Path) -> std::io::Result<()> {
    let Some(path) = hotkeys_path(data) else {
        return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "hotkeys path"));
    };
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(why) => return Err(why),
    };
    let stripped = strip_cruise_hotkeys(&text);
    if stripped != text {
        fs::write(&path, stripped)?;
    }
    Ok(())
}

fn bit(on: bool) -> u8 {
    u8::from(on)
}

fn pengvin_config(data: &Path) -> Option<std::path::PathBuf> {
    Some(data.parent()?.parent()?.join("config").join("se-speedometer.toml"))
}

fn parse(text: &str) -> Settings {
    let mut s = Settings::defaults();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim();
        let value = value.trim();
        let num = value.parse::<i64>().ok();
        let flag = match value {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => None,
        };
        match key {
            "show" => s.show = flag.unwrap_or(s.show),
            "units" => s.kmh = num == Some(1) || value == "km/h",
            "corner" => s.corner = flag.unwrap_or(s.corner),
            "corner_speed" => s.corner_speed = flag.unwrap_or(s.corner_speed),
            "compass" => s.compass = num.unwrap_or(0).clamp(0, 2) as u32,
            "compass_position" => s.at_edge = num == Some(1),
            "car_name" => s.show_name = flag.unwrap_or(s.show_name),
            "car_model" => s.show_model = flag.unwrap_or(s.show_model),
            "gear" => s.show_gear = flag.unwrap_or(s.show_gear),
            "name_spot" => s.name_spot = spot(num),
            "model_spot" => s.model_spot = spot(num),
            "gear_spot" => s.gear_spot = spot(num),
            "cruise_spot" => s.cruise_spot = spot(num),
            "name_slot" => s.name_slot = slot(num, s.name_slot),
            "model_slot" => s.model_slot = slot(num, s.model_slot),
            "gear_slot" => s.gear_slot = slot(num, s.gear_slot),
            "cruise_slot" => s.cruise_slot = slot(num, s.cruise_slot),
            "speed_slot" => s.speed_slot = slot(num, s.speed_slot),
            "hud_panel" => s.hud_panel = flag.unwrap_or(s.hud_panel) || num == Some(1),
            "hud_ring" => s.hud_ring = flag.unwrap_or(s.hud_ring) || num == Some(1),
            "hud_wrap" => s.hud_wrap = flag.unwrap_or(s.hud_wrap) || num == Some(1),
            "tempomat" => s.tempomat = flag.unwrap_or(s.tempomat),
            "easy_cruise" => s.easy_cruise = flag.unwrap_or(s.easy_cruise),
            "cruise_step" => s.cruise_step = num.unwrap_or(1).clamp(1, 20) as u32,
            "settings_menu" => s.compatible = num == Some(1) || value.eq_ignore_ascii_case("compatible"),
            "digital_size" => s.layout.digital_size = num.unwrap_or(dial::DEFAULT_SIZE as i64).clamp(0, dial::SIZES.len() as i64 - 1) as u32,
            "name_size" => s.layout.name_size = size_of(num, dial::NAME_SIZE),
            "model_size" => s.layout.model_size = size_of(num, dial::MODEL_SIZE),
            "gear_size" => s.layout.gear_size = size_of(num, dial::GEAR_SIZE),
            "cruise_size" => s.layout.cruise_size = size_of(num, dial::CRUISE_SIZE),
            "name_ox" => s.layout.name_ox = off(num),
            "name_oy" => s.layout.name_oy = off(num),
            "model_ox" => s.layout.model_ox = off(num),
            "model_oy" => s.layout.model_oy = off(num),
            "gear_ox" => s.layout.gear_ox = off(num),
            "gear_oy" => s.layout.gear_oy = off(num),
            "cruise_ox" => s.layout.cruise_ox = off(num),
            "cruise_oy" => s.layout.cruise_oy = off(num),
            _ => {}
        }
    }
    s
}

fn spot(num: Option<i64>) -> u32 {
    num.unwrap_or(0).clamp(0, 8) as u32
}

fn slot(num: Option<i64>, fallback: u32) -> u32 {
    num.unwrap_or(fallback as i64).clamp(0, dial::SLOT_COUNT as i64 - 1) as u32
}

fn size_of(num: Option<i64>, default: f32) -> u32 {
    num.unwrap_or(default as i64).clamp(SIZE_MIN as i64, SIZE_MAX as i64) as u32
}

fn off(num: Option<i64>) -> i32 {
    num.unwrap_or(0).clamp(dial::OFFSET_MIN, dial::OFFSET_MAX) as i32
}

#[derive(Clone, Copy)]
enum Row {
    Units,
    Corner,
    CornerSpeed,
    Compass,
    CompassPosition,
    Name,
    NameSpot,
    Model,
    ModelSpot,
    Gear,
    GearSpot,
    CruiseSpot,
    SpeedSpot,
    Panel,
    Ring,
    Wrap,
    Show,
    MenuMode,
    Tempomat,
    EasyCruise,
    CruiseStep,
    CruiseDefaults,
    Fine,
    Back,
    DigitalSize,
    NameSize,
    NameOx,
    NameOy,
    ModelSize,
    ModelOx,
    ModelOy,
    GearSize,
    GearOx,
    GearOy,
    CruiseSize,
    CruiseOx,
    CruiseOy,
}

fn rows(settings: &Settings, fine: bool) -> Vec<Row> {
    if fine {
        let mut rows = vec![Row::Back];
        if settings.compass == 1 {
            rows.push(Row::DigitalSize);
        }
        if settings.show_name {
            rows.extend([Row::NameSize, Row::NameOx, Row::NameOy]);
        }
        if settings.show_model {
            rows.extend([Row::ModelSize, Row::ModelOx, Row::ModelOy]);
        }
        if settings.show_gear {
            rows.extend([Row::GearSize, Row::GearOx, Row::GearOy]);
        }
        if settings.tempomat {
            rows.extend([Row::CruiseSize, Row::CruiseOx, Row::CruiseOy]);
        }
        return rows;
    }
    let mut rows = vec![Row::Show, Row::MenuMode];
    if !settings.show {
        return rows;
    }
    rows.extend([Row::Units, Row::Corner]);
    if !settings.corner {
        rows.push(Row::CornerSpeed);
        if settings.corner_speed {
            rows.push(Row::SpeedSpot);
        }
    }
    rows.push(Row::Compass);
    if settings.compass != 0 {
        rows.push(Row::CompassPosition);
    }
    rows.push(Row::Name);
    if settings.show_name {
        rows.push(Row::NameSpot);
    }
    rows.push(Row::Model);
    if settings.show_model {
        rows.push(Row::ModelSpot);
    }
    rows.push(Row::Gear);
    if settings.show_gear {
        rows.push(Row::GearSpot);
    }
    if settings.tempomat {
        rows.push(Row::CruiseSpot);
    }
    rows.push(Row::Panel);
    if settings.corner && settings.hud_panel {
        rows.push(Row::Ring);
    }
    if settings.corner {
        rows.push(Row::Wrap);
    }
    rows.push(Row::Tempomat);
    if settings.tempomat {
        rows.push(Row::EasyCruise);
        rows.push(Row::CruiseStep);
        rows.push(Row::CruiseDefaults);
    }
    if rows_fine_ready(settings) {
        rows.push(Row::Fine);
    }
    rows
}

fn rows_fine_ready(settings: &Settings) -> bool {
    settings.compass == 1 || settings.show_name || settings.show_model || settings.show_gear || settings.tempomat
}

fn label(row: Row) -> &'static str {
    match row {
        Row::Show => "Show speedometer",
        Row::MenuMode => "Settings menu",
        Row::Units => "Units",
        Row::Corner => "Dial in the corner",
        Row::CornerSpeed => "Bottom-right speed",
        Row::Compass => "Speed at the compass",
        Row::CompassPosition => "Compass speed position",
        Row::Name => "Car name",
        Row::NameSpot => "Car name position",
        Row::Model => "Car model",
        Row::ModelSpot => "Car model position",
        Row::Gear => "Current gear",
        Row::GearSpot => "Gear position",
        Row::CruiseSpot => "Cruise control position",
        Row::SpeedSpot => "Speed position",
        Row::Panel => "Transparent background",
        Row::Ring => "Background around the speedometer",
        Row::Wrap => "Wrap around the speedometer",
        Row::Tempomat => "Cruise Control / Tempomat",
        Row::EasyCruise => "Easy cruise control",
        Row::CruiseStep => "Cruise speed step",
        Row::CruiseDefaults => "Cruise controls",
        Row::Fine => "Fine adjustments",
        Row::Back => "Back",
        Row::DigitalSize => "Digital number size",
        Row::NameSize => "Car name size",
        Row::NameOx => "Car name left / right",
        Row::NameOy => "Car name up / down",
        Row::ModelSize => "Car model size",
        Row::ModelOx => "Car model left / right",
        Row::ModelOy => "Car model up / down",
        Row::GearSize => "Gear size",
        Row::GearOx => "Gear left / right",
        Row::GearOy => "Gear up / down",
        Row::CruiseSize => "Cruise control size",
        Row::CruiseOx => "Cruise control left / right",
        Row::CruiseOy => "Cruise control up / down",
    }
}

fn value(settings: &Settings, row: Row) -> String {
    let on = |v: bool| if v { "On" } else { "Off" }.to_owned();
    let spot = |i: u32| {
        if settings.corner {
            dial::SPOTS.get(i as usize).copied().unwrap_or("Above").to_owned()
        } else {
            dial::SLOTS.get(i as usize).copied().unwrap_or("Spot 1").to_owned()
        }
    };
    match row {
        Row::Show => on(settings.show),
        Row::MenuMode => if settings.compatible { "Compatible" } else { "Dynamic" }.to_owned(),
        Row::Units => if settings.kmh { "km/h" } else { "mph" }.to_owned(),
        Row::Corner => on(settings.corner),
        Row::CornerSpeed => on(settings.corner_speed),
        Row::Compass => ["Off", "Digital", "Analog wheel"].get(settings.compass as usize).copied().unwrap_or("Off").to_owned(),
        Row::CompassPosition => if settings.at_edge { "Top edge" } else { "Under the compass" }.to_owned(),
        Row::Name => on(settings.show_name),
        Row::NameSpot => spot(if settings.corner { settings.name_spot } else { settings.name_slot }),
        Row::Model => on(settings.show_model),
        Row::ModelSpot => spot(if settings.corner { settings.model_spot } else { settings.model_slot }),
        Row::Gear => on(settings.show_gear),
        Row::GearSpot => spot(if settings.corner { settings.gear_spot } else { settings.gear_slot }),
        Row::CruiseSpot => spot(if settings.corner { settings.cruise_spot } else { settings.cruise_slot }),
        Row::SpeedSpot => spot(settings.speed_slot),
        Row::Panel => on(settings.hud_panel),
        Row::Ring => on(settings.hud_ring),
        Row::Wrap => on(settings.hud_wrap),
        Row::Tempomat => on(settings.tempomat),
        Row::EasyCruise => on(settings.easy_cruise),
        Row::CruiseStep => settings.cruise_step.to_string(),
        Row::CruiseDefaults => "Set to default".to_owned(),
        Row::Fine => "Open".to_owned(),
        Row::Back => String::new(),
        Row::DigitalSize => dial::SIZES.get(settings.layout.digital_size as usize).map(|(n, _)| (*n).to_owned()).unwrap_or_else(|| "12".into()),
        Row::NameSize => settings.layout.name_size.to_string(),
        Row::NameOx => settings.layout.name_ox.to_string(),
        Row::NameOy => settings.layout.name_oy.to_string(),
        Row::ModelSize => settings.layout.model_size.to_string(),
        Row::ModelOx => settings.layout.model_ox.to_string(),
        Row::ModelOy => settings.layout.model_oy.to_string(),
        Row::GearSize => settings.layout.gear_size.to_string(),
        Row::GearOx => settings.layout.gear_ox.to_string(),
        Row::GearOy => settings.layout.gear_oy.to_string(),
        Row::CruiseSize => settings.layout.cruise_size.to_string(),
        Row::CruiseOx => settings.layout.cruise_ox.to_string(),
        Row::CruiseOy => settings.layout.cruise_oy.to_string(),
    }
}

fn nudge(settings: &mut Settings, row: Row, dir: i32) {
    let flip = |v: &mut bool| *v = !*v;
    let cycle = |v: &mut u32, n: u32| *v = (*v as i32 + dir).rem_euclid(n as i32) as u32;
    match row {
        Row::Show => flip(&mut settings.show),
        Row::MenuMode => flip(&mut settings.compatible),
        Row::Units => settings.kmh = !settings.kmh,
        Row::Corner => flip(&mut settings.corner),
        Row::CornerSpeed => flip(&mut settings.corner_speed),
        Row::Compass => cycle(&mut settings.compass, 3),
        Row::CompassPosition => settings.at_edge = !settings.at_edge,
        Row::Name => flip(&mut settings.show_name),
        Row::NameSpot => {
            if settings.corner { cycle(&mut settings.name_spot, dial::SPOTS.len() as u32); }
            else { cycle(&mut settings.name_slot, dial::SLOT_COUNT); }
        }
        Row::Model => flip(&mut settings.show_model),
        Row::ModelSpot => {
            if settings.corner { cycle(&mut settings.model_spot, dial::SPOTS.len() as u32); }
            else { cycle(&mut settings.model_slot, dial::SLOT_COUNT); }
        }
        Row::Gear => flip(&mut settings.show_gear),
        Row::GearSpot => {
            if settings.corner { cycle(&mut settings.gear_spot, dial::SPOTS.len() as u32); }
            else { cycle(&mut settings.gear_slot, dial::SLOT_COUNT); }
        }
        Row::CruiseSpot => {
            if settings.corner { cycle(&mut settings.cruise_spot, dial::SPOTS.len() as u32); }
            else { cycle(&mut settings.cruise_slot, dial::SLOT_COUNT); }
        }
        Row::SpeedSpot => cycle(&mut settings.speed_slot, dial::SLOT_COUNT),
        Row::Panel => flip(&mut settings.hud_panel),
        Row::Ring => flip(&mut settings.hud_ring),
        Row::Wrap => flip(&mut settings.hud_wrap),
        Row::Tempomat => flip(&mut settings.tempomat),
        Row::EasyCruise => flip(&mut settings.easy_cruise),
        Row::CruiseStep => settings.cruise_step = (settings.cruise_step as i32 + dir).clamp(1, 20) as u32,
        Row::Fine | Row::Back | Row::CruiseDefaults => {}
        Row::DigitalSize => {
            let last = dial::SIZES.len() as i32 - 1;
            settings.layout.digital_size = (settings.layout.digital_size as i32 + dir).clamp(0, last) as u32;
        }
        Row::NameSize => settings.layout.name_size = (settings.layout.name_size as i32 + dir).clamp(SIZE_MIN, SIZE_MAX) as u32,
        Row::NameOx => settings.layout.name_ox = (settings.layout.name_ox + dir).clamp(dial::OFFSET_MIN as i32, dial::OFFSET_MAX as i32),
        Row::NameOy => settings.layout.name_oy = (settings.layout.name_oy + dir).clamp(dial::OFFSET_MIN as i32, dial::OFFSET_MAX as i32),
        Row::ModelSize => settings.layout.model_size = (settings.layout.model_size as i32 + dir).clamp(SIZE_MIN, SIZE_MAX) as u32,
        Row::ModelOx => settings.layout.model_ox = (settings.layout.model_ox + dir).clamp(dial::OFFSET_MIN as i32, dial::OFFSET_MAX as i32),
        Row::ModelOy => settings.layout.model_oy = (settings.layout.model_oy + dir).clamp(dial::OFFSET_MIN as i32, dial::OFFSET_MAX as i32),
        Row::GearSize => settings.layout.gear_size = (settings.layout.gear_size as i32 + dir).clamp(SIZE_MIN, SIZE_MAX) as u32,
        Row::GearOx => settings.layout.gear_ox = (settings.layout.gear_ox + dir).clamp(dial::OFFSET_MIN as i32, dial::OFFSET_MAX as i32),
        Row::GearOy => settings.layout.gear_oy = (settings.layout.gear_oy + dir).clamp(dial::OFFSET_MIN as i32, dial::OFFSET_MAX as i32),
        Row::CruiseSize => settings.layout.cruise_size = (settings.layout.cruise_size as i32 + dir).clamp(SIZE_MIN, SIZE_MAX) as u32,
        Row::CruiseOx => settings.layout.cruise_ox = (settings.layout.cruise_ox + dir).clamp(dial::OFFSET_MIN as i32, dial::OFFSET_MAX as i32),
        Row::CruiseOy => settings.layout.cruise_oy = (settings.layout.cruise_oy + dir).clamp(dial::OFFSET_MIN as i32, dial::OFFSET_MAX as i32),
    }
}

pub struct Page {
    pub open: bool,
    fine: bool,
    row: usize,
    pad_prev: u32,
    hold: (i32, Option<Instant>),
    restore_since: Option<Instant>,
    restore_done: bool,
}

pub enum Nav {
    Stay,
    Close,
    RestoreCruise,
    RestoreSettings,
}

impl Page {
    pub fn new() -> Self {
        Self { open: false, fine: false, row: 0, pad_prev: 0, hold: (0, None), restore_since: None, restore_done: false }
    }

    pub fn show(&mut self) {
        self.open = true;
        self.fine = false;
        self.row = 0;
        self.pad_prev = 0;
        self.hold = (0, None);
        self.restore_since = None;
        self.restore_done = false;
    }

    pub fn hide(&mut self) {
        self.open = false;
        self.fine = false;
        self.restore_since = None;
        self.restore_done = false;
    }

    fn clamp_row(&mut self, settings: &Settings) {
        let n = rows(settings, self.fine).len();
        if n == 0 {
            self.row = 0;
        } else if self.row >= n {
            self.row = n - 1;
        }
    }

    fn activate(&mut self, settings: &mut Settings) -> Nav {
        let list = rows(settings, self.fine);
        match list.get(self.row).copied() {
            Some(Row::Fine) => {
                self.fine = true;
                self.row = 0;
                Nav::Stay
            }
            Some(Row::Back) => {
                self.fine = false;
                self.row = 0;
                Nav::Stay
            }
            Some(Row::CruiseDefaults) => Nav::RestoreCruise,
            Some(row) if is_bool(row) => {
                nudge(settings, row, 1);
                self.clamp_row(settings);
                Nav::Stay
            }
            _ => Nav::Stay,
        }
    }

    /// Hold Y or Delete, the same prompt the settings page already shows.
    pub fn restore_hold(&mut self, held: bool) -> Nav {
        if !held {
            self.restore_since = None;
            self.restore_done = false;
            return Nav::Stay;
        }
        let start = *self.restore_since.get_or_insert_with(Instant::now);
        if !self.restore_done && start.elapsed() >= RESTORE_HOLD {
            self.restore_done = true;
            self.fine = false;
            self.row = 0;
            return Nav::RestoreSettings;
        }
        Nav::Stay
    }

    pub fn key(&mut self, vk: u8, settings: &mut Settings) -> Nav {
        self.clamp_row(settings);
        match vk {
            inp::VK_ESCAPE | inp::VK_BACK => {
                if self.fine {
                    self.fine = false;
                    self.row = 0;
                    Nav::Stay
                } else {
                    Nav::Close
                }
            }
            inp::VK_UP => {
                self.row = self.row.saturating_sub(1);
                Nav::Stay
            }
            inp::VK_DOWN => {
                let n = rows(settings, self.fine).len();
                if n > 0 {
                    self.row = (self.row + 1).min(n - 1);
                }
                Nav::Stay
            }
            inp::VK_LEFT | inp::VK_RIGHT => {
                let list = rows(settings, self.fine);
                if let Some(row) = list.get(self.row).copied() {
                    nudge(settings, row, if vk == inp::VK_LEFT { -1 } else { 1 });
                    self.clamp_row(settings);
                }
                Nav::Stay
            }
            inp::VK_RETURN | inp::VK_SPACE => self.activate(settings),
            _ => Nav::Stay,
        }
    }

    pub fn pad(&mut self, pads: &[Pad], settings: &mut Settings) -> Nav {
        let mut buttons = 0u32;
        let mut stick_x = 0.0f32;
        for pad in pads {
            buttons |= pad.buttons;
            if pad.left_x.abs() > stick_x.abs() {
                stick_x = pad.left_x;
            }
        }
        let pressed = buttons & !self.pad_prev;
        self.pad_prev = buttons;
        if pressed & inp::PAD_B != 0 {
            return self.key(inp::VK_ESCAPE, settings);
        }
        if pressed & inp::PAD_A != 0 {
            return self.activate(settings);
        }
        if pressed & inp::PAD_DPAD_UP != 0 {
            self.key(inp::VK_UP, settings);
        }
        if pressed & inp::PAD_DPAD_DOWN != 0 {
            self.key(inp::VK_DOWN, settings);
        }
        let dir = if buttons & inp::PAD_DPAD_LEFT != 0 || stick_x < -0.5 {
            -1
        } else if buttons & inp::PAD_DPAD_RIGHT != 0 || stick_x > 0.5 {
            1
        } else {
            0
        };
        let now = Instant::now();
        if dir == 0 {
            self.hold = (0, None);
        } else if dir != self.hold.0 {
            self.key(if dir < 0 { inp::VK_LEFT } else { inp::VK_RIGHT }, settings);
            self.hold = (dir, Some(now + Duration::from_millis(350)));
        } else if self.hold.1.is_some_and(|at| now >= at) {
            self.key(if dir < 0 { inp::VK_LEFT } else { inp::VK_RIGHT }, settings);
            self.hold.1 = Some(now + Duration::from_millis(70));
        }
        Nav::Stay
    }

    pub fn draw(&self, o: &Overlay, settings: &Settings) {
        if !self.open {
            return;
        }
        let s = o.height / 1080.0;
        let px = |h: f32| {
            let (_, mh) = o.measure("Ag", 1.0);
            if mh > 0.0 { h * s / mh } else { h * s }
        };
        let row_sz = px(22.0);
        let title_sz = px(26.0);
        let body_sz = px(18.0);
        let white = [0.90, 0.90, 0.90, 1.0];
        let dark = [0.10, 0.10, 0.10, 1.0];
        let list = rows(settings, self.fine);
        // Hide the PengVIn mod page under the tabs, and leave the header, the dial, and the bottom buttons.
        o.rect_gradient(8.0 * s, 168.0 * s, 1004.0 * s, 752.0 * s, &[
            [0.192, 0.012, 0.008, 1.0],
            [0.318, 0.071, 0.090, 1.0],
            [0.169, 0.000, 0.000, 1.0],
            [0.102, 0.000, 0.000, 1.0],
        ]);
        o.rect_gradient(1140.0 * s, 176.0 * s, 640.0 * s, 560.0 * s, &[
            [0.349, 0.082, 0.114, 1.0],
            [0.408, 0.106, 0.149, 1.0],
            [0.275, 0.051, 0.063, 1.0],
            [0.322, 0.071, 0.090, 1.0],
        ]);
        let title = if self.fine { "FINE ADJUSTMENTS" } else { "SE SPEEDOMETER" };
        o.text(37.0 * s, 194.0 * s, title, title_sz, white, 0);
        let row_h = 68.0 * s;
        let shown = 9usize;
        let mut top = 0usize;
        if self.row >= shown {
            top = self.row + 1 - shown;
        }
        if top + shown > list.len() {
            top = list.len().saturating_sub(shown);
        }
        let x = 32.0 * s;
        let w = 936.0 * s;
        for (i, row) in list.iter().enumerate().skip(top).take(shown) {
            let ry = 239.0 * s + (i - top) as f32 * row_h;
            let selected = i == self.row;
            if selected {
                o.rect_gradient(x, ry, w, row_h - 1.0 * s, &[
                    [0.976, 0.976, 0.976, 1.0],
                    [0.502, 0.337, 0.349, 1.0],
                    [0.502, 0.337, 0.349, 1.0],
                    [0.976, 0.976, 0.976, 1.0],
                ]);
            } else {
                o.rect(x, ry + row_h - 2.0 * s, w, 1.0 * s, [0.34, 0.16, 0.16, 0.85], 0.0);
            }
            let ink = if selected { dark } else { white };
            let (_, th) = o.measure(label(*row), row_sz);
            let ty = ry + (row_h - th) * 0.5 - 1.0 * s;
            o.text(51.0 * s, ty, label(*row), row_sz, ink, 0);
            let text = value(settings, *row);
            if is_bool(*row) {
                o.text(868.0 * s, ty, &text, row_sz, ink, 2);
                switch(o, 888.0 * s, ry + 21.0 * s, text == "On", s, selected);
            } else if !text.is_empty() {
                o.text(934.0 * s, ty, &format!("<   {text}   >"), row_sz, ink, 2);
            }
        }
        if list.len() > shown {
            let track_y = 239.0 * s;
            let track_h = shown as f32 * row_h;
            o.rect(978.0 * s, track_y, 6.0 * s, track_h, [0.28, 0.10, 0.11, 0.9], 3.0 * s);
            let thumb_h = (track_h * shown as f32 / list.len() as f32).max(28.0 * s);
            let span = (track_h - thumb_h).max(0.0);
            let thumb_y = track_y + span * top as f32 / (list.len() - shown) as f32;
            o.rect(978.0 * s, thumb_y, 6.0 * s, thumb_h, [0.72, 0.55, 0.55, 1.0], 3.0 * s);
        }
        if !list.is_empty() {
            o.text(37.0 * s, 868.0 * s, &format!("{} / {}", self.row + 1, list.len()), px(20.0), white, 0);
        }
        let current = list.get(self.row).copied();
        let heading = current.map(label).unwrap_or("SE Speedometer").to_uppercase();
        o.text(1182.0 * s, 194.0 * s, &heading, title_sz, white, 0);
        o.rect(1180.0 * s, 236.0 * s, 534.0 * s, 2.0 * s, [0.78, 0.22, 0.24, 0.95], 0.0);
        let help = current.map(|row| help(row, settings)).unwrap_or("Turn the speedometer on to see its settings.");
        for (i, line) in wrap_help(o, help, body_sz, 620.0 * s).into_iter().enumerate() {
            o.text(1182.0 * s, 258.0 * s + i as f32 * 28.0 * s, &line, body_sz, white, 0);
        }
    }
}

fn is_bool(row: Row) -> bool {
    matches!(
        row,
        Row::Show
            | Row::Corner
            | Row::CornerSpeed
            | Row::Name
            | Row::Model
            | Row::Gear
            | Row::Panel
            | Row::Ring
            | Row::Wrap
            | Row::Tempomat
            | Row::EasyCruise
    )
}

fn switch(o: &Overlay, x: f32, y: f32, on: bool, s: f32, selected: bool) {
    let w = 52.0 * s;
    let h = 26.0 * s;
    let track = if on {
        [0.86, 0.18, 0.16, 1.0]
    } else if selected {
        [0.45, 0.32, 0.32, 1.0]
    } else {
        [0.32, 0.18, 0.18, 1.0]
    };
    o.rect(x, y, w, h, track, h * 0.5);
    let knob = 9.0 * s;
    let cx = if on { x + w - 13.0 * s } else { x + 13.0 * s };
    o.circle(cx, y + h * 0.5, knob, [0.96, 0.96, 0.96, 1.0], 0.0);
}

fn help(row: Row, settings: &Settings) -> &'static str {
    match row {
        Row::Show => "Your speed while you drive. Enter or A turns this on or off.",
        Row::MenuMode => "Dynamic shows only the settings for the current setup, in this window. Compatible puts every setting on the PengVIn page. A change applies the next time the game starts.",
        Row::Units => "Miles or kilometres per hour.",
        Row::Corner => "The round dial at the bottom right. Enter or A turns this on or off.",
        Row::CornerSpeed => "The digital speed in the bottom-right when the round dial is off. Enter or A turns this on or off.",
        Row::Compass => "Your speed at the top of the screen too: as a number, or on a small wheel.",
        Row::CompassPosition => "Under the compass, or up at the edge of the screen if you play without the compass.",
        Row::Name => "The car's name, such as Bravado Banshee. Enter or A turns this on or off.",
        Row::NameSpot if !settings.corner => "Spot 1 is the top line. Spot 2 is below it, then 3, and so on. A spot with nothing in it leaves a gap.",
        Row::NameSpot => "Where the car name sits around the dial.",
        Row::Model => "The car's model, such as banshee. Enter or A turns this on or off.",
        Row::ModelSpot if !settings.corner => "Spot 1 is the top line. Spot 2 is below it, then 3, and so on. A spot with nothing in it leaves a gap.",
        Row::ModelSpot => "Where the car model sits around the dial.",
        Row::Gear => "The gear you are in: R, N, or 1 and up. Enter or A turns this on or off.",
        Row::GearSpot if !settings.corner => "Spot 1 is the top line. Spot 2 is below it, then 3, and so on. A spot with nothing in it leaves a gap.",
        Row::GearSpot => "Where the current gear sits around the dial.",
        Row::CruiseSpot if !settings.corner => "Spot 1 is the top line. Spot 2 is below it, then 3, and so on. A spot with nothing in it leaves a gap.",
        Row::CruiseSpot => "Where the cruise speed sits around the dial.",
        Row::SpeedSpot => "Spot 1 is the top line. Spot 2 is below it, then 3, and so on. A spot with nothing in it leaves a gap.",
        Row::Panel => "A see-through plate behind the lines. With the dial off, each line has its own plate. Enter or A turns this on or off.",
        Row::Ring => "With Transparent background on, one see-through ring around the speedometer. Enter or A turns this on or off.",
        Row::Wrap => "Curve the name, model, gear and cruise lines around the dial. Enter or A turns this on or off.",
        Row::Tempomat => "Holds the speed you set. Enter or A turns this on or off. While this setting is on and you are driving, one D-pad press blinks and a double press works cruise, including after the hold lets go. Easy cruise control swaps that.",
        Row::EasyCruise => "Enter or A turns this on or off. On: one D-pad press works cruise, and a double press blinks. Off: one press blinks, and a double press works cruise.",
        Row::CruiseStep => "How many mph or km/h each press raises or lowers the set speed.",
        Row::CruiseDefaults => "Puts the cruise controls back to the defaults. End sets, resumes, or turns cruise off. Page Up and Page Down change the set speed. The change applies the next time the game starts.",
        Row::Fine => "Size and offset for the lines that are on. Enter opens this page.",
        Row::Back => "Return to the speedometer settings.",
        Row::DigitalSize => "The size of the number at the compass.",
        Row::NameSize | Row::ModelSize | Row::GearSize | Row::CruiseSize => "Text size, from 10 to 32.",
        Row::NameOx | Row::ModelOx | Row::GearOx | Row::CruiseOx if settings.corner && settings.hud_wrap => "Left slides the line counter-clockwise around the dial. Right slides it clockwise.",
        Row::NameOy | Row::ModelOy | Row::GearOy | Row::CruiseOy if settings.corner && settings.hud_wrap => "Up moves the line away from the dial. Down moves it toward the dial.",
        Row::NameOx | Row::ModelOx | Row::GearOx | Row::CruiseOx => "Moves the line left or right.",
        Row::NameOy | Row::ModelOy | Row::GearOy | Row::CruiseOy => "Moves the line up or down.",
    }
}

fn wrap_help(o: &Overlay, text: &str, size: f32, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let next = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if o.measure(&next, size).0 <= width || line.is_empty() {
            line = next;
        } else {
            lines.push(line);
            line = word.to_owned();
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dial_off_menu_hides_wrap_ring_and_positions() {
        let mut settings = Settings::defaults();
        settings.corner = false;
        settings.show_name = true;
        settings.hud_panel = true;
        settings.hud_ring = true;
        settings.hud_wrap = true;
        let labels: Vec<_> = rows(&settings, false).into_iter().map(label).collect();
        assert!(labels.contains(&"Show speedometer"));
        assert!(labels.contains(&"Settings menu"));
        assert!(labels.contains(&"Bottom-right speed"));
        assert!(labels.contains(&"Car name position"));
        assert!(labels.contains(&"Fine adjustments"));
        assert!(!labels.contains(&"Cruise controls"));
        assert!(!labels.contains(&"Easy cruise control"));
        assert!(!labels.iter().any(|l| l.contains("Wrap") || l.contains("around the speedometer")));
        assert_eq!(value(&settings, Row::NameSpot), "Spot 1");
    }

    #[test]
    fn dial_on_menu_keeps_positions_and_wrap() {
        let mut settings = Settings::defaults();
        settings.show_name = true;
        settings.tempomat = true;
        let labels: Vec<_> = rows(&settings, false).into_iter().map(label).collect();
        assert!(labels.contains(&"Car name position"));
        assert_eq!(value(&settings, Row::NameSpot), "Above");
        assert!(labels.contains(&"Wrap around the speedometer"));
        assert!(labels.contains(&"Cruise controls"));
        assert!(labels.contains(&"Easy cruise control"));
        assert!(!labels.contains(&"Bottom-right speed"));
    }

    #[test]
    fn cruise_restore_drops_only_the_three_cruise_binds() {
        let text = "[actions.\"variable-weather:storm_now\"]\nkey = \"none\"\n\n[actions.\"se-speedometer:tempomat\"]\nkey = \"End\"\npad = \"RS\"\n\n[actions.\"se-speedometer:cruise-faster\"]\nkey = \"PageUp\"\npad = \"RS+DPadUp\"\n\n[actions.\"se-speedometer:toggle-speedometer\"]\nkey = \"F8\"\n\n[actions.\"se-speedometer:cruise-slower\"]\nkey = \"PageDown\"\npad = \"RS+DPadDown\"\n";
        let stripped = strip_cruise_hotkeys(text);
        assert!(stripped.contains("variable-weather:storm_now"));
        assert!(stripped.contains("se-speedometer:toggle-speedometer"));
        assert!(!stripped.contains("se-speedometer:tempomat"));
        assert!(!stripped.contains("se-speedometer:cruise-faster"));
        assert!(!stripped.contains("se-speedometer:cruise-slower"));
        assert!(!stripped.contains("RS+DPadUp"));
    }

    #[test]
    fn imported_offsets_survive_and_stay_in_range() {
        let settings = parse("name_ox = -45\nname_oy = -13\nname_size = 99\ndigital_size = 40\ncruise_oy = -200\ncorner = false\nsettings_menu = 1\n");
        assert_eq!(settings.layout.name_ox, -45);
        assert_eq!(settings.layout.name_oy, -13);
        assert_eq!(settings.layout.name_size, 32);
        assert!(!settings.corner);
        assert!(settings.compatible);
        assert_eq!(settings.layout.cruise_oy, dial::OFFSET_MIN as i32);
        assert_eq!(settings.name_slot, 0);
        assert_eq!(settings.gear_slot, 2);
        assert_eq!(settings.speed_slot, 4);
        assert!(!settings.easy_cruise);
        let easy = parse("easy_cruise = 1\n");
        assert!(easy.easy_cruise);
        let slotted = parse("name_slot = 3\ngear_slot = 9\nspeed_slot = -2\n");
        assert_eq!(slotted.name_slot, 3);
        assert_eq!(slotted.gear_slot, 7);
        assert_eq!(slotted.speed_slot, 0);
    }

    #[test]
    fn fine_adjustments_open_and_close() {
        let mut settings = Settings::defaults();
        settings.show_name = true;
        let mut page = Page::new();
        page.show();
        let list = rows(&settings, false);
        page.row = list.iter().position(|r| matches!(r, Row::Fine)).unwrap();
        assert!(matches!(page.key(inp::VK_RETURN, &mut settings), Nav::Stay));
        assert!(page.fine);
        assert!(matches!(page.key(inp::VK_ESCAPE, &mut settings), Nav::Stay));
        assert!(!page.fine);
        assert!(matches!(page.key(inp::VK_ESCAPE, &mut settings), Nav::Close));
    }

    #[test]
    fn enter_toggles_an_on_off_setting() {
        let mut settings = Settings::defaults();
        assert!(!settings.show_name);
        let mut page = Page::new();
        page.show();
        let list = rows(&settings, false);
        page.row = list.iter().position(|r| matches!(r, Row::Name)).unwrap();
        assert!(matches!(page.key(inp::VK_RETURN, &mut settings), Nav::Stay));
        assert!(settings.show_name);
        assert!(matches!(page.key(inp::VK_SPACE, &mut settings), Nav::Stay));
        assert!(!settings.show_name);
        settings.show_name = true;
        let list = rows(&settings, false);
        page.row = list.iter().position(|r| matches!(r, Row::NameSpot)).unwrap();
        let before = settings.name_spot;
        assert!(matches!(page.key(inp::VK_RETURN, &mut settings), Nav::Stay));
        assert_eq!(settings.name_spot, before);
        assert!(matches!(page.key(inp::VK_RIGHT, &mut settings), Nav::Stay));
        assert_ne!(settings.name_spot, before);
    }

    #[test]
    fn restore_all_waits_for_the_hold() {
        let mut page = Page::new();
        page.show();
        page.fine = true;
        page.row = 2;
        assert!(matches!(page.restore_hold(true), Nav::Stay));
        assert!(matches!(page.restore_hold(false), Nav::Stay));
        page.restore_since = Some(Instant::now() - RESTORE_HOLD);
        assert!(matches!(page.restore_hold(true), Nav::RestoreSettings));
        assert!(!page.fine);
        assert_eq!(page.row, 0);
        assert!(matches!(page.restore_hold(true), Nav::Stay));
    }
}
