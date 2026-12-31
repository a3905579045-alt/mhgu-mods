//! Messages stay in the content plugin. Only the resulting request crosses the NRO boundary.
use super::{Dispatch, Hook, Model, Text};
use alloc::string::String;
use core::ffi::CStr;

/// An equipment action owns its messages. The host owns the input session.
pub trait Action {
    type Msg;
    /// Optional read-only attribute shown beside the customization entry.
    const VALUE: &'static str = "";

    fn view(model: &Model<'_>, ui: &mut Ui<Self::Msg>);
    fn update(model: &Model<'_>, msg: Self::Msg) -> Effect;
}

pub enum Effect {
    SetString(&'static str, Option<String>),
    Close,
    None,
}

pub fn action<A: Action>(id: u32, label: &'static CStr) -> Hook {
    Hook::Action {
        id,
        label: Text::new(label.to_str().ok()),
        render: render::<A>,
    }
}

pub fn augment<A: Action>(id: u32, label: &'static CStr) -> Hook {
    Hook::Augment {
        id,
        label: Text::new(label.to_str().ok()),
        binding: const {
            &Binding {
                value: Text::literal(A::VALUE),
                render: render::<A>,
            }
        },
    }
}

/// The first activated control owns this frame's message.
pub struct Ui<Msg> {
    pub id: u64,
    pub confirm: bool,
    pub alternate: bool,
    input: Option<String>,
    event: Option<Event<Msg>>,
}

enum Event<Msg> {
    Submit(Msg),
    Keyboard(String, String, u16),
}

impl<Msg> Ui<Msg> {
    /// Open the same single-field editor as preset naming. The next submission
    /// is delivered once. Cancelling closes the action without a message.
    pub fn text_input<'a>(&'a mut self, title: &'a str, initial: &'a str) -> TextInput<'a, Msg> {
        TextInput {
            ui: self,
            title,
            initial,
            limit: 26,
        }
    }

    pub fn send(&mut self, msg: Msg) {
        self.event.get_or_insert(Event::Submit(msg));
    }

    #[cfg(all(target_arch = "arm", target_endian = "little"))]
    pub fn label(&self, text: &str) {
        forge::imgui::text(text);
    }

    #[cfg(all(target_arch = "arm", target_endian = "little"))]
    pub fn button(&mut self, label: &CStr) -> Button<'_, Msg> {
        let pressed = forge::imgui::button(label, Default::default());
        Button { ui: self, pressed }
    }
}

#[must_use]
pub struct Button<'a, Msg> {
    ui: &'a mut Ui<Msg>,
    pressed: bool,
}

impl<Msg> Button<'_, Msg> {
    pub fn on_click(self, msg: Msg) {
        if self.pressed {
            self.ui.send(msg);
        }
    }
}

#[must_use]
pub struct TextInput<'a, Msg> {
    ui: &'a mut Ui<Msg>,
    title: &'a str,
    initial: &'a str,
    limit: u16,
}

impl<Msg> TextInput<'_, Msg> {
    pub fn max_length(mut self, units: u16) -> Self {
        self.limit = units;
        self
    }

    pub fn on_submit(self, submit: impl FnOnce(String) -> Msg) {
        if self.ui.event.is_none() {
            self.ui.event = Some(match self.ui.input.take() {
                Some(text) => Event::Submit(submit(text)),
                None => Event::Keyboard(self.title.into(), self.initial.into(), self.limit),
            });
        }
    }
}

// Keep the same descriptor stride for existing Craft and Action clients.
#[doc(hidden)]
#[repr(C)]
pub struct Binding {
    pub value: Text<'static>,
    pub render: Render,
}

#[doc(hidden)]
pub type Render = extern "C" fn(&Model<'_>, &Frame<'_>, &mut Dispatch<'_>);

#[doc(hidden)]
#[repr(C)]
pub struct Frame<'a> {
    id: u64,
    confirm: bool,
    alternate: bool,
    input: Text<'a>,
}

impl<'a> Frame<'a> {
    pub fn new(id: u64, confirm: bool, alternate: bool, input: Option<&'a str>) -> Self {
        Self {
            id,
            confirm,
            alternate,
            input: Text::new(input),
        }
    }
}

extern "C" fn render<A: Action>(model: &Model<'_>, frame: &Frame<'_>, out: &mut Dispatch<'_>) {
    let mut ui = Ui {
        id: frame.id,
        confirm: frame.confirm,
        alternate: frame.alternate,
        input: frame.input.get().map(String::from),
        event: None,
    };
    A::view(model, &mut ui);
    match ui.event {
        Some(Event::Keyboard(title, initial, limit)) => out.keyboard(&title, &initial, limit),
        Some(Event::Submit(msg)) => match A::update(model, msg) {
            Effect::SetString(key, value) => out.set_string(key, value.as_deref()),
            Effect::Close => out.close(),
            Effect::None => {}
        },
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_control_dispatches() {
        let mut ui = Ui {
            id: 1,
            confirm: true,
            alternate: false,
            input: None,
            event: None,
        };
        Button {
            ui: &mut ui,
            pressed: false,
        }
        .on_click(0);
        Button {
            ui: &mut ui,
            pressed: true,
        }
        .on_click(1);
        ui.send(2);
        ui.text_input("Title", "").on_submit(|_| 3);
        assert!(matches!(ui.event, Some(Event::Submit(1))));
    }
}
