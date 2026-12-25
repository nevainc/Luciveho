#![cfg(windows)]

mod disk;
mod wic;
pub use disk::{file_identity, publish, volume};
pub use wic::decode;

mod apple;
pub use apple::{apple_devices_installed, install_apple_devices};

mod child;
pub use child::ChildLifetime;
