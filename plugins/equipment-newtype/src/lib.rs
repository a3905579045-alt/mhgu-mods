#![cfg_attr(all(target_arch = "arm", target_endian = "little"), no_std)]
#![cfg_attr(all(target_arch = "arm", target_endian = "little"), feature(linkage))]
extern crate alloc;

// Extra 60 Hz frames by level, shared by equipment, Resuscitate and Bubbly Dance.
#[cfg(any(test, all(target_arch = "arm", target_endian = "little")))]
const EVADE_WINDOW_FRAMES: [u8; 6] = [0, 2, 4, 6, 9, 12];

#[cfg(any(test, all(target_arch = "arm", target_endian = "little")))]
mod series;

#[cfg(all(target_arch = "arm", target_endian = "little"))]
mod combat;
#[cfg(any(test, all(target_arch = "arm", target_endian = "little")))]
mod extensions;
#[cfg(all(target_arch = "arm", target_endian = "little"))]
mod features;
#[cfg(all(target_arch = "arm", target_endian = "little"))]
mod font;
#[cfg(all(target_arch = "arm", target_endian = "little"))]
mod game;
#[cfg(all(target_arch = "arm", target_endian = "little"))]
mod menu;
#[cfg(all(target_arch = "arm", target_endian = "little"))]
mod skills;
#[cfg(all(target_arch = "arm", target_endian = "little"))]
mod storage;
#[cfg(all(target_arch = "arm", target_endian = "little"))]
mod worker;

#[cfg(all(target_arch = "arm", target_endian = "little"))]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
mod entry {
    mod preload;
    use super::{combat, game, menu, storage};
    use alloc::{string::String, sync::Arc};
    use equipment_newtype_api as api;
    use equipment_newtype_core::{
        Result,
        character::System,
        content::Catalog,
        pack::{LIMIT, Pack, Registry},
        profile::{self, EquipmentSnapshot},
        save::preview::Preview,
        session::Session,
    };
    use forge::log::prelude::error;
    use menu::panels::{Model, Msg, overlay};
    use mhgu_sdk::{equipment_session as host, sync::Shared};

    struct Runtime {
        registry: Option<Registry>,
        definitions: Option<Arc<Catalog>>,
        session: Option<Session>,
        storage: storage::Storage,
        panels: Model,
        menus_enabled: bool,
        blocked: Option<String>,
        combat: combat::Combat,
    }
    static STATE: Shared<Option<Runtime>> = Shared::new(None);

    #[forge::entry]
    fn start() {
        mhgu_sdk::scene::when_ready(ready);
    }

    #[forge::imgui_free_render]
    fn render_equipment() {
        overlay::draw();
    }

    #[forge::imgui_render]
    fn settings() {
        overlay::settings();
    }

    extern "C" fn ready() {
        if let Err(reason) = initialize() {
            error!("equipment-newtype: {reason}");
        }
    }

    fn initialize() -> Result<()> {
        let inputs = preload::Inputs::read()?;
        let runtime = Runtime {
            registry: None,
            definitions: None,
            session: None,
            storage: storage::Storage::default(),
            panels: Model::default(),
            menus_enabled: false,
            blocked: None,
            combat: combat::Combat::default(),
        };
        STATE.with(|s| *s = Some(runtime));
        let listener = host::Listener {
            size: size_of::<host::Listener>() as u32,
            character,
            menu: page,
            battle,
        };
        let profile = host::Profile {
            tag: profile::TAG,
            snapshot: publish_outfit,
            inspect,
            support: Some(support),
        };
        if !host::register_online_with_options(
            listener,
            profile,
            c"equipment-newtype",
            c"json.zst",
            host::OnlineOptions {
                preview: None,
                title_outfit: Some(title),
                peer_models: Some(peer_models),
                ready: Some(preload::ready),
                battle_support: Some(battle_support),
                reactions: Some(crate::skills::condition::reactions),
            },
        ) {
            return Err("equipment provider already registered".into());
        }
        let enabled = host::enable_menus();
        STATE.with(|s| {
            if let Some(runtime) = s {
                runtime.menus_enabled = enabled;
            }
        });
        inputs.start()
    }

    fn publish(registry: Registry) -> Result<()> {
        // Publish without holding STATE. Draining the startup queue calls
        // register, register_panel and presentation on this same thread.
        STATE
            .with(|s| s.as_mut().map(|runtime| runtime.registry = Some(registry)))
            .ok_or("equipment provider unavailable")?;
        static SERVICE: api::ExtendedService = api::ExtendedService {
            base: api::Service {
                size: size_of::<api::ExtendedService>() as u32,
                register,
                snapshot,
                presentation,
            },
            hooks: register_hooks,
            hook_size: size_of::<api::feature::Hook>() as u32,
        };
        // Publish drawing before RegistryV1 drains clients loaded before us.
        static PANELS: api::panel::ExtendedService = api::panel::ExtendedService {
            base: api::panel::Service {
                size: size_of::<api::panel::ExtendedService>() as u32,
                register: register_panel,
            },
            region_size: size_of::<api::panel::Region<'static>>() as u32,
        };
        if !unsafe { api::panel::publish(&PANELS) } {
            error!("Newtype weapon panel service unavailable");
        }
        if !unsafe { api::publish(&SERVICE) } {
            return Err("duplicate equipment service".into());
        }
        Ok(())
    }

    unsafe fn extend(
        id: *const core::ffi::c_char,
        add: impl FnOnce(&mut super::extensions::Extensions, &str) -> bool,
    ) -> bool {
        if id.is_null() {
            return false;
        }
        let Ok(key) = unsafe { core::ffi::CStr::from_ptr(id) }.to_str() else {
            return false;
        };
        STATE
            .try_with(|s| {
                s.as_mut().is_some_and(|r| {
                    r.registry.is_some() && add(&mut r.panels.game.extensions, key)
                })
            })
            .unwrap_or(false)
    }

    unsafe extern "C" fn register_hooks(
        id: *const core::ffi::c_char,
        hooks: *const api::feature::Hook,
        count: u32,
    ) -> bool {
        if hooks.is_null()
            || count == 0
            || count as usize > isize::MAX as usize / size_of::<api::feature::Hook>()
        {
            return false;
        }
        let hooks = unsafe { core::slice::from_raw_parts(hooks, count as usize) };
        unsafe { extend(id, |ext, key| ext.register(key, hooks)) }
    }

    unsafe extern "C" fn register_panel(
        id: *const core::ffi::c_char,
        positions: u32,
        title: *const core::ffi::c_char,
        draw: api::panel::Draw,
    ) -> bool {
        if title.is_null() {
            return false;
        }
        let Ok(title) = unsafe { core::ffi::CStr::from_ptr(title) }.to_str() else {
            return false;
        };
        unsafe {
            extend(id, |ext, key| {
                ext.register_panel(key, positions, title, draw)
            })
        }
    }

    unsafe extern "C" fn presentation(desc: *const api::Presentation) -> bool {
        STATE
            .try_with(|s| {
                s.as_mut()
                    .is_some_and(|r| r.registry.is_some() && unsafe { r.combat.register(desc) })
            })
            .unwrap_or(false)
    }

    unsafe extern "C" fn battle(event: u32, actor: u32, reply: *mut host::BattleReply) -> bool {
        let Some(reply) = (unsafe { reply.as_mut() }) else {
            return false;
        };
        STATE
            .try_with(|s| {
                let runtime = s.as_mut()?;
                runtime
                    .combat
                    .dispatch(
                        event,
                        actor,
                        reply,
                        runtime.session.as_ref()?.snapshot()?,
                        runtime.definitions.as_deref()?,
                    )
                    .then_some(())
            })
            .flatten()
            .is_some()
    }

    unsafe extern "C" fn register(ptr: *const u8, len: u32) -> bool {
        if ptr.is_null() || len as usize > LIMIT {
            return false;
        }
        let bytes = unsafe { core::slice::from_raw_parts(ptr, len as usize) };
        STATE.with(|s| {
            let Some(registry) = s.as_mut().and_then(|r| r.registry.as_mut()) else {
                return false;
            };
            match Pack::read(bytes).and_then(|p| registry.register(p)) {
                Ok(_) => true,
                Err(reason) => {
                    error!("equipment-newtype: {reason}");
                    false
                }
            }
        })
    }

    unsafe extern "C" fn snapshot(out: *mut api::Snapshot, size: u32) -> bool {
        if out.is_null() || size < size_of::<api::Snapshot>() as u32 {
            return false;
        }
        STATE
            .try_with(|s| {
                let session = s.as_ref()?.session.as_ref()?;
                let snapshot = game::public_snapshot(session);
                unsafe {
                    out.write(snapshot);
                }
                Some(())
            })
            .flatten()
            .is_some()
    }

    unsafe extern "C" fn publish_outfit(ctx: *mut (), sink: host::Sink) {
        let bytes = STATE.try_with(|s| {
            let session = s.as_mut()?.session.as_mut()?;
            EquipmentSnapshot::capture(session)?.encode()
        });
        if let Some(Some(bytes)) = bytes {
            unsafe { sink(ctx, bytes.as_ptr(), bytes.len() as u32) };
        }
    }

    unsafe extern "C" fn peer_models(data: *const u8, len: u32) -> host::Models {
        let mut result = host::Models::default();
        let Some(catalog) = STATE
            .try_with(|s| s.as_ref()?.definitions.clone())
            .flatten()
        else {
            return result;
        };
        let Some(outfit) =
            EquipmentSnapshot::decode(unsafe { core::slice::from_raw_parts(data, len as usize) })
        else {
            return result;
        };
        result.isolate_traits = true;
        for (slot, item) in outfit.equipment {
            let Some(base) = catalog
                .equipment
                .get(&item.equipment)
                .filter(|d| d.slot == slot)
            else {
                continue;
            };
            if slot == equipment_newtype_core::character::Slot::Weapon
                && let Some(m) = base.model.filter(|m| m.registered)
            {
                result.weapon = m.resource;
            }
            let shown = item
                .appearance
                .as_ref()
                .and_then(|key| catalog.equipment.get(key))
                .filter(|skin| base.can_wear_appearance(skin))
                .unwrap_or(base);
            if let Some(model) = shown.model {
                crate::game::visible_model(&mut result, slot as usize, model);
            }
        }
        result
    }

    unsafe extern "C" fn support(
        data: *const u8,
        len: u32,
        slot: u32,
    ) -> mhgu_sdk::equipment::modifiers::Support {
        unsafe { battle_support(data, len, slot) }.base
    }

    unsafe extern "C" fn battle_support(
        data: *const u8,
        len: u32,
        slot: u32,
    ) -> host::BattleSupport {
        let bytes = unsafe { core::slice::from_raw_parts(data, len as usize) };
        let Some(outfit) = EquipmentSnapshot::decode(bytes) else {
            return Default::default();
        };
        let mut effects = crate::skills::support(&outfit);
        let catalog = STATE
            .try_with(|s| s.as_ref()?.definitions.clone())
            .flatten();
        if let Some(catalog) = catalog {
            crate::series::peer::bind(slot as usize, &outfit, &catalog, &mut effects.base);
        }
        effects
    }

    unsafe extern "C" fn inspect(
        member: *const host::PeerEquipment,
        keys: u32,
        data: *const u8,
        len: u32,
    ) -> bool {
        STATE
            .try_with(|s| {
                let runtime = s.as_mut()?;
                if member.is_null() || !runtime.menus_enabled || !overlay::ready() {
                    runtime.panels.close_peer();
                    return None;
                }
                let member = unsafe { &*member };
                let bytes = unsafe { core::slice::from_raw_parts(data, len as usize) };
                let catalog = runtime.definitions.as_deref()?;
                Some(runtime.panels.inspect(catalog, member, keys, bytes))
            })
            .flatten()
            .unwrap_or(false)
    }

    unsafe extern "C" fn title(
        _slot: u32,
        id: u64,
        len: u32,
        ctx: *const (),
        read: host::ReadRange,
        out: *mut host::Outfit,
    ) -> bool {
        let Some(out) = (unsafe { out.as_mut() }) else {
            return false;
        };
        let Some(preview) = Preview::read(len as usize, id, |offset, bytes| unsafe {
            read(ctx, offset as u32, bytes.as_mut_ptr(), bytes.len() as u32)
        }) else {
            return false;
        };
        let catalog = STATE.try_with(|s| s.as_mut()?.catalog().ok()).flatten();
        let Some(view) = catalog
            .and_then(|c| preview.resolve(c))
            .and_then(|s| game::title(&s).ok())
        else {
            return false;
        };
        *out = view;
        true
    }

    impl Runtime {
        fn catalog(&mut self) -> Result<Arc<Catalog>> {
            // Registration closes at the first bind, including when it fails.
            if let Some(registry) = self.registry.take() {
                self.definitions = Some(game::bind_models(registry.bind()?));
            }
            self.definitions
                .clone()
                .ok_or_else(|| "invalid equipment catalog".into())
        }

        fn load(&mut self, slot: u32, id: u64) -> Result<()> {
            self.session = None;
            self.panels.reset();
            overlay::hide();
            self.storage = storage::Storage::default();
            if id == 0 {
                return Err("no guild card identity".into());
            }
            let mut session = storage::load(self.catalog()?, slot, id)?;
            if let Some(current) = session.snapshot()
                && let Err(reason) = game::activate(Some(current))
            {
                session.fallback(reason);
            }
            if let Some(reason) = session.unavailable() {
                error!("equipment-newtype: {reason}");
            }
            self.session = Some(session);
            Ok(())
        }
    }

    extern "C" fn character(event: u32, slot: u32, id: u64) {
        if event == host::LOAD {
            // Older V3 hosts do not poll preparation before LOAD.
            preload::finish();
        }
        STATE.with(|s| {
            let Some(runtime) = s.as_mut() else {
                return;
            };
            let result = if event == host::LOAD {
                let result = runtime.load(slot, id);
                runtime.blocked = result.as_ref().err().cloned();
                result
            } else if let Some(session) = &mut runtime.session {
                runtime.storage.event(event, slot, session)
            } else {
                return;
            };
            if let Err(reason) = result {
                error!("equipment-newtype: slot {slot}: {reason}");
            }
        });
    }

    unsafe extern "C" fn page(event: u32, input: u32, flags: u32, page: *mut host::Page) -> u32 {
        let Some(page) = (unsafe { page.as_mut() }) else {
            return host::PASS;
        };
        let mut rename = None;
        let reply = STATE.with(|state| {
            let Some(runtime) = state.as_mut() else {
                return host::PASS;
            };
            if event == host::ENTRY {
                if runtime.session.is_none() && runtime.blocked.is_none() {
                    return host::PASS;
                }
                page.push(menu::SWITCH_LABEL);
                return host::DISPLAY;
            }
            if event == host::CLOSED {
                if let Some(session) = &mut runtime.session {
                    runtime.panels.close(session);
                }
                overlay::hide();
                return host::PASS;
            }
            let ready = runtime.menus_enabled && overlay::ready();
            let (Some(session), Some(catalog)) = (&mut runtime.session, &runtime.definitions)
            else {
                if runtime.blocked.is_some() && matches!(event, host::OPEN | host::INPUT) {
                    return menu::warning(
                        page,
                        ready,
                        input,
                        false,
                        "Newtype 无法读取",
                        "原档已保留，请检查模组与存档",
                    );
                }
                return host::PASS;
            };
            let panels = &mut runtime.panels;
            let newtype = session.active() == System::Newtype;
            let scene = panels.in_scene(event);
            if !newtype && (scene || event == host::ROOT) {
                panels.close(session);
                return host::PASS;
            }
            // Never trade or switch while GU still owns an unfinished save.
            if runtime.storage.must_retry() {
                panels.close(session);
                if scene {
                    return host::PASS;
                }
                return menu::warning(
                    page,
                    ready,
                    input,
                    newtype,
                    "装备保存未完成",
                    "请再次正常保存",
                );
            }
            if !ready {
                // Drop the input that belonged to a disappearing overlay.
                let lost = panels.open();
                panels.close(session);
                if scene {
                    return if lost && input != 0 {
                        host::DISMISS
                    } else {
                        host::PASS
                    };
                }
                return menu::unavailable(session, if lost { 0 } else { input }, flags, page);
            }
            // If rendering resumed on a native notice, start a fresh panel.
            // The dismiss/confirm edge from that notice cannot submit a command.
            let event = if event == host::INPUT && !panels.open() {
                if newtype { host::ROOT } else { host::OPEN }
            } else {
                event
            };
            let reply = panels.input(session, catalog, event, input, flags);
            rename = panels.take_rename();
            reply
        });
        if let Some((title, limit, initial, revision)) = rename {
            // The system keyboard owns the display and input while open. Never
            // block a game or rendering callback behind the runtime lock.
            overlay::hide();
            let value = mhgu_sdk::keyboard::edit(&title, &initial, limit);
            STATE.with(|s| {
                if let Some(r) = s.as_mut()
                    && let (Some(session), Some(catalog)) = (&mut r.session, &r.definitions)
                {
                    r.panels
                        .dispatch(Msg::Text(revision, value), session, catalog);
                }
            });
        }
        reply
    }
}
