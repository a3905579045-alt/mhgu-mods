//! GU 1.4 full-body fitting room. No hooks, no projection and no live actor edits.
//!
//! Keep one Preview on the owning menu. After a consumed overlay input, call
//! frame once IN PLACE OF the facility's 4AD0E8 tail. Pass the resolved candidate
//! while browsing, None for the currently worn outfit (including cancel).
//! Before returning control to GU, changing owners or destroying the controller,
//! call close on the same game thread, while the owner and scene are still live.
//! Do not run either method from the draw callback or under a Shared lock.
//!
//! 786C40 uses 274488 -> 4ABD14 -> 4AFF78 -> 4AD0E8. For a human, mode 2
//! selects GU's full viewport (162B91C[2] -> 162B8BC[0]) and 4AE714 consumes
//! whole outfits. Mode 3 would rebuild from the shop's single item instead.
use super::{flags, global, models, selected};
use crate::{
    equipment::inventory::StoredWeapon,
    gu::{gu, read, set},
    weapon::{inventory, local_hunter, quest_equipment, records, resource},
};
use mhgu_sdk::equipment_session::{HUB, Loadout, ONLINE, Outfit, Part};

fn available() -> bool {
    let scene = flags();
    matches!(scene, 0 | HUB) || scene == (HUB | ONLINE)
}

const HUNTERS: u32 = 0x1885b58;
const RENDERER: u32 = 0x184d750;
const CAMERA: u32 = 3560; // 1A010 / 1A154
const MANNEQUIN: u32 = 44; // 276790 / 276754
const SCRATCH: u32 = 12508; // 27626C, never the local +124 or room +7004 slots
const OUTFIT: u32 = 292; // cEquip embedded in the viewer, 4AB9C0 / 4AFF78
const FULL_BODY: u32 = 2;
// 1A010 registers subscene 6 via B8BE88. B8A6FC/881C38 clear colour
// before drawing the mannequin only when the high byte is nonzero.
const SUBSCENE: u32 = 6 * 432;
const BACKDROP: u32 = SUBSCENE + 76;
const CHARCOAL_RGBA: u32 = u32::from_le_bytes([48, 44, 39, 255]);

// 26E43C clears the aggregate but leaves the seven record payloads in place.
// DAC14 clears them without releasing or overwriting GU's owned +40 pointers.
unsafe fn clear_outfit(eq: u32) {
    models::bind(eq, Default::default());
    unsafe {
        gu!(0x26e43c, eq);
        for i in 0..7 {
            gu!(0xdac14, eq + 24 + 44 * i);
        }
    }
}

unsafe fn live_camera(viewer: u32) -> bool {
    unsafe {
        let camera = read::<u32>(viewer, 4);
        camera != 0 && matches!(read::<u32>(camera, 12) & 7, 1 | 2)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Host {
    /// Live equipment box controller. Used only as an identity.
    Box(u32),
    Smithy(u32),
    Shop(u32),
}

impl Host {
    // Reacquire from the live controller each time. Never chase a saved owner.
    unsafe fn viewer(self) -> Option<u32> {
        let (owner, kind, offset) = match self {
            Self::Box(owner) => return (owner != 0).then_some(0),
            Self::Smithy(owner) => (owner, 3, 12816), // 6F0C84 / 6F1AE8
            Self::Shop(owner) => (owner, 2, 2016),    // 6E7FD4 / 6E8558
        };
        unsafe {
            if owner == 0 || read::<u8>(owner, 56) != kind {
                return None;
            }
            let viewer = read::<u32>(owner, offset);
            (viewer != 0 && read::<u32>(viewer, 0) == forge::mem::text_addr() + 0x17672f0)
                .then_some(viewer)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    /// GU has consumed the request. This does not certify the rendered pixels.
    Applied,
    Loading,
    /// No local human, no active provider, missing viewer or scene no longer valid.
    Unavailable,
    /// Another native view owns the one available camera or preview actor.
    Busy,
    Invalid,
}

// Only model inputs survive a frame. Skill, level, price or decoration changes
// must not restart GU's asynchronous part queue.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Look {
    parts: [Part; 6],
    registered: u16,
    visible: [models::PartBinding; 6],
    mods: u8,
    insect: u8,
}

impl Look {
    fn from(outfit: &Outfit) -> Option<Self> {
        let view = &outfit.view;
        let handles = outfit.models;
        if !models::valid(view, handles) {
            return None;
        }
        let w = &view.weapon;
        let mut parts = core::array::from_fn(|i| {
            let mut part = view.parts[i];
            if view.appearances[i] != 0 {
                part.row = view.appearances[i];
            }
            part
        });
        let kind = parts[0].kind;
        if !matches!(kind, 7..=11 | 13..=21)
            || parts[0].row == 0
            || view.parts[0].row == 0
            || parts
                .iter()
                .enumerate()
                .skip(1)
                .any(|(i, part)| part.kind != i as u16)
        {
            return None;
        }
        let registered = if w.registered_look != 0 {
            w.registered_look
        } else {
            w.registered_id
        };
        if w.registered_kind != 0 {
            if kind != 7
                || view.appearances[0] != 0
                || super::slots(
                    handles.weapon,
                    w.registered_kind,
                    w.registered_id,
                    w.upgrade,
                ) > 3
            {
                return None;
            }
            // Same two native transform slots as trade/menu/native::preview_pose.
            let item = models::display(handles.visible[0], registered, 0)?.definition;
            if item.equipment.weapon.get() != w.registered_kind || item.kind.ranged {
                return None;
            }
            if item.offhand.is_some() {
                parts[0] = Part { kind: 18, row: 1 };
            }
        } else if registered != 0 {
            return None;
        }
        Some(Self {
            parts,
            registered,
            visible: models::bindings(handles),
            mods: if matches!(kind, 11 | 13) {
                w.modifications
            } else {
                0
            },
            insect: if kind == 20 { w.insect[0] } else { 0 },
        })
    }

    // 13C208 dereferences the table before checking the row. 26EC84 also
    // validates the armour's actual per-part wrapper and the hunter's sex.
    unsafe fn validate_parts(&self, base: u32, title: Option<&Loadout>) -> Result<(), State> {
        let tables = global(0x1856b18);
        if tables == 0 {
            return Err(State::Unavailable);
        }
        unsafe {
            // 276478 also reapplies the empty charm to the mannequin.
            let charm = read::<u32>(tables, 248);
            if charm == 0 || read::<u32>(charm, 100) == 0 || read::<u32>(charm, 108) == 0 {
                return Err(State::Unavailable);
            }
            // Fitting already checks the actual wearer. For a title slot
            // check the base pieces under overrides against that slot too.
            let hidden = title.into_iter().flat_map(|view| {
                view.parts[..6]
                    .iter()
                    .zip(&view.appearances)
                    .filter_map(|(part, &skin)| (skin != 0).then_some(part))
            });
            for &Part { kind, row } in self.parts.iter().chain(hidden) {
                let offset = match kind {
                    1..=5 => 60,
                    7..=11 => 80 + 4 * u32::from(kind - 7),
                    13..=21 => 100 + 4 * u32::from(kind - 13),
                    _ => return Err(State::Invalid),
                };
                let table = read::<u32>(tables, offset);
                if table == 0 || read::<u32>(table, 108) == 0 {
                    return Err(State::Unavailable);
                }
                if u32::from(row) >= read::<u32>(table, 100) {
                    return Err(State::Invalid);
                }
                if kind < 6 && read::<u32>(tables, 28 + 4 * u32::from(kind)) == 0 {
                    return Err(State::Unavailable);
                }
                let data = gu!(0x13c208, tables, u32::from(kind), u32::from(row));
                if data == 0 || read::<u32>(data, 0) == 0 {
                    return Err(State::Unavailable);
                }
                let mut record = [0u32; 11];
                record[1] = u32::from(kind) | (u32::from(row) << 16);
                if gu!(0x26ec84, base, record.as_ptr() as u32) != 0 {
                    return Err(State::Invalid);
                }
            }
            if self.parts[0].kind == 20 {
                let insects = read::<u32>(tables, 268);
                if self.insect == 0
                    || insects == 0
                    || read::<u32>(insects, 108) == 0
                    || gu!(0x13f518, tables, u32::from(self.insect)) == 0
                {
                    return Err(State::Invalid);
                }
            }
        }
        Ok(())
    }

    unsafe fn check(&self, base: u32) -> Result<Option<records::DisplayEquipment>, State> {
        unsafe { self.validate_parts(base, None)? };
        if self.registered == 0 {
            return Ok(None);
        }
        let item =
            models::display(self.visible[0].handle, self.registered, 0).ok_or(State::Invalid)?;
        // Display identities follow E175C and 276478. They do not use the title
        // screen's request hook or the shop's global PREVIEW fallback. Have both
        // meshes ready for 307F18 before handing the new outfit to the engine.
        for index in 0..=usize::from(item.definition.offhand.is_some()) {
            let mesh = item.definition.part_model(index).ok_or(State::Invalid)?;
            // Same tickets as model::request_mesh, preserving Missing vs Pending.
            for (ty, path) in [(0x2124df0, mesh.archive), (0x21251c8, mesh.model)] {
                match resource::request_async(ty, path) {
                    resource::Load::Ready(_) => {}
                    resource::Load::Pending => return Err(State::Loading),
                    resource::Load::Missing => return Err(State::Invalid),
                }
            }
        }
        Ok(Some(item))
    }

    unsafe fn stage(&self, viewer: u32, base: u32, display: Option<records::DisplayEquipment>) {
        let eq = viewer + OUTFIT;
        unsafe {
            // 4AFF78 copies face, hair, sex and colours from the actual hunter.
            // 26E600 also copies the actor back-reference. Detach *before* any
            // record changes. E15F4 clears all seven box indices and art slots.
            gu!(0x4aff78, viewer, base, 0);
            gu!(0x26fd98, eq);
            set(eq, 1296, 0u32);
            gu!(0xe15f4, eq + 4);
            self.write_parts(eq);
            records::remember(eq, display);
        }
    }

    unsafe fn write_parts(&self, eq: u32) {
        unsafe {
            for i in 0..7 {
                let record = eq + 24 + i * 44;
                let part = self
                    .parts
                    .get(i as usize)
                    .copied()
                    .unwrap_or(Part { kind: 6, row: 0 });
                // Keep GU's vtable and the destination-owned +40 allocation.
                // Both 13F03C (weapon) and 13F060 (armour) accept the visible
                // row in +6 when +8 is zero. No need for a private combat table.
                gu!(0xdac14, record);
                set(record, 4, part.kind);
                set(record, 6, part.row);
            }
            models::bind(eq, self.visible);
            set(eq, 1236, (self.parts[0].kind - 7) as u8);
            match self.parts[0].kind {
                11 | 13 => set(eq, 40, self.mods),
                20 => {
                    // GU 4AF8AC uses the weapon's stock insect parameters for
                    // the preview and replaces only the selected model ID.
                    gu!(0xdd7f4, eq + 24);
                    gu!(0xdcba8, eq + 24, u32::from(self.insect));
                }
                _ => {}
            }
        }
    }
}

/// GU has already populated the slot's own face, sex and colours. Validate
/// before changing any record. The title viewer requests registered meshes
/// through its existing Title identity, without starting a fitting room.
pub(crate) unsafe fn title(eq: u32, outfit: &Outfit) -> Result<Option<records::Identity>, State> {
    let view = &outfit.view;
    let look = Look::from(outfit).ok_or(State::Invalid)?;
    unsafe { look.validate_parts(eq, Some(view))? };
    let weapon = (look.registered != 0).then_some(StoredWeapon {
        equipment: look.registered,
        upgrade: if view.weapon.registered_look == 0 {
            view.weapon.upgrade
        } else {
            0
        },
        decorations: [0; 3],
        parameters: None,
    });
    let identity = match weapon {
        Some(item) if look.visible[0].handle != 0 => Some(records::Identity::Display(
            models::display(look.visible[0].handle, item.equipment, item.upgrade)
                .ok_or(State::Invalid)?,
        )),
        _ => weapon.map(records::Identity::Title),
    };
    unsafe { look.write_parts(eq) };
    Ok(identity)
}

struct Viewer {
    host: Host,
    manager: u32,
    renderer: u32,
    tables: u32,
    viewer: u32,
    camera: u32,
    actor: u32,
    original_kind: u32,
    pitch: f32,
    backdrop: Option<u32>,
    look: Look,
}

unsafe fn mannequin(manager: u32, actor: u32) -> bool {
    unsafe {
        actor != 0
            && read::<u32>(actor, 5064) == 2
            && read::<u32>(actor, 5068) & 8 == 0
            && inventory::actor_equipment(actor) == manager + SCRATCH
            && read::<u32>(manager + SCRATCH, 1292) == actor
    }
}

impl Viewer {
    // 789E50 translates held stick directions, not button edges. Let GU
    // rotate the preview actor and carry its yaw across equipment changes.
    unsafe fn controls(&mut self) {
        let pad = global(0x188c670);
        let clock = global(0x188c56c);
        unsafe {
            if read::<u32>(self.viewer, 60) != 2 {
                return;
            }
            let held = if pad != 0 && clock != 0 {
                read::<u32>(pad, 27636)
            } else {
                0
            };
            let turn = match held & 0xa0000 {
                0x80000 => 0x10u32,
                0x20000 => 0x20,
                _ => 0,
            };
            set(self.viewer, 88, turn);
            // The full-body preset rewrites the camera every frame. Keep
            // elevation local to this viewer and leave the look-at point fixed.
            let direction = match held & 0x50000 {
                0x10000 => 1.,
                0x40000 => -1.,
                _ => return,
            };
            let dt = read::<f32>(clock, 104);
            if dt.is_finite() && dt > 0. {
                self.pitch = (self.pitch + direction * 2. * dt).clamp(-64., 64.);
            }
        }
    }

    /// 4ADF88 copies the current pose from viewer+240/+256 to the camera.
    /// For the full-body fitting, leave space for the header and controls.
    /// Start from GU's pose each time, including while model loading skips
    /// the camera update. Never change the preset or accumulate an offset.
    unsafe fn frame_body(&mut self) {
        unsafe {
            if self.backdrop.is_none() && read::<u32>(self.renderer, SUBSCENE + 84) == self.camera {
                self.backdrop = Some(read(self.renderer, BACKDROP));
                set(self.renderer, BACKDROP, CHARCOAL_RGBA);
            }
            if read::<u32>(self.viewer, 40) == 0 {
                // Preset 0 (4AC3BC): (0,85,220) looking at (0,85,0), 50°.
                set(
                    self.camera,
                    68,
                    read::<f32>(self.viewer, 244) + 5. + self.pitch,
                );
                set(self.camera, 72, read::<f32>(self.viewer, 248) + 60.);
                set(self.camera, 100, read::<f32>(self.viewer, 260) + 5.);
            }
        }
    }

    unsafe fn owns(&self, host: Host) -> bool {
        unsafe {
            self.host == host
                && global(HUNTERS) == self.manager
                && global(RENDERER) == self.renderer
                && self.camera != 0
                && read::<u32>(self.renderer, CAMERA) == self.camera
                && read::<u32>(self.manager, MANNEQUIN) == self.actor
                && mannequin(self.manager, self.actor)
                && host.viewer().is_some_and(|v| v == 0 || v == self.viewer)
                && read::<u32>(self.viewer, 4) == self.camera
                && read::<u32>(self.viewer, 36) == FULL_BODY
                && read::<u32>(self.viewer, 60) == 2
        }
    }

    unsafe fn start(
        host: Host,
        base: u32,
        look: Look,
        display: Option<records::DisplayEquipment>,
    ) -> Result<Self, State> {
        let manager = global(HUNTERS);
        let renderer = global(RENDERER);
        let borrowed = unsafe { host.viewer() }.ok_or(State::Unavailable)?;
        if manager == 0 || renderer == 0 || global(0x2126f48) == 0 {
            return Err(State::Unavailable);
        }
        unsafe {
            let actor = read::<u32>(manager, MANNEQUIN);
            if read::<u32>(renderer, CAMERA) != 0
                || (actor != 0
                    && (borrowed == 0
                        || read::<u32>(borrowed, 44) != 1
                        || !mannequin(manager, actor)
                        || read::<u8>(actor, 5230) != 0))
            {
                return Err(State::Busy);
            }
            let (viewer, original_kind) = if borrowed == 0 {
                let ptr = gu!(0x4ab984, 1680, 16);
                if ptr == 0 {
                    return Err(State::Unavailable);
                }
                (gu!(0x4ab9c0, ptr), 0)
            } else {
                // Only take the unused human viewer at the counter root. Never
                // interrupt an existing trade, weapon-only display or Palico.
                // 4ABD14 seeds +72 from 162B980[mode-1] even before an
                // item is selected. Mode 3 has category 8 and row zero.
                let kind = read::<u32>(borrowed, 72);
                if read::<u32>(borrowed, 36) != 3
                    || read::<u32>(borrowed, 60) != 0
                    || !matches!(kind, 0 | 8)
                    || read::<u32>(borrowed, 76) != 0
                    || read::<u32>(borrowed, 120) != 0
                    || !live_camera(borrowed)
                {
                    return Err(State::Busy);
                }
                (borrowed, kind)
            };
            set(viewer, 36, FULL_BODY);
            set(viewer, 72, 0u32);
            look.stage(viewer, base, display);
            if borrowed == 0 {
                // 4ABD14 prebuilds a hidden model from manager+12508. Seed it
                // first so it cannot display a prior save slot or a stale guest.
                gu!(0x274488, manager, viewer + OUTFIT);
                gu!(0x4abd14, viewer);
                if !live_camera(viewer) {
                    gu!(0x4abce0, viewer);
                    clear_outfit(manager + SCRATCH);
                    return Err(State::Unavailable);
                }
            }
            set(viewer, 60, 1u32);
            Ok(Self {
                host,
                manager,
                renderer,
                tables: global(0x1856b18),
                viewer,
                camera: read(viewer, 4),
                actor,
                original_kind,
                pitch: 0.,
                backdrop: None,
                look,
            })
        }
    }
}

#[derive(Default)]
#[must_use = "Close the native viewer before handing the controller back to GU"]
pub(crate) struct Preview(Option<Viewer>);

impl Preview {
    /// # Safety
    /// The menu must own this live GU controller exclusively for the frame.
    /// Facilities must be at their initial root, outside any trade catalogue.
    pub(crate) unsafe fn frame(&mut self, host: Host, candidate: Option<&Outfit>) -> State {
        if !mhgu_sdk::service::on_game_thread() {
            return State::Unavailable;
        }
        if self.0.as_ref().is_some_and(|v| v.host != host) {
            return State::Busy;
        }
        let state = unsafe { self.update(host, candidate) };
        if matches!(state, State::Invalid | State::Unavailable) {
            unsafe { self.close(host) };
        }
        state
    }

    unsafe fn update(&mut self, host: Host, candidate: Option<&Outfit>) -> State {
        if self.0.as_ref().is_some_and(|v| {
            !unsafe { v.owns(host) && live_camera(v.viewer) } || v.tables != global(0x1856b18)
        }) || !available()
            || unsafe { host.viewer() }.is_none()
        {
            return State::Unavailable;
        }
        let local = unsafe { local_hunter() };
        let source = quest_equipment::source(unsafe { inventory::actor_equipment(local) });
        let slot = unsafe { read::<u32>(global(0x188ca48), 48) };
        let Some(committed) = selected(slot, source).filter(|_| {
            local != 0
                && unsafe { read::<u32>(local, 5064) == 1 && read::<u32>(local, 5068) & 8 == 0 }
        }) else {
            return State::Unavailable;
        };
        let Some(look) = Look::from(candidate.unwrap_or(&Outfit {
            view: committed.view,
            models: committed.models,
        })) else {
            return State::Invalid;
        };
        unsafe {
            if self.0.as_ref().is_none_or(|v| v.look != look) {
                let display = match look.check(source) {
                    Ok(display) => display,
                    Err(state) => return state,
                };
                if let Some(active) = &mut self.0 {
                    look.stage(active.viewer, source, display);
                    active.look = look;
                } else {
                    self.0 = match Viewer::start(host, source, look, display) {
                        Ok(viewer) => Some(viewer),
                        Err(state) => return state,
                    };
                }
            }
            let Some(active) = &mut self.0 else {
                return State::Unavailable;
            };
            active.controls();
            // 4AE714 queues only the latest request while the prior actor loads.
            gu!(0x4ad0e8, active.viewer);
            active.actor = read(active.manager, MANNEQUIN);
            if !active.owns(host) {
                return State::Unavailable;
            }
            active.frame_body();
            if read::<u32>(active.viewer, 120) & 0x101 != 0 {
                State::Loading
            } else {
                State::Applied
            }
        }
    }

    /// # Safety
    /// Same live controller as frame, before GU's exit phase or destructor.
    /// 4ABAE0 unconditionally drops the singleton camera and actor, so never
    /// invoke it against a replacement scene, even during forced teardown.
    pub(crate) unsafe fn close(&mut self, host: Host) -> bool {
        let Some(active) = &self.0 else {
            return true;
        };
        if !mhgu_sdk::service::on_game_thread() || active.host != host {
            return false;
        }
        if !unsafe { active.owns(host) } {
            // The controller may already have destroyed its viewer. Retire the
            // identity without dereferencing it or tearing down the next scene.
            self.0 = None;
            return false;
        }
        unsafe {
            let viewer = active.viewer;
            if let Some(color) = active.backdrop
                && read::<u32>(active.renderer, SUBSCENE + 84) == active.camera
            {
                set(active.renderer, BACKDROP, color);
            }
            set(viewer, 88, 0u32);
            if matches!(host, Host::Box(_)) {
                gu!(0x4abce0, viewer);
                clear_outfit(active.manager + SCRATCH);
            } else {
                // Hand the initialized camera and lights back to their owner.
                // Reapply the unmodified pose before leaving mode 2.
                gu!(0x4adf88, viewer);
                set(viewer, 36, 3u32);
                set(viewer, 72, active.original_kind);
                gu!(0x4af894, viewer);
                gu!(0x4ad0e8, viewer);
                set(viewer, 120, 0u32);
                set(viewer, 54, 0u8);
                // Repopulate from GU only when its source still exists.
                if available() && global(0x1856b18) == active.tables {
                    gu!(0x4ac7e8, viewer);
                } else {
                    clear_outfit(viewer + OUTFIT);
                    clear_outfit(active.manager + SCRATCH);
                }
            }
        }
        self.0 = None;
        true
    }
}
