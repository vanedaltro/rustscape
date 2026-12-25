/* Programs in Verilog-A and digital Verilog, noise, and studies with a function
 * of the program. The models are those of the shared scenario, whose comments
 * say what to expect. */

#include <stdlib.h>

#include "check.h"
#include "models.h"

static const double PI = 3.14159265358979323846;

/* The filter of 1 kOhm and 1 uF behind 2 V. */
static rustscape_simulation *filter(void) {
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  rustscape_options options;
  int32_t digital = 9;
  OK(rustscape_project_open(SCENARIO "/bench.scape", &project));
  WRONG_MODEL(rustscape_project_model(project, NULL, NULL, NULL, 0, &model), "");
  OK(rustscape_project_add_verilog(project, SCENARIO "/filter.va"));
  OK(rustscape_project_is_digital(project, &digital));
  CHECK(digital == 0);
  OK(rustscape_project_model(project, NULL, NULL, NULL, 0, &model));
  OK(rustscape_model_compile(model, NULL, &compiled));
  OK(rustscape_options_init(&options, sizeof options));
  options.stop = 10e-3;
  OK(rustscape_compiled_simulate(compiled, &options, &run));
  OK(rustscape_compiled_release(compiled));
  OK(rustscape_model_release(model));
  OK(rustscape_project_release(project));
  return run;
}

static void disciplines(void) {
  static const char module[] =
      "nature Push\n  units = \"N\";\n  access = Push;\n  abstol = 1e-9;\nendnature\n"
      "nature Speed\n  units = \"m/s\";\n  access = Speed;\n  abstol = 1e-9;\nendnature\n"
      "discipline lane\n  potential Speed;\n  flow Push;\nenddiscipline\n"
      "module damper(p, n);\n  inout p, n;\n  lane p, n;\n"
      "  analog Push(p, n) <+ 2.0 * Speed(p, n);\nendmodule\n";
  FILE *file = fopen("damper.va", "w");
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  CHECK(file != NULL && fputs(module, file) >= 0 && fclose(file) == 0);
  OK(rustscape_project_new(&project));
  WRONG_MODEL(rustscape_project_add_verilog(project, "none.va"), "none.va");
  OK(rustscape_project_release(project));

  OK(rustscape_project_new(&project));
  OK(rustscape_project_add_verilog(project, "damper.va"));
  OK(rustscape_project_add_discipline(project, "lane",
                                      "foundation.translational.translational"));
  OK(rustscape_project_add_text(project, "cart.scape",
                                "component cart\n  components\n    d = damper;\n"
                                "    wall = foundation.translational.world;\n"
                                "  end\n  connections\n    connect(d.n, wall.R);\n"
                                "    connect(d.p, wall.R);\n  end\nend\n"));
  OK(rustscape_project_model(project, "cart", NULL, NULL, 0, &model));
  OK(rustscape_model_release(model));
  OK(rustscape_project_release(project));
}

static void messages(void) {
  static const char *const texts[] = {"starts with 2 V", "$stop in `stage`",
                                      "$finish in `stage`", "ends after 4 ms"};
  static const double times[] = {0.0, 2e-3, 4e-3, 4e-3};
  rustscape_simulation *run = filter();
  rustscape_model_messages *list = NULL;
  rustscape_model_message own = {.size = sizeof own};
  int32_t progress = 9;
  size_t count = 0, index;
  WRONG_MODEL(rustscape_simulation_finish(run), "not started");
  OK(rustscape_simulation_run(run, &progress));
  CHECK(progress == RUSTSCAPE_PROGRESS_PAUSED);
  OK(rustscape_simulation_run(run, &progress));
  CHECK(progress == RUSTSCAPE_PROGRESS_FINISHED);
  OK(rustscape_simulation_finish(run));
  OK(rustscape_simulation_take_messages(run, &list));
  OK(rustscape_model_messages_count(list, &count));
  CHECK(count == 4);
  for (index = 0; index < count; ++index) {
    OK(rustscape_model_messages_get(list, index, &own));
    CHECK(strncmp(own.text, texts[index], strlen(texts[index])) == 0);
    CLOSE(own.time, times[index], 1e-12);
    CHECK(own.level == (index % 3 == 0 ? RUSTSCAPE_LEVEL_OUTPUT : RUSTSCAPE_LEVEL_INFO));
  }
  REFUSED(rustscape_model_messages_get(list, 4, &own), "no message");
  OK(rustscape_model_messages_release(list));
  OK(rustscape_simulation_take_messages(run, &list));
  OK(rustscape_model_messages_count(list, &count));
  CHECK(count == 0);
  OK(rustscape_model_messages_release(list));
  OK(rustscape_simulation_release(run));
}

/* The square of the size of the response of the filter, for a current. */
static double gain(double frequency) {
  const double w = 2.0 * PI * frequency * 1e-3;
  return 1e6 / (1.0 + w * w);
}

static void noise(void) {
  static const double frequencies[] = {1.0, 100.0, 1e4};
  static const double tones[] = {0.0, 100.0};
  rustscape_simulation *run = filter(), *rest = NULL;
  rustscape_noise *own = NULL;
  rustscape_noise_source source = {.size = sizeof source};
  rustscape_channels *list = NULL;
  rustscape_channel channel = {.size = sizeof channel};
  const double *density = NULL;
  const double w = 2.0 * PI * 0.1;
  double rms = 0.0, white, flicker, real[2], imaginary[2], decibels[2], phase[2];
  size_t count = 0, index;
  REFUSED(rustscape_simulation_operating_point_for(run, 7, &rest, NULL), "rustscape_analysis");
  OK(rustscape_simulation_operating_point_for(run, RUSTSCAPE_ANALYSIS_NOISE, &rest, NULL));
  OK(rustscape_simulation_noise(rest, "stage.b.v", NULL, frequencies, 3, &own));
  OK(rustscape_noise_density(own, &density, &count));
  CHECK(count == 3);
  for (index = 0; index < 3; ++index) {
    white = 4e-24 * gain(frequencies[index]);
    flicker = 1e-21 / frequencies[index] * gain(frequencies[index]);
    CLOSE(density[index] / (white + flicker), 1.0, 1e-9);
    OK(rustscape_noise_get_source(own, 0, &source));
    CLOSE(source.values[index] / white, 1.0, 1e-9);
    OK(rustscape_noise_get_source(own, 1, &source));
    CLOSE(source.values[index] / flicker, 1.0, 1e-9);
  }
  CHECK(strcmp(source.component, "stage") == 0 && strcmp(source.label, "flicker") == 0);
  CHECK(source.value_count == 3);
  OK(rustscape_noise_source_count(own, &count));
  CHECK(count == 2);
  REFUSED(rustscape_noise_get_source(own, 2, &source), "no source");
  REFUSED(rustscape_noise_input_density(own, &density, &count), "not referred to an input");
  OK(rustscape_noise_channels(own, &list));
  OK(rustscape_channels_count(list, &count));
  OK(rustscape_channels_get(list, 0, &channel));
  CHECK(count == 1 && strcmp(channel.name, "stage.b.v") == 0);
  OK(rustscape_channels_release(list));
  OK(rustscape_noise_release(own));

  /* Between 1 Hz and 1 kHz: atan(w) / 1 ms / 2 pi, and ln(f^2 / (1 + w^2)) / 2. */
  white = 4e-18 * (atan(2.0 * PI) - atan(2e-3 * PI)) / (2e-3 * PI);
  flicker = 5e-16 * (log(1e6 / (1.0 + 4.0 * PI * PI)) - log(1.0 / (1.0 + 4e-6 * PI * PI)));
  OK(rustscape_simulation_noise_total(rest, "stage.b.v", 1.0, 1e3, &rms, &own));
  CLOSE(rms * rms / (white + flicker), 1.0, 1e-6);
  OK(rustscape_noise_density(own, &density, &count));
  CHECK(count == 1);
  CLOSE(density[0] / (white + flicker), 1.0, 1e-6);
  OK(rustscape_noise_get_source(own, 1, &source));
  CHECK(source.value_count == 1);
  CLOSE(source.values[0] / flicker, 1.0, 1e-6);
  OK(rustscape_noise_release(own));
  OK(rustscape_simulation_noise_total(rest, "stage.b.v", 1.0, 1e3, &rms, NULL));
  WRONG_MODEL(rustscape_simulation_noise_total(rest, "stage.b.v", 2.0, 1.0, &rms, &own), "band");
  CHECK(own == NULL);
  OK(rustscape_simulation_release(rest));

  OK(rustscape_simulation_operating_point_for(run, RUSTSCAPE_ANALYSIS_FREQUENCY, &rest, NULL));
  OK(rustscape_simulation_stimulated(rest, "stage.b.v", NULL, tones, 2, real, imaginary, decibels,
                                     phase));
  CLOSE(real[0], 1.0, 1e-9);
  CLOSE(real[1], 1.0 / (1.0 + w * w), 1e-9);
  CLOSE(imaginary[1], -w / (1.0 + w * w), 1e-9);
  CLOSE(decibels[1], -10.0 * log10(1.0 + w * w), 1e-6);
  CLOSE(phase[1], -atan(w) * 180.0 / PI, 1e-6);
  OK(rustscape_simulation_stimulated(rest, "stage.b.v", "other", tones, 1, real, NULL, NULL, NULL));
  CHECK(real[0] == 0.0);
  OK(rustscape_simulation_release(rest));
  OK(rustscape_simulation_release(run));
}

static rustscape_simulation *tank(void) {
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  rustscape_compile_options options;
  const char *adjustable = "drain";
  OK(rustscape_project_from_text("tank.scape", TANK, &project));
  OK(rustscape_project_model(project, NULL, NULL, NULL, 0, &model));
  OK(rustscape_compile_options_init(&options, sizeof options));
  options.adjustable = &adjustable;
  options.adjustable_count = 1;
  OK(rustscape_model_compile(model, &options, &compiled));
  OK(rustscape_compiled_simulate(compiled, NULL, &run));
  OK(rustscape_compiled_release(compiled));
  OK(rustscape_model_release(model));
  OK(rustscape_project_release(project));
  return run;
}

/* area * der(level) == inflow - level/drain, up to a factor. */
static void descriptors(void) {
  static const char *const inputs[] = {"inflow"}, *const outputs[] = {"level"};
  rustscape_simulation *run = tank();
  rustscape_linear *linear = NULL;
  rustscape_state_space *space = NULL;
  rustscape_descriptor *own = NULL;
  rustscape_channels *list = NULL;
  rustscape_channel channel = {.size = sizeof channel};
  rustscape_matrix e = {.size = sizeof e}, a = e, b = e, c = e, d = e;
  size_t count = 0, level = 0, row = 0;
  OK(rustscape_simulation_start(run));
  OK(rustscape_simulation_linearise(run, inputs, 1, outputs, 1, &linear));
  OK(rustscape_linear_descriptor(linear, &own));
  OK(rustscape_descriptor_variables(own, &list));
  OK(rustscape_channels_count(list, &count));
  for (level = 0; level < count; ++level) {
    OK(rustscape_channels_get(list, level, &channel));
    if (strcmp(channel.name, "level") == 0) {
      break;
    }
  }
  CHECK(level < count);
  OK(rustscape_channels_release(list));
  OK(rustscape_descriptor_matrix(own, RUSTSCAPE_STATE_MATRIX_E, &e));
  OK(rustscape_descriptor_matrix(own, RUSTSCAPE_STATE_MATRIX_A, &a));
  OK(rustscape_descriptor_matrix(own, RUSTSCAPE_STATE_MATRIX_B, &b));
  OK(rustscape_descriptor_matrix(own, RUSTSCAPE_STATE_MATRIX_C, &c));
  OK(rustscape_descriptor_matrix(own, RUSTSCAPE_STATE_MATRIX_D, &d));
  CHECK(e.columns == count && a.columns == count && b.columns == 1 && c.columns == count);
  CHECK(c.rows == 1 && d.rows == 1 && d.columns == 1 && d.values[0] == 0.0);
  while (row + 1 < b.rows && b.values[row] == 0.0) {
    ++row;
  }
  CLOSE(e.values[row * count + level] / b.values[row], 2.0, 1e-12);
  CLOSE(a.values[row * count + level] / b.values[row], -0.01, 1e-12);
  CLOSE(c.values[level], 1.0, 0.0);
  REFUSED(rustscape_descriptor_matrix(own, 5, &e), "rustscape_state_matrix");
  OK(rustscape_descriptor_release(own));
  /* This matrix is new; the state space still has four. */
  OK(rustscape_linear_state_space(linear, &space));
  REFUSED(rustscape_state_space_matrix(space, RUSTSCAPE_STATE_MATRIX_E, &e), "identity");
  OK(rustscape_state_space_release(space));
  OK(rustscape_linear_release(linear));
  OK(rustscape_simulation_release(run));
}

/* `user` has the time after which it fails. */
static int32_t push(void *user, const double *arguments, size_t count, double *result) {
  CHECK(count == 2);
  if (arguments[0] > *(const double *)user) {
    OK(rustscape_callback_error("no wind", user, NULL));
    return 3;
  }
  *result = 3.0 * arguments[1];
  return 0;
}

static void functions_in_equations(void) {
  static const char *const units[] = {"s", "m/s"};
  double last = 3.0, value = 0.0;
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  rustscape_options options;
  rustscape_error *error = NULL;
  rustscape_error_info info = {.size = sizeof info};
  OK(rustscape_project_open(SCENARIO "/sail.scape", &project));
  REFUSED(rustscape_project_add_function(project, "push", NULL, 2, "m/s"), "null");
  REFUSED(rustscape_project_add_function(project, NULL, units, 2, "m/s"), "null");
  WRONG_MODEL(rustscape_project_add_function(project, "sin", NULL, 0, "1"), "`sin`");
  OK(rustscape_project_add_function(project, "push", units, 2, "m/s"));
  OK(rustscape_project_model(project, NULL, NULL, NULL, 0, &model));
  OK(rustscape_model_compile(model, NULL, &compiled));
  OK(rustscape_options_init(&options, sizeof options));
  options.stop = 4.0;
  options.rtol = 1e-9;
  OK(rustscape_compiled_simulate(compiled, &options, &run));
  WRONG_MODEL(rustscape_simulation_start(run), "push");
  OK(rustscape_simulation_set_function(run, "push", push, &last, NULL));
  OK(rustscape_simulation_advance_to(run, 2.0, NULL));
  OK(rustscape_simulation_value(run, "v", NULL, &value));
  /* 2 der(v) = 3 v - v */
  CLOSE(value, exp(2.0), 1e-6);
  CHECK(rustscape_simulation_run(run, NULL) != RUSTSCAPE_STATUS_OK);
  OK(rustscape_last_error(&error));
  OK(rustscape_error_get(error, &info));
  CHECK(info.original == &last && info.original_status == 3 && info.time > 3.0);
  OK(rustscape_error_release(error));
  OK(rustscape_simulation_release(run));
  OK(rustscape_compiled_release(compiled));
  OK(rustscape_model_release(model));
  OK(rustscape_project_release(project));
}

typedef struct {
  /* 1: fails for the second sample, 2: releases what it got, 3: writes less. */
  int mistake;
  rustscape_simulation *kept;
} study;

static int32_t rest_level(void *user, rustscape_simulation *run, double *outputs, size_t count) {
  study *own = user;
  rustscape_simulation *rest = NULL;
  int32_t started = 9;
  CHECK(count == 2);
  own->kept = run;
  OK(rustscape_simulation_is_started(run, &started));
  CHECK(started == 0);
  OK(rustscape_simulation_value(run, "drain", NULL, &outputs[1]));
  if (own->mistake == 1 && outputs[1] == 200.0) {
    int *cause = malloc(sizeof *cause);
    if (cause != NULL) {
      *cause = 4321;
    }
    OK(rustscape_callback_error("no level", cause, free));
    return 17;
  }
  if (own->mistake == 3) {
    return 0;
  }
  OK(rustscape_simulation_operating_point(run, &rest, NULL));
  OK(rustscape_simulation_value(rest, "level", NULL, &outputs[0]));
  OK(rustscape_simulation_release(rest));
  if (own->mistake == 2) {
    OK(rustscape_simulation_release(run));
  }
  return 0;
}

static void studies_with_a_function(void) {
  static const char *const names[] = {"drain"};
  static const double drains[] = {100.0, 200.0, 300.0};
  rustscape_simulation *run = tank();
  rustscape_design *design = NULL;
  rustscape_samples *samples = NULL;
  rustscape_sample sample = {.size = sizeof sample};
  rustscape_sweep_options options;
  rustscape_results *results = NULL;
  rustscape_error *error = NULL;
  rustscape_error_info info = {.size = sizeof info};
  study own = {0, NULL};
  double time = 0.0;
  size_t count = 0, index;
  OK(rustscape_simulation_set(run, "inflow", 0.01, NULL));
  OK(rustscape_design_list(names, 1, drains, 3, &design));
  OK(rustscape_sweep_options_init(&options, sizeof options));
  /* The function changes something without a lock. */
  options.threads = 1;
  options.keep = 1;
  for (own.mistake = 0; own.mistake < 3; ++own.mistake) {
    OK(rustscape_simulation_sweep_with(run, design, rest_level, &own, 2, &options, &samples));
    OK(rustscape_samples_count(samples, &count));
    CHECK(count == 3);
    for (index = 0; index < count; ++index) {
      OK(rustscape_samples_get(samples, index, &sample));
      CHECK(sample.values[0] == drains[index]);
      if (own.mistake == 1 && index == 1) {
        CHECK(sample.outcome == RUSTSCAPE_SAMPLE_OUTCOME_FAILED && sample.output_count == 0);
        OK(rustscape_samples_error(samples, index, &error));
        OK(rustscape_error_get(error, &info));
        CHECK(strcmp(info.code, "host-function-failed") == 0);
        CHECK(strstr(info.message, "no level") != NULL && info.original_status == 17);
        CHECK(info.original != NULL && *(int *)info.original == 4321);
        OK(rustscape_error_release(error));
      } else {
        CHECK(sample.outcome == RUSTSCAPE_SAMPLE_OUTCOME_DONE && sample.output_count == 2);
        CLOSE(sample.outputs[0], 0.01 * drains[index], 1e-9);
        CHECK(sample.outputs[1] == drains[index]);
      }
      OK(rustscape_samples_results(samples, index, &results));
      CHECK(results == NULL);
    }
    OK(rustscape_samples_release(samples));
    REFUSED(rustscape_simulation_time(own.kept, &time), "released before");
  }
  /* What it does not write is not a number. */
  OK(rustscape_simulation_sweep_with(run, design, rest_level, &own, 2, &options, &samples));
  OK(rustscape_samples_get(samples, 0, &sample));
  CHECK(isnan(sample.outputs[0]) && sample.outputs[1] == 100.0);
  OK(rustscape_samples_release(samples));
  REFUSED(rustscape_simulation_sweep_with(run, design, NULL, NULL, 2, NULL, &samples), "null");
  REFUSED(rustscape_simulation_sweep_with(run, design, rest_level, &own, (size_t)-1, NULL,
                                          &samples), "too many");
  REFUSED(rustscape_simulation_sweep_with(run, design, rest_level, &own, (size_t)1 << 28, NULL,
                                          &samples), "too many");
  REFUSED(rustscape_simulation_sweep_with(run, design, rest_level, &own, 2, NULL, NULL), "null");
  OK(rustscape_design_release(design));
  OK(rustscape_simulation_release(run));
}

static rustscape_digital *counter(double stop) {
  static const char *const records[] = {"counter.**"};
  rustscape_project *project = NULL;
  rustscape_digital_model *model = NULL;
  rustscape_digital_options options;
  rustscape_messages *warnings = NULL;
  rustscape_digital *run = NULL;
  const char *name = "LAST", *value = "6";
  int32_t digital = 0;
  OK(rustscape_project_open(SCENARIO "/counter.v", &project));
  OK(rustscape_project_is_digital(project, &digital));
  CHECK(digital == 1);
  WRONG_MODEL(rustscape_project_digital(project, "none", NULL, NULL, 0, &model), "none");
  CHECK(model == NULL);
  OK(rustscape_project_digital(project, NULL, &name, &value, 1, &model));
  OK(rustscape_project_release(project));
  OK(rustscape_digital_model_warnings(model, &warnings));
  OK(rustscape_messages_release(warnings));
  OK(rustscape_digital_options_init(&options, sizeof options));
  options.record = records;
  options.record_count = 1;
  options.stop = stop;
  OK(rustscape_digital_model_simulate(model, &options, &run));
  OK(rustscape_digital_model_release(model));
  return run;
}

static void digital_values(void) {
  rustscape_digital *run = counter(0.0);
  rustscape_digital_signals *signals = NULL;
  rustscape_digital_signal signal = {.size = sizeof signal};
  char bits[9];
  double value = 0.0;
  size_t count = 0, index, found = 0;
  OK(rustscape_digital_get_signals(run, &signals));
  OK(rustscape_digital_signals_count(signals, &count));
  for (index = 0; index < count; ++index) {
    OK(rustscape_digital_signals_get(signals, index, &signal));
    if (strcmp(signal.name, "counter.level") == 0) {
      ++found;
      CHECK(strcmp(signal.kind, "reg") == 0 && signal.width == 8 && signal.is_signed == 1);
      CHECK(signal.is_vector == 1 && signal.first == 7 && signal.last == 0);
      CHECK(signal.is_array == 0);
    } else if (strcmp(signal.name, "counter.store") == 0) {
      ++found;
      CHECK(signal.is_array == 1 && signal.first_element == 0 && signal.last_element == 3);
    }
  }
  CHECK(found == 2);
  REFUSED(rustscape_digital_signals_get(signals, count, &signal), "no signal");
  OK(rustscape_digital_signals_release(signals));

  OK(rustscape_digital_precision(run, &value));
  CLOSE(value, 1e-10, 1e-25);
  OK(rustscape_digital_advance_to(run, 0.0, NULL));
  WRONG_MODEL(rustscape_digital_value(run, "counter.enable", &value), "unknown-value");
  OK(rustscape_digital_set(run, "counter.enable", 1.0));
  OK(rustscape_digital_advance_by(run, 12.5e-9, NULL));
  OK(rustscape_digital_time(run, &value));
  CLOSE(value, 12.5e-9, 1e-24);
  OK(rustscape_digital_next_time(run, &value));
  CLOSE(value, 15e-9, 1e-24);
  OK(rustscape_digital_value(run, "counter.store[2]", &value));
  CHECK(value == 6.0);
  OK(rustscape_digital_value(run, "counter.level", &value));
  CHECK(value == -6.0);
  OK(rustscape_digital_bits(run, "counter.level", NULL, 0, &count));
  CHECK(count == 8);
  REFUSED(rustscape_digital_bits(run, "counter.level", bits, 8, NULL), "room for 8 of 9");
  OK(rustscape_digital_bits(run, "counter.level", bits, 9, NULL));
  CHECK(strcmp(bits, "11111010") == 0);

  OK(rustscape_digital_set(run, "counter.enable", 0.0));
  OK(rustscape_digital_set_bits(run, "counter.bus", "01xz"));
  OK(rustscape_digital_advance_by(run, 0.0, NULL));
  OK(rustscape_digital_bits(run, "counter.bus", bits, 9, &count));
  CHECK(count == 4 && strcmp(bits, "01xz") == 0);
  OK(rustscape_digital_undrive(run, "counter.bus"));
  OK(rustscape_digital_advance_by(run, 0.0, NULL));
  OK(rustscape_digital_bits(run, "counter.bus", bits, 9, &count));
  CHECK(strcmp(bits, "zzzz") == 0);
  WRONG_MODEL(rustscape_digital_set(run, "counter.level", 256.0), "invalid-value");
  WRONG_MODEL(rustscape_digital_set_bits(run, "counter.bus", "2"), "invalid-value");
  WRONG_MODEL(rustscape_digital_advance_to(run, NAN, NULL), "invalid-setting");
  OK(rustscape_digital_release(run));
}

static void digital_runs(void) {
  rustscape_digital *run = counter(60e-9);
  rustscape_digital_snapshot *snapshot = NULL;
  rustscape_canceller *canceller = NULL;
  rustscape_model_messages *list = NULL;
  rustscape_model_message message = {.size = sizeof message};
  rustscape_trace *trace = NULL;
  const double *times = NULL, *values = NULL;
  const char *bits = NULL;
  double time = 0.0;
  int32_t progress = 9;
  size_t count = 0, index;
  OK(rustscape_digital_set(run, "counter.enable", 1.0));
  OK(rustscape_digital_advance_to(run, 10e-9, &progress));
  CHECK(progress == RUSTSCAPE_PROGRESS_REACHED);
  OK(rustscape_digital_take_snapshot(run, &snapshot));
  /* The clock rises at 2.5 ns + 5 ns k; the seventh edge finds the count 6. */
  OK(rustscape_digital_run(run, &progress));
  CHECK(progress == RUSTSCAPE_PROGRESS_PAUSED);
  OK(rustscape_digital_take_messages(run, &list));
  OK(rustscape_model_messages_count(list, &count));
  OK(rustscape_model_messages_get(list, 0, &message));
  CHECK(count == 1 && strcmp(message.text, "full at 6\n") == 0);
  CHECK(message.level == RUSTSCAPE_LEVEL_OUTPUT && message.file == NULL && message.line == 0);
  CLOSE(message.time, 32.5e-9, 1e-24);
  OK(rustscape_model_messages_release(list));
  OK(rustscape_digital_run(run, &progress));
  CHECK(progress == RUSTSCAPE_PROGRESS_REACHED);
  OK(rustscape_digital_trace(run, "counter.count", &trace));
  OK(rustscape_trace_times(trace, &times, &count));
  OK(rustscape_trace_values(trace, &values, &count));
  CHECK(count == 13);
  for (index = 1; index < count; ++index) {
    CLOSE(times[index], (5.0 * (double)index - 2.5) * 1e-9, 1e-22);
    CHECK(values[index] == (double)index);
  }
  OK(rustscape_trace_bits(trace, 12, &bits));
  CHECK(strcmp(bits, "1100") == 0);
  REFUSED(rustscape_trace_bits(trace, 13, &bits), "13");
  OK(rustscape_trace_release(trace));
  OK(rustscape_digital_save(run, "counter.vcd"));
  WRONG_MODEL(rustscape_digital_save(run, "counter.txt"), ".vcd");
  WRONG_MODEL(rustscape_digital_trace(run, "counter.none", &trace), "unknown-name");
  CHECK(trace == NULL);

  OK(rustscape_digital_restore(run, snapshot));
  OK(rustscape_digital_time(run, &time));
  CLOSE(time, 10e-9, 1e-24);
  OK(rustscape_digital_canceller(run, &canceller));
  OK(rustscape_canceller_cancel(canceller));
  OK(rustscape_digital_run(run, &progress));
  CHECK(progress == RUSTSCAPE_PROGRESS_CANCELLED);
  OK(rustscape_canceller_release(canceller));
  OK(rustscape_digital_release(run));
  REFUSED(rustscape_digital_time(run, &time), "released before");
  run = counter(0.0);
  WRONG_MODEL(rustscape_digital_restore(run, snapshot), "wrong-snapshot");
  OK(rustscape_digital_snapshot_release(snapshot));
  OK(rustscape_digital_run(run, &progress));
  CHECK(progress == RUSTSCAPE_PROGRESS_FINISHED);
  OK(rustscape_digital_time(run, &time));
  CLOSE(time, 100e-9, 1e-22);
  OK(rustscape_digital_next_time(run, &time));
  CHECK(isinf(time));
  OK(rustscape_digital_release(run));
}

static void null_pointers(void) {
  rustscape_simulation *run = tank();
  rustscape_digital *digital = counter(0.0);
  rustscape_project *project = NULL;
  double value = 0.0;
  size_t count = 0;
  OK(rustscape_project_new(&project));
  REFUSED(rustscape_project_add_verilog(project, NULL), "null");
  REFUSED(rustscape_project_add_discipline(project, "a", NULL), "null");
  REFUSED(rustscape_project_is_digital(project, NULL), "null");
  REFUSED(rustscape_project_digital(project, NULL, NULL, NULL, 0, NULL), "null");
  REFUSED(rustscape_project_digital(project, NULL, NULL, NULL, 1, NULL), "null");
  OK(rustscape_project_release(project));
  REFUSED(rustscape_simulation_finish(NULL), "null");
  REFUSED(rustscape_simulation_take_messages(run, NULL), "null");
  REFUSED(rustscape_simulation_noise(run, NULL, NULL, NULL, 0, NULL), "null");
  REFUSED(rustscape_simulation_noise(run, "level", NULL, &value, 1, NULL), "null");
  REFUSED(rustscape_simulation_noise_total(run, "level", 1.0, 2.0, NULL, NULL), "null");
  REFUSED(rustscape_simulation_stimulated(run, "level", NULL, NULL, 1, &value, NULL, NULL, NULL),
          "null");
  REFUSED(rustscape_linear_descriptor(NULL, NULL), "null");
  REFUSED(rustscape_noise_density(NULL, NULL, &count), "null");
  REFUSED(rustscape_digital_model_simulate(NULL, NULL, NULL), "null");
  REFUSED(rustscape_digital_time(digital, NULL), "null");
  REFUSED(rustscape_digital_value(digital, NULL, &value), "null");
  REFUSED(rustscape_digital_bits(digital, "counter.count", NULL, 0, NULL), "null");
  REFUSED(rustscape_digital_set_bits(digital, "counter.bus", NULL), "null");
  REFUSED(rustscape_digital_restore(digital, NULL), "null");
  REFUSED(rustscape_digital_save(digital, NULL), "null");
  REFUSED(rustscape_digital_release((rustscape_digital *)(void *)run), "another kind");
  OK(rustscape_noise_release(NULL));
  OK(rustscape_descriptor_release(NULL));
  OK(rustscape_model_messages_release(NULL));
  OK(rustscape_digital_release(NULL));
  OK(rustscape_digital_model_release(NULL));
  OK(rustscape_digital_snapshot_release(NULL));
  OK(rustscape_digital_signals_release(NULL));
  OK(rustscape_trace_release(NULL));
  OK(rustscape_digital_release(digital));
  OK(rustscape_simulation_release(run));
}

int main(void) {
  disciplines();
  messages();
  noise();
  descriptors();
  functions_in_equations();
  studies_with_a_function();
  digital_values();
  digital_runs();
  null_pointers();
  return finish();
}
