//! The part of Astra light that does not depend on how it is displayed. Used by the native
//! application (rust/app) and by the Tauri prototype (tauri/src-tauri).

pub mod collection;
pub mod dsp;
pub mod engine;
pub mod heap;
pub mod library;
pub mod lyrics;
mod opus;
pub mod source;
pub mod spatial;
pub mod tags;
pub mod usage;
