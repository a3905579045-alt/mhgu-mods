//! Feature callbacks run synchronously. No Rust allocation crosses an NRO boundary.
use core::{ffi::c_void, marker::PhantomData, ptr};

pub mod ui;

pub type Craft = extern "C" fn(&Model<'_>, &mut Dispatch<'_>);

/// Host copies all descriptors during startup. The registering NRO remains resident.
#[repr(C, u8)]
#[derive(Clone, Copy)]
pub enum Hook {
    Crafted(Craft),
    #[doc(hidden)]
    Action {
        id: u32,
        label: Text<'static>,
        render: ui::Render,
    },
    #[doc(hidden)]
    Augment {
        id: u32,
        label: Text<'static>,
        binding: &'static ui::Binding,
    },
}

// Existing NROs pass a slice of the old two-variant enum. Its aligned tag,
// action ID, string view and callback occupy five pointer-sized words.
const _: () = {
    assert!(size_of::<Hook>() == 5 * size_of::<usize>());
    assert!(align_of::<Hook>() == align_of::<usize>());
};

#[cfg(all(target_arch = "arm", target_endian = "little"))]
pub fn register(feature: &core::ffi::CStr, hooks: &[Hook]) -> bool {
    crate::runtime::register_hooks(feature, hooks)
}

#[repr(C)]
#[derive(Clone, Copy)]
#[doc(hidden)]
pub struct Text<'a> {
    ptr: *const u8,
    len: usize,
    borrow: PhantomData<&'a str>,
}

impl<'a> Text<'a> {
    const fn literal(value: &'a str) -> Self {
        Self {
            ptr: value.as_ptr(),
            len: value.len(),
            borrow: PhantomData,
        }
    }

    pub fn new(value: Option<&'a str>) -> Self {
        Self {
            ptr: value.map_or(ptr::null(), str::as_ptr),
            len: value.map_or(0, str::len),
            borrow: PhantomData,
        }
    }

    pub fn get(self) -> Option<&'a str> {
        if self.ptr.is_null() {
            return None;
        }
        let bytes = unsafe { core::slice::from_raw_parts(self.ptr, self.len) };
        core::str::from_utf8(bytes).ok()
    }
}

#[repr(C, u8)]
#[doc(hidden)]
pub enum Query<'a> {
    Get(Text<'a>),
    Option(Text<'a>, u32),
}

#[repr(C, u8)]
#[doc(hidden)]
pub enum Output<'a> {
    Write(Text<'a>, Text<'a>),
    Keyboard(Text<'a>, Text<'a>, u16),
    Close,
}

/// Read-only equipment snapshot for the active feature. The host retains ownership.
#[repr(C)]
pub struct Model<'a> {
    pub id: u64,
    source: *const c_void,
    read: unsafe extern "C" fn(*const c_void, Query<'_>) -> Text<'a>,
}

impl<'a> Model<'a> {
    /// Current value, or the definition's value for a read-only `base.` key.
    pub fn get(&self, key: &str) -> Option<&'a str> {
        unsafe { (self.read)(self.source, Query::Get(Text::new(Some(key)))) }.get()
    }

    /// Values offered by the host for this item and operation.
    pub fn options<'s>(&'s self, key: &'s str) -> impl Iterator<Item = &'a str> + 's {
        let key = Text::new(Some(key));
        (0..).map_while(move |index| unsafe {
            (self.read)(self.source, Query::Option(key, index)).get()
        })
    }
}

/// The host copies messages synchronously. No command mutates the current snapshot.
#[repr(C)]
pub struct Dispatch<'a> {
    context: *mut c_void,
    emit: unsafe extern "C" fn(*mut c_void, Output<'_>),
    borrow: PhantomData<&'a mut ()>,
}

impl Dispatch<'_> {
    fn send(&mut self, value: Output<'_>) {
        unsafe { (self.emit)(self.context, value) }
    }

    /// None clears only this feature's assignment.
    pub fn set_string(&mut self, key: &str, value: Option<&str>) {
        self.send(Output::Write(Text::new(Some(key)), Text::new(value)));
    }

    fn keyboard(&mut self, title: &str, initial: &str, limit: u16) {
        self.send(Output::Keyboard(
            Text::literal(title),
            Text::new(Some(initial)),
            limit,
        ));
    }

    fn close(&mut self) {
        self.send(Output::Close);
    }
}

/// Both closures and all temporary borrows stay in the host for this call.
#[doc(hidden)]
pub fn dispatch<'a, R, W>(
    id: u64,
    read: R,
    mut emit: W,
    run: impl FnOnce(&Model<'_>, &mut Dispatch<'_>),
) where
    R: Fn(Query<'_>) -> Option<&'a str>,
    W: FnMut(Output<'_>),
{
    unsafe extern "C" fn query<'a, R: Fn(Query<'_>) -> Option<&'a str>>(
        source: *const c_void,
        key: Query<'_>,
    ) -> Text<'a> {
        Text::new(unsafe { (&*source.cast::<R>())(key) })
    }
    unsafe extern "C" fn output<W: FnMut(Output<'_>)>(sink: *mut c_void, out: Output<'_>) {
        unsafe { (&mut *sink.cast::<W>())(out) }
    }
    let model = Model {
        id,
        source: ptr::from_ref(&read).cast(),
        read: query::<R>,
    };
    let mut dispatch = Dispatch {
        context: ptr::from_mut(&mut emit).cast(),
        emit: output::<W>,
        borrow: PhantomData,
    };
    run(&model, &mut dispatch);
}
