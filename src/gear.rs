//! Current gear of the player's vehicle on title build 1.0.2.1.
//!
//! There is no current-gear native. Villain-FPV and Manual 6 read the same gearbox fields from
//! the vehicle's transmission component. This only reads; it does not hook the gearbox update,
//! so those mods can keep their own hooks.

use pengvin_mod::Host;

const BUILD: u32 = 1_794_606_036;
const LOCAL_PLAYER: usize = 0x0ab5_6e38;

const PED_COMP_STRIDE: usize = 0x0abb_eecc;
const PED_COMP_MAP: usize = 0x0abb_eed8;
const PED_COMP_POOLS: usize = 0x0abb_eee8;
const PED_HANDLE_TYPE: u32 = 0x0006_0000;
const PED_COMP_VEHICLE: usize = 0x47;
const PED_COMP_VEH_ALT: usize = 0x46;
const PED_IN_VEHICLE_BIT: u32 = 0x20;

const VEH_COMP_STRIDE: usize = 0x0abb_dfe4;
const VEH_COMP_MAP: usize = 0x0abb_dff0;
const VEH_COMP_POOLS: usize = 0x0abb_e000;
const VEH_HANDLE_TYPE: u32 = 0x0004_0000;
const VEH_COMP_TRANSMISSION: usize = 0x10;

/// Gearbox object sits 0x10 into the transmission component. Engaged / first / reverse on the
/// gearbox are at +0xc4 / +0xe8 / +0xe4, so on the component they are +0xd4 / +0xf8 / +0xf4.
const TRANS_GEARS: u64 = 0xe4;
const TRANS_ENGAGED: u64 = 0xd4;
const TRANS_REVERSE: u64 = 0xf4;
const TRANS_FIRST: u64 = 0xf8;
const TRANS_HIGHEST: u64 = 0xe8;
const TRANS_LOWEST: u64 = 0xec;

const ENTITY_TYPE_VEHICLE: u8 = 2;
const ENTITY_TYPE_PED: u8 = 3;
const INVALID_HANDLE_IDX: u32 = 0x0001_ffff;

struct Store {
    stride: usize,
    map: usize,
    pools: usize,
    handle_type: u32,
}

const PED_COMPS: Store =
    Store { stride: PED_COMP_STRIDE, map: PED_COMP_MAP, pools: PED_COMP_POOLS, handle_type: PED_HANDLE_TYPE };
const VEH_COMPS: Store =
    Store { stride: VEH_COMP_STRIDE, map: VEH_COMP_MAP, pools: VEH_COMP_POOLS, handle_type: VEH_HANDLE_TYPE };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Box_ {
    engaged: i32,
    gears: i32,
    highest: i32,
    lowest: i32,
    reverse: i32,
    first: i32,
}

impl Box_ {
    fn sane(self) -> bool {
        self.gears >= 2
            && self.gears <= 16
            && self.first >= 0
            && self.first < self.gears
            && self.engaged >= 0
            && self.engaged < self.gears
            && self.highest < self.gears
            && self.lowest >= 0
            && self.lowest <= self.highest
    }

    /// `R`, `N`, or `1`… as the driver sees it.
    fn label(self) -> Option<String> {
        if !self.sane() {
            return None;
        }
        if self.reverse >= 0 && self.engaged == self.reverse {
            Some("R".into())
        } else if self.engaged < self.first {
            Some("N".into())
        } else {
            Some((self.engaged - self.first + 1).to_string())
        }
    }
}

fn ptr_ok(at: u64) -> bool {
    at >= 0x1_0000 && (at >> 47) == 0 && (at & 3) == 0
}

fn ptr_ok_u16(at: u64) -> bool {
    at >= 0x1_0000 && (at >> 47) == 0 && (at & 1) == 0
}

fn peek<T: Copy>(host: Host, addr: u64) -> Option<T> {
    if addr < 0x1_0000 {
        return None;
    }
    // SAFETY: `T` is a plain integer; the host checks that the bytes are readable.
    unsafe { host.memory().read_val::<T>(addr as usize) }
}

fn image<T: Copy>(host: Host, base: usize, rva: usize) -> Option<T> {
    peek(host, base.checked_add(rva)? as u64)
}

fn comp(host: Host, base: usize, store: &Store, handle: u32, comp_id: usize) -> Option<u64> {
    if (handle & 0x003e_0000) != store.handle_type {
        return None;
    }
    let ent_idx = (handle & INVALID_HANDLE_IDX) as usize;
    if ent_idx == INVALID_HANDLE_IDX as usize {
        return None;
    }
    let stride = image::<u32>(host, base, store.stride)? as usize;
    let map = image::<u64>(host, base, store.map)?;
    let pools = image::<u64>(host, base, store.pools)?;
    if !(1..=512).contains(&stride) || comp_id >= stride || !ptr_ok_u16(map) || !ptr_ok(pools) {
        return None;
    }
    let slot = peek::<u16>(host, map + ((ent_idx * stride + comp_id) * 2) as u64)?;
    if slot == 0xffff {
        return None;
    }
    let pool_base = peek::<u64>(host, pools + (comp_id * 16) as u64)?;
    let elem_size = peek::<u64>(host, pools + (comp_id * 16 + 8) as u64)?;
    if !ptr_ok(pool_base) || !(1..=0x4_0000).contains(&elem_size) {
        return None;
    }
    let at = pool_base.checked_add(u64::from(slot).checked_mul(elem_size)?)?;
    ptr_ok(at).then_some(at)
}

fn vehicle_ped_is_in(host: Host, base: usize, ped_handle: u32) -> Option<u64> {
    if let Some(c) = comp(host, base, &PED_COMPS, ped_handle, PED_COMP_VEHICLE)
        && let (Some(flags), Some(veh)) = (peek::<u32>(host, c + 0x10), peek::<u64>(host, c + 0x898))
    {
        let veh = veh & !0x0f;
        if flags & PED_IN_VEHICLE_BIT != 0 && ptr_ok(veh) && peek::<u8>(host, veh + 0x30) == Some(ENTITY_TYPE_VEHICLE) {
            return Some(veh);
        }
    }
    if let Some(c) = comp(host, base, &PED_COMPS, ped_handle, PED_COMP_VEH_ALT)
        && peek::<u8>(host, c + 0xdb2).is_some_and(|f| f & 1 != 0)
        && let Some(veh) = peek::<u64>(host, c + 0xda0)
    {
        let veh = veh & !0x0f;
        if ptr_ok(veh) && peek::<u8>(host, veh + 0x30) == Some(ENTITY_TYPE_VEHICLE) {
            return Some(veh);
        }
    }
    None
}

fn read_box(host: Host, base: usize, veh: u64) -> Option<Box_> {
    let handle = peek::<u32>(host, veh + 0x9c)?;
    let trans = comp(host, base, &VEH_COMPS, handle, VEH_COMP_TRANSMISSION)?;
    Some(Box_ {
        engaged: peek(host, trans + TRANS_ENGAGED)?,
        gears: peek(host, trans + TRANS_GEARS)?,
        highest: peek(host, trans + TRANS_HIGHEST)?,
        lowest: peek(host, trans + TRANS_LOWEST)?,
        reverse: peek(host, trans + TRANS_REVERSE)?,
        first: peek(host, trans + TRANS_FIRST)?,
    })
}

/// The gear to show, or `None` when this isn't the known title build or the vehicle has no gearbox.
pub fn label(host: Host) -> Option<String> {
    let base = host.title_base();
    if base == 0 || host.title_timestamp() != BUILD {
        return None;
    }
    let player = image::<u64>(host, base, LOCAL_PLAYER)?;
    if !ptr_ok(player) || peek::<u8>(host, player + 0x30)? != ENTITY_TYPE_PED {
        return None;
    }
    let ped_handle = peek::<u32>(host, player + 0x9c)?;
    let veh = vehicle_ped_is_in(host, base, ped_handle)?;
    read_box(host, base, veh)?.label()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn box_(engaged: i32, reverse: i32, first: i32) -> Box_ {
        Box_ { engaged, gears: 7, highest: 6, lowest: 0, reverse, first }
    }

    #[test]
    fn reverse_neutral_and_forward_gears() {
        assert_eq!(box_(0, 0, 1).label().as_deref(), Some("R"));
        assert_eq!(box_(1, 0, 2).label().as_deref(), Some("N"));
        assert_eq!(box_(1, 0, 1).label().as_deref(), Some("1"));
        assert_eq!(box_(3, 0, 1).label().as_deref(), Some("3"));
        assert_eq!(box_(6, 0, 1).label().as_deref(), Some("6"));
    }

    #[test]
    fn nonsense_gearboxes_are_left_blank() {
        assert!(Box_ { engaged: 0, gears: 1, highest: 0, lowest: 0, reverse: 0, first: 0 }.label().is_none());
        assert!(Box_ { engaged: 9, gears: 7, highest: 6, lowest: 0, reverse: 0, first: 1 }.label().is_none());
    }
}
