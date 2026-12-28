/* Uses every part of the C interface in the way it is meant. The expected
 * numbers are the closed forms in `models.h`. */

#include <stddef.h>

#include "check.h"
#include "models.h"

static const double AREA = 2.0;
static const double DRAIN = 100.0;
static const double PI = 3.14159265358979323846;

static double level(double inflow, double drain, double time) {
  return inflow * drain * (1.0 - exp(-time / (AREA * drain)));
}

static rustscape_compiled *compile(const char *path, const char *text,
                                   const char *adjustable) {
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_compile_options options;
  OK(rustscape_project_from_text(path, text, &project));
  OK(rustscape_project_model(project, NULL, NULL, NULL, 0, &model));
  OK(rustscape_compile_options_init(&options, sizeof options));
  if (adjustable != NULL) {
    options.adjustable = &adjustable;
    options.adjustable_count = 1;
  }
  OK(rustscape_model_compile(model, &options, &compiled));
  /* What was compiled keeps what it needs. */
  OK(rustscape_project_release(project));
  OK(rustscape_model_release(model));
  return compiled;
}

static rustscape_options precise(double stop) {
  rustscape_options options;
  OK(rustscape_options_init(&options, sizeof options));
  options.stop = stop;
  options.rtol = 1e-9;
  options.atol = 1e-12;
  return options;
}

static rustscape_simulation *tank(double stop) {
  rustscape_compiled *compiled = compile("tank.scape", TANK, "drain");
  rustscape_options options = precise(stop);
  rustscape_simulation *run = NULL;
  OK(rustscape_compiled_simulate(compiled, &options, &run));
  OK(rustscape_compiled_release(compiled));
  return run;
}

static void versions(void) {
  uint32_t major = 0, minor = 99;
  OK(rustscape_abi_version(&major, &minor));
  CHECK(major == RUSTSCAPE_ABI_MAJOR && minor == RUSTSCAPE_ABI_MINOR);
  CHECK(rustscape_abi_is_compatible(RUSTSCAPE_ABI_MAJOR, RUSTSCAPE_ABI_MINOR) == 1);
  CHECK(rustscape_abi_is_compatible(RUSTSCAPE_ABI_MAJOR + 1, 0) == 0);
  CHECK(strchr(rustscape_version(), '.') != NULL);
}

static void projects(void) {
  rustscape_project *project = NULL;
  rustscape_names *names = NULL;
  rustscape_messages *messages = NULL;
  rustscape_model *model = NULL;
  rustscape_channels *parameters = NULL;
  rustscape_channel channel = {.size = sizeof channel};
  const char *name = NULL;
  const char *changed = "area", *value = "5000 cm^2";
  size_t count = 0;
  OK(rustscape_project_new(&project));
  OK(rustscape_project_add_text(project, "tank.scape", TANK));
  OK(rustscape_project_add_text(project, "parts/lamp.scape", LAMP));
  OK(rustscape_project_components(project, &names));
  OK(rustscape_names_count(names, &count));
  CHECK(count == 2);
  OK(rustscape_names_get(names, 0, &name));
  CHECK(strcmp(name, "parts.lamp") == 0);
  OK(rustscape_project_check(project, &messages));
  OK(rustscape_messages_count(messages, &count));
  CHECK(count == 0);
  OK(rustscape_messages_release(messages));
  WRONG_MODEL(rustscape_project_model(project, NULL, NULL, NULL, 0, &model),
              "several components");
  CHECK(model == NULL);

  OK(rustscape_project_model(project, "tank", &changed, &value, 1, &model));
  OK(rustscape_model_name(model, &name));
  CHECK(strcmp(name, "tank") == 0);
  OK(rustscape_model_parameters(model, &parameters));
  OK(rustscape_channels_count(parameters, &count));
  CHECK(count == 2);
  OK(rustscape_channels_get(parameters, 0, &channel));
  CHECK(strcmp(channel.name, "area") == 0 && strcmp(channel.si_unit, "m^2") == 0);
  OK(rustscape_model_warnings(model, &messages));
  OK(rustscape_messages_release(messages));
  OK(rustscape_channels_release(parameters));
  OK(rustscape_model_release(model));
  OK(rustscape_names_release(names));

  WRONG_MODEL(rustscape_project_add_path(project, "/no/such/file.scape"), "cannot open");
  WRONG_MODEL(rustscape_project_add_library(project, "/no/such/place"), "cannot open");
  OK(rustscape_project_release(project));
  WRONG_MODEL(rustscape_project_open("/no/such/file.scape", &project), "cannot open");
  CHECK(project == NULL);
}

static void compiled_models(void) {
  rustscape_compiled *compiled = compile("tank.scape", TANK, "drain");
  rustscape_channels *list = NULL;
  rustscape_signatures *functions = NULL;
  rustscape_messages *messages = NULL;
  rustscape_channel channel = {.size = sizeof channel};
  const char *name = NULL;
  size_t count = 0;
  double value = 0.0;
  OK(rustscape_compiled_name(compiled, &name));
  CHECK(strcmp(name, "tank") == 0);
  OK(rustscape_compiled_inputs(compiled, &list));
  OK(rustscape_channels_get(list, 0, &channel));
  CHECK(strcmp(channel.name, "inflow") == 0 && strcmp(channel.unit, "m^3/s") == 0);
  OK(rustscape_channels_release(list));
  OK(rustscape_compiled_parameters(compiled, &list));
  OK(rustscape_channels_count(list, &count));
  OK(rustscape_channels_get(list, 0, &channel));
  CHECK(count == 1 && strcmp(channel.name, "drain") == 0);
  OK(rustscape_channels_release(list));
  OK(rustscape_compiled_variables(compiled, &list));
  OK(rustscape_channels_count(list, &count));
  CHECK(count == 3); /* level, inflow and der(level) */
  OK(rustscape_channels_release(list));
  OK(rustscape_compiled_functions(compiled, &functions));
  OK(rustscape_signatures_count(functions, &count));
  CHECK(count == 0);
  OK(rustscape_signatures_release(functions));
  OK(rustscape_compiled_check(compiled, &messages));
  OK(rustscape_messages_release(messages));
  OK(rustscape_compiled_check(compiled, NULL));
  OK(rustscape_compiled_to_si(compiled, "inflow", 1.5, "l/s", &value));
  CLOSE(value, 0.0015, 1e-18);
  OK(rustscape_compiled_from_si(compiled, "level", 1.5, "cm", &value));
  CLOSE(value, 150.0, 1e-12);
  WRONG_MODEL(rustscape_compiled_to_si(compiled, "level", 1.0, "V", &value),
              "unit-mismatch");
  OK(rustscape_seconds("3 min", &value));
  CLOSE(value, 180.0, 0.0);
  OK(rustscape_compiled_release(compiled));
}

static void running(void) {
  rustscape_simulation *run = tank(200.0);
  rustscape_snapshot *half = NULL;
  double value = 0.0, first = 0.0;
  int32_t flag = 9;
  OK(rustscape_simulation_is_started(run, &flag));
  CHECK(flag == 0);
  WRONG_MODEL(rustscape_simulation_value(run, "level", NULL, &value), "not-started");
  OK(rustscape_simulation_set(run, "inflow", 10.0, "l/s"));
  OK(rustscape_simulation_value(run, "inflow", NULL, &value));
  CLOSE(value, 0.01, 1e-17);
  OK(rustscape_simulation_start(run));
  OK(rustscape_simulation_is_started(run, &flag));
  CHECK(flag == 1);
  OK(rustscape_simulation_advance_to(run, 60.0, NULL));
  OK(rustscape_simulation_advance_by(run, 40.0, &flag));
  CHECK(flag == RUSTSCAPE_PROGRESS_REACHED);
  OK(rustscape_simulation_time(run, &value));
  CLOSE(value, 100.0, 0.0);
  OK(rustscape_simulation_value(run, "level", "cm", &value));
  CLOSE(value, 100.0 * level(0.01, DRAIN, 100.0), 1e-5);

  OK(rustscape_simulation_snapshot(run, &half));
  OK(rustscape_simulation_run(run, NULL));
  OK(rustscape_simulation_value(run, "level", NULL, &first));
  CLOSE(first, level(0.01, DRAIN, 200.0), 1e-7);
  WRONG_MODEL(rustscape_simulation_advance_to(run, 100.0, NULL), "");
  OK(rustscape_simulation_restore(run, half));
  OK(rustscape_simulation_time(run, &value));
  CLOSE(value, 100.0, 0.0);
  OK(rustscape_simulation_run(run, NULL));
  OK(rustscape_simulation_value(run, "level", NULL, &value));
  CHECK(value == first);
  OK(rustscape_snapshot_release(half));
  OK(rustscape_simulation_release(run));
}

/* An input that needs its rate of change, first as a ramp, then as t^2 mV. */
static int32_t square(void *user, double time, double *result) {
  (void)user;
  *result = 1000.0 * time * time;
  return 0;
}

static int32_t twice(void *user, double time, double *result) {
  (void)user;
  *result = 2000.0 * time;
  return 0;
}

static void rates(void) {
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  rustscape_compile_options choices;
  rustscape_input_function function;
  rustscape_options options = precise(1.0);
  const char *name = "u", *kind = "supplied";
  double value = 0.0;
  OK(rustscape_project_from_text("slope.scape", SLOPE, &project));
  OK(rustscape_project_model(project, NULL, NULL, NULL, 0, &model));
  OK(rustscape_compile_options_init(&choices, sizeof choices));
  choices.input_derivative_names = &name;
  choices.input_derivative_values = &kind;
  choices.input_derivative_count = 1;
  OK(rustscape_model_compile(model, &choices, &compiled));
  OK(rustscape_compiled_simulate(compiled, &options, &run));
  OK(rustscape_simulation_set_ramp(run, "u", 1.0, 2000.0, "mV"));
  OK(rustscape_simulation_advance_to(run, 0.5, NULL));
  OK(rustscape_simulation_value(run, "y", NULL, &value));
  CLOSE(value, 2.0, 1e-9);
  OK(rustscape_input_function_init(&function, sizeof function));
  function.value = square;
  function.rate = twice;
  function.continuous = 1;
  function.unit = "mV";
  OK(rustscape_simulation_set_input_function(run, "u", &function));
  OK(rustscape_simulation_run(run, NULL));
  OK(rustscape_simulation_value(run, "y", NULL, &value));
  CLOSE(value, 2.0, 1e-9);
  OK(rustscape_simulation_release(run));
  OK(rustscape_compiled_release(compiled));
  OK(rustscape_model_release(model));
  OK(rustscape_project_release(project));
}

static void recorded_values(void) {
  rustscape_simulation *run = tank(200.0);
  rustscape_results *results = NULL, *later = NULL;
  rustscape_channels *columns = NULL;
  rustscape_channel channel = {.size = sizeof channel};
  const double *times = NULL, *levels = NULL, *again = NULL;
  double copy[4096];
  size_t rows = 0, count = 0, index;
  const char *name = NULL;
  char line[256] = "";
  FILE *file;
  OK(rustscape_simulation_set(run, "inflow", 0.01, NULL));
  OK(rustscape_simulation_advance_to(run, 100.0, NULL));
  OK(rustscape_simulation_results(run, &results));
  OK(rustscape_results_model(results, &name));
  CHECK(strcmp(name, "tank") == 0);
  OK(rustscape_results_count(results, &rows));
  CHECK(rows > 10);
  OK(rustscape_results_times(results, &times, &count));
  CHECK(count == rows);
  OK(rustscape_results_column(results, "level", &levels, &count));
  CHECK(count == rows);
  /* The same memory each time, so nothing is copied. */
  OK(rustscape_results_column(results, "level", &again, &count));
  CHECK(levels == again);

  /* Results stay when the simulation goes on, and when it is gone. */
  OK(rustscape_simulation_run(run, NULL));
  OK(rustscape_simulation_results(run, &later));
  OK(rustscape_results_count(later, &count));
  CHECK(count > rows);
  OK(rustscape_results_release(later));
  OK(rustscape_simulation_release(run));
  CLOSE(times[rows - 1], 100.0, 0.0);
  for (index = 0; index < rows; ++index) {
    CLOSE(levels[index], level(0.01, DRAIN, times[index]), 1e-7);
  }

  OK(rustscape_results_values(results, "level", "mm", NULL, 0, &count));
  CHECK(count == rows && rows <= 4096);
  OK(rustscape_results_values(results, "level", "mm", copy, 4096, &count));
  CLOSE(copy[rows - 1], 1000.0 * levels[rows - 1], 1e-9);
  REFUSED(rustscape_results_values(results, "level", NULL, copy, rows - 1, &count),
          "there is room for");
  OK(rustscape_results_columns(results, &columns));
  OK(rustscape_channels_count(columns, &count));
  CHECK(count == 2); /* derivatives are recorded only if they are named */
  for (index = 0; index < count; ++index) {
    OK(rustscape_channels_get(columns, index, &channel));
    OK(rustscape_results_column_at(results, index, &again, &rows));
    CHECK((strcmp(channel.name, "level") == 0) == (again == levels));
  }
  OK(rustscape_channels_release(columns));

  OK(rustscape_results_save(results, "saved.csv", RUSTSCAPE_UNITS_SI));
  file = fopen("saved.csv", "r");
  CHECK(file != NULL && fgets(line, sizeof line, file) != NULL);
  CHECK(strncmp(line, "time [s],", 9) == 0 && strstr(line, "level [m]") != NULL);
  if (file != NULL) {
    fclose(file);
  }
  remove("saved.csv");
  OK(rustscape_results_save(results, "saved.parquet", RUSTSCAPE_UNITS_DECLARED));
  file = fopen("saved.parquet", "rb");
  CHECK(file != NULL && fread(line, 1, 4, file) == 4 && memcmp(line, "PAR1", 4) == 0);
  if (file != NULL) {
    fclose(file);
  }
  remove("saved.parquet");
  WRONG_MODEL(rustscape_results_save(results, "saved.txt", RUSTSCAPE_UNITS_SI), "must end in");
  OK(rustscape_results_release(results));
}

static void recording_options(void) {
  rustscape_compiled *compiled = compile("tank.scape", TANK, NULL);
  rustscape_simulation *run = NULL;
  rustscape_results *results = NULL;
  rustscape_options options = precise(10.0);
  const char *wanted[] = {"level", "inflow"}, *unwanted = "inflow";
  const double *times = NULL;
  size_t count = 0;
  options.record = wanted;
  options.record_count = 2;
  options.without = &unwanted;
  options.without_count = 1;
  options.interval = 2.5;
  options.method = "trapezoidal";
  options.max_step = 0.1;
  OK(rustscape_compiled_simulate(compiled, &options, &run));
  OK(rustscape_simulation_run(run, NULL));
  OK(rustscape_simulation_results(run, &results));
  OK(rustscape_results_times(results, &times, &count));
  CHECK(count == 5 && times[1] == 2.5 && times[4] == 10.0);
  OK(rustscape_results_column(results, "level", &times, &count));
  WRONG_MODEL(rustscape_results_column(results, "inflow", &times, &count), "inflow");
  OK(rustscape_results_release(results));
  OK(rustscape_simulation_release(run));

  /* Older values are in a file, from where they can only be copied. */
  options.interval = 0.0;
  options.max_step = 0.01;
  options.memory_limit = 1000;
  OK(rustscape_compiled_simulate(compiled, &options, &run));
  OK(rustscape_simulation_run(run, NULL));
  OK(rustscape_simulation_results(run, &results));
  WRONG_MODEL(rustscape_results_column(results, "level", &times, &count), "not-in-memory");
  OK(rustscape_results_values(results, "level", NULL, NULL, 0, &count));
  CHECK(count > 1000);
  OK(rustscape_results_release(results));
  OK(rustscape_simulation_release(run));

  options.method = "euler";
  WRONG_MODEL(rustscape_compiled_simulate(compiled, &options, &run), "no method `euler`");
  CHECK(run == NULL);
  options.method = NULL;
  options.events = 1;
  WRONG_MODEL(rustscape_compiled_simulate(compiled, &options, &run), "invalid-setting");
  OK(rustscape_compiled_simulate(compiled, NULL, &run));
  OK(rustscape_simulation_release(run));
  OK(rustscape_compiled_release(compiled));
}

static void modes_and_events(void) {
  rustscape_compiled *compiled = compile("lamp.scape", LAMP, NULL);
  rustscape_options options = precise(2.0);
  rustscape_simulation *run = NULL;
  rustscape_results *results = NULL;
  rustscape_names *names = NULL;
  rustscape_channels *columns = NULL;
  rustscape_channel channel = {.size = sizeof channel};
  rustscape_mode_change change = {.size = sizeof change};
  const double *light = NULL, *times = NULL;
  const char *name = NULL;
  size_t count = 0, before = 0, after = 0, index;
  OK(rustscape_compiled_simulate(compiled, &options, &run));
  OK(rustscape_simulation_run(run, NULL));
  OK(rustscape_simulation_results(run, &results));
  OK(rustscape_results_mode_change_count(results, &count));
  CHECK(count == 2);
  OK(rustscape_results_mode_change(results, 0, &change));
  CHECK(change.from == NULL && strcmp(change.to, "off") == 0 && change.time == 0.0);
  OK(rustscape_results_mode_change(results, 1, &change));
  CHECK(change.from != NULL && strcmp(change.from, "off") == 0);
  CHECK(strcmp(change.to, "lit") == 0);
  CLOSE(change.time, 1.0, 1e-9);

  OK(rustscape_results_modes(results, change.chart, &names));
  OK(rustscape_names_count(names, &count));
  OK(rustscape_names_get(names, 1, &name));
  CHECK(count == 2 && strcmp(name, "lit") == 0);
  OK(rustscape_names_release(names));
  OK(rustscape_results_modes(results, "light", &names));
  CHECK(names == NULL);
  OK(rustscape_results_columns(results, &columns));
  OK(rustscape_channels_count(columns, &count));
  for (index = 0; index < count; ++index) {
    OK(rustscape_channels_get(columns, index, &channel));
  }
  OK(rustscape_channels_release(columns));

  OK(rustscape_results_event_count(results, &count));
  CHECK(count == 1);
  OK(rustscape_results_event(results, 0, &before, &after));
  OK(rustscape_results_column(results, "light", &light, &count));
  OK(rustscape_results_times(results, &times, &count));
  CHECK(before < after && after < count);
  CHECK(times[before] == times[after]);
  CHECK(light[before] == 0.0 && light[after] == 60.0);
  OK(rustscape_results_release(results));
  OK(rustscape_simulation_release(run));
  OK(rustscape_compiled_release(compiled));
}

static void errors_have_all_parts(void) {
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_error *error = NULL;
  rustscape_error_info info = {.size = sizeof info};
  rustscape_messages *messages = NULL;
  rustscape_message message = {.size = sizeof message};
  rustscape_place place = {.size = sizeof place};
  size_t count = 0;
  OK(rustscape_project_from_text("wrong.scape", WRONG, &project));
  WRONG_MODEL(rustscape_project_model(project, NULL, NULL, NULL, 0, &model), "v == R;");
  OK(rustscape_last_error(&error));
  /* Later calls and errors do not change this one. */
  REFUSED(rustscape_model_release((rustscape_model *)error), "another kind");
  OK(rustscape_project_release(project));
  OK(rustscape_error_get(error, &info));
  CHECK(strcmp(info.code, "unit-mismatch") == 0);
  CHECK(strstr(info.message, "V") != NULL && strstr(info.text, info.message) != NULL);
  CHECK(info.file != NULL && strcmp(info.file, "wrong.scape") == 0);
  CHECK(info.line == 9 && info.column >= 5 && info.column <= 11);
  CHECK(isnan(info.time) && info.has_original == 0 && info.original == NULL);

  OK(rustscape_error_messages(error, &messages));
  OK(rustscape_messages_count(messages, &count));
  CHECK(count >= 1);
  OK(rustscape_messages_get(messages, 0, &message));
  CHECK(message.severity == RUSTSCAPE_SEVERITY_ERROR);
  CHECK(strcmp(message.code, "unit-mismatch") == 0 && message.place_count >= 1);
  CHECK(message.excerpt != NULL && strstr(message.excerpt, "v == R;") != NULL);
  OK(rustscape_messages_place(messages, 0, 0, &place));
  CHECK(strcmp(place.file, "wrong.scape") == 0 && place.line == 9);
  OK(rustscape_messages_release(messages));
  OK(rustscape_error_release(error));

  rustscape_clear_last_error();
  CHECK(strcmp(rustscape_last_error_text(), "") == 0);
  OK(rustscape_last_error(&error));
  CHECK(error == NULL);
}

static void energy_and_summary(void) {
  rustscape_compiled *compiled = compile("circuit.scape", CIRCUIT, NULL);
  rustscape_options options = precise(0.01);
  rustscape_simulation *run = NULL;
  rustscape_energy *energy = NULL;
  rustscape_summary *summary = NULL;
  rustscape_messages *messages = NULL;
  rustscape_energy_account account = {.size = sizeof account};
  rustscape_work work = {.size = sizeof work};
  rustscape_event_source source = {.size = sizeof source};
  const char *text = NULL;
  size_t count = 0, index, found = 0;
  /* Ten time constants, after which the capacitor has C*V^2/2. */
  const double stored = 0.5e-6 * 25.0 * pow(1.0 - exp(-10.0), 2.0);
  options.energy = 1;
  OK(rustscape_compiled_simulate(compiled, &options, &run));
  OK(rustscape_simulation_run(run, NULL));
  OK(rustscape_simulation_energy(run, &energy));
  OK(rustscape_energy_count(energy, &count));
  for (index = 0; index < count; ++index) {
    OK(rustscape_energy_get(energy, index, &account));
    if (strcmp(account.component, "store") == 0) {
      ++found;
      CLOSE(account.stored, stored, 1e-11);
      CHECK(account.resolved == 1);
    } else if (strcmp(account.component, "series") == 0) {
      ++found;
      CLOSE(account.dissipated, 12.5e-6 * (1.0 - exp(-20.0)), 1e-11);
    }
  }
  CHECK(found == 2);
  OK(rustscape_energy_total(energy, &account));
  CLOSE(account.supplied, 25e-6 * (1.0 - exp(-10.0)), 1e-11);
  OK(rustscape_energy_text(energy, &text));
  CHECK(strstr(text, "dissipated") != NULL);
  OK(rustscape_energy_release(energy));

  OK(rustscape_simulation_summary(run, &summary));
  OK(rustscape_summary_get(summary, &work));
  CHECK(work.time == 0.01 && work.steps > 10 && work.newton_iterations > 0);
  OK(rustscape_summary_source_count(summary, &count));
  CHECK(count == 0);
  REFUSED(rustscape_summary_source(summary, 0, &source), "there are 0");
  OK(rustscape_summary_text(summary, &text));
  CHECK(strstr(text, "steps") != NULL);
  OK(rustscape_summary_release(summary));
  OK(rustscape_simulation_warnings(run, &messages));
  OK(rustscape_messages_release(messages));
  OK(rustscape_simulation_release(run));

  OK(rustscape_compiled_simulate(compiled, NULL, &run));
  WRONG_MODEL(rustscape_simulation_energy(run, &energy), "no energy accounts");
  OK(rustscape_simulation_release(run));
  OK(rustscape_compiled_release(compiled));
}

static void points(void) {
  rustscape_simulation *run = tank(200.0), *rest = NULL;
  rustscape_point *report = NULL;
  rustscape_equation equation = {.size = sizeof equation};
  rustscape_quantity rate = {.size = sizeof rate};
  rustscape_trim_request request;
  rustscape_unknowns unknowns;
  const char *fixed = "level", *unknown = "inflow";
  const double half = 0.5, lowest = 0.0, highest = 0.004;
  double value = 0.0;
  size_t count = 0;
  int32_t satisfied = 0;
  OK(rustscape_simulation_set(run, "inflow", 0.02, NULL));
  OK(rustscape_simulation_operating_point(run, &rest, &report));
  OK(rustscape_simulation_value(rest, "level", NULL, &value));
  CLOSE(value, 0.02 * DRAIN, 1e-9);
  OK(rustscape_point_is_satisfied(report, &satisfied));
  CHECK(satisfied == 1);
  OK(rustscape_point_equation_count(report, &count));
  CHECK(count >= 1);
  OK(rustscape_point_equation(report, 0, &equation));
  CHECK(equation.satisfied == 1 && strstr(equation.text, "level") != NULL);
  OK(rustscape_point_rate_count(report, &count));
  CHECK(count == 1);
  OK(rustscape_point_rate(report, 0, &rate));
  CHECK(strcmp(rate.name, "level") == 0);
  CLOSE(rate.value, 0.0, 1e-12);
  OK(rustscape_point_release(report));
  /* It stays at rest. */
  OK(rustscape_simulation_advance_by(rest, 10.0, NULL));
  OK(rustscape_simulation_value(rest, "level", NULL, &value));
  CLOSE(value, 0.02 * DRAIN, 1e-9);
  OK(rustscape_simulation_release(rest));

  OK(rustscape_unknowns_init(&unknowns, sizeof unknowns));
  unknowns.names = &unknown;
  unknowns.count = 1;
  OK(rustscape_trim_request_init(&request, sizeof request));
  request.fixed_names = &fixed;
  request.fixed_values = &half;
  request.fixed_count = 1;
  request.free = &unknowns;
  OK(rustscape_simulation_trim(run, &request, &rest, NULL));
  OK(rustscape_simulation_value(rest, "inflow", "l/s", &value));
  CLOSE(value, 5.0, 1e-9);
  OK(rustscape_simulation_release(rest));
  unknowns.lower = &lowest;
  unknowns.upper = &highest;
  WRONG_MODEL(rustscape_simulation_trim(run, &request, &rest, &report), "");
  CHECK(rest == NULL && report == NULL);
  OK(rustscape_simulation_release(run));
}

static void linear_models(void) {
  rustscape_simulation *run = tank(200.0), *rest = NULL;
  rustscape_linear *linear = NULL;
  rustscape_state_space *space = NULL;
  rustscape_channels *list = NULL;
  rustscape_channel channel = {.size = sizeof channel};
  rustscape_matrix matrix = {.size = sizeof matrix};
  rustscape_messages *messages = NULL;
  const char *input = "inflow", *output = "level";
  const double corner = 1.0 / (2.0 * PI * AREA * DRAIN);
  const double expected[] = {-1.0 / (AREA * DRAIN), 1.0 / AREA, 1.0, 0.0};
  double frequencies[2], real[2], imaginary[2], gain[2], phase[2], many[64];
  size_t count = 0;
  int32_t which;
  OK(rustscape_simulation_operating_point(run, &rest, NULL));
  OK(rustscape_simulation_linearise(rest, &input, 1, &output, 1, &linear));
  OK(rustscape_simulation_release(rest));
  OK(rustscape_simulation_release(run));
  OK(rustscape_linear_poles(linear, NULL, NULL, 0, &count));
  CHECK(count == 1);
  OK(rustscape_linear_poles(linear, real, imaginary, 2, &count));
  CLOSE(real[0], -0.005, 1e-14);
  CLOSE(imaginary[0], 0.0, 0.0);
  OK(rustscape_linear_zeros(linear, output, input, real, imaginary, 2, &count));
  CHECK(count == 0);
  frequencies[0] = 0.0;
  frequencies[1] = corner;
  OK(rustscape_linear_frequency_response(linear, output, input, frequencies, 2, real, imaginary,
                                         gain, phase));
  CLOSE(real[0], DRAIN, 1e-9);
  CLOSE(imaginary[0], 0.0, 1e-12);
  CLOSE(real[1], 0.5 * DRAIN, 1e-9);
  CLOSE(imaginary[1], -0.5 * DRAIN, 1e-9);
  CLOSE(gain[1], 20.0 * log10(DRAIN / sqrt(2.0)), 1e-9);
  CLOSE(phase[1], -45.0, 1e-9);
  OK(rustscape_linear_frequency_response(linear, output, input, frequencies, 2, NULL, NULL, gain,
                                         NULL));
  WRONG_MODEL(rustscape_linear_zeros(linear, "area", input, real, imaginary, 2, &count),
              "unknown-name");

  OK(rustscape_linear_state_space(linear, &space));
  for (which = RUSTSCAPE_STATE_MATRIX_A; which <= RUSTSCAPE_STATE_MATRIX_D; ++which) {
    OK(rustscape_state_space_matrix(space, which, &matrix));
    CHECK(matrix.rows == 1 && matrix.columns == 1);
    CLOSE(matrix.values[0], expected[which], 1e-12);
  }
  OK(rustscape_state_space_states(space, &list));
  OK(rustscape_channels_get(list, 0, &channel));
  CHECK(strcmp(channel.name, "level") == 0);
  OK(rustscape_channels_release(list));
  OK(rustscape_state_space_inputs(space, &list));
  OK(rustscape_channels_get(list, 0, &channel));
  CHECK(strcmp(channel.name, "inflow") == 0);
  OK(rustscape_channels_release(list));
  OK(rustscape_state_space_outputs(space, &list));
  OK(rustscape_channels_count(list, &count));
  CHECK(count == 1);
  OK(rustscape_channels_release(list));
  OK(rustscape_state_space_release(space));
  OK(rustscape_linear_warnings(linear, &messages));
  OK(rustscape_messages_count(messages, &count));
  CHECK(count == 0);
  OK(rustscape_messages_release(messages));
  OK(rustscape_linear_release(linear));

  OK(rustscape_logarithmic(1.0, 100.0, 2, many, 64, &count));
  CHECK(count == 5);
  CLOSE(many[1], sqrt(10.0), 1e-12);
  CLOSE(many[4], 100.0, 1e-12);
  REFUSED(rustscape_logarithmic(0.0, 100.0, 2, many, 64, &count), "no frequencies");
  REFUSED(rustscape_logarithmic(1.0, 1e300, 4000000000u, many, 64, &count), "too many frequencies");
}

static int32_t count_samples(void *user, size_t finished, size_t count) {
  size_t *calls = user;
  ++*calls;
  CHECK(finished == *calls && count == 4);
  return 0;
}

static int32_t stop_soon(void *user, size_t finished, size_t count) {
  (void)user;
  (void)finished;
  (void)count;
  return 1;
}

static void studies(void) {
  rustscape_simulation *run = tank(200.0);
  rustscape_design *design = NULL;
  rustscape_samples *samples = NULL;
  rustscape_sample sample = {.size = sizeof sample};
  rustscape_sweep_options options;
  rustscape_results *results = NULL;
  rustscape_error *error = NULL;
  rustscape_error_info info = {.size = sizeof info};
  rustscape_canceller *canceller = NULL;
  const char *names[] = {"drain", "inflow"}, *output = "level";
  const double drains[] = {0.0, 50.0}, inflows[] = {0.01, 0.02};
  const double *axes[] = {drains, inflows};
  const double *times = NULL;
  const size_t counts[] = {2, 2};
  double row[2];
  size_t count = 0, calls = 0, index;
  OK(rustscape_design_grid(names, axes, counts, 2, &design));
  OK(rustscape_design_count(design, &count));
  CHECK(count == 4);
  OK(rustscape_design_sample(design, 1, row, 2, &count));
  CHECK(row[0] == 0.0 && row[1] == 0.02);
  REFUSED(rustscape_design_sample(design, 4, row, 2, &count), "no sample 4");

  OK(rustscape_sweep_options_init(&options, sizeof options));
  options.threads = 2;
  options.keep = 1;
  options.progress = count_samples;
  options.user = &calls;
  OK(rustscape_simulation_sweep(run, design, &output, 1, &options, &samples));
  CHECK(calls == 4);
  OK(rustscape_samples_count(samples, &count));
  CHECK(count == 4);
  for (index = 0; index < count; ++index) {
    OK(rustscape_samples_get(samples, index, &sample));
    CHECK(sample.value_count == 2 && sample.values[1] == inflows[index % 2]);
    OK(rustscape_samples_error(samples, index, &error));
    OK(rustscape_samples_results(samples, index, &results));
    if (index < 2) {
      /* A drain without resistance divides by zero. */
      CHECK(sample.outcome == RUSTSCAPE_SAMPLE_OUTCOME_FAILED && sample.output_count == 0);
      CHECK(error != NULL && results == NULL);
      OK(rustscape_error_get(error, &info));
      CHECK(strlen(info.code) > 0);
      OK(rustscape_error_release(error));
    } else {
      CHECK(sample.outcome == RUSTSCAPE_SAMPLE_OUTCOME_DONE && error == NULL);
      CLOSE(sample.outputs[0], level(inflows[index % 2], 50.0, 200.0), 1e-7);
      OK(rustscape_results_times(results, &times, &calls));
      CHECK(times[calls - 1] == 200.0);
      OK(rustscape_results_release(results));
    }
  }
  OK(rustscape_samples_release(samples));

  /* A study can be stopped from its progress function and from outside. */
  options.threads = 1;
  options.progress = stop_soon;
  OK(rustscape_simulation_sweep(run, design, &output, 1, &options, &samples));
  OK(rustscape_samples_get(samples, 3, &sample));
  CHECK(sample.outcome == RUSTSCAPE_SAMPLE_OUTCOME_CANCELLED);
  OK(rustscape_samples_release(samples));
  options.progress = NULL;
  OK(rustscape_canceller_new(&canceller));
  OK(rustscape_canceller_cancel(canceller));
  options.canceller = canceller;
  OK(rustscape_simulation_sweep(run, design, &output, 1, &options, &samples));
  OK(rustscape_samples_get(samples, 0, &sample));
  CHECK(sample.outcome == RUSTSCAPE_SAMPLE_OUTCOME_CANCELLED);
  OK(rustscape_samples_release(samples));
  OK(rustscape_canceller_release(canceller));
  OK(rustscape_simulation_canceller(run, &canceller));
  options.canceller = canceller;
  REFUSED(rustscape_simulation_sweep(run, design, &output, 1, &options, &samples),
          "rustscape_canceller_new");
  OK(rustscape_canceller_release(canceller));
  OK(rustscape_design_release(design));
  OK(rustscape_simulation_release(run));
}

/* The level of the leaky tank from 0 with the time constant A*R. */
static double filled(double start, double resistance, double time) {
  const double rest = 0.01 * resistance;
  return rest + (start - rest) * exp(-time / (2.0 * resistance));
}

static void watching(void) {
  const char *shown = "level";
  const double times[] = {1.0}, values[] = {2.0};
  const double *numbers = NULL;
  const char *text = NULL;
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  rustscape_watch *watch = NULL;
  rustscape_channels *variables = NULL;
  rustscape_picture *picture = NULL;
  rustscape_input_changes *changes = NULL;
  rustscape_input_change change = {.size = sizeof change};
  rustscape_moment moment = {.size = sizeof moment};
  rustscape_watch_options options;
  double pace = 1.0;
  int32_t done = 1, flag = 0, progress = -1;
  size_t count = 0;
  OK(rustscape_project_from_text("leaky.scape", LEAKY, &project));
  OK(rustscape_project_model(project, NULL, NULL, NULL, 0, &model));
  OK(rustscape_model_compile(model, NULL, &compiled));
  OK(rustscape_compiled_simulate(compiled, NULL, &run));
  OK(rustscape_watch_options_init(&options, sizeof options));
  CHECK(options.rate == 60.0 && options.pace == 0.0 && options.paused == 0);
  options.variables = &shown;
  options.variable_count = 1;
  options.paused = 1;
  OK(rustscape_simulation_watch(run, &options, &watch));
  OK(rustscape_watch_variables(watch, &variables));
  OK(rustscape_channels_count(variables, &count));
  CHECK(count == 1);
  OK(rustscape_channels_release(variables));
  OK(rustscape_watch_latest(watch, &picture));
  CHECK(picture == NULL);
  OK(rustscape_simulation_advance_for(run, 5.0, 0.01, &done, &progress));
  CHECK(done == 0 && progress == -1);
  OK(rustscape_watch_wait(watch, 0.0, &picture));
  OK(rustscape_picture_moment(picture, &moment));
  CHECK(moment.time == 0.0 && moment.state == RUSTSCAPE_RUN_STATE_PAUSED && moment.number == 1);
  OK(rustscape_picture_places(picture, &numbers, &count));
  CHECK(count == 0);
  OK(rustscape_picture_release(picture));
  OK(rustscape_watch_is_paused(watch, &flag));
  CHECK(flag == 1);
  OK(rustscape_watch_set_pace(watch, 1000.0));
  OK(rustscape_watch_pace(watch, &pace));
  CHECK(pace == 1000.0);
  OK(rustscape_watch_set_pace(watch, 0.0));
  OK(rustscape_watch_resume(watch));
  while (!done) {
    OK(rustscape_simulation_advance_for(run, 5.0, 0.0, &done, &progress));
  }
  CHECK(progress == RUSTSCAPE_PROGRESS_REACHED);
  OK(rustscape_watch_latest(watch, &picture));
  OK(rustscape_picture_moment(picture, &moment));
  CHECK(moment.time == 5.0 && moment.state == RUSTSCAPE_RUN_STATE_RESTING);
  OK(rustscape_picture_values(picture, &numbers, &count));
  OK(rustscape_simulation_value(run, "level", NULL, &pace));
  CHECK(count == 1 && numbers[0] == pace);
  OK(rustscape_picture_release(picture));
  WRONG_MODEL(rustscape_watch_set(watch, "nothing", 1.0, NULL), "nothing");

  OK(rustscape_simulation_changes(run, &changes));
  OK(rustscape_input_changes_count(changes, &count));
  CHECK(count == 0);
  OK(rustscape_input_changes_release(changes));
  OK(rustscape_input_changes_new(times, &shown, values, 1, &changes));
  OK(rustscape_input_changes_text(changes, &text));
  CHECK(strcmp(text, "time,value,name\n1.0,2.0,level\n") == 0);
  OK(rustscape_input_changes_get(changes, 0, &change));
  CHECK(change.time == 1.0 && change.value == 2.0 && strcmp(change.name, "level") == 0);
  REFUSED(rustscape_input_changes_get(changes, 1, &change), "index 1");
  WRONG_MODEL(rustscape_simulation_repeat(run, changes), "level");
  OK(rustscape_input_changes_release(changes));

  OK(rustscape_simulation_release(run));
  OK(rustscape_watch_is_over(watch, &flag));
  CHECK(flag == 1);
  OK(rustscape_watch_release(watch));
  OK(rustscape_compiled_release(compiled));
  OK(rustscape_model_release(model));
  OK(rustscape_project_release(project));
}

static void faults_of_parts(void) {
  const char *chosen = "leak(from = call)";
  const char *name = NULL, *value = NULL, *text = NULL;
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  rustscape_faults *faults = NULL;
  rustscape_fault fault = {.size = sizeof fault};
  rustscape_fault_changes *changes = NULL;
  rustscape_fault_change change = {.size = sizeof change};
  rustscape_options options;
  double level = 0.0;
  size_t count = 0;
  OK(rustscape_project_from_text("leaky.scape", LEAKY, &project));
  REFUSED(rustscape_project_model_with_faults(project, NULL, NULL, NULL, 0, &text, 1, &model),
          "faults");
  text = "leek";
  WRONG_MODEL(rustscape_project_model_with_faults(project, NULL, NULL, NULL, 0, &text, 1, &model),
              "did you mean `leak`?");
  CHECK(model == NULL);
  OK(rustscape_project_model_with_faults(project, NULL, NULL, NULL, 0, &chosen, 1, &model));

  OK(rustscape_model_faults(model, &faults));
  OK(rustscape_faults_count(faults, &count));
  CHECK(count == 2);
  OK(rustscape_faults_get(faults, 0, &fault));
  CHECK(strcmp(fault.name, "leak") == 0 && fault.grows == 0 && fault.parameter_count == 1);
  CHECK(strcmp(fault.description, "A crack beside the drain") == 0);
  OK(rustscape_faults_parameter(faults, 0, 0, &name, &value, &text));
  CHECK(strcmp(name, "factor") == 0 && strcmp(value, "0.5") == 0);
  CHECK(strcmp(text, "What is left of the resistance") == 0);
  REFUSED(rustscape_faults_parameter(faults, 0, 1, &name, &value, &text), "no parameter");
  REFUSED(rustscape_faults_get(faults, 2, &fault), "no fault with index 2");
  OK(rustscape_faults_release(faults));

  OK(rustscape_model_compile(model, NULL, &compiled));
  OK(rustscape_options_init(&options, sizeof options));
  options.stop = 300.0;
  options.rtol = 1e-9;
  options.atol = 1e-12;
  OK(rustscape_compiled_simulate(compiled, &options, &run));
  OK(rustscape_simulation_advance_to(run, 100.0, NULL));
  OK(rustscape_simulation_start_fault(run, "leak"));
  WRONG_MODEL(rustscape_simulation_start_fault(run, "wrong"), "wrong");
  OK(rustscape_simulation_advance_to(run, 200.0, NULL));
  OK(rustscape_simulation_end_fault(run, "leak"));
  OK(rustscape_simulation_run(run, NULL));
  OK(rustscape_simulation_value(run, "level", NULL, &level));
  CLOSE(level, filled(filled(filled(0.0, 100.0, 100.0), 50.0, 100.0), 100.0, 100.0), 1e-7);
  OK(rustscape_simulation_fault_changes(run, &changes));
  OK(rustscape_fault_changes_count(changes, &count));
  CHECK(count == 2);
  OK(rustscape_fault_changes_get(changes, 1, &change));
  CHECK(strcmp(change.fault, "leak") == 0 && change.began == 0);
  CLOSE(change.time, 200.0, 1e-9);
  REFUSED(rustscape_fault_changes_get(changes, 2, &change), "index 2");
  OK(rustscape_fault_changes_release(changes));
  OK(rustscape_simulation_release(run));
  OK(rustscape_compiled_release(compiled));
  OK(rustscape_model_release(model));
  OK(rustscape_project_release(project));
}

static void studies_of_faults(void) {
  const char *cases[] = {"leak(from = 100 s, factor = 0.25)", "wrong(from = 5 s)", "leak"};
  const char *output = "max(level)", *text = NULL;
  rustscape_project *project = NULL;
  rustscape_fault_study study;
  rustscape_options options;
  rustscape_sweep_options sweep;
  rustscape_fault_table *table = NULL;
  rustscape_fault_case run = {.size = sizeof run};
  rustscape_channels *channels = NULL;
  rustscape_fault_changes *changes = NULL;
  rustscape_error *error = NULL;
  rustscape_results *results = NULL;
  size_t count = 0, calls = 0;
  OK(rustscape_project_from_text("leaky.scape", LEAKY, &project));
  OK(rustscape_fault_study_init(&study, sizeof study));
  OK(rustscape_options_init(&options, sizeof options));
  options.stop = 200.0;
  options.rtol = 1e-9;
  options.atol = 1e-12;
  OK(rustscape_sweep_options_init(&sweep, sizeof sweep));
  sweep.keep = 1;
  sweep.progress = count_samples;
  sweep.user = &calls;
  study.cases = cases;
  study.case_count = 3;
  OK(rustscape_project_fault_study(project, &study, NULL, &options, &sweep, &table));
  CHECK(calls == 4);
  OK(rustscape_fault_table_count(table, &count));
  CHECK(count == 4);
  OK(rustscape_fault_table_outputs(table, &channels));
  OK(rustscape_channels_count(channels, &count));
  CHECK(count == 1);
  OK(rustscape_channels_release(channels));
  OK(rustscape_fault_table_get(table, 0, &run));
  CHECK(run.faults[0] == '\0' && isnan(run.began) && run.value_count == 1);
  CLOSE(run.values[0], filled(0.0, 100.0, 200.0), 1e-7);
  OK(rustscape_fault_table_get(table, 1, &run));
  CHECK(strcmp(run.faults, cases[0]) == 0 && isnan(run.ended));
  CLOSE(run.began, 100.0, 1e-9);
  CLOSE(run.values[0], filled(filled(0.0, 100.0, 100.0), 25.0, 100.0), 1e-7);
  OK(rustscape_fault_table_changes(table, 1, &changes));
  OK(rustscape_fault_changes_count(changes, &count));
  CHECK(count == 1);
  OK(rustscape_fault_changes_release(changes));
  OK(rustscape_fault_table_error(table, 1, &error));
  OK(rustscape_fault_table_results(table, 1, &results));
  CHECK(error == NULL && results != NULL);
  OK(rustscape_results_release(results));
  /* The failure of one run leaves the others. */
  OK(rustscape_fault_table_get(table, 2, &run));
  CHECK(run.outcome == RUSTSCAPE_SAMPLE_OUTCOME_FAILED && run.value_count == 0);
  OK(rustscape_fault_table_error(table, 2, &error));
  CHECK(error != NULL);
  OK(rustscape_error_release(error));
  OK(rustscape_fault_table_get(table, 3, &run));
  CLOSE(run.values[0], filled(0.0, 50.0, 200.0), 1e-7);
  OK(rustscape_fault_table_csv(table, RUSTSCAPE_UNITS_SI, &text));
  CHECK(strncmp(text, "fault,began [s],", 16) == 0);
  OK(rustscape_fault_table_json(table, RUSTSCAPE_UNITS_DECLARED, &text));
  CHECK(text[0] == '{' && strstr(text, "\"cm\"") != NULL);
  OK(rustscape_fault_table_text(table, RUSTSCAPE_UNITS_DECLARED, &text));
  CHECK(strstr(text, "(none)") != NULL);
  REFUSED(rustscape_fault_table_text(table, 7, &text), "rustscape_units");
  REFUSED(rustscape_fault_table_get(table, 4, &run), "index 4");
  OK(rustscape_fault_table_release(table));

  /* The highest level is that at the end, and mistakes end the study. */
  study.outputs = &output;
  study.output_count = 1;
  study.case_count = 1;
  OK(rustscape_project_fault_study(project, &study, NULL, &options, NULL, &table));
  OK(rustscape_fault_table_get(table, 0, &run));
  CLOSE(run.values[0], filled(0.0, 100.0, 200.0), 1e-7);
  OK(rustscape_fault_table_release(table));
  cases[0] = "burst";
  WRONG_MODEL(rustscape_project_fault_study(project, &study, NULL, &options, NULL, &table),
              "`burst`");
  CHECK(table == NULL);
  OK(rustscape_project_release(project));
}

static void designs(void) {
  rustscape_simulation *run = tank(100.0);
  rustscape_design *design = NULL, *same = NULL;
  rustscape_samples *samples = NULL;
  rustscape_sample sample = {.size = sizeof sample};
  const char *names[] = {"drain", "inflow"}, *output = "level";
  const double rows[] = {80.0, 0.01, 40.0, 0.03};
  const rustscape_distribution shapes[] = {
      {RUSTSCAPE_DISTRIBUTION_KIND_UNIFORM, 0.0, 0.0, 50.0, 150.0},
      {RUSTSCAPE_DISTRIBUTION_KIND_LOG_NORMAL, 0.01, 0.1, 0.005, INFINITY},
  };
  double first[2], second[2], sum = 0.0;
  size_t count = 0, index;
  OK(rustscape_design_list(names, 2, rows, 2, &design));
  OK(rustscape_simulation_sweep(run, design, &output, 1, NULL, &samples));
  for (index = 0; index < 2; ++index) {
    OK(rustscape_samples_get(samples, index, &sample));
    CLOSE(sample.outputs[0], level(rows[2 * index + 1], rows[2 * index], 100.0), 1e-7);
  }
  OK(rustscape_samples_release(samples));
  OK(rustscape_design_release(design));

  OK(rustscape_design_random(7, 1000, names, shapes, 2, &design));
  OK(rustscape_design_random(7, 1000, names, shapes, 2, &same));
  for (index = 0; index < 1000; ++index) {
    OK(rustscape_design_sample(design, index, first, 2, &count));
    OK(rustscape_design_sample(same, index, second, 2, &count));
    CHECK(count == 2 && memcmp(first, second, sizeof first) == 0);
    CHECK(first[0] >= 50.0 && first[0] <= 150.0 && first[1] >= 0.005);
    sum += first[0];
  }
  /* The mean of 1000 values has a deviation of 100/sqrt(12*1000), about 0.9. */
  CLOSE(sum / 1000.0, 100.0, 5.0);
  OK(rustscape_design_release(design));
  OK(rustscape_design_release(same));
  OK(rustscape_simulation_release(run));
}

static void slopes(void) {
  rustscape_simulation *run = tank(200.0);
  rustscape_sensitivities *found = NULL;
  rustscape_matrix matrix = {.size = sizeof matrix};
  rustscape_channels *list = NULL;
  rustscape_messages *messages = NULL;
  const char *output = "level", *parameters[] = {"drain", "inflow"};
  const double times[] = {50.0, 200.0};
  double column[2];
  size_t count = 0, k;
  OK(rustscape_simulation_set(run, "inflow", 0.01, NULL));
  OK(rustscape_simulation_sensitivities(run, &output, 1, parameters, 2, times, 2, &found));
  OK(rustscape_sensitivities_values(found, &matrix));
  CHECK(matrix.rows == 2 && matrix.columns == 1);
  for (k = 0; k < 2; ++k) {
    const double part = times[k] / (AREA * DRAIN), rest = exp(-part);
    OK(rustscape_sensitivities_values(found, &matrix));
    CLOSE(matrix.values[k], level(0.01, DRAIN, times[k]), 1e-7);
    OK(rustscape_sensitivities_slopes(found, k, &matrix));
    CHECK(matrix.rows == 1 && matrix.columns == 2);
    CLOSE(matrix.values[0], 0.01 * (1.0 - rest - part * rest), 1e-8);
    CLOSE(matrix.values[1], DRAIN * (1.0 - rest), 1e-5);
    OK(rustscape_sensitivities_of(found, "level", "inflow", column, 2, &count));
    CHECK(count == 2 && column[k] == matrix.values[1]);
  }
  OK(rustscape_sensitivities_outputs(found, &list));
  OK(rustscape_channels_count(list, &count));
  CHECK(count == 1);
  OK(rustscape_channels_release(list));
  OK(rustscape_sensitivities_parameters(found, &list));
  OK(rustscape_channels_count(list, &count));
  CHECK(count == 2);
  OK(rustscape_channels_release(list));
  OK(rustscape_sensitivities_warnings(found, &messages));
  OK(rustscape_messages_release(messages));
  OK(rustscape_sensitivities_release(found));
  OK(rustscape_simulation_release(run));
}

static void fits(void) {
  /* Two runs with different inflows and a drain of 80 s/m^2. */
  rustscape_simulation *slow = tank(200.0), *fast = tank(200.0);
  rustscape_measurement measurements[3];
  rustscape_unknowns unknowns;
  rustscape_fit_options options;
  rustscape_fit *fit = NULL;
  rustscape_estimate estimate = {.size = sizeof estimate};
  rustscape_fit_outcome outcome = {.size = sizeof outcome};
  rustscape_residual residual = {.size = sizeof residual};
  rustscape_matrix matrix = {.size = sizeof matrix};
  rustscape_messages *messages = NULL;
  const char *unknown = "drain";
  const double guess = 120.0, lower = 10.0, upper = 500.0;
  const double times[] = {50.0, 100.0, 200.0};
  double few[3], many[3];
  size_t count = 0, k;
  for (k = 0; k < 3; ++k) {
    few[k] = level(0.01, 80.0, times[k]);
    many[k] = level(0.03, 80.0, times[k]);
  }
  OK(rustscape_simulation_set(slow, "inflow", 0.01, NULL));
  OK(rustscape_simulation_set(fast, "inflow", 0.03, NULL));
  for (k = 0; k < 3; ++k) {
    measurements[k] = (rustscape_measurement){slow, "level", times, few, 3, 0.001};
  }
  measurements[1] = (rustscape_measurement){fast, "level", times, many, 3, 0.001};
  measurements[2].count = 1;
  OK(rustscape_unknowns_init(&unknowns, sizeof unknowns));
  unknowns.names = &unknown;
  unknowns.guesses = &guess;
  unknowns.lower = &lower;
  unknowns.upper = &upper;
  unknowns.count = 1;
  OK(rustscape_fit_options_init(&options, sizeof options));
  CHECK(options.evaluations == 100 && options.tolerance == 1e-8 && options.confidence == 0.95);
  OK(rustscape_fit_run(measurements, 3, &unknowns, &options, &fit));
  OK(rustscape_fit_parameter_count(fit, &count));
  CHECK(count == 1);
  OK(rustscape_fit_parameter(fit, 0, &estimate));
  CHECK(strcmp(estimate.name, "drain") == 0 && estimate.is_at_bound == 0);
  CLOSE(estimate.value, 80.0, 1e-4);
  CHECK(estimate.lower <= estimate.value && estimate.value <= estimate.upper);
  OK(rustscape_fit_get(fit, &outcome));
  CHECK(outcome.converged == 1 && outcome.evaluations > 1);
  CLOSE(outcome.sum_of_squares, 0.0, 1e-6);
  OK(rustscape_fit_covariance(fit, &matrix));
  CHECK(matrix.rows == 1 && matrix.columns == 1);
  OK(rustscape_fit_residual_count(fit, &count));
  CHECK(count == 7);
  for (k = 0; k < count; ++k) {
    /* The index is that of the list above, although one run has two of them. */
    OK(rustscape_fit_residual(fit, k, &residual));
    CLOSE(residual.measured,
          level(residual.measurement == 1 ? 0.03 : 0.01, 80.0, residual.time), 1e-12);
  }
  OK(rustscape_fit_warnings(fit, &messages));
  OK(rustscape_messages_release(messages));
  OK(rustscape_fit_release(fit));
  OK(rustscape_simulation_release(slow));
  OK(rustscape_simulation_release(fast));
}

static void amplitudes(void) {
  const double size = 100.0 / hypot(2.0, PI), angle = -atan2(PI, 2.0);
  const char *theta = "theta", *adjustable = "L";
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  rustscape_results *results = NULL;
  rustscape_compile_options choices;
  rustscape_options options = precise(0.2);
  double values[4096], times[2] = {0.18, 0.1925}, waves[2] = {0.0, 0.0}, frequency = 0.0;
  size_t rows = 0, count = 0;
  int k;
  OK(rustscape_project_from_text("coil.scape", COIL, &project));
  OK(rustscape_project_model(project, NULL, NULL, NULL, 0, &model));
  OK(rustscape_compile_options_init(&choices, sizeof choices));
  CHECK(choices.phasor == 0.0 && choices.rotating == NULL && choices.rotating_count == 0);
  choices.adjustable = &adjustable;
  choices.adjustable_count = 1;
  OK(rustscape_hertz("0.05 kHz", &choices.phasor));
  CLOSE(choices.phasor, 50.0, 1e-12);
  choices.phasor = 50.0;
  choices.rotating = &theta;
  choices.rotating_count = 1;
  OK(rustscape_model_compile(model, &choices, &compiled));
  OK(rustscape_compiled_simulate(compiled, &options, &run));
  OK(rustscape_simulation_run(run, NULL));
  OK(rustscape_simulation_results(run, &results));
  OK(rustscape_results_phasor_frequency(results, &frequency));
  CHECK(frequency == 50.0);
  OK(rustscape_results_count(results, &rows));
  OK(rustscape_results_amplitude(results, "i", "mA", NULL, 0, &count));
  CHECK(count == rows && rows > 2 && rows <= 4096);
  OK(rustscape_results_amplitude(results, "i", "mA", values, 4096, &count));
  CLOSE(values[rows - 1], 1000.0 * size, 1e-3);
  OK(rustscape_results_phase(results, "i", values, 4096, &count));
  CLOSE(values[rows - 1], angle, 1e-7);
  OK(rustscape_results_waveform(results, "i", NULL, times, 2, waves));
  for (k = 0; k < 2; ++k) {
    CLOSE(waves[k], size * sin(100.0 * PI * times[k] + angle), 1e-5);
  }
  OK(rustscape_results_waveform(results, "i", NULL, NULL, 0, NULL));
  REFUSED(rustscape_results_waveform(results, "i", NULL, times, 2, NULL), "null");
  WRONG_MODEL(rustscape_results_amplitude(results, "i", "V", values, 4096, &count), "converted");
  REFUSED(rustscape_results_amplitude(results, "i", NULL, values, 1, &count),
          "there is room for");
  WRONG_MODEL(rustscape_results_phase(results, "none", values, 4096, &count), "none");
  OK(rustscape_results_release(results));
  OK(rustscape_simulation_release(run));
  OK(rustscape_compiled_release(compiled));

  /* A program that was made with version 1.0 has a smaller struct, after which
   * anything can follow. */
  choices.size = offsetof(rustscape_compile_options, phasor);
  OK(rustscape_model_compile(model, &choices, &compiled));
  OK(rustscape_compiled_simulate(compiled, &options, &run));
  OK(rustscape_simulation_start(run));
  OK(rustscape_simulation_results(run, &results));
  OK(rustscape_results_phasor_frequency(results, &frequency));
  CHECK(frequency == 0.0);
  OK(rustscape_results_release(results));
  OK(rustscape_simulation_release(run));
  OK(rustscape_compiled_release(compiled));
  OK(rustscape_compile_options_init(&choices, offsetof(rustscape_compile_options, phasor)));

  OK(rustscape_compile_options_init(&choices, sizeof choices));
  choices.rotating = &theta;
  choices.rotating_count = 1;
  WRONG_MODEL(rustscape_model_compile(model, &choices, &compiled), "only with `phasor`");
  choices.phasor = -50.0;
  WRONG_MODEL(rustscape_model_compile(model, &choices, &compiled), "frequency");
  WRONG_MODEL(rustscape_hertz("50 V", &frequency), "50 V");
  OK(rustscape_model_release(model));
  OK(rustscape_project_release(project));
}

static void views(void) {
  static const char *const plots[] = {"hinge.*"};
  static const char *const wrong[] = {"nothing"};
  char start[16] = "";
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  rustscape_options options;
  FILE *file;
  OK(rustscape_project_from_text("pendulum.scape", PENDULUM, &project));
  OK(rustscape_project_model(project, "pendulum", NULL, NULL, 0, &model));
  OK(rustscape_model_compile(model, NULL, &compiled));
  OK(rustscape_options_init(&options, sizeof options));
  options.stop = 0.1;
  OK(rustscape_compiled_simulate(compiled, &options, &run));
  WRONG_MODEL(rustscape_simulation_save_view(run, "view.html", NULL, 0, NULL), "recorded yet");
  OK(rustscape_simulation_run(run, NULL));
  OK(rustscape_simulation_save_view(run, "view.html", NULL, 0, NULL));
  OK(rustscape_simulation_save_view(run, "view.html", plots, 1, "A pendulum"));
  file = fopen("view.html", "rb");
  CHECK(file != NULL);
  if (file != NULL) {
    CHECK(fread(start, 1, 15, file) == 15 && strcmp(start, "<!DOCTYPE html>") == 0);
    fclose(file);
  }
  WRONG_MODEL(rustscape_simulation_save_view(run, "view.html", wrong, 1, NULL), "nothing");
  REFUSED(rustscape_simulation_save_view(run, "view.html", NULL, 1, NULL), "plots");
  REFUSED(rustscape_simulation_save_view(run, NULL, NULL, 0, NULL), "path");
  OK(rustscape_simulation_release(run));
  OK(rustscape_compiled_release(compiled));
  OK(rustscape_model_release(model));

  file = fopen("brick.urdf", "wb");
  CHECK(file != NULL);
  if (file != NULL) {
    CHECK(fputs(ROBOT, file) >= 0);
    fclose(file);
  }
  OK(rustscape_project_add_robot_with_meshes(project, "brick.urdf", "."));
  WRONG_MODEL(rustscape_project_add_robot_with_meshes(project, "brick.urdf", "no/folder"),
              "no/folder");
  REFUSED(rustscape_project_add_robot_with_meshes(project, "brick.urdf", NULL), "meshes");
  OK(rustscape_project_release(project));
}

/* What the function for progress of a search saw and does. */
struct search {
  size_t calls;
  int32_t answer;
  rustscape_canceller *canceller;
};

static int32_t follow(void *user, const rustscape_search_progress *progress) {
  struct search *own = user;
  ++own->calls;
  CHECK(progress->size == sizeof *progress && progress->runs > 0);
  CHECK(progress->design_count == (progress->is_found ? 1u : 0u));
  CHECK(progress->is_found == !isnan(progress->goal));
  if (own->canceller != NULL && progress->is_found) {
    OK(rustscape_canceller_cancel(own->canceller));
  }
  if (own->answer != 0) {
    OK(rustscape_callback_error("the reader left", user, NULL));
  }
  return own->answer;
}

static void best_designs(void) {
  rustscape_simulation *run = tank(100.0);
  rustscape_project *project = NULL;
  rustscape_design_problem *problem = NULL;
  rustscape_optimise_options options;
  rustscape_optimum *optimum = NULL;
  rustscape_optimum_summary summary = {.size = sizeof summary};
  rustscape_design_parameter drain = {.size = sizeof drain};
  rustscape_design_neighbour other = {.size = sizeof other};
  rustscape_design_goal goal = {.size = sizeof goal};
  rustscape_design_limit limit = {.size = sizeof limit};
  rustscape_failed_design failure = {.size = sizeof failure};
  rustscape_messages *messages = NULL;
  rustscape_error *error = NULL;
  rustscape_error_info info = {.size = sizeof info};
  rustscape_measure size, level;
  struct search seen = {0, 0, NULL};
  const char *text = NULL, *inflow = "inflow";
  const double given = 0.01, drains[] = {20.0, 40.0, 60.0};
  int32_t kept = 0;
  size_t count = 0;
  OK(rustscape_simulation_set(run, "inflow", 0.01, NULL));
  OK(rustscape_measure_init(&size, sizeof size, "drain", RUSTSCAPE_MEASURE_KIND_END));
  OK(rustscape_measure_init(&level, sizeof level, "level", RUSTSCAPE_MEASURE_KIND_END));
  OK(rustscape_optimise_options_init(&options, sizeof options));
  CHECK(options.starts == 8 && options.seed == 1 && options.threads == 0);
  options.starts = 2;
  options.progress = follow;
  options.user = &seen;
  /* The smallest resistance that keeps 0.3 m. */
  OK(rustscape_design_problem_new(&problem));
  OK(rustscape_design_problem_between(problem, "drain", 10.0, 500.0));
  OK(rustscape_design_problem_goal(problem, &size, 0, RUSTSCAPE_OVER_WORST, NULL));
  OK(rustscape_design_problem_limit(problem, &level, 0.3, INFINITY, -1.0, NULL));
  OK(rustscape_simulation_optimise(run, problem, &options, &optimum));
  OK(rustscape_optimum_get(optimum, &summary));
  CHECK(summary.design_count == 1 && summary.case_count == 1 && summary.conflict_count == 0);
  CHECK(summary.ending == RUSTSCAPE_ENDING_SETTLED && summary.failed == 0);
  CHECK(summary.coverage == RUSTSCAPE_COVERAGE_SEARCHED && seen.calls > 0);
  OK(rustscape_optimum_is_kept(optimum, 0, &kept));
  OK(rustscape_optimum_parameter(optimum, 0, 0, &drain));
  CHECK(kept == 1 && strcmp(drain.name, "drain") == 0 && drain.part == NULL);
  CHECK(drain.slope_count == 1 && drain.range_end == 0 && drain.neighbour_count == 0);
  CLOSE(filled(0.0, drain.value, 100.0), 0.3, 1e-5);
  OK(rustscape_optimum_goal(optimum, 0, 0, &goal));
  CHECK(goal.value == drain.value && goal.case_index == 0 && isnan(goal.times[0]));
  OK(rustscape_optimum_limit(optimum, 0, 0, &limit));
  CHECK(limit.kept == 1 && limit.decides == 1 && limit.price > 0.0);
  CHECK(strstr(limit.text, "`level` at the end >= 0.3") != NULL);
  OK(rustscape_optimum_text(optimum, &text));
  CHECK(strstr(text, "decides") != NULL);
  OK(rustscape_optimum_notes(optimum, &messages));
  OK(rustscape_messages_release(messages));
  REFUSED(rustscape_optimum_parameter(optimum, 1, 0, &drain), "index 1");
  REFUSED(rustscape_optimum_goal(optimum, 0, 1, &goal), "index 1");
  REFUSED(rustscape_optimum_limit(optimum, 0, 1, &limit), "index 1");
  REFUSED(rustscape_optimum_failure(optimum, 0, &failure, NULL), "index 0");
  OK(rustscape_optimum_release(optimum));

  /* A function that fails ends the search with its own error. */
  seen.answer = 7;
  seen.calls = 0;
  WRONG_MODEL(rustscape_simulation_optimise(run, problem, &options, &optimum), "the reader left");
  CHECK(optimum == NULL && seen.calls == 1);
  OK(rustscape_last_error(&error));
  OK(rustscape_error_get(error, &info));
  CHECK(strcmp(info.code, "host-function-failed") == 0);
  CHECK(info.original_status == 7 && info.original == &seen);
  OK(rustscape_error_release(error));

  /* One that cancels it gets the best design so far. */
  seen.answer = 0;
  OK(rustscape_canceller_new(&seen.canceller));
  options.canceller = seen.canceller;
  OK(rustscape_simulation_optimise(run, problem, &options, &optimum));
  OK(rustscape_optimum_get(optimum, &summary));
  CHECK(summary.ending == RUSTSCAPE_ENDING_STOPPED && summary.design_count == 1);
  OK(rustscape_optimum_release(optimum));
  OK(rustscape_canceller_release(seen.canceller));
  OK(rustscape_design_problem_release(problem));

  /* The same with a list, for which the project makes the adjustable parameter. */
  OK(rustscape_project_from_text("tank.scape", TANK, &project));
  OK(rustscape_design_problem_new(&problem));
  OK(rustscape_design_problem_list(problem, "drain", drains, 3));
  OK(rustscape_design_problem_goal(problem, &size, 0, RUSTSCAPE_OVER_CASE, "full"));
  OK(rustscape_design_problem_limit(problem, &level, 0.25, INFINITY, 0.0, "full"));
  OK(rustscape_design_problem_case(problem, "full", &inflow, &given, 1));
  OK(rustscape_project_optimise(project, NULL, NULL, NULL, 0, problem, NULL, NULL, NULL,
                                &optimum));
  OK(rustscape_optimum_get(optimum, &summary));
  CHECK(summary.coverage == RUSTSCAPE_COVERAGE_ALL && summary.combinations == 3);
  /* After 10 s, the level is far below. */
  OK(rustscape_optimum_is_kept(optimum, 0, &kept));
  CHECK(kept == 0 && summary.conflict_count == 1 && summary.conflict[0] == 0);
  OK(rustscape_optimum_parameter(optimum, 0, 0, &drain));
  CHECK(drain.value == 60.0 && drain.slope_count == 0 && drain.neighbour_count == 1);
  OK(rustscape_optimum_neighbour(optimum, 0, 0, 0, &other));
  CHECK(other.value == 40.0 && other.goal_count == 1 && other.goals[0] == 40.0 && !other.kept);
  REFUSED(rustscape_optimum_neighbour(optimum, 0, 0, 1, &other), "index 1");
  OK(rustscape_optimum_release(optimum));

  /* Mistakes. */
  REFUSED(rustscape_design_problem_guess(problem, "x", 1.0), "`x`");
  REFUSED(rustscape_design_problem_goal(problem, &size, 0, 5, NULL), "rustscape_over");
  REFUSED(rustscape_design_problem_goal(problem, &size, 0, RUSTSCAPE_OVER_CASE, NULL),
          "case_name");
  size.kind = 17;
  REFUSED(rustscape_design_problem_goal(problem, &size, 0, 0, NULL), "rustscape_measure_kind");
  size.kind = 0;
  size.way = 3;
  REFUSED(rustscape_design_problem_goal(problem, &size, 0, 0, NULL), "rustscape_way");
  REFUSED(rustscape_design_problem_list(problem, "area", NULL, 2), "values");
  OK(rustscape_design_problem_case(problem, "full", NULL, NULL, 0));
  WRONG_MODEL(rustscape_project_optimise(project, NULL, NULL, NULL, 0, problem, NULL, NULL, NULL,
                                         &optimum),
              "two cases");
  REFUSED(rustscape_simulation_optimise(run, NULL, NULL, &optimum), "null");
  OK(rustscape_simulation_canceller(run, &seen.canceller));
  options.canceller = seen.canceller;
  REFUSED(rustscape_simulation_optimise(run, problem, &options, &optimum),
          "rustscape_canceller_new");
  OK(rustscape_canceller_release(seen.canceller));
  OK(rustscape_object_count(&count));
  CHECK(count > 0);
  OK(rustscape_design_problem_release(problem));
  OK(rustscape_project_release(project));
  OK(rustscape_simulation_release(run));
}

static void explanations(void) {
  rustscape_compiled *compiled = compile("circuit.scape", CIRCUIT, NULL);
  rustscape_options options = precise(0.01);
  rustscape_simulation *run = NULL;
  rustscape_explanation *explanation = NULL;
  rustscape_answer answer = {.size = sizeof answer};
  rustscape_reason reason = {.size = sizeof reason};
  const char *text = NULL;
  size_t count = 0, index;
  double sum = 0.0, value = 0.0;
  OK(rustscape_compiled_simulate(compiled, &options, &run));
  REFUSED(rustscape_simulation_explain_value(run, NULL, 0.0, &explanation), "null");
  CHECK(explanation == NULL);
  OK(rustscape_simulation_run(run, NULL));

  OK(rustscape_simulation_explain_value(run, "series.i", 0.0005, &explanation));
  OK(rustscape_explanation_get(explanation, &answer));
  CHECK(strcmp(answer.question, "value") == 0 && strcmp(answer.name, "series.i") == 0);
  CHECK(strcmp(answer.component, "series") == 0 && answer.determination[0] != '\0');
  CHECK(isnan(answer.before) && answer.from == 0.0005 && answer.to == 0.0005);
  OK(rustscape_explanation_reason_count(explanation, &count));
  CHECK(count == answer.reason_count && count > 1);
  for (index = 0; index < count; ++index) {
    OK(rustscape_explanation_reason(explanation, index, &reason));
    if (strcmp(reason.kind, "term") == 0) {
      sum += reason.value;
    }
  }
  if (answer.solved) {
    CLOSE(sum + answer.remainder, answer.after, 1e-9);
  }
  REFUSED(rustscape_explanation_reason(explanation, count, &reason), "there are");
  REFUSED(rustscape_explanation_variable(explanation, 0, 1000, &text), "there are");
  OK(rustscape_explanation_text(explanation, &text));
  CHECK(strstr(text, "`series.i` is") != NULL);
  OK(rustscape_explanation_json(explanation, &text));
  CHECK(strstr(text, "\"question\": \"value\"") != NULL);
  OK(rustscape_explanation_release(explanation));

  OK(rustscape_simulation_explain_change(run, "store.v", 0.0, 0.0005, &explanation));
  OK(rustscape_explanation_get(explanation, &answer));
  sum = answer.remainder;
  for (index = 0; index < answer.reason_count; ++index) {
    OK(rustscape_explanation_reason(explanation, index, &reason));
    sum += reason.value;
  }
  CHECK(strcmp(answer.question, "change") == 0 && answer.determination[0] == '\0');
  CLOSE(sum, answer.after - answer.before, 1e-9);
  OK(rustscape_explanation_release(explanation));

  OK(rustscape_simulation_explain_slow(run, 0.0, 0.01, &explanation));
  OK(rustscape_explanation_reason(explanation, 0, &reason));
  CHECK(strcmp(reason.kind, "work") == 0 && strcmp(reason.name, "steps") == 0);
  CHECK(reason.count > 10 && isnan(reason.value));
  OK(rustscape_explanation_release(explanation));

  /* The run stays as it was. */
  OK(rustscape_simulation_time(run, &value));
  CHECK(value == 0.01);
  CHECK(rustscape_simulation_explain_value(run, "nothing", 0.0, &explanation) ==
        RUSTSCAPE_STATUS_ERROR);
  CHECK(explanation == NULL);
  CHECK(rustscape_simulation_explain_slow(run, 0.0, 1.0, &explanation) != RUSTSCAPE_STATUS_OK);
  REFUSED(rustscape_simulation_explain_slow(NULL, 0.0, 1.0, &explanation), "null");
  OK(rustscape_explanation_release(NULL));
  OK(rustscape_simulation_release(run));
  OK(rustscape_compiled_release(compiled));
}

int main(void) {
  versions();
  projects();
  compiled_models();
  running();
  rates();
  amplitudes();
  recorded_values();
  recording_options();
  modes_and_events();
  errors_have_all_parts();
  energy_and_summary();
  explanations();
  points();
  linear_models();
  studies();
  faults_of_parts();
  watching();
  studies_of_faults();
  designs();
  best_designs();
  slopes();
  fits();
  views();
  return finish();
}
