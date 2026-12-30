//! A single fallible, joinable Forge job. Forge's infallible spawn panics on a
//! failed creation and some hosts don't export nnosTryWaitThread.
use alloc::{boxed::Box, sync::Arc, vec::Vec};
use core::{cell::UnsafeCell, ffi::c_void};
use forge::sys::os::thread::{ThreadFn, ThreadType};
use mhgu_sdk::sync::Shared;

type Create =
    unsafe extern "C" fn(*mut ThreadType, ThreadFn, *mut c_void, *mut c_void, usize, i32) -> u32;
type Control = unsafe extern "C" fn(*mut ThreadType);
unsafe extern "C" {
    #[linkage = "extern_weak"]
    static nnosCreateThread: Option<Create>;
    #[linkage = "extern_weak"]
    static nnosStartThread: Option<Control>;
    #[linkage = "extern_weak"]
    static nnosWaitThread: Option<Control>;
    #[linkage = "extern_weak"]
    static nnosDestroyThread: Option<Control>;
}

const ALIGN: usize = 4096;
const STACK: usize = 512 * 1024;

fn functions() -> Option<(Create, Control, Control, Control)> {
    unsafe {
        Some((
            nnosCreateThread?,
            nnosStartThread?,
            nnosWaitThread?,
            nnosDestroyThread?,
        ))
    }
}

pub fn available() -> bool {
    functions().is_some()
}

pub struct Job<T> {
    thread: Box<UnsafeCell<ThreadType>>,
    _stack: Vec<u8>,
    wait: Control,
    destroy: Control,
    result: Arc<Shared<Option<T>>>,
}

struct Work<I, T> {
    input: I,
    run: fn(I) -> T,
    result: Arc<Shared<Option<T>>>,
}

unsafe extern "C" fn execute<I, T>(ptr: *mut c_void) {
    // Successful creation transfers the boxed input to this entry point.
    let Work { input, run, result } = *unsafe { Box::from_raw(ptr.cast::<Work<I, T>>()) };
    let output = run(input);
    result.with(|slot| *slot = Some(output));
}

impl<T: Send + 'static> Job<T> {
    pub fn start<I: Send + 'static>(input: I, run: fn(I) -> T) -> Result<Self, I> {
        let Some((create, start, wait, destroy)) = functions() else {
            return Err(input);
        };
        let mut stack = Vec::<u8>::new();
        if stack.try_reserve_exact(STACK + ALIGN - 1).is_err() {
            return Err(input);
        }
        let base = stack.as_mut_ptr();
        let aligned = base.wrapping_add(base.align_offset(ALIGN));
        let thread = Box::new(UnsafeCell::new(unsafe { core::mem::zeroed() }));
        let result = Arc::new(Shared::new(None));
        let work = Box::into_raw(Box::new(Work {
            input,
            run,
            result: result.clone(),
        }));
        // The OS borrows the stable thread object and aligned stack through
        // destroy. On failure it never owns or executes the entry point.
        unsafe {
            if create(
                thread.get(),
                execute::<I, T>,
                work.cast(),
                aligned.cast(),
                STACK,
                20,
            ) != 0
            {
                return Err(Box::from_raw(work).input);
            }
            start(thread.get());
        }
        Ok(Self {
            thread,
            _stack: stack,
            wait,
            destroy,
            result,
        })
    }

    pub fn finished(&self) -> bool {
        self.result.try_with(|slot| slot.is_some()).unwrap_or(false)
    }

    pub fn join(self) -> Result<T, &'static str> {
        let result = self.result.clone();
        drop(self);
        result
            .with(Option::take)
            .ok_or("worker returned without a result")
    }
}

impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        unsafe {
            (self.wait)(self.thread.get());
            (self.destroy)(self.thread.get());
        }
    }
}
