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

/** The recorded values of a run. */
typedef struct rustscape_results rustscape_results;

typedef struct rustscape_mode_change rustscape_mode_change;

/** The energy accounts of all components with ports. */
typedef struct rustscape_energy rustscape_energy;

typedef struct rustscape_energy_account rustscape_energy_account;

/** What a run needed so far. */
typedef struct rustscape_summary rustscape_summary;

typedef struct rustscape_work rustscape_work;

typedef struct rustscape_event_source rustscape_event_source;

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

/** The samples of a study. */
typedef struct rustscape_design rustscape_design;

typedef struct rustscape_distribution rustscape_distribution;

typedef struct rustscape_sweep_options rustscape_sweep_options;

/** The samples of a study with what was computed. */
typedef struct rustscape_samples rustscape_samples;

typedef struct rustscape_sample rustscape_sample;

/** Outputs at chosen times, and their derivatives by parameters. */
typedef struct rustscape_sensitivities rustscape_sensitivities;

typedef struct rustscape_measurement rustscape_measurement;

typedef struct rustscape_fit_options rustscape_fit_options;

/** Parameters that were found. */
typedef struct rustscape_fit rustscape_fit;

typedef struct rustscape_estimate rustscape_estimate;

typedef struct rustscape_fit_outcome rustscape_fit_outcome;

typedef struct rustscape_residual rustscape_residual;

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
#define RUSTSCAPE_ABI_MINOR 0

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
 * depend on nothing but its arguments. `rustscape_simulation_sweep` calls it
 * from several threads at the same time.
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
  /** Energy that was lost, usually as heat. */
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
 * Operating points.
 *
 * An analysis takes a simulation as the pattern for runs of its own, with its
 * options, functions and present inputs and parameters. The simulation stays
 * as it is, but cannot be used by others meanwhile.
 * -------------------------------------------------------------------------- */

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
  RUSTSCAPE_STATE_MATRIX_D = 3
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
