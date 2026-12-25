#![cfg(windows)]

mod disk;
mod wic;
pub use disk::{publish, volume};
pub use wic::decode;
