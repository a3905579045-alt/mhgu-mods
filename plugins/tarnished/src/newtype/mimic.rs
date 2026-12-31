//! Mimic Tear owns its roll and name override. The host owns the editor.
use alloc::string::String;
use equipment_newtype_api::feature::{
    Model,
    ui::{Action, Effect, Ui},
};

#[cfg(target_arch = "arm")]
pub(super) extern "C" fn craft(
    model: &Model<'_>,
    out: &mut equipment_newtype_api::feature::Dispatch<'_>,
) {
    let models: alloc::vec::Vec<_> = model.options("model").collect();
    if models.is_empty() {
        return;
    }
    // GU zero-extends a 16-bit draw at 0x3F8350 (UXTH).
    let roll = unsafe { mhgu_sdk::scene::random_u32() } as u16;
    let index = ((u64::from(roll) * models.len() as u64) >> u16::BITS) as usize;
    out.set_string("model", Some(models[index]));
}

pub(super) struct Rename(String);

impl Action for Rename {
    type Msg = Self;
    const VALUE: &'static str = "name";

    fn view(model: &Model<'_>, ui: &mut Ui<Self>) {
        ui.text_input("武器赐名", model.get(Self::VALUE).unwrap_or_default())
            .max_length(12)
            .on_submit(Rename);
    }

    fn update(model: &Model<'_>, Rename(text): Self) -> Effect {
        let name = text.trim();
        let value = (Some(name) != model.get("base.name")).then(|| name.into());
        Effect::SetString(Self::VALUE, value)
    }
}
