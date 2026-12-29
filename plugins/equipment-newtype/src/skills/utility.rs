//! Item and field effects that do not correspond to a whole GU skill.
use equipment_newtype_core::loadout::Snapshot;
use mhgu_sdk::equipment::modifiers::{
    Modifiers,
    utility::{ACCOUNT, BONE, MINING, Params, Sharing},
};

pub(super) fn project(s: &Snapshot, out: &mut Modifiers) {
    let level = |id| s.level(id) as u8;
    let enabled = |id| u8::from(s.level(id) != 0);
    let insects = level("entomologist");
    let gather = enabled("master_gatherer");
    let botany = level("botanist");

    out.utility = Params {
        // The last tier and the exact 10% companion tier use GU 217 and 195.
        item_duration: match level("item_prolonger") {
            1 => 10,
            2 => 25,
            _ => 0,
        },
        companion_stats: match level("palico_rally") {
            1 => 5,
            3 => 15,
            4 => 20,
            5 => 25,
            _ => 0,
        },
        eating_time_cut: 10 * level("speed_eating").min(3),
        barrel_damage: 10 * level("bombardier").min(3),
        // The local cEquip already has GU 219/220. Only a peer needs to
        // restore that bit from the departure snapshot.
        sharing: Sharing {
            native_skill: 0,
            ..sharing(s.level("wide_range"), s.level("mushroomancer"))
        },
        strong_dung: enabled("dungmaster"),
        flash_radius: 30 * enabled("flash_pro"),
        paint_duration: 50 * enabled("scenthound"),
        // GU icon rows for plants, berries/seeds, insects and mushrooms.
        extra_drop_icons: [3, 8, 6, 1]
            .into_iter()
            .take(usize::from(botany))
            .fold(0, |mask, icon| mask | (1 << icon)),
        extra_nodes: match level("geologist") {
            1 => BONE,
            2 => BONE | ACCOUNT,
            3 => BONE | ACCOUNT | MINING,
            _ => 0,
        },
        intact_numerator: insects.min(3),
        intact_denominator: if insects != 0 { 3 } else { 0 },
        recognition_time_cut: 10 * level("stealth").min(3),
        small_aggro_cut: match level("intimidator") {
            1 => 30,
            2 => 60,
            3 => 100,
            _ => 0,
        },
        fishing: enabled("master_fisher"),
        grilling: enabled("bbq_master"),
        gather_speed: 25 * gather,
        gather_poise: gather,
    };
}

pub(super) fn sharing(share: u16, mushrooms: u16) -> Sharing {
    Sharing {
        native_skill: match share {
            1..=4 => 220,
            5 => 219,
            _ => 0,
        },
        // GU orders Blue, Nitro, Parashroom, Toadstool, Mopeshroom,
        // Exciteshroom and Dragon Toadstool consecutively from 292.
        edible_mushrooms: match mushrooms {
            1 => 0b000_1001,
            2 => 0b000_1111,
            3 => 0b111_1111,
            _ => 0,
        },
        // GU 220 generates the events for 1..4. GU 219 handles 5 unmodified.
        share_numerator: match share {
            1 | 2 => 1,
            3 | 4 => 2,
            _ => 0,
        },
        share_denominator: if (1..=4).contains(&share) { 3 } else { 0 },
        share_radius: match share {
            1 => 1500,
            2 | 3 => 2500,
            _ => 0,
        },
    }
}
