# rustscape in C

The C interface has the [four concepts of all bindings](../bindings.md): a model, a compiled model, a simulation and results. `rustscape.h` describes every function; this page shows how they fit together. For C++, [cpp.md](cpp.md) describes a more comfortable interface.

It needs a C11 compiler. Rust is needed only to build the library.

## Install

Unpack the file `rustscape-c-` of the [release](../install.md) for your system. Or build it in a copy of the repository:

```sh
just c-install /opt/rustscape
```

Both give a directory with headers, a shared and a static library, a CMake package and a file for `pkg-config`, which can be moved. It is called `/opt/rustscape` here. With CMake:

```cmake
find_package(rustscape REQUIRED)    # with -DCMAKE_PREFIX_PATH=/opt/rustscape
target_link_libraries(program PRIVATE rustscape::c)
```

| Target | For |
|---|---|
| `rustscape::c`, `rustscape::cpp` | C and C++ with the shared library |
| `rustscape::c_static`, `rustscape::cpp_static` | The same with everything in the program |

With `pkg-config`, on Linux and macOS:

```sh
export PKG_CONFIG_PATH=/opt/rustscape/lib/pkgconfig
cc program.c $(pkg-config --cflags --libs rustscape) -Wl,-rpath,/opt/rustscape/lib
```

[bindings/c/sample](../../bindings/c/sample) is a complete project with both. On Windows, `rustscape_c.dll` in `bin` must be in the `PATH` or beside the program. The static library for MSVC needs programs that are compiled with `/MD`.

## First program

A tank is filled with 10 litres per second. The function `must` ends the program if something fails.

```c
#include <stdio.h>
#include <stdlib.h>

#include <rustscape.h>

static const char TANK[] =
    "component tank\n"
    "  inputs\n"
    "    inflow = {0, 'm^3/s'};\n"
    "  end\n"
    "  parameters\n"
    "    area = {2, 'm^2'};\n"
    "    drain = {100, 's/m^2'};\n"
    "  end\n"
    "  variables\n"
    "    level = {value = {0, 'm'}, priority = priority.high};\n"
    "  end\n"
    "  equations\n"
    "    area*der(level) == inflow - level/drain;\n"
    "  end\n"
    "end\n";

static void must(rustscape_status status) {
  if (status != RUSTSCAPE_STATUS_OK) {
    fprintf(stderr, "%s\n", rustscape_last_error_text());
    exit(1);
  }
}

int main(void) {
  const char *changed = "area", *value = "15000 cm^2";
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  rustscape_results *results = NULL;
  rustscape_options options;
  const double *times = NULL, *levels = NULL;
  size_t count = 0;

  must(rustscape_project_from_text("tank.scape", TANK, &project));
  must(rustscape_project_model(project, NULL, &changed, &value, 1, &model));
  must(rustscape_model_compile(model, NULL, &compiled));

  must(rustscape_options_init(&options, sizeof options));
  options.stop = 300.0;
  options.interval = 100.0;
  must(rustscape_compiled_simulate(compiled, &options, &run));
  must(rustscape_simulation_set(run, "inflow", 10.0, "l/s"));
  must(rustscape_simulation_run(run, NULL));

  must(rustscape_simulation_results(run, &results));
  must(rustscape_results_times(results, &times, &count));
  must(rustscape_results_column(results, "level", &levels, &count));
  for (size_t row = 0; row < count; ++row) {
    printf("%3.0f s  %.3f m\n", times[row], levels[row]);
  }

  must(rustscape_results_release(results));
  must(rustscape_simulation_release(run));
  must(rustscape_compiled_release(compiled));
  must(rustscape_model_release(model));
  must(rustscape_project_release(project));
  return 0;
}
```

```text
  0 s  0.000 m
100 s  0.487 m
200 s  0.736 m
300 s  0.865 m
```

`rustscape_project_open` reads a file or a directory instead of a text. `times` and `levels` point into the results without a copy, in SI units; `rustscape_results_values` copies and converts.

## Objects

- A function that makes an object puts it into the last pointers. If it fails, it sets them to null.
- Each kind has one function `rustscape_..._release`. Null is allowed. The order does not matter, because an object keeps what it needs of others.
- Texts and lists that you get belong to the object that you asked, and are valid until it is released.
- `rustscape_object_count` says how many objects exist. A test can check that none is left at the end.

Several threads can use the same object, except a simulation. If a second thread, or a function that a run calls, uses a simulation that is in use, it gets `RUSTSCAPE_STATUS_INVALID_ARGUMENT`.

## Structs with a size

Option structs and structs that the library fills begin with their size, so that later versions can add fields at their end. Fill options with their `_init` function and change what you need. For others, set the size:

```c
rustscape_channel channel = {.size = sizeof channel};
```

A program works with every library that has the same major number of the binary interface and at least the same minor number. A program that loads the library itself can ask `rustscape_abi_is_compatible`. This number is not the version of rustscape.

## Errors

Each function returns a status, and `rustscape_last_error` gives the details in the same thread. The [fields](../bindings.md#errors) are those of all languages.

```c
#include <stdio.h>
#include <string.h>

#include <rustscape.h>

static const char WRONG[] =
    "component wrong\n"
    "  parameters\n"
    "    R = {1, 'kOhm'};\n"
    "  end\n"
    "  variables\n"
    "    v = {0, 'V'};\n"
    "  end\n"
    "  equations\n"
    "    v == R;\n"
    "  end\n"
    "end\n";

int main(void) {
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_status status = rustscape_project_from_text("wrong.scape", WRONG, &project);
  if (status == RUSTSCAPE_STATUS_OK) {
    status = rustscape_project_model(project, NULL, NULL, NULL, 0, &model);
  }
  if (status != RUSTSCAPE_STATUS_OK) {
    rustscape_error *error = NULL;
    rustscape_error_info info = {.size = sizeof info};
    rustscape_last_error(&error);
    rustscape_error_get(error, &info);
    printf("status %d, %s in line %u of %s\n", (int)status, info.code, (unsigned)info.line,
           info.file);
    rustscape_error_release(error);
  }
  rustscape_model_release(model);
  rustscape_project_release(project);
  return 0;
}
```

```text
status 1, unit-mismatch in line 9 of wrong.scape
```

## Functions of the program

A function returns 0 and writes its result, or returns another number if it fails. Before that it can call `rustscape_callback_error` with a message and an object of its own. The caller of the run gets this object back.

```c
#include <stdio.h>

#include <rustscape.h>

static const char TANK[] =
    "component tank\n"
    "  inputs\n"
    "    inflow = {0, 'm^3/s'};\n"
    "  end\n"
    "  variables\n"
    "    level = {value = {0, 'm'}, priority = priority.high};\n"
    "  end\n"
    "  equations\n"
    "    {2, 'm^2'}*der(level) == inflow;\n"
    "  end\n"
    "end\n";

/* A pump that supplies 0.1 m^3/s until it breaks. */
struct pump {
  double breaks_at;
  int serial_number;
};

static int32_t flow(void *user, double time, double *result) {
  struct pump *pump = user;
  if (time > pump->breaks_at) {
    rustscape_callback_error("the pump broke", pump, NULL);
    return 1;
  }
  *result = 0.1;
  return 0;
}

int main(void) {
  struct pump pump = {.breaks_at = 6.0, .serial_number = 1234};
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  rustscape_input_function function;
  rustscape_error *error = NULL;
  rustscape_error_info info = {.size = sizeof info};
  double level = 0.0;

  if (rustscape_project_from_text("tank.scape", TANK, &project) ||
      rustscape_project_model(project, NULL, NULL, NULL, 0, &model) ||
      rustscape_model_compile(model, NULL, &compiled) ||
      rustscape_compiled_simulate(compiled, NULL, &run) ||
      rustscape_input_function_init(&function, sizeof function)) {
    fprintf(stderr, "%s\n", rustscape_last_error_text());
    return 1;
  }
  function.value = flow;
  function.user = &pump;
  function.every = 1.0;
  if (rustscape_simulation_set_input_function(run, "inflow", &function) ||
      rustscape_simulation_run(run, NULL)) {
    rustscape_last_error(&error);
    rustscape_error_get(error, &info);
    printf("%s at %.0f s\n", info.code, info.time);
    if (info.original != NULL) {
      printf("pump %d\n", ((struct pump *)info.original)->serial_number);
    }
    rustscape_error_release(error);
  }

  /* The run stayed at the last good step and goes on with another pump. */
  rustscape_simulation_set(run, "inflow", 0.2, NULL);
  rustscape_simulation_run(run, NULL);
  rustscape_simulation_value(run, "level", NULL, &level);
  printf("%.2f m\n", level);

  rustscape_simulation_release(run);
  rustscape_compiled_release(compiled);
  rustscape_model_release(model);
  rustscape_project_release(project);
  return 0;
}
```

```text
host-function-failed at 7 s
pump 1234
0.65 m
```

Equations can call a function too. Declare its name and its units before building the model, and supply it to each simulation:

```c
#include <stdio.h>
#include <stdlib.h>

#include <rustscape.h>

static const char BOAT[] =
    "component boat\n"
    "  variables\n"
    "    v = {value = {0, 'm/s'}, priority = priority.high};\n"
    "  end\n"
    "  equations\n"
    "    {2, 's'}*der(v) == wind(time) - v;\n"
    "  end\n"
    "end\n";

static void must(rustscape_status status) {
  if (status != RUSTSCAPE_STATUS_OK) {
    fprintf(stderr, "%s\n", rustscape_last_error_text());
    exit(1);
  }
}

static int32_t wind(void *user, const double *arguments, size_t count, double *result) {
  (void)user;
  (void)count;
  *result = 1.0 + arguments[0];
  return 0;
}

int main(void) {
  const char *seconds = "s";
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  double v = 0.0;
  must(rustscape_project_from_text("boat.scape", BOAT, &project));
  must(rustscape_project_add_function(project, "wind", &seconds, 1, "m/s"));
  must(rustscape_project_model(project, NULL, NULL, NULL, 0, &model));
  must(rustscape_model_compile(model, NULL, &compiled));
  must(rustscape_compiled_simulate(compiled, NULL, &run));
  must(rustscape_simulation_set_function(run, "wind", wind, NULL, NULL));
  must(rustscape_simulation_run(run, NULL));
  must(rustscape_simulation_value(run, "v", "m/s", &v));
  printf("%.3f m/s\n", v);
  must(rustscape_simulation_release(run));
  must(rustscape_compiled_release(compiled));
  must(rustscape_model_release(model));
  must(rustscape_project_release(project));
  return 0;
}
```

```text
9.007 m/s
```

The library calls `release` of a function once when nothing needs the function any more, also if setting it failed. Until then the memory behind `user` must stay. A snapshot, a sweep or another simulation can keep the function longer than the run.

A function must not leave with `longjmp` or an exception. The C++ interface takes care of exceptions.

## Analyses

`rustscape_simulation_operating_point`, `_trim`, `_linearise`, `_sweep`, `_sweep_with`, `_noise`, `_noise_total`, `_stimulated`, `_sensitivities` and `rustscape_fit_run` do what [bindings.md](../bindings.md#analyses) says. A sweep calls functions of the program from several threads at the same time unless `threads` is 1.

`rustscape_canceller_cancel` stops a run or a sweep from any thread. A run that was cancelled returns `RUSTSCAPE_STATUS_OK` with the progress `RUSTSCAPE_PROGRESS_CANCELLED`. Fits, sensitivities and operating points cannot be cancelled.

The function of `rustscape_simulation_sweep_with` gets a simulation that exists only during the call, and writes its results into a list. If it fails, only its sample does.

## Amplitudes at one frequency

With `phasor`, a compiled model computes [amplitudes](../phasors.md) instead of waves, and `rotating` names angles that turn with the network. The fields are at the end of `rustscape_compile_options`; programs that were compiled without them work as before. This [coil](../../bindings/scenario/feeder.scape) has a source whose speed settles:

```c
#include <stdio.h>
#include <stdlib.h>

#include <rustscape.h>

static void must(rustscape_status status) {
  if (status != RUSTSCAPE_STATUS_OK) {
    fprintf(stderr, "%s\n", rustscape_last_error_text());
    exit(1);
  }
}

int main(void) {
  const char *rotating = "theta";
  const double time = 0.005;
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  rustscape_results *results = NULL;
  rustscape_compile_options options;
  double sizes[4096], wave = 0.0;
  size_t count = 0;
  must(rustscape_project_open("../bindings/scenario/feeder.scape", &project));
  must(rustscape_project_model(project, NULL, NULL, NULL, 0, &model));
  must(rustscape_compile_options_init(&options, sizeof options));
  must(rustscape_hertz("50 Hz", &options.phasor));
  options.rotating = &rotating;
  options.rotating_count = 1;
  must(rustscape_model_compile(model, &options, &compiled));
  must(rustscape_compiled_simulate(compiled, NULL, &run));
  must(rustscape_simulation_advance_to(run, 0.5, NULL));
  must(rustscape_simulation_results(run, &results));
  must(rustscape_results_amplitude(results, "i", "A", sizes, 4096, &count));
  must(rustscape_results_waveform(results, "i", "A", &time, 1, &wave));
  printf("%.1f A, and %.1f A at 5 ms\n", sizes[count - 1], wave);
  must(rustscape_results_release(results));
  must(rustscape_simulation_release(run));
  must(rustscape_compiled_release(compiled));
  must(rustscape_model_release(model));
  must(rustscape_project_release(project));
  return 0;
}
```

```text
77.1 A, and 91.8 A at 5 ms
```

`rustscape_results_amplitude` and `_phase` copy like `rustscape_results_values`. `rustscape_results_phasor_frequency` gives 0 for a model without phasors.

## Faults

`rustscape_project_model_with_faults` builds a model with [faults](../faults.md). `rustscape_simulation_start_fault` and `rustscape_simulation_end_fault` call one that was chosen with `from = call`:

```c
#include <stdio.h>
#include <stdlib.h>

#include <rustscape.h>

static void must(rustscape_status status) {
  if (status != RUSTSCAPE_STATUS_OK) {
    fprintf(stderr, "%s\n", rustscape_last_error_text());
    exit(1);
  }
}

int main(void) {
  const char *const chosen[] = {"lamp.worn(from = call)", "open(coil.p, from = 6 ms)"};
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  rustscape_fault_changes *changes = NULL;
  rustscape_fault_change change;
  rustscape_options options;
  size_t count = 0, index;

  must(rustscape_options_init(&options, sizeof options));
  options.stop = 8e-3;
  must(rustscape_project_open("../bindings/scenario/faults", &project));
  must(rustscape_project_model_with_faults(project, "circuit", NULL, NULL, 0, chosen, 2, &model));
  must(rustscape_model_compile(model, NULL, &compiled));
  must(rustscape_compiled_simulate(compiled, &options, &run));
  must(rustscape_simulation_advance_to(run, 2e-3, NULL));
  must(rustscape_simulation_start_fault(run, "lamp.worn"));
  must(rustscape_simulation_run(run, NULL));

  must(rustscape_simulation_fault_changes(run, &changes));
  must(rustscape_fault_changes_count(changes, &count));
  for (index = 0; index < count; ++index) {
    change.size = sizeof change;
    must(rustscape_fault_changes_get(changes, index, &change));
    printf("%s %s at %.3f s\n", change.fault, change.began ? "began" : "ended", change.time);
  }

  must(rustscape_fault_changes_release(changes));
  must(rustscape_simulation_release(run));
  must(rustscape_compiled_release(compiled));
  must(rustscape_model_release(model));
  must(rustscape_project_release(project));
  return 0;
}
```

```text
lamp.worn began at 0.002 s
open(coil.p) began at 0.006 s
```

`rustscape_model_faults` lists the faults that the parts state. `rustscape_project_fault_study` runs a `rustscape_fault_study` and gives a `rustscape_fault_table`, which has the values and errors of all cases and can be read as CSV, JSON or text. [bindings.md](../bindings.md#faults) describes both.

## Why a run did what it did

A run can say [why it did what it did](../why.md). This asks a [boiler](../../bindings/scenario/boiler.scape) what is behind the heat that it loses after 5 s:

```c
#include <stdio.h>
#include <stdlib.h>

#include <rustscape.h>

static void must(rustscape_status status) {
  if (status != RUSTSCAPE_STATUS_OK) {
    fprintf(stderr, "%s\n", rustscape_last_error_text());
    exit(1);
  }
}

int main(void) {
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  rustscape_explanation *explanation = NULL;
  rustscape_reason reason = {.size = sizeof reason};
  size_t count = 0, index;

  must(rustscape_project_open("../bindings/scenario/boiler.scape", &project));
  must(rustscape_project_model(project, NULL, NULL, NULL, 0, &model));
  must(rustscape_model_compile(model, NULL, &compiled));
  must(rustscape_compiled_simulate(compiled, NULL, &run));
  must(rustscape_simulation_run(run, NULL));

  must(rustscape_simulation_explain_value(run, "loss", 5.0, &explanation));
  must(rustscape_explanation_reason_count(explanation, &count));
  for (index = 0; index < count; ++index) {
    must(rustscape_explanation_reason(explanation, index, &reason));
    printf("%s %s\n", reason.kind, reason.name);
  }

  must(rustscape_explanation_release(explanation));
  must(rustscape_simulation_release(run));
  must(rustscape_compiled_release(compiled));
  must(rustscape_model_release(model));
  must(rustscape_project_release(project));
  return 0;
}
```

```text
equation loss = G * (T - room)
term G * (T - room)
```

`rustscape_simulation_explain_change` and `rustscape_simulation_explain_slow` answer the other questions. `rustscape_explanation_get` gives the head of an answer, and `rustscape_explanation_text` all of it for people. [bindings.md](../bindings.md#why-a-run-did-what-it-did) describes the rest.

## Radio circuits

`rustscape_simulation_s_parameters` gives the network between the ports of a model, and `rustscape_network_open` that of a Touchstone file. This strip has 50 ohms on a board 1.6 mm thick:

```c
#include <stdio.h>
#include <stdlib.h>

#include <rustscape.h>

static void must(rustscape_status status) {
  if (status != RUSTSCAPE_STATUS_OK) {
    fprintf(stderr, "%s\n", rustscape_last_error_text());
    exit(1);
  }
}

int main(void) {
  const double impedance = 50.0, frequency = 2.4e9;
  rustscape_board board;
  rustscape_line *line = NULL;
  rustscape_line_info info = {.size = sizeof info};
  rustscape_network *piece = NULL;
  double back = 0.0;
  size_t count = 0;

  must(rustscape_board_init(&board, sizeof board, 4.3, 1.6e-3));
  must(rustscape_line_with_impedances("microstrip", &board, &impedance, 1, frequency, &line));
  must(rustscape_line_get(line, &info));
  printf("%.2f mm wide\n", 1e3 * info.width);

  must(rustscape_line_network(line, 0.03, &frequency, 1, &impedance, NULL, 1, &piece));
  must(rustscape_network_decibels(piece, 1, 1, &back, 1, &count));
  printf("matched: %s\n", back < -40.0 ? "yes" : "no");

  must(rustscape_network_release(piece));
  must(rustscape_line_release(line));
  return 0;
}
```

```text
3.12 mm wide
matched: yes
```

Complex numbers are two lists, one of real and one of imaginary parts. A `rustscape_periodic_request` asks for [states that repeat](../periodic.md), with `rustscape_simulation_periodic_state`. [bindings.md](../bindings.md#radio-circuits) lists all operations.

## The best design

A `rustscape_design_problem` says what can be chosen, what for, and what must hold. This [load](../../bindings/scenario/lift.scape) should come to its place as early as possible, but never more than 5 cm too far:

```c
#include <math.h>
#include <stdio.h>
#include <stdlib.h>

#include <rustscape.h>

static void must(rustscape_status status) {
  if (status != RUSTSCAPE_STATUS_OK) {
    fprintf(stderr, "%s\n", rustscape_last_error_text());
    exit(1);
  }
}

int main(void) {
  static const double springs[] = {50.0, 100.0, 200.0};
  rustscape_project *project = NULL;
  rustscape_design_problem *problem = NULL;
  rustscape_optimum *optimum = NULL;
  rustscape_measure soon, highest;
  rustscape_design_parameter found;
  rustscape_design_limit limit;
  rustscape_options options;
  size_t index;

  must(rustscape_measure_init(&soon, sizeof soon, "x", RUSTSCAPE_MEASURE_KIND_REACHES));
  soon.level = 0.9;
  must(rustscape_measure_init(&highest, sizeof highest, "x", RUSTSCAPE_MEASURE_KIND_LARGEST));
  must(rustscape_design_problem_new(&problem));
  must(rustscape_design_problem_between(problem, "damping", 1.0, 40.0));
  must(rustscape_design_problem_list(problem, "stiffness", springs, 3));
  must(rustscape_design_problem_goal(problem, &soon, 0, RUSTSCAPE_OVER_WORST, NULL));
  must(rustscape_design_problem_limit(problem, &highest, -INFINITY, 1.05, -1.0, NULL));

  must(rustscape_options_init(&options, sizeof options));
  options.stop = 1.0;
  must(rustscape_project_open("../bindings/scenario/lift.scape", &project));
  must(rustscape_project_optimise(project, NULL, NULL, NULL, 0, problem, NULL, &options, NULL,
                                  &optimum));
  for (index = 0; index < 2; ++index) {
    found.size = sizeof found;
    must(rustscape_optimum_parameter(optimum, 0, index, &found));
    printf("%s = %.2f %s\n", found.name, found.value, found.unit);
  }
  limit.size = sizeof limit;
  must(rustscape_optimum_limit(optimum, 0, 0, &limit));
  printf("the limit %s\n", limit.decides ? "decides" : "does not matter");

  must(rustscape_optimum_release(optimum));
  must(rustscape_design_problem_release(problem));
  must(rustscape_project_release(project));
  return 0;
}
```

```text
damping = 21.65 N*s/m
stiffness = 200.00 N/m
the limit decides
```

`rustscape_simulation_optimise` does the same with the adjustable parameters of a simulation. The text of `rustscape_optimum_text` has everything for people. If no design keeps all limits, the call succeeds nevertheless; ask `rustscape_optimum_is_kept`.

The option `progress` takes a function. If it returns something other than 0, the search ends, and the call fails with the code `host-function-failed` and what the function gave to `rustscape_callback_error`. To end a search with the best design so far, make a canceller with `rustscape_canceller_new`, set it as `canceller`, and cancel it from this function or another thread. [bindings.md](../bindings.md#the-best-design) describes the problem, the options and the answer.

## Verilog

`rustscape_project_open` also opens programs in Verilog-A and digital Verilog, and `rustscape_project_add_verilog` adds modules in Verilog-A to components. `rustscape_simulation_take_messages` gives what a program wrote. A [digital design](../bindings.md#digital-verilog) has functions of its own, from `rustscape_project_digital` to `rustscape_digital_save`. This program runs a [counter](../../bindings/scenario/counter.v) whose clock rises at 2.5 ns and every 5 ns after it:

```c
#include <stdio.h>
#include <stdlib.h>

#include <rustscape.h>

static void must(rustscape_status status) {
  if (status != RUSTSCAPE_STATUS_OK) {
    fprintf(stderr, "%s\n", rustscape_last_error_text());
    exit(1);
  }
}

int main(void) {
  rustscape_project *project = NULL;
  rustscape_digital_model *model = NULL;
  rustscape_digital *run = NULL;
  double count = 0.0;
  char bits[5];
  must(rustscape_project_open("../bindings/scenario/counter.v", &project));
  must(rustscape_project_digital(project, NULL, NULL, NULL, 0, &model));
  must(rustscape_digital_model_simulate(model, NULL, &run));
  must(rustscape_digital_set(run, "counter.enable", 1.0));
  must(rustscape_digital_advance_to(run, 20e-9, NULL));
  must(rustscape_digital_value(run, "counter.count", &count));
  must(rustscape_digital_bits(run, "counter.count", bits, sizeof bits, NULL));
  printf("%.0f or %s\n", count, bits);
  must(rustscape_digital_release(run));
  must(rustscape_digital_model_release(model));
  must(rustscape_project_release(project));
  return 0;
}
```

```text
4 or 0100
```

## Digital and analog parts

`rustscape_project_mixed` builds a program in Verilog-AMS, and `rustscape_model_couple` joins a model with a digital design or with pins of your program. A run of both has the functions from `rustscape_mixed_start` to `rustscape_mixed_restore`. Pins change at exact times, in picoseconds. This [program](../../bindings/scenario/charge.vams) charges a capacitor from 0 V to 5 V within 1 ms, and a pin tells when it has 2.5 V:

```c
#include <stdio.h>
#include <stdlib.h>

#include <rustscape.h>

static void must(rustscape_status status) {
  if (status != RUSTSCAPE_STATUS_OK) {
    fprintf(stderr, "%s\n", rustscape_last_error_text());
    exit(1);
  }
}

static void add(rustscape_links *links, rustscape_end from, rustscape_end to) {
  must(rustscape_links_add(links, &from, &to));
}

int main(void) {
  const rustscape_end go = {.size = sizeof go, .kind = "pin", .name = "go"};
  const rustscape_end net = {.size = sizeof net, .kind = "net", .name = "charge.go"};
  const rustscape_end half = {.size = sizeof half, .kind = "pin", .name = "half"};
  const rustscape_end above = {
      .size = sizeof above, .kind = "threshold", .name = "out.V", .low = 2.5, .high = 2.5};
  const rustscape_edge rise = {.time = 1000000000, .pin = 0, .level = 1};
  rustscape_project *project = NULL;
  rustscape_links *links = NULL;
  rustscape_mixed_model *model = NULL;
  rustscape_mixed *run = NULL;
  rustscape_edges *edges = NULL;
  rustscape_edge edge;
  rustscape_options options;
  must(rustscape_links_new(&links));
  add(links, go, net);
  add(links, above, half);
  must(rustscape_project_open("../bindings/scenario/charge.vams", &project));
  must(rustscape_project_mixed(project, NULL, NULL, NULL, 0, NULL, links, NULL, &model));
  must(rustscape_options_init(&options, sizeof options));
  options.stop = 5e-3;
  options.rtol = 1e-8;
  must(rustscape_mixed_model_simulate(model, &options, &run));
  must(rustscape_mixed_exchange(run, &rise, 1, 5000000000, &edges));
  must(rustscape_edges_get(edges, 0, &edge));
  printf("pin %zu has %d at %.3f ms\n", edge.pin, (int)edge.level, 1e-9 * (double)edge.time);
  must(rustscape_edges_release(edges));
  must(rustscape_mixed_release(run));
  must(rustscape_mixed_model_release(model));
  must(rustscape_links_release(links));
  must(rustscape_project_release(project));
  return 0;
}
```

```text
pin 1 has 1 at 1.693 ms
```

## Netlists, robots and simulation units

`rustscape_netlist_open` reads a [SPICE netlist](../spice.md), which says itself what to compute. `rustscape_netlist_run` makes a `rustscape_table` for an operating point, a sweep or a frequency response. An analysis over time needs `rustscape_netlist_simulate`, which gives a simulation.

`rustscape_project_add_robot` adds a robot from a file, `rustscape_project_add_robot_with_meshes` also its meshes, and `rustscape_simulation_save_view` writes [a page that shows the motion](../multibody.md#a-page-with-the-motion). `rustscape_project_set_simulator_value` answers programs in Verilog-A, and `rustscape_project_set_dialect` says how to read netlists. `rustscape_project_add_unit` uses a simulation unit, in a process of its own if `isolate` is 1, and `rustscape_model_export_unit` writes one. [bindings.md](../bindings.md#simulation-units) has all options.

`rustscape_assembly_open` reads the assembly in a STEP file, and the other functions that begin with `rustscape_assembly_` make a mechanism from it. [cad.md](../cad.md#in-each-language) has a program. Numbers that are not known, such as the mass without a density, are NaN, and lists of them null.

## Large networks

`threads` in `rustscape_options` lets several threads compute a [large network](../large-networks.md), with the same results. `rustscape_model_run_split` runs it in pieces, split at the couplers in it; `rustscape_split_results` gives what was recorded, and `rustscape_split_get` the error of each coupler. `rustscape_model_places_to_split` proposes places for couplers.

## While a run goes on

`rustscape_simulation_watch` gives a `rustscape_watch`, which shows [a run while another thread computes it](../live-view.md). `rustscape_watch_wait` and `rustscape_watch_latest` give a picture, or null if there is no new one; release each. `rustscape_picture_places` has seven numbers for each body: its position in m, and a unit quaternion with the real part first. `rustscape_watch_pause`, `_resume`, `_set_pace` and `_set` steer the run from any thread. With one thread, call `rustscape_simulation_advance_for` until `done` is 1, and look in between. `rustscape_simulation_changes` has the inputs that were changed, and `rustscape_simulation_repeat` lets this happen in another run. [bindings.md](../bindings.md#looking-at-a-run) has all operations.

## What the library notices, and what it cannot

| Mistake | Effect |
|---|---|
| Null where something is necessary | `RUSTSCAPE_STATUS_INVALID_ARGUMENT` |
| An object that was released, or releasing it twice | The same. Handles are never used again for another object |
| An object of another kind | The same |
| Text that is not UTF-8, an unknown constant, a wrong `size`, an impossible count | The same |
| A simulation in two threads, or from its own function | The same |
| A mistake in rustscape itself (a panic) | `RUSTSCAPE_STATUS_INTERNAL`. Its message is also written to the standard error output. Only the object that it happened in is unusable |
| A pointer to memory that is not valid, or a text without a zero byte at its end | Undefined, as everywhere in C |
| A list that is shorter than its count says | Undefined |
| Texts, columns or `original` after their owner was released | Undefined |
| A struct that was not filled with `_init` or zeros | Undefined values are used or refused |
| No memory left, or a stack that is too small | The program ends |

The library cannot be unloaded safely while a sweep runs. After `fork`, use it only in one of both processes.

## Numbers

On one machine, C gives the same numbers as every other language, to the last bit. For your own functions this needs a compiler that does not join a product and a sum into one operation: use `-ffp-contract=off`, or `/fp:precise` with MSVC.

## Tests

`just c-test` installs the interface below `target/c` and tests it with CMake and `pkg-config`, also with the address and undefined-behaviour sanitizers, and runs every program on this page.
