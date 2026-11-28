//! Everything in Malve that behaves the same on every operating system.
//!
//! A platform crate captures the screen and encodes it, then hands the
//! compressed frames to [`engine::Engine`], which keeps them in a
//! [`buffer::ReplayBuffer`] and writes clips with [`mp4`].

pub mod buffer;
pub mod engine;
pub mod hotkey;
pub mod ipc;
pub mod media;
pub mod mp4;
pub mod nal;
pub mod naming;
pub mod settings;
