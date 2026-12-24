/* Runs the cases on a Cortex-M7 without an operating system. The report goes to
   the debugger by semihosting. The program sets no clock: it runs with the one
   that the processor has after a reset, so build it with that value in CLOCK_HZ. */

#include "bench.h"
#include "cases.h"

#ifndef CLOCK_HZ
#error "define CLOCK_HZ, the processor clock after a reset"
#endif

#define REGISTER(address) (*(volatile uint32_t *)(address))

/* Registers of the Armv7-M architecture and of the Cortex-M7. */
#define CONFIGURATION REGISTER(0xe000ed14u)
#define CACHE_SIZE REGISTER(0xe000ed80u)
#define CACHE_SELECT REGISTER(0xe000ed84u)
#define COPROCESSORS REGISTER(0xe000ed88u)
#define DEBUG_CONTROL REGISTER(0xe000edfcu)
#define INVALIDATE_CODE REGISTER(0xe000ef50u)
#define INVALIDATE_DATA_LINE REGISTER(0xe000ef60u)
#define TRACE_CONTROL REGISTER(0xe0001000u)
#define TRACE_CYCLES REGISTER(0xe0001004u)
#define TRACE_LOCK REGISTER(0xe0001fb0u)

#define PATTERN 0xa5a5a5a5u

/* From link.ld. */
extern uint32_t data_start[], data_end[], data_source[], bss_start[], bss_end[];
extern uint32_t stack_bottom[], stack_top[];

void reset(void);
int main(void);

static void barrier(void)
{
    __asm volatile("dsb\n\tisb" ::: "memory");
}

static void start_counter(void)
{
    DEBUG_CONTROL |= 1u << 24;
    /* Some processors lock these registers; this key opens them. */
    TRACE_LOCK = 0xc5acce55u;
    TRACE_CYCLES = 0u;
    TRACE_CONTROL |= 1u;
}

static void start_caches(void)
{
    uint32_t size, sets, ways, set, way, way_shift;

    barrier();
    INVALIDATE_CODE = 0u;
    CACHE_SELECT = 0u;
    barrier();
    /* All lines of the data cache, each with its set and way. Lines have 32
       bytes. */
    size = CACHE_SIZE;
    sets = ((size >> 13) & 0x7fffu) + 1u;
    ways = ((size >> 3) & 0x3ffu) + 1u;
    way_shift = 32u;
    for (way = 1u; way < ways; way *= 2u) {
        way_shift--;
    }
    for (set = 0; set < sets; set++) {
        for (way = 0; way < ways; way++) {
            INVALIDATE_DATA_LINE = (ways > 1u ? way << way_shift : 0u) | (set << 5);
        }
    }
    barrier();
    CONFIGURATION |= (1u << 16) | (1u << 17);
    barrier();
}

static uint32_t cycles(void)
{
    uint32_t now;

    barrier();
    now = TRACE_CYCLES;
    barrier();
    return now;
}

static void lock(void)
{
    __asm volatile("cpsid i" ::: "memory");
}

static void unlock(void)
{
    __asm volatile("cpsie i" ::: "memory");
}

static uint32_t semihosting(uint32_t operation, uintptr_t argument)
{
    register uint32_t r0 __asm("r0") = operation;
    register uintptr_t r1 __asm("r1") = argument;

    __asm volatile("bkpt 0xab" : "+r"(r0) : "r"(r1) : "memory");
    return r0;
}

static void write_text(const char *text)
{
    (void)semihosting(4u, (uintptr_t)text);
}

/* Fills the free part of the stack, and later looks how much of it changed. */
static __attribute__((noinline)) size_t stack_used(
    void (*work)(const void *context), const void *context)
{
    uint32_t *here;
    uint32_t *place;

    __asm volatile("mov %0, sp" : "=r"(here));
    for (place = stack_bottom; place < here; place++) {
        *(volatile uint32_t *)place = PATTERN;
    }
    work(context);
    for (place = stack_bottom; place < here && *(volatile uint32_t *)place == PATTERN; place++) {
    }
    return (size_t)(here - place) * sizeof *place;
}

int main(void)
{
    const bench_port port = {
        "cortex-m7", CLOCK_HZ, cycles, lock, unlock, write_text, stack_used,
    };
    int good;

    start_counter();
    start_caches();
    good = bench_run(&port, bench_cases, bench_case_count);
    /* Tells the debugger that the program has ended, and how. */
    (void)semihosting(0x18u, good ? 0x20026u : 0x20023u);
    return 0;
}

void reset(void)
{
    uint32_t *to;
    const uint32_t *from = data_source;

    /* First of all, because compilers use its registers for copies. */
    COPROCESSORS |= 0xfu << 20;
    barrier();
    for (to = data_start; to < data_end; to++) {
        *to = *from++;
    }
    for (to = bss_start; to < bss_end; to++) {
        *to = 0u;
    }
    (void)main();
    for (;;) {
    }
}

static void fault(void)
{
    write_text("{\"rustscape_bench\":1,\"board\":\"cortex-m7\",\"error\":\"the processor "
               "reported a fault\",\"good\":false}\n");
    for (;;) {
    }
}

/* The first words of the program: the stack, and what to run after a reset and
   after faults. Nothing here uses other interrupts. */
typedef union {
    uint32_t *stack;
    void (*handler)(void);
} vector;

__attribute__((section(".vectors"), used)) static const vector vectors[16] = {
    {.stack = stack_top},
    {.handler = reset},
    {.handler = fault},
    {.handler = fault},
    {.handler = fault},
    {.handler = fault},
    {.handler = fault},
};
