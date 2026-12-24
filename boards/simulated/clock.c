/* Tests bench.c on a computer. The clock is simulated: each step takes a number
   of cycles that is known. Its results say nothing about any processor. */

#include <stdio.h>
#include <string.h>

#include "bench.h"

/* Cycles that pass while the counter is read. */
#define READING 7u

/* Close to its end, so that it starts again during the run. */
static uint32_t now = 0xffffff00u;
static uint32_t reading = READING;
static uint32_t steps;
static int locked;
static int mistakes;

static uint32_t cycles(void)
{
    now += reading;
    return now;
}

static void lock(void)
{
    mistakes += locked;
    locked = 1;
}

static void unlock(void)
{
    mistakes += !locked;
    locked = 0;
}

static void write_text(const char *text)
{
    /* A slow output must not be part of a step. */
    mistakes += locked;
    now += 100000u;
    fputs(text, stdout);
}

static size_t stack_used(void (*work)(const void *context), const void *context)
{
    work(context);
    /* 96 bytes belong to the measurement. */
    return context == NULL ? 96u : 416u;
}

static void init(void)
{
    steps = 0;
}

/* 5000 cycles for the first step, then 100, 101, 102, 103, 100, ... */
static unsigned int step(void)
{
    steps++;
    now += steps == 1u ? 5000u : 100u + (steps - 2u) % 4u;
    return steps == 3u ? 2u : 0u;
}

static bench_real value(int place)
{
    return (bench_real)steps + (bench_real)place;
}

int main(int count, char **arguments)
{
    static const bench_check good[] = {{1u, 0, 1, 1}, {1u, 5, 6, 6}, {9u, 0, 8, 10}};
    static const bench_check bad[] = {{2u, 0, 3, 4}, {9u, 0, 9, 9}, {10u, 0, 0, 100}};
    static const bench_case cases[] = {
        {"good", init, step, value, 9u, 1000000u, 2u, 40u, good, 3u},
        {"bad", init, step, value, 9u, 1000000u, 2u, 40u, bad, 3u},
        {"flagged", init, step, value, 9u, 1000000u, 0u, 40u, good, 3u},
    };
    bench_port port = {"simulated", 1000u, cycles, lock, unlock, write_text, stack_used};
    int result;

    if (count > 1 && strcmp(arguments[1], "stopped") == 0) {
        reading = 0u;
        port.stack_used = NULL;
    }
    result = bench_run(&port, cases, count > 1 ? 1u : 3u);
    return result * 2 + (mistakes != 0);
}
