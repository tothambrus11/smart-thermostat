//! The interactive simulator: the thermostat's real firmware on emulated
//! hardware, in real time, driven by a line protocol (see [`protocol`]).
//!
//! [`Simulator`] is the engine. The `thermo-sim` binary runs it on stdin
//! and stdout (inside the browser emulator's Linux VM, or natively); the
//! `thermo-wasm` crate runs it in a web page directly.

pub mod protocol;
mod simulator;

pub use simulator::{Args, Simulator, USAGE};
