//! Optional equipment management page, character file and private cEquip projection.
//! Register on the game thread via scene::when_ready. All borrowed buffers are call-scoped.
use crate::equipment::modifiers::{
    Active, Modifiers, Support, defense::ReactionFn, impact::Ordnance, weapon,
};
use crate::service;
use crate::weapon::{native::NativeWeaponLevel, trade::Recipe};
use alloc::{string::String, vec::Vec};
use core::ffi::{CStr, c_char};

pub const LOAD: u32 = 1;
pub const SNAPSHOT: u32 = 2;
pub const COMMITTED: u32 = 3;
pub const ABORTED: u32 = 4;
/// GU completed, but its extension write failed. Keep staged data for recovery.
pub const INTERRUPTED: u32 = 5;
pub const MAIN: u32 = 0;
pub const TEMP: u32 = 1;
pub const BACKUP: u32 = 2;

pub const ROOT: u32 = 0;
pub const OPEN: u32 = 1;
pub const INPUT: u32 = 2;
pub const CLOSED: u32 = 3;
/// Supply one label to append to GU's equipment menu. PASS keeps the six stock rows.
pub const ENTRY: u32 = 4;
/// Optional native menu origins. Only sent after enable_menus() succeeds.
pub const STATUS: u32 = 5;
pub const SMITHY: u32 = 6;
pub const SHOP: u32 = 7;
pub const PASS: u32 = 0;
pub const DISPLAY: u32 = 1;
pub const DISMISS: u32 = 2;
/// The provider draws its own frame. The host retains the native cursor.
pub const OVERLAY: u32 = 3;
/// A non-pad action closed the outermost overlay. Let the owning native
/// controller consume one Cancel edge during its own update only.
pub const BACK: u32 = 4;
pub const ONLINE: u32 = 1;
pub const QUEST_READY: u32 = 2;
pub const HUB: u32 = 4;
pub const BLOCKED: u32 = 8;
/// STATUS opened from the local hunter's Equipment Details entry.
pub const EQUIPMENT_DETAILS: u32 = 1 << 4;
/// Initial ROOT request from the item box's hunter equipment sets shortcut.
pub const EQUIPMENT_SETS: u32 = 1 << 5;
/// Initial ROOT request from the item box's hunting style and arts shortcut.
pub const STYLE_AND_ARTS: u32 = 1 << 6;
pub const ENTER: u32 = 1;
pub const LEAVE: u32 = 2;
pub const DRAW: u32 = 4;
pub const SHEATHE: u32 = 8;
pub const GUARD: u32 = 16;
pub const MELEE: u32 = 32;
/// Provider requests hunter clock updates while a timed effect is running.
pub const TICK: u32 = 64;
/// Opt in to elemental hit scaling. No item or balance rules live in the SDK.
pub const ELEMENT_DAMAGE: u32 = 128;

/// Absolute equipment values for a stance transition. Actions apply to one hunter once.
#[derive(Default)]
#[repr(C)]
pub struct BattleReply {
    pub attack: i16,
    pub affinity: i16,
    pub defense: i16,
    pub amounts: [i16; 2],
    pub restore_sharpness: u16,
    /// Input on TICK, in GU's 60 Hz time units.
    pub elapsed: f32,
    /// Additional percent of damage from the five elements, excluding status.
    pub element_damage_bonus: u16,
    /// Continue TICK callbacks until the provider returns false here.
    pub ticking: bool,
    /// Commit the stance values above only when the stance changes them.
    pub update_stats: bool,
}

/// Six visible UTF-8 labels, copied by the host. A zero row count leaves GU in control.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Page {
    pub labels: [[u8; 96]; 6],
    pub count: u32,
    pub selected: u32,
}
impl Page {
    pub const EMPTY: Self = Self {
        labels: [[0; 96]; 6],
        count: 0,
        selected: 0,
    };
    pub fn push(&mut self, text: &str) {
        let Some(row) = self.labels.get_mut(self.count as usize) else {
            return;
        };
        let end = text.floor_char_boundary(text.len().min(row.len() - 1));
        row[..end].copy_from_slice(&text.as_bytes()[..end]);
        row[end] = 0;
        self.count += 1;
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Part {
    pub kind: u16,
    pub row: u16,
}

/// Optional content-owned key/value. Zero is reserved for an unused key.
/// Registered weapons can share bytes via [`crate::weapon::customization::PROJECTION_KEYS`].
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Parameter {
    pub key: u32,
    pub value: i32,
}

/// A hunter's private native weapon row. `level` carries GU's weapon class fields,
/// `extra` is the second element, shelling type, phial type or kinsect category.
/// For registered weapons the native part is a carrier. No persistent SDK instance
/// is created. The equipment ID supplies the style and the look supplies meshes.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct WeaponData {
    pub level: NativeWeaponLevel,
    pub extra: u8,
    pub special: u8,
    pub named: u8,
    /// Magnitude for GU chaotic affinity. Zero selects the native class default.
    pub negative_affinity: u8,
    pub modifications: u8,
    /// GU glaive record +16..=25: kinsect ID, zero-based level, power, stamina
    /// and speed rows, then raw fire, water, thunder, ice and dragon (0..=36 each).
    pub insect: [u8; 10],
    /// Optional cumulative colour ends. An all-zero array selects a GU kireaji row.
    pub sharpness: [u16; 7],
    pub registered_kind: u16,
    pub registered_id: u16,
    pub registered_look: u16,
    pub upgrade: u16,
    pub parameters: [Parameter; 8],
}

/// GU record kinds. Only the appearance IDs can change the displayed models.
/// Zero skill IDs fill unused slots. DBF78 reads fire, water, thunder, ice, dragon.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Loadout {
    pub parts: [Part; 7],
    pub attack: i16,
    pub affinity: i16,
    pub defense: i16,
    pub elements: [i16; 2],
    pub amounts: [i16; 2],
    pub resistances: [i16; 5],
    pub skills: [u16; 20],
    pub arts: [u16; 3],
    pub sp: u8,
    pub style: u8,
    pub min_zone: u8,
    pub hit_affinity: i16,
    pub events: u32,
    pub appearances: [u16; 7],
    pub weapon: WeaponData,
}

/// Native Hunter Art slot count and SP limit for a GU style.
#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct ArtLimit {
    pub slots: u8,
    pub sp: u8,
}

/// GU's calculated values for one local hunter loadout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct StatusValues {
    pub attack: i16,
    pub defense: i16,
    pub affinity: i16,
    /// Native element or ailment IDs for the primary and secondary channels.
    pub elements: [i16; 2],
    pub amounts: [i16; 2],
    /// Fire, water, thunder, ice, dragon, in GU's armor resistance order.
    pub resistances: [i16; 5],
}

/// Read-only preview of the personal GU equipment underneath a private loadout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct NativeStatus {
    pub stats: StatusValues,
    pub health: u16,
    pub stamina: u16,
    pub weapon: [u8; 96],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Listener {
    pub size: u32,
    pub character: extern "C" fn(event: u32, slot: u32, character: u64),
    pub menu: unsafe extern "C" fn(event: u32, pressed: u32, flags: u32, page: *mut Page) -> u32,
    pub battle: unsafe extern "C" fn(event: u32, actor: u32, reply: *mut BattleReply) -> bool,
}

/// GU's read-only roster fields for the same member and departure as the
/// provider data. The SDK copies them locally, never into the attachment.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PeerEquipment {
    /// Zero-based GU room slot.
    pub slot: u32,
    pub name: [u8; 32],
    /// GU equipment category, or zero for a dedicated weapon style.
    pub kind: u16,
    /// Native or registered style ID. A dedicated weapon determines its own style.
    pub style: u16,
    /// GU slot order, with zero for an empty slot.
    pub arts: [u16; 3],
    pub slots: u8,
    /// Bit i marks the art in slot i as an SP art.
    pub sp: u8,
}

impl PeerEquipment {
    pub fn name(&self) -> Option<&str> {
        let name = CStr::from_bytes_until_nul(&self.name)
            .ok()?
            .to_str()
            .ok()?
            .trim();
        (!name.is_empty()).then_some(name)
    }
}

type SupportFn = unsafe extern "C" fn(data: *const u8, len: u32, slot: u32) -> Support;

/// Departure effects for contacts resolved on a teammate's machine. Keep the
/// original Support callback's return layout intact for older providers.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BattleSupport {
    pub base: Support,
    /// Percentage bonuses before GU's normal truncation and break-stage checks.
    pub jumping: u8,
    pub stun: u8,
    pub part_break: u8,
}

pub type BattleSupportFn =
    unsafe extern "C" fn(data: *const u8, len: u32, slot: u32) -> BattleSupport;

/// Optional public details for the GU roster. The format belongs to the provider.
/// All callbacks run on the game thread. The snapshot sink must be used synchronously
/// at most once. Both inspector pointers are valid for the call, or null on close.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Profile {
    pub tag: [u8; 4],
    pub snapshot: unsafe extern "C" fn(*mut (), Sink),
    pub inspect: unsafe extern "C" fn(
        member: *const PeerEquipment,
        keys: u32,
        data: *const u8,
        len: u32,
    ) -> bool,
    /// Decode a remote source's support effects on departure. The bytes are
    /// borrowed for this call only. Invalid profiles return the zero value.
    pub support: Option<SupportFn>,
}

/// Size-delimited tail of the existing registration. No change to the V3 function table.
#[doc(hidden)]
#[repr(C)]
pub struct OnlineListener {
    listener: Listener,
    profile: Profile,
    // Support now returns all weapon parameters. A distinct, size-gated
    // callback slot prevents writing a larger result into an older caller.
    support: Option<SupportFn>,
    preview: Option<TitlePreview>,
    ready: Option<LoadReady>,
    battle_support: Option<BattleSupportFn>,
    reactions: Option<ReactionFn>,
    title_outfit: Option<TitleOutfit>,
    peer_models: Option<PeerModels>,
}

/// Start preparation when the title movie ends. Poll before selection or
/// creation, even if the movie was skipped. Return false only while
/// preparation is in progress. Both success and terminal failure must return
/// true. Called on the game thread without borrowing a save or a projection.
pub type LoadReady = extern "C" fn() -> bool;

/// Read an exact range from the selected character's own extension file.
/// The context and reader are borrowed only for the duration of TitlePreview.
pub type ReadRange = unsafe extern "C" fn(*const (), u32, *mut u8, u32) -> bool;

/// Synchronous, read-only title-screen request. Write a complete loadout
/// and return true to replace just the displayed equipment. Never activate it.
pub type TitlePreview = TitleReader<Loadout>;
pub type TitleOutfit = TitleReader<Outfit>;
/// Translate an already framed attachment to local handles. Never accept
/// resource paths or process-local handles from the sender.
pub type PeerModels = unsafe extern "C" fn(*const u8, u32) -> Models;
pub type TitleReader<T> = unsafe extern "C" fn(
    slot: u32,
    character: u64,
    file_len: u32,
    context: *const (),
    read: ReadRange,
    out: *mut T,
) -> bool;

impl OnlineListener {
    /// # Safety
    /// The registration must be readable for the byte count in its header.
    pub unsafe fn profile(listener: *const Listener) -> Option<Profile> {
        let size = unsafe { (*listener).size } as usize;
        if size < core::mem::offset_of!(Self, support) {
            return None;
        }
        let registration = listener.cast::<Self>();
        let mut profile = unsafe { (*registration).profile };
        profile.support = if size >= core::mem::offset_of!(Self, preview) {
            unsafe { (*registration).support }
        } else {
            None
        };
        Some(profile)
    }

    /// # Safety
    /// The registration must be readable for the byte count in its header.
    pub unsafe fn preview(listener: *const Listener) -> Option<TitlePreview> {
        if unsafe { (*listener).size } < core::mem::offset_of!(Self, ready) as u32 {
            return None;
        }
        unsafe { (*listener.cast::<Self>()).preview }
    }

    /// # Safety
    /// The registration must be readable for the byte count in its header.
    pub unsafe fn ready(listener: *const Listener) -> Option<LoadReady> {
        if unsafe { (*listener).size } < core::mem::offset_of!(Self, battle_support) as u32 {
            return None;
        }
        unsafe { (*listener.cast::<Self>()).ready }
    }

    /// # Safety
    /// The registration must be readable for the byte count in its header.
    pub unsafe fn battle_support(listener: *const Listener) -> Option<BattleSupportFn> {
        if unsafe { (*listener).size } < core::mem::offset_of!(Self, reactions) as u32 {
            return None;
        }
        unsafe { (*listener.cast::<Self>()).battle_support }
    }

    /// # Safety
    /// The registration must be readable for the byte count in its header.
    pub unsafe fn reactions(listener: *const Listener) -> Option<ReactionFn> {
        if unsafe { (*listener).size } < core::mem::offset_of!(Self, title_outfit) as u32 {
            return None;
        }
        unsafe { (*listener.cast::<Self>()).reactions }
    }

    /// # Safety
    /// The registration must be readable for the byte count in its header.
    pub unsafe fn title_outfit(listener: *const Listener) -> Option<TitleOutfit> {
        if unsafe { (*listener).size } < core::mem::offset_of!(Self, peer_models) as u32 {
            return None;
        }
        unsafe { (*listener.cast::<Self>()).title_outfit }
    }

    /// # Safety
    /// The registration must be readable for the byte count in its header.
    pub unsafe fn peer_models(listener: *const Listener) -> Option<PeerModels> {
        if unsafe { (*listener).size } < size_of::<Self>() as u32 {
            return None;
        }
        unsafe { (*listener.cast::<Self>()).peer_models }
    }
}

#[doc(hidden)]
pub type Sink = unsafe extern "C" fn(*mut (), *const u8, u32);
#[doc(hidden)]
#[repr(C)]
pub struct Service {
    pub register: unsafe extern "C" fn(*const Listener, *const c_char, *const c_char) -> bool,
    pub read_file: unsafe extern "C" fn(u32, u32, u32, *mut (), Sink) -> u32,
    pub read_resource: unsafe extern "C" fn(*const c_char, u32, *mut (), Sink) -> u32,
    pub stage: unsafe extern "C" fn(u32, *const u8, u32) -> bool,
    pub finish: extern "C" fn(u32, bool) -> bool,
    pub cost: extern "C" fn(u32, Recipe, bool) -> bool,
    pub progress: extern "C" fn() -> u16,
    pub project: unsafe extern "C" fn(*const Loadout) -> bool,
    pub projected: extern "C" fn() -> bool,
    pub registered: extern "C" fn(u16, u16, u16) -> u32,
    pub parameter: unsafe extern "C" fn(u32, u32, *mut i32) -> bool,
    pub art_limit: extern "C" fn(u8) -> ArtLimit,
    pub art: unsafe extern "C" fn(u16, u16, *mut *const c_char) -> bool,
}

const ENDPOINT: service::Endpoint<Service> =
    service::Endpoint::new(c"mhgu::EquipmentSessionV3", *b"EQS3");

/// A GU equipment sprite. The crop is [left, top, right, bottom] in TEX
/// pixels, tint is ARGB, and rarity is one-based. No GU pointers escape.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct EquipmentIcon {
    pub slot: u8,
    pub rarity: u8,
    pub crop: [u16; 4],
    pub tint: u32,
    pub texture: [u8; 72],
}

// Keep menu-only operations separate from the equipment session ABI.
#[doc(hidden)]
#[repr(C)]
pub struct MenuService {
    pub enable: extern "C" fn() -> bool,
    pub balance: extern "C" fn() -> u32,
    pub credit: extern "C" fn(u32, bool) -> bool,
    pub stock: extern "C" fn(u16) -> u32,
    pub sharpness: unsafe extern "C" fn(u8, *mut [u16; 7]) -> bool,
    pub preview: unsafe extern "C" fn(*const Loadout),
    pub vitals: extern "C" fn() -> u32,
    pub status_values: unsafe extern "C" fn(*mut StatusValues) -> bool,
    pub native_status: unsafe extern "C" fn(*mut NativeStatus) -> bool,
    pub icon: unsafe extern "C" fn(Part, bool, u8, *mut EquipmentIcon) -> bool,
    pub weapon_name: extern "C" fn(u16) -> *const c_char,
}

const MENUS: service::Endpoint<MenuService> =
    service::Endpoint::new(c"mhgu::EquipmentMenuV3", *b"EQM3");

/// # Safety
/// Publish once during GU startup with a process-lifetime table.
#[doc(hidden)]
pub unsafe fn publish_menus(api: &'static MenuService) -> bool {
    unsafe { MENUS.publish(api) }
}

fn menus() -> Option<&'static MenuService> {
    unsafe { MENUS.find_on_game_thread() }
}

/// Opt in to status, vendor and item box shortcut callbacks on the registered listener.
pub fn enable_menus() -> bool {
    menus().is_some_and(|s| (s.enable)())
}

pub fn balance() -> u32 {
    menus().map_or(0, |s| (s.balance)())
}

/// Local status values from GU, with stamina in displayed units.
pub fn vitals() -> Option<(u16, u16)> {
    let pair = (menus()?.vitals)();
    (pair != 0).then_some((pair as u16, (pair >> 16) as u16))
}

/// Read the equipped projection including GU's active modifiers. Returns
/// `None` without a live local projection. Fitting candidates use their own values.
pub fn status_values() -> Option<StatusValues> {
    let service = menus()?;
    let mut values = StatusValues::default();
    unsafe { (service.status_values)(&mut values) }.then_some(values)
}

/// Read the underlying personal GU values without detaching a private loadout.
pub fn native_status() -> Option<NativeStatus> {
    let mut out = NativeStatus {
        stats: StatusValues::default(),
        health: 0,
        stamina: 0,
        weapon: [0; 96],
    };
    unsafe { (menus()?.native_status)(&mut out) }.then_some(out)
}

/// Copy the category label supplied when the weapon type registered its style.
pub fn registered_weapon_name(kind: u16) -> Option<String> {
    let name = (menus()?.weapon_name)(kind);
    // SAFETY: the registry retains the type name for the plugin's lifetime.
    (!name.is_null()).then(|| {
        unsafe { CStr::from_ptr(name) }
            .to_string_lossy()
            .into_owned()
    })
}

/// Resolve a base equipment row or a registered weapon in its own namespace.
/// Row zero requests the category icon. None inherits the row's rarity.
pub fn equipment_icon(part: Part, registered: bool, rarity: Option<u8>) -> Option<EquipmentIcon> {
    if rarity.is_some_and(|n| !(1..=11).contains(&n)) {
        return None;
    }
    let mut icon = core::mem::MaybeUninit::uninit();
    // SAFETY: The service writes the entire value on success.
    unsafe {
        if (menus()?.icon)(part, registered, rarity.unwrap_or(0), icon.as_mut_ptr()) {
            Some(icon.assume_init())
        } else {
            None
        }
    }
}

/// Check or apply the full proceeds of a sale. Partial credits are rejected.
pub fn credit(amount: u32, apply: bool) -> bool {
    menus().is_some_and(|s| (s.credit)(amount, apply))
}

pub fn stock(item: u16) -> u32 {
    menus().map_or(0, |s| (s.stock)(item))
}

pub fn sharpness(curve: u8) -> Option<[u16; 7]> {
    let mut ends = [0; 7];
    unsafe { (menus()?.sharpness)(curve, &mut ends) }.then_some(ends)
}

/// Copy a fitting candidate while handling menu input. None returns to the
/// committed appearance. The viewer cannot equip or write a candidate.
pub fn preview(candidate: Option<&Loadout>) {
    if let Some(s) = menus() {
        unsafe {
            (s.preview)(candidate.map_or(core::ptr::null(), core::ptr::from_ref));
        }
    }
}

/// # Safety
/// Publish once on the GU startup thread. The service must remain resident.
#[doc(hidden)]
pub unsafe fn publish(api: &'static Service) -> bool {
    unsafe { ENDPOINT.publish(api) }
}

fn host() -> Option<&'static Service> {
    unsafe { ENDPOINT.find_on_game_thread() }
}

/// One provider owns the optional box page and its character file for this process.
pub fn register(listener: &Listener, prefix: &CStr, extension: &CStr) -> bool {
    listener.size == size_of::<Listener>() as u32
        && host()
            .is_some_and(|s| unsafe { (s.register)(listener, prefix.as_ptr(), extension.as_ptr()) })
}

/// Opt in to online personal equipment and a single optional roster view.
pub fn register_online(
    listener: Listener,
    profile: Profile,
    prefix: &CStr,
    extension: &CStr,
) -> bool {
    register_online_with_preview(listener, profile, prefix, extension, None)
}

/// As register_online, with an optional character selection callback.
/// Older V3 hosts ignore the size-delimited tail.
pub fn register_online_with_preview(
    listener: Listener,
    profile: Profile,
    prefix: &CStr,
    extension: &CStr,
    preview: Option<TitlePreview>,
) -> bool {
    register_online_with_preload(listener, profile, prefix, extension, preview, None)
}

/// Opt in to a nonblocking readiness check before LOAD. Older V3 runtimes
/// ignore the trailing field, so LOAD must still handle unfinished work.
pub fn register_online_with_preload(
    listener: Listener,
    profile: Profile,
    prefix: &CStr,
    extension: &CStr,
    preview: Option<TitlePreview>,
    ready: Option<LoadReady>,
) -> bool {
    register_online_with_support(listener, profile, prefix, extension, preview, ready, None)
}

/// Decode shared effects and attack bonuses in one pass over the existing
/// departure payload. Older hosts call only Profile::support.
pub fn register_online_with_support(
    listener: Listener,
    profile: Profile,
    prefix: &CStr,
    extension: &CStr,
    preview: Option<TitlePreview>,
    ready: Option<LoadReady>,
    battle_support: Option<BattleSupportFn>,
) -> bool {
    register_online_with_options(
        listener,
        profile,
        prefix,
        extension,
        OnlineOptions {
            preview,
            ready,
            battle_support,
            reactions: None,
            title_outfit: None,
            peer_models: None,
        },
    )
}

/// Optional callbacks in the size-delimited tail of the V3 registration.
#[derive(Default)]
pub struct OnlineOptions {
    pub preview: Option<TitlePreview>,
    pub ready: Option<LoadReady>,
    pub battle_support: Option<BattleSupportFn>,
    /// Called only for local outfits requesting condition::REACTIONS.
    pub reactions: Option<ReactionFn>,
    /// Optional title preview including private model bindings.
    pub title_outfit: Option<TitleOutfit>,
    pub peer_models: Option<PeerModels>,
}

pub fn register_online_with_options(
    mut listener: Listener,
    mut profile: Profile,
    prefix: &CStr,
    extension: &CStr,
    options: OnlineOptions,
) -> bool {
    listener.size = size_of::<OnlineListener>() as u32;
    let registration = OnlineListener {
        listener,
        support: profile.support.take(),
        profile,
        preview: options.preview,
        ready: options.ready,
        battle_support: options.battle_support,
        reactions: options.reactions,
        title_outfit: options.title_outfit,
        peer_models: options.peer_models,
    };
    host().is_some_and(|s| unsafe {
        (s.register)(
            core::ptr::addr_of!(registration).cast(),
            prefix.as_ptr(),
            extension.as_ptr(),
        )
    })
}

unsafe extern "C" fn copy(dest: *mut (), data: *const u8, len: u32) {
    unsafe {
        (*dest.cast::<Vec<u8>>())
            .extend_from_slice(core::slice::from_raw_parts(data, len as usize));
    }
}

fn read(f: impl FnOnce(&Service, *mut (), Sink) -> u32) -> Result<Option<Vec<u8>>, &'static str> {
    let mut out = Vec::new();
    match f(
        host().ok_or("equipment session unavailable")?,
        (&mut out as *mut Vec<u8>).cast(),
        copy,
    ) {
        0 => Ok(None),
        1 => Ok(Some(out)),
        _ => Err("file read failed"),
    }
}

pub fn read_file(slot: u32, part: u32, limit: u32) -> Result<Option<Vec<u8>>, &'static str> {
    read(|s, dest, copy| unsafe { (s.read_file)(slot, part, limit, dest, copy) })
}
pub fn read_resource(relative: &CStr, limit: u32) -> Result<Option<Vec<u8>>, &'static str> {
    read(|s, dest, copy| unsafe { (s.read_resource)(relative.as_ptr(), limit, dest, copy) })
}
pub fn stage(slot: u32, bytes: &[u8]) -> bool {
    host().is_some_and(|s| unsafe { (s.stage)(slot, bytes.as_ptr(), bytes.len() as u32) })
}
pub fn finish(slot: u32, commit: bool) -> bool {
    host().is_some_and(|s| (s.finish)(slot, commit))
}
pub fn cost(money: u32, recipe: Recipe, apply: bool) -> bool {
    host().is_some_and(|s| (s.cost)(money, recipe, apply))
}
pub fn progress() -> u16 {
    host().map_or(0, |s| (s.progress)())
}
pub fn art_limit(style: u8) -> ArtLimit {
    host().map_or_else(ArtLimit::default, |s| (s.art_limit)(style))
}
/// A registered style. Names are owned by the
/// registry and remain valid until exit.
#[doc(hidden)]
#[repr(C)]
pub struct StyleRecord {
    pub id: u16,
    pub limit: ArtLimit,
    pub name: *const c_char,
    pub details: *const c_char,
}

#[doc(hidden)]
#[repr(C)]
pub struct ProjectionService {
    /// (GU category, ordinal) or (0, registered weapon type).
    pub get: unsafe extern "C" fn(u16, u32, *mut StyleRecord) -> bool,
    pub art_description: extern "C" fn(u16) -> *const c_char,
    pub project: unsafe extern "C" fn(*const Loadout, u16, *const Modifiers) -> bool,
    pub weapon_modifiers: extern "C" fn(u32) -> weapon::Params,
    pub active: extern "C" fn(u32) -> Active,
}

const PROJECTION: service::Endpoint<ProjectionService> =
    service::Endpoint::new(c"mhgu::EquipmentProjectionV1", *b"EPR1");

/// # Safety
/// Publish a process-lifetime table. Successful reads must initialize the
/// complete record and both of its process-lifetime strings.
#[doc(hidden)]
pub unsafe fn publish_projection(api: &'static ProjectionService) -> bool {
    unsafe { PROJECTION.publish(api) }
}

/// Immutable, provider-local resource paths. The host copies all strings during
/// registration. For a dedicated weapon, id is its public equipment identity.
/// GU categories use id zero and keep the native row for motion and alignment.
#[repr(C)]
pub struct ModelDescriptor {
    pub kind: u16,
    pub id: u16,
    pub archive: *const c_char,
    pub model: *const c_char,
    pub offhand_model: *const c_char,
    pub chain: *const c_char,
    pub female_model: *const c_char,
    pub female_chain: *const c_char,
}

/// Opaque, process-local handles. Zero selects the original table lookup.
/// The dedicated weapon under a skin retains its own controller and identity.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Models {
    pub weapon: u16,
    pub visible: [u16; 6],
    /// Keep the model's registered identity out of actual-equipment trait lookups.
    pub isolate_traits: bool,
    /// Same-class weapon appearance for a Classic skin. Private meshes have
    /// their own resources and never select Classic part effects.
    pub weapon_appearance: u16,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Outfit {
    pub view: Loadout,
    pub models: Models,
}

/// Resource-aware projection and fitting. V1 still owns the shared style,
/// art and battle queries and the ordinary Loadout submission path.
#[doc(hidden)]
#[repr(C)]
pub struct ProjectionServiceV2 {
    pub register: unsafe extern "C" fn(*const ModelDescriptor) -> u16,
    pub project: unsafe extern "C" fn(*const Outfit, u16, *const Modifiers) -> bool,
    pub preview: unsafe extern "C" fn(*const Outfit),
}

const PROJECTION_V2: service::Endpoint<ProjectionServiceV2> =
    service::Endpoint::new(c"mhgu::EquipmentProjectionV2", *b"EPR2");

/// # Safety
/// Publish once with a process-lifetime table.
#[doc(hidden)]
pub unsafe fn publish_projection_v2(api: &'static ProjectionServiceV2) -> bool {
    unsafe { PROJECTION_V2.publish(api) }
}

/// # Safety
/// Each non-null path must be a NUL-terminated string valid during this call.
pub unsafe fn register_model(model: &ModelDescriptor) -> Option<u16> {
    let api = unsafe { PROJECTION_V2.find_on_game_thread() }?;
    let handle = unsafe { (api.register)(model) };
    (handle != 0).then_some(handle)
}

pub fn project_outfit(outfit: &Outfit, style: u16, modifiers: &Modifiers) -> bool {
    if outfit.models == Models::default() {
        return project_with(&outfit.view, style, modifiers);
    }
    unsafe {
        PROJECTION_V2
            .find_on_game_thread()
            .is_some_and(|s| (s.project)(outfit, style, modifiers))
    }
}

pub fn preview_outfit(outfit: Option<&Outfit>) {
    if let Some(api) = unsafe { PROJECTION_V2.find_on_game_thread() } {
        unsafe { (api.preview)(outfit.map_or(core::ptr::null(), core::ptr::from_ref)) };
    } else {
        preview(
            outfit
                .filter(|v| v.models == Models::default())
                .map(|v| &v.view),
        );
    }
}

pub struct ExtraStyle {
    pub id: u16,
    pub limit: ArtLimit,
    pub name: &'static CStr,
    pub details: &'static CStr,
}

impl ProjectionService {
    fn style(&self, kind: u16, index: u32) -> Option<ExtraStyle> {
        let mut out = core::mem::MaybeUninit::uninit();
        unsafe {
            if !(self.get)(kind, index, out.as_mut_ptr()) {
                return None;
            }
            let row = out.assume_init();
            Some(ExtraStyle {
                id: row.id,
                limit: row.limit,
                name: CStr::from_ptr(row.name),
                details: CStr::from_ptr(row.details),
            })
        }
    }
}

/// Enumerate extra styles by GU equipment category.
pub fn extra_styles(kind: u16) -> impl Iterator<Item = ExtraStyle> {
    let api = unsafe { PROJECTION.find_on_game_thread() };
    (0..).map_while(move |index| api?.style(kind, index))
}

/// The style registered with this weapon type. Type IDs can overlap GU categories.
pub fn registered_style(kind: u16) -> Option<ExtraStyle> {
    unsafe { PROJECTION.find_on_game_thread() }?.style(0, kind.into())
}

// 62FB78 uses a block of four strings per Hunter Art. Reading the name of
// a teammate's art must not require the local character to have unlocked it.
/// # Safety
/// Game thread only. Use the returned GU string within the callback.
#[doc(hidden)]
pub unsafe fn art_text(id: u16, offset: u32) -> *const c_char {
    use crate::memory::{Field, Object, entry, singleton};
    unsafe {
        let (Some(data), Some(text)) = (singleton(0x1896b98), singleton(0x1896b9c)) else {
            return core::ptr::null();
        };
        if id == 0 || data.get::<u32>(Field::at(28)) == 0 {
            return core::ptr::null();
        }
        let lookup: unsafe extern "C" fn(u32, u32) -> u32 = core::mem::transmute(entry(0x4cf2d0));
        let Some(row) = Object::at(lookup(data.addr(), id.into())) else {
            return core::ptr::null();
        };
        let message: unsafe extern "C" fn(u32, u32) -> *const c_char =
            core::mem::transmute(entry(0xb84114));
        message(text.addr(), 4 * row.get::<u32>(Field::at(4)) + offset)
    }
}

fn art_label(id: u16, name: *const c_char) -> String {
    if name.is_null() {
        alloc::format!("#{id}")
    } else {
        unsafe { CStr::from_ptr(name) }
            .to_string_lossy()
            .into_owned()
    }
}

/// Localized name for a displayed art, independent of local unlocks.
pub fn art_name(id: u16) -> String {
    let name = if service::on_game_thread() {
        unsafe { art_text(id, 0) }
    } else {
        core::ptr::null()
    };
    art_label(id, name)
}

/// Copy the short localized description for a Hunter Art.
pub fn art_description(id: u16) -> Option<String> {
    let api = unsafe { PROJECTION.find_on_game_thread() }?;
    let text = (api.art_description)(id);
    (!text.is_null()).then(|| {
        unsafe { CStr::from_ptr(text) }
            .to_string_lossy()
            .into_owned()
    })
}

/// Bind an outfit with its optional extra style and private GU adjustments in
/// one transaction. `extra_style` is zero for native and dedicated styles.
pub fn project_with(loadout: &Loadout, extra_style: u16, modifiers: &Modifiers) -> bool {
    unsafe {
        PROJECTION
            .find_on_game_thread()
            .is_some_and(|s| (s.project)(loadout, extra_style, modifiers))
    }
}

/// For self-managed gauges and timers. Remote playback reads only the matching
/// hunter's frozen departure profile. GU's native calculations already include
/// local adjustments.
pub fn weapon_modifiers(actor: u32) -> weapon::Params {
    unsafe { PROJECTION.find_on_game_thread() }
        .map(|s| (s.weapon_modifiers)(actor))
        .unwrap_or_default()
}

// EquipmentProjectionV1 has a fixed table and returns weapon::Params by value.
// Keep independently resolved explosions optional without changing either ABI.
const ORDNANCE: service::Endpoint<extern "C" fn(u32) -> Ordnance> =
    service::Endpoint::new(c"mhgu::EquipmentOrdnanceV1", *b"EOR1");

/// # Safety
/// Publish the resident query once on the GU startup thread.
#[doc(hidden)]
pub unsafe fn publish_ordnance(query: &'static extern "C" fn(u32) -> Ordnance) -> bool {
    unsafe { ORDNANCE.publish(query) }
}

/// For controllers resolving their own shelling or explosions. GU already
/// adjusts native projectiles and the native Wyvern's Fire timer.
pub fn ordnance_modifiers(actor: u32) -> Ordnance {
    unsafe { ORDNANCE.find_on_game_thread() }
        .map(|query| query(actor))
        .unwrap_or_default()
}

/// Read the resolved effects on the current quest hunter without advancing time.
pub fn active_effects(actor: u32) -> Active {
    unsafe { PROJECTION.find_on_game_thread() }
        .map(|s| (s.active)(actor))
        .unwrap_or_default()
}

/// Check the character's GU unlocks against a native equipment category (7..=21).
pub fn allows_art(kind: u16, id: u16) -> bool {
    host().is_some_and(|s| unsafe { (s.art)(kind, id, core::ptr::null_mut()) })
}
/// Iterate unlocked compatible arts with a copy of each available localized name.
pub fn hunter_arts(kind: u16) -> impl Iterator<Item = (u16, String)> {
    let service = host();
    (1..=190).filter_map(move |id| {
        let mut name = core::ptr::null();
        if !unsafe { (service?.art)(kind, id, &mut name) } {
            return None;
        }
        Some((id, art_label(id, name)))
    })
}
pub fn project(loadout: Option<&Loadout>) -> bool {
    host().is_some_and(|s| unsafe {
        (s.project)(loadout.map_or(core::ptr::null(), core::ptr::from_ref))
    })
}
/// False for fixed outfits, Prowlers and online play without provider opt-in.
pub fn projected() -> bool {
    host().is_some_and(|s| (s.projected)())
}

/// Return a registered melee weapon's own Hunter Art capacity.
pub fn registered(kind: u16, equipment: u16, upgrade: u16) -> Option<u8> {
    u8::try_from((host()?.registered)(kind, equipment, upgrade)).ok()
}

/// Read an opted-in private parameter for exactly this actor. The owner chooses
/// the tag and its unit. Returns None for an ordinary GU or SDK loadout.
pub fn parameter(actor: u32, tag: [u8; 4]) -> Option<i32> {
    if actor == 0 {
        return None;
    }
    let mut value = 0;
    unsafe { (host()?.parameter)(actor, u32::from_le_bytes(tag), &mut value) }.then_some(value)
}
