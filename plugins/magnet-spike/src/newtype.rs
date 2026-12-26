use equipment_newtype_api::{
    Percent,
    panel::{self, Region},
};

pub(super) const COST: Percent = Percent::new(*b"MGCT", "消耗");
pub(super) const REFILL: Percent = Percent::new(*b"MGRG", "回复");

pub(super) fn register() {
    panel::register(c"magnet_spike:magnetism", panel::SUMMARY, c"", draw);
}

extern "C" fn draw(area: &mut Region<'_>) {
    area.percent_pair(COST, REFILL);
}
