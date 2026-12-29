use super::*;
use weapon::offhand::Attribute;

pub(super) fn project(attr: &Attribute, loadout: &mut host::Loadout) -> Result<()> {
    let (id, _) = crate::game::ATTRIBUTES
        .iter()
        .find(|(_, key)| *key == attr.stat)
        .ok_or("无效副手属性")?;
    loadout.weapon.extra = id.id();
    loadout.weapon.level.element_value2_or_extra = attr.amount;
    loadout.elements[1] = i16::from(id.id());
    loadout.amounts[1] = attr.amount;
    Ok(())
}

pub(super) fn rows(out: &mut Vec<Row>, attr: &Attribute, previous: Option<&Attribute>) {
    let label = format!("副手{}", crate::menu::stat_name(&attr.stat));
    if let Some(old) = previous
        && old.stat != attr.stat
    {
        out.push(Row::change(
            format!("副手{}", crate::menu::stat_name(&old.stat)),
            old.amount,
            "—",
        ));
        out.push(Row::change(label, "—", attr.amount));
    } else {
        entry(out, &label, attr.amount, previous.map(|v| v.amount));
    }
}
