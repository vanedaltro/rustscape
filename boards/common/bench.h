/* Measures how long steps of generated models take on a board, and checks their
   results against values from the desktop. docs/realtime-boards.md describes the
   method. This part is the same for all boards and needs no C library. */

#ifndef RUSTSCAPE_BENCH_H
#define RUSTSCAPE_BENCH_H

#include <stddef.h>
#include <stdint.h>

#include "bench_number.h" /* May define BENCH_SINGLE. */

#ifdef BENCH_SINGLE
typedef float bench_real;
#define BENCH_NUMBER "single"
#else
typedef double bench_real;
#define BENCH_NUMBER "double"
#endif

/* After a step, counted from 1, a value must be between two limits. */
typedef struct {
    uint32_t step;
    int value;
    bench_real low;
    bench_real high;
} bench_check;

/* A model to run. Models are static, so that a case has only functions. */
typedef struct {
    const char *name;
    void (*init)(void);
    unsigned int (*step)(void);
    bench_real (*value)(int value);
    uint32_t steps;
    /* The time that a step simulates. */
    uint32_t step_nanoseconds;
    /* Flags that steps may set. */
    unsigned int allowed_flags;
    /* Bytes of one instance of the model. */
    size_t model_bytes;
    /* In the order of their steps. */
    const bench_check *checks;
    size_t check_count;
} bench_case;

/* What the code for a board has to supply. */
typedef struct {
    const char *board;
    uint32_t cycles_per_second;
    /* A counter of processor cycles that starts again at 0 after 2^32 - 1. */
    uint32_t (*cycles)(void);
    /* Keep interrupts away from a measured step. */
    void (*lock)(void);
    void (*unlock)(void);
    void (*write)(const char *text);
    /* Runs work and returns the bytes of stack that were used while it ran, or
       at least the same number too much for each work. Null if unknown. */
    size_t (*stack_used)(void (*work)(const void *context), const void *context);
} bench_port;

/* Runs all cases and writes one line of JSON. Returns whether all results are
   good and the counter runs. */
int bench_run(const bench_port *port, const bench_case *cases, size_t count);

#endif
