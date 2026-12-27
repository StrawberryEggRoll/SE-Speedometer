//! Tempomat: holds a set speed by easing the throttle up and the brake down.
//!
//! The pedal values move a little each frame, so the car speeds up and slows down
//! gradually instead of jumping to the set speed. The title still does the driving.
//! SET_CONTROL_VALUE_NEXT_FRAME is sent too, but on this PengVIn build the car
//! follows the held accelerate key and the pad trigger, so those are driven as well.

use std::time::{Duration, Instant};

use pengvin_mod::Host;

const GET_CONTROL_UNBOUND_NORMAL: u64 = 0x13AD_F63A_A47B_2F63;
const SET_CONTROL_VALUE_NEXT_FRAME: u64 = 0x045C_4FA1_175D_A798;
const GET_ENTITY_MODEL: u64 = 0x6DEF_2C9A_2589_560C;
const IS_THIS_MODEL_A_CAR: u64 = 0x5385_2E42_645E_00E9;
const IS_THIS_MODEL_A_BIKE: u64 = 0xDEDA_3388_8CCE_42E0;
const IS_THIS_MODEL_A_BICYCLE: u64 = 0xD7CA_5AE9_D45F_5198;
const GET_DRIVER_SEAT_INDEX: u64 = 0x6CAB_0930_19D8_AB2F;
const GET_PED_IN_VEHICLE_SEAT: u64 = 0x8F49_AC99_44BF_22DD;

/// joaat of the title's vehicle control names.
/// Cars read the CAR_ accelerate and brake actions; bikes still use the generic ones.
const INPUT_VEH_ACCELERATE: u64 = 0x5B9F_D4E2;
const INPUT_VEH_BRAKE: u64 = 0x6E1F_639B;
const INPUT_VEH_HANDBRAKE: u64 = 0x65D2_4C98;
const INPUT_VEH_CAR_ACCELERATE: u64 = 0xB9F5_44B0;
const INPUT_VEH_CAR_BRAKE: u64 = 0xD188_7B3F;

/// Lowest speed the tempomat will take, in m/s. About 13 mph.
pub const MIN_MS: f32 = 6.0;
/// Highest set speed, in m/s. The mph dial ends at 160.
pub const MAX_MS: f32 = 160.0 / 2.236_936;
const DEAD_MS: f32 = 0.35;
const COAST_MS: f32 = 1.2;
const THROTTLE_RATE: f32 = 0.55;
const BRAKE_RATE: f32 = 0.40;
const MAX_BRAKE: f32 = 0.38;
const BRAKE_CANCEL: f32 = 0.18;
/// Extra throttle added each second for every m/s the car stays under the set speed.
const TRIM_GAIN: f32 = 0.22;
const TRIM_MAX: f32 = 0.92;
const HOLD_MIN: f32 = 0.10;
/// A drop this large in a short window is a crash, not ordinary slowing.
const IMPACT_DROP_MS: f32 = 5.0;
const IMPACT_WINDOW: f32 = 0.22;
/// One tick this sharp is already a crash, even before the window fills.
const IMPACT_TICK_MS: f32 = 3.5;
/// Speed this low, while the tempomat is still asking for throttle, means the car is stuck.
const STUCK_MS: f32 = 1.8;
const STUCK_SECS: f32 = 0.55;
const STUCK_THROTTLE: f32 = 0.35;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pedals {
    pub throttle: f32,
    pub brake: f32,
    /// Throttle kept while the car stays under the set speed. A partial pedal alone
    /// settles a few mph short, so this keeps rising until the set speed is back.
    pub trim: f32,
}

/// Recent speed, so a crash or a stuck car can let the tempomat go.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Watch {
    pub last_ms: f32,
    pub window_ms: f32,
    pub window_age: f32,
    pub stuck_for: f32,
}

impl Watch {
    pub fn start(speed: f32) -> Self {
        Self { last_ms: speed, window_ms: speed, window_age: 0.0, stuck_for: 0.0 }
    }
}

/// Leaving the car, or switching the cruise setting off, forgets the saved speed.
/// A brake, the hotkey, reverse, a crash, or getting stuck only lets go of the hold.
pub fn forgets_saved_speed(why: &str) -> bool {
    matches!(why, "on foot" | "left the car" | "no vehicle" | "no player" | "demo" | "turned off")
}

/// D-pad left and right follow the Cruise Control setting while the player is driving.
/// A held cruise speed is separate: the split stays on after the hold lets go.
pub fn pad_split_active(setting_on: bool, driving: bool) -> bool {
    setting_on && driving
}

/// What a D-pad press does while the cruise setting is on and the player is driving.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadCruise {
    None,
    /// Left, while cruise is off: hold the current speed.
    SetCurrent,
    /// Right, while cruise is off: take the saved speed again.
    Resume,
    Slower,
    Faster,
}

/// A hold this long is left for the game, so the radio wheel or character wheel can open.
pub const PAD_HOLD: Duration = Duration::from_millis(120);
/// A second press inside this window is a double press.
pub const PAD_DOUBLE: Duration = Duration::from_millis(320);
/// How long a blinker press is shown to the game.
pub const PAD_BLINK: Duration = Duration::from_millis(90);

/// One side of the D-pad, while cruise control is choosing between cruise and the blinker.
#[derive(Clone, Copy, Debug, Default)]
pub struct SideTap {
    pub down_at: Option<Instant>,
    pub held: bool,
    pub pending_at: Option<Instant>,
    pub second: bool,
    pub blink_until: Option<Instant>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideAct {
    None,
    Cruise,
}

/// Hide one D-pad side until a single press or a double press is known.
/// Easy cruise control: one press works cruise, a double press blinks.
/// Otherwise one press blinks and a double press works cruise.
/// A hold is passed through. The returned buttons are what the game should see.
pub fn pad_side(buttons: u32, prev: u32, bit: u32, now: Instant, tap: &mut SideTap, easy: bool) -> (u32, SideAct) {
    let down = buttons & bit != 0;
    let was = prev & bit != 0;
    let mut act = SideAct::None;
    let mut out = buttons & !bit;

    if let Some(start) = tap.pending_at
        && now.saturating_duration_since(start) >= PAD_DOUBLE
    {
        tap.pending_at = None;
        if easy {
            act = SideAct::Cruise;
        } else {
            tap.blink_until = Some(now + PAD_BLINK);
        }
    }

    if down {
        if !was {
            tap.second = tap.pending_at.is_some_and(|start| now.saturating_duration_since(start) < PAD_DOUBLE);
            if tap.second {
                tap.pending_at = None;
            }
            tap.down_at = Some(now);
            tap.held = false;
        }
        if tap.down_at.is_some_and(|start| now.saturating_duration_since(start) >= PAD_HOLD) {
            tap.held = true;
            tap.second = false;
            tap.pending_at = None;
            out |= bit;
        }
    } else if was {
        if !tap.held {
            if tap.second {
                tap.second = false;
                if easy {
                    tap.blink_until = Some(now + PAD_BLINK);
                } else {
                    act = SideAct::Cruise;
                }
            } else if tap.down_at.is_some() {
                tap.pending_at = Some(now);
            }
        }
        tap.down_at = None;
        tap.held = false;
    }

    if tap.blink_until.is_some_and(|until| now < until) {
        out |= bit;
    } else {
        tap.blink_until = None;
    }
    (out, act)
}

/// One D-pad press. Left and right are kept from the game so they do not blink.
/// `holding` is whether cruise is holding a speed right now.
pub fn pad_cruise_step(prev: u32, buttons: u32, holding: bool, left: u32, right: u32) -> (PadCruise, u32) {
    let pressed = buttons & !prev;
    let action = if pressed & left != 0 && pressed & right == 0 {
        if holding { PadCruise::Slower } else { PadCruise::SetCurrent }
    } else if pressed & right != 0 && pressed & left == 0 {
        if holding { PadCruise::Faster } else { PadCruise::Resume }
    } else {
        PadCruise::None
    };
    (action, buttons & !(left | right))
}

/// How far one faster or slower press moves the set speed, in m/s.
pub fn step_ms(units: u32, kmh: bool) -> f32 {
    let units = units.clamp(1, 20) as f32;
    if kmh { units / 3.6 } else { units / 2.236_936 }
}

/// Speed to hold when the player asks for the current speed. A saved speed is left unused.
pub fn set_target(current_ms: f32) -> Option<f32> {
    let current_ms = if current_ms.is_finite() { current_ms } else { 0.0 };
    (current_ms >= MIN_MS).then_some(current_ms.min(MAX_MS))
}

/// Speed to hold when cruise is switched back on. A saved speed wins over the current speed.
/// `None` means the car is still too slow to take cruise.
pub fn engage_target(saved_ms: f32, current_ms: f32) -> Option<f32> {
    let current_ms = if current_ms.is_finite() { current_ms } else { 0.0 };
    if current_ms < MIN_MS {
        return None;
    }
    if saved_ms.is_finite() && saved_ms >= MIN_MS {
        Some(saved_ms.clamp(MIN_MS, MAX_MS))
    } else {
        Some(current_ms.min(MAX_MS))
    }
}

/// Why the tempomat should let go after this tick, if it should.
pub fn watch_step(watch: &mut Watch, speed: f32, target: f32, throttle: f32, dt: f32) -> Option<&'static str> {
    let dt = if dt.is_finite() { dt.clamp(0.0, 0.1) } else { 0.0 };
    let speed = if speed.is_finite() { speed.max(0.0) } else { 0.0 };
    let tick_drop = watch.last_ms - speed;
    watch.window_age += dt;
    let window_drop = watch.window_ms - speed;
    if tick_drop >= IMPACT_TICK_MS || (watch.window_age >= IMPACT_WINDOW && window_drop >= IMPACT_DROP_MS) {
        watch.last_ms = speed;
        return Some("impact");
    }
    if watch.window_age >= IMPACT_WINDOW {
        watch.window_ms = speed;
        watch.window_age = 0.0;
    }
    if speed < STUCK_MS && target >= MIN_MS && throttle >= STUCK_THROTTLE {
        watch.stuck_for += dt;
        if watch.stuck_for >= STUCK_SECS {
            watch.last_ms = speed;
            return Some("stuck");
        }
    } else {
        watch.stuck_for = 0.0;
    }
    watch.last_ms = speed;
    None
}

/// Next pedal values that move `speed` toward `target` without jumping.
pub fn approach(speed: f32, target: f32, dt: f32, prev: Pedals) -> Pedals {
    let dt = if dt.is_finite() { dt.clamp(0.0, 0.1) } else { 0.0 };
    let err = target - speed;
    let mut trim = if prev.trim.is_finite() { prev.trim.clamp(0.0, TRIM_MAX) } else { 0.0 };
    let (want_t, want_b) = if err > DEAD_MS {
        trim = (trim + err * TRIM_GAIN * dt).clamp(0.0, TRIM_MAX);
        let push = (err / 8.0).clamp(0.0, 0.28);
        ((trim + push).clamp(HOLD_MIN, 1.0), 0.0)
    } else if err < -DEAD_MS {
        let over = -err;
        trim = (trim - over * TRIM_GAIN * dt).clamp(0.0, TRIM_MAX);
        if over < COAST_MS {
            (0.0, 0.0)
        } else {
            (0.0, ((over - COAST_MS) / 8.0).clamp(0.06, MAX_BRAKE))
        }
    } else {
        (trim.max(HOLD_MIN), 0.0)
    };
    Pedals {
        throttle: ramp(prev.throttle, want_t, THROTTLE_RATE * dt),
        brake: ramp(prev.brake, want_b, BRAKE_RATE * dt),
        trim,
    }
}

fn ramp(cur: f32, want: f32, max_delta: f32) -> f32 {
    let next = cur + (want - cur).clamp(-max_delta, max_delta);
    if next.is_finite() { next.clamp(0.0, 1.0) } else { 0.0 }
}

/// Keyboard accelerate is on or off, so a partial pedal is held for that share of a short cycle.
pub fn pwm_on(level: f32, phase: &mut f32, dt: f32) -> bool {
    let level = if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 };
    if level <= 0.04 {
        *phase = 0.0;
        return false;
    }
    if level >= 0.97 {
        return true;
    }
    let dt = if dt.is_finite() { dt.clamp(0.0, 0.1) } else { 0.0 };
    *phase += dt / 0.12;
    if *phase >= 1.0 {
        *phase -= phase.floor();
    }
    *phase < level
}

fn call1(host: Host, hash: u64, args: &[u64]) -> Option<u64> {
    unsafe { host.natives().call::<1>(hash, args) }.map(|r| r[0])
}

fn call2(host: Host, hash: u64, args: &[u64]) -> Option<[u64; 2]> {
    unsafe { host.natives().call::<2>(hash, args) }
}

fn flag(host: Host, hash: u64, args: &[u64]) -> bool {
    call1(host, hash, args).is_some_and(|r| r & 0xff != 0)
}

fn control(host: Host, action: u64) -> f32 {
    call1(host, GET_CONTROL_UNBOUND_NORMAL, &[0, action])
        .map(|r| f32::from_bits(r as u32))
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
        .clamp(0.0, 1.0)
}

fn set_control(host: Host, action: u64, value: f32) {
    let args = [0, action, u64::from(value.clamp(0.0, 1.0).to_bits())];
    let _ = unsafe { host.natives().call::<1>(SET_CONTROL_VALUE_NEXT_FRAME, &args) };
}

fn set_throttle(host: Host, value: f32) {
    set_control(host, INPUT_VEH_CAR_ACCELERATE, value);
    set_control(host, INPUT_VEH_ACCELERATE, value);
}

fn set_brake(host: Host, value: f32) {
    set_control(host, INPUT_VEH_CAR_BRAKE, value);
    set_control(host, INPUT_VEH_BRAKE, value);
}

/// The player's own brake, handbrake, throttle.
pub fn player_pedals(host: Host) -> Pedals {
    let throttle = control(host, INPUT_VEH_CAR_ACCELERATE).max(control(host, INPUT_VEH_ACCELERATE));
    let brake = control(host, INPUT_VEH_CAR_BRAKE)
        .max(control(host, INPUT_VEH_BRAKE))
        .max(control(host, INPUT_VEH_HANDBRAKE));
    Pedals { throttle, brake, trim: 0.0 }
}

/// Cars and motorcycles can hold cruise. Bicycles cannot.
pub fn cruise_model(model: u64, is_car: bool, is_bike: bool, is_bicycle: bool) -> bool {
    if is_bicycle {
        return false;
    }
    if crate::vehicles::vehicle_by_key(model)
        .is_some_and(|v| v.category == crate::vehicles::VehicleCategory::Bicycles)
    {
        return false;
    }
    is_car || is_bike
}

/// True when this ped is driving a car or a motorcycle.
pub fn driving(host: Host, ped: [u64; 2], veh: [u64; 2]) -> bool {
    let Some(model) = call1(host, GET_ENTITY_MODEL, &veh) else { return false };
    let is_car = flag(host, IS_THIS_MODEL_A_CAR, &[model]);
    let is_bike = flag(host, IS_THIS_MODEL_A_BIKE, &[model]);
    let is_bicycle = flag(host, IS_THIS_MODEL_A_BICYCLE, &[model]);
    if !cruise_model(model, is_car, is_bike, is_bicycle) {
        return false;
    }
    let Some(seat) = call1(host, GET_DRIVER_SEAT_INDEX, &veh) else { return false };
    let Some(driver) = call2(host, GET_PED_IN_VEHICLE_SEAT, &[veh[0], veh[1], seat]) else { return false };
    driver == ped
}

/// Hold the set speed for this frame. Player throttle still wins when it is higher.
pub fn hold(host: Host, pedals: Pedals, player: Pedals) {
    if player.throttle <= pedals.throttle + 0.04 {
        set_throttle(host, pedals.throttle);
    }
    if pedals.brake > 0.02 && player.brake < BRAKE_CANCEL {
        set_brake(host, pedals.brake);
    }
}

pub fn natives_ready(host: Host) -> bool {
    let n = host.natives();
    n.exists(GET_CONTROL_UNBOUND_NORMAL) && n.exists(SET_CONTROL_VALUE_NEXT_FRAME) && n.exists(GET_DRIVER_SEAT_INDEX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn run(speed: f32, target: f32, frames: usize, mut pedals: Pedals) -> Pedals {
        for _ in 0..frames {
            pedals = approach(speed, target, 1.0 / 60.0, pedals);
        }
        pedals
    }

    #[test]
    fn throttle_rises_gradually_when_the_car_is_slow() {
        let first = approach(20.0, 30.0, 1.0 / 60.0, Pedals::default());
        assert!(first.throttle > 0.0 && first.throttle < 0.02, "{first:?}");
        assert_eq!(first.brake, 0.0);
        let later = run(20.0, 30.0, 60, Pedals::default());
        assert!(later.throttle > first.throttle && later.throttle <= 0.56, "{later:?}");
        assert_eq!(later.brake, 0.0);
    }

    #[test]
    fn brake_rises_gradually_when_the_car_is_fast() {
        let coast = run(31.0, 30.0, 30, Pedals { throttle: 0.4, brake: 0.0, trim: 0.4 });
        assert!(coast.throttle < 0.4, "{coast:?}");
        assert_eq!(coast.brake, 0.0);
        let first = approach(36.0, 30.0, 1.0 / 60.0, Pedals::default());
        assert!(first.brake > 0.0 && first.brake < 0.02, "{first:?}");
        assert_eq!(first.throttle, 0.0);
        let later = run(36.0, 30.0, 90, Pedals::default());
        assert!(later.brake > first.brake && later.brake <= MAX_BRAKE, "{later:?}");
        assert_eq!(later.throttle, 0.0);
    }

    #[test]
    fn a_single_frame_never_jumps_the_pedals() {
        let up = approach(10.0, 40.0, 1.0 / 60.0, Pedals::default());
        let down = approach(40.0, 10.0, 1.0 / 60.0, Pedals { throttle: 0.8, brake: 0.0, trim: 0.8 });
        assert!(up.throttle <= THROTTLE_RATE / 60.0 + 1e-6);
        assert!(down.throttle >= 0.8 - THROTTLE_RATE / 60.0 - 1e-6);
        assert!(down.brake <= BRAKE_RATE / 60.0 + 1e-6);
    }

    #[test]
    fn a_crash_drop_lets_the_tempomat_go() {
        let mut watch = Watch::start(22.0);
        assert_eq!(watch_step(&mut watch, 21.6, 22.0, 0.2, 1.0 / 60.0), None);
        assert_eq!(watch_step(&mut watch, 16.0, 22.0, 0.4, 1.0 / 60.0), Some("impact"));
    }

    #[test]
    fn ordinary_slowing_does_not_look_like_a_crash() {
        let mut watch = Watch::start(22.0);
        let mut speed = 22.0;
        for _ in 0..30 {
            speed -= 0.08;
            assert_eq!(watch_step(&mut watch, speed, 22.0, 0.0, 1.0 / 60.0), None, "{speed}");
        }
    }

    #[test]
    fn a_partial_pedal_holds_the_key_for_part_of_the_cycle() {
        let mut phase = 0.0;
        let mut on = 0;
        for _ in 0..120 {
            if pwm_on(0.5, &mut phase, 1.0 / 60.0) {
                on += 1;
            }
        }
        assert!(on > 40 && on < 80, "{on}");
        assert!(!pwm_on(0.0, &mut phase, 1.0 / 60.0));
        assert!(pwm_on(1.0, &mut phase, 1.0 / 60.0));
    }

    #[test]
    fn staying_under_the_set_speed_keeps_adding_throttle() {
        // 72 mph held against a 74 mph set speed. The old push alone stayed near 0.26.
        let held = run(31.9, 33.2, 180, Pedals::default());
        assert!(held.throttle > 0.55, "{held:?}");
        assert!(held.trim > 0.40, "{held:?}");
        assert_eq!(held.brake, 0.0);
    }

    #[test]
    fn a_brake_keeps_the_saved_speed_and_leaving_the_car_wipes_it() {
        assert!(!forgets_saved_speed("brake"));
        assert!(!forgets_saved_speed("hotkey"));
        assert!(!forgets_saved_speed("reverse"));
        assert!(!forgets_saved_speed("impact"));
        assert!(!forgets_saved_speed("stuck"));
        assert!(!forgets_saved_speed("pause menu"));
        assert!(forgets_saved_speed("on foot"));
        assert!(forgets_saved_speed("left the car"));
        assert!(forgets_saved_speed("turned off"));
    }

    #[test]
    fn switching_cruise_back_on_resumes_the_saved_speed() {
        assert_eq!(engage_target(0.0, 18.0), Some(18.0));
        assert_eq!(engage_target(24.0, 12.0), Some(24.0));
        assert_eq!(engage_target(24.0, 4.0), None);
        assert_eq!(engage_target(0.0, 4.0), None);
        assert_eq!(set_target(18.0), Some(18.0));
        assert_eq!(set_target(4.0), None);
    }

    #[test]
    fn cruise_step_is_in_the_current_units() {
        assert!((step_ms(1, false) * 2.236_936 - 1.0).abs() < 0.001);
        assert!((step_ms(5, false) * 2.236_936 - 5.0).abs() < 0.001);
        assert!((step_ms(2, true) * 3.6 - 2.0).abs() < 0.001);
        assert!((step_ms(0, false) * 2.236_936 - 1.0).abs() < 0.001);
        assert!((step_ms(40, true) * 3.6 - 20.0).abs() < 0.001);
    }

    #[test]
    fn cruise_stays_off_on_bicycles() {
        let bmx = 0x70D5_4E4D_4361_6BCB;
        let scorcher = 0xB8A9_409B_D69C_586C;
        let sanchez = 0x10D3_23D5_55AC_74DB;
        let banshee = 0x4892_BE1F_9E76_DE37;
        assert!(!cruise_model(bmx, false, true, true));
        assert!(!cruise_model(bmx, false, true, false));
        assert!(!cruise_model(scorcher, false, true, false));
        assert!(cruise_model(sanchez, false, true, false));
        assert!(cruise_model(banshee, true, false, false));
        assert!(!cruise_model(0, false, false, false));
    }

    #[test]
    fn dpad_split_follows_the_setting_even_when_cruise_is_not_holding() {
        assert!(pad_split_active(true, true));
        assert!(!pad_split_active(true, false));
        assert!(!pad_split_active(false, true));
        assert!(!pad_split_active(false, false));
    }

    #[test]
    fn dpad_sets_resumes_and_adjusts_cruise_instead_of_blinking() {
        let left = 1 << 8;
        let right = 1 << 9;
        assert_eq!(pad_cruise_step(0, left, false, left, right), (PadCruise::SetCurrent, 0));
        assert_eq!(pad_cruise_step(0, right, false, left, right), (PadCruise::Resume, 0));
        assert_eq!(pad_cruise_step(0, left, true, left, right), (PadCruise::Slower, 0));
        assert_eq!(pad_cruise_step(0, right, true, left, right), (PadCruise::Faster, 0));
        assert_eq!(pad_cruise_step(left, left, true, left, right), (PadCruise::None, 0));
        assert_eq!(pad_cruise_step(0, left | right, false, left, right), (PadCruise::None, 0));
    }

    fn tap(buttons: u32, prev: u32, bit: u32, now: Instant, side: &mut SideTap, easy: bool) -> (u32, SideAct) {
        pad_side(buttons, prev, bit, now, side, easy)
    }

    #[test]
    fn easy_cruise_uses_one_press_and_a_double_press_blinks() {
        let bit = 1 << 8;
        let t0 = Instant::now();
        let mut side = SideTap::default();
        let (seen, act) = tap(bit, 0, bit, t0, &mut side, true);
        assert_eq!((seen & bit, act), (0, SideAct::None));
        let (seen, act) = tap(0, bit, bit, t0 + Duration::from_millis(40), &mut side, true);
        assert_eq!((seen & bit, act), (0, SideAct::None));
        let (seen, act) = tap(0, 0, bit, t0 + Duration::from_millis(40) + PAD_DOUBLE, &mut side, true);
        assert_eq!((seen & bit, act), (0, SideAct::Cruise));

        let mut side = SideTap::default();
        tap(bit, 0, bit, t0, &mut side, true);
        tap(0, bit, bit, t0 + Duration::from_millis(40), &mut side, true);
        let (seen, act) = tap(bit, 0, bit, t0 + Duration::from_millis(120), &mut side, true);
        assert_eq!((seen & bit, act), (0, SideAct::None));
        let (seen, act) = tap(0, bit, bit, t0 + Duration::from_millis(160), &mut side, true);
        assert_eq!(act, SideAct::None);
        assert_ne!(seen & bit, 0);
        let (seen, act) = tap(0, 0, bit, t0 + Duration::from_millis(160) + PAD_BLINK, &mut side, true);
        assert_eq!((seen & bit, act), (0, SideAct::None));
    }

    #[test]
    fn without_easy_cruise_one_press_blinks_and_a_double_press_works_cruise() {
        let bit = 1 << 9;
        let t0 = Instant::now();
        let mut side = SideTap::default();
        tap(bit, 0, bit, t0, &mut side, false);
        tap(0, bit, bit, t0 + Duration::from_millis(40), &mut side, false);
        let (seen, act) = tap(0, 0, bit, t0 + Duration::from_millis(40) + PAD_DOUBLE, &mut side, false);
        assert_eq!(act, SideAct::None);
        assert_ne!(seen & bit, 0);

        let mut side = SideTap::default();
        tap(bit, 0, bit, t0, &mut side, false);
        tap(0, bit, bit, t0 + Duration::from_millis(40), &mut side, false);
        tap(bit, 0, bit, t0 + Duration::from_millis(120), &mut side, false);
        let (seen, act) = tap(0, bit, bit, t0 + Duration::from_millis(160), &mut side, false);
        assert_eq!((seen & bit, act), (0, SideAct::Cruise));
    }

    #[test]
    fn a_dpad_hold_still_reaches_the_game() {
        let bit = 1 << 8;
        let t0 = Instant::now();
        let mut side = SideTap::default();
        tap(bit, 0, bit, t0, &mut side, true);
        let (seen, act) = tap(bit, bit, bit, t0 + PAD_HOLD, &mut side, true);
        assert_eq!(act, SideAct::None);
        assert_ne!(seen & bit, 0);
        let (seen, act) = tap(0, bit, bit, t0 + PAD_HOLD + Duration::from_millis(20), &mut side, true);
        assert_eq!((seen & bit, act), (0, SideAct::None));
    }

    #[test]
    fn a_stuck_car_lets_the_tempomat_go() {
        let mut watch = Watch::start(0.2);
        let mut why = None;
        for _ in 0..40 {
            why = watch_step(&mut watch, 0.2, 12.0, 1.0, 1.0 / 60.0);
            if why.is_some() {
                break;
            }
        }
        assert_eq!(why, Some("stuck"));
    }
}
