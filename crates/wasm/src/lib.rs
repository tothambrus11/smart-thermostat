//! The simulator for a web page, as a WebAssembly module with a small C-like
//! interface (no generated JavaScript glue). One simulator per module
//! instance. The page:
//!
//! 1. writes the start arguments (as for `thermo-sim`, space separated) into
//!    the buffer from `input_buffer(len)` and calls `start(len)`;
//! 2. writes each protocol line the same way and calls `command(len)`;
//! 3. calls `advance(real_ms)` with the real time passed, again while
//!    `busy()` is 1;
//! 4. reads the output lines from `output_ptr()` / `output_len()`, then
//!    calls `output_clear()`.
//!
//! Strings cross as UTF-8 bytes in buffers that Rust owns, so no raw
//! pointer from JavaScript is ever dereferenced here.

// `#[no_mangle]` exports are what the `unsafe_code` lint flags here; the
// names are unique to this module.
#![allow(unsafe_code)]

use std::cell::RefCell;
use thermo_sim::{Args, Simulator};

/// The module's state; WebAssembly here runs on one thread.
#[derive(Debug, Default)]
struct Instance {
    sim: Option<Simulator>,
    input: Vec<u8>,
    /// Errors from `start`, as protocol lines.
    early_output: String,
}

thread_local! {
    static INSTANCE: RefCell<Instance> = RefCell::new(Instance::default());
}

fn with<T>(f: impl FnOnce(&mut Instance) -> T) -> T {
    INSTANCE.with(|i| f(&mut i.borrow_mut()))
}

fn input_text(instance: &Instance, len: usize) -> String {
    let len = len.min(instance.input.len());
    String::from_utf8_lossy(&instance.input[..len]).into_owned()
}

/// A buffer of `len` bytes for the next `start` or `command`; its address.
#[no_mangle]
pub extern "C" fn input_buffer(len: usize) -> *mut u8 {
    with(|i| {
        i.input.clear();
        i.input.resize(len, 0);
        i.input.as_mut_ptr()
    })
}

/// Boots the thermostat with the arguments in the input buffer. Returns 1,
/// or 0 when they are wrong (the output then holds an `ERROR` line).
#[no_mangle]
pub extern "C" fn start(len: usize) -> u32 {
    with(|i| {
        let text = input_text(i, len);
        match Args::parse(text.split_whitespace()) {
            Ok(args) => {
                i.sim = Some(Simulator::new(args));
                1
            }
            Err(e) => {
                i.early_output = format!("ERROR {e}\n");
                0
            }
        }
    })
}

/// Handles the protocol line in the input buffer.
#[no_mangle]
pub extern "C" fn command(len: usize) {
    with(|i| {
        let text = input_text(i, len);
        if let Some(sim) = i.sim.as_mut() {
            sim.input(&text);
        }
    })
}

/// Lets `real_ms` of real time pass.
#[no_mangle]
pub extern "C" fn advance(real_ms: f64) {
    with(|i| {
        if let Some(sim) = i.sim.as_mut() {
            sim.advance(real_ms);
        }
    })
}

/// 1 while simulated time is still owed: call `advance(0)` again.
#[no_mangle]
pub extern "C" fn busy() -> u32 {
    with(|i| i.sim.as_ref().is_some_and(Simulator::busy) as u32)
}

/// 0 once `quit` was received.
#[no_mangle]
pub extern "C" fn running() -> u32 {
    with(|i| i.sim.as_ref().is_some_and(Simulator::running) as u32)
}

/// The address of the output text (UTF-8, lines ending in `\n`).
#[no_mangle]
pub extern "C" fn output_ptr() -> *const u8 {
    with(|i| match i.sim.as_ref() {
        Some(sim) => sim.output().as_ptr(),
        None => i.early_output.as_ptr(),
    })
}

#[no_mangle]
pub extern "C" fn output_len() -> usize {
    with(|i| match i.sim.as_ref() {
        Some(sim) => sim.output().len(),
        None => i.early_output.len(),
    })
}

#[no_mangle]
pub extern "C" fn output_clear() {
    with(|i| {
        i.early_output.clear();
        if let Some(sim) = i.sim.as_mut() {
            sim.clear_output();
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(text: &str) -> usize {
        let ptr = input_buffer(text.len());
        with(|i| i.input.copy_from_slice(text.as_bytes()));
        assert_eq!(ptr, with(|i| i.input.as_mut_ptr()));
        text.len()
    }

    fn output() -> String {
        let text = with(|i| match i.sim.as_ref() {
            Some(sim) => sim.output().to_string(),
            None => i.early_output.clone(),
        });
        output_clear();
        text
    }

    #[test]
    fn runs_through_the_exported_interface() {
        assert_eq!(start(write("--bogus")), 0);
        assert!(output().starts_with("ERROR"));
        assert_eq!(start(write("--start 2026-12-21T12:00 --speed 1")), 1);
        assert!(output().starts_with("READY"));
        // Two seconds of real time, in small steps as a page would.
        for _ in 0..200 {
            advance(10.0);
            while busy() == 1 {
                advance(0.0);
            }
        }
        let out = output();
        assert!(out.contains("FRAME 1 "), "{out}");
        assert!(out.contains("STATE power=1"), "{out}");
        command(write("find Normal"));
        assert_eq!(output(), "FIND 1 Normal\n");
        command(write("rotate 1"));
        for _ in 0..100 {
            advance(10.0);
        }
        assert!(output().contains("target=21.6"));
        command(write("quit"));
        assert_eq!(running(), 0);
    }
}
