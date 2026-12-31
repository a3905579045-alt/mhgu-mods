//! Only owned NTC data crosses the worker boundary. File access, service
//! publication, character sessions and GU objects stay on the game thread.
use super::{Catalog, LIMIT, Pack, Registry, Result, STATE, host, publish};
use crate::worker::{self, Job};
use alloc::{format, string::String, vec::Vec};
use core::{
    ffi::CStr,
    sync::atomic::{AtomicBool, Ordering},
};
use forge::log::prelude::error;
use mhgu_sdk::sync::Shared;

pub(super) struct Inputs {
    registry: Registry,
    optional: Vec<(&'static CStr, Vec<u8>)>,
}

impl Inputs {
    pub(super) fn read() -> Result<Self> {
        // Reject a broken mandatory pack before claiming the equipment session.
        let bytes = host::read_resource(c"equipment-newtype/base.ntc", LIMIT as u32)?
            .ok_or("missing base.ntc")?;
        let mut registry = Registry::default();
        registry.register(Pack::read(&bytes)?)?;
        let mut optional = Vec::new();
        for path in [
            c"equipment-newtype/skills.ntc",
            c"equipment-newtype/weapons.ntc",
            c"equipment-newtype/armor.ntc",
        ] {
            if let Some(bytes) = host::read_resource(path, LIMIT as u32)? {
                optional.push((path, bytes));
            }
        }
        Ok(Self { registry, optional })
    }

    fn parse(mut self) -> Packs {
        let mut warnings = Vec::new();
        for (path, bytes) in self.optional {
            if let Err(reason) = Pack::read(&bytes).and_then(|pack| self.registry.register(pack)) {
                warnings.push(format!("{path:?}: {reason}"));
            }
        }
        Packs {
            registry: self.registry,
            warnings,
        }
    }

    pub(super) fn start(self) -> Result<()> {
        if !worker::available() {
            // Keep the original registration window on hosts without threads.
            return self.parse().register();
        }
        // Recomp exports the desktop mouse imports. Retail Forge does not
        // need guest memory backed on first access.
        if mhgu_sdk::mouse::available() {
            prepare_heap(self.optional.iter().map(|(_, bytes)| bytes.len()).sum());
        }
        PENDING.with(|p| *p = Some(Stage::Queued(self)));
        ACTIVE.store(true, Ordering::Release);
        Ok(())
    }
}

// Recomp backs guest memory lazily. First touches on the parser can
// overlap the game's fault handler on a shared signal stack. Warm the
// small-allocation heap during initialization, before launching any job.
// One large allocation goes to a different region. The shipped 5 MiB of
// inputs touch about 23 MiB during parse and bind. Bound the estimate and
// release all blocks here, including on allocation failure.
fn prepare_heap(input_bytes: usize) {
    const BLOCK: usize = 16 * 1024;
    const LIMIT_BYTES: usize = 28 * 1024 * 1024;
    let count = input_bytes
        .saturating_mul(6)
        .min(LIMIT_BYTES)
        .div_ceil(BLOCK);
    let mut blocks = Vec::new();
    if blocks.try_reserve_exact(count).is_err() {
        return;
    }
    for _ in 0..count {
        let mut block = Vec::<u8>::new();
        if block.try_reserve_exact(BLOCK).is_err() {
            break;
        }
        for page in block.spare_capacity_mut().iter_mut().step_by(4096) {
            // Each byte belongs to this reservation. Keep the write even
            // though no Rust code will read it before the block is freed.
            unsafe { page.as_mut_ptr().write_volatile(0) };
        }
        blocks.push(block);
    }
}

struct Packs {
    registry: Registry,
    warnings: Vec<String>,
}

impl Packs {
    fn register(self) -> Result<()> {
        for warning in self.warnings {
            error!("equipment-newtype: {warning}");
        }
        publish(self.registry)
    }
}

enum Stage {
    Queued(Inputs),
    Parse(Job<Packs>),
    Bind(Job<Result<Catalog>>),
}

#[derive(Clone, Copy, PartialEq)]
enum Poll {
    Frame,
    Prepare,
    LegacyLoad,
}

static PENDING: Shared<Option<Stage>> = Shared::new(None);
static ACTIVE: AtomicBool = AtomicBool::new(false);

fn advance(poll: Poll) -> Result<Option<Stage>> {
    let Some(stage) = PENDING.with(Option::take) else {
        return Ok(None);
    };
    let wait = poll == Poll::LegacyLoad;
    let packs = match stage {
        Stage::Queued(inputs) if poll != Poll::Frame => {
            if wait {
                inputs.parse()
            } else {
                match Job::start(inputs, Inputs::parse) {
                    Ok(job) => return Ok(Some(Stage::Parse(job))),
                    Err(inputs) => inputs.parse(),
                }
            }
        }
        Stage::Parse(job) if wait || job.finished() => job.join()?,
        Stage::Bind(job) if wait || job.finished() => return install(job.join()?),
        pending => return Ok(Some(pending)),
    };
    packs.register()?;
    let registry = STATE
        .with(|s| s.as_mut()?.registry.take())
        .ok_or("equipment registration already closed")?;
    if wait {
        return install(registry.bind());
    }
    match Job::start(registry, Registry::bind) {
        Ok(job) => Ok(Some(Stage::Bind(job))),
        Err(registry) => install(registry.bind()),
    }
}

fn install(catalog: Result<Catalog>) -> Result<Option<Stage>> {
    let catalog = crate::game::bind_models(catalog?);
    STATE
        .with(|s| {
            s.as_mut()
                .map(|runtime| runtime.definitions = Some(catalog))
        })
        .ok_or("equipment provider unavailable")?;
    Ok(None)
}

fn update(poll: Poll) {
    if !ACTIVE.load(Ordering::Acquire) {
        return;
    }
    match advance(poll) {
        Ok(Some(stage)) => {
            PENDING.with(|p| *p = Some(stage));
            return;
        }
        Ok(None) => {}
        Err(reason) => {
            STATE.with(|s| s.as_mut()?.registry.take());
            error!("equipment-newtype: {reason}");
        }
    }
    ACTIVE.store(false, Ordering::Release);
}

// The host starts preparation after the opening movie. Frame callbacks
// then publish completed results without touching the live game off-thread.
#[unsafe(no_mangle)]
pub extern "C" fn forge_onUpdate(_delta: f32) {
    update(Poll::Frame);
}

pub(super) extern "C" fn ready() -> bool {
    update(Poll::Prepare);
    !ACTIVE.load(Ordering::Acquire)
}

pub(super) fn finish() {
    update(Poll::LegacyLoad);
}
