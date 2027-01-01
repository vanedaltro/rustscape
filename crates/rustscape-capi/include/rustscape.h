/*
 * The C interface of rustscape, a simulator for physical systems.
 *
 * This file is made from the source by `cargo xtask header update`. Changes by
 * hand are lost.
 *
 * Rules that hold everywhere:
 *
 * - A function that can fail returns a `rustscape_status`. After a failure,
 *   `rustscape_last_error` tells more. A function that fails sets the objects
 *   it should have made to null.
 * - Texts are UTF-8 and end with a zero byte. Numbers without a unit are in SI
 *   units, and times are in seconds.
 * - The program owns every object that it gets through a pointer to a pointer
 *   and gives it back to the function whose name ends in `_release`. Null is
 *   allowed there. An object keeps what it needs of others, so the order does
 *   not matter.
 * - Texts and lists of numbers that the library gives belong to the object that
 *   was asked and are valid until this is released. The program must not change
 *   or free them.
 * - The library does not keep texts, lists and structs that the program passes.
 * - All objects except simulations can be used by several threads at once.
 *
 * An object is not an address. The library notices null, objects that were
 * released, and objects of another kind. It cannot notice other wrong pointers,
 * and lists that are shorter than the program says.
 */
#ifndef RUSTSCAPE_H
#define RUSTSCAPE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/**
 * An error. Its owner can keep it as long as necessary and give it to other
 * threads.
 */
typedef struct rustscape_error rustscape_error;

typedef struct rustscape_error_info rustscape_error_info;

/** Messages about a model or a run. */
typedef struct rustscape_messages rustscape_messages;

typedef struct rustscape_message rustscape_message;

typedef struct rustscape_place rustscape_place;

/** A list of names. */
typedef struct rustscape_names rustscape_names;

/** A list of variables, inputs or parameters. */
typedef struct rustscape_channels rustscape_channels;

typedef struct rustscape_channel rustscape_channel;

/** A list of functions that the program must supply. */
typedef struct rustscape_signatures rustscape_signatures;

typedef struct rustscape_signature rustscape_signature;

typedef struct rustscape_matrix rustscape_matrix;

typedef struct rustscape_input_function rustscape_input_function;

typedef struct rustscape_compile_options rustscape_compile_options;

typedef struct rustscape_options rustscape_options;

typedef struct rustscape_unknowns rustscape_unknowns;

/** Files, directories and texts with models. */
typedef struct rustscape_project rustscape_project;

/** The parts of a STEP file in their places, which become a mechanism. */
typedef struct rustscape_assembly rustscape_assembly;

typedef struct rustscape_assembly_options rustscape_assembly_options;

/** The parts of an assembly that have solids. */
typedef struct rustscape_assembly_parts rustscape_assembly_parts;

typedef struct rustscape_assembly_part rustscape_assembly_part;

/** The holes, pins and flat faces of a part. */
typedef struct rustscape_assembly_features rustscape_assembly_features;

typedef struct rustscape_assembly_feature rustscape_assembly_feature;

/** The uses of parts in an assembly, each of which is a body. */
typedef struct rustscape_assembly_bodies rustscape_assembly_bodies;

typedef struct rustscape_assembly_body rustscape_assembly_body;

/** The joints that the shapes of an assembly suggest. */
typedef struct rustscape_assembly_joints rustscape_assembly_joints;

typedef struct rustscape_assembly_joint rustscape_assembly_joint;

/** A mechanism as text, with what there is to say about it. */
typedef struct rustscape_assembly_text rustscape_assembly_text;

typedef struct rustscape_assembly_change rustscape_assembly_change;

/** A component with everything it contains. */
typedef struct rustscape_model rustscape_model;

/**
 * A model that is prepared for running. It never changes, and any number of
 * threads can use it.
 */
typedef struct rustscape_compiled rustscape_compiled;

/** One run, which can pause, change its inputs, go back and be analysed. */
typedef struct rustscape_simulation rustscape_simulation;

/** The state of a simulation at one moment. */
typedef struct rustscape_snapshot rustscape_snapshot;

/** Stops a run or a study from any thread, also from a function that it calls. */
typedef struct rustscape_canceller rustscape_canceller;

/** What a model has written. */
typedef struct rustscape_model_messages rustscape_model_messages;

typedef struct rustscape_model_message rustscape_model_message;

/** The recorded values of a run. */
typedef struct rustscape_results rustscape_results;

typedef struct rustscape_mode_change rustscape_mode_change;

/** A complete run of a model in pieces. */
typedef struct rustscape_split rustscape_split;

typedef struct rustscape_coupler rustscape_coupler;

/** Places where a model could be split. */
typedef struct rustscape_split_places rustscape_split_places;

typedef struct rustscape_split_place rustscape_split_place;

/** The energy accounts of all components with ports. */
typedef struct rustscape_energy rustscape_energy;

typedef struct rustscape_energy_account rustscape_energy_account;

/** What a run needed so far. */
typedef struct rustscape_summary rustscape_summary;

typedef struct rustscape_work rustscape_work;

typedef struct rustscape_event_source rustscape_event_source;

/** The answer to a question about a run. `docs/why.md` says what it means. */
typedef struct rustscape_explanation rustscape_explanation;

typedef struct rustscape_answer rustscape_answer;

typedef struct rustscape_reason rustscape_reason;

/** How well a static solution satisfies the equations. */
typedef struct rustscape_point rustscape_point;

typedef struct rustscape_trim_request rustscape_trim_request;

typedef struct rustscape_equation rustscape_equation;

typedef struct rustscape_quantity rustscape_quantity;

/** How small changes of outputs follow small changes of inputs. */
typedef struct rustscape_linear rustscape_linear;

/**
 * A linear model with as few states as possible, in SI units:
 * `dx/dt = A x + B u` and `y = C x + D u`.
 */
typedef struct rustscape_state_space rustscape_state_space;

/**
 * A linear model with all variables of the equations, in SI units:
 * `E dx/dt = A x + B u` and `y = C x + D u`. It exists also where there is no
 * state space.
 */
typedef struct rustscape_descriptor rustscape_descriptor;

/** Noise at an output, with what each source adds. */
typedef struct rustscape_noise rustscape_noise;

typedef struct rustscape_noise_source rustscape_noise_source;

/** The samples of a study. */
typedef struct rustscape_design rustscape_design;

typedef struct rustscape_distribution rustscape_distribution;

typedef struct rustscape_sweep_options rustscape_sweep_options;

/** The samples of a study with what was computed. */
typedef struct rustscape_samples rustscape_samples;

typedef struct rustscape_sample rustscape_sample;

/** The faults that the parts of a model state. */
typedef struct rustscape_faults rustscape_faults;

typedef struct rustscape_fault rustscape_fault;

/** When faults began and ended. */
typedef struct rustscape_fault_changes rustscape_fault_changes;

typedef struct rustscape_fault_change rustscape_fault_change;

typedef struct rustscape_fault_study rustscape_fault_study;

/** The runs of a study of faults. */
typedef struct rustscape_fault_table rustscape_fault_table;

typedef struct rustscape_fault_case rustscape_fault_case;

typedef struct rustscape_watch_options rustscape_watch_options;

/**
 * Looks at a run while it goes on. Unlike a simulation, any thread can use it
 * at any time.
 */
typedef struct rustscape_watch rustscape_watch;

/** A run at one moment. It never changes. */
typedef struct rustscape_picture rustscape_picture;

typedef struct rustscape_moment rustscape_moment;

/** Changes of inputs and adjustable parameters during a run. */
typedef struct rustscape_input_changes rustscape_input_changes;

typedef struct rustscape_input_change rustscape_input_change;

/** Outputs at chosen times, and their derivatives by parameters. */
typedef struct rustscape_sensitivities rustscape_sensitivities;

typedef struct rustscape_measurement rustscape_measurement;

typedef struct rustscape_fit_options rustscape_fit_options;

/** Parameters that were found. */
typedef struct rustscape_fit rustscape_fit;

typedef struct rustscape_estimate rustscape_estimate;

typedef struct rustscape_fit_outcome rustscape_fit_outcome;

typedef struct rustscape_residual rustscape_residual;

typedef struct rustscape_measure rustscape_measure;

/**
 * A question about a design: what can be chosen, what it is for, and what must
 * hold. One thread at a time may change it.
 */
typedef struct rustscape_design_problem rustscape_design_problem;

typedef struct rustscape_search_progress rustscape_search_progress;

typedef struct rustscape_optimise_options rustscape_optimise_options;

/** The answer to a question about a design. */
typedef struct rustscape_optimum rustscape_optimum;

typedef struct rustscape_optimum_summary rustscape_optimum_summary;

typedef struct rustscape_design_parameter rustscape_design_parameter;

typedef struct rustscape_design_neighbour rustscape_design_neighbour;

typedef struct rustscape_design_goal rustscape_design_goal;

typedef struct rustscape_design_limit rustscape_design_limit;

typedef struct rustscape_failed_design rustscape_failed_design;

/** A design in digital Verilog with everything it contains. It never changes. */
typedef struct rustscape_digital_model rustscape_digital_model;

typedef struct rustscape_digital_options rustscape_digital_options;

/** A run of a design in digital Verilog. */
typedef struct rustscape_digital rustscape_digital;

/** The state of a digital run at one moment, with what was recorded until then. */
typedef struct rustscape_digital_snapshot rustscape_digital_snapshot;

/** The nets, variables and named events of a design. */
typedef struct rustscape_digital_signals rustscape_digital_signals;

typedef struct rustscape_digital_signal rustscape_digital_signal;

/** What was recorded of a net or variable: every change, with the first value. */
typedef struct rustscape_trace rustscape_trace;

/** Connections that are not part of a model. */
typedef struct rustscape_links rustscape_links;

typedef struct rustscape_end rustscape_end;

/** A model with both parts. It never changes. */
typedef struct rustscape_mixed_model rustscape_mixed_model;

typedef struct rustscape_mixed_options rustscape_mixed_options;

/** The converters that connect nets of both parts. */
typedef struct rustscape_converters rustscape_converters;

typedef struct rustscape_converter rustscape_converter;

/** A run of a model with both parts. */
typedef struct rustscape_mixed rustscape_mixed;

typedef struct rustscape_edge rustscape_edge;

/** Changes of pins. */
typedef struct rustscape_edges rustscape_edges;

/** The state of a mixed run at one moment. */
typedef struct rustscape_mixed_snapshot rustscape_mixed_snapshot;

/** A circuit that was read from a netlist. It never changes. */
typedef struct rustscape_netlist rustscape_netlist;

typedef struct rustscape_netlist_options rustscape_netlist_options;

/** The result of an analysis, in columns of the same length. */
typedef struct rustscape_table rustscape_table;

/** The S-parameters of a circuit over frequency. */
typedef struct rustscape_network rustscape_network;

/** The stability of a two-port at each frequency. */
typedef struct rustscape_stability_list rustscape_stability_list;

typedef struct rustscape_stability rustscape_stability;

/** The noise parameters at each frequency. */
typedef struct rustscape_noise_list rustscape_noise_list;

typedef struct rustscape_noise_parameters rustscape_noise_parameters;

typedef struct rustscape_touchstone_options rustscape_touchstone_options;

typedef struct rustscape_time_options rustscape_time_options;

/** A component for runs over time. */
typedef struct rustscape_time_model rustscape_time_model;

typedef struct rustscape_time_model_info rustscape_time_model_info;

typedef struct rustscape_radio_file rustscape_radio_file;

typedef struct rustscape_part_temperature rustscape_part_temperature;

typedef struct rustscape_radio_options rustscape_radio_options;

/** A line that is the same everywhere along its length. */
typedef struct rustscape_line rustscape_line;

typedef struct rustscape_board rustscape_board;

typedef struct rustscape_line_losses rustscape_line_losses;

typedef struct rustscape_line_info rustscape_line_info;

typedef struct rustscape_line_wave rustscape_line_wave;

typedef struct rustscape_line_options rustscape_line_options;

typedef struct rustscape_drive rustscape_drive;

typedef struct rustscape_periodic_request rustscape_periodic_request;

/**
 * A state that repeats. It is a solution of the equations. There can be others, and it
 * is not known whether a real system would stay in this one.
 */
typedef struct rustscape_periodic_state rustscape_periodic_state;

typedef struct rustscape_periodic_accuracy rustscape_periodic_accuracy;

typedef struct rustscape_followed rustscape_followed;

typedef struct rustscape_unit_options rustscape_unit_options;

typedef struct rustscape_export_options rustscape_export_options;

/* --------------------------------------------------------------------------
 * Errors.
 *
 * Every function that can fail returns a status. If it is not
 * `RUSTSCAPE_STATUS_OK`, `rustscape_last_error` gives the details in the same
 * thread. `docs/bindings.md` describes the fields and the codes.
 * -------------------------------------------------------------------------- */

/** How a function ended. */
typedef int32_t rustscape_status;
enum {
  /** It did what it should. */
  RUSTSCAPE_STATUS_OK = 0,
  /**
   * Something is wrong with a model, an option or a run. The code of the
   * error says what.
   */
  RUSTSCAPE_STATUS_ERROR = 1,
  /**
   * The program used the interface in a wrong way: a null pointer, an object
   * that was released or is in use, a wrong size, a text that is not UTF-8.
   */
  RUSTSCAPE_STATUS_INVALID_ARGUMENT = 2,
  /**
   * A mistake in rustscape itself. The object that it happened in can only
   * be released; all others can still be used.
   */
  RUSTSCAPE_STATUS_INTERNAL = 3
};

/**
 * The parts of an error. Set `size` before asking for them. The texts belong to
 * the error.
 */
struct rustscape_error_info {
  /** The size of this struct. */
  size_t size;
  /**
   * The kind of problem, such as `unit-mismatch`. Programs should look at
   * this.
   */
  const char *code;
  /** What is wrong, in one sentence. */
  const char *message;
  /** All messages with their source lines, as the command line shows them. */
  const char *text;
  /** The file that the error is about, or null. */
  const char *file;
  /** The line in the file from one, or 0. */
  uint32_t line;
  /** The column in characters from one, or 0. */
  uint32_t column;
  /** Advice, or null. */
  const char *help;
  /**
   * The time in seconds for errors in a run, otherwise NaN. For a function of
   * the program, it is the time that the function was asked for.
   */
  double time;
  /** 1 if a function of the program failed, otherwise 0. */
  int32_t has_original;
  /** What this function returned. */
  int32_t original_status;
  /**
   * What it passed to `rustscape_callback_error`, or null. It belongs to the
   * error.
   */
  void *original;
};

/**
 * Gives the last error of this thread as an object, or a null pointer if
 * there was none. Functions that succeed do not change it.
 */
rustscape_status rustscape_last_error(rustscape_error **error);

/**
 * The text of the last error of this thread, or an empty text. It is valid
 * until another function fails in this thread or the error is forgotten.
 */
const char *rustscape_last_error_text(void);

/**
 * Forgets the last error of this thread, and what a function of the program
 * attached to it.
 */
void rustscape_clear_last_error(void);

/** Gives the parts of an error. */
rustscape_status rustscape_error_get(
    const rustscape_error *error,
    rustscape_error_info *info);

/** Gives all messages of an error, and the warnings that came with them. */
rustscape_status rustscape_error_messages(
    const rustscape_error *error,
    rustscape_messages **messages);

/** Releases an error. */
rustscape_status rustscape_error_release(rustscape_error *error);

/* --------------------------------------------------------------------------
 * Versions.
 * -------------------------------------------------------------------------- */

/**
 * The version of the binary interface that this header describes.
 *
 * A program works with every library that has the same major number and at
 * least the same minor number.
 */
#define RUSTSCAPE_ABI_MAJOR 1

/** Grows when functions, fields at the end of structs, or constants are added. */
#define RUSTSCAPE_ABI_MINOR 2

/** Gives the version of the binary interface of the library that is loaded. */
rustscape_status rustscape_abi_version(uint32_t *major, uint32_t *minor);

/**
 * Whether a program made with a header of this version can use the library that
 * is loaded: 1 if so, 0 if not. Pass `RUSTSCAPE_ABI_MAJOR` and
 * `RUSTSCAPE_ABI_MINOR`.
 */
int32_t rustscape_abi_is_compatible(uint32_t major, uint32_t minor);

/** The version of rustscape as a text such as `1.2.0`. It is always valid. */
const char *rustscape_version(void);

/* --------------------------------------------------------------------------
 * Lists of errors, warnings and notes.
 * -------------------------------------------------------------------------- */

/** How serious a message is. */
typedef int32_t rustscape_severity;
enum {
  /** Information about how a model is handled. */
  RUSTSCAPE_SEVERITY_NOTE = 0,
  /** The model can be used but is probably wrong. */
  RUSTSCAPE_SEVERITY_WARNING = 1,
  /** The model cannot be used. */
  RUSTSCAPE_SEVERITY_ERROR = 2
};

/** One message. Set `size` before asking for it. The texts belong to the list. */
struct rustscape_message {
  /** The size of this struct. */
  size_t size;
  /** One of `rustscape_severity`. */
  int32_t severity;
  /** The kind of problem, or `general`. */
  const char *code;
  /** What is wrong. */
  const char *message;
  /** Advice, or null. */
  const char *help;
  /** The source line of the first place, or null. */
  const char *excerpt;
  /** Everything together, as the command line shows it. */
  const char *text;
  /** How many places are involved. */
  size_t place_count;
};

/** A place that a message is about. Set `size` before asking for it. */
struct rustscape_place {
  /** The size of this struct. */
  size_t size;
  /** The file, or null for something that the compiler made. */
  const char *file;
  /** The line from one, or 0. */
  uint32_t line;
  /** The column in characters from one, or 0. */
  uint32_t column;
  /** What is at this place. */
  const char *text;
};

/** Gives the number of messages. */
rustscape_status rustscape_messages_count(
    const rustscape_messages *messages,
    size_t *count);

/** Gives a message. The first has the index 0. */
rustscape_status rustscape_messages_get(
    const rustscape_messages *messages,
    size_t index,
    rustscape_message *message);

/** Gives a place of a message. The first is the most important. */
rustscape_status rustscape_messages_place(
    const rustscape_messages *messages,
    size_t index,
    size_t position,
    rustscape_place *place);

/** Releases a list of messages. */
rustscape_status rustscape_messages_release(rustscape_messages *messages);

/* --------------------------------------------------------------------------
 * Lists of names, variables and functions, and matrices.
 * -------------------------------------------------------------------------- */

/**
 * A variable, input or parameter. Set `size` before asking for it. The texts
 * belong to the list.
 */
struct rustscape_channel {
  /** The size of this struct. */
  size_t size;
  /** Its full name, such as `motor.i`. */
  const char *name;
  /** The unit that it was declared with. */
  const char *unit;
  /** The SI unit, in which all numbers without a unit are. */
  const char *si_unit;
};

/**
 * A function that the equations of a model call. Set `size` before asking for
 * it. The texts belong to the list.
 */
struct rustscape_signature {
  /** The size of this struct. */
  size_t size;
  /** Its name. */
  const char *name;
  /** How many arguments it has. */
  size_t argument_count;
  /** The SI unit of its result. */
  const char *result;
};

/**
 * A matrix. Set `size` before asking for it. The numbers belong to the object
 * that was asked.
 */
struct rustscape_matrix {
  /** The size of this struct. */
  size_t size;
  /** Number of rows. */
  size_t rows;
  /** Number of columns. */
  size_t columns;
  /** All entries, one row after another. */
  const double *values;
};

/** Gives the number of names. */
rustscape_status rustscape_names_count(
    const rustscape_names *names,
    size_t *count);

/** Gives a name, which belongs to the list. The first has the index 0. */
rustscape_status rustscape_names_get(
    const rustscape_names *names,
    size_t index,
    const char **name);

/** Releases a list of names. */
rustscape_status rustscape_names_release(rustscape_names *names);

/** Gives the number of variables. */
rustscape_status rustscape_channels_count(
    const rustscape_channels *channels,
    size_t *count);

/** Gives a variable. The first has the index 0. */
rustscape_status rustscape_channels_get(
    const rustscape_channels *channels,
    size_t index,
    rustscape_channel *channel);

/** Releases a list of variables. */
rustscape_status rustscape_channels_release(rustscape_channels *channels);

/** Gives the number of functions. */
rustscape_status rustscape_signatures_count(
    const rustscape_signatures *signatures,
    size_t *count);

/** Gives a function. The first has the index 0. */
rustscape_status rustscape_signatures_get(
    const rustscape_signatures *signatures,
    size_t index,
    rustscape_signature *signature);

/** Gives the SI unit of an argument of a function. */
rustscape_status rustscape_signatures_argument(
    const rustscape_signatures *signatures,
    size_t index,
    size_t position,
    const char **unit);

/** Releases a list of functions. */
rustscape_status rustscape_signatures_release(rustscape_signatures *signatures);

/* --------------------------------------------------------------------------
 * Functions of the program.
 *
 * They return 0 if they succeeded. With any other number the run stops, and the
 * error that the caller of the run gets has this number. A function can attach
 * an object of its own to the error with `rustscape_callback_error`.
 *
 * A function must return normally: a C++ exception or `longjmp` must not leave
 * it. It must not use the simulation that calls it, which is refused, and must
 * depend on nothing but its arguments. `rustscape_simulation_sweep` and
 * `rustscape_simulation_sweep_with` call it from several threads at the same
 * time.
 * -------------------------------------------------------------------------- */

/** Gives the value of an input, or its rate of change, at a time in seconds. */
typedef int32_t (*rustscape_time_function)(void *user, double time, double *result);

/** Computes a function that the equations of a model call, in SI units. */
typedef int32_t (*rustscape_equation_function)(void *user, const double *arguments, size_t count, double *result);

/**
 * Is told how many samples of a study are finished, and how many there are.
 * The study stops if it returns something else than 0.
 */
typedef int32_t (*rustscape_progress_function)(void *user, size_t finished, size_t count);

/**
 * Is told how far the search for the best design has come. The struct and its
 * numbers exist only during the call. With something else than 0 the search
 * ends and fails with the error of this function. To keep the best design so
 * far, cancel the search instead.
 */
typedef int32_t (*rustscape_search_function)(void *user, const rustscape_search_progress *progress);

/**
 * Computes `count` numbers from the simulation of a sample, which has not
 * started yet. The simulation belongs to the library and exists only during the
 * call; do not release it.
 */
typedef int32_t (*rustscape_sample_function)(void *user, rustscape_simulation *simulation, double *outputs, size_t count);

/** Frees something of the program. */
typedef void (*rustscape_release_function)(void *object);

/**
 * A function that supplies an input. `rustscape_input_function_init` sets the
 * defaults.
 */
struct rustscape_input_function {
  /** The size of this struct. */
  size_t size;
  /** Gives the value. */
  rustscape_time_function value;
  /**
   * Gives the rate of change for each second, or null. It is needed if the
   * rate matters to the model and was declared as `supplied` when compiling.
   */
  rustscape_time_function rate;
  /** Is passed to both functions. */
  void *user;
  /**
   * Is called with `user` once, when nothing needs the functions any more. It
   * can be null.
   */
  rustscape_release_function release;
  /** Seconds between samples, or 0 for a hundredth of `stop`. */
  double every;
  /**
   * 1 if the solver can ask at any time, because the function is smooth;
   * otherwise it is sampled.
   */
  int32_t continuous;
  /** The unit of the results, or null for SI units. */
  const char *unit;
};

/**
 * Says why a function of the program fails. Call it in this function just
 * before returning a number other than 0.
 *
 * `message` becomes part of the error; null is allowed. `object` is anything of
 * the program, such as an exception; `rustscape_error_get` gives it back. The
 * library calls `release` with it once, when nothing needs the error any more,
 * or at once if this function fails. `release` can be null.
 */
rustscape_status rustscape_callback_error(
    const char *message,
    void *object,
    rustscape_release_function release);

/** Sets the defaults. Pass the size of the struct. */
rustscape_status rustscape_input_function_init(
    rustscape_input_function *function,
    size_t size);

/* --------------------------------------------------------------------------
 * Options.
 *
 * A struct with options begins with its size. Call its `init` function first,
 * which sets the size and the defaults, then change what is needed. New
 * versions of the library add options only at the end, so that programs that
 * do not know them get the defaults. Where a function takes options, a null
 * pointer stands for all defaults. `docs/bindings.md` explains each option.
 * -------------------------------------------------------------------------- */

/** How to compile a model. */
struct rustscape_compile_options {
  /** The size of this struct. */
  size_t size;
  /** Names of parameters that can change without compiling again. */
  const char *const *adjustable;
  /** How many there are. */
  size_t adjustable_count;
  /** Names of inputs whose rate of change matters. */
  const char *const *input_derivative_names;
  /**
   * What is known about each rate: `zero`, `supplied`, or the time constant
   * of a filter such as `10 ms`.
   */
  const char *const *input_derivative_values;
  /** How many there are. */
  size_t input_derivative_count;
  /**
   * Computes the amplitudes of what alternates with this frequency in hertz,
   * or 0 for the ordinary equations, the default. `rustscape_hertz` reads a
   * text such as `50 Hz`.
   */
  double phasor;
  /**
   * With `phasor`: names of angles that turn with the network, such as
   * `generator.theta`.
   */
  const char *const *rotating;
  /** How many there are. */
  size_t rotating_count;
};

/** How to run a model and what to record. Times are in seconds. */
struct rustscape_options {
  /** The size of this struct. */
  size_t size;
  /** How long a complete run is. Default: 10. */
  double stop;
  /** Error allowed relative to the value of a variable. Default: 1e-6. */
  double rtol;
  /** Error allowed relative to the typical size of a variable. Default: 1e-9. */
  double atol;
  /**
   * `bdf`, `bdf1` to `bdf5`, `trapezoidal` or `backward-euler`. Null stands
   * for the default, `bdf`.
   */
  const char *method;
  /** Longest step of the solver, or 0 for a fiftieth of `stop`, the default. */
  double max_step;
  /**
   * Patterns of variables to record. Null stands for the default, `**`, which
   * is everything.
   */
  const char *const *record;
  /** How many there are. */
  size_t record_count;
  /** Patterns of variables not to record. Default: none. */
  const char *const *without;
  /** How many there are. */
  size_t without_count;
  /**
   * Record at multiples of this time, or 0 to record after each step, the
   * default.
   */
  double interval;
  /** 1 to record also just before and after events, with `interval`. */
  int32_t events;
  /** 1 to keep momentum and charge when states jump. */
  int32_t conserve_impulses;
  /** 1 to keep energy accounts. */
  int32_t energy;
  /**
   * Bytes that recorded values may use before older ones move to a file and
   * can only be copied, or 0 for no limit, the default.
   */
  uint64_t memory_limit;
  /**
   * How many threads compute the steps of a large network, or the pieces of one
   * that is split. 0 stands for one thread, the default, and -1 for as many as
   * there are processors. The results are the same for every number.
   */
  int64_t threads;
};

/** Inputs and adjustable parameters to find. All numbers are in SI units. */
struct rustscape_unknowns {
  /** The size of this struct. */
  size_t size;
  /** Their names. */
  const char *const *names;
  /**
   * Where to begin, or null for the present values. NaN stands for the
   * present value of one of them.
   */
  const double *guesses;
  /** The lowest values allowed, or null for no bounds. */
  const double *lower;
  /** The highest values allowed, or null for no bounds. */
  const double *upper;
  /** How many there are. */
  size_t count;
};

/** Sets the defaults. Pass the size of the struct. */
rustscape_status rustscape_compile_options_init(
    rustscape_compile_options *options,
    size_t size);

/** Sets the defaults. Pass the size of the struct. */
rustscape_status rustscape_options_init(
    rustscape_options *options,
    size_t size);

/** Sets the defaults. Pass the size of the struct. */
rustscape_status rustscape_unknowns_init(
    rustscape_unknowns *unknowns,
    size_t size);

/** Reads a time such as `2 ms` or `3 hr` in seconds. */
rustscape_status rustscape_seconds(const char *text, double *seconds);

/** Reads a frequency such as `50 Hz` or `0.4 kHz` in hertz. */
rustscape_status rustscape_hertz(const char *text, double *hertz);

/* --------------------------------------------------------------------------
 * Projects: model files that belong together.
 * -------------------------------------------------------------------------- */

/** Makes a project with only the built-in library. */
rustscape_status rustscape_project_new(rustscape_project **project);

/** Makes a project with a model file or a directory. */
rustscape_status rustscape_project_open(
    const char *path,
    rustscape_project **project);

/**
 * Makes a project with one text, as if it stood in a file with this path below
 * the root, such as `pumps/gear.scape`.
 */
rustscape_status rustscape_project_from_text(
    const char *path,
    const char *text,
    rustscape_project **project);

/**
 * Adds a model file or a directory. A file that ends in `.osdi` holds compiled
 * compact models. It is native code, which can do anything from now on: name
 * only a file that you trust.
 */
rustscape_status rustscape_project_add_path(
    rustscape_project *project,
    const char *path);

/** Adds a file or directory with definitions that the models use. */
rustscape_status rustscape_project_add_library(
    rustscape_project *project,
    const char *path);

/**
 * Adds a file in Verilog-A, which ends in `.va`, whose modules the components
 * use. To a project in digital Verilog, it adds another file of this language,
 * which ends in `.v`.
 */
rustscape_status rustscape_project_add_verilog(
    rustscape_project *project,
    const char *path);

/**
 * Says which domain nets of a discipline have in files in Verilog-A, such as
 * `foundation.electrical.electrical`. The usual disciplines have one.
 */
rustscape_status rustscape_project_add_discipline(
    rustscape_project *project,
    const char *name,
    const char *domain);

/**
 * Adds a robot from a file in URDF as a component with the name of the robot.
 * Its first link is fixed to the ground, and each driven joint has a port with
 * its name.
 */
rustscape_status rustscape_project_add_robot(
    rustscape_project *project,
    const char *path);

/**
 * Adds a robot like `rustscape_project_add_robot`, with its meshes. `meshes` is
 * the folder with their files, where paths with `package://` begin; no file
 * outside it is read.
 */
rustscape_status rustscape_project_add_robot_with_meshes(
    rustscape_project *project,
    const char *path,
    const char *meshes);

/**
 * Answers models in Verilog-A and compiled ones that ask the simulator for a
 * value with `$simparam`, such as `gmin`. Without an answer, they use the default
 * that they name themselves, or fail if there is none.
 */
rustscape_status rustscape_project_set_simulator_value(
    rustscape_project *project,
    const char *name,
    double value);

/**
 * Says for which program the netlists among the files were written: `ngspice`,
 * the default, `ltspice` or `pspice`.
 */
rustscape_status rustscape_project_set_dialect(
    rustscape_project *project,
    const char *name);

/**
 * Declares a function that equations of components in Scape call by its name,
 * and that `rustscape_simulation_set_function` supplies to each simulation.
 *
 * `arguments` has the unit of each argument and `result` that of the result,
 * such as `m/s`, or `1` for a number. The function gets and returns numbers in
 * SI units. A model needs only the functions that it calls.
 */
rustscape_status rustscape_project_add_function(
    rustscape_project *project,
    const char *name,
    const char *const *arguments,
    size_t count,
    const char *result);

/** Adds a text as if it stood in a file with this path below the root. */
rustscape_status rustscape_project_add_text(
    rustscape_project *project,
    const char *path,
    const char *text);

/**
 * Gives the names of all components that can be built, without those of
 * libraries.
 */
rustscape_status rustscape_project_components(
    const rustscape_project *project,
    rustscape_names **names);

/**
 * Looks for mistakes in all files without building a complete model. Finding
 * some is a success of this function.
 */
rustscape_status rustscape_project_check(
    const rustscape_project *project,
    rustscape_messages **messages);

/**
 * Builds a component with everything it contains.
 *
 * `component` can be null if there is only one. The parameters and start values
 * called `names` get the `values`, such as `4.7 kOhm`; both lists have `count`
 * entries.
 */
rustscape_status rustscape_project_model(
    const rustscape_project *project,
    const char *component,
    const char *const *names,
    const char *const *values,
    size_t count,
    rustscape_model **model);

/** Releases a project. Models made from it stay. */
rustscape_status rustscape_project_release(rustscape_project *project);

/* --------------------------------------------------------------------------
 * Mechanisms from the assemblies of CAD files.
 * -------------------------------------------------------------------------- */

/** What a text needs that a STEP file does not say. */
struct rustscape_assembly_options {
  /** The size of this struct. */
  size_t size;
  /**
   * The name of a new mechanism, or null for one that is made from the name of
   * the file.
   */
  const char *name;
  /**
   * The path of the STEP file from the folder of the text, with `/`. If it is
   * null, a new text names the file as if both were in one folder, and an old
   * one keeps its path.
   */
  const char *file;
  /**
   * The density in kg/m^3 of all parts that are not in `parts`, or 0 if it is
   * not known.
   */
  double density;
  /** Parts with a mass of their own, such as `bolt#2`. */
  const char *const *parts;
  /**
   * Their masses: a density such as `2700 kg/m^3`, a mass such as `0.8 kg`, or
   * mass, centre and principal moments about the centre by hand, such as
   * `0.8 kg; [20 0 0] mm; [2 3 4] kg*cm^2`.
   */
  const char *const *masses;
  /** How many there are. */
  size_t mass_count;
};

/**
 * A part of the file. Set `size` before asking for it. What it points to belongs
 * to the list. Numbers that are not known are NaN, or a null pointer for lists.
 */
struct rustscape_assembly_part {
  /** The size of this struct. */
  size_t size;
  /** How texts and options name it, such as `bolt#2`. */
  const char *name;
  /** Why it cannot be computed, or null. */
  const char *problem;
  /** How many bodies are this part. */
  size_t body_count;
  /** How many solids it has. */
  size_t solid_count;
  /** Its volume in m^3. */
  double volume;
  /** How much of the volume may be wrong, in m^3. */
  double volume_error;
  /** Its mass in kg, if the options say its density or mass. */
  double mass;
  /** The three coordinates of its centre of mass in m. */
  const double *centre;
  /**
   * Its inertia about the centre in kg*m^2: a symmetric matrix of three rows,
   * with nine numbers in all, and the products of inertia as they are in it.
   */
  const double *inertia;
};

/**
 * A hole, a pin or a flat face, as the part sees it. Set `size` before asking
 * for it. What it points to belongs to the list. Numbers that it does not have
 * are NaN.
 */
struct rustscape_assembly_feature {
  /** The size of this struct. */
  size_t size;
  /** `hole`, `pin` or `flat`. */
  const char *kind;
  /** The three coordinates of its middle in m. */
  const double *position;
  /** The direction of its axis, or out of a flat face: three numbers. */
  const double *axis;
  /** The radius of a hole or pin in m. */
  double radius;
  /** The length of a hole or pin in m. */
  double length;
  /** The area of a flat face in m^2. */
  double area;
};

/**
 * One use of a part. Set `size` before asking for it. What it points to belongs
 * to the list.
 */
struct rustscape_assembly_body {
  /** The size of this struct. */
  size_t size;
  /** Its name in the text. */
  const char *name;
  /**
   * The names in the file of the assemblies around it and its own, with `/`
   * between them.
   */
  const char *path;
  /** Its part, as texts and options name it. */
  const char *part;
  /** Where it is in the whole file: three coordinates in m. */
  const double *position;
  /**
   * How it is turned: a matrix of three rows, with nine numbers in all. Its
   * columns are the axes of the part.
   */
  const double *rotation;
};

/**
 * A joint that the shapes of two bodies suggest. Set `size` before asking for
 * it. What it points to belongs to the list.
 */
struct rustscape_assembly_joint {
  /** The size of this struct. */
  size_t size;
  /** The word for it in texts, such as `revolute`. */
  const char *kind;
  /** `high`, `medium` or `low`. */
  const char *confidence;
  /** Why it is proposed. */
  const char *reason;
  /** The name of the first of the two bodies, in the order of the file. */
  const char *first;
  /** The name of the second one. */
  const char *second;
  /** 1 if nothing speaks against accepting it without a look, otherwise 0. */
  int32_t clear;
  /** Has no meaning yet, and is 0. */
  int32_t reserved;
  /** A place on its axis in the whole file: three coordinates in m. */
  const double *position;
  /** The direction of its axis in the whole file: three numbers. */
  const double *axis;
  /** How many other kinds the shapes permit too. */
  size_t other_count;
};

/**
 * One difference between a file and the text that was made from it. Set `size`
 * before asking for it. The texts belong to the object that was asked.
 */
struct rustscape_assembly_change {
  /** The size of this struct. */
  size_t size;
  /** `added`, `removed`, `reshaped`, `moved` or `renamed`. */
  const char *kind;
  /** The change in words. */
  const char *text;
  /** How many bodies it is about. */
  size_t body_count;
};

/**
 * Reads a STEP file, which ends in `.step` or `.stp`. `docs/cad.md` describes
 * what can be read.
 */
rustscape_status rustscape_assembly_open(
    const char *path,
    rustscape_assembly **assembly);

/**
 * Reads a STEP file whose content the program has already. Texts name it by
 * `name`.
 */
rustscape_status rustscape_assembly_from_text(
    const char *name,
    const char *text,
    rustscape_assembly **assembly);

/** Gives what was left out of the file or is not known. */
rustscape_status rustscape_assembly_warnings(
    const rustscape_assembly *assembly,
    rustscape_messages **messages);

/** Releases an assembly. */
rustscape_status rustscape_assembly_release(rustscape_assembly *assembly);

/** Sets the defaults. Pass the size of the struct. */
rustscape_status rustscape_assembly_options_init(
    rustscape_assembly_options *options,
    size_t size);

/**
 * Gives the parts with their masses. The options can be null; then no mass is
 * known. A part that cannot be computed has a problem, and the others are there.
 */
rustscape_status rustscape_assembly_list_parts(
    const rustscape_assembly *assembly,
    const rustscape_assembly_options *options,
    rustscape_assembly_parts **parts);

/** Gives the number of parts. */
rustscape_status rustscape_assembly_parts_count(
    const rustscape_assembly_parts *parts,
    size_t *count);

/** Gives a part. The first has the index 0. */
rustscape_status rustscape_assembly_parts_get(
    const rustscape_assembly_parts *parts,
    size_t index,
    rustscape_assembly_part *part);

/** Gives the name of a body that is this part. It belongs to the list. */
rustscape_status rustscape_assembly_parts_body(
    const rustscape_assembly_parts *parts,
    size_t index,
    size_t body,
    const char **name);

/** Releases a list of parts. */
rustscape_status rustscape_assembly_parts_release(
    rustscape_assembly_parts *parts);

/**
 * Gives the features of a part, which can be null if it is the only one. Holes
 * come first, then pins, then flat faces, the largest first.
 */
rustscape_status rustscape_assembly_list_features(
    const rustscape_assembly *assembly,
    const char *part,
    rustscape_assembly_features **features);

/** Gives the number of features. */
rustscape_status rustscape_assembly_features_count(
    const rustscape_assembly_features *features,
    size_t *count);

/** Gives a feature. The first has the index 0. */
rustscape_status rustscape_assembly_features_get(
    const rustscape_assembly_features *features,
    size_t index,
    rustscape_assembly_feature *feature);

/** Releases a list of features. */
rustscape_status rustscape_assembly_features_release(
    rustscape_assembly_features *features);

/** Gives the bodies in the order of the file. */
rustscape_status rustscape_assembly_list_bodies(
    const rustscape_assembly *assembly,
    rustscape_assembly_bodies **bodies);

/** Gives the number of bodies. */
rustscape_status rustscape_assembly_bodies_count(
    const rustscape_assembly_bodies *bodies,
    size_t *count);

/** Gives a body. The first has the index 0. */
rustscape_status rustscape_assembly_bodies_get(
    const rustscape_assembly_bodies *bodies,
    size_t index,
    rustscape_assembly_body *body);

/** Releases a list of bodies. */
rustscape_status rustscape_assembly_bodies_release(
    rustscape_assembly_bodies *bodies);

/**
 * Gives the joints that the shapes suggest, those with the highest confidence
 * first. `notes` gets what is not certain or not possible, and can be null.
 */
rustscape_status rustscape_assembly_list_joints(
    const rustscape_assembly *assembly,
    rustscape_assembly_joints **joints,
    rustscape_messages **notes);

/** Gives the number of joints. */
rustscape_status rustscape_assembly_joints_count(
    const rustscape_assembly_joints *joints,
    size_t *count);

/** Gives a joint. The first has the index 0. */
rustscape_status rustscape_assembly_joints_get(
    const rustscape_assembly_joints *joints,
    size_t index,
    rustscape_assembly_joint *joint);

/** Gives another kind that the shapes permit for a joint. It belongs to the list. */
rustscape_status rustscape_assembly_joints_other(
    const rustscape_assembly_joints *joints,
    size_t index,
    size_t other,
    const char **kind);

/** Releases a list of joints. */
rustscape_status rustscape_assembly_joints_release(
    rustscape_assembly_joints *joints);

/**
 * Makes a mechanism in which every use of a part is a body that keeps its place
 * in the file. The options must have a density. No file is written.
 */
rustscape_status rustscape_assembly_write(
    const rustscape_assembly *assembly,
    const rustscape_assembly_options *options,
    rustscape_assembly_text **text);

/**
 * Puts joints into a text in place of those that keep the bodies at their places.
 *
 * `joints` has `count` places in the list of `rustscape_assembly_list_joints`.
 * `kinds` has another kind for each of them, or an empty text for the one that is
 * proposed; `names` has its name, or an empty text for one that is made. Both can
 * be null. `base` is the body from which the others are reached; it can be null
 * if the text already says which of two bodies hangs on the other.
 */
rustscape_status rustscape_assembly_accept(
    const rustscape_assembly *assembly,
    const char *old,
    const size_t *joints,
    const char *const *kinds,
    const char *const *names,
    size_t count,
    const char *base,
    rustscape_assembly_text **text);

/**
 * Puts all joints into a text that are clear and that it does not have yet, as
 * `rustscape_assembly_accept` does.
 */
rustscape_status rustscape_assembly_accept_clear(
    const rustscape_assembly *assembly,
    const char *old,
    const char *base,
    rustscape_assembly_text **text);

/**
 * Brings a text up to date with a newer state of the file that it was made from.
 * Joints, names and comments of the user stay. The options are about new parts,
 * and can be null.
 */
rustscape_status rustscape_assembly_update(
    const rustscape_assembly *assembly,
    const char *old,
    const rustscape_assembly_options *options,
    rustscape_assembly_text **text);

/** Gives the mechanism in Scape. The text belongs to the object. */
rustscape_status rustscape_assembly_text_get(
    const rustscape_assembly_text *text,
    const char **own);

/** Gives warnings and notes, such as which bodies have no joint yet. */
rustscape_status rustscape_assembly_text_messages(
    const rustscape_assembly_text *text,
    rustscape_messages **messages);

/** Gives the number of changes that an update found. */
rustscape_status rustscape_assembly_text_change_count(
    const rustscape_assembly_text *text,
    size_t *count);

/** Gives a change. The first has the index 0. */
rustscape_status rustscape_assembly_text_change(
    const rustscape_assembly_text *text,
    size_t index,
    rustscape_assembly_change *change);

/** Gives the name of a body that a change is about. It belongs to the object. */
rustscape_status rustscape_assembly_text_change_body(
    const rustscape_assembly_text *text,
    size_t index,
    size_t body,
    const char **name);

/** Releases a text. */
rustscape_status rustscape_assembly_text_release(rustscape_assembly_text *text);

/* --------------------------------------------------------------------------
 * Models, and models that are compiled.
 * -------------------------------------------------------------------------- */

/** Gives the name of the component, which belongs to the model. */
rustscape_status rustscape_model_name(
    const rustscape_model *model,
    const char **name);

/** Gives what is probably wrong but does not prevent using the model. */
rustscape_status rustscape_model_warnings(
    const rustscape_model *model,
    rustscape_messages **messages);

/**
 * Gives all parameters. Those that do not decide the shape of the model can be
 * made adjustable.
 */
rustscape_status rustscape_model_parameters(
    const rustscape_model *model,
    rustscape_channels **parameters);

/** Prepares a model for running. */
rustscape_status rustscape_model_compile(
    const rustscape_model *model,
    const rustscape_compile_options *options,
    rustscape_compiled **compiled);

/** Releases a model. Compiled models made from it stay. */
rustscape_status rustscape_model_release(rustscape_model *model);

/** Gives the name of the component, which belongs to the compiled model. */
rustscape_status rustscape_compiled_name(
    const rustscape_compiled *compiled,
    const char **name);

/** Gives the inputs, which a run or a function supplies. */
rustscape_status rustscape_compiled_inputs(
    const rustscape_compiled *compiled,
    rustscape_channels **inputs);

/** Gives the parameters that can change without compiling again. */
rustscape_status rustscape_compiled_parameters(
    const rustscape_compiled *compiled,
    rustscape_channels **parameters);

/**
 * Gives everything that a run computes: variables, inputs, and the derivatives
 * that the model uses, such as `der(x)`.
 */
rustscape_status rustscape_compiled_variables(
    const rustscape_compiled *compiled,
    rustscape_channels **variables);

/** Gives the functions that the program must supply. */
rustscape_status rustscape_compiled_functions(
    const rustscape_compiled *compiled,
    rustscape_signatures **functions);

/**
 * Looks for mistakes that show only when the equations are solved, such as
 * missing ones, by solving for the start of a run. Gives warnings; `messages`
 * can be null.
 */
rustscape_status rustscape_compiled_check(
    const rustscape_compiled *compiled,
    rustscape_messages **messages);

/** Converts a value of something in the model from a unit to SI units. */
rustscape_status rustscape_compiled_to_si(
    const rustscape_compiled *compiled,
    const char *name,
    double value,
    const char *unit,
    double *result);

/** Converts a value of something in the model from SI units to a unit. */
rustscape_status rustscape_compiled_from_si(
    const rustscape_compiled *compiled,
    const char *name,
    double value,
    const char *unit,
    double *result);

/** Prepares a run. Nothing is computed until it starts. */
rustscape_status rustscape_compiled_simulate(
    const rustscape_compiled *compiled,
    const rustscape_options *options,
    rustscape_simulation **simulation);

/** Releases a compiled model. Simulations made from it stay. */
rustscape_status rustscape_compiled_release(rustscape_compiled *compiled);

/* --------------------------------------------------------------------------
 * Simulations.
 *
 * Only one thread can use a simulation at a time; a second one is refused with
 * `RUSTSCAPE_STATUS_INVALID_ARGUMENT`. It can move from thread to thread.
 *
 * Values are in the unit that is named, or in SI units if it is null.
 * -------------------------------------------------------------------------- */

/** Whether a run went as far as it should. */
typedef int32_t rustscape_progress;
enum {
  /** It reached the time. */
  RUSTSCAPE_PROGRESS_REACHED = 0,
  /** It was cancelled before. It can go on. */
  RUSTSCAPE_PROGRESS_CANCELLED = 1,
  /** The model paused it, as `$stop` in Verilog-A does. It can go on. */
  RUSTSCAPE_PROGRESS_PAUSED = 2,
  /** The model ended it, as `$finish` in Verilog-A does. It goes no further. */
  RUSTSCAPE_PROGRESS_FINISHED = 3
};

/** Sets an input or an adjustable parameter from the present time on. */
rustscape_status rustscape_simulation_set(
    rustscape_simulation *simulation,
    const char *name,
    double value,
    const char *unit);

/**
 * Lets an input grow at a constant rate for each second, beginning with a value
 * at the present time.
 */
rustscape_status rustscape_simulation_set_ramp(
    rustscape_simulation *simulation,
    const char *name,
    double value,
    double rate,
    const char *unit);

/**
 * Lets a function of the program supply an input, until the input is set again.
 *
 * The simulation, its snapshots and its copies for analyses keep the function.
 * `release` is called when the last of them is gone, or before this function
 * returns if it fails. The only exception is a struct that cannot be read,
 * because it is null or has a wrong size.
 */
rustscape_status rustscape_simulation_set_input_function(
    rustscape_simulation *simulation,
    const char *name,
    const rustscape_input_function *function);

/**
 * Supplies a function that the equations of the model call.
 *
 * `user` is passed to it. `release` can be null; it is called with `user` once,
 * when nothing needs the function any more, or before this function returns if
 * it fails.
 */
rustscape_status rustscape_simulation_set_function(
    rustscape_simulation *simulation,
    const char *name,
    rustscape_equation_function function,
    void *user,
    rustscape_release_function release);

/**
 * Finds the values that the run starts from. Advancing does this too if it was
 * not done before.
 */
rustscape_status rustscape_simulation_start(rustscape_simulation *simulation);

/**
 * Advances to a time in seconds.
 *
 * `progress` gets one of `rustscape_progress`. It can be null if nothing
 * cancels the run. If this fails, the simulation stays at the last good step,
 * its results can be read, and it can go on once the cause is gone.
 */
rustscape_status rustscape_simulation_advance_to(
    rustscape_simulation *simulation,
    double time,
    int32_t *progress);

/** Advances by a time in seconds, like `rustscape_simulation_advance_to`. */
rustscape_status rustscape_simulation_advance_by(
    rustscape_simulation *simulation,
    double time,
    int32_t *progress);

/**
 * Advances to the `stop` time of the options, like
 * `rustscape_simulation_advance_to`.
 */
rustscape_status rustscape_simulation_run(
    rustscape_simulation *simulation,
    int32_t *progress);

/**
 * Lets everything happen that the model does at the end, such as
 * `@(final_step)` in Verilog-A. The run is over then and advances no further.
 * Models without such events need no end. Fails if the run has not started.
 */
rustscape_status rustscape_simulation_finish(rustscape_simulation *simulation);

/** Gives the present time in seconds. */
rustscape_status rustscape_simulation_time(
    const rustscape_simulation *simulation,
    double *time);

/** Gives 1 if the start of the run has been computed, otherwise 0. */
rustscape_status rustscape_simulation_is_started(
    const rustscape_simulation *simulation,
    int32_t *started);

/**
 * Gives the present value of a variable, input or adjustable parameter. Before
 * the start, only inputs and parameters have values.
 */
rustscape_status rustscape_simulation_value(
    const rustscape_simulation *simulation,
    const char *name,
    const char *unit,
    double *value);

/** Saves the present state. This is cheap; results are not copied. */
rustscape_status rustscape_simulation_snapshot(
    const rustscape_simulation *simulation,
    rustscape_snapshot **snapshot);

/**
 * Returns to a saved state, any number of times. The snapshot can be one of
 * another simulation of the same compiled model.
 */
rustscape_status rustscape_simulation_restore(
    rustscape_simulation *simulation,
    const rustscape_snapshot *snapshot);

/** Releases a snapshot. */
rustscape_status rustscape_snapshot_release(rustscape_snapshot *snapshot);

/**
 * Makes a canceller for the runs of a simulation. Make it before the run
 * begins.
 */
rustscape_status rustscape_simulation_canceller(
    const rustscape_simulation *simulation,
    rustscape_canceller **canceller);

/** Makes a canceller for the options of a study. */
rustscape_status rustscape_canceller_new(rustscape_canceller **canceller);

/**
 * Asks a run to end after its present step, or a study to end soon. If the
 * simulation is not running, its next advance stops at once. A study that was
 * cancelled stays so, and the canceller cannot be used for another one.
 */
rustscape_status rustscape_canceller_cancel(rustscape_canceller *canceller);

/** Releases a canceller. */
rustscape_status rustscape_canceller_release(rustscape_canceller *canceller);

/**
 * Gives the results so far. They never change; a simulation that goes on
 * continues with a list of its own. To do so it copies them, so do not keep
 * them while advancing in many small steps.
 */
rustscape_status rustscape_simulation_results(
    const rustscape_simulation *simulation,
    rustscape_results **results);

/**
 * Writes a page in HTML that shows the mechanisms of the model in motion. All
 * is in this one file, which works without a network. `plots` are patterns of
 * recorded variables to be plotted beside it, and may be null if `plot_count`
 * is 0. `title` may be null, and is then the name of the model. The positions
 * of all joints must be recorded, as they are by default.
 */
rustscape_status rustscape_simulation_save_view(
    const rustscape_simulation *simulation,
    const char *path,
    const char *const *plots,
    size_t plot_count,
    const char *title);

/** Gives the energy accounts so far, for a run with the option `energy`. */
rustscape_status rustscape_simulation_energy(
    const rustscape_simulation *simulation,
    rustscape_energy **energy);

/** Gives the steps, iterations, events and elapsed time so far. */
rustscape_status rustscape_simulation_summary(
    const rustscape_simulation *simulation,
    rustscape_summary **summary);

/** Gives problems that did not prevent the run, with those of the model. */
rustscape_status rustscape_simulation_warnings(
    const rustscape_simulation *simulation,
    rustscape_messages **messages);

/** Releases a simulation. Its results and snapshots stay. */
rustscape_status rustscape_simulation_release(rustscape_simulation *simulation);

/* --------------------------------------------------------------------------
 * What a model writes.
 *
 * Programs in Verilog-A and digital Verilog show texts, for example with
 * `$display` and `$warning`.
 * -------------------------------------------------------------------------- */

/** How serious something is that a model wrote. */
typedef int32_t rustscape_level;
enum {
  /** Ordinary output, as with `$display`. */
  RUSTSCAPE_LEVEL_OUTPUT = 0,
  /** Information about the run. */
  RUSTSCAPE_LEVEL_INFO = 1,
  /** A warning. */
  RUSTSCAPE_LEVEL_WARNING = 2,
  /** An error, after which the run went on. */
  RUSTSCAPE_LEVEL_ERROR = 3,
  /** An error that ended the run. */
  RUSTSCAPE_LEVEL_FATAL = 4
};

/**
 * Something that a model wrote. Set `size` before asking for it. The texts
 * belong to the list.
 */
struct rustscape_model_message {
  /** The size of this struct. */
  size_t size;
  /** The time in seconds. */
  double time;
  /** One of `rustscape_level`. */
  int32_t level;
  /** The line of the task in the file, from one, or 0 if it is not known. */
  uint32_t line;
  /** The file, or null if it is not known. */
  const char *file;
  /**
   * What it says. Ordinary output has its own line breaks, others have none at
   * the end.
   */
  const char *text;
};

/** Takes what the model has written since the start or the last call. */
rustscape_status rustscape_simulation_take_messages(
    rustscape_simulation *simulation,
    rustscape_model_messages **messages);

/** Gives the number of messages. */
rustscape_status rustscape_model_messages_count(
    const rustscape_model_messages *messages,
    size_t *count);

/** Gives a message. The first has the index 0. */
rustscape_status rustscape_model_messages_get(
    const rustscape_model_messages *messages,
    size_t index,
    rustscape_model_message *message);

/** Releases a list of messages. */
rustscape_status rustscape_model_messages_release(
    rustscape_model_messages *messages);

/* --------------------------------------------------------------------------
 * Results.
 *
 * Results never change, and any number of threads can read them. A column is a
 * plain list of numbers in SI units, one for each recorded moment. It is not a
 * copy: it stays valid until the results are released, whatever happens to
 * the simulation.
 * -------------------------------------------------------------------------- */

/** Units in files. */
typedef int32_t rustscape_units;
enum {
  /** The unit that each variable was declared with. */
  RUSTSCAPE_UNITS_DECLARED = 0,
  /** SI units. */
  RUSTSCAPE_UNITS_SI = 1
};

/**
 * A change of the mode of a chart. Set `size` before asking for it. The texts
 * belong to the results.
 */
struct rustscape_mode_change {
  /** The size of this struct. */
  size_t size;
  /** The time in seconds. */
  double time;
  /** The name of the chart. */
  const char *chart;
  /** The mode that was left, or null at the start. */
  const char *from;
  /** The mode that became active. */
  const char *to;
};

/** Gives the name of the model, which belongs to the results. */
rustscape_status rustscape_results_model(
    const rustscape_results *results,
    const char **name);

/** Gives the number of recorded moments, which is the length of every column. */
rustscape_status rustscape_results_count(
    const rustscape_results *results,
    size_t *count);

/** Gives the recorded variables in the order of the columns. */
rustscape_status rustscape_results_columns(
    const rustscape_results *results,
    rustscape_channels **columns);

/**
 * Gives the recorded times in seconds, without a copy. At an event the same
 * time occurs twice or more: first with the values before the event and last
 * with those after it.
 */
rustscape_status rustscape_results_times(
    const rustscape_results *results,
    const double **values,
    size_t *count);

/** Gives the values of a variable in SI units, without a copy. */
rustscape_status rustscape_results_column(
    const rustscape_results *results,
    const char *name,
    const double **values,
    size_t *count);

/**
 * Gives the values of the column with an index, like
 * `rustscape_results_column`.
 */
rustscape_status rustscape_results_column_at(
    const rustscape_results *results,
    size_t index,
    const double **values,
    size_t *count);

/**
 * Copies the values of a variable in a unit, or in SI units if it is null.
 *
 * `values` has room for `capacity` numbers, and `count` gets the number of
 * values. If `values` is null, only `count` is written. This also works for
 * results that are partly in a file.
 */
rustscape_status rustscape_results_values(
    const rustscape_results *results,
    const char *name,
    const char *unit,
    double *values,
    size_t capacity,
    size_t *count);

/**
 * Gives the nominal frequency in hertz of a model that was compiled with
 * `phasor`, or 0 for one that was not.
 */
rustscape_status rustscape_results_phasor_frequency(
    const rustscape_results *results,
    double *frequency);

/**
 * Computes the peak amplitude of a variable that alternates, such as `load.i`,
 * at each recorded time, in a unit, or in SI units if it is null.
 *
 * `values`, `capacity` and `count` are those of `rustscape_results_values`.
 */
rustscape_status rustscape_results_amplitude(
    const rustscape_results *results,
    const char *name,
    const char *unit,
    double *values,
    size_t capacity,
    size_t *count);

/**
 * Computes the phase of a variable that alternates in radians: zero for
 * `sin(2*pi*f*time)`, and positive for what is ahead of it.
 *
 * `values`, `capacity` and `count` are those of `rustscape_results_values`.
 */
rustscape_status rustscape_results_phase(
    const rustscape_results *results,
    const char *name,
    double *values,
    size_t capacity,
    size_t *count);

/**
 * Computes a variable of the model without phasors at `count` times in
 * seconds, in a unit, or in SI units if it is null. `values` has room for as
 * many numbers. Between recorded moments, amplitudes are interpolated
 * linearly.
 */
rustscape_status rustscape_results_waveform(
    const rustscape_results *results,
    const char *name,
    const char *unit,
    const double *times,
    size_t count,
    double *values);

/**
 * Gives the names of the modes that the values of a variable stand for, if it
 * is the active mode of a chart: the value 0 is the first of them. For other
 * variables it gives a null pointer.
 */
rustscape_status rustscape_results_modes(
    const rustscape_results *results,
    const char *name,
    rustscape_names **modes);

/** Gives the number of changes of modes, including those at the start. */
rustscape_status rustscape_results_mode_change_count(
    const rustscape_results *results,
    size_t *count);

/** Gives a change of a mode. The first has the index 0. */
rustscape_status rustscape_results_mode_change(
    const rustscape_results *results,
    size_t index,
    rustscape_mode_change *change);

/** Gives the number of recorded events. */
rustscape_status rustscape_results_event_count(
    const rustscape_results *results,
    size_t *count);

/**
 * Gives the rows just before and just after an event, as positions in the
 * columns.
 */
rustscape_status rustscape_results_event(
    const rustscape_results *results,
    size_t index,
    size_t *before,
    size_t *after);

/**
 * Writes the results to a file. Its ending chooses the format: `.csv`,
 * `.parquet` or `.arrow`. `units` is one of `rustscape_units`.
 */
rustscape_status rustscape_results_save(
    const rustscape_results *results,
    const char *path,
    int32_t units);

/** Releases results. Columns that were taken from them are not valid any more. */
rustscape_status rustscape_results_release(rustscape_results *results);

/* --------------------------------------------------------------------------
 * Runs of models in pieces, and places where a model could be split.
 * `docs/large-networks.md` explains both.
 * -------------------------------------------------------------------------- */

/** The largest error of a coupler during a run. Set `size` before asking for it. */
struct rustscape_coupler {
  /** The size of this struct. */
  size_t size;
  /** The name of the coupler, which belongs to the run. */
  const char *name;
  /** The largest value of its variables that begin with `gap_`, in SI units. */
  double error;
  /** The largest value of the same kind at its ends. */
  double largest;
};

/** A component that a coupler could replace. Set `size` before asking for it. */
struct rustscape_split_place {
  /** The size of this struct. */
  size_t size;
  /** The name of the component, which belongs to the places. */
  const char *component;
  /** The coupler that can stand for it, which belongs to the places. */
  const char *coupler;
  /** 1 if it is one of those that should be replaced together, otherwise 0. */
  int32_t together;
  /** A delay in seconds with which the error should be about one percent. */
  double delay_time;
  /** The error to expect from it, in the SI unit of the flow through the component. */
  double error;
  /** The largest flow through the component during the run. */
  double largest;
  /** How many times faster the run would be with this coupler alone. */
  double gain;
};

/**
 * Splits a model at the couplers in it and runs it. The options need an `interval`,
 * because each piece has steps of its own, and `threads` is the number of pieces that are
 * computed at the same time.
 */
rustscape_status rustscape_model_run_split(
    const rustscape_model *model,
    const rustscape_compile_options *compiling,
    const rustscape_options *running,
    rustscape_split **split);

/** Gives everything that the pieces recorded, as if the model had run in one piece. */
rustscape_status rustscape_split_results(
    const rustscape_split *split,
    rustscape_results **results);

/** Gives the number of couplers between pieces. */
rustscape_status rustscape_split_count(
    const rustscape_split *split,
    size_t *count);

/** Gives the error of a coupler. They are sorted by name. */
rustscape_status rustscape_split_get(
    const rustscape_split *split,
    size_t index,
    rustscape_coupler *coupler);

/** Gives problems that did not prevent the run, beside those of the model. */
rustscape_status rustscape_split_warnings(
    const rustscape_split *split,
    rustscape_messages **messages);

/** Gives a text for people about the pieces and the errors, which belongs to the run. */
rustscape_status rustscape_split_text(
    const rustscape_split *split,
    const char **text);

/** Releases a run in pieces. Results made from it stay. */
rustscape_status rustscape_split_release(rustscape_split *split);

/**
 * Runs a model once in one piece and proposes components that a coupler could replace,
 * with the gain and the error to expect. Splits nothing.
 */
rustscape_status rustscape_model_places_to_split(
    const rustscape_model *model,
    const rustscape_compile_options *compiling,
    const rustscape_options *running,
    rustscape_split_places **places);

/** Gives the number of places. */
rustscape_status rustscape_split_places_count(
    const rustscape_split_places *places,
    size_t *count);

/** Gives a place. The best comes first. */
rustscape_status rustscape_split_places_get(
    const rustscape_split_places *places,
    size_t index,
    rustscape_split_place *place);

/**
 * Gives a text for people, which belongs to the places. If nothing is to be gained, it says
 * why.
 */
rustscape_status rustscape_split_places_text(
    const rustscape_split_places *places,
    const char **text);

/** Releases a list of places. */
rustscape_status rustscape_split_places_release(rustscape_split_places *places);

/* --------------------------------------------------------------------------
 * Energy accounts and the summary of a run.
 * -------------------------------------------------------------------------- */

/**
 * The energy that a component exchanged, in joules. Set `size` before asking
 * for it. `absorbed = stored + dissipated - supplied + unresolved` always
 * holds.
 */
struct rustscape_energy_account {
  /** The size of this struct. */
  size_t size;
  /** The name of the component, which belongs to the energy accounts. */
  const char *component;
  /** 1 if it is known how much of the energy is stored, otherwise 0. */
  int32_t resolved;
  /** Energy received through the ports minus energy given away there. */
  double absorbed;
  /** Energy that the component brought into the model, as a source does. */
  double supplied;
  /** Increase of the energy stored in the component. */
  double stored;
  /**
   * Energy that was lost, usually as heat. What leaves through a thermal port
   * is not lost.
   */
  double dissipated;
  /**
   * Energy received by a component for which it is not known how much of it
   * is stored.
   */
  double unresolved;
  /** The size of all energy that passed the ports in either direction. */
  double exchanged;
  /** Energy that was lost, added up over the steps with a loss. */
  double lost;
  /** Energy that came from nowhere, added up over the steps with a gain. */
  double gained;
  /** The least value that `absorbed` had at any moment. */
  double lowest;
  /**
   * The difference to losses that the component declares, or NaN if it
   * declares none.
   */
  double mismatch;
  /**
   * Energy that left as heat through thermal ports, minus what entered there.
   * It is a part of `absorbed`, with the opposite sign, and not of
   * `dissipated`.
   */
  double heat;
};

/** The numbers of a summary. Set `size` before asking for them. */
struct rustscape_work {
  /** The size of this struct. */
  size_t size;
  /** The time reached in seconds. */
  double time;
  /** Accepted steps. */
  uint64_t steps;
  /** Steps that were computed but thrown away. */
  uint64_t rejected_steps;
  /** Iterations of Newton's method. */
  uint64_t newton_iterations;
  /** Factorisations of the matrix of the equations. */
  uint64_t factorisations;
  /** Moments at which an event interrupted the integration. */
  uint64_t events;
  /** Seconds spent in the simulator. */
  double elapsed;
};

/**
 * A condition that caused events. Set `size` before asking for it. The texts
 * belong to the summary.
 */
struct rustscape_event_source {
  /** The size of this struct. */
  size_t size;
  /** How often it caused an event. */
  uint64_t count;
  /** The component it belongs to. */
  const char *component;
  /** What happened, and where it was written. */
  const char *text;
};

/** Gives the number of accounts. */
rustscape_status rustscape_energy_count(
    const rustscape_energy *energy,
    size_t *count);

/** Gives the account of a component. They are sorted by name. */
rustscape_status rustscape_energy_get(
    const rustscape_energy *energy,
    size_t index,
    rustscape_energy_account *account);

/** Gives the sum of all accounts, whose name is `total`. */
rustscape_status rustscape_energy_total(
    const rustscape_energy *energy,
    rustscape_energy_account *account);

/** Gives a table for people, which belongs to the energy accounts. */
rustscape_status rustscape_energy_text(
    const rustscape_energy *energy,
    const char **text);

/** Releases energy accounts. */
rustscape_status rustscape_energy_release(rustscape_energy *energy);

/** Gives the numbers of a summary. */
rustscape_status rustscape_summary_get(
    const rustscape_summary *summary,
    rustscape_work *work);

/** Gives the number of conditions that caused events. */
rustscape_status rustscape_summary_source_count(
    const rustscape_summary *summary,
    size_t *count);

/** Gives a condition that caused events. The most frequent has the index 0. */
rustscape_status rustscape_summary_source(
    const rustscape_summary *summary,
    size_t index,
    rustscape_event_source *source);

/** Gives the summary as a text for people, which belongs to the summary. */
rustscape_status rustscape_summary_text(
    const rustscape_summary *summary,
    const char **text);

/** Releases a summary. */
rustscape_status rustscape_summary_release(rustscape_summary *summary);

/* --------------------------------------------------------------------------
 * Why a run did what it did.
 * -------------------------------------------------------------------------- */

/**
 * The head of an answer. Set `size` before asking for it. The texts belong to
 * the explanation. All values are in SI units, and NaN stands for a number that
 * is missing.
 */
struct rustscape_answer {
  /** The size of this struct. */
  size_t size;
  /** The question: `value`, `change` or `slow`. */
  const char *question;
  /** The variable, or an empty text for a slow stretch. */
  const char *name;
  /** The component that the variable belongs to, or an empty text. */
  const char *component;
  /** The unit in which the variable was declared. */
  const char *unit;
  /** The SI unit of all values. */
  const char *si_unit;
  /**
   * What determines a value: `equation`, `group`, `state`, `event`, `input`,
   * `parameter` or `signal`. Empty for the other questions.
   */
  const char *determination;
  /** When the span begins, in seconds, or the moment of a value. */
  double from;
  /** When the span ends, in seconds, or the moment of a value. */
  double to;
  /**
   * The value at the beginning; NaN for a value at one moment. For a slow
   * stretch, the mean step before it.
   */
  double before;
  /** The value at the end. For a slow stretch, its mean step. */
  double after;
  /** What the contributions leave of the change, or the terms of the value. */
  double remainder;
  /** 1 if more than a tenth of a change is not explained, otherwise 0. */
  int32_t doubtful;
  /**
   * 1 if the terms add up to the value. If the equation cannot be solved for
   * the variable, they add up to zero, and this is 0.
   */
  int32_t solved;
  /** How many reasons there are. */
  size_t reason_count;
};

/**
 * One line of an answer. Set `size` before asking for it. The texts belong to
 * the explanation.
 */
struct rustscape_reason {
  /** The size of this struct. */
  size_t size;
  /**
   * What it is. For a value: `equation`, `term`, `condition`, `variable`,
   * `share`, `event` or `rate`. For a change: `state`, `input`, `parameter`,
   * `event`, `signal` or `time`. For a slow stretch: `work`, `limit`, `event`,
   * `failed` or `component`.
   */
  const char *kind;
  /**
   * The variable, term, equation or condition. Empty if its text is too long to
   * be useful.
   */
  const char *name;
  /** The component that it belongs to; the name of the model for the outermost. */
  const char *component;
  /** Where it was written, or what it was made from. Empty without a place. */
  const char *place;
  /** The file of the place, or an empty text. */
  const char *file;
  /** The line of the place, counted from one, or 0. */
  uint32_t line;
  /** The column of the place, counted from one, or 0. */
  uint32_t column;
  /**
   * What it contributes, or its value. For a condition 1 if it holds and 0 if
   * not.
   */
  double value;
  /** When it happened first, in seconds. */
  double time;
  /** How often it happened, or 0 if that has no meaning. */
  uint64_t count;
  /** How many variables there are to ask about next. */
  size_t variable_count;
  /** How deep it lies: 0, or more for reasons behind a `rate`. */
  uint32_t level;
  /** Leave this out. */
  uint32_t reserved;
};

/**
 * Says why a variable has its value at a time in seconds: the equation that
 * determines it, with its terms. The run is made again up to this time, which
 * needs functions of the program that give the same results again; the
 * simulation itself stays as it is.
 */
rustscape_status rustscape_simulation_explain_value(
    const rustscape_simulation *simulation,
    const char *name,
    double time,
    rustscape_explanation **explanation);

/**
 * Says what a change of a variable over a span comes from: states that were
 * changing already, inputs, the time and events. The contributions and the
 * remainder add up to the change.
 */
rustscape_status rustscape_simulation_explain_change(
    const rustscape_simulation *simulation,
    const char *name,
    double from,
    double to,
    rustscape_explanation **explanation);

/**
 * Says what made a span of the run slow: which variables limited the steps,
 * which events came again and again, and which equations could not be solved at
 * once.
 */
rustscape_status rustscape_simulation_explain_slow(
    const rustscape_simulation *simulation,
    double from,
    double to,
    rustscape_explanation **explanation);

/** Gives the head of an answer. */
rustscape_status rustscape_explanation_get(
    const rustscape_explanation *explanation,
    rustscape_answer *answer);

/** Gives the number of reasons, which the head has as well. */
rustscape_status rustscape_explanation_reason_count(
    const rustscape_explanation *explanation,
    size_t *count);

/** Gives a reason. For each kind, the largest comes first. */
rustscape_status rustscape_explanation_reason(
    const rustscape_explanation *explanation,
    size_t index,
    rustscape_reason *reason);

/**
 * Gives the name of a variable to ask about next, by the index of its reason and
 * its own. It belongs to the explanation.
 */
rustscape_status rustscape_explanation_variable(
    const rustscape_explanation *explanation,
    size_t reason,
    size_t index,
    const char **name);

/** Gives the answer for people, which belongs to the explanation. */
rustscape_status rustscape_explanation_text(
    const rustscape_explanation *explanation,
    const char **text);

/** Gives the answer as a text in JSON, which belongs to the explanation. */
rustscape_status rustscape_explanation_json(
    const rustscape_explanation *explanation,
    const char **json);

/** Releases an explanation. */
rustscape_status rustscape_explanation_release(
    rustscape_explanation *explanation);

/* --------------------------------------------------------------------------
 * Operating points.
 *
 * An analysis takes a simulation as the pattern for runs of its own, with its
 * options, functions and present inputs and parameters. The simulation stays
 * as it is, but cannot be used by others meanwhile.
 * -------------------------------------------------------------------------- */

/** What a point is needed for. Programs in Verilog-A can ask for this. */
typedef int32_t rustscape_analysis;
enum {
  /** Only an operating point. */
  RUSTSCAPE_ANALYSIS_OPERATING_POINT = 0,
  /** A simulation in time. */
  RUSTSCAPE_ANALYSIS_TRANSIENT = 1,
  /** Small signals around an operating point. */
  RUSTSCAPE_ANALYSIS_FREQUENCY = 2,
  /** Noise around an operating point. */
  RUSTSCAPE_ANALYSIS_NOISE = 3
};

/**
 * What to hold and what to find. There must be as many unknown quantities as
 * fixed ones; fixing a moving state does not count.
 */
struct rustscape_trim_request {
  /** The size of this struct. */
  size_t size;
  /** Variables, or derivatives such as `der(x)`, that must have a value. */
  const char *const *fixed_names;
  /** Their values in SI units. */
  const double *fixed_values;
  /** How many there are. */
  size_t fixed_count;
  /**
   * States that need not rest, such as the position of a vehicle at constant
   * speed.
   */
  const char *const *moving;
  /** How many there are. */
  size_t moving_count;
  /** Inputs and adjustable parameters to find. */
  const rustscape_unknowns *free;
};

/**
 * How well one equation is satisfied. Set `size` before asking for it. The
 * texts belong to the report.
 */
struct rustscape_equation {
  /** The size of this struct. */
  size_t size;
  /** The component that the equation belongs to. */
  const char *component;
  /** The equation, unless it is too long, or what it belongs to. */
  const char *text;
  /** 1 if this is within the tolerance of the run, otherwise 0. */
  int32_t satisfied;
  /** The difference of both sides in SI units. */
  double error;
  /** The same relative to the terms of the equation. */
  double relative_error;
};

/**
 * A name with a value in its SI unit. Set `size` before asking for it. The
 * texts belong to the report.
 */
struct rustscape_quantity {
  /** The size of this struct. */
  size_t size;
  /** The name. */
  const char *name;
  /** The SI unit. */
  const char *unit;
  /** The value. */
  double value;
};

/**
 * Finds values at which every state of the model rests.
 *
 * `rest` gets a new simulation that stands at this point; it can be asked for
 * values, continued or linearised. `report` gets a report, and can be null.
 */
rustscape_status rustscape_simulation_operating_point(
    const rustscape_simulation *simulation,
    rustscape_simulation **rest,
    rustscape_point **report);

/**
 * Finds an operating point like `rustscape_simulation_operating_point`, but for
 * an analysis of small signals or noise around it. `analysis` is one of
 * `rustscape_analysis`. This makes a difference only for programs in Verilog-A
 * that ask for the kind of analysis.
 */
rustscape_status rustscape_simulation_operating_point_for(
    const rustscape_simulation *simulation,
    int32_t analysis,
    rustscape_simulation **rest,
    rustscape_point **report);

/** Sets the defaults. Pass the size of the struct. */
rustscape_status rustscape_trim_request_init(
    rustscape_trim_request *request,
    size_t size);

/**
 * Finds inputs and parameters that hold the model in a wanted condition. It
 * gives the same as `rustscape_simulation_operating_point`; ask `rest` for the
 * values that were found.
 */
rustscape_status rustscape_simulation_trim(
    const rustscape_simulation *simulation,
    const rustscape_trim_request *request,
    rustscape_simulation **rest,
    rustscape_point **report);

/** Gives 1 if every equation is satisfied, otherwise 0. */
rustscape_status rustscape_point_is_satisfied(
    const rustscape_point *point,
    int32_t *satisfied);

/** Gives the number of equations that hold at the point. */
rustscape_status rustscape_point_equation_count(
    const rustscape_point *point,
    size_t *count);

/** Gives an equation. The first has the index 0. */
rustscape_status rustscape_point_equation(
    const rustscape_point *point,
    size_t index,
    rustscape_equation *equation);

/** Gives the number of states of the model. */
rustscape_status rustscape_point_rate_count(
    const rustscape_point *point,
    size_t *count);

/**
 * Gives the rate of change of a state for each second. It is zero at rest. The
 * unit is that of the state.
 */
rustscape_status rustscape_point_rate(
    const rustscape_point *point,
    size_t index,
    rustscape_quantity *rate);

/** Releases a report. The simulation that came with it stays. */
rustscape_status rustscape_point_release(rustscape_point *point);

/* --------------------------------------------------------------------------
 * Linear models.
 * -------------------------------------------------------------------------- */

/** The matrices of a linear model. */
typedef int32_t rustscape_state_matrix;
enum {
  /** How states change with states. */
  RUSTSCAPE_STATE_MATRIX_A = 0,
  /** How states change with inputs. */
  RUSTSCAPE_STATE_MATRIX_B = 1,
  /** How outputs depend on states. */
  RUSTSCAPE_STATE_MATRIX_C = 2,
  /** How outputs depend directly on inputs. */
  RUSTSCAPE_STATE_MATRIX_D = 3,
  /** Factors of the rates of change, which only a descriptor form has. */
  RUSTSCAPE_STATE_MATRIX_E = 4
};

/**
 * Makes the linear model of small changes around the present values, from
 * inputs or adjustable parameters to variables.
 */
rustscape_status rustscape_simulation_linearise(
    const rustscape_simulation *simulation,
    const char *const *inputs,
    size_t input_count,
    const char *const *outputs,
    size_t output_count,
    rustscape_linear **linear);

/** Gives what to know about the point, such as conditions on their threshold. */
rustscape_status rustscape_linear_warnings(
    const rustscape_linear *linear,
    rustscape_messages **messages);

/**
 * Copies the poles in radians per second.
 *
 * `real` and `imaginary` each have room for `capacity` numbers, and `count`
 * gets the number of poles. If both are null, only `count` is written.
 */
rustscape_status rustscape_linear_poles(
    const rustscape_linear *linear,
    double *real,
    double *imaginary,
    size_t capacity,
    size_t *count);

/** Copies the zeros from an input to an output, like `rustscape_linear_poles`. */
rustscape_status rustscape_linear_zeros(
    const rustscape_linear *linear,
    const char *output,
    const char *input,
    double *real,
    double *imaginary,
    size_t capacity,
    size_t *count);

/**
 * Computes the response of an output to small oscillations of an input.
 *
 * `frequencies` are `count` numbers in Hz. The four lists after them each have
 * room for as many numbers, or are null if they are not needed: the real and
 * the imaginary part of the ratio in SI units, its size in decibels, and how
 * far the output is ahead in degrees, without jumps by whole turns.
 */
rustscape_status rustscape_linear_frequency_response(
    const rustscape_linear *linear,
    const char *output,
    const char *input,
    const double *frequencies,
    size_t count,
    double *real,
    double *imaginary,
    double *gain_db,
    double *phase);

/** Releases a linear model. */
rustscape_status rustscape_linear_release(rustscape_linear *linear);

/**
 * Gives the matrices of the smallest form. Fails if there is none, for example
 * because an output needs the rate of change of an input.
 */
rustscape_status rustscape_linear_state_space(
    const rustscape_linear *linear,
    rustscape_state_space **space);

/** Gives the names of the states x. */
rustscape_status rustscape_state_space_states(
    const rustscape_state_space *space,
    rustscape_channels **list);

/** Gives the names of the inputs u. */
rustscape_status rustscape_state_space_inputs(
    const rustscape_state_space *space,
    rustscape_channels **list);

/** Gives the names of the outputs y. */
rustscape_status rustscape_state_space_outputs(
    const rustscape_state_space *space,
    rustscape_channels **list);

/**
 * Gives a matrix, whose numbers belong to the state space. `which` is one of
 * `rustscape_state_matrix`.
 */
rustscape_status rustscape_state_space_matrix(
    const rustscape_state_space *space,
    int32_t which,
    rustscape_matrix *matrix);

/** Releases a state space. */
rustscape_status rustscape_state_space_release(rustscape_state_space *space);

/**
 * Gives the matrices with all variables of the equations. Fails if a signal is
 * delayed, and above 4000 variables.
 */
rustscape_status rustscape_linear_descriptor(
    const rustscape_linear *linear,
    rustscape_descriptor **descriptor);

/** Gives the names of the variables x. */
rustscape_status rustscape_descriptor_variables(
    const rustscape_descriptor *descriptor,
    rustscape_channels **list);

/**
 * Gives a matrix, whose numbers belong to the descriptor form. `which` is one of
 * `rustscape_state_matrix`. Inputs and outputs are in the order of the linear
 * model.
 */
rustscape_status rustscape_descriptor_matrix(
    const rustscape_descriptor *descriptor,
    int32_t which,
    rustscape_matrix *matrix);

/** Releases a descriptor form. */
rustscape_status rustscape_descriptor_release(rustscape_descriptor *descriptor);

/**
 * Computes frequencies from `from` to `to` in Hz that grow by a constant
 * factor, with about `per_decade` of them for each factor of ten.
 *
 * `frequencies` has room for `capacity` numbers, and `count` gets how many
 * there are. If `frequencies` is null, only `count` is written. Fails if the
 * range makes no sense or there would be more than ten million.
 */
rustscape_status rustscape_logarithmic(
    double from,
    double to,
    uint32_t per_decade,
    double *frequencies,
    size_t capacity,
    size_t *count);

/* --------------------------------------------------------------------------
 * Noise, and responses to the sources of a model.
 *
 * Every source of noise acts through the linear model of small changes around
 * the present values of a simulation. `rustscape_simulation_operating_point_for`
 * gives a simulation at rest. Densities are for positive frequencies only, in
 * the square of the SI unit for each hertz.
 * -------------------------------------------------------------------------- */

/**
 * A source of noise. Set `size` before asking for it. Texts and numbers belong
 * to `noise`.
 */
struct rustscape_noise_source {
  /** The size of this struct. */
  size_t size;
  /** The component. Empty for the model itself. */
  const char *component;
  /**
   * Its label, or the name of the source if it has none. Sources of one
   * component with the same label count as one.
   */
  const char *label;
  /** What it adds to each number of the density. */
  const double *values;
  /** How many there are. */
  size_t value_count;
};

/**
 * Computes the density of the noise at an output.
 *
 * `frequencies` are `count` numbers in Hz. `input` can be null; otherwise it is
 * an input or adjustable parameter, and noise is also referred to that.
 */
rustscape_status rustscape_simulation_noise(
    const rustscape_simulation *simulation,
    const char *output,
    const char *input,
    const double *frequencies,
    size_t count,
    rustscape_noise **noise);

/**
 * Adds up the noise at an output between two frequencies in Hz. The lower one
 * can be zero.
 *
 * `rms` gets the root of the mean square in the SI unit of the output. `noise`
 * can be null; otherwise it gets the mean square itself in the place of the
 * density, as a list with one number, and what each source adds to it.
 */
rustscape_status rustscape_simulation_noise_total(
    const rustscape_simulation *simulation,
    const char *output,
    double lowest,
    double highest,
    double *rms,
    rustscape_noise **noise);

/** Gives the output, and after it the input if there is one. */
rustscape_status rustscape_noise_channels(
    const rustscape_noise *noise,
    rustscape_channels **list);

/**
 * Gives the density of all noise at each frequency. The numbers belong to
 * `noise`.
 */
rustscape_status rustscape_noise_density(
    const rustscape_noise *noise,
    const double **values,
    size_t *count);

/**
 * Gives the density at the input that would cause that of the output. It is
 * infinite where the input has no effect. Fails if no input was named.
 */
rustscape_status rustscape_noise_input_density(
    const rustscape_noise *noise,
    const double **values,
    size_t *count);

/** Gives the number of sources. */
rustscape_status rustscape_noise_source_count(
    const rustscape_noise *noise,
    size_t *count);

/** Gives a source. The first has the index 0. */
rustscape_status rustscape_noise_get_source(
    const rustscape_noise *noise,
    size_t index,
    rustscape_noise_source *source);

/** Releases noise. */
rustscape_status rustscape_noise_release(rustscape_noise *noise);

/**
 * Computes the oscillation of an output that the sources of a program in
 * Verilog-A cause together.
 *
 * Only those count that act in the named analysis, as in `ac_stim("ac", 1)`;
 * null stands for `ac`. The lists are those of
 * `rustscape_linear_frequency_response`, with amplitudes in the SI unit of the
 * output instead of ratios.
 */
rustscape_status rustscape_simulation_stimulated(
    const rustscape_simulation *simulation,
    const char *output,
    const char *analysis,
    const double *frequencies,
    size_t count,
    double *real,
    double *imaginary,
    double *gain_db,
    double *phase);

/* --------------------------------------------------------------------------
 * Designs: which values a study tries.
 *
 * The names are those of adjustable parameters and inputs, and all values are
 * in SI units.
 * -------------------------------------------------------------------------- */

/** Shapes of distributions. */
typedef int32_t rustscape_distribution_kind;
enum {
  /**
   * Every value between both bounds is equally likely. `centre` and
   * `deviation` are not used.
   */
  RUSTSCAPE_DISTRIBUTION_KIND_UNIFORM = 0,
  /** The normal distribution with a mean and a standard deviation. */
  RUSTSCAPE_DISTRIBUTION_KIND_NORMAL = 1,
  /**
   * Positive values whose natural logarithm is normal. `centre` is the
   * median, and `deviation` the standard deviation of the logarithm.
   */
  RUSTSCAPE_DISTRIBUTION_KIND_LOG_NORMAL = 2
};

/** How a random value is distributed. This struct will never change. */
struct rustscape_distribution {
  /** One of `rustscape_distribution_kind`. */
  int32_t kind;
  /** The mean or median. */
  double centre;
  /** The standard deviation. */
  double deviation;
  /** The lowest value; `-INFINITY` if there is none. */
  double lower;
  /** The highest value; `INFINITY` if there is none. */
  double upper;
};

/**
 * Makes a design with every combination of some values. The last name changes
 * fastest.
 *
 * `values` has a list for each name, and `value_counts` says how long each is.
 */
rustscape_status rustscape_design_grid(
    const char *const *names,
    const double *const *values,
    const size_t *value_counts,
    size_t name_count,
    rustscape_design **design);

/**
 * Makes a design from a table with a row for each sample and a column for each
 * name, row after row.
 */
rustscape_status rustscape_design_list(
    const char *const *names,
    size_t name_count,
    const double *rows,
    size_t row_count,
    rustscape_design **design);

/**
 * Makes a design with independent random values. The same seed always gives
 * the same samples.
 */
rustscape_status rustscape_design_random(
    uint64_t seed,
    size_t sample_count,
    const char *const *names,
    const rustscape_distribution *distributions,
    size_t name_count,
    rustscape_design **design);

/** Gives the number of samples. */
rustscape_status rustscape_design_count(
    const rustscape_design *design,
    size_t *count);

/**
 * Copies the values of a sample in the order of the names. `values` has room
 * for `capacity` numbers, and `count` gets the number of values. If `values` is
 * null, only `count` is written.
 */
rustscape_status rustscape_design_sample(
    const rustscape_design *design,
    size_t index,
    double *values,
    size_t capacity,
    size_t *count);

/** Releases a design. */
rustscape_status rustscape_design_release(rustscape_design *design);

/* --------------------------------------------------------------------------
 * Studies: many runs with different values.
 * -------------------------------------------------------------------------- */

/** How a sample ended. */
typedef int32_t rustscape_sample_outcome;
enum {
  /** It was computed. */
  RUSTSCAPE_SAMPLE_OUTCOME_DONE = 0,
  /** It failed. The others went on. */
  RUSTSCAPE_SAMPLE_OUTCOME_FAILED = 1,
  /** The study was cancelled before the sample was finished. */
  RUSTSCAPE_SAMPLE_OUTCOME_CANCELLED = 2
};

/** How a study is computed. None of this changes its numbers. */
struct rustscape_sweep_options {
  /** The size of this struct. */
  size_t size;
  /** Number of threads, or 0 for one on each processor, the default. */
  size_t threads;
  /** 1 to keep the results of each run, and not only the values at the end. */
  int32_t keep;
  /**
   * Stops the study from another thread, or null. It must come from
   * `rustscape_canceller_new`.
   */
  const rustscape_canceller *canceller;
  /**
   * Is told after each sample how many are finished, or null. It is called by
   * one thread at a time, which need not be the one that began the study.
   */
  rustscape_progress_function progress;
  /** Is passed to `progress`. */
  void *user;
};

/**
 * One sample. Set `size` before asking for it. The numbers belong to the list
 * of samples.
 */
struct rustscape_sample {
  /** The size of this struct. */
  size_t size;
  /** One of `rustscape_sample_outcome`. */
  int32_t outcome;
  /** The values that were tried, in the order of the names of the design. */
  const double *values;
  /** How many there are. */
  size_t value_count;
  /** The variables at the end in SI units, in the order that was asked for. */
  const double *outputs;
  /** How many there are: 0 if the sample was not computed. */
  size_t output_count;
};

/** Sets the defaults. Pass the size of the struct. */
rustscape_status rustscape_sweep_options_init(
    rustscape_sweep_options *options,
    size_t size);

/**
 * Computes a run to the `stop` time for each sample of a design, and keeps the
 * values of some variables at the end.
 *
 * The samples are in the order of the design. One that fails does not stop the
 * others. A study that is cancelled is no error either.
 */
rustscape_status rustscape_simulation_sweep(
    const rustscape_simulation *simulation,
    const rustscape_design *design,
    const char *const *outputs,
    size_t output_count,
    const rustscape_sweep_options *options,
    rustscape_samples **samples);

/**
 * Calls a function of the program for each sample of a design, with a
 * simulation that has the values of the sample and has not started yet. This is
 * the way to study operating points or linear models.
 *
 * The function computes `output_count` numbers, which become the outputs of the
 * sample. It is called from several threads at the same time unless the options
 * say otherwise. If it fails, only its sample does, with the object that it
 * attached to the error. The option `keep` has no effect. All samples together
 * can have a hundred million outputs.
 */
rustscape_status rustscape_simulation_sweep_with(
    const rustscape_simulation *simulation,
    const rustscape_design *design,
    rustscape_sample_function compute,
    void *user,
    size_t output_count,
    const rustscape_sweep_options *options,
    rustscape_samples **samples);

/** Gives the number of samples. */
rustscape_status rustscape_samples_count(
    const rustscape_samples *samples,
    size_t *count);

/** Gives a sample. The first has the index 0. */
rustscape_status rustscape_samples_get(
    const rustscape_samples *samples,
    size_t index,
    rustscape_sample *sample);

/** Gives the error of a sample that failed, or a null pointer for others. */
rustscape_status rustscape_samples_error(
    const rustscape_samples *samples,
    size_t index,
    rustscape_error **error);

/** Gives the results of a sample, or a null pointer if they were not kept. */
rustscape_status rustscape_samples_results(
    const rustscape_samples *samples,
    size_t index,
    rustscape_results **results);

/** Releases a list of samples. Errors and results that were taken from it stay. */
rustscape_status rustscape_samples_release(rustscape_samples *samples);

/* --------------------------------------------------------------------------
 * Faults of parts and connections, and studies that compare them.
 * -------------------------------------------------------------------------- */

/**
 * A fault that a part states. Set `size` before asking for it. The texts belong
 * to the list.
 */
struct rustscape_fault {
  /** The size of this struct. */
  size_t size;
  /** Its name with that of its part, such as `lamp.burnt`. */
  const char *name;
  /** What it does. Empty if the model does not say so. */
  const char *description;
  /** 1 if it can grow slowly, otherwise 0. */
  int32_t grows;
  /** Has no meaning yet, and is 0. */
  int32_t reserved;
  /** How many parameters it has itself, besides those of every fault. */
  size_t parameter_count;
};

/**
 * The begin or the end of a fault. Set `size` before asking for it. The name
 * belongs to the list.
 */
struct rustscape_fault_change {
  /** The size of this struct. */
  size_t size;
  /** The name of the fault, such as `open(coil.p)`. */
  const char *fault;
  /** The time in seconds. */
  double time;
  /** 1 if it began, 0 if it ended. */
  int32_t began;
  /** Has no meaning yet, and is 0. */
  int32_t reserved;
};

/** What a study of faults computes. */
struct rustscape_fault_study {
  /** The size of this struct. */
  size_t size;
  /** The component, or null if there is only one. */
  const char *component;
  /** Parameters and start values that all runs change. */
  const char *const *names;
  /** Their values, such as `4.7 kOhm`. */
  const char *const *values;
  /** How many there are. */
  size_t value_count;
  /**
   * One text for each run besides the healthy one, such as
   * `lamp.burnt(from = 2 ms)`. With ` + ` between them, several faults act
   * together. Without any, each fault that the parts state has a run.
   */
  const char *const *cases;
  /** How many there are. */
  size_t case_count;
  /**
   * What the table shows of each run: values at the end, such as `motor.i`, or
   * the largest or smallest during the run, such as `max(motor.i)`. Without
   * any, the outputs of the model.
   */
  const char *const *outputs;
  /** How many there are. */
  size_t output_count;
};

/**
 * A run of a study of faults. Set `size` before asking for it. The text and the
 * numbers belong to the table.
 */
struct rustscape_fault_case {
  /** The size of this struct. */
  size_t size;
  /** The faults as they were given. Empty for the first run, which has none. */
  const char *faults;
  /** When a fault first began, in seconds, or NaN if none did. */
  double began;
  /** When the last fault ended, or NaN if one was active at the end. */
  double ended;
  /** The outputs in SI units, in their order. */
  const double *values;
  /** How many there are: 0 if the run did not come to its end. */
  size_t value_count;
  /** One of `rustscape_sample_outcome`. */
  int32_t outcome;
  /** Has no meaning yet, and is 0. */
  int32_t reserved;
};

/**
 * Builds a component as `rustscape_project_model` does, with faults that can
 * happen during a run.
 *
 * Each of the `fault_count` texts is one fault, such as
 * `lamp.burnt(from = 2 ms)`, `open(coil.p)` for a wire, or
 * `touch(a.p, b.n, from = call)`. `docs/faults.md` describes them.
 */
rustscape_status rustscape_project_model_with_faults(
    const rustscape_project *project,
    const char *component,
    const char *const *names,
    const char *const *values,
    size_t count,
    const char *const *faults,
    size_t fault_count,
    rustscape_model **model);

/**
 * Gives the faults that the parts of a model state. Any wire can open and any
 * two nodes can touch besides.
 */
rustscape_status rustscape_model_faults(
    const rustscape_model *model,
    rustscape_faults **faults);

/** Gives the number of faults. */
rustscape_status rustscape_faults_count(
    const rustscape_faults *faults,
    size_t *count);

/** Gives a fault. The first has the index 0. */
rustscape_status rustscape_faults_get(
    const rustscape_faults *faults,
    size_t index,
    rustscape_fault *fault);

/**
 * Gives a parameter of a fault: its name, the value that it has if none is
 * chosen, and what it means. The texts belong to the list.
 */
rustscape_status rustscape_faults_parameter(
    const rustscape_faults *faults,
    size_t index,
    size_t parameter,
    const char **name,
    const char **value,
    const char **description);

/** Releases a list of faults. */
rustscape_status rustscape_faults_release(rustscape_faults *faults);

/**
 * Lets a fault begin at the present time that was chosen with `from = call`.
 * Its name is without values, such as `lamp.burnt`.
 */
rustscape_status rustscape_simulation_start_fault(
    rustscape_simulation *simulation,
    const char *fault);

/** Ends a fault that was chosen with `from = call`. */
rustscape_status rustscape_simulation_end_fault(
    rustscape_simulation *simulation,
    const char *fault);

/**
 * Gives when faults began and ended until now, in the order of the times. For a
 * condition, it is the time when it became true.
 */
rustscape_status rustscape_simulation_fault_changes(
    const rustscape_simulation *simulation,
    rustscape_fault_changes **changes);

/** Gives the number of changes. */
rustscape_status rustscape_fault_changes_count(
    const rustscape_fault_changes *changes,
    size_t *count);

/** Gives a change. The first has the index 0. */
rustscape_status rustscape_fault_changes_get(
    const rustscape_fault_changes *changes,
    size_t index,
    rustscape_fault_change *change);

/** Releases a list of changes. */
rustscape_status rustscape_fault_changes_release(
    rustscape_fault_changes *changes);

/** Sets the defaults. Pass the size of the struct. */
rustscape_status rustscape_fault_study_init(
    rustscape_fault_study *study,
    size_t size);

/**
 * Compares a model without faults with runs that have some.
 *
 * The runs use all processors unless `sweep` says otherwise, and the table has
 * the same order and numbers in any case. A run that fails has its error in the
 * table, and the others go on. Mistakes in the names of faults and outputs fail
 * the function. Each of the three kinds of options can be null.
 */
rustscape_status rustscape_project_fault_study(
    const rustscape_project *project,
    const rustscape_fault_study *study,
    const rustscape_compile_options *compile,
    const rustscape_options *run,
    const rustscape_sweep_options *sweep,
    rustscape_fault_table **table);

/** Gives what the table shows of each run, with units. */
rustscape_status rustscape_fault_table_outputs(
    const rustscape_fault_table *table,
    rustscape_channels **outputs);

/** Gives the number of runs with the healthy one. */
rustscape_status rustscape_fault_table_count(
    const rustscape_fault_table *table,
    size_t *count);

/** Gives a run. The one with the index 0 has no fault. */
rustscape_status rustscape_fault_table_get(
    const rustscape_fault_table *table,
    size_t index,
    rustscape_fault_case *run);

/** Gives when the faults of a run began and ended. */
rustscape_status rustscape_fault_table_changes(
    const rustscape_fault_table *table,
    size_t index,
    rustscape_fault_changes **changes);

/** Gives the error of a run that failed, or a null pointer for others. */
rustscape_status rustscape_fault_table_error(
    const rustscape_fault_table *table,
    size_t index,
    rustscape_error **error);

/** Gives the results of a run, or a null pointer if they were not kept. */
rustscape_status rustscape_fault_table_results(
    const rustscape_fault_table *table,
    size_t index,
    rustscape_results **results);

/**
 * Gives the table as a text for a file in CSV, which belongs to the table.
 * `units` is one of `rustscape_units`.
 */
rustscape_status rustscape_fault_table_csv(
    const rustscape_fault_table *table,
    int32_t units,
    const char **text);

/**
 * Gives the table as a text for a file in JSON, like
 * `rustscape_fault_table_csv`.
 */
rustscape_status rustscape_fault_table_json(
    const rustscape_fault_table *table,
    int32_t units,
    const char **text);

/**
 * Gives the table as a text for people, with short numbers, like
 * `rustscape_fault_table_csv`.
 */
rustscape_status rustscape_fault_table_text(
    const rustscape_fault_table *table,
    int32_t units,
    const char **text);

/** Releases a table of faults. Errors and results that were taken from it stay. */
rustscape_status rustscape_fault_table_release(rustscape_fault_table *table);

/* --------------------------------------------------------------------------
 * Looking at a run while it goes on, and repeating what changed in it.
 *
 * One thread advances the simulation and others look. A program with one
 * thread advances it in parts with `rustscape_simulation_advance_for` and looks
 * in between. The run never waits for who looks.
 * -------------------------------------------------------------------------- */

/** What a run was doing when a picture was made. */
typedef int32_t rustscape_run_state;
enum {
  /** It goes on. */
  RUSTSCAPE_RUN_STATE_RUNNING = 0,
  /** Somebody who looks has paused it. */
  RUSTSCAPE_RUN_STATE_PAUSED = 1,
  /** It is not being advanced: it has reached a time, ended or failed. */
  RUSTSCAPE_RUN_STATE_RESTING = 2
};

/** What to see of a run, and how fast it goes. */
struct rustscape_watch_options {
  /** The size of this struct. */
  size_t size;
  /**
   * Patterns of variables whose values are in each picture. They need not be
   * recorded.
   */
  const char *const *variables;
  /** How many there are. */
  size_t variable_count;
  /** The most pictures in a second of the clock. */
  double rate;
  /**
   * Seconds of the model in a second of the clock, or 0 for a run that is as
   * fast as it can be, the default.
   */
  double pace;
  /** 1 if the run waits at its start until `rustscape_watch_resume`. */
  int32_t paused;
  /** Has no meaning yet. Set it to 0. */
  int32_t reserved;
};

/**
 * The numbers of a picture that belong to the whole run. Set `size` before
 * asking for it.
 */
struct rustscape_moment {
  /** The size of this struct. */
  size_t size;
  /** The time in the model, in seconds. */
  double time;
  /**
   * How many seconds of the clock the run is behind its pace. 0 if it keeps
   * it or has none.
   */
  double behind;
  /**
   * Counts the pictures of the run from one. Some are missing for whoever is
   * too slow for them.
   */
  uint64_t number;
  /** One of `rustscape_run_state`. */
  int32_t state;
  /** Has no meaning yet, and is 0. */
  int32_t reserved;
};

/**
 * A change of an input or an adjustable parameter. Set `size` before asking for
 * it. The name belongs to the list.
 */
struct rustscape_input_change {
  /** The size of this struct. */
  size_t size;
  /** The input or parameter. */
  const char *name;
  /** When it took place, in seconds. */
  double time;
  /** Its new value in SI units. */
  double value;
};

/** Sets the defaults. Pass the size of the struct. */
rustscape_status rustscape_watch_options_init(
    rustscape_watch_options *options,
    size_t size);

/**
 * Lets somebody look at a run. An earlier watch of this simulation gets no more
 * pictures. `options` may be null.
 *
 * Watching never changes the results, and only a pace or a pause makes the run
 * slower. The watch does not keep the simulation alive.
 */
rustscape_status rustscape_simulation_watch(
    rustscape_simulation *simulation,
    const rustscape_watch_options *options,
    rustscape_watch **watch);

/** Gives the names of the bodies, with the path of their mechanism. */
rustscape_status rustscape_watch_bodies(
    const rustscape_watch *watch,
    rustscape_names **names);

/** Gives the variables whose values are in each picture. */
rustscape_status rustscape_watch_variables(
    const rustscape_watch *watch,
    rustscape_channels **variables);

/**
 * Gives the newest picture, or null if there is none since the last one that
 * was taken. This never waits.
 */
rustscape_status rustscape_watch_latest(
    const rustscape_watch *watch,
    rustscape_picture **picture);

/**
 * Gives the newest picture, and waits for it at most this many seconds. It is
 * null if none has come, or if there will be no more, which
 * `rustscape_watch_is_over` tells. The run must go on in another thread
 * meanwhile.
 */
rustscape_status rustscape_watch_wait(
    const rustscape_watch *watch,
    double seconds,
    rustscape_picture **picture);

/**
 * Gives 1 if there will be no more pictures, since the simulation was released
 * or has another watch and its last picture was taken, otherwise 0. While
 * another thread takes a picture, this is 0.
 */
rustscape_status rustscape_watch_is_over(
    const rustscape_watch *watch,
    int32_t *over);

/** Lets the run wait after its present step. The clock of its pace waits too. */
rustscape_status rustscape_watch_pause(rustscape_watch *watch);

/** Lets the run go on. */
rustscape_status rustscape_watch_resume(rustscape_watch *watch);

/** Gives 1 if the run is paused, or will be after its present step, otherwise 0. */
rustscape_status rustscape_watch_is_paused(
    const rustscape_watch *watch,
    int32_t *paused);

/**
 * Chooses how many seconds of the model go by in a second of the clock. With 0,
 * the run is as fast as it can be.
 */
rustscape_status rustscape_watch_set_pace(rustscape_watch *watch, double pace);

/** Gives the pace, or 0 if there is none. */
rustscape_status rustscape_watch_pace(
    const rustscape_watch *watch,
    double *pace);

/**
 * Changes an input or an adjustable parameter from the moment on that the run
 * shows. `unit` may be null for the SI unit. The run notes the change; see
 * `rustscape_simulation_changes`.
 */
rustscape_status rustscape_watch_set(
    rustscape_watch *watch,
    const char *name,
    double value,
    const char *unit);

/** Releases a watch. The run goes on without it, also if it was paused. */
rustscape_status rustscape_watch_release(rustscape_watch *watch);

/** Gives the time of a picture and what the run was doing. */
rustscape_status rustscape_picture_moment(
    const rustscape_picture *picture,
    rustscape_moment *moment);

/**
 * Gives where the bodies are, in the order of `rustscape_watch_bodies`: seven
 * numbers for each. The first three are the place of its origin in m, with z
 * upwards; the others a unit quaternion that turns it, with the real part
 * first. `count` is that of all numbers. They belong to the picture.
 */
rustscape_status rustscape_picture_places(
    const rustscape_picture *picture,
    const double **values,
    size_t *count);

/**
 * Gives the values in SI units, in the order of `rustscape_watch_variables`.
 * They belong to the picture.
 */
rustscape_status rustscape_picture_values(
    const rustscape_picture *picture,
    const double **values,
    size_t *count);

/** Releases a picture. */
rustscape_status rustscape_picture_release(rustscape_picture *picture);

/**
 * Advances to a time in seconds, but returns after about `seconds` of the
 * clock, for a program that has something else to do in between.
 *
 * `done` gets 1 if the advance has ended, and `progress`, which can be null,
 * one of `rustscape_progress`. Otherwise `done` is 0: call it again with the
 * same time. The results do not depend on how often it returns.
 */
rustscape_status rustscape_simulation_advance_for(
    rustscape_simulation *simulation,
    double time,
    double seconds,
    int32_t *done,
    int32_t *progress);

/**
 * Gives the changes since the start of a run, as far as they took place while
 * somebody watched or came from `rustscape_simulation_repeat`. Together with
 * the inputs at the start they repeat the run.
 */
rustscape_status rustscape_simulation_changes(
    const rustscape_simulation *simulation,
    rustscape_input_changes **changes);

/**
 * Makes a list of changes from `count` times in seconds, names, and values in
 * SI units.
 */
rustscape_status rustscape_input_changes_new(
    const double *times,
    const char *const *names,
    const double *values,
    size_t count,
    rustscape_input_changes **changes);

/**
 * Reads a list of changes from the text of a file, as the command line and
 * `rustscape_input_changes_text` write it.
 */
rustscape_status rustscape_input_changes_read(
    const char *text,
    rustscape_input_changes **changes);

/**
 * Gives the text of a file with the changes, which loses nothing. It belongs to
 * the list.
 */
rustscape_status rustscape_input_changes_text(
    const rustscape_input_changes *changes,
    const char **text);

/** Gives the number of changes. */
rustscape_status rustscape_input_changes_count(
    const rustscape_input_changes *changes,
    size_t *count);

/** Gives a change. The first has the index 0. */
rustscape_status rustscape_input_changes_get(
    const rustscape_input_changes *changes,
    size_t index,
    rustscape_input_change *change);

/** Releases a list of changes. */
rustscape_status rustscape_input_changes_release(
    rustscape_input_changes *changes);

/**
 * Lets changes happen that another run has noted. If that is a run of the same
 * compiled model with the same options, inputs and advances, all results are
 * the same to the last bit, whether somebody watches or not. Changes that were
 * planned before and did not happen yet are forgotten.
 */
rustscape_status rustscape_simulation_repeat(
    rustscape_simulation *simulation,
    const rustscape_input_changes *changes);

/* --------------------------------------------------------------------------
 * Sensitivities: how outputs depend on parameters.
 * -------------------------------------------------------------------------- */

/**
 * Computes how outputs along a run depend on adjustable parameters and inputs.
 * The times are in seconds and must not decrease.
 */
rustscape_status rustscape_simulation_sensitivities(
    const rustscape_simulation *simulation,
    const char *const *outputs,
    size_t output_count,
    const char *const *parameters,
    size_t parameter_count,
    const double *times,
    size_t time_count,
    rustscape_sensitivities **sensitivities);

/**
 * Gives the outputs in SI units: a row for each time and a column for each
 * output. The numbers belong to the sensitivities.
 */
rustscape_status rustscape_sensitivities_values(
    const rustscape_sensitivities *sensitivities,
    rustscape_matrix *values);

/**
 * Gives the derivatives at one of the times: a row for each output and a column
 * for each parameter. The numbers belong to the sensitivities.
 */
rustscape_status rustscape_sensitivities_slopes(
    const rustscape_sensitivities *sensitivities,
    size_t time_index,
    rustscape_matrix *slopes);

/**
 * Copies the derivative of an output by a parameter at every time. `slopes` has
 * room for `capacity` numbers, and `count` gets the number of times. If
 * `slopes` is null, only `count` is written.
 */
rustscape_status rustscape_sensitivities_of(
    const rustscape_sensitivities *sensitivities,
    const char *output,
    const char *parameter,
    double *slopes,
    size_t capacity,
    size_t *count);

/** Gives the outputs with their units. */
rustscape_status rustscape_sensitivities_outputs(
    const rustscape_sensitivities *sensitivities,
    rustscape_channels **outputs);

/** Gives the parameters with their units. */
rustscape_status rustscape_sensitivities_parameters(
    const rustscape_sensitivities *sensitivities,
    rustscape_channels **parameters);

/** Gives what to know about the derivatives. */
rustscape_status rustscape_sensitivities_warnings(
    const rustscape_sensitivities *sensitivities,
    rustscape_messages **messages);

/** Releases sensitivities. */
rustscape_status rustscape_sensitivities_release(
    rustscape_sensitivities *sensitivities);

/* --------------------------------------------------------------------------
 * Fitting: finding parameters with which a model reproduces measurements.
 * -------------------------------------------------------------------------- */

/** Measured values of one variable. This struct will never change. */
struct rustscape_measurement {
  /**
   * The simulation that describes the run in which this was measured.
   * Measurements of several runs can be used together.
   */
  const rustscape_simulation *simulation;
  /** The name of the variable. */
  const char *output;
  /** Times in seconds, in any order. */
  const double *times;
  /** The measured values in SI units. */
  const double *values;
  /** How many there are. */
  size_t count;
  /**
   * How large errors of the values are, as a standard deviation in SI units,
   * or 0 if this is not known.
   */
  double deviation;
};

/** When a search ends. `rustscape_fit_options_init` sets the defaults. */
struct rustscape_fit_options {
  /** The size of this struct. */
  size_t size;
  /** The most times that all runs are computed. Default: 100. */
  size_t evaluations;
  /**
   * The search ends when a step would improve less than this part. Default:
   * 1e-8.
   */
  double tolerance;
  /**
   * The probability that a confidence interval contains the true value.
   * Default: 0.95.
   */
  double confidence;
};

/**
 * A parameter that was found, in SI units. Set `size` before asking for it. The
 * texts belong to the fit.
 */
struct rustscape_estimate {
  /** The size of this struct. */
  size_t size;
  /** Its name. */
  const char *name;
  /** Its SI unit. */
  const char *unit;
  /** 1 if it ended at a bound, otherwise 0. */
  int32_t is_at_bound;
  /** Its value. */
  double value;
  /**
   * Its standard deviation, or NaN if the measurements do not determine it or
   * it ended at a bound.
   */
  double deviation;
  /** The lower end of the confidence interval, or NaN. */
  double lower;
  /** The upper end of the confidence interval, or NaN. */
  double upper;
};

/** How a search ended. Set `size` before asking for it. */
struct rustscape_fit_outcome {
  /** The size of this struct. */
  size_t size;
  /** 1 if the search ended at a minimum and not by a limit, otherwise 0. */
  int32_t converged;
  /**
   * The sum of squares of all differences, each divided by the deviation of
   * its measurement.
   */
  double sum_of_squares;
  /** How often all runs were computed. */
  size_t evaluations;
};

/** A difference that is left. Set `size` before asking for it. */
struct rustscape_residual {
  /** The size of this struct. */
  size_t size;
  /** The index of the measurement in the list that was passed. */
  size_t measurement;
  /** The time in seconds. */
  double time;
  /** The measured value. */
  double measured;
  /** The value of the model. */
  double computed;
};

/** Sets the defaults. Pass the size of the struct. */
rustscape_status rustscape_fit_options_init(
    rustscape_fit_options *options,
    size_t size);

/**
 * Finds the parameters with which one or several simulations agree best with
 * measurements. A parameter has the same value in all of them.
 *
 * `options` can be null for the defaults.
 */
rustscape_status rustscape_fit_run(
    const rustscape_measurement *measurements,
    size_t measurement_count,
    const rustscape_unknowns *unknowns,
    const rustscape_fit_options *options,
    rustscape_fit **fit);

/** Gives the number of parameters. */
rustscape_status rustscape_fit_parameter_count(
    const rustscape_fit *fit,
    size_t *count);

/** Gives a parameter, in the order that was asked for. */
rustscape_status rustscape_fit_parameter(
    const rustscape_fit *fit,
    size_t index,
    rustscape_estimate *estimate);

/**
 * Gives the covariance of the parameters in SI units. The numbers belong to the
 * fit.
 */
rustscape_status rustscape_fit_covariance(
    const rustscape_fit *fit,
    rustscape_matrix *covariance);

/** Tells how the search ended. */
rustscape_status rustscape_fit_get(
    const rustscape_fit *fit,
    rustscape_fit_outcome *outcome);

/** Gives the number of differences, which is that of all measured values. */
rustscape_status rustscape_fit_residual_count(
    const rustscape_fit *fit,
    size_t *count);

/** Gives a difference that is left. */
rustscape_status rustscape_fit_residual(
    const rustscape_fit *fit,
    size_t index,
    rustscape_residual *residual);

/** Gives what to know about the result. */
rustscape_status rustscape_fit_warnings(
    const rustscape_fit *fit,
    rustscape_messages **messages);

/** Releases a fit. */
rustscape_status rustscape_fit_release(rustscape_fit *fit);

/* --------------------------------------------------------------------------
 * The best design: values of parameters and inputs that make a measure of a run
 * as small or as large as possible while limits hold.
 *
 * A program first makes a question, `rustscape_design_problem`, and adds what
 * can be chosen, one or two goals, limits and cases. The answer is the same for
 * any number of threads and in every language.
 * -------------------------------------------------------------------------- */

/** What is taken of a variable. */
typedef int32_t rustscape_measure_kind;
enum {
  /** Its value at the end of the run. */
  RUSTSCAPE_MEASURE_KIND_END = 0,
  /** Its largest value at any time, also between the steps. */
  RUSTSCAPE_MEASURE_KIND_LARGEST = 1,
  /** Its smallest value at any time. */
  RUSTSCAPE_MEASURE_KIND_SMALLEST = 2,
  /** Its mean over the time of the run. */
  RUSTSCAPE_MEASURE_KIND_MEAN = 3,
  /** Its integral over the time of the run. */
  RUSTSCAPE_MEASURE_KIND_INTEGRAL = 4,
  /** The time in seconds at which it first meets the value `level`. */
  RUSTSCAPE_MEASURE_KIND_REACHES = 5
};

/** How a variable meets a value. */
typedef int32_t rustscape_way;
enum {
  /** From below or from above. */
  RUSTSCAPE_WAY_EITHER = 0,
  /** From below. */
  RUSTSCAPE_WAY_RISING = 1,
  /** From above. */
  RUSTSCAPE_WAY_FALLING = 2
};

/** What a goal means if there are several cases. */
typedef int32_t rustscape_over;
enum {
  /** The case in which it is worst. */
  RUSTSCAPE_OVER_WORST = 0,
  /** The mean of all cases. */
  RUSTSCAPE_OVER_MEAN = 1,
  /** One case, which has a name. */
  RUSTSCAPE_OVER_CASE = 2
};

/** Why a search ended. */
typedef int32_t rustscape_ending;
enum {
  /** Every combination was computed. */
  RUSTSCAPE_ENDING_COMPLETE = 0,
  /** Nothing better was found near the design or by a population. */
  RUSTSCAPE_ENDING_SETTLED = 1,
  /** The number of runs was used up. There may be better designs nearby. */
  RUSTSCAPE_ENDING_RUNS_USED = 2,
  /** It was cancelled. */
  RUSTSCAPE_ENDING_STOPPED = 3
};

/** How much of all possible designs was seen. */
typedef int32_t rustscape_coverage;
enum {
  /** Only some designs were computed. A better one can exist. */
  RUSTSCAPE_COVERAGE_SEARCHED = 0,
  /**
   * All combinations were computed, so no better one exists, unless it is
   * among those whose runs failed.
   */
  RUSTSCAPE_COVERAGE_ALL = 1,
  /**
   * For each combination of whole numbers, lists and parts, the best
   * continuous parameters were searched.
   */
  RUSTSCAPE_COVERAGE_EACH = 2
};

/** A number that sums up a run. `rustscape_measure_init` sets the defaults. */
struct rustscape_measure {
  /** The size of this struct. */
  size_t size;
  /** The variable or adjustable parameter. */
  const char *name;
  /** One of `rustscape_measure_kind`. */
  int32_t kind;
  /** One of `rustscape_way`, for `RUSTSCAPE_MEASURE_KIND_REACHES`. */
  int32_t way;
  /** The value to reach in SI units. */
  double level;
};

/** How far a search has come. */
struct rustscape_search_progress {
  /** The size of this struct. */
  size_t size;
  /** How many runs have ended. */
  size_t runs;
  /** How many of them failed. */
  size_t failed;
  /**
   * The first goal of the best design so far in SI units, or NaN if there is
   * none yet or this is a time that never came.
   */
  double goal;
  /**
   * The parameters of this design in the order of the question, in SI units. For
   * parts, it is their number.
   */
  const double *design;
  /** How many there are: 0 if there is no design yet. */
  size_t design_count;
  /** 1 if there is a design. */
  int32_t is_found;
  /** 1 if this design keeps all limits. */
  int32_t kept;
};

/**
 * How to search. `threads`, `progress` and `canceller` do not change the answer,
 * unless the search is cancelled.
 */
struct rustscape_optimise_options {
  /** The size of this struct. */
  size_t size;
  /** From how many places the search with derivatives starts. Default: 8. */
  size_t starts;
  /** Chooses the random numbers. Default: 1. */
  uint64_t seed;
  /** About how many runs the search may take. Default: 20000. */
  size_t runs;
  /**
   * Up to so many combinations of whole numbers, lists and parts are all
   * computed. Default: 10000.
   */
  size_t combinations;
  /** How many designs a curve for two goals has. Default: 11. */
  size_t points;
  /**
   * A search ends when parameters change by less than this part of their
   * range. Default: 1e-6.
   */
  double tolerance;
  /** Number of threads, or 0 for one on each processor, the default. */
  size_t threads;
  /**
   * Ends the search early from another thread or from `progress`, or null. The
   * best design so far is then the answer. It must come from
   * `rustscape_canceller_new`.
   */
  const rustscape_canceller *canceller;
  /**
   * Is told how far the search has come, or null. It is called by one thread at
   * a time, which need not be the one that began the search.
   */
  rustscape_search_function progress;
  /** Is passed to `progress`. */
  void *user;
};

/**
 * What an answer says about the whole search. Set `size` before asking for it.
 * The numbers belong to the answer.
 */
struct rustscape_optimum_summary {
  /** The size of this struct. */
  size_t size;
  /**
   * How many designs there are: one, or those of a curve for two goals, in the
   * order of the first goal, from good to bad.
   */
  size_t design_count;
  /** How many parameters each design has. */
  size_t parameter_count;
  /** How many goals each has. */
  size_t goal_count;
  /** How many limits each has. */
  size_t limit_count;
  /** How many cases there are. Without any in the question, this is 1. */
  size_t case_count;
  /**
   * How many combinations of whole numbers, lists and parts there are, or 0 for
   * `RUSTSCAPE_COVERAGE_SEARCHED`.
   */
  size_t combinations;
  /**
   * How many searches were started. For a curve, this is about its first
   * design.
   */
  size_t starts;
  /** How many of them ended at a design as good as the answer. */
  size_t reached;
  /** How many runs were made. */
  size_t runs;
  /** How many of them failed. */
  size_t failed;
  /** How many failed designs are described. */
  size_t failure_count;
  /**
   * The positions of limits that cannot all be kept together, if no design was
   * found that does. If it is only one, it conflicts with the ranges of the
   * parameters.
   */
  const size_t *conflict;
  /** How many there are. */
  size_t conflict_count;
  /** One of `rustscape_ending`. */
  int32_t ending;
  /** One of `rustscape_coverage`. */
  int32_t coverage;
};

/**
 * A parameter of a design that was found. Set `size` before asking for it. The
 * texts and numbers belong to the answer.
 */
struct rustscape_design_parameter {
  /** The size of this struct. */
  size_t size;
  /** Its name. */
  const char *name;
  /** Its SI unit. Empty for a choice of parts. */
  const char *unit;
  /** The name of the part, or null. */
  const char *part;
  /** Its value in SI units, or the number of the part. */
  double value;
  /**
   * How much each goal changes for each unit of the parameter if nothing else
   * changes.
   */
  const double *slopes;
  /**
   * How many there are: 0 for whole numbers, lists and parts, and if a goal is a
   * time that never came.
   */
  size_t slope_count;
  /**
   * How many neighbours are known: the nearest other choices of a whole number or
   * from a list, and all other parts, up to 20.
   */
  size_t neighbour_count;
  /**
   * -1 at the lowest value of its range, 1 at the highest one, so that a wider
   * range may give a better design, and otherwise 0.
   */
  int32_t range_end;
  /** Has no meaning yet, and is 0. */
  int32_t reserved;
};

/**
 * A design in which only one parameter differs. Set `size` before asking for it.
 * The text and the numbers belong to the answer.
 */
struct rustscape_design_neighbour {
  /** The size of this struct. */
  size_t size;
  /** The value of this parameter in SI units, or the number of the part. */
  double value;
  /** The name of the part, or null. */
  const char *part;
  /** All goals in SI units. */
  const double *goals;
  /** How many there are: 0 if a run failed or a time never came. */
  size_t goal_count;
  /** 1 if it keeps all limits, otherwise 0. */
  int32_t kept;
  /** Has no meaning yet, and is 0. */
  int32_t reserved;
};

/**
 * A goal of a design that was found, in SI units. Set `size` before asking for
 * it. The numbers belong to the answer.
 */
struct rustscape_design_goal {
  /** The size of this struct. */
  size_t size;
  /** Its value, or NaN for a time that never came. */
  double value;
  /** The measure in each case, or NaN. */
  const double *values;
  /** The time to which each belongs, for an extreme or a time, or NaN. */
  const double *times;
  /** How many cases there are. */
  size_t case_count;
  /** The position of the case that the value belongs to, or -1 for a mean. */
  int64_t case_index;
};

/**
 * A limit of a design that was found, in SI units. Set `size` before asking for
 * it. The text and the numbers belong to the answer.
 */
struct rustscape_design_limit {
  /** The size of this struct. */
  size_t size;
  /** The limit in words. */
  const char *text;
  /** The measure in each case, or NaN. */
  const double *values;
  /** The time to which each belongs, for an extreme or a time, or NaN. */
  const double *times;
  /** How many cases there are. */
  size_t case_count;
  /**
   * The position of the case that decides: the one in which the measure is
   * closest to a value that is not allowed, or farthest beyond it.
   */
  size_t case_index;
  /**
   * How far the measure is from there, or below zero if it is beyond. NaN for a
   * time that never came.
   */
  double margin;
  /**
   * How much the first goal changes for each unit by which the value of the
   * limit grows, or NaN if this is not known.
   */
  double price;
  /** 1 if the limit holds, otherwise 0. */
  int32_t kept;
  /** 1 if the goal would be better without the limit, otherwise 0. */
  int32_t decides;
};

/**
 * A design that could not be computed. Set `size` before asking for it. The
 * numbers belong to the answer.
 */
struct rustscape_failed_design {
  /** The size of this struct. */
  size_t size;
  /**
   * Its parameters in the order of the question, in SI units, or the numbers of
   * parts.
   */
  const double *values;
  /** How many there are. */
  size_t value_count;
  /** The position of the case. */
  size_t case_index;
};

/**
 * Prepares a measure of the variable `name` with a kind, one of
 * `rustscape_measure_kind`. Pass the size of the struct. It keeps the pointer to
 * the name.
 */
rustscape_status rustscape_measure_init(
    rustscape_measure *measure,
    size_t size,
    const char *name,
    int32_t kind);

/** Makes a question without anything in it. */
rustscape_status rustscape_design_problem_new(
    rustscape_design_problem **problem);

/**
 * Adds a parameter or input that can have any value from `lower` to `upper`.
 *
 * If both are positive and one is at least 100 times the other, equal steps of
 * the search are equal factors.
 */
rustscape_status rustscape_design_problem_between(
    rustscape_design_problem *problem,
    const char *name,
    double lower,
    double upper);

/** Adds a parameter that is a whole number from `lower` to `upper`. */
rustscape_status rustscape_design_problem_whole(
    rustscape_design_problem *problem,
    const char *name,
    int64_t lower,
    int64_t upper);

/** Adds a parameter that has one of `count` values. */
rustscape_status rustscape_design_problem_list(
    rustscape_design_problem *problem,
    const char *name,
    const double *values,
    size_t count);

/**
 * Adds a part, such as a motor from a catalogue, to the choice called `name`,
 * which begins with its first part.
 *
 * The parameters and inputs `names` have the `values` in SI units. The parameters
 * `setting_names` get the texts `settings`, such as `4.7 kOhm`; these need
 * `rustscape_project_optimise`.
 */
rustscape_status rustscape_design_problem_part(
    rustscape_design_problem *problem,
    const char *name,
    const char *part,
    const char *const *names,
    const double *values,
    size_t count,
    const char *const *setting_names,
    const char *const *settings,
    size_t setting_count);

/**
 * Says where the first start begins for a parameter that was added: a value in
 * SI units, or the number of a part, the first of which is 0. Without it, this
 * is the value that the parameter has.
 */
rustscape_status rustscape_design_problem_guess(
    rustscape_design_problem *problem,
    const char *name,
    double value);

/**
 * Adds a goal. The measure shall be small, or large if `large` is not 0.
 *
 * `over`, one of `rustscape_over`, says what counts if there are several cases,
 * and `case_name` names the one for `RUSTSCAPE_OVER_CASE`; otherwise it can be
 * null. With a second goal, the answer is a curve of designs of which none is
 * better than another in both.
 */
rustscape_status rustscape_design_problem_goal(
    rustscape_design_problem *problem,
    const rustscape_measure *measure,
    int32_t large,
    int32_t over,
    const char *case_name);

/**
 * Adds a limit: the measure must be between two values in SI units.
 *
 * `lower` is `-INFINITY` and `upper` is `INFINITY` if there is no such value.
 * `tolerance` says how far the measure may be beyond nevertheless, or is below
 * zero for the default, a part of 1e-5 of the value. `case_name` names the only
 * case for which the limit must hold, or is null for all.
 */
rustscape_status rustscape_design_problem_limit(
    rustscape_design_problem *problem,
    const rustscape_measure *measure,
    double lower,
    double upper,
    double tolerance,
    const char *case_name);

/**
 * Adds a situation in which the design has to work, with `count` parameters and
 * inputs that have other values in SI units there.
 */
rustscape_status rustscape_design_problem_case(
    rustscape_design_problem *problem,
    const char *case_name,
    const char *const *names,
    const double *values,
    size_t count);

/** Releases a question. */
rustscape_status rustscape_design_problem_release(
    rustscape_design_problem *problem);

/** Sets the defaults. Pass the size of the struct. */
rustscape_status rustscape_optimise_options_init(
    rustscape_optimise_options *options,
    size_t size);

/**
 * Searches the best values of adjustable parameters and inputs of a simulation.
 *
 * The runs begin like this one, with its options, functions and present values;
 * the simulation itself does not run. If no design keeps all limits, the answer
 * has the one that comes closest, and this is no error. `options` can be null
 * for the defaults.
 */
rustscape_status rustscape_simulation_optimise(
    const rustscape_simulation *simulation,
    const rustscape_design_problem *problem,
    const rustscape_optimise_options *options,
    rustscape_optimum **optimum);

/**
 * Searches the best design of a component like `rustscape_simulation_optimise`,
 * and builds models again for what cannot change in one that is ready to run,
 * such as the size of an array or a parameter with a text for its value.
 *
 * `component`, `names`, `values` and `count` are as for
 * `rustscape_project_model`. What can be chosen becomes adjustable by itself. Each
 * of the three kinds of options can be null.
 */
rustscape_status rustscape_project_optimise(
    const rustscape_project *project,
    const char *component,
    const char *const *names,
    const char *const *values,
    size_t count,
    const rustscape_design_problem *problem,
    const rustscape_compile_options *compile,
    const rustscape_options *run,
    const rustscape_optimise_options *options,
    rustscape_optimum **optimum);

/** Tells how the search went. */
rustscape_status rustscape_optimum_get(
    const rustscape_optimum *optimum,
    rustscape_optimum_summary *summary);

/**
 * Tells whether a design keeps all limits: 1 if so, 0 if not. If the best one,
 * with the index 0, does not, no design was found that does.
 */
rustscape_status rustscape_optimum_is_kept(
    const rustscape_optimum *optimum,
    size_t design,
    int32_t *kept);

/** Gives a parameter of a design, in the order of the question. */
rustscape_status rustscape_optimum_parameter(
    const rustscape_optimum *optimum,
    size_t design,
    size_t index,
    rustscape_design_parameter *parameter);

/** Gives a neighbour of a design for one of its parameters. */
rustscape_status rustscape_optimum_neighbour(
    const rustscape_optimum *optimum,
    size_t design,
    size_t parameter,
    size_t index,
    rustscape_design_neighbour *neighbour);

/** Gives a goal of a design. */
rustscape_status rustscape_optimum_goal(
    const rustscape_optimum *optimum,
    size_t design,
    size_t index,
    rustscape_design_goal *goal);

/** Gives a limit of a design, in the order of the question. */
rustscape_status rustscape_optimum_limit(
    const rustscape_optimum *optimum,
    size_t design,
    size_t index,
    rustscape_design_limit *limit);

/** Gives a failed design. `messages` gets why its run failed, and can be null. */
rustscape_status rustscape_optimum_failure(
    const rustscape_optimum *optimum,
    size_t index,
    rustscape_failed_design *failure,
    rustscape_messages **messages);

/** Gives what to know about the answer. */
rustscape_status rustscape_optimum_notes(
    const rustscape_optimum *optimum,
    rustscape_messages **messages);

/** Gives the answer as a text for people, in SI units, which belongs to it. */
rustscape_status rustscape_optimum_text(
    const rustscape_optimum *optimum,
    const char **text);

/** Releases an answer. Messages that were taken from it stay. */
rustscape_status rustscape_optimum_release(rustscape_optimum *optimum);

/* --------------------------------------------------------------------------
 * Designs in digital Verilog.
 *
 * A project whose file ends in `.v` is a design in digital Verilog. It has no
 * equations; an event engine runs it. Times are in seconds and rounded to the
 * precision of the design. Names are paths from the uppermost module on, such
 * as `top.counter.q`, and `top.memory[3]` for an element of an array.
 *
 * Only one thread can use a run at a time, as with simulations.
 * -------------------------------------------------------------------------- */

/** How a design runs and what to record. Times are in seconds. */
struct rustscape_digital_options {
  /** The size of this struct. */
  size_t size;
  /**
   * Where a complete run ends, or 0 to go on until `$finish` or until nothing
   * happens any more, the default. Many designs do neither.
   */
  double stop;
  /**
   * Patterns of nets and variables to record, such as `top.**`. If this and
   * `without` are empty, the design decides with `$dumpvars`.
   */
  const char *const *record;
  /** How many there are. */
  size_t record_count;
  /**
   * Patterns of those not to record. On its own, it leaves out some of
   * everything.
   */
  const char *const *without;
  /** How many there are. */
  size_t without_count;
};

/**
 * A net, a variable or a named event. Set `size` before asking for it. The texts
 * belong to the list.
 */
struct rustscape_digital_signal {
  /** The size of this struct. */
  size_t size;
  /** The path. */
  const char *name;
  /** The word that declares it, such as `wire`, `reg` or `real`. */
  const char *kind;
  /**
   * The number of bits, those of one element for an array, or 0 for real
   * numbers and events.
   */
  uint32_t width;
  /** 1 if the number has a sign, otherwise 0. */
  int32_t is_signed;
  /** 1 if it is a vector with a range, otherwise 0. */
  int32_t is_vector;
  /** 1 if it is an array, otherwise 0. */
  int32_t is_array;
  /** The first index of a vector. */
  int64_t first;
  /** The last index of a vector. */
  int64_t last;
  /** The first index of an array. */
  int64_t first_element;
  /** The last index of an array. */
  int64_t last_element;
};

/** Gives 1 if a project is a design in digital Verilog, otherwise 0. */
rustscape_status rustscape_project_is_digital(
    const rustscape_project *project,
    int32_t *digital);

/**
 * Builds a design in digital Verilog.
 *
 * If `module` is null, all modules that no other one uses are its uppermost
 * ones. The parameters called `names`, such as `WIDTH` or `stage.WIDTH`, get the
 * `values`, which are written as in the language, such as `8` or `4'b0101`; both
 * lists have `count` entries.
 */
rustscape_status rustscape_project_digital(
    const rustscape_project *project,
    const char *module,
    const char *const *names,
    const char *const *values,
    size_t count,
    rustscape_digital_model **model);

/** Gives what is probably wrong but does not prevent using the design. */
rustscape_status rustscape_digital_model_warnings(
    const rustscape_digital_model *model,
    rustscape_messages **messages);

/** Releases a design. Runs of it stay. */
rustscape_status rustscape_digital_model_release(
    rustscape_digital_model *model);

/** Sets the defaults. Pass the size of the struct. */
rustscape_status rustscape_digital_options_init(
    rustscape_digital_options *options,
    size_t size);

/** Prepares a run at the time zero. `options` can be null. */
rustscape_status rustscape_digital_model_simulate(
    const rustscape_digital_model *model,
    const rustscape_digital_options *options,
    rustscape_digital **run);

/**
 * Does everything up to a time in seconds, and at this time.
 *
 * `progress` gets one of `rustscape_progress`, and can be null. If the design
 * fails, only restoring a snapshot helps; what was recorded can still be read.
 */
rustscape_status rustscape_digital_advance_to(
    rustscape_digital *run,
    double time,
    int32_t *progress);

/**
 * Advances by a time in seconds, like `rustscape_digital_advance_to`. A time of
 * 0 does what follows from values that were set.
 */
rustscape_status rustscape_digital_advance_by(
    rustscape_digital *run,
    double time,
    int32_t *progress);

/**
 * Advances to the `stop` time of the options, or without one until `$finish` or
 * until nothing happens any more.
 */
rustscape_status rustscape_digital_run(
    rustscape_digital *run,
    int32_t *progress);

/** Gives the present time in seconds. */
rustscape_status rustscape_digital_time(
    const rustscape_digital *run,
    double *time);

/**
 * Gives the time in seconds at which something happens next, or infinity if only
 * a change from outside can cause anything.
 */
rustscape_status rustscape_digital_next_time(
    const rustscape_digital *run,
    double *time);

/** Gives the shortest step of the design in seconds. */
rustscape_status rustscape_digital_precision(
    const rustscape_digital *run,
    double *precision);

/**
 * Gives the present value of a net, a variable or an element of an array. It is
 * exact up to 53 bits. Fails with the code `unknown-value` if some bits are `x`
 * or `z`.
 */
rustscape_status rustscape_digital_value(
    const rustscape_digital *run,
    const char *name,
    double *value);

/**
 * Copies the present bits as a text, the highest bit first, with the letters
 * `0`, `1`, `x` and `z`.
 *
 * `bits` has room for `capacity` bytes, one more than there are bits. `length`
 * gets the number of bits, and can be null. If `bits` is null, only `length` is
 * written.
 */
rustscape_status rustscape_digital_bits(
    const rustscape_digital *run,
    const char *name,
    char *bits,
    size_t capacity,
    size_t *length);

/**
 * Gives a net or variable a value from outside. What follows from it happens
 * with the next advance.
 *
 * A net gets one more driver, which stays until the next call or
 * `rustscape_digital_undrive`. A variable keeps the value until the design
 * assigns another one.
 */
rustscape_status rustscape_digital_set(
    rustscape_digital *run,
    const char *name,
    double value);

/**
 * Like `rustscape_digital_set` with one letter for each bit, the highest one
 * first: `0`, `1`, `x` or `z`. A `z` does not drive a net.
 */
rustscape_status rustscape_digital_set_bits(
    rustscape_digital *run,
    const char *name,
    const char *bits);

/** Ends what `rustscape_digital_set` drives a net with. */
rustscape_status rustscape_digital_undrive(
    rustscape_digital *run,
    const char *name);

/**
 * Takes what the design has written since the start or the last call, as with
 * `$display`.
 */
rustscape_status rustscape_digital_take_messages(
    rustscape_digital *run,
    rustscape_model_messages **messages);

/** Makes a canceller for a run. Make it before the run begins. */
rustscape_status rustscape_digital_canceller(
    const rustscape_digital *run,
    rustscape_canceller **canceller);

/** Saves the present state. */
rustscape_status rustscape_digital_take_snapshot(
    rustscape_digital *run,
    rustscape_digital_snapshot **snapshot);

/**
 * Returns to a saved state, any number of times. The snapshot can be one of
 * another run of the same design.
 */
rustscape_status rustscape_digital_restore(
    rustscape_digital *run,
    const rustscape_digital_snapshot *snapshot);

/** Releases a snapshot. */
rustscape_status rustscape_digital_snapshot_release(
    rustscape_digital_snapshot *snapshot);

/**
 * Writes what was recorded so far to a file for viewers of waveforms, whose name
 * ends in `.vcd` or `.fst`.
 */
rustscape_status rustscape_digital_save(
    const rustscape_digital *run,
    const char *path);

/** Releases a run. Its snapshots stay. */
rustscape_status rustscape_digital_release(rustscape_digital *run);

/** Gives every net, variable and named event, sorted by module. */
rustscape_status rustscape_digital_get_signals(
    const rustscape_digital *run,
    rustscape_digital_signals **signals);

/** Gives the number of signals. */
rustscape_status rustscape_digital_signals_count(
    const rustscape_digital_signals *signals,
    size_t *count);

/** Gives a signal. The first has the index 0. */
rustscape_status rustscape_digital_signals_get(
    const rustscape_digital_signals *signals,
    size_t index,
    rustscape_digital_signal *signal);

/** Releases a list of signals. */
rustscape_status rustscape_digital_signals_release(
    rustscape_digital_signals *signals);

/**
 * Gives what was recorded of a net, a variable or an event so far. It does not
 * change any more if the run goes on.
 */
rustscape_status rustscape_digital_trace(
    const rustscape_digital *run,
    const char *name,
    rustscape_trace **trace);

/**
 * Gives the times of the changes in seconds. A named event has one for each time
 * it happened.
 */
rustscape_status rustscape_trace_times(
    const rustscape_trace *trace,
    const double **values,
    size_t *count);

/**
 * Gives the value from each time on. It is not a number if some bits are
 * unknown.
 */
rustscape_status rustscape_trace_values(
    const rustscape_trace *trace,
    const double **values,
    size_t *count);

/** Gives the bits from a time on, the highest one first. Real numbers have none. */
rustscape_status rustscape_trace_bits(
    const rustscape_trace *trace,
    size_t index,
    const char **bits);

/** Releases a trace. */
rustscape_status rustscape_trace_release(rustscape_trace *trace);

/* --------------------------------------------------------------------------
 * Models with a digital and an analog part.
 *
 * A project whose file ends in `.vams` is a program in Verilog-AMS with both
 * parts. `rustscape_model_couple` connects any other model with a design in
 * digital Verilog and with pins, which the program drives and reads.
 *
 * Only one thread can use a run at a time, as with simulations.
 * -------------------------------------------------------------------------- */

/**
 * One end of a link. Set `size` before using it.
 *
 * `kind` is one of these:
 *
 * - `pin`: a pin, which `rustscape_mixed_exchange` drives and reads. The model
 *   gets a pin for each new name.
 * - `net`: a net or variable of the digital part by its path, such as `top.pwm`.
 * - `levels`: an input of the analog part that is `low` for zero and `high` for
 *   one, in SI units.
 * - `threshold`: a variable of the analog part, which is one above `high` and
 *   zero below `low`, in SI units. Both can be the same.
 * - `number`: a number in SI units: an input of the analog part that gets the
 *   value of a digital vector or real number, or a variable that the digital
 *   part reads.
 */
struct rustscape_end {
  /** The size of this struct. */
  size_t size;
  /** What it is. */
  const char *kind;
  /** The name of the pin, net, input or variable. */
  const char *name;
  /** The lower value; other kinds do not use it. */
  double low;
  /** The higher value; other kinds do not use it. */
  double high;
};

/** How nets of both parts are connected. */
struct rustscape_mixed_options {
  /** The size of this struct. */
  size_t size;
  /**
   * 1 to give each port of an instance its own converter, 0 to share them, the
   * default. Rules of the program can decide this too.
   */
  int32_t detailed;
  /**
   * The name of the `connectrules` that insert converters, or null for the
   * only ones.
   */
  const char *rules;
};

/** A converter. Set `size` before asking for it. The texts belong to the list. */
struct rustscape_converter {
  /** The size of this struct. */
  size_t size;
  /** Its path. Its nets and variables have names below it. */
  const char *path;
  /** The `connectmodule`. */
  const char *module;
  /** The rule that chose it, as it is written. */
  const char *rule;
  /** Its direction: `to-digital`, `to-analog` or `both`. */
  const char *flow;
  /** The discipline at its analog side. */
  const char *analog;
  /** The discipline at its digital side. */
  const char *digital;
  /** The net in the upper module. */
  const char *above;
  /** How many nets share it at the ports below. */
  size_t below_count;
  /** How many parameters it has. */
  size_t parameter_count;
};

/** A change of a pin. */
struct rustscape_edge {
  /** The time in picoseconds since the beginning of the run. */
  uint64_t time;
  /** The position of the pin in `rustscape_mixed_model_pins`. */
  size_t pin;
  /** The level from this time on, 0 or 1. */
  int32_t level;
};

/** Makes an empty list of links. */
rustscape_status rustscape_links_new(rustscape_links **links);

/** Adds a link through which `to` gets what `from` has. */
rustscape_status rustscape_links_add(
    rustscape_links *links,
    const rustscape_end *from,
    const rustscape_end *to);

/** Releases a list of links. Models that were made with it stay. */
rustscape_status rustscape_links_release(rustscape_links *links);

/**
 * Gives 1 if a project is a program in Verilog-AMS with a digital and an analog
 * part, otherwise 0.
 */
rustscape_status rustscape_project_is_mixed(
    const rustscape_project *project,
    int32_t *mixed);

/** Sets the defaults. Pass the size of the struct. */
rustscape_status rustscape_mixed_options_init(
    rustscape_mixed_options *options,
    size_t size);

/**
 * Builds and compiles a program in Verilog-AMS.
 *
 * If `module` is null, all modules that no other one uses are its uppermost
 * ones. The parameters called `names` get the `values`, which are written as in
 * the language; both lists have `count` entries. `options`, `links` and
 * `compile` can be null.
 */
rustscape_status rustscape_project_mixed(
    const rustscape_project *project,
    const char *module,
    const char *const *names,
    const char *const *values,
    size_t count,
    const rustscape_mixed_options *options,
    const rustscape_links *links,
    const rustscape_compile_options *compile,
    rustscape_mixed_model **model);

/**
 * Connects a model with a design in digital Verilog and with pins, and compiles
 * it. `digital`, `links` and `compile` can be null.
 */
rustscape_status rustscape_model_couple(
    const rustscape_model *model,
    const rustscape_digital_model *digital,
    const rustscape_links *links,
    const rustscape_compile_options *compile,
    rustscape_mixed_model **mixed);

/**
 * Gives the analog part as a compiled model, which shows its inputs, parameters,
 * variables and functions.
 */
rustscape_status rustscape_mixed_model_analog(
    const rustscape_mixed_model *model,
    rustscape_compiled **analog);

/** Gives the digital part, or null if there is none. */
rustscape_status rustscape_mixed_model_digital(
    const rustscape_mixed_model *model,
    rustscape_digital_model **digital);

/**
 * Gives the names of the pins. Their positions are those that
 * `rustscape_mixed_exchange` uses.
 */
rustscape_status rustscape_mixed_model_pins(
    const rustscape_mixed_model *model,
    rustscape_names **pins);

/** Gives what is probably wrong but does not prevent using the model. */
rustscape_status rustscape_mixed_model_warnings(
    const rustscape_mixed_model *model,
    rustscape_messages **messages);

/** Releases a model. Runs of it stay. */
rustscape_status rustscape_mixed_model_release(rustscape_mixed_model *model);

/** Gives the converters that were inserted into a program in Verilog-AMS. */
rustscape_status rustscape_mixed_model_converters(
    const rustscape_mixed_model *model,
    rustscape_converters **converters);

/** Gives the number of converters. */
rustscape_status rustscape_converters_count(
    const rustscape_converters *converters,
    size_t *count);

/** Gives a converter. The first has the index 0. */
rustscape_status rustscape_converters_get(
    const rustscape_converters *converters,
    size_t index,
    rustscape_converter *converter);

/** Gives the name of a net at the ports below a converter. */
rustscape_status rustscape_converters_below(
    const rustscape_converters *converters,
    size_t index,
    size_t position,
    const char **net);

/** Gives the name of a parameter of a converter and its value as a text. */
rustscape_status rustscape_converters_parameter(
    const rustscape_converters *converters,
    size_t index,
    size_t position,
    const char **name,
    const char **value);

/** Releases a list of converters. */
rustscape_status rustscape_converters_release(rustscape_converters *converters);

/** Prepares a run. `options` can be null. */
rustscape_status rustscape_mixed_model_simulate(
    const rustscape_mixed_model *model,
    const rustscape_options *options,
    rustscape_mixed **run);

/** Finds the values at the start. Advancing does this too. */
rustscape_status rustscape_mixed_start(rustscape_mixed *run);

/**
 * Advances both parts to a time in seconds.
 *
 * `progress` gets one of `rustscape_progress`, and can be null.
 */
rustscape_status rustscape_mixed_advance_to(
    rustscape_mixed *run,
    double time,
    int32_t *progress);

/**
 * Advances by a time in seconds, like `rustscape_mixed_advance_to`. A time of 0
 * does what follows from values that were set.
 */
rustscape_status rustscape_mixed_advance_by(
    rustscape_mixed *run,
    double time,
    int32_t *progress);

/** Advances to the `stop` time of the options. */
rustscape_status rustscape_mixed_run(rustscape_mixed *run, int32_t *progress);

/** Lets everything happen that the analog part does at the end. */
rustscape_status rustscape_mixed_finish(rustscape_mixed *run);

/** Gives the present time in seconds. */
rustscape_status rustscape_mixed_time(const rustscape_mixed *run, double *time);

/**
 * Sets an input or adjustable parameter of the analog part from now on. The
 * value is in `unit`, or in SI units if it is null.
 */
rustscape_status rustscape_mixed_set(
    rustscape_mixed *run,
    const char *name,
    double value,
    const char *unit);

/**
 * Lets an input of the analog part grow from `value` at the constant `rate` a
 * second, both in `unit` or in SI units.
 */
rustscape_status rustscape_mixed_set_ramp(
    rustscape_mixed *run,
    const char *name,
    double value,
    double rate,
    const char *unit);

/**
 * Lets a function of the program supply an input of the analog part, like
 * `rustscape_simulation_set_input_function`.
 */
rustscape_status rustscape_mixed_set_input_function(
    rustscape_mixed *run,
    const char *name,
    const rustscape_input_function *function);

/**
 * Supplies a function that equations of the analog part call, like
 * `rustscape_simulation_set_function`.
 */
rustscape_status rustscape_mixed_set_function(
    rustscape_mixed *run,
    const char *name,
    rustscape_equation_function function,
    void *user,
    rustscape_release_function release);

/**
 * Gives the present value of a variable, input or parameter of the analog part,
 * in `unit` or in SI units if it is null.
 */
rustscape_status rustscape_mixed_value(
    const rustscape_mixed *run,
    const char *name,
    const char *unit,
    double *value);

/** Gives every net, variable and named event of the digital part. */
rustscape_status rustscape_mixed_get_signals(
    const rustscape_mixed *run,
    rustscape_digital_signals **signals);

/**
 * Gives the present value of a net or variable of the digital part, like
 * `rustscape_digital_value`.
 */
rustscape_status rustscape_mixed_digital_value(
    const rustscape_mixed *run,
    const char *name,
    double *value);

/**
 * Copies the present bits of a net or variable of the digital part, like
 * `rustscape_digital_bits`.
 */
rustscape_status rustscape_mixed_digital_bits(
    const rustscape_mixed *run,
    const char *name,
    char *bits,
    size_t capacity,
    size_t *length);

/**
 * Gives a net or variable of the digital part a value from outside, like
 * `rustscape_digital_set`. The run starts with this, if it has not yet.
 */
rustscape_status rustscape_mixed_set_digital(
    rustscape_mixed *run,
    const char *name,
    double value);

/**
 * Like `rustscape_mixed_set_digital` with one letter for each bit, the highest
 * one first: `0`, `1`, `x` or `z`. A `z` does not drive a net.
 */
rustscape_status rustscape_mixed_set_digital_bits(
    rustscape_mixed *run,
    const char *name,
    const char *bits);

/** Ends what `rustscape_mixed_set_digital` drives a net with. */
rustscape_status rustscape_mixed_undrive_digital(
    rustscape_mixed *run,
    const char *name);

/**
 * Advances to a time in picoseconds while the program changes pins at exact
 * times, and gives how the other pins have changed since the last call.
 *
 * `edges` has `count` changes between the present time and `until`. Those of pins
 * that the model drives are ignored. If the program pauses or finishes, or
 * someone cancels the run, `rustscape_mixed_time` is earlier than `until`. Edges
 * that are still to come then wait for the next call.
 */
rustscape_status rustscape_mixed_exchange(
    rustscape_mixed *run,
    const rustscape_edge *edges,
    size_t count,
    uint64_t until,
    rustscape_edges **changed);

/** Gives the number of changes. */
rustscape_status rustscape_edges_count(
    const rustscape_edges *edges,
    size_t *count);

/** Gives a change. The first has the index 0. */
rustscape_status rustscape_edges_get(
    const rustscape_edges *edges,
    size_t index,
    rustscape_edge *edge);

/** Releases a list of changes. */
rustscape_status rustscape_edges_release(rustscape_edges *edges);

/** Gives the present level of a pin, 0 or 1, by its position. */
rustscape_status rustscape_mixed_level(
    const rustscape_mixed *run,
    size_t pin,
    int32_t *level);

/**
 * Records nets and variables of the digital part from now on, by patterns such
 * as `top.**`, except those of `without`. What was recorded before is lost.
 */
rustscape_status rustscape_mixed_record_digital(
    rustscape_mixed *run,
    const char *const *record,
    size_t record_count,
    const char *const *without,
    size_t without_count);

/** Gives what was recorded of a net, variable or event of the digital part. */
rustscape_status rustscape_mixed_trace(
    const rustscape_mixed *run,
    const char *name,
    rustscape_trace **trace);

/**
 * Writes what was recorded of the digital part to a file for viewers of
 * waveforms, whose name ends in `.vcd` or `.fst`.
 */
rustscape_status rustscape_mixed_save_digital(
    const rustscape_mixed *run,
    const char *path);

/** Gives what was recorded of the analog part so far. */
rustscape_status rustscape_mixed_results(
    const rustscape_mixed *run,
    rustscape_results **results);

/**
 * Writes a page that shows the mechanisms of the analog part in motion, like
 * `rustscape_simulation_save_view`.
 */
rustscape_status rustscape_mixed_save_view(
    const rustscape_mixed *run,
    const char *path,
    const char *const *plots,
    size_t plot_count,
    const char *title);

/** Gives the energy that components of the analog part took and gave. */
rustscape_status rustscape_mixed_energy(
    const rustscape_mixed *run,
    rustscape_energy **energy);

/** Tells what the solver of the analog part did. */
rustscape_status rustscape_mixed_summary(
    const rustscape_mixed *run,
    rustscape_summary **summary);

/** Gives what looked suspicious in the analog part so far. */
rustscape_status rustscape_mixed_warnings(
    const rustscape_mixed *run,
    rustscape_messages **messages);

/**
 * Takes what both parts have written since the start or the last call, as with
 * `$display`.
 */
rustscape_status rustscape_mixed_take_messages(
    rustscape_mixed *run,
    rustscape_model_messages **messages);

/** Makes a canceller for a run. Make it before the run begins. */
rustscape_status rustscape_mixed_canceller(
    const rustscape_mixed *run,
    rustscape_canceller **canceller);

/** Saves the present state with everything that was recorded. */
rustscape_status rustscape_mixed_take_snapshot(
    const rustscape_mixed *run,
    rustscape_mixed_snapshot **snapshot);

/**
 * Returns to a saved state of a run of the same model, any number of times.
 * Edges and messages that were taken since then stay taken.
 */
rustscape_status rustscape_mixed_restore(
    rustscape_mixed *run,
    const rustscape_mixed_snapshot *snapshot);

/** Releases a snapshot. */
rustscape_status rustscape_mixed_snapshot_release(
    rustscape_mixed_snapshot *snapshot);

/** Releases a run. Its results and snapshots stay. */
rustscape_status rustscape_mixed_release(rustscape_mixed *run);

/* --------------------------------------------------------------------------
 * Analyses of SPICE netlists.
 *
 * A netlist says itself what to compute. `docs/spice.md` describes what is read
 * and the names of voltages and currents. To use subcircuits as parts of models,
 * add the file to a project instead.
 * -------------------------------------------------------------------------- */

/** How a netlist is read. */
struct rustscape_netlist_options {
  /** The size of this struct. */
  size_t size;
  /**
   * The program that it was written for: `ngspice`, the default, `ltspice` or
   * `pspice`.
   */
  const char *dialect;
  /** Directories from which files may be included, besides that of the netlist. */
  const char *const *libraries;
  /** How many there are. */
  size_t library_count;
  /**
   * Parameters of the circuit that get other values. `temp` is the temperature
   * in degrees Celsius.
   */
  const char *const *parameter_names;
  /** Their values, as in a netlist. */
  const char *const *parameter_values;
  /** How many there are. */
  size_t parameter_count;
};

/** Sets the defaults. Pass the size of the struct. */
rustscape_status rustscape_netlist_options_init(
    rustscape_netlist_options *options,
    size_t size);

/** Reads a netlist from a file. `options` can be null. */
rustscape_status rustscape_netlist_open(
    const char *path,
    const rustscape_netlist_options *options,
    rustscape_netlist **netlist);

/**
 * Reads a netlist from a text. `name` stands for its path in messages. `options`
 * can be null.
 */
rustscape_status rustscape_netlist_from_text(
    const char *name,
    const char *text,
    const rustscape_netlist_options *options,
    rustscape_netlist **netlist);

/** Gives the title, which is the first line. It belongs to the netlist. */
rustscape_status rustscape_netlist_title(
    const rustscape_netlist *netlist,
    const char **title);

/** Gives what was ignored or is probably wrong. */
rustscape_status rustscape_netlist_warnings(
    const rustscape_netlist *netlist,
    rustscape_messages **messages);

/**
 * Gives what the netlist asks to compute, in its order: `op`, `dc`, `ac` or
 * `tran` for each analysis. Other functions take the position in this list.
 */
rustscape_status rustscape_netlist_analyses(
    const rustscape_netlist *netlist,
    rustscape_names **names);

/**
 * Gives the circuit as a model for other uses. The waveforms of its sources count
 * if the analysis is `tran`, otherwise their constant values.
 */
rustscape_status rustscape_netlist_model(
    const rustscape_netlist *netlist,
    size_t analysis,
    rustscape_model **model);

/**
 * Computes an analysis `op`, `dc` or `ac`.
 *
 * Of the options, only the tolerances and the selections count. Those with the
 * defaults of `rustscape_options_init` are replaced by what the netlist asks for;
 * null does this for all.
 */
rustscape_status rustscape_netlist_run(
    const rustscape_netlist *netlist,
    size_t analysis,
    const rustscape_options *options,
    rustscape_table **table);

/**
 * Prepares the run of an analysis `tran`, which `rustscape_simulation_run`
 * completes. It stands where its results begin.
 *
 * Options with the defaults of `rustscape_options_init` are replaced by what the
 * netlist asks for; null does this for all. `stop` always comes from the netlist.
 */
rustscape_status rustscape_netlist_simulate(
    const rustscape_netlist *netlist,
    size_t analysis,
    const rustscape_options *options,
    rustscape_simulation **simulation);

/** Releases a netlist. What was made from it stays. */
rustscape_status rustscape_netlist_release(rustscape_netlist *netlist);

/** Gives the number of columns and of values in each. */
rustscape_status rustscape_table_size(
    const rustscape_table *table,
    size_t *columns,
    size_t *rows);

/**
 * Gives the name and unit of a column. The first have what was swept: the name
 * of a source, or `frequency`. A complex value of `ac` has the columns `out.v.re`
 * and `out.v.im`.
 */
rustscape_status rustscape_table_head(
    const rustscape_table *table,
    size_t index,
    const char **name,
    const char **unit);

/** Gives the values of a column by its name. They belong to the table. */
rustscape_status rustscape_table_column(
    const rustscape_table *table,
    const char *name,
    const double **values,
    size_t *count);

/** Gives what looked suspicious during the analysis. */
rustscape_status rustscape_table_warnings(
    const rustscape_table *table,
    rustscape_messages **messages);

/** Writes a table to a file, whose name ends in `.csv`. */
rustscape_status rustscape_table_save(
    const rustscape_table *table,
    const char *path);

/** Releases a table. */
rustscape_status rustscape_table_release(rustscape_table *table);

/* --------------------------------------------------------------------------
 * Radio circuits: S-parameters, stability and noise.
 *
 * `docs/radio.md` explains them. Ports count from 1, and `to` and `from` are ports: the
 * element 2, 1 of the S-parameters is the wave that leaves port 2 for one into port 1.
 * -------------------------------------------------------------------------- */

/**
 * The stability and the largest gains at one frequency. Set `size` before asking for
 * it. Gains are ratios of powers.
 */
struct rustscape_stability {
  /** The size of this struct. */
  size_t size;
  /** The frequency in Hz. */
  double frequency;
  /** The factor K of Rollett. */
  double k;
  /** The size of the determinant of the S-parameters. */
  double delta;
  /**
   * The factor mu for loads at port 2. If it is above 1, no passive parts at the ports
   * can cause oscillation at this frequency.
   */
  double mu;
  /** The same for sources at port 1. */
  double mu_source;
  /** The largest gain with both ports matched, or NaN if `mu` is not above 1. */
  double available_gain;
  /** `|S21/S12|`, which is infinite if nothing comes back. */
  double stable_gain;
};

/**
 * The noise that a two-port adds at one frequency, for a source with 290 K. Set `size`
 * before asking for it.
 */
struct rustscape_noise_parameters {
  /** The size of this struct. */
  size_t size;
  /** The frequency in Hz. */
  double frequency;
  /** The noise figure in decibels for a source with the reference of the port. */
  double figure;
  /** The least noise figure of any source in decibels. */
  double minimum_figure;
  /** The least noise factor, as a ratio. */
  double minimum;
  /** The reflection of the source that gives it: the real part. */
  double best_source_real;
  /** The imaginary part. */
  double best_source_imaginary;
  /** The equivalent noise resistance in ohms. */
  double resistance;
};

/** How a Touchstone file is written. Null stands for the first of each choice. */
struct rustscape_touchstone_options {
  /** The size of this struct. */
  size_t size;
  /** The version: `1`, with one reference for all ports, or `2`. */
  const char *version;
  /** What the numbers are: `S`, `Y`, `Z`, `H` or `G`. */
  const char *parameter;
  /**
   * `RI` for real and imaginary parts, `MA` for size and angle, or `DB` for decibels
   * and angle.
   */
  const char *format;
  /** The unit of the frequencies: `Hz`, `kHz`, `MHz` or `GHz`. */
  const char *unit;
  /** The number of digits, or 0 for all that a number needs to come back as it was. */
  size_t digits;
};

/** How closely a model over time follows a network. */
struct rustscape_time_options {
  /** The size of this struct. */
  size_t size;
  /** The largest difference that an S-parameter may have. Default: 0.005. */
  double error;
  /** The most poles. Default: 40. */
  size_t poles;
  /**
   * How far above 1 the largest gain of the network may be, such as by errors of
   * measurement. Default: 0.001.
   */
  double gain;
};

/**
 * What to know about a component for runs over time. Set `size` before asking for it.
 * The numbers and the text belong to the model.
 */
struct rustscape_time_model_info {
  /** The size of this struct. */
  size_t size;
  /** The text of the component in Scape. */
  const char *text;
  /** The largest difference of an S-parameter from what the model stands for. */
  double error;
  /** The frequency in Hz where it is. */
  double worst;
  /** The number of its states. */
  size_t states;
  /** The delay of each mode of a line in seconds. A network has none. */
  const double *delays;
  /** How many there are. */
  size_t delay_count;
};

/**
 * A part of a model, such as `rf.two_port`, that does what a network says. This struct
 * will never change.
 */
struct rustscape_radio_file {
  /** The name of the part. */
  const char *component;
  /** The network, such as from `rustscape_network_open`. */
  const rustscape_network *network;
  /**
   * 1 to take the values at the ends of the network beyond its frequencies, and 0 to
   * fail there.
   */
  int32_t hold;
  /** Must be 0. */
  int32_t reserved;
  /**
   * The temperature in K of a passive network without noise data, or 0 for that of the
   * options.
   */
  double temperature;
};

/** A part with a temperature of its own. This struct will never change. */
struct rustscape_part_temperature {
  /** The name of the part. */
  const char *component;
  /** Its temperature in K. */
  double temperature;
};

/** How S-parameters are computed. `rustscape_radio_options_init` sets the defaults. */
struct rustscape_radio_options {
  /** The size of this struct. */
  size_t size;
  /** Parts that do what a network says. */
  const rustscape_radio_file *files;
  /** How many there are. */
  size_t file_count;
  /** 1 to compute noise too. Default: 0. */
  int32_t noise;
  /** 1 to compute exact group delays too. Default: 0. */
  int32_t group_delay;
  /** The temperature of parts with losses in K. Default: 290. */
  double temperature;
  /** Parts with a temperature of their own. */
  const rustscape_part_temperature *temperatures;
  /** How many there are. */
  size_t temperature_count;
};

/**
 * Reads a Touchstone file. The number of ports of an older file is the number in the
 * ending of its name, as in `filter.s2p`.
 */
rustscape_status rustscape_network_open(
    const char *path,
    rustscape_network **network);

/** Reads the text of a Touchstone file with a name such as `filter.s2p`. */
rustscape_status rustscape_network_from_text(
    const char *name,
    const char *text,
    rustscape_network **network);

/**
 * Makes a network from numbers.
 *
 * `frequencies` are `frequency_count` numbers in Hz that rise. The references of the
 * `port_count` ports are in ohms; their imaginary parts can be null. `parameter` is
 * `S`, `Y`, `Z`, `H`, `G` or `ABCD`. The matrices follow each other, each row by row,
 * so both lists have `frequency_count * port_count * port_count` numbers.
 */
rustscape_status rustscape_network_from_matrices(
    const double *frequencies,
    size_t frequency_count,
    const double *reference_real,
    const double *reference_imaginary,
    size_t port_count,
    const char *parameter,
    const double *real,
    const double *imaginary,
    rustscape_network **network);

/** Releases a network. */
rustscape_status rustscape_network_release(rustscape_network *network);

/** Gives the number of ports. */
rustscape_status rustscape_network_port_count(
    const rustscape_network *network,
    size_t *count);

/**
 * Gives the name of a port: that of a component for a model, and its number otherwise.
 * The port 1 has the index 0.
 */
rustscape_status rustscape_network_port_name(
    const rustscape_network *network,
    size_t index,
    const char **name);

/** Gives the frequencies in Hz. */
rustscape_status rustscape_network_frequencies(
    const rustscape_network *network,
    const double **frequencies,
    size_t *count);

/**
 * Copies the reference impedances of the ports in ohms.
 *
 * `real` and `imaginary` each have room for `capacity` numbers, and `count` gets the
 * number of ports. If both are null, only `count` is written.
 */
rustscape_status rustscape_network_references(
    const rustscape_network *network,
    double *real,
    double *imaginary,
    size_t capacity,
    size_t *count);

/**
 * Copies one element of the matrices at every frequency, like
 * `rustscape_network_references`. `parameter` is `S`, `Y`, `Z`, `H`, `G` or `ABCD`.
 */
rustscape_status rustscape_network_element(
    const rustscape_network *network,
    const char *parameter,
    size_t to,
    size_t from,
    double *real,
    double *imaginary,
    size_t capacity,
    size_t *count);

/**
 * Copies the size of an S-parameter in decibels at every frequency. If `decibels` is
 * null, only `count` is written.
 */
rustscape_status rustscape_network_decibels(
    const rustscape_network *network,
    size_t to,
    size_t from,
    double *decibels,
    size_t capacity,
    size_t *count);

/**
 * Copies the delay of a group of waves in seconds at every frequency. It is NaN where
 * nothing passes. If a simulation was asked for it, it is exact, and otherwise it
 * follows from neighbouring frequencies.
 */
rustscape_status rustscape_network_group_delay(
    const rustscape_network *network,
    size_t to,
    size_t from,
    double *delays,
    size_t capacity,
    size_t *count);

/**
 * Copies the largest factor between waves that go out and that come in, at every
 * frequency. Above 1, the network gives out power.
 */
rustscape_status rustscape_network_largest_gains(
    const rustscape_network *network,
    double *gains,
    size_t capacity,
    size_t *count);

/** Computes the stability of a two-port at every frequency. */
rustscape_status rustscape_network_list_stability(
    const rustscape_network *network,
    rustscape_stability_list **stability);

/** Gives the number of frequencies. */
rustscape_status rustscape_stability_list_count(
    const rustscape_stability_list *stability,
    size_t *count);

/** Gives what is known at a frequency. The first has the index 0. */
rustscape_status rustscape_stability_list_get(
    const rustscape_stability_list *stability,
    size_t index,
    rustscape_stability *point);

/** Releases a list about stability. */
rustscape_status rustscape_stability_list_release(
    rustscape_stability_list *stability);

/**
 * Gives the noise from a port to another: at every frequency for a simulation that was
 * asked for noise, and at those of its noise data for a file.
 */
rustscape_status rustscape_network_list_noise(
    const rustscape_network *network,
    size_t to,
    size_t from,
    rustscape_noise_list **noise);

/** Gives the number of frequencies. */
rustscape_status rustscape_noise_list_count(
    const rustscape_noise_list *noise,
    size_t *count);

/** Gives the noise at a frequency. The first has the index 0. */
rustscape_status rustscape_noise_list_get(
    const rustscape_noise_list *noise,
    size_t index,
    rustscape_noise_parameters *point);

/** Releases a list of noise parameters. */
rustscape_status rustscape_noise_list_release(rustscape_noise_list *noise);

/**
 * Gives the same circuit for other references in ohms, with the noise of a two-port.
 * One reference counts for all ports. The imaginary parts can be null.
 */
rustscape_status rustscape_network_renormalised(
    const rustscape_network *network,
    const double *reference_real,
    const double *reference_imaginary,
    size_t reference_count,
    rustscape_network **result);

/** Connects port 2 of a two-port with port 1 of the next one. The result has no noise. */
rustscape_status rustscape_network_then(
    const rustscape_network *network,
    const rustscape_network *next,
    rustscape_network **result);

/** Gives what to know about a network, such as frequencies that a file does not have. */
rustscape_status rustscape_network_warnings(
    const rustscape_network *network,
    rustscape_messages **messages);

/** Sets the defaults. Pass the size of the struct. */
rustscape_status rustscape_touchstone_options_init(
    rustscape_touchstone_options *options,
    size_t size);

/**
 * Copies the text of a Touchstone file, with the noise of a two-port. The options can
 * be null.
 *
 * `text` has room for `capacity` bytes, and `length` gets the number of bytes without
 * the zero at the end. If `text` is null, only `length` is written.
 */
rustscape_status rustscape_network_text(
    const rustscape_network *network,
    const rustscape_touchstone_options *options,
    char *text,
    size_t capacity,
    size_t *length);

/**
 * Writes a Touchstone file, whose name should end in `.s2p` for two ports. The options
 * can be null.
 */
rustscape_status rustscape_network_save(
    const rustscape_network *network,
    const char *path,
    const rustscape_touchstone_options *options);

/** Sets the defaults. Pass the size of the struct. */
rustscape_status rustscape_time_options_init(
    rustscape_time_options *options,
    size_t size);

/**
 * Makes a component with this name for runs over time from a network, which must not
 * give out power. It is causal and never gives out more energy than it got. The options
 * can be null.
 */
rustscape_status rustscape_network_over_time(
    const rustscape_network *network,
    const char *name,
    const rustscape_time_options *options,
    rustscape_time_model **model);

/** Gives the text of a component and what to know about it. */
rustscape_status rustscape_time_model_get(
    const rustscape_time_model *model,
    rustscape_time_model_info *info);

/** Releases a component for runs over time. */
rustscape_status rustscape_time_model_release(rustscape_time_model *model);

/** Sets the defaults. Pass the size of the struct. */
rustscape_status rustscape_radio_options_init(
    rustscape_radio_options *options,
    size_t size);

/**
 * Computes the network between the ports of a model for small changes around the
 * present values, at `count` frequencies in Hz that rise. A port is a component
 * `rf.port` of the package `rf`, or another one with the parameters `port_number` and
 * `R`. The options can be null.
 *
 * Ask the simulation that `rustscape_simulation_operating_point` gives.
 */
rustscape_status rustscape_simulation_s_parameters(
    const rustscape_simulation *simulation,
    const double *frequencies,
    size_t count,
    const rustscape_radio_options *options,
    rustscape_network **network);

/* --------------------------------------------------------------------------
 * Lines for radio circuits: cables, and strips on boards from their dimensions.
 *
 * `docs/radio.md` names the formulas and where they hold.
 * -------------------------------------------------------------------------- */

/** A board with strips. `rustscape_board_init` sets the values that are not given. */
struct rustscape_board {
  /** The size of this struct. */
  size_t size;
  /** The relative permittivity. */
  double permittivity;
  /**
   * The thickness of the board in metres, or the distance of both planes for strip
   * lines.
   */
  double height;
  /** The thickness of the metal in metres. Default: 0 for very thin metal. */
  double thickness;
  /** The loss tangent of the board. Default: 0. */
  double loss_tangent;
  /** The conductivity of the metal in S/m. Default: infinite, for no losses. */
  double conductivity;
  /** The roughness of the metal in metres, as its effective value. Default: 0. */
  double roughness;
};

/** The losses of a line that is given by its impedances. */
struct rustscape_line_losses {
  /** The size of this struct. */
  size_t size;
  /** The resistance of each conductor in ohms for each metre. Default: 0. */
  double resistance;
  /** What the skin effect adds, in ohms for each metre and root of a hertz. Default: 0. */
  double skin;
  /** The conductance of each conductor in siemens for each metre. Default: 0. */
  double conductance;
  /** The loss tangent of the dielectric. Default: 0. */
  double loss_tangent;
  /**
   * The frequency in Hz where it has this loss tangent and the permittivity counts.
   * Default: 1e9.
   */
  double frequency;
};

/**
 * What a line is. Set `size` before asking for it. Numbers that it does not have are
 * NaN, and lengths are in metres.
 */
struct rustscape_line_info {
  /** The size of this struct. */
  size_t size;
  /** Its kind, or `uniform` if it was given by impedances. */
  const char *kind;
  /** The number of conductors, and of waves that it has. */
  size_t conductor_count;
  /** The width of a strip. */
  double width;
  /** The gap between two strips, or beside a coplanar one. */
  double gap;
  /** How much longer a microstrip seems that ends open. */
  double open_end;
};

/** What a wave on a line does at one frequency. Set `size` before asking for it. */
struct rustscape_line_wave {
  /** The size of this struct. */
  size_t size;
  /** The impedance in ohms, without losses. */
  double impedance;
  /** The effective permittivity. */
  double permittivity;
  /** The attenuation by the metal in nepers for each metre. One neper is 8.686 dB. */
  double conductor;
  /** The attenuation by the dielectric in nepers for each metre. */
  double dielectric;
  /** The length of a wave in metres, infinite at 0 Hz. */
  double wavelength;
};

/** How closely a component for runs over time follows a line. */
struct rustscape_line_options {
  /** The size of this struct. */
  size_t size;
  /** The highest frequency in Hz that matters. */
  double highest;
  /**
   * The frequency in Hz whose impedance and speed a line on a board has over time, or
   * NaN for the highest one. Default: NaN.
   */
  double at;
  /** The largest difference that an S-parameter may have. Default: 0.001. */
  double error;
  /** The most poles of each mode. Default: 30. */
  size_t poles;
};

/** Sets a board without losses and with very thin strips. Pass the size of the struct. */
rustscape_status rustscape_board_init(
    rustscape_board *board,
    size_t size,
    double permittivity,
    double height);

/**
 * Makes a line on a board from its width in metres.
 *
 * `kind` is `microstrip`, `coupled-microstrip`, `stripline`, `coupled-stripline`,
 * `coplanar`, or `coplanar-backed` with a plane below the board. `gap` is that between
 * two strips, or on both sides of a coplanar one, and 0 for single strips.
 */
rustscape_status rustscape_line_on_board(
    const char *kind,
    const rustscape_board *board,
    double width,
    double gap,
    rustscape_line **line);

/**
 * Finds the line on a board that has an impedance in ohms at a frequency in Hz: a
 * `microstrip`, a `stripline`, or a `coupled-microstrip` for two impedances, those of
 * the even and the odd mode.
 */
rustscape_status rustscape_line_with_impedances(
    const char *kind,
    const rustscape_board *board,
    const double *impedances,
    size_t count,
    double frequency,
    rustscape_line **line);

/** Sets the defaults. Pass the size of the struct. */
rustscape_status rustscape_line_losses_init(
    rustscape_line_losses *losses,
    size_t size);

/**
 * Makes a line from its impedance in ohms and its effective permittivity, or with two
 * conductors from both numbers of the even and then of the odd mode. `count` is 1 or 2,
 * and the losses can be null.
 */
rustscape_status rustscape_line_uniform(
    const double *impedances,
    const double *permittivities,
    size_t count,
    const rustscape_line_losses *losses,
    rustscape_line **line);

/** Releases a line. */
rustscape_status rustscape_line_release(rustscape_line *line);

/** Tells what a line is. */
rustscape_status rustscape_line_get(
    const rustscape_line *line,
    rustscape_line_info *info);

/**
 * Gives a wave on a line at a frequency in Hz. The index is 0; for two conductors, 0 is
 * the even mode and 1 the odd one.
 */
rustscape_status rustscape_line_wave_at(
    const rustscape_line *line,
    double frequency,
    size_t index,
    rustscape_line_wave *wave);

/** Gives where formulas are used outside of their range, between two frequencies in Hz. */
rustscape_status rustscape_line_warnings(
    const rustscape_line *line,
    double lowest,
    double highest,
    rustscape_messages **messages);

/**
 * Computes the S-parameters of a piece with a length in metres. Ports 1 and 2 are the
 * near and the far end of the first conductor, 3 and 4 those of the second.
 *
 * There is a reference in ohms for each port, or one for all. The imaginary parts can
 * be null.
 */
rustscape_status rustscape_line_network(
    const rustscape_line *line,
    double length,
    const double *frequencies,
    size_t frequency_count,
    const double *reference_real,
    const double *reference_imaginary,
    size_t reference_count,
    rustscape_network **network);

/** Sets the defaults up to a frequency in Hz. Pass the size of the struct. */
rustscape_status rustscape_line_options_init(
    rustscape_line_options *options,
    size_t size,
    double highest);

/**
 * Makes a component with this name for runs over time from a piece with a length in
 * metres.
 */
rustscape_status rustscape_line_over_time(
    const rustscape_line *line,
    const char *name,
    double length,
    const rustscape_line_options *options,
    rustscape_time_model **model);

/* --------------------------------------------------------------------------
 * States that repeat, by harmonic balance.
 *
 * `docs/periodic.md` explains them. Amplitudes are peak values: a variable is the sum of
 * the real parts of `X exp(j 2 pi f t)`, so a cosine has the phase 0. The product `a`,
 * `b` of two tones lies at `a f1 + b f2`; with one tone, `a` is the harmonic and `b` is
 * 0. The product 0, 0 is the mean.
 * -------------------------------------------------------------------------- */

/**
 * A wave for an input of the model, `mean + amplitude cos(2 pi frequency t + phase)`.
 * This struct will never change.
 */
struct rustscape_drive {
  /** The name of the input. */
  const char *input;
  /** The peak amplitude in the SI unit of the input. */
  double amplitude;
  /** The frequency in Hz: that of a tone or of a harmonic of one. */
  double frequency;
  /** The phase in radians. */
  double phase;
  /** The mean in the SI unit of the input. */
  double mean;
};

/** Which state to look for. `rustscape_periodic_request_init` sets the defaults. */
struct rustscape_periodic_request {
  /** The size of this struct. */
  size_t size;
  /**
   * One frequency in Hz or two with which the sources repeat. For an oscillator, a
   * guess.
   */
  const double *tones;
  /** How many there are. */
  size_t tone_count;
  /**
   * The highest harmonic to keep, for all tones or for each. Default: none, for 20
   * with one tone and 7 with two.
   */
  const uint32_t *harmonics;
  /** How many numbers of harmonics there are. */
  size_t harmonic_count;
  /** Waves for inputs of the model. Several for one input are added. */
  const rustscape_drive *drives;
  /** How many there are. */
  size_t drive_count;
  /**
   * The variable that shows the oscillation of a model that oscillates by itself, or
   * null.
   */
  const char *oscillation;
  /**
   * Of the products of two tones, those with `|a| + |b|` up to this number are kept.
   * Default: 0, for the highest harmonic.
   */
  uint32_t order;
  /** The most iterations of one attempt. Default: 100. */
  uint32_t iterations;
  /** How exact the equations are solved. Default: 1e-9. */
  double tolerance;
  /**
   * Least number of moments in each period at which the equations are evaluated.
   * Default: 0, for about four for each harmonic.
   */
  uint32_t points;
  /** Must be 0. */
  uint32_t reserved;
};

/**
 * How well a state was computed. Set `size` before asking for it. Errors are relative to
 * how far a variable moves, and each has the variable where it is, or null. Numbers that
 * are not known are NaN. The texts belong to the state.
 */
struct rustscape_periodic_accuracy {
  /** The size of this struct. */
  size_t size;
  /** The largest amplitude among the harmonics that were left out. */
  double omitted;
  /** Its variable. */
  const char *omitted_variable;
  /** By how much they would change an amplitude that was kept. */
  double truncation;
  /** Its variable. */
  const char *truncation_variable;
  /** By how much more moments in a period would change an amplitude. */
  double aliasing;
  /** Its variable. */
  const char *aliasing_variable;
  /** The amplitude of the highest harmonics that were kept. */
  double highest;
  /** Its variable. */
  const char *highest_variable;
  /**
   * The largest error of an equation of the model, relative to its terms. 0 if all
   * hold within the tolerance.
   */
  double residual;
};

/**
 * How far a run over time moved away from a periodic state, relative to how far each
 * variable moves. Set `size` before asking for it. The texts belong to the state.
 */
struct rustscape_followed {
  /** The size of this struct. */
  size_t size;
  /** The largest difference in the first period. */
  double first;
  /** The variable that has it, or null if there is none. */
  const char *first_variable;
  /** The largest difference in the last period. */
  double last;
  /** The variable that has it, or null if there is none. */
  const char *last_variable;
};

/** Sets the defaults. Pass the size of the struct. The program adds the tones. */
rustscape_status rustscape_periodic_request_init(
    rustscape_periodic_request *request,
    size_t size);

/**
 * Finds a state that repeats, with the present inputs and parameters of a simulation,
 * which stays as it is.
 *
 * Fails with the code `no-periodic-form` if the model has a part that the method cannot
 * take, with `no-periodic-state` if none was found, and with `not-in-this-build` if the
 * library was built without it.
 */
rustscape_status rustscape_simulation_periodic_state(
    const rustscape_simulation *simulation,
    const rustscape_periodic_request *request,
    rustscape_periodic_state **state);

/** Releases a periodic state. */
rustscape_status rustscape_periodic_state_release(
    rustscape_periodic_state *state);

/**
 * Gives the frequencies of the tones in Hz. That of an oscillator is the one that was
 * found.
 */
rustscape_status rustscape_periodic_state_tones(
    const rustscape_periodic_state *state,
    const double **tones,
    size_t *count);

/** Gives the number of products of the tones that were kept. */
rustscape_status rustscape_periodic_state_product_count(
    const rustscape_periodic_state *state,
    size_t *count);

/**
 * Gives a product and its frequency in Hz. Frequencies rise, and the index 0 is the
 * mean. Each of the last three can be null.
 */
rustscape_status rustscape_periodic_state_product(
    const rustscape_periodic_state *state,
    size_t index,
    int32_t *a,
    int32_t *b,
    double *frequency);

/** Gives the names of all variables that have a spectrum. */
rustscape_status rustscape_periodic_state_names(
    const rustscape_periodic_state *state,
    rustscape_names **names);

/**
 * Copies the SI unit of a variable.
 *
 * `unit` has room for `capacity` bytes, and `length` gets the number of bytes without
 * the zero at the end. If `unit` is null, only `length` is written.
 */
rustscape_status rustscape_periodic_state_unit(
    const rustscape_periodic_state *state,
    const char *name,
    char *unit,
    size_t capacity,
    size_t *length);

/**
 * Copies the amplitudes of a variable for all products in their order, in a unit or in
 * SI units if it is null.
 *
 * `real` and `imaginary` each have room for `capacity` numbers, and `count` gets the
 * number of products. If both are null, only `count` is written.
 */
rustscape_status rustscape_periodic_state_spectrum(
    const rustscape_periodic_state *state,
    const char *name,
    const char *unit,
    double *real,
    double *imaginary,
    size_t capacity,
    size_t *count);

/**
 * Gives the amplitude of the product `a`, `b` in a variable. Each of the last two can be
 * null.
 */
rustscape_status rustscape_periodic_state_amplitude(
    const rustscape_periodic_state *state,
    const char *name,
    int32_t a,
    int32_t b,
    const char *unit,
    double *real,
    double *imaginary);

/** Gives the value of a variable at a time in seconds. */
rustscape_status rustscape_periodic_state_value(
    const rustscape_periodic_state *state,
    const char *name,
    double time,
    const char *unit,
    double *value);

/**
 * Copies a variable over one period of the slowest tone. `times` and `values` each have
 * room for `points` numbers, or are null.
 */
rustscape_status rustscape_periodic_state_waveform(
    const rustscape_periodic_state *state,
    const char *name,
    const char *unit,
    uint32_t points,
    double *times,
    double *values);

/**
 * Copies the mean power of a voltage and a current, or of any other pair whose product
 * is a power, for all products in their order, in SI units.
 *
 * `power` has room for `capacity` numbers, and `count` gets the number of products. If
 * `power` is null, only `count` is written.
 */
rustscape_status rustscape_periodic_state_power(
    const rustscape_periodic_state *state,
    const char *across,
    const char *through,
    double *power,
    size_t capacity,
    size_t *count);

/**
 * Gives the amplitude of a product in one variable divided by that of a product in
 * another, in SI units: the gain of an amplifier or of a conversion.
 */
rustscape_status rustscape_periodic_state_gain(
    const rustscape_periodic_state *state,
    const char *output,
    int32_t output_a,
    int32_t output_b,
    const char *input,
    int32_t input_a,
    int32_t input_b,
    double *real,
    double *imaginary);

/** Tells how well a state was computed. */
rustscape_status rustscape_periodic_state_accuracy(
    const rustscape_periodic_state *state,
    rustscape_periodic_accuracy *accuracy);

/** Gives what may be wrong with a state. */
rustscape_status rustscape_periodic_state_warnings(
    const rustscape_periodic_state *state,
    rustscape_messages **messages);

/**
 * Runs the model over time from a state for some periods. If the difference grows, a
 * real system would leave the state. The simulation stays as it is.
 */
rustscape_status rustscape_simulation_follow_periodic(
    const rustscape_simulation *simulation,
    const rustscape_periodic_state *state,
    uint32_t periods,
    rustscape_followed *followed);

/* --------------------------------------------------------------------------
 * Simulation units of FMI.
 * -------------------------------------------------------------------------- */

/** How to use a simulation unit. */
struct rustscape_unit_options {
  /** The size of this struct. */
  size_t size;
  /**
   * The interface to use: `me` for Model Exchange, `cs` for Co-Simulation, or
   * `auto`, the default, for Model Exchange if the unit has it.
   */
  const char *kind;
  /**
   * Seconds between two communication points of Co-Simulation, or 0 for what
   * the unit suggests.
   */
  double step;
  /**
   * The relative tolerance for a solver in the unit, or 0 for what the unit
   * suggests.
   */
  double tolerance;
  /** Other variables of the unit that shall be outputs too. */
  const char *const *outputs;
  /** How many there are. */
  size_t output_count;
  /**
   * 1 to run the unit in a process of its own, so that a crash of the unit is
   * only an error of the run. The default is 0.
   */
  int32_t isolate;
  /**
   * The program `rustscape` that hosts an isolated unit, or null for the one
   * beside this program or in the search path of the system.
   */
  const char *host;
  /**
   * How long an isolated unit may take for one answer in seconds, or 0 for a
   * minute.
   */
  double time_limit;
};

/** How to export a model as a simulation unit. */
struct rustscape_export_options {
  /** The size of this struct. */
  size_t size;
  /**
   * What the unit is for: `cs` for Co-Simulation, `me` for Model Exchange,
   * `both`, or `auto`, the default, for all that the model allows.
   */
  const char *kinds;
  /**
   * The name of the libraries in the unit, or null for one made from that of
   * the model.
   */
  const char *name;
  /** Variables that are outputs, besides the declared ones. */
  const char *const *outputs;
  /** How many there are. */
  size_t output_count;
  /**
   * Runtime libraries for the platforms on which the unit shall run. Without
   * any, it is the one beside this program, for systems like this one.
   */
  const char *const *runtimes;
  /** How many there are. */
  size_t runtime_count;
};

/** Sets the defaults. Pass the size of the struct. */
rustscape_status rustscape_unit_options_init(
    rustscape_unit_options *options,
    size_t size);

/**
 * Adds a simulation unit of FMI 2.0 or 3.0 as a component.
 *
 * `name` is its name in models, or null for that of the file. `options` can be
 * null. The file is read now, but nothing of it runs. Each run then loads the
 * library in it, which is code of others with all rights of the program that
 * hosts it. `notes` gets what the user should know, and can be null.
 */
rustscape_status rustscape_project_add_unit(
    rustscape_project *project,
    const char *path,
    const char *name,
    const rustscape_unit_options *options,
    rustscape_messages **notes);

/** Sets the defaults. Pass the size of the struct. */
rustscape_status rustscape_export_options_init(
    rustscape_export_options *options,
    size_t size);

/**
 * Writes a model as a unit of FMI 3.0, which other tools can run.
 *
 * `path` should end in `.fmu`. `compile` says which parameters are tunable, and
 * `run` has the usual length of a run and the settings of the solver for
 * Co-Simulation. All three structs can be null. `notes` gets what the user should
 * know, such as why Model Exchange is not possible, and can be null.
 */
rustscape_status rustscape_model_export_unit(
    const rustscape_model *model,
    const char *path,
    const rustscape_export_options *options,
    const rustscape_compile_options *compile,
    const rustscape_options *run,
    rustscape_messages **notes);

/* --------------------------------------------------------------------------
 * The objects that a program holds.
 *
 * A program gets numbers in the form of pointers. They are never used as
 * addresses, and none is given out twice, so every mistake with a released
 * object is noticed.
 * -------------------------------------------------------------------------- */

/**
 * Says how many objects the program has not released yet.
 *
 * This helps to find forgotten ones, which other tools do not report. Other
 * threads may make and release objects at the same time.
 */
rustscape_status rustscape_object_count(size_t *count);

#ifdef __cplusplus
}
#endif

#endif /* RUSTSCAPE_H */
