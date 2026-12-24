/* The memory of the board. These values suit processors whose program memory is at
   0x08000000 and whose fast data memory (DTCM) has at least 128 KB at 0x20000000,
   such as the STM32H7. Change them for others. */

MEMORY
{
    FLASH (rx) : ORIGIN = 0x08000000, LENGTH = 1024K
    RAM (rwx) : ORIGIN = 0x20000000, LENGTH = 128K
}
