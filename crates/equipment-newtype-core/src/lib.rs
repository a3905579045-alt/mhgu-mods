//! Shared equipment calculations and character sessions for the game and offline tools.
#![no_std]

extern crate alloc;

pub mod stat;

pub type Result<T> = core::result::Result<T, alloc::string::String>;

pub mod character;
mod frame;
pub mod profile;
pub mod save;

pub mod battle;
pub mod content;
pub mod feature;
pub mod loadout;
pub mod migration;
pub mod pack;
pub mod session;
pub mod view;
pub mod weapon;
