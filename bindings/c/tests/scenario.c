/* The scenario that every language computes; `bindings/scenario/README.md`
 * describes it. */

#include <inttypes.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <rustscape.h>

static FILE *record;

/* Ends the program if a call fails. */
static void must(rustscape_status status) {
  if (status != RUSTSCAPE_STATUS_OK) {
    fprintf(stderr, "%s\n", rustscape_last_error_text());
    exit(1);
  }
}

static void line(double value) {
  uint64_t bits;
  memcpy(&bits, &value, sizeof bits);
  fprintf(record, "%016" PRIx64 "\n", bits);
}

static void write_value(const char *name, double value) {
  fprintf(record, "value %s ", name);
  line(value);
}

static void write_column(const char *name, const double *values, size_t count) {
  size_t index;
  fprintf(record, "column %s %lu\n", name, (unsigned long)count);
  for (index = 0; index < count; ++index) {
    line(values[index]);
  }
}

/* Columns of recorded variables, with the times first. */
static void write_results(const rustscape_simulation *run, const char *const *names,
                          size_t count) {
  rustscape_results *results = NULL;
  const double *values = NULL;
  size_t rows = 0, index;
  must(rustscape_simulation_results(run, &results));
  must(rustscape_results_times(results, &values, &rows));
  write_column("time", values, rows);
  for (index = 0; index < count; ++index) {
    must(rustscape_results_column(results, names[index], &values, &rows));
    write_column(names[index], values, rows);
  }
  must(rustscape_results_release(results));
}

static rustscape_simulation *simulate(const rustscape_compiled *compiled, double stop) {
  static const char *const names[] = {"T", "on", "loss"};
  rustscape_simulation *run = NULL;
  rustscape_options options;
  must(rustscape_options_init(&options, sizeof options));
  options.stop = stop;
  options.rtol = 1e-7;
  options.atol = 1e-10;
  options.max_step = 5.0;
  options.record = names;
  options.record_count = 3;
  must(rustscape_compiled_simulate(compiled, &options, &run));
  return run;
}

static int32_t shower(void *user, double time, double *result) {
  (void)user;
  *result = 100.0 + 2.0 * time;
  return 0;
}

static int32_t room(void *user, double time, double *result) {
  const double part = time / 300.0;
  const double rest = 1.0 - part;
  (void)user;
  *result = 20.0 + part * rest;
  return 0;
}

static int32_t broken(void *user, double time, double *result) {
  if (time > 25.0) {
    must(rustscape_callback_error("tap closed", user, NULL));
    return 1;
  }
  *result = 1000.0;
  return 0;
}

/* Sections `run`, `other` and `again`. */
static void runs(const rustscape_compiled *compiled) {
  static const char *const sections[] = {"run", "other", "again"};
  static const char *const names[] = {"T", "on", "loss"};
  static const double conductances[] = {8.0, 6.0, 8.0};
  rustscape_simulation *run = simulate(compiled, 300.0);
  rustscape_snapshot *snapshot = NULL;
  rustscape_input_function function;
  double value = 0.0;
  size_t index;
  must(rustscape_input_function_init(&function, sizeof function));
  function.value = shower;
  function.every = 10.0;
  must(rustscape_simulation_set_input_function(run, "draw", &function));
  must(rustscape_input_function_init(&function, sizeof function));
  function.value = room;
  function.continuous = 1;
  function.unit = "degC";
  must(rustscape_simulation_set_input_function(run, "room", &function));
  must(rustscape_simulation_advance_to(run, 60.0, NULL));
  must(rustscape_simulation_snapshot(run, &snapshot));
  for (index = 0; index < 3; ++index) {
    if (index > 0) {
      must(rustscape_simulation_restore(run, snapshot));
    }
    must(rustscape_simulation_set(run, "G", conductances[index] / 1000.0, "kW/K"));
    must(rustscape_simulation_run(run, NULL));
    fprintf(record, "section %s\n", sections[index]);
    write_results(run, names, 3);
    must(rustscape_simulation_value(run, "T", "degC", &value));
    write_value("T", value);
  }
  must(rustscape_snapshot_release(snapshot));
  must(rustscape_simulation_release(run));
}

/* Section `steps`. */
static void steps(const rustscape_compiled *compiled) {
  rustscape_simulation *run = simulate(compiled, 300.0);
  double times[40], values[40];
  int k;
  must(rustscape_simulation_start(run));
  for (k = 0; k < 40; ++k) {
    must(rustscape_simulation_set(run, "draw", k % 2 == 0 ? 500.0 : 1500.0, NULL));
    must(rustscape_simulation_advance_by(run, 0.25, NULL));
    must(rustscape_simulation_time(run, &times[k]));
    must(rustscape_simulation_value(run, "T", NULL, &values[k]));
  }
  fprintf(record, "section steps\n");
  write_column("time", times, 40);
  write_column("T", values, 40);
  must(rustscape_simulation_release(run));
}

/* Sections `rest` and `linear`. */
static void rest_and_linear(const rustscape_simulation *run) {
  static const char *const input = "draw", *const output = "T";
  static const double frequencies[] = {0.0, 1e-4, 1e-3};
  rustscape_simulation *rest = NULL;
  rustscape_linear *linear = NULL;
  double value = 0.0, real[8], imaginary[8];
  size_t count = 0, index;
  must(rustscape_simulation_operating_point(run, &rest, NULL));
  fprintf(record, "section rest\n");
  must(rustscape_simulation_value(rest, "T", NULL, &value));
  write_value("T", value);
  must(rustscape_simulation_value(rest, "loss", NULL, &value));
  write_value("loss", value);

  must(rustscape_simulation_linearise(rest, &input, 1, &output, 1, &linear));
  fprintf(record, "section linear\n");
  must(rustscape_linear_poles(linear, real, imaginary, 8, &count));
  for (index = 0; index < count; ++index) {
    write_value("pole.real", real[index]);
    write_value("pole.imaginary", imaginary[index]);
  }
  must(rustscape_linear_frequency_response(linear, output, input, frequencies, 3, real,
                                           imaginary, NULL, NULL));
  write_column("real", real, 3);
  write_column("imaginary", imaginary, 3);
  must(rustscape_linear_release(linear));
  must(rustscape_simulation_release(rest));
}

/* Section `sweep`. */
static void sweep(const rustscape_simulation *run) {
  static const char *const names[] = {"G", "draw"}, *const output = "T";
  static const double conductances[] = {4.0, 8.0}, draws[] = {1000.0, 1500.0};
  static const double *const axes[] = {conductances, draws};
  static const size_t counts[] = {2, 2};
  rustscape_design *design = NULL;
  rustscape_samples *samples = NULL;
  rustscape_sweep_options options;
  double ends[4];
  size_t index;
  must(rustscape_design_grid(names, axes, counts, 2, &design));
  must(rustscape_sweep_options_init(&options, sizeof options));
  options.threads = 2;
  must(rustscape_simulation_sweep(run, design, &output, 1, &options, &samples));
  for (index = 0; index < 4; ++index) {
    rustscape_sample sample = {.size = sizeof sample};
    must(rustscape_samples_get(samples, index, &sample));
    ends[index] = sample.outputs == NULL ? NAN : sample.outputs[0];
  }
  fprintf(record, "section sweep\n");
  write_column("T", ends, 4);
  must(rustscape_samples_release(samples));
  must(rustscape_design_release(design));
}

/* Sections `sensitivities` and `fit`. */
static void slopes_and_fit(const rustscape_simulation *run) {
  static const char *const output = "T", *const parameters[] = {"G", "draw"};
  static const double moments[] = {50.0, 100.0};
  static const double times[] = {25.0, 50.0, 75.0, 100.0};
  static const double measured[] = {320.25, 320.5, 320.625, 320.75};
  static const double lower = 1.0, upper = 20.0;
  rustscape_sensitivities *found = NULL;
  rustscape_measurement measurement = {NULL, "T", times, measured, 4, 0.0};
  rustscape_unknowns unknowns;
  rustscape_fit *fit = NULL;
  rustscape_fit_outcome outcome = {.size = sizeof outcome};
  rustscape_estimate estimate = {.size = sizeof estimate};
  rustscape_matrix matrix = {.size = sizeof matrix};
  double column[2];
  size_t count = 0, index;
  must(rustscape_simulation_sensitivities(run, &output, 1, parameters, 2, moments, 2, &found));
  fprintf(record, "section sensitivities\n");
  must(rustscape_sensitivities_values(found, &matrix));
  write_column("T", matrix.values, matrix.rows * matrix.columns);
  for (index = 0; index < 2; ++index) {
    must(rustscape_sensitivities_of(found, "T", parameters[index], column, 2, &count));
    write_column(parameters[index], column, count);
  }
  must(rustscape_sensitivities_release(found));

  measurement.simulation = run;
  must(rustscape_unknowns_init(&unknowns, sizeof unknowns));
  unknowns.names = parameters;
  unknowns.lower = &lower;
  unknowns.upper = &upper;
  unknowns.count = 1;
  must(rustscape_fit_run(&measurement, 1, &unknowns, NULL, &fit));
  must(rustscape_fit_parameter(fit, 0, &estimate));
  must(rustscape_fit_get(fit, &outcome));
  fprintf(record, "section fit\n");
  write_value("G", estimate.value);
  write_value("deviation", estimate.deviation);
  write_value("sum_of_squares", outcome.sum_of_squares);
  must(rustscape_fit_release(fit));
}

/* The error of the call before this. */
static rustscape_error_info last(rustscape_error **error) {
  rustscape_error_info info = {.size = sizeof info};
  must(rustscape_last_error(error));
  must(rustscape_error_get(*error, &info));
  return info;
}

/* Sections `function-error` and `model-error`. */
static void errors(const rustscape_compiled *compiled, const char *wrong) {
  static const char *const names[] = {"T"};
  int number = 42;
  rustscape_simulation *run = simulate(compiled, 300.0);
  rustscape_input_function function;
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_error *error = NULL;
  rustscape_error_info info;
  must(rustscape_input_function_init(&function, sizeof function));
  function.value = broken;
  function.user = &number;
  function.every = 10.0;
  must(rustscape_simulation_set_input_function(run, "draw", &function));
  fprintf(record, "section function-error\n");
  if (rustscape_simulation_run(run, NULL) != RUSTSCAPE_STATUS_OK) {
    info = last(&error);
    fprintf(record, "text code %s\n", info.code);
    write_value("time", info.time);
    fprintf(record, "text original %d\n",
            info.original == NULL ? 0 : *(const int *)info.original);
    must(rustscape_error_release(error));
  }
  write_results(run, names, 1);
  must(rustscape_simulation_release(run));

  must(rustscape_project_from_text("wrong.scape", wrong, &project));
  fprintf(record, "section model-error\n");
  if (rustscape_project_model(project, NULL, NULL, NULL, 0, &model) != RUSTSCAPE_STATUS_OK) {
    info = last(&error);
    fprintf(record, "text code %s\n", info.code);
    fprintf(record, "text file %s\n", info.file == NULL ? "-" : info.file);
    fprintf(record, "text line %" PRIu32 "\n", info.line);
    fprintf(record, "text column %" PRIu32 "\n", info.column);
    must(rustscape_error_release(error));
  }
  must(rustscape_project_release(project));
}

static rustscape_compiled *load(const char *file) {
  const char *changed = "C", *value = "8 kJ/K", *adjustable = "G";
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_compile_options options;
  must(rustscape_project_open(file, &project));
  must(rustscape_project_model(project, NULL, &changed, &value, 1, &model));
  must(rustscape_compile_options_init(&options, sizeof options));
  options.adjustable = &adjustable;
  options.adjustable_count = 1;
  must(rustscape_model_compile(model, &options, &compiled));
  must(rustscape_model_release(model));
  must(rustscape_project_release(project));
  return compiled;
}

int main(int count, char **arguments) {
  char path[4096], wrong[4096];
  rustscape_compiled *compiled;
  rustscape_simulation *run;
  FILE *file;
  size_t length;
  if (count != 3 || strlen(arguments[1]) > 4000) {
    fprintf(stderr, "name the directory of the models and the file to write\n");
    return 2;
  }
  snprintf(path, sizeof path, "%s/wrong.scape", arguments[1]);
  file = fopen(path, "rb");
  record = fopen(arguments[2], "wb");
  if (file == NULL || record == NULL) {
    fprintf(stderr, "cannot open `%s` or `%s`\n", path, arguments[2]);
    return 1;
  }
  length = fread(wrong, 1, sizeof wrong - 1, file);
  wrong[length] = '\0';
  fclose(file);
  snprintf(path, sizeof path, "%s/boiler.scape", arguments[1]);
  compiled = load(path);
  fprintf(record, "rustscape-scenario 1\n");
  runs(compiled);
  steps(compiled);
  run = simulate(compiled, 100.0);
  must(rustscape_simulation_set(run, "draw", 1.8, "kW"));
  rest_and_linear(run);
  sweep(run);
  slopes_and_fit(run);
  must(rustscape_simulation_release(run));
  errors(compiled, wrong);
  must(rustscape_compiled_release(compiled));
  fprintf(record, "end\n");
  return fclose(record) == 0 ? 0 : 1;
}
