/* Where parts of the program go. The stack grows down from the end of RAM. */

INCLUDE memory.ld

ENTRY(reset)

stack_size = 16K;

SECTIONS
{
    .text :
    {
        KEEP(*(.vectors))
        *(.text .text.*)
        *(.rodata .rodata.*)
    } > FLASH

    .ARM.extab :
    {
        *(.ARM.extab .ARM.extab.*)
    } > FLASH

    .ARM.exidx :
    {
        *(.ARM.exidx .ARM.exidx.*)
    } > FLASH

    .data : ALIGN(8)
    {
        data_start = .;
        *(.data .data.*)
        . = ALIGN(8);
        data_end = .;
    } > RAM AT > FLASH
    data_source = LOADADDR(.data);

    .bss (NOLOAD) : ALIGN(8)
    {
        bss_start = .;
        *(.bss .bss.*)
        *(COMMON)
        . = ALIGN(8);
        bss_end = .;
    } > RAM

    stack_top = ORIGIN(RAM) + LENGTH(RAM);
    stack_bottom = stack_top - stack_size;
    ASSERT(bss_end <= stack_bottom, "too little RAM")
}
