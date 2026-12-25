/* The binary interface of compiled models, in our own words, for the libraries
 * of the tests. MINOR chooses the version. */
#include <math.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef _WIN32
#define PUBLIC __declspec(dllexport)
#else
#define PUBLIC __attribute__((visibility("default")))
#endif

#define NONE UINT32_MAX
enum { REAL = 0, WHOLE = 1, TEXT = 2 };
#define OF_INSTANCE (1u << 30)
#define RESULT (2u << 30)
enum { SET = 1, INSTANCE = 4 };
enum { RESISTIVE = 4, REACTIVE = 8 };
enum { NOISE = 16, LIMIT = 256, LIMIT_START = 512, FOR_NOISE = 1024, FOR_DC = 2048,
       FOR_AC = 4096, FOR_TRANSIENT = 8192, FOR_START = 16384, FOR_STATIC = 32768 };
enum { LIMITED = 1, FATAL = 2, FINISH = 4, STOP = 8 };
enum { WHITE = 0, FLICKER = 1, TABLE = 2 };

typedef struct { char *name; uint32_t count; void *function; } Limiter;
typedef struct { char **names; double *values; char **text_names; char **texts; } Simulator;
typedef struct {
    Simulator simulator;
    double time;
    double *unknowns, *states, *next_states;
    uint32_t flags;
} Question;
typedef struct { uint32_t code, parameter; } Error;
typedef struct { uint32_t flags, count; Error *errors; } Answer;
typedef struct { uint32_t first, second; } Pair;
typedef struct { Pair nodes; uint32_t reactive, flags; } Slope;
typedef struct { char *name, *units, *residual_units; uint32_t offsets[4]; bool is_flow; } Node;
typedef struct {
    char **names;
    uint32_t others;
    char *description, *units;
    uint32_t flags, length;
} Value;
typedef struct { char *name; Pair nodes; } Source;
typedef struct { uint32_t input, output, time, longest; } Delay;

typedef struct {
    char *name;
    uint32_t node_count, terminal_count;
    Node *nodes;
    uint32_t slope_count;
    Slope *slopes;
    uint32_t collapsible_count;
    Pair *collapsible;
    uint32_t collapsed;
    Source *noise;
    uint32_t noise_count, parameter_count, instance_parameter_count, result_count;
    Value *values;
    uint32_t node_mapping, slope_pointers, state_count, state_numbers, step_bound;
    uint32_t instance_size, model_size;
    void *(*access)(void *, void *, uint32_t, uint32_t);
    void (*setup_model)(void *, void *, Simulator *, Answer *);
    void (*setup_instance)(void *, void *, void *, double, uint32_t, Simulator *, Answer *);
    uint32_t (*evaluate)(void *, void *, void *, Question *);
    void (*load_noise)(void *, void *, double, double *);
    void (*load_residual_resistive)(void *, void *, double *);
    void (*load_residual_reactive)(void *, void *, double *);
    void *load_limited[4];
    void (*load_slopes_resistive)(void *, void *);
    void (*load_slopes_reactive)(void *, void *, double);
    void *load_slopes_transient;
} Old;

typedef struct {
    Old old;
    uint32_t (*is_given_in_model)(void *, uint32_t);
    uint32_t (*is_given_in_instance)(void *, uint32_t);
    uint32_t resistive_count, reactive_count;
    void *write_slopes[2];
    uint32_t input_count;
    Pair *inputs;
    void *load_slopes_at[2];
    void *natures[2];
    uint32_t *noise_kinds;
    void *load_noise_parameters;
#if MINOR >= 5
    uint32_t flags, delay_count;
    Delay *delays;
#ifndef EARLY
    void *slope_places;
#endif
#endif
} Descriptor;
