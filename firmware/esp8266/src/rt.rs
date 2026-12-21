//! Startup: from the ROM bootloader to `main`.
//!
//! The ROM loads the image's RAM segments and jumps to `_start` with the
//! flash cache off, so nothing here may run from flash until `start` has
//! turned it on: both live in instruction RAM and call only inlined code
//! and ROM functions.

use crate::regs::{pll, Reg};

core::arch::global_asm!(
    r#"
    .section .entry.text, "ax"
    .align 4
.Lstack_top:
    .word _stack_top
.Lstart:
    .word {start}
    .global _start
    .align 4
_start:
    l32r a1, .Lstack_top
    l32r a0, .Lstart
    callx0 a0
1:  j 1b
"#,
    start = sym start,
);

extern "C" {
    /// Maps flash into the address space through the cache (ROM).
    fn Cache_Read_Enable(odd_even: u8, mb_count: u8, no_idea: u8);
    static mut _bss_start: u32;
    static mut _bss_end: u32;
}

/// PLL settings for the 26 MHz crystal of the Wemos D1 mini: the ROM
/// assumes 40 MHz, which would run the CPU at 52 instead of 80 MHz.
const PLL_26MHZ: [(u8, u8); 2] = [(1, 0x88), (2, 0x91)];

#[inline(always)]
fn write_pll(address: u8, data: u8) {
    pll::I2C.write(pll::BLOCK | (address as u32) << 8 | (data as u32) << 16 | 1 << 24);
    while pll::I2C.read() & (1 << 25) != 0 {}
}

#[link_section = ".rwtext.start"]
unsafe extern "C" fn start() -> ! {
    // Map the first megabyte of flash at 0x40200000, where `.text` is.
    Cache_Read_Enable(0, 0, 1);

    let mut p = &raw mut _bss_start;
    let end = &raw mut _bss_end;
    while p < end {
        core::ptr::write_volatile(p, 0);
        p = p.add(1);
    }

    for (address, data) in PLL_26MHZ {
        write_pll(address, data);
    }
    // Let the clock settle before anything counts cycles.
    let _ = Reg(0x6000_0000).read();

    crate::main()
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    // Drop the relay now: the watchdog reset that follows takes about 3.4 s
    // (the relay pin is low after it).
    crate::board::relay_off();
    loop {}
}
