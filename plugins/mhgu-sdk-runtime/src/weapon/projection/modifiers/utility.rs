//! GU 1.4 item and field checks. Keep the adjustments at their original
//! call sites: a bonus to one use of a skill must not enable its other effects.
use super::{inline, local, resume, with_actor};
use crate::gu::{gu, read, set};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
use mhgu_sdk::equipment::modifiers::utility::Params;

fn params(actor: u32) -> Option<Params> {
    if actor == 0 || !mhgu_sdk::service::on_game_thread() {
        return None;
    }
    with_actor(actor, |m| m.utility)
}

fn factor(percent: u8) -> f32 {
    (100. + f32::from(percent)) / 100.
}

mod field;
mod hunt;
mod items;

// A peer's departure can enable receiving even before the local hunter
// selects a private loadout. Either order must install these sites just once.
pub(super) fn install_sharing(base: u32) {
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if !INSTALLED.swap(true, Relaxed) {
        items::install_sharing(base);
    }
}

pub(super) fn install(base: u32) {
    install_sharing(base);
    items::install(base);
    field::install(base);
    hunt::install(base);
}
