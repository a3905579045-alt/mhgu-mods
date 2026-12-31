//! One read-only selection. GU owns the roster and the lifetime of the selected player.
use super::*;
use equipment_newtype_core::{
    content::Model as EquipmentModel, profile::EquipmentSnapshot, weapon::Weapon,
};
use extensions::WeaponView;

pub(super) struct Peer {
    pub(super) member: host::PeerEquipment,
    bytes: Vec<u8>,
    snapshot: Option<EquipmentSnapshot>,
    weapon: Option<(EquipmentModel, Weapon)>,
    pub(super) skills: Vec<skills::SkillRow>,
    pub(super) part: usize,
    pub(super) page: usize,
    pub(super) skill: usize,
}

impl Model {
    pub(crate) fn close_peer(&mut self) {
        if self.peer.take().is_some() && !self.open() {
            overlay::hide();
        }
    }

    pub(crate) fn inspect(
        &mut self,
        catalog: &Catalog,
        member: &host::PeerEquipment,
        keys: u32,
        bytes: &[u8],
    ) -> bool {
        if self.open() {
            return false;
        }
        // Keep failed decodes too, until GU replaces the packet or changes focus.
        let changed = self
            .peer
            .as_ref()
            .is_none_or(|p| p.member.slot != member.slot || p.bytes != bytes);
        if changed {
            let mut snapshot = EquipmentSnapshot::decode(bytes);
            let weapon = snapshot.as_mut().and_then(|s| s.resolve_weapon(catalog));
            let skills = snapshot
                .as_ref()
                .map(|s| skills::peer_rows(catalog, s))
                .unwrap_or_default();
            self.peer = Some(Peer {
                member: *member,
                bytes: bytes.into(),
                snapshot,
                weapon,
                skills,
                part: 0,
                page: 0,
                skill: 0,
            });
        }
        let Some(peer) = &mut self.peer else {
            return false;
        };
        let Some(snapshot) = &peer.snapshot else {
            return false;
        };
        let input = keys & (LEFT | RIGHT | UP | DOWN | ZL | ZR);
        // GU can change a style, art or SP without changing the attachment.
        if !changed && peer.member == *member && input == 0 {
            overlay::touch();
            return true;
        }
        peer.member = *member;
        let view = peer.weapon.as_ref().map(|(model, weapon)| {
            let item = &snapshot.equipment[&Slot::Weapon];
            WeaponView {
                original: catalog.equipment_name(&item.equipment),
                name: item.name(catalog),
                model: *model,
                weapon,
                stats: &item.stats,
                features: &item.features,
                providers: &self.game.extensions,
            }
        });
        let (pages, weapon_count) =
            view.map_or((crate::features::Pages::None, 0), WeaponView::pages);
        let count = 2 + weapon_count;
        if !changed && input != 0 {
            let step = if input & (UP | LEFT | ZL) != 0 { -1 } else { 1 };
            if input & (UP | DOWN) != 0 {
                peer.part = circle(peer.part, step, SLOTS.len());
                peer.page = 1;
            } else if input & (LEFT | RIGHT) != 0 {
                peer.page = circle(peer.page, step, count);
            } else {
                peer.skill = circle(peer.skill, step, peer.skills.len());
            }
        }

        let canvas = ui::peer::draw(peer, snapshot, catalog, &self.icons, view, &pages, count);
        overlay::show(canvas, None);
        true
    }
}
