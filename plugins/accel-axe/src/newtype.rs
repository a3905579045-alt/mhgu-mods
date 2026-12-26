use equipment_newtype_api::{
    Percent,
    panel::{self, Region},
};

pub(super) const COST: Percent = Percent::new(*b"AXCT", "油耗");
pub(super) const REGEN: Percent = Percent::new(*b"AXRG", "回油");

pub(super) fn register() {
    panel::register(c"accel_axe:booster", panel::SUMMARY, c"", draw);
}

extern "C" fn draw(area: &mut Region<'_>) {
    area.percent_pair(COST, REGEN);
}
