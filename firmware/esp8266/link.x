/* Memory layout of the thermostat firmware on the ESP8266.
 *
 * The ROM bootloader copies the RAM segments of the image (at flash 0x0)
 * into instruction and data RAM and jumps to _start. Code in flash (irom)
 * runs through the flash cache, which _start turns on, mapped from flash
 * offset 0x10000 at 0x40210000.
 *
 * Flash is word-addressed through the cache: byte reads of it fault, so
 * read-only data lives in data RAM, not in irom.
 */
ENTRY(_start)

MEMORY
{
    iram (RX) : ORIGIN = 0x40100000, LENGTH = 32K
    dram (RW) : ORIGIN = 0x3FFE8000, LENGTH = 80K
    irom (RX) : ORIGIN = 0x40210000, LENGTH = 1M - 64K
}

STACK_SIZE = 16K;

SECTIONS
{
    /* Code that runs with the flash cache off: startup and flash writes. */
    .rwtext : ALIGN(4)
    {
        KEEP(*(.entry.text))
        *(.rwtext.literal .rwtext .rwtext.literal.* .rwtext.*)
    } > iram

    .text : ALIGN(4)
    {
        *(.literal .text .literal.* .text.*)
    } > irom

    .rodata : ALIGN(4)
    {
        *(.rodata .rodata.*)
    } > dram

    .data : ALIGN(4)
    {
        *(.data .data.* .sdata .sdata.*)
    } > dram

    .bss (NOLOAD) : ALIGN(4)
    {
        _bss_start = ABSOLUTE(.);
        *(.bss .bss.* .sbss .sbss.* COMMON)
        . = ALIGN(4);
        _bss_end = ABSOLUTE(.);
    } > dram

    .stack (NOLOAD) : ALIGN(16)
    {
        _stack_bottom = ABSOLUTE(.);
        . += STACK_SIZE;
        _stack_top = ABSOLUTE(.);
    } > dram
}

/* Functions in the chip's mask ROM (the SDK's eagle.rom.addr.v6.ld). */
PROVIDE(Cache_Read_Disable = 0x400047f0);
PROVIDE(Cache_Read_Enable = 0x40004678);
PROVIDE(SPIEraseSector = 0x40004a00);
PROVIDE(SPIRead = 0x40004b1c);
PROVIDE(SPIWrite = 0x40004a4c);
PROVIDE(SPIParamCfg = 0x40004c2c);
