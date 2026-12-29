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

/* Columns of recorded variables, with the times first. Releases the results. */
static void write_recorded(rustscape_results *results, const char *const *names, size_t count) {
  const double *values = NULL;
  size_t rows = 0, index;
  must(rustscape_results_times(results, &values, &rows));
  write_column("time", values, rows);
  for (index = 0; index < count; ++index) {
    must(rustscape_results_column(results, names[index], &values, &rows));
    write_column(names[index], values, rows);
  }
  must(rustscape_results_release(results));
}

static void write_results(const rustscape_simulation *run, const char *const *names,
                          size_t count) {
  rustscape_results *results = NULL;
  must(rustscape_simulation_results(run, &results));
  write_recorded(results, names, count);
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

/* Writes the number that an error carries, and gives its time. */
static double failure(rustscape_error *error, int with_code) {
  rustscape_error_info info = {.size = sizeof info};
  must(rustscape_error_get(error, &info));
  if (with_code) {
    fprintf(record, "text code %s\n", info.code);
  }
  fprintf(record, "text original %d\n", info.original == NULL ? 0 : *(const int *)info.original);
  must(rustscape_error_release(error));
  return info.time;
}

static void ended(int32_t progress, double time) {
  static const char *const names[] = {"reached", "cancelled", "paused", "finished"};
  fprintf(record, "text ended %s\n", names[progress]);
  write_value("time", time);
}

static void write_messages(rustscape_model_messages *messages) {
  static const char *const levels[] = {"output", "info", "warning", "error", "fatal"};
  size_t count = 0, index, length;
  must(rustscape_model_messages_count(messages, &count));
  for (index = 0; index < count; ++index) {
    rustscape_model_message own = {.size = sizeof own};
    must(rustscape_model_messages_get(messages, index, &own));
    write_value("message.time", own.time);
    length = strlen(own.text);
    while (length > 0 && own.text[length - 1] == '\n') {
      --length;
    }
    fprintf(record, "text message %s %.*s\n", levels[own.level], (int)length, own.text);
  }
  must(rustscape_model_messages_release(messages));
}

/* Sections `trim`, `state-space` and `descriptor`. */
static void matrices(const rustscape_simulation *run) {
  static const char *const inputs[] = {"draw", "room"}, *const outputs[] = {"T", "loss"};
  static const char *const names[] = {"a", "b", "c", "d"};
  static const double held = 330.0, lower = 0.0, upper = 2000.0;
  rustscape_trim_request request;
  rustscape_unknowns unknowns;
  rustscape_simulation *point = NULL;
  rustscape_linear *linear = NULL;
  rustscape_state_space *space = NULL;
  rustscape_descriptor *own = NULL;
  rustscape_matrix matrix = {.size = sizeof matrix};
  double value = 0.0, real[8], imaginary[8];
  size_t count = 0, index;
  must(rustscape_unknowns_init(&unknowns, sizeof unknowns));
  unknowns.names = inputs;
  unknowns.lower = &lower;
  unknowns.upper = &upper;
  unknowns.count = 1;
  must(rustscape_trim_request_init(&request, sizeof request));
  request.fixed_names = outputs;
  request.fixed_values = &held;
  request.fixed_count = 1;
  request.free = &unknowns;
  must(rustscape_simulation_trim(run, &request, &point, NULL));
  fprintf(record, "section trim\n");
  must(rustscape_simulation_value(point, "draw", NULL, &value));
  write_value("draw", value);
  must(rustscape_simulation_value(point, "loss", NULL, &value));
  write_value("loss", value);

  must(rustscape_simulation_linearise(point, inputs, 2, outputs, 2, &linear));
  must(rustscape_linear_state_space(linear, &space));
  fprintf(record, "section state-space\n");
  for (index = 0; index < 4; ++index) {
    must(rustscape_state_space_matrix(space, (int32_t)index, &matrix));
    write_column(names[index], matrix.values, matrix.rows * matrix.columns);
  }
  must(rustscape_linear_zeros(linear, "loss", "room", real, imaginary, 8, &count));
  for (index = 0; index < count; ++index) {
    write_value("zero.real", real[index]);
    write_value("zero.imaginary", imaginary[index]);
  }
  must(rustscape_linear_descriptor(linear, &own));
  fprintf(record, "section descriptor\n");
  must(rustscape_descriptor_matrix(own, RUSTSCAPE_STATE_MATRIX_E, &matrix));
  write_column("e", matrix.values, matrix.rows * matrix.columns);
  for (index = 0; index < 4; ++index) {
    must(rustscape_descriptor_matrix(own, (int32_t)index, &matrix));
    write_column(names[index], matrix.values, matrix.rows * matrix.columns);
  }
  must(rustscape_descriptor_release(own));
  must(rustscape_state_space_release(space));
  must(rustscape_linear_release(linear));
  must(rustscape_simulation_release(point));
}

/* Section `random`. */
static void random_samples(const rustscape_simulation *run) {
  static const char *const names[] = {"G", "draw"}, *const output = "T";
  static const rustscape_distribution shapes[] = {
      {RUSTSCAPE_DISTRIBUTION_KIND_NORMAL, 5.0, 1.0, 4.0, 6.0},
      {RUSTSCAPE_DISTRIBUTION_KIND_UNIFORM, 0.0, 0.0, 1000.0, 1500.0}};
  rustscape_design *design = NULL;
  rustscape_samples *samples = NULL;
  rustscape_sweep_options options;
  double columns[3][6];
  size_t index;
  must(rustscape_design_random(7, 6, names, shapes, 2, &design));
  must(rustscape_sweep_options_init(&options, sizeof options));
  options.threads = 2;
  must(rustscape_simulation_sweep(run, design, &output, 1, &options, &samples));
  for (index = 0; index < 6; ++index) {
    rustscape_sample sample = {.size = sizeof sample};
    must(rustscape_samples_get(samples, index, &sample));
    columns[0][index] = sample.values[0];
    columns[1][index] = sample.values[1];
    columns[2][index] = sample.outputs == NULL ? NAN : sample.outputs[0];
  }
  fprintf(record, "section random\n");
  write_column("G", columns[0], 6);
  write_column("draw", columns[1], 6);
  write_column("T", columns[2], 6);
  must(rustscape_samples_release(samples));
  must(rustscape_design_release(design));
}

static int32_t resting(void *user, rustscape_simulation *run, double *outputs, size_t count) {
  rustscape_simulation *rest = NULL;
  double conductance = 0.0;
  (void)count;
  must(rustscape_simulation_value(run, "G", NULL, &conductance));
  if (conductance == 8.0) {
    must(rustscape_callback_error("no such wall", user, NULL));
    return 1;
  }
  must(rustscape_simulation_operating_point(run, &rest, NULL));
  must(rustscape_simulation_value(rest, "T", NULL, &outputs[0]));
  must(rustscape_simulation_value(rest, "loss", NULL, &outputs[1]));
  must(rustscape_simulation_release(rest));
  return 0;
}

/* Section `study`. */
static void study(const rustscape_simulation *run) {
  static const char *const names[] = {"G", "draw"};
  static const double rows[] = {5.0, 1800.0, 8.0, 1700.0, 10.0, 1600.0};
  int number = 42;
  rustscape_design *design = NULL;
  rustscape_samples *samples = NULL;
  rustscape_error *error = NULL;
  double temperatures[3], losses[3];
  size_t index, done = 0, failed = 0;
  must(rustscape_design_list(names, 2, rows, 3, &design));
  must(rustscape_simulation_sweep_with(run, design, resting, &number, 2, NULL, &samples));
  for (index = 0; index < 3; ++index) {
    rustscape_sample sample = {.size = sizeof sample};
    must(rustscape_samples_get(samples, index, &sample));
    if (sample.outcome == RUSTSCAPE_SAMPLE_OUTCOME_DONE) {
      temperatures[done] = sample.outputs[0];
      losses[done++] = sample.outputs[1];
    } else {
      failed = index;
    }
  }
  fprintf(record, "section study\n");
  write_column("T", temperatures, done);
  write_column("loss", losses, done);
  must(rustscape_samples_error(samples, failed, &error));
  failure(error, 0);
  must(rustscape_samples_release(samples));
  must(rustscape_design_release(design));
}

static rustscape_compiled *compile(const rustscape_project *project) {
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  must(rustscape_project_model(project, NULL, NULL, NULL, 0, &model));
  must(rustscape_model_compile(model, NULL, &compiled));
  must(rustscape_model_release(model));
  return compiled;
}

static int32_t push(void *user, const double *arguments, size_t count, double *result) {
  (void)count;
  if (arguments[0] > 3.0) {
    must(rustscape_callback_error("no wind", user, NULL));
    return 1;
  }
  *result = 3.0 * arguments[1] - arguments[0];
  return 0;
}

/* The path of a model. It is overwritten by the next call. */
static const char *in(const char *directory, const char *file) {
  static char path[4096];
  snprintf(path, sizeof path, "%s/%s", directory, file);
  return path;
}

/* Section `equation-function`. */
static void sail(const char *directory) {
  static const char *const units[] = {"s", "m/s"}, *const names[] = {"v"};
  int number = 42;
  rustscape_project *project = NULL;
  rustscape_compiled *compiled;
  rustscape_simulation *run = NULL;
  rustscape_error *error = NULL;
  rustscape_options options;
  double value = 0.0;
  must(rustscape_project_open(in(directory, "sail.scape"), &project));
  must(rustscape_project_add_function(project, "push", units, 2, "m/s"));
  compiled = compile(project);
  must(rustscape_options_init(&options, sizeof options));
  options.stop = 4.0;
  options.rtol = 1e-7;
  options.atol = 1e-10;
  must(rustscape_compiled_simulate(compiled, &options, &run));
  must(rustscape_simulation_set_function(run, "push", push, &number, NULL));
  must(rustscape_simulation_advance_to(run, 2.0, NULL));
  must(rustscape_simulation_value(run, "v", NULL, &value));
  fprintf(record, "section equation-function\n");
  write_value("v", value);
  if (rustscape_simulation_run(run, NULL) != RUSTSCAPE_STATUS_OK) {
    must(rustscape_last_error(&error));
    write_value("time", failure(error, 1));
  }
  write_results(run, names, 1);
  must(rustscape_simulation_release(run));
  must(rustscape_compiled_release(compiled));
  must(rustscape_project_release(project));
}

/* Sections `noise` and `stimulated`. */
static void small_signals(const rustscape_simulation *run, const char *output) {
  static const double frequencies[] = {1.0, 100.0, 10000.0}, tones[] = {0.0, 100.0};
  rustscape_simulation *point = NULL;
  rustscape_noise *noise = NULL;
  const double *values = NULL;
  double rms = 0.0, powers[8], real[2], imaginary[2];
  size_t count = 0, index;
  must(rustscape_simulation_operating_point_for(run, RUSTSCAPE_ANALYSIS_NOISE, &point, NULL));
  must(rustscape_simulation_noise(point, output, NULL, frequencies, 3, &noise));
  must(rustscape_noise_density(noise, &values, &count));
  fprintf(record, "section noise\n");
  write_column("density", values, count);
  must(rustscape_noise_source_count(noise, &count));
  for (index = 0; index < count; ++index) {
    rustscape_noise_source source = {.size = sizeof source};
    must(rustscape_noise_get_source(noise, index, &source));
    write_column(source.label, source.values, source.value_count);
  }
  must(rustscape_noise_release(noise));
  must(rustscape_simulation_noise_total(point, output, 1.0, 1000.0, &rms, &noise));
  must(rustscape_noise_source_count(noise, &count));
  for (index = 0; index < count && index < 8; ++index) {
    rustscape_noise_source source = {.size = sizeof source};
    must(rustscape_noise_get_source(noise, index, &source));
    powers[index] = source.values[0];
  }
  write_value("rms", rms);
  write_column("powers", powers, index);
  must(rustscape_noise_release(noise));
  must(rustscape_simulation_release(point));

  must(rustscape_simulation_operating_point_for(run, RUSTSCAPE_ANALYSIS_FREQUENCY, &point, NULL));
  must(rustscape_simulation_stimulated(point, output, "ac", tones, 2, real, imaginary, NULL,
                                       NULL));
  fprintf(record, "section stimulated\n");
  write_column("real", real, 2);
  write_column("imaginary", imaginary, 2);
  must(rustscape_simulation_release(point));
}

/* Section `verilog-a`, and those after it with the same model. */
static void bench(const char *directory) {
  static const char *const names[] = {"stage.b.v"};
  rustscape_project *project = NULL;
  rustscape_compiled *compiled;
  rustscape_simulation *run = NULL;
  rustscape_model_messages *messages = NULL;
  rustscape_options options;
  double time = 0.0;
  int32_t progress = 0;
  int count;
  must(rustscape_project_open(in(directory, "bench.scape"), &project));
  must(rustscape_project_add_verilog(project, in(directory, "filter.va")));
  compiled = compile(project);
  must(rustscape_options_init(&options, sizeof options));
  options.stop = 0.01;
  options.record = names;
  options.record_count = 1;
  must(rustscape_compiled_simulate(compiled, &options, &run));
  fprintf(record, "section verilog-a\n");
  for (count = 0; count < 2; ++count) {
    must(rustscape_simulation_run(run, &progress));
    must(rustscape_simulation_time(run, &time));
    ended(progress, time);
  }
  must(rustscape_simulation_finish(run));
  must(rustscape_simulation_take_messages(run, &messages));
  write_messages(messages);
  write_results(run, names, 1);
  must(rustscape_simulation_release(run));
  must(rustscape_compiled_simulate(compiled, &options, &run));
  small_signals(run, names[0]);
  must(rustscape_simulation_release(run));
  must(rustscape_compiled_release(compiled));
  must(rustscape_project_release(project));
}

/* Section `digital`. */
static void counter(const char *directory) {
  static const char *const names[] = {"counter.*"};
  static const char *const parameter = "LAST", *const last = "6";
  rustscape_project *project = NULL;
  rustscape_digital_model *model = NULL;
  rustscape_digital *run = NULL;
  rustscape_digital_options options;
  rustscape_model_messages *messages = NULL;
  rustscape_trace *trace = NULL;
  const double *times = NULL, *values = NULL;
  const char *text = NULL;
  char bits[9];
  double time = 0.0;
  int32_t progress = 0;
  size_t rows = 0;
  int count;
  must(rustscape_project_open(in(directory, "counter.v"), &project));
  must(rustscape_project_digital(project, NULL, &parameter, &last, 1, &model));
  must(rustscape_digital_options_init(&options, sizeof options));
  options.stop = 60e-9;
  options.record = names;
  options.record_count = 1;
  must(rustscape_digital_model_simulate(model, &options, &run));
  must(rustscape_digital_set(run, "counter.enable", 1.0));
  fprintf(record, "section digital\n");
  for (count = 0; count < 2; ++count) {
    must(rustscape_digital_run(run, &progress));
    must(rustscape_digital_time(run, &time));
    ended(progress, time);
  }
  must(rustscape_digital_take_messages(run, &messages));
  write_messages(messages);
  must(rustscape_digital_trace(run, "counter.count", &trace));
  must(rustscape_trace_times(trace, &times, &rows));
  must(rustscape_trace_values(trace, &values, &rows));
  must(rustscape_trace_bits(trace, rows - 1, &text));
  write_column("time", times, rows);
  write_column("count", values, rows);
  fprintf(record, "text count %s\n", text);
  must(rustscape_digital_set(run, "counter.enable", 0.0));
  must(rustscape_digital_set_bits(run, "counter.bus", "01xz"));
  must(rustscape_digital_advance_by(run, 0.0, NULL));
  must(rustscape_digital_bits(run, "counter.bus", bits, sizeof bits, NULL));
  fprintf(record, "text bus %s\n", bits);
  must(rustscape_digital_bits(run, "counter.level", bits, sizeof bits, NULL));
  fprintf(record, "text level %s\n", bits);
  must(rustscape_trace_release(trace));
  must(rustscape_digital_release(run));
  must(rustscape_digital_model_release(model));
  must(rustscape_project_release(project));
}

static void connect(rustscape_links *links, const char *from_kind, const char *from,
                    const char *to_kind, const char *to, double low, double high) {
  rustscape_end first = {.size = sizeof first, .low = low, .high = high};
  rustscape_end second = {.size = sizeof second, .low = low, .high = high};
  first.kind = from_kind;
  first.name = from;
  second.kind = to_kind;
  second.name = to;
  must(rustscape_links_add(links, &first, &second));
}

/* Advances with at most one edge and writes how other pins change. */
static void exchange(rustscape_mixed *run, const rustscape_edge *given, uint64_t until) {
  rustscape_edges *edges = NULL;
  size_t count = 0, index;
  must(rustscape_mixed_exchange(run, given, given == NULL ? 0 : 1, until, &edges));
  must(rustscape_edges_count(edges, &count));
  for (index = 0; index < count; ++index) {
    rustscape_edge own;
    must(rustscape_edges_get(edges, index, &own));
    fprintf(record, "text edge %lu %" PRIu64 " %d\n", (unsigned long)own.pin, own.time,
            (int)own.level);
  }
  must(rustscape_edges_release(edges));
}

static void write_converters(const rustscape_mixed_model *model) {
  rustscape_converters *converters = NULL;
  rustscape_names *pins = NULL;
  const char *name = NULL;
  size_t count = 0, index;
  must(rustscape_mixed_model_converters(model, &converters));
  must(rustscape_converters_count(converters, &count));
  for (index = 0; index < count; ++index) {
    rustscape_converter own = {.size = sizeof own};
    must(rustscape_converters_get(converters, index, &own));
    fprintf(record, "text converter %s %s %s\n", own.path, own.module, own.above);
  }
  must(rustscape_converters_release(converters));
  must(rustscape_mixed_model_pins(model, &pins));
  must(rustscape_names_count(pins, &count));
  fprintf(record, "text pins");
  for (index = 0; index < count; ++index) {
    must(rustscape_names_get(pins, index, &name));
    fprintf(record, " %s", name);
  }
  fprintf(record, "\n");
  must(rustscape_names_release(pins));
}

static rustscape_mixed *start_charge(const char *directory) {
  static const char *const names[] = {"out.V"}, *const all[] = {"charge.*"};
  static const char *const parameter = "r1.r", *const ohms = "1900";
  rustscape_project *project = NULL;
  rustscape_links *links = NULL;
  rustscape_mixed_model *model = NULL;
  rustscape_mixed *run = NULL;
  rustscape_options options;
  must(rustscape_links_new(&links));
  connect(links, "pin", "go", "net", "charge.go", 0.0, 0.0);
  connect(links, "threshold", "out.V", "pin", "half", 2.5, 2.5);
  must(rustscape_project_open(in(directory, "charge.vams"), &project));
  must(rustscape_project_mixed(project, NULL, &parameter, &ohms, 1, NULL, links, NULL, &model));
  fprintf(record, "section mixed\n");
  write_converters(model);
  must(rustscape_options_init(&options, sizeof options));
  options.stop = 8e-3;
  options.rtol = 1e-8;
  options.atol = 1e-10;
  options.record = names;
  options.record_count = 1;
  must(rustscape_mixed_model_simulate(model, &options, &run));
  must(rustscape_mixed_record_digital(run, all, 1, NULL, 0));
  must(rustscape_mixed_model_release(model));
  must(rustscape_project_release(project));
  must(rustscape_links_release(links));
  return run;
}

/* Section `mixed`. */
static void charge(const char *directory) {
  static const rustscape_edge rise = {1000000000u, 0, 1}, fall = {2500000000u, 0, 0};
  static const char *const names[] = {"out.V"};
  rustscape_mixed *run = start_charge(directory);
  rustscape_mixed_snapshot *snapshot = NULL;
  rustscape_model_messages *messages = NULL;
  rustscape_results *results = NULL;
  rustscape_trace *trace = NULL;
  const double *times = NULL;
  const char *text = NULL;
  double value = 0.0;
  int32_t progress = 0, level = 9;
  size_t rows = 0, index;
  exchange(run, &rise, 2000000000u);
  must(rustscape_mixed_take_messages(run, &messages));
  write_messages(messages);
  must(rustscape_mixed_take_snapshot(run, &snapshot));
  exchange(run, NULL, 6000000000u);
  must(rustscape_mixed_value(run, "out.V", NULL, &value));
  write_value("out.V", value);
  must(rustscape_mixed_digital_value(run, "charge.changes", &value));
  write_value("changes", value);
  must(rustscape_mixed_restore(run, snapshot));
  exchange(run, &fall, 5000000000u);
  must(rustscape_mixed_run(run, &progress));
  must(rustscape_mixed_time(run, &value));
  ended(progress, value);
  must(rustscape_mixed_take_messages(run, &messages));
  write_messages(messages);
  must(rustscape_mixed_results(run, &results));
  write_recorded(results, names, 1);
  must(rustscape_mixed_trace(run, "charge.go", &trace));
  must(rustscape_trace_times(trace, &times, &rows));
  write_column("go.time", times, rows);
  fprintf(record, "text go");
  for (index = 0; index < rows; ++index) {
    must(rustscape_trace_bits(trace, index, &text));
    fprintf(record, " %s", text);
  }
  must(rustscape_mixed_level(run, 1, &level));
  fprintf(record, "\ntext level %d\n", (int)level);
  must(rustscape_trace_release(trace));
  must(rustscape_mixed_snapshot_release(snapshot));
  must(rustscape_mixed_release(run));
}

static rustscape_mixed_model *couple(const char *directory) {
  rustscape_project *project = NULL;
  rustscape_digital_model *digital = NULL;
  rustscape_model *model = NULL;
  rustscape_links *links = NULL;
  rustscape_mixed_model *mixed = NULL;
  must(rustscape_project_open(in(directory, "relay.v"), &project));
  must(rustscape_project_digital(project, NULL, NULL, NULL, 0, &digital));
  must(rustscape_project_release(project));
  must(rustscape_project_open(in(directory, "lag.scape"), &project));
  must(rustscape_project_model(project, NULL, NULL, NULL, 0, &model));
  must(rustscape_links_new(&links));
  connect(links, "net", "relay.on", "levels", "u", 0.0, 1.0);
  connect(links, "threshold", "v", "net", "relay.high", 0.4, 0.6);
  connect(links, "net", "relay.on", "pin", "on", 0.0, 0.0);
  must(rustscape_model_couple(model, digital, links, NULL, &mixed));
  must(rustscape_links_release(links));
  must(rustscape_model_release(model));
  must(rustscape_digital_model_release(digital));
  must(rustscape_project_release(project));
  return mixed;
}

/* Section `coupled`. */
static void relay(const char *directory) {
  rustscape_mixed_model *model = couple(directory);
  rustscape_mixed *run = NULL;
  rustscape_options options;
  double value = 0.0;
  char bits[2];
  must(rustscape_options_init(&options, sizeof options));
  options.stop = 3e-3;
  options.rtol = 1e-8;
  options.atol = 1e-10;
  must(rustscape_mixed_model_simulate(model, &options, &run));
  fprintf(record, "section coupled\n");
  exchange(run, NULL, 2000000000u);
  must(rustscape_mixed_value(run, "v", NULL, &value));
  write_value("v", value);
  must(rustscape_mixed_digital_value(run, "relay.switched", &value));
  write_value("switched", value);
  must(rustscape_mixed_set_digital_bits(run, "relay.on", "0"));
  must(rustscape_mixed_advance_by(run, 1e-4, NULL));
  must(rustscape_mixed_value(run, "v", NULL, &value));
  write_value("v.later", value);
  must(rustscape_mixed_digital_bits(run, "relay.on", bits, sizeof bits, NULL));
  fprintf(record, "text on %s\n", bits);
  must(rustscape_mixed_release(run));
  must(rustscape_mixed_model_release(model));
}

/* Writes the columns of a table as those of an analysis. Releases it. */
static void write_table(const char *analysis, rustscape_table *table) {
  char title[64];
  const char *name = NULL, *unit = NULL;
  const double *values = NULL;
  size_t columns = 0, rows = 0, index;
  must(rustscape_table_size(table, &columns, NULL));
  for (index = 0; index < columns; ++index) {
    must(rustscape_table_head(table, index, &name, &unit));
    must(rustscape_table_column(table, name, &values, &rows));
    snprintf(title, sizeof title, "%s.%s", analysis, name);
    write_column(title, values, rows);
  }
  must(rustscape_table_release(table));
}

/* Section `netlist`. */
static void filter(const char *directory) {
  static const char *const names[] = {"out.v"};
  static const char *const parameter = "c", *const capacitance = "2u";
  rustscape_netlist *netlist = NULL;
  rustscape_names *analyses = NULL;
  rustscape_netlist_options reading;
  rustscape_options options;
  size_t count = 0, index;
  must(rustscape_netlist_options_init(&reading, sizeof reading));
  reading.dialect = "ltspice";
  reading.parameter_names = &parameter;
  reading.parameter_values = &capacitance;
  reading.parameter_count = 1;
  must(rustscape_netlist_open(in(directory, "filter.cir"), &reading, &netlist));
  must(rustscape_options_init(&options, sizeof options));
  options.record = names;
  options.record_count = 1;
  must(rustscape_netlist_analyses(netlist, &analyses));
  must(rustscape_names_count(analyses, &count));
  fprintf(record, "section netlist\n");
  for (index = 0; index < count; ++index) {
    const char *name = NULL;
    must(rustscape_names_get(analyses, index, &name));
    fprintf(record, "text analysis %s\n", name);
    if (strcmp(name, "tran") == 0) {
      rustscape_simulation *run = NULL;
      rustscape_results *results = NULL;
      const double *values = NULL;
      size_t rows = 0;
      must(rustscape_netlist_simulate(netlist, index, &options, &run));
      must(rustscape_simulation_run(run, NULL));
      must(rustscape_simulation_results(run, &results));
      must(rustscape_results_times(results, &values, &rows));
      write_column("tran.time", values, rows);
      must(rustscape_results_column(results, "out.v", &values, &rows));
      write_column("tran.out.v", values, rows);
      must(rustscape_results_release(results));
      must(rustscape_simulation_release(run));
    } else {
      rustscape_table *table = NULL;
      must(rustscape_netlist_run(netlist, index, &options, &table));
      write_table(name, table);
    }
  }
  must(rustscape_names_release(analyses));
  must(rustscape_netlist_release(netlist));
}

/* Sections `robot` and `simulator-value`. */
static void parts(const char *directory) {
  static const char *const names[] = {"robot.hinge.q"};
  rustscape_project *project = NULL;
  rustscape_compiled *compiled;
  rustscape_simulation *run = NULL;
  rustscape_options options;
  double value = 0.0;
  must(rustscape_project_open(in(directory, "swing.scape"), &project));
  must(rustscape_project_add_robot(project, in(directory, "arm.urdf")));
  compiled = compile(project);
  must(rustscape_options_init(&options, sizeof options));
  options.stop = 2.0;
  options.record = names;
  options.record_count = 1;
  must(rustscape_compiled_simulate(compiled, &options, &run));
  must(rustscape_simulation_run(run, NULL));
  fprintf(record, "section robot\n");
  write_results(run, names, 1);
  must(rustscape_simulation_release(run));
  must(rustscape_compiled_release(compiled));
  must(rustscape_project_release(project));

  must(rustscape_project_open(in(directory, "probe.scape"), &project));
  must(rustscape_project_add_verilog(project, in(directory, "leak.va")));
  must(rustscape_project_set_simulator_value(project, "gmin", 0.001));
  compiled = compile(project);
  must(rustscape_compiled_simulate(compiled, NULL, &run));
  must(rustscape_simulation_start(run));
  must(rustscape_simulation_value(run, "source.i", NULL, &value));
  fprintf(record, "section simulator-value\n");
  write_value("source.i", value);
  must(rustscape_simulation_release(run));
  must(rustscape_compiled_release(compiled));
  must(rustscape_project_release(project));
}

/* Section `phasor`. */
static void feeder(const char *directory) {
  static const char *const names[] = {"i.re", "T", "P"};
  static const double times[] = {0.0, 0.001, 0.25, 0.5};
  const char *rotating = "theta";
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  rustscape_results *results = NULL;
  rustscape_compile_options compiling;
  rustscape_options options;
  double waves[4], frequency = 0.0, *values;
  size_t count = 0;
  must(rustscape_project_open(in(directory, "feeder.scape"), &project));
  must(rustscape_project_model(project, NULL, NULL, NULL, 0, &model));
  must(rustscape_compile_options_init(&compiling, sizeof compiling));
  must(rustscape_hertz("50 Hz", &compiling.phasor));
  compiling.rotating = &rotating;
  compiling.rotating_count = 1;
  must(rustscape_model_compile(model, &compiling, &compiled));
  must(rustscape_options_init(&options, sizeof options));
  options.stop = 0.5;
  must(rustscape_compiled_simulate(compiled, &options, &run));
  must(rustscape_simulation_run(run, NULL));
  fprintf(record, "section phasor\n");
  write_results(run, names, 3);
  must(rustscape_simulation_results(run, &results));
  must(rustscape_results_count(results, &count));
  values = malloc(count * sizeof *values);
  if (values == NULL) {
    fprintf(stderr, "no memory\n");
    exit(1);
  }
  must(rustscape_results_amplitude(results, "i", "mA", values, count, &count));
  write_column("amplitude", values, count);
  must(rustscape_results_phase(results, "i", values, count, &count));
  write_column("phase", values, count);
  free(values);
  must(rustscape_results_waveform(results, "i", "mA", times, 4, waves));
  write_column("waveform", waves, 4);
  must(rustscape_results_phasor_frequency(results, &frequency));
  write_value("frequency", frequency);
  must(rustscape_results_release(results));
  must(rustscape_simulation_release(run));
  must(rustscape_compiled_release(compiled));
  must(rustscape_model_release(model));
  must(rustscape_project_release(project));
}

/* Section `mechanism`. */
static void reach(const char *directory) {
  static const char *const names[] = {"arm.shoulder.q", "arm.elbow.effort", "arm.bearing.fz"};
  static const char *const wanted[] = {"arm.**"};
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  rustscape_options options;
  double value = 0.0;
  must(rustscape_project_open(in(directory, "reach"), &project));
  must(rustscape_project_model(project, "reach", NULL, NULL, 0, &model));
  must(rustscape_model_compile(model, NULL, &compiled));
  must(rustscape_options_init(&options, sizeof options));
  options.stop = 1.0;
  options.record = wanted;
  options.record_count = 1;
  must(rustscape_compiled_simulate(compiled, &options, &run));
  must(rustscape_simulation_run(run, NULL));
  fprintf(record, "section mechanism\n");
  write_results(run, names, 3);
  must(rustscape_simulation_value(run, "arm.tip.x", "mm", &value));
  write_value("arm.tip.x", value);
  must(rustscape_simulation_release(run));
  must(rustscape_compiled_release(compiled));
  must(rustscape_model_release(model));
  must(rustscape_project_release(project));
}

/* When faults began and ended. Releases the list. */
static void write_changes(rustscape_fault_changes *changes) {
  rustscape_fault_change change;
  size_t count = 0, index;
  must(rustscape_fault_changes_count(changes, &count));
  for (index = 0; index < count; ++index) {
    change.size = sizeof change;
    must(rustscape_fault_changes_get(changes, index, &change));
    fprintf(record, "text change %s %d\n", change.fault, (int)change.began);
    write_value("change.time", change.time);
  }
  must(rustscape_fault_changes_release(changes));
}

/* The faults that the parts of a model state. */
static void write_faults(const rustscape_model *model) {
  rustscape_faults *faults = NULL;
  rustscape_fault fault;
  const char *name = NULL, *value = NULL, *text = NULL;
  size_t count = 0, index, position;
  must(rustscape_model_faults(model, &faults));
  must(rustscape_faults_count(faults, &count));
  for (index = 0; index < count; ++index) {
    fault.size = sizeof fault;
    must(rustscape_faults_get(faults, index, &fault));
    fprintf(record, "text fault %s %d %s\n", fault.name, (int)fault.grows, fault.description);
    for (position = 0; position < fault.parameter_count; ++position) {
      must(rustscape_faults_parameter(faults, index, position, &name, &value, &text));
      fprintf(record, "text parameter %s %s\n", name, value);
    }
  }
  must(rustscape_faults_release(faults));
}

/* Section `faults`. */
static void faults(const rustscape_project *project, const rustscape_options *options) {
  static const char *const chosen[] = {
      "lamp.worn(factor = 5, from = coil.i > {2, 'A'}, growth = 1 ms)",
      "open(coil.p, from = call)"};
  static const char *const names[] = {"coil.i"};
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  rustscape_fault_changes *changes = NULL;
  must(rustscape_project_model_with_faults(project, "circuit", NULL, NULL, 0, chosen, 2, &model));
  fprintf(record, "section faults\n");
  write_faults(model);
  must(rustscape_model_compile(model, NULL, &compiled));
  must(rustscape_compiled_simulate(compiled, options, &run));
  must(rustscape_simulation_advance_to(run, 5e-3, NULL));
  must(rustscape_simulation_start_fault(run, "open(coil.p)"));
  must(rustscape_simulation_advance_to(run, 6e-3, NULL));
  must(rustscape_simulation_end_fault(run, "open(coil.p)"));
  must(rustscape_simulation_run(run, NULL));
  write_results(run, names, 1);
  must(rustscape_simulation_fault_changes(run, &changes));
  write_changes(changes);
  must(rustscape_simulation_release(run));
  must(rustscape_compiled_release(compiled));
  must(rustscape_model_release(model));
}

/* Section `fault-study`. */
static void fault_study(const rustscape_project *project, const rustscape_options *options) {
  static const char *const cases[] = {
      "lamp.worn", "lamp.dark(from = 3 ms) + touch(lamp.p, lamp.n, from = 5 ms, until = 6 ms)",
      "lamp.broken(from = 1 ms)"};
  static const char *const outputs[] = {"coil.i", "max(lamp.v)"};
  rustscape_fault_study study;
  rustscape_sweep_options sweeping;
  rustscape_fault_table *table = NULL;
  rustscape_fault_case own;
  rustscape_error *error = NULL;
  rustscape_error_info info;
  const char *text = NULL;
  size_t count = 0, index;
  must(rustscape_fault_study_init(&study, sizeof study));
  study.component = "circuit";
  study.cases = cases;
  study.case_count = 3;
  study.outputs = outputs;
  study.output_count = 2;
  must(rustscape_sweep_options_init(&sweeping, sizeof sweeping));
  sweeping.threads = 2;
  must(rustscape_project_fault_study(project, &study, NULL, options, &sweeping, &table));
  fprintf(record, "section fault-study\n");
  must(rustscape_fault_table_count(table, &count));
  for (index = 0; index < count; ++index) {
    own.size = sizeof own;
    must(rustscape_fault_table_get(table, index, &own));
    fprintf(record, "text case %s %s\n",
            own.outcome == RUSTSCAPE_SAMPLE_OUTCOME_DONE ? "done" : "failed", own.faults);
    write_column("values", own.values, own.value_count);
    must(rustscape_fault_table_error(table, index, &error));
    if (error != NULL) {
      info.size = sizeof info;
      must(rustscape_error_get(error, &info));
      fprintf(record, "text code %s\n", info.code);
      must(rustscape_error_release(error));
    }
  }
  must(rustscape_fault_table_csv(table, RUSTSCAPE_UNITS_DECLARED, &text));
  while (*text != '\0') {
    const size_t length = strcspn(text, "\n");
    fprintf(record, "text csv %.*s\n", (int)length, text);
    text += length + (text[length] == '\n' ? 1 : 0);
  }
  must(rustscape_fault_table_release(table));
}

/* Sections `faults` and `fault-study`. */
static void faulty(const char *directory) {
  static const char *const wanted[] = {"coil.i"};
  rustscape_project *project = NULL;
  rustscape_options options;
  must(rustscape_project_open(in(directory, "faults"), &project));
  must(rustscape_options_init(&options, sizeof options));
  options.stop = 8e-3;
  options.rtol = 1e-8;
  options.atol = 1e-10;
  options.record = wanted;
  options.record_count = 1;
  faults(project, &options);
  fault_study(project, &options);
  must(rustscape_project_release(project));
}

static void write_lines(const char *text) {
  while (*text != '\0') {
    const size_t length = strcspn(text, "\n");
    fprintf(record, "text line %.*s\n", (int)length, text);
    text += length + (text[length] == '\n' ? 1 : 0);
  }
}

/* Runs the motor with a text of the arm. */
static void drive(const char *directory, const char *text) {
  static const char *const names[] = {"arm.shoulder.w"};
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  rustscape_options options;
  must(rustscape_project_open(in(directory, "robot"), &project));
  must(rustscape_project_add_text(project, in(directory, "robot/arm.scape"), text));
  must(rustscape_project_model(project, "drive", NULL, NULL, 0, &model));
  must(rustscape_model_compile(model, NULL, &compiled));
  must(rustscape_options_init(&options, sizeof options));
  options.stop = 0.3;
  options.record = names;
  options.record_count = 1;
  must(rustscape_compiled_simulate(compiled, &options, &run));
  must(rustscape_simulation_run(run, NULL));
  write_results(run, names, 1);
  must(rustscape_simulation_release(run));
  must(rustscape_compiled_release(compiled));
  must(rustscape_model_release(model));
  must(rustscape_project_release(project));
}

/* The parts of an assembly and the features of the arm. */
static void write_parts(const rustscape_assembly *assembly,
                        const rustscape_assembly_options *options) {
  rustscape_assembly_parts *parts = NULL;
  rustscape_assembly_features *features = NULL;
  rustscape_assembly_part part;
  rustscape_assembly_feature feature;
  size_t count = 0, index;
  must(rustscape_assembly_list_parts(assembly, options, &parts));
  must(rustscape_assembly_parts_count(parts, &count));
  for (index = 0; index < count; ++index) {
    part.size = sizeof part;
    must(rustscape_assembly_parts_get(parts, index, &part));
    fprintf(record, "text part %s\n", part.name);
    write_value("volume", part.volume);
    write_value("mass", part.mass);
    write_column("centre", part.centre, 3);
    write_column("inertia", part.inertia, 9);
  }
  must(rustscape_assembly_parts_release(parts));
  must(rustscape_assembly_list_features(assembly, "arm", &features));
  must(rustscape_assembly_features_count(features, &count));
  for (index = 0; index < count; ++index) {
    feature.size = sizeof feature;
    must(rustscape_assembly_features_get(features, index, &feature));
    fprintf(record, "text feature %s\n", feature.kind);
    write_column("position", feature.position, 3);
  }
  must(rustscape_assembly_features_release(features));
}

static void write_joints(const rustscape_assembly *assembly) {
  rustscape_assembly_joints *joints = NULL;
  rustscape_assembly_joint joint;
  size_t count = 0, index;
  must(rustscape_assembly_list_joints(assembly, &joints, NULL));
  must(rustscape_assembly_joints_count(joints, &count));
  for (index = 0; index < count; ++index) {
    joint.size = sizeof joint;
    must(rustscape_assembly_joints_get(joints, index, &joint));
    fprintf(record, "text joint %s %s %d %s %s\n", joint.kind, joint.confidence,
            (int)joint.clear, joint.first, joint.second);
    write_column("position", joint.position, 3);
    write_column("axis", joint.axis, 3);
  }
  must(rustscape_assembly_joints_release(joints));
}

static void write_differences(const rustscape_assembly_text *text) {
  rustscape_assembly_change change;
  const char *body = NULL;
  size_t count = 0, index, position;
  must(rustscape_assembly_text_change_count(text, &count));
  for (index = 0; index < count; ++index) {
    change.size = sizeof change;
    must(rustscape_assembly_text_change(text, index, &change));
    fprintf(record, "text change %s", change.kind);
    for (position = 0; position < change.body_count; ++position) {
      must(rustscape_assembly_text_change_body(text, index, position, &body));
      fprintf(record, " %s", body);
    }
    fprintf(record, "\n");
  }
}

/* Section `assembly`. */
static void assembly(const char *directory) {
  static const char *const part = "weight#1", *const mass = "5 g";
  static const size_t joints[] = {0, 1, 2};
  static const char *const kinds[] = {"", "fixed", "fixed"};
  static const char *const names[] = {"shoulder", "", "far_seat"};
  rustscape_assembly *own = NULL, *newer = NULL;
  rustscape_assembly_options options;
  rustscape_assembly_text *written = NULL, *joined = NULL, *updated = NULL;
  const char *text = NULL;
  must(rustscape_assembly_open(in(directory, "robot/arm.step"), &own));
  must(rustscape_assembly_options_init(&options, sizeof options));
  options.name = "arm";
  options.density = 2700.0;
  options.parts = &part;
  options.masses = &mass;
  options.mass_count = 1;
  fprintf(record, "section assembly\n");
  write_parts(own, &options);
  write_joints(own);
  must(rustscape_assembly_write(own, &options, &written));
  must(rustscape_assembly_text_get(written, &text));
  must(rustscape_assembly_accept(own, text, joints, kinds, names, 3, "stand", &joined));
  must(rustscape_assembly_text_get(joined, &text));
  write_lines(text);
  drive(directory, text);

  must(rustscape_assembly_open(in(directory, "robot/arm_new.step"), &newer));
  must(rustscape_assembly_options_init(&options, sizeof options));
  options.file = "arm_new.step";
  must(rustscape_assembly_update(newer, text, &options, &updated));
  fprintf(record, "section assembly-update\n");
  write_differences(updated);
  must(rustscape_assembly_text_get(updated, &text));
  write_lines(text);
  drive(directory, text);
  must(rustscape_assembly_text_release(updated));
  must(rustscape_assembly_text_release(joined));
  must(rustscape_assembly_text_release(written));
  must(rustscape_assembly_release(newer));
  must(rustscape_assembly_release(own));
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

/* The newest picture of a run. */
static void write_picture(const rustscape_watch *watch) {
  rustscape_picture *picture = NULL;
  rustscape_moment moment = {.size = sizeof moment};
  const double *values = NULL;
  size_t count = 0;
  must(rustscape_watch_latest(watch, &picture));
  must(rustscape_picture_moment(picture, &moment));
  write_value("time", moment.time);
  must(rustscape_picture_values(picture, &values, &count));
  write_column("values", values, count);
  must(rustscape_picture_places(picture, &values, &count));
  write_column("places", values, count);
  must(rustscape_picture_release(picture));
}

/* Advances in the smallest parts. */
static void advance_in_parts(rustscape_simulation *run, double time) {
  int32_t done = 0;
  while (!done) {
    must(rustscape_simulation_advance_for(run, time, 0.0, &done, NULL));
  }
}

/* Section `watch`. */
static void watched(const char *directory) {
  static const char *const names[] = {"arm.shoulder.q"};
  static const char *const adjustable[] = {"winding.R"};
  static const char *const shown[] = {"arm.tip.x"};
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL, *again = NULL;
  rustscape_watch *watch = NULL;
  rustscape_names *bodies = NULL;
  rustscape_input_changes *changes = NULL, *read = NULL;
  rustscape_compile_options compiling;
  rustscape_options options;
  rustscape_watch_options watching;
  const char *text = NULL;
  size_t count = 0, index;
  must(rustscape_project_open(in(directory, "reach"), &project));
  must(rustscape_project_model(project, "reach", NULL, NULL, 0, &model));
  must(rustscape_compile_options_init(&compiling, sizeof compiling));
  compiling.adjustable = adjustable;
  compiling.adjustable_count = 1;
  must(rustscape_model_compile(model, &compiling, &compiled));
  must(rustscape_options_init(&options, sizeof options));
  options.stop = 1.0;
  options.record = names;
  options.record_count = 1;
  must(rustscape_compiled_simulate(compiled, &options, &run));
  must(rustscape_watch_options_init(&watching, sizeof watching));
  watching.variables = shown;
  watching.variable_count = 1;
  must(rustscape_simulation_watch(run, &watching, &watch));
  fprintf(record, "section watch\n");
  must(rustscape_watch_bodies(watch, &bodies));
  must(rustscape_names_count(bodies, &count));
  for (index = 0; index < count; ++index) {
    must(rustscape_names_get(bodies, index, &text));
    fprintf(record, "text body %s\n", text);
  }
  must(rustscape_names_release(bodies));
  advance_in_parts(run, 0.5);
  write_picture(watch);
  must(rustscape_watch_set(watch, "winding.R", 0.01, "kOhm"));
  advance_in_parts(run, 1.0);
  write_picture(watch);
  must(rustscape_simulation_changes(run, &changes));
  must(rustscape_input_changes_count(changes, &count));
  for (index = 0; index < count; ++index) {
    rustscape_input_change change = {.size = sizeof change};
    must(rustscape_input_changes_get(changes, index, &change));
    fprintf(record, "text change %s\n", change.name);
    write_value("change.time", change.time);
    write_value("change.value", change.value);
  }
  must(rustscape_input_changes_text(changes, &text));
  must(rustscape_input_changes_read(text, &read));
  must(rustscape_compiled_simulate(compiled, &options, &again));
  must(rustscape_simulation_repeat(again, read));
  must(rustscape_simulation_advance_to(again, 0.5, NULL));
  must(rustscape_simulation_advance_to(again, 1.0, NULL));
  write_results(again, names, 1);
  must(rustscape_input_changes_release(read));
  must(rustscape_input_changes_release(changes));
  must(rustscape_watch_release(watch));
  must(rustscape_simulation_release(again));
  must(rustscape_simulation_release(run));
  must(rustscape_compiled_release(compiled));
  must(rustscape_model_release(model));
  must(rustscape_project_release(project));
}

/* A number, or -1 if there is none. */
static double known(double value) {
  return isnan(value) ? -1.0 : value;
}

static const char *kept_word(int32_t kept) {
  return kept ? "kept" : "missed";
}

/* What was measured in each case: values and times in turn. */
static void write_readings(const double *values, const double *times, size_t count) {
  size_t index;
  fprintf(record, "column readings %lu\n", (unsigned long)(2 * count));
  for (index = 0; index < count; ++index) {
    line(known(values[index]));
    line(known(times[index]));
  }
}

static void write_parameter(const rustscape_optimum *optimum, size_t design, size_t index) {
  rustscape_design_parameter own;
  rustscape_design_neighbour other;
  size_t number;
  own.size = sizeof own;
  must(rustscape_optimum_parameter(optimum, design, index, &own));
  fprintf(record, "text parameter %s %s %s %s\n", own.name, own.unit[0] == '\0' ? "-" : own.unit,
          own.part == NULL ? "-" : own.part,
          own.range_end < 0 ? "lowest" : own.range_end > 0 ? "highest" : "-");
  write_value("value", own.value);
  write_column("slopes", own.slopes, own.slope_count);
  for (number = 0; number < own.neighbour_count; ++number) {
    other.size = sizeof other;
    must(rustscape_optimum_neighbour(optimum, design, index, number, &other));
    fprintf(record, "text neighbour %s %s\n", other.part == NULL ? "-" : other.part,
            kept_word(other.kept));
    write_value("value", other.value);
    write_column("goals", other.goals, other.goal_count);
  }
}

static void write_design(const rustscape_optimum *optimum, size_t design,
                         const rustscape_optimum_summary *summary) {
  rustscape_design_goal goal;
  rustscape_design_limit limit;
  int32_t kept = 0;
  size_t index;
  must(rustscape_optimum_is_kept(optimum, design, &kept));
  fprintf(record, "text design %s\n", kept_word(kept));
  for (index = 0; index < summary->parameter_count; ++index) {
    write_parameter(optimum, design, index);
  }
  for (index = 0; index < summary->goal_count; ++index) {
    goal.size = sizeof goal;
    must(rustscape_optimum_goal(optimum, design, index, &goal));
    if (goal.case_index < 0) {
      fprintf(record, "text goal mean\n");
    } else {
      fprintf(record, "text goal %ld\n", (long)goal.case_index);
    }
    write_value("value", known(goal.value));
    write_readings(goal.values, goal.times, goal.case_count);
  }
  for (index = 0; index < summary->limit_count; ++index) {
    limit.size = sizeof limit;
    must(rustscape_optimum_limit(optimum, design, index, &limit));
    fprintf(record, "text limit %s\ntext state %s %s %lu\n", limit.text, kept_word(limit.kept),
            limit.decides ? "decides" : "-", (unsigned long)limit.case_index);
    write_value("margin", known(limit.margin));
    write_value("price", known(limit.price));
    write_readings(limit.values, limit.times, limit.case_count);
  }
}

/* The code of a message, or `-`. */
static const char *code_of(const rustscape_messages *messages, size_t index) {
  rustscape_message own;
  own.size = sizeof own;
  must(rustscape_messages_get(messages, index, &own));
  return strcmp(own.code, "general") == 0 ? "-" : own.code;
}

/* Everything about the best design. Releases the answer. */
static void write_optimum(rustscape_optimum *optimum) {
  static const char *const endings[] = {"complete", "settled", "runs-used", "stopped"};
  static const char *const coverages[] = {"searched", "all", "each"};
  rustscape_optimum_summary summary;
  rustscape_failed_design failure;
  rustscape_messages *messages = NULL;
  size_t index, count = 0;
  summary.size = sizeof summary;
  must(rustscape_optimum_get(optimum, &summary));
  fprintf(record, "text found %s %s %lu %lu %lu %lu %lu\n", endings[summary.ending],
          coverages[summary.coverage], (unsigned long)summary.combinations,
          (unsigned long)summary.starts, (unsigned long)summary.reached,
          (unsigned long)summary.runs, (unsigned long)summary.failed);
  for (index = 0; index < summary.conflict_count; ++index) {
    fprintf(record, "text conflict %lu\n", (unsigned long)summary.conflict[index]);
  }
  for (index = 0; index < summary.design_count; ++index) {
    write_design(optimum, index, &summary);
  }
  for (index = 0; index < summary.failure_count; ++index) {
    failure.size = sizeof failure;
    must(rustscape_optimum_failure(optimum, index, &failure, &messages));
    fprintf(record, "text failure %lu %s\n", (unsigned long)failure.case_index,
            code_of(messages, 0));
    write_column("values", failure.values, failure.value_count);
    must(rustscape_messages_release(messages));
  }
  must(rustscape_optimum_notes(optimum, &messages));
  must(rustscape_messages_count(messages, &count));
  for (index = 0; index < count; ++index) {
    fprintf(record, "text note %s\n", code_of(messages, index));
  }
  must(rustscape_messages_release(messages));
  must(rustscape_optimum_release(optimum));
}

static rustscape_measure measured(const char *name, rustscape_measure_kind kind) {
  rustscape_measure own;
  must(rustscape_measure_init(&own, sizeof own, name, (int32_t)kind));
  return own;
}

/* The limits and cases of the sections `design` and `design-conflict`. */
static void add_limits(rustscape_design_problem *problem) {
  static const char *const names[] = {"load"};
  static const double light[] = {1.0}, heavy[] = {1.5};
  const rustscape_measure highest = measured("x", RUSTSCAPE_MEASURE_KIND_LARGEST);
  const rustscape_measure speed = measured("v", RUSTSCAPE_MEASURE_KIND_END);
  const rustscape_measure way = measured("v", RUSTSCAPE_MEASURE_KIND_INTEGRAL);
  must(rustscape_design_problem_limit(problem, &highest, -INFINITY, 1.05, -1.0, NULL));
  must(rustscape_design_problem_limit(problem, &speed, -INFINITY, 0.2, 0.001, "heavy"));
  must(rustscape_design_problem_limit(problem, &way, 0.9, 1.1, -1.0, NULL));
  must(rustscape_design_problem_case(problem, "light", names, light, 1));
  must(rustscape_design_problem_case(problem, "heavy", names, heavy, 1));
}

/* Section `design-curve`. */
static void curve(const rustscape_project *project, const rustscape_options *options) {
  static const double dampings[] = {10.0, 15.0, 25.0};
  static const char *const motors[] = {"broken", "small", "big"};
  static const double prices[] = {-1.0, 1.0, 2.0};
  static const char *const strengths[] = {NULL, "1", "2.5"};
  static const char *const price[] = {"price"}, *const strength[] = {"strength"};
  static const char *const names[] = {"lag"}, *const values[] = {"4 ms"};
  rustscape_measure cost = measured("cost", RUSTSCAPE_MEASURE_KIND_END);
  rustscape_measure soon = measured("x", RUSTSCAPE_MEASURE_KIND_REACHES);
  rustscape_measure highest = measured("x", RUSTSCAPE_MEASURE_KIND_LARGEST);
  rustscape_measure noise = measured("noise", RUSTSCAPE_MEASURE_KIND_END);
  rustscape_design_problem *problem = NULL;
  rustscape_optimise_options search;
  rustscape_optimum *optimum = NULL;
  size_t index;
  soon.level = 0.9;
  soon.way = RUSTSCAPE_WAY_RISING;
  must(rustscape_design_problem_new(&problem));
  must(rustscape_design_problem_whole(problem, "filters", 2, 3));
  must(rustscape_design_problem_list(problem, "damping", dampings, 3));
  for (index = 0; index < 3; ++index) {
    must(rustscape_design_problem_part(problem, "motor", motors[index], price, &prices[index], 1,
                                       strength, &strengths[index], index == 0 ? 0 : 1));
  }
  must(rustscape_design_problem_goal(problem, &cost, 0, RUSTSCAPE_OVER_WORST, NULL));
  must(rustscape_design_problem_goal(problem, &soon, 0, RUSTSCAPE_OVER_WORST, NULL));
  must(rustscape_design_problem_limit(problem, &highest, -INFINITY, 1.05, -1.0, NULL));
  must(rustscape_design_problem_limit(problem, &noise, -INFINITY, 1.5, -1.0, NULL));
  must(rustscape_optimise_options_init(&search, sizeof search));
  search.points = 4;
  search.threads = 2;
  must(rustscape_project_optimise(project, "lift", names, values, 1, problem, NULL, options,
                                  &search, &optimum));
  fprintf(record, "section design-curve\n");
  write_optimum(optimum);
  must(rustscape_design_problem_release(problem));
}

/* Sections `design`, `design-curve` and `design-conflict`. */
static void designs(const char *directory) {
  static const char *const adjustable[] = {"damping", "stiffness", "load"};
  static const double springs[] = {50.0, 100.0, 200.0};
  rustscape_measure soon = measured("x", RUSTSCAPE_MEASURE_KIND_REACHES);
  const rustscape_measure mean = measured("x", RUSTSCAPE_MEASURE_KIND_MEAN);
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  rustscape_design_problem *problem = NULL;
  rustscape_optimum *optimum = NULL;
  rustscape_compile_options compile;
  rustscape_options options;
  rustscape_optimise_options search;
  must(rustscape_project_open(in(directory, "lift.scape"), &project));
  must(rustscape_project_model(project, NULL, NULL, NULL, 0, &model));
  must(rustscape_compile_options_init(&compile, sizeof compile));
  compile.adjustable = adjustable;
  compile.adjustable_count = 3;
  must(rustscape_model_compile(model, &compile, &compiled));
  must(rustscape_options_init(&options, sizeof options));
  options.stop = 1.0;
  options.rtol = 1e-8;
  options.atol = 1e-10;
  must(rustscape_compiled_simulate(compiled, &options, &run));
  must(rustscape_optimise_options_init(&search, sizeof search));
  search.starts = 2;
  search.seed = 3;
  search.threads = 2;

  soon.level = 0.9;
  must(rustscape_design_problem_new(&problem));
  must(rustscape_design_problem_between(problem, "damping", 1.0, 40.0));
  must(rustscape_design_problem_guess(problem, "damping", 10.0));
  must(rustscape_design_problem_list(problem, "stiffness", springs, 3));
  must(rustscape_design_problem_goal(problem, &soon, 0, RUSTSCAPE_OVER_WORST, NULL));
  add_limits(problem);
  must(rustscape_simulation_optimise(run, problem, &search, &optimum));
  fprintf(record, "section design\n");
  write_optimum(optimum);
  must(rustscape_design_problem_release(problem));

  curve(project, &options);

  must(rustscape_design_problem_new(&problem));
  must(rustscape_design_problem_between(problem, "damping", 1.0, 3.0));
  must(rustscape_design_problem_goal(problem, &mean, 1, RUSTSCAPE_OVER_MEAN, NULL));
  add_limits(problem);
  must(rustscape_simulation_optimise(run, problem, &search, &optimum));
  fprintf(record, "section design-conflict\n");
  write_optimum(optimum);
  must(rustscape_design_problem_release(problem));
  must(rustscape_simulation_release(run));
  must(rustscape_compiled_release(compiled));
  must(rustscape_model_release(model));
  must(rustscape_project_release(project));
}

static const char *word(const char *text) { return text[0] == '\0' ? "-" : text; }

/* Writes an answer and releases it. */
static void write_answer(rustscape_explanation *explanation) {
  rustscape_answer own;
  rustscape_reason reason;
  const char *name;
  size_t index, k;
  own.size = sizeof own;
  must(rustscape_explanation_get(explanation, &own));
  fprintf(record, "text answer %s %s %d %d\n", own.question, word(own.determination),
          (int)own.doubtful, (int)own.solved);
  write_value("from", own.from);
  write_value("to", own.to);
  write_value("before", known(own.before));
  write_value("after", own.after);
  write_value("remainder", own.remainder);
  for (index = 0; index < own.reason_count; ++index) {
    reason.size = sizeof reason;
    must(rustscape_explanation_reason(explanation, index, &reason));
    fprintf(record, "text reason %lu %s %lu %lu %lu %s %s\n", (unsigned long)reason.level,
            reason.kind, (unsigned long)reason.count, (unsigned long)reason.line,
            (unsigned long)reason.column, word(reason.component), word(reason.name));
    write_value("value", known(reason.value));
    write_value("time", known(reason.time));
    for (k = 0; k < reason.variable_count; ++k) {
      must(rustscape_explanation_variable(explanation, index, k, &name));
      fprintf(record, "text variable %s\n", name);
    }
  }
  must(rustscape_explanation_release(explanation));
}

/* Section `why`. */
static void why(const rustscape_compiled *compiled) {
  rustscape_simulation *run = simulate(compiled, 200.0);
  rustscape_explanation *explanation = NULL;
  must(rustscape_simulation_set(run, "draw", 1500.0, NULL));
  must(rustscape_simulation_advance_to(run, 60.0, NULL));
  must(rustscape_simulation_set(run, "G", 7.0, NULL));
  must(rustscape_simulation_advance_to(run, 120.0, NULL));
  must(rustscape_simulation_set(run, "draw", 400.0, NULL));
  must(rustscape_simulation_run(run, NULL));
  fprintf(record, "section why\n");
  must(rustscape_simulation_explain_value(run, "T", 200.0, &explanation));
  write_answer(explanation);
  must(rustscape_simulation_explain_value(run, "loss", 100.0, &explanation));
  write_answer(explanation);
  must(rustscape_simulation_explain_change(run, "T", 50.0, 200.0, &explanation));
  write_answer(explanation);
  must(rustscape_simulation_explain_slow(run, 100.0, 200.0, &explanation));
  write_answer(explanation);
  must(rustscape_simulation_release(run));
}

/* Writes complex numbers as two columns. */
static void write_complex(const char *name, const double *real, const double *imaginary,
                          size_t count) {
  char column[64];
  snprintf(column, sizeof column, "%s.real", name);
  write_column(column, real, count);
  snprintf(column, sizeof column, "%s.imaginary", name);
  write_column(column, imaginary, count);
}

static void write_element(const rustscape_network *network, const char *name,
                          const char *parameter, size_t to, size_t from) {
  double real[16], imaginary[16];
  size_t count = 0;
  must(rustscape_network_element(network, parameter, to, from, real, imaginary, 16, &count));
  write_complex(name, real, imaginary, count);
}

/* Each line that is not empty. */
static void write_component_text(const char *text) {
  while (*text != '\0') {
    const size_t length = strcspn(text, "\n");
    if (length > 0) {
      fprintf(record, "text line %.*s\n", (int)length, text);
    }
    text += length + (text[length] == '\n');
  }
}

/* Writes the codes of messages and releases them. */
static void write_codes(rustscape_messages *messages) {
  size_t count = 0, index;
  must(rustscape_messages_count(messages, &count));
  for (index = 0; index < count; ++index) {
    rustscape_message own;
    own.size = sizeof own;
    must(rustscape_messages_get(messages, index, &own));
    fprintf(record, "text warning %s\n", word(own.code));
  }
  must(rustscape_messages_release(messages));
}

/* Writes the code of the error with which a call failed. */
static void write_failure(rustscape_status status) {
  rustscape_error *error = NULL;
  rustscape_error_info info;
  if (status == RUSTSCAPE_STATUS_OK) {
    return;
  }
  must(rustscape_last_error(&error));
  info.size = sizeof info;
  must(rustscape_error_get(error, &info));
  fprintf(record, "text error %s\n", info.code);
  must(rustscape_error_release(error));
}

/* Writes a component for runs over time and releases it. */
static void write_component(rustscape_time_model *model) {
  rustscape_time_model_info info;
  info.size = sizeof info;
  must(rustscape_time_model_get(model, &info));
  write_component_text(info.text);
  write_value("error", info.error);
  write_value("worst", info.worst);
  write_value("states", (double)info.states);
  write_column("delays", info.delays, info.delay_count);
  must(rustscape_time_model_release(model));
}

static rustscape_simulation *load_radio(const char *directory, const char *component) {
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  rustscape_options options;
  must(rustscape_project_open(in(directory, "radio"), &project));
  must(rustscape_project_model(project, component, NULL, NULL, 0, &model));
  must(rustscape_model_compile(model, NULL, &compiled));
  must(rustscape_options_init(&options, sizeof options));
  options.stop = 1.0;
  must(rustscape_compiled_simulate(compiled, &options, &run));
  must(rustscape_compiled_release(compiled));
  must(rustscape_model_release(model));
  must(rustscape_project_release(project));
  return run;
}

static void write_stability(const rustscape_network *network) {
  rustscape_stability_list *list = NULL;
  double columns[6][4];
  size_t count = 0, index;
  must(rustscape_network_list_stability(network, &list));
  must(rustscape_stability_list_count(list, &count));
  for (index = 0; index < count && index < 4; ++index) {
    rustscape_stability own;
    own.size = sizeof own;
    must(rustscape_stability_list_get(list, index, &own));
    columns[0][index] = own.k;
    columns[1][index] = own.delta;
    columns[2][index] = own.mu;
    columns[3][index] = own.mu_source;
    columns[4][index] = known(own.available_gain);
    columns[5][index] = own.stable_gain;
  }
  write_column("k", columns[0], count);
  write_column("delta", columns[1], count);
  write_column("mu", columns[2], count);
  write_column("mu_source", columns[3], count);
  write_column("available", columns[4], count);
  write_column("stable", columns[5], count);
  must(rustscape_stability_list_release(list));
}

static void write_noise(const rustscape_network *network) {
  rustscape_noise_list *list = NULL;
  double columns[6][4];
  size_t count = 0, index;
  must(rustscape_network_list_noise(network, 2, 1, &list));
  must(rustscape_noise_list_count(list, &count));
  for (index = 0; index < count && index < 4; ++index) {
    rustscape_noise_parameters own;
    own.size = sizeof own;
    must(rustscape_noise_list_get(list, index, &own));
    columns[0][index] = own.figure;
    columns[1][index] = own.minimum_figure;
    columns[2][index] = own.minimum;
    columns[3][index] = own.best_source_real;
    columns[4][index] = own.best_source_imaginary;
    columns[5][index] = own.resistance;
  }
  write_column("figure", columns[0], count);
  write_column("minimum_figure", columns[1], count);
  write_column("minimum", columns[2], count);
  write_complex("best", columns[3], columns[4], count);
  write_column("resistance", columns[5], count);
  must(rustscape_noise_list_release(list));
}

/* The network of the section `radio`. */
static rustscape_network *analyse(const char *directory, const rustscape_network *file) {
  static const double frequencies[] = {0.5e9, 1.25e9, 3e9, 5e9};
  rustscape_simulation *run = load_radio(directory, "front"), *rest = NULL;
  rustscape_network *network = NULL;
  rustscape_radio_options options;
  rustscape_radio_file part;
  rustscape_part_temperature cold;
  must(rustscape_simulation_operating_point(run, &rest, NULL));
  part.component = "filter";
  part.network = file;
  part.hold = 1;
  part.reserved = 0;
  part.temperature = 0.0;
  cold.component = "amplifier.entry";
  cold.temperature = 77.0;
  must(rustscape_radio_options_init(&options, sizeof options));
  options.files = &part;
  options.file_count = 1;
  options.noise = 1;
  options.group_delay = 1;
  options.temperature = 300.0;
  options.temperatures = &cold;
  options.temperature_count = 1;
  must(rustscape_simulation_s_parameters(rest, frequencies, 4, &options, &network));
  must(rustscape_simulation_release(rest));
  must(rustscape_simulation_release(run));
  return network;
}

/* Sections `radio` and `network-file`. */
static void radio(const char *directory) {
  static const double sixty = 60.0, ten = 10.0;
  static char text[4096];
  rustscape_network *file = NULL, *network, *other = NULL;
  rustscape_messages *messages = NULL;
  rustscape_touchstone_options writing;
  rustscape_time_options closeness;
  rustscape_time_model *model = NULL;
  double real[4], imaginary[4];
  const char *name;
  size_t count = 0, index, to, from;
  must(rustscape_network_open(in(directory, "radio/filter.s2p"), &file));
  network = analyse(directory, file);
  fprintf(record, "section radio\n");
  must(rustscape_network_port_count(network, &count));
  for (index = 0; index < count; ++index) {
    must(rustscape_network_port_name(network, index, &name));
    fprintf(record, "text port %s\n", name);
  }
  must(rustscape_network_references(network, real, imaginary, 4, &count));
  write_complex("references", real, imaginary, count);
  for (to = 1; to <= 2; ++to) {
    for (from = 1; from <= 2; ++from) {
      write_element(network, "S", "S", to, from);
    }
  }
  must(rustscape_network_decibels(network, 2, 1, real, 4, &count));
  write_column("decibels", real, count);
  must(rustscape_network_group_delay(network, 2, 1, real, 4, &count));
  write_column("delay", real, count);
  must(rustscape_network_largest_gains(network, real, 4, &count));
  write_column("gains", real, count);
  write_stability(network);
  write_noise(network);
  must(rustscape_network_warnings(network, &messages));
  write_codes(messages);
  write_element(network, "Y", "Y", 1, 2);
  must(rustscape_touchstone_options_init(&writing, sizeof writing));
  writing.version = "2";
  writing.format = "MA";
  writing.unit = "MHz";
  writing.digits = 9;
  must(rustscape_network_text(network, &writing, text, sizeof text, &count));
  write_component_text(text);
  must(rustscape_network_renormalised(network, &sixty, &ten, 1, &other));
  write_element(other, "other", "S", 2, 1);
  must(rustscape_network_release(other));
  must(rustscape_network_then(file, file, &other));
  write_element(other, "chain", "S", 2, 1);
  must(rustscape_network_release(other));
  write_failure(rustscape_network_element(network, "S", 3, 1, NULL, NULL, 0, &count));
  must(rustscape_network_release(network));

  fprintf(record, "section network-file\n");
  must(rustscape_time_options_init(&closeness, sizeof closeness));
  closeness.error = 0.001;
  closeness.poles = 12;
  must(rustscape_network_over_time(file, "filter", &closeness, &model));
  write_component(model);
  must(rustscape_network_release(file));
}

static void write_waves(const rustscape_line *line, double frequency) {
  rustscape_line_info info;
  size_t index;
  info.size = sizeof info;
  must(rustscape_line_get(line, &info));
  for (index = 0; index < info.conductor_count; ++index) {
    rustscape_line_wave own;
    double all[5];
    own.size = sizeof own;
    must(rustscape_line_wave_at(line, frequency, index, &own));
    all[0] = own.impedance;
    all[1] = own.permittivity;
    all[2] = own.conductor;
    all[3] = own.dielectric;
    all[4] = own.wavelength;
    write_column("wave", all, 5);
  }
}

/* Section `line`. */
static void strips(void) {
  static const double fifty = 50.0, references[] = {50.0, 75.0};
  static const double frequencies[] = {1e9, 2e9, 20e9};
  static const double impedances[] = {60.0, 42.0}, permittivities[] = {3.2, 2.8};
  rustscape_board board;
  rustscape_line *line = NULL;
  rustscape_line_info info;
  rustscape_network *network = NULL;
  rustscape_messages *messages = NULL;
  rustscape_line_options options;
  rustscape_line_losses losses;
  rustscape_time_model *model = NULL;
  fprintf(record, "section line\n");
  must(rustscape_board_init(&board, sizeof board, 4.3, 0.0016));
  board.thickness = 35e-6;
  board.loss_tangent = 0.02;
  board.conductivity = 5.8e7;
  board.roughness = 1e-6;
  must(rustscape_line_with_impedances("microstrip", &board, &fifty, 1, 2e9, &line));
  info.size = sizeof info;
  must(rustscape_line_get(line, &info));
  write_value("width", info.width);
  write_value("open_end", info.open_end);
  write_waves(line, 2e9);
  must(rustscape_line_network(line, 0.03, frequencies, 3, references, NULL, 2, &network));
  write_element(network, "S", "S", 1, 1);
  write_element(network, "S", "S", 2, 1);
  must(rustscape_network_release(network));
  must(rustscape_line_warnings(line, 0.1e9, 50e9, &messages));
  write_codes(messages);
  must(rustscape_line_options_init(&options, sizeof options, 10e9));
  options.at = 2e9;
  options.error = 0.002;
  options.poles = 20;
  must(rustscape_line_over_time(line, "strip", 0.03, &options, &model));
  write_component(model);
  must(rustscape_line_release(line));

  must(rustscape_board_init(&board, sizeof board, 2.2, 0.001));
  must(rustscape_line_on_board("coupled-stripline", &board, 0.001, 0.0003, &line));
  write_waves(line, 2e9);
  must(rustscape_line_release(line));

  must(rustscape_line_losses_init(&losses, sizeof losses));
  losses.resistance = 5.0;
  losses.skin = 0.001;
  losses.conductance = 0.0001;
  losses.loss_tangent = 0.01;
  losses.frequency = 2e9;
  must(rustscape_line_uniform(impedances, permittivities, 2, &losses, &line));
  write_waves(line, 1e9);
  must(rustscape_line_network(line, 0.1, frequencies, 1, &fifty, NULL, 1, &network));
  write_element(network, "S", "S", 4, 1);
  must(rustscape_network_release(network));
  must(rustscape_line_release(line));
}

/* An error with the variable where it is. */
static void write_share(const char *name, double value, const char *variable) {
  write_value(name, known(value));
  fprintf(record, "text %s %s\n", name, variable == NULL ? "-" : word(variable));
}

static void write_products(const rustscape_periodic_state *state) {
  static double columns[3][64];
  size_t count = 0, index;
  must(rustscape_periodic_state_product_count(state, &count));
  for (index = 0; index < count && index < 64; ++index) {
    int32_t a = 0, b = 0;
    must(rustscape_periodic_state_product(state, index, &a, &b, &columns[2][index]));
    columns[0][index] = a;
    columns[1][index] = b;
  }
  write_column("a", columns[0], count);
  write_column("b", columns[1], count);
  write_column("frequency", columns[2], count);
}

static void write_accuracy(const rustscape_periodic_state *state) {
  rustscape_periodic_accuracy own;
  own.size = sizeof own;
  must(rustscape_periodic_state_accuracy(state, &own));
  write_share("omitted", own.omitted, own.omitted_variable);
  write_share("truncation", own.truncation, own.truncation_variable);
  write_share("aliasing", own.aliasing, own.aliasing_variable);
  write_share("highest", own.highest, own.highest_variable);
  write_value("residual", own.residual);
}

/* Section `periodic`. */
static void repeating(const char *directory) {
  static const double tones[] = {1e9, 1.1e9}, guess = 150e3;
  static const uint32_t five = 5;
  static double real[64], imaginary[64];
  rustscape_drive drives[2];
  rustscape_simulation *run = load_radio(directory, "mixer");
  rustscape_periodic_state *state = NULL;
  rustscape_messages *messages = NULL;
  rustscape_periodic_request request;
  rustscape_followed followed;
  const double *found = NULL;
  char unit[16];
  double value = 0.0;
  size_t count = 0;
  memset(drives, 0, sizeof drives);
  drives[0].input = "signal";
  drives[0].amplitude = 0.01;
  drives[0].frequency = 1e9;
  drives[1].input = "carrier";
  drives[1].amplitude = 0.5;
  drives[1].frequency = 1.1e9;
  drives[1].phase = 0.25;
  drives[1].mean = 0.02;
  must(rustscape_periodic_request_init(&request, sizeof request));
  request.tones = tones;
  request.tone_count = 2;
  request.harmonics = &five;
  request.harmonic_count = 1;
  request.drives = drives;
  request.drive_count = 2;
  request.order = 6;
  request.tolerance = 1e-10;
  must(rustscape_simulation_periodic_state(run, &request, &state));
  fprintf(record, "section periodic\n");
  must(rustscape_periodic_state_tones(state, &found, &count));
  write_column("tones", found, count);
  write_products(state);
  must(rustscape_periodic_state_unit(state, "output.v", unit, sizeof unit, &count));
  fprintf(record, "text unit %s\n", unit);
  must(rustscape_periodic_state_spectrum(state, "output.v", "mV", real, imaginary, 64, &count));
  write_complex("spectrum", real, imaginary, count);
  must(rustscape_periodic_state_amplitude(state, "output.v", -1, 2, NULL, real, imaginary));
  write_value("amplitude.real", real[0]);
  write_value("amplitude.imaginary", imaginary[0]);
  must(rustscape_periodic_state_value(state, "output.v", 1e-10, NULL, &value));
  write_value("value", value);
  must(rustscape_periodic_state_waveform(state, "output.v", NULL, 7, real, imaginary));
  write_column("times", real, 7);
  write_column("values", imaginary, 7);
  must(rustscape_periodic_state_power(state, "output.v", "output.i", real, 64, &count));
  write_column("power", real, count);
  must(rustscape_periodic_state_gain(state, "output.v", -1, 2, "signal", 1, 0, real, imaginary));
  write_value("gain.real", real[0]);
  write_value("gain.imaginary", imaginary[0]);
  write_accuracy(state);
  must(rustscape_periodic_state_warnings(state, &messages));
  write_codes(messages);
  followed.size = sizeof followed;
  must(rustscape_simulation_follow_periodic(run, state, 2, &followed));
  write_share("first", followed.first, followed.first_variable);
  write_share("last", followed.last, followed.last_variable);
  write_failure(rustscape_periodic_state_unit(state, "nothing", NULL, 0, &count));
  must(rustscape_periodic_state_release(state));
  must(rustscape_simulation_release(run));

  run = load_radio(directory, "beat");
  must(rustscape_periodic_request_init(&request, sizeof request));
  request.tones = &guess;
  request.tone_count = 1;
  request.oscillation = "x";
  must(rustscape_simulation_periodic_state(run, &request, &state));
  must(rustscape_periodic_state_tones(state, &found, &count));
  write_column("tones", found, count);
  must(rustscape_periodic_state_spectrum(state, "x", NULL, real, imaginary, 64, &count));
  write_complex("spectrum", real, imaginary, count);
  must(rustscape_periodic_state_release(state));
  must(rustscape_simulation_release(run));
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
  errors(compiled, wrong);
  matrices(run);
  random_samples(run);
  study(run);
  must(rustscape_simulation_release(run));
  sail(arguments[1]);
  bench(arguments[1]);
  counter(arguments[1]);
  charge(arguments[1]);
  relay(arguments[1]);
  filter(arguments[1]);
  parts(arguments[1]);
  feeder(arguments[1]);
  reach(arguments[1]);
  faulty(arguments[1]);
  assembly(arguments[1]);
  watched(arguments[1]);
  designs(arguments[1]);
  why(compiled);
  radio(arguments[1]);
  strips();
  repeating(arguments[1]);
  must(rustscape_compiled_release(compiled));
  fprintf(record, "end\n");
  return fclose(record) == 0 ? 0 : 1;
}
