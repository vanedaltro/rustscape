/* What goes wrong: functions of the program that fail, and programs that use the
 * interface in a wrong way. Nothing of this may crash. */

#include <stdlib.h>

#include "check.h"
#include "models.h"

static rustscape_compiled *compile(void) {
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  OK(rustscape_project_from_text("tank.scape", TANK, &project));
  OK(rustscape_project_model(project, NULL, NULL, NULL, 0, &model));
  OK(rustscape_model_compile(model, NULL, &compiled));
  OK(rustscape_model_release(model));
  OK(rustscape_project_release(project));
  return compiled;
}

static rustscape_simulation *simulate(const rustscape_compiled *compiled) {
  rustscape_simulation *run = NULL;
  OK(rustscape_compiled_simulate(compiled, NULL, &run));
  return run;
}

/* A valve that breaks at a time, and what belongs to it. */
typedef struct {
  double breaks_at;
  int released;
  int calls;
  rustscape_simulation *own;
  rustscape_canceller *canceller;
  int *cause;
} valve;

static void free_cause(void *object) {
  free(object);
}

static int32_t flow(void *user, double time, double *result) {
  valve *own = user;
  ++own->calls;
  if (own->own != NULL) {
    /* The simulation that is running cannot be used here. */
    double value = 0.0;
    REFUSED(rustscape_simulation_value(own->own, "level", NULL, &value), "in use");
    REFUSED(rustscape_simulation_run(own->own, NULL), "in use");
  }
  if (own->canceller != NULL && time >= 5.0) {
    OK(rustscape_canceller_cancel(own->canceller));
  }
  if (time >= own->breaks_at) {
    int *cause = malloc(sizeof *cause);
    if (cause != NULL) {
      *cause = 1234;
    }
    OK(rustscape_callback_error("the valve broke", cause, free_cause));
    return 42;
  }
  *result = 0.01;
  return 0;
}

static void release_valve(void *user) {
  valve *own = user;
  ++own->released;
}

static rustscape_input_function supplied(valve *own) {
  rustscape_input_function function;
  OK(rustscape_input_function_init(&function, sizeof function));
  function.value = flow;
  function.user = own;
  function.release = release_valve;
  function.every = 1.0;
  return function;
}

static void failing_functions(const rustscape_compiled *compiled) {
  rustscape_simulation *run = simulate(compiled);
  valve own = {.breaks_at = 6.5}, sound = {.breaks_at = INFINITY};
  rustscape_input_function function = supplied(&own);
  rustscape_error *error = NULL;
  rustscape_error_info info = {.size = sizeof info};
  rustscape_results *results = NULL;
  const double *times = NULL;
  double time = 0.0;
  size_t count = 0;
  own.own = run;
  OK(rustscape_simulation_set_input_function(run, "inflow", &function));
  WRONG_MODEL(rustscape_simulation_run(run, NULL), "the valve broke");
  OK(rustscape_last_error(&error));
  rustscape_clear_last_error();
  OK(rustscape_error_get(error, &info));
  CHECK(strcmp(info.code, "host-function-failed") == 0);
  CHECK(info.has_original == 1 && info.original_status == 42);
  CHECK(info.original != NULL && *(int *)info.original == 1234);
  CHECK(info.time == 7.0); /* the first sample after 6.5 s */
  OK(rustscape_error_release(error));

  /* The run is at the last good step, and goes on without the cause. */
  OK(rustscape_simulation_time(run, &time));
  CHECK(time > 0.0 && time <= 7.0);
  OK(rustscape_simulation_results(run, &results));
  OK(rustscape_results_times(results, &times, &count));
  CHECK(count > 1 && times[count - 1] <= 7.0);
  OK(rustscape_results_release(results));
  function = supplied(&sound);
  OK(rustscape_simulation_set_input_function(run, "inflow", &function));
  CHECK(own.released == 1);
  OK(rustscape_simulation_run(run, NULL));
  CHECK(sound.released == 0 && sound.calls > 0);
  OK(rustscape_simulation_release(run));
  CHECK(own.released == 1 && sound.released == 1);
}

static int32_t silent(void *user, double time, double *result) {
  (void)user;
  (void)result;
  return time < 3.0 ? 0 : -5;
}

static void functions_with_other_mistakes(const rustscape_compiled *compiled) {
  rustscape_simulation *run = simulate(compiled);
  valve own = {.breaks_at = INFINITY};
  rustscape_input_function function = supplied(&own);
  rustscape_error *error = NULL;
  rustscape_error_info info = {.size = sizeof info};
  /* A function that says 0 but gives no result. */
  function.value = silent;
  OK(rustscape_simulation_set_input_function(run, "inflow", &function));
  WRONG_MODEL(rustscape_simulation_run(run, NULL), "invalid-value");
  CHECK(own.released == 0);
  OK(rustscape_simulation_set(run, "inflow", 0.0, NULL));
  CHECK(own.released == 1);

  /* Whatever is wrong, the pointer of the program is given back. */
  function.unit = "V";
  WRONG_MODEL(rustscape_simulation_set_input_function(run, "inflow", &function), "unit-mismatch");
  function.unit = "\xff";
  REFUSED(rustscape_simulation_set_input_function(run, "inflow", &function), "UTF-8");
  function.unit = NULL;
  WRONG_MODEL(rustscape_simulation_set_input_function(run, "area", &function), "unknown-name");
  REFUSED(rustscape_simulation_set_input_function(NULL, "inflow", &function), "null");
  function.value = NULL;
  REFUSED(rustscape_simulation_set_input_function(run, "inflow", &function), "null");
  REFUSED(rustscape_simulation_set_function(run, "law", NULL, &own, release_valve), "null");
  CHECK(own.released == 7);

  /* Without a message or an object, the number is what remains. */
  function = supplied(&own);
  function.value = silent;
  OK(rustscape_simulation_set_input_function(run, "inflow", &function));
  OK(rustscape_last_error(&error));
  OK(rustscape_error_release(error));
  CHECK(rustscape_simulation_run(run, NULL) != RUSTSCAPE_STATUS_OK);
  OK(rustscape_last_error(&error));
  OK(rustscape_error_get(error, &info));
  CHECK(info.original == NULL);
  OK(rustscape_error_release(error));
  OK(rustscape_simulation_release(run));
}

static void cancelling(const rustscape_compiled *compiled) {
  rustscape_simulation *run = simulate(compiled);
  valve own = {.breaks_at = INFINITY};
  rustscape_input_function function = supplied(&own);
  int32_t progress = 9;
  double time = 0.0;
  OK(rustscape_simulation_canceller(run, &own.canceller));
  OK(rustscape_simulation_set_input_function(run, "inflow", &function));
  OK(rustscape_simulation_run(run, &progress));
  CHECK(progress == RUSTSCAPE_PROGRESS_CANCELLED);
  OK(rustscape_simulation_time(run, &time));
  CHECK(time >= 4.0 && time < 10.0);
  OK(rustscape_canceller_release(own.canceller));
  own.canceller = NULL;
  OK(rustscape_simulation_run(run, &progress));
  CHECK(progress == RUSTSCAPE_PROGRESS_REACHED);
  OK(rustscape_simulation_release(run));
}

static void null_pointers(const rustscape_compiled *compiled) {
  rustscape_simulation *run = simulate(compiled), *other = NULL;
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_options options;
  const char *text = NULL, *name = "inflow";
  const double *numbers = NULL;
  double value = 0.0;
  size_t count = 0;
  REFUSED(rustscape_project_new(NULL), "null");
  REFUSED(rustscape_project_open(NULL, &project), "null");
  REFUSED(rustscape_project_from_text("a.scape", NULL, &project), "null");
  REFUSED(rustscape_project_add_text(NULL, "a.scape", TANK), "null");
  REFUSED(rustscape_project_components(NULL, NULL), "null");
  REFUSED(rustscape_project_check(NULL, NULL), "null");
  REFUSED(rustscape_project_model(NULL, NULL, NULL, NULL, 0, &model), "null");
  OK(rustscape_project_new(&project));
  REFUSED(rustscape_project_model(project, NULL, NULL, NULL, 1, &model), "null");
  REFUSED(rustscape_project_model(project, NULL, &text, &name, 1, &model), "null");
  OK(rustscape_project_release(project));
  REFUSED(rustscape_model_name(NULL, &text), "null");
  REFUSED(rustscape_model_compile(NULL, NULL, NULL), "null");
  REFUSED(rustscape_compiled_name(compiled, NULL), "null");
  REFUSED(rustscape_compiled_simulate(NULL, NULL, &other), "null");
  REFUSED(rustscape_compiled_simulate(compiled, NULL, NULL), "null");
  REFUSED(rustscape_compiled_to_si(compiled, "level", 1.0, NULL, &value), "null");
  REFUSED(rustscape_simulation_set(NULL, "inflow", 1.0, NULL), "null");
  REFUSED(rustscape_simulation_set(run, NULL, 1.0, NULL), "null");
  REFUSED(rustscape_simulation_run(NULL, NULL), "null");
  REFUSED(rustscape_simulation_time(run, NULL), "null");
  REFUSED(rustscape_simulation_value(run, "inflow", NULL, NULL), "null");
  REFUSED(rustscape_simulation_restore(run, NULL), "null");
  REFUSED(rustscape_simulation_results(run, NULL), "null");
  REFUSED(rustscape_simulation_set_input_function(run, "inflow", NULL), "null");
  REFUSED(rustscape_simulation_linearise(run, NULL, 1, &name, 1, NULL), "null");
  REFUSED(rustscape_simulation_sweep(run, NULL, &name, 1, NULL, NULL), "null");
  REFUSED(rustscape_simulation_trim(run, NULL, &other, NULL), "null");
  REFUSED(rustscape_simulation_operating_point(run, NULL, NULL), "null");
  REFUSED(rustscape_fit_run(NULL, 0, NULL, NULL, NULL), "null");
  REFUSED(rustscape_fit_run(NULL, 1, NULL, NULL, NULL), "null");
  REFUSED(rustscape_results_times(NULL, &numbers, &count), "null");
  REFUSED(rustscape_canceller_cancel(NULL), "null");
  REFUSED(rustscape_last_error(NULL), "null");
  REFUSED(rustscape_error_get(NULL, NULL), "null");
  REFUSED(rustscape_messages_count(NULL, &count), "null");
  REFUSED(rustscape_options_init(NULL, sizeof options), "null");
  REFUSED(rustscape_seconds(NULL, &value), "null");
  REFUSED(rustscape_hertz(NULL, &value), "null");
  REFUSED(rustscape_results_amplitude(NULL, "i", NULL, NULL, 0, &count), "null");
  REFUSED(rustscape_results_waveform(NULL, "i", NULL, NULL, 0, NULL), "null");
  REFUSED(rustscape_object_count(NULL), "null");

  /* Releasing nothing is allowed, as with `free`. */
  OK(rustscape_project_release(NULL));
  OK(rustscape_model_release(NULL));
  OK(rustscape_compiled_release(NULL));
  OK(rustscape_simulation_release(NULL));
  OK(rustscape_results_release(NULL));
  OK(rustscape_snapshot_release(NULL));
  OK(rustscape_canceller_release(NULL));
  OK(rustscape_error_release(NULL));
  OK(rustscape_simulation_release(run));
}

static void released_objects(void) {
  rustscape_compiled *compiled = compile();
  rustscape_simulation *run = simulate(compiled);
  rustscape_results *results = NULL;
  rustscape_canceller *canceller = NULL;
  double value = 0.0;
  size_t count = 0;
  int32_t local = 0;
  OK(rustscape_simulation_canceller(run, &canceller));
  OK(rustscape_simulation_results(run, &results));
  OK(rustscape_simulation_release(run));
  REFUSED(rustscape_simulation_release(run), "released before");
  REFUSED(rustscape_simulation_time(run, &value), "released before");
  /* What came from it still works. */
  OK(rustscape_canceller_cancel(canceller));
  OK(rustscape_canceller_release(canceller));
  REFUSED(rustscape_canceller_release(canceller), "released before");
  OK(rustscape_results_count(results, &count));
  /* An object of another kind, and something that is no object. */
  REFUSED(rustscape_compiled_release((rustscape_compiled *)results), "another kind");
  REFUSED(rustscape_results_release((rustscape_results *)(void *)&local), "not a");
  OK(rustscape_results_count(results, &count));
  OK(rustscape_results_release(results));
  REFUSED(rustscape_results_release(results), "released before");
  OK(rustscape_compiled_release(compiled));
  REFUSED(rustscape_compiled_release(compiled), "released before");
}

static void wrong_values(const rustscape_compiled *compiled) {
  /* A program that was made with a later header, which has another option. */
  struct {
    rustscape_options known;
    double later;
  } newer;
  rustscape_simulation *run = NULL;
  rustscape_results *results = NULL;
  rustscape_design *design = NULL;
  rustscape_linear *linear = NULL;
  rustscape_state_space *space = NULL;
  rustscape_options options;
  rustscape_channels *list = NULL;
  rustscape_channel channel = {.size = 0};
  rustscape_matrix matrix = {.size = sizeof matrix};
  rustscape_project *project = NULL;
  rustscape_distribution shape = {5, 0.0, 1.0, 0.0, 1.0};
  const char *name = "inflow", *output = "level";
  const double *numbers = NULL;
  const double one = 1.0;
  double pair[2] = {1.0, 1.0};
  size_t count = 0;
  REFUSED(rustscape_project_from_text("a.scape", "component \xc3\x28", &project), "UTF-8");
  CHECK(project == NULL);
  REFUSED(rustscape_project_open("\xff.scape", &project), "UTF-8");

  OK(rustscape_options_init(&options, sizeof options));
  options.size = 3;
  REFUSED(rustscape_compiled_simulate(compiled, &options, &run), "the size in `options` is 3");
  options.size = (size_t)-1;
  REFUSED(rustscape_compiled_simulate(compiled, &options, &run), "the size");
  REFUSED(rustscape_options_init(&options, 8), "the size");
  OK(rustscape_options_init(&newer.known, sizeof newer));
  CHECK(newer.later == 0.0 && newer.known.size == sizeof newer);
  OK(rustscape_compiled_simulate(compiled, &newer.known, &run));
  OK(rustscape_simulation_release(run));
  newer.later = 1.0;
  REFUSED(rustscape_compiled_simulate(compiled, &newer.known, &run), "does not know");
  CHECK(run == NULL);

  run = simulate(compiled);
  REFUSED(rustscape_simulation_set(run, "\xfe", 1.0, NULL), "UTF-8");
  WRONG_MODEL(rustscape_simulation_set(run, "inflow", (double)NAN, NULL), "");
  WRONG_MODEL(rustscape_simulation_set(run, "outflow", 1.0, NULL), "unknown-name");
  WRONG_MODEL(rustscape_simulation_linearise(run, &name, 1, &output, 1, &linear), "");
  REFUSED(rustscape_simulation_linearise(run, &name, (size_t)-1, &output, 1, &linear),
          "is not a list with");
  OK(rustscape_simulation_run(run, NULL));
  OK(rustscape_simulation_linearise(run, &name, 1, &output, 1, &linear));
  OK(rustscape_linear_state_space(linear, &space));
  REFUSED(rustscape_state_space_matrix(space, 9, &matrix), "rustscape_state_matrix");
  REFUSED(rustscape_state_space_matrix(space, -1, &matrix), "rustscape_state_matrix");
  OK(rustscape_state_space_release(space));
  /* A list that does not begin where a number can be. */
  REFUSED(rustscape_linear_frequency_response(
              linear, output, name, (const double *)(const void *)((const char *)pair + 1), 1,
              NULL, NULL, NULL, NULL),
          "is not a list");
  OK(rustscape_linear_release(linear));

  OK(rustscape_simulation_results(run, &results));
  REFUSED(rustscape_results_save(results, "x.csv", 7), "rustscape_units");
  WRONG_MODEL(rustscape_results_column(results, "outflow", &numbers, &count), "");
  CHECK(rustscape_results_column_at(results, 99, &numbers, &count) != RUSTSCAPE_STATUS_OK);
  OK(rustscape_results_columns(results, &list));
  REFUSED(rustscape_channels_get(list, 0, &channel), "the size");
  channel.size = sizeof channel;
  REFUSED(rustscape_channels_get(list, 99, &channel), "no variable with index 99");
  OK(rustscape_channels_release(list));
  OK(rustscape_results_release(results));

  REFUSED(rustscape_design_random(1, 1, &name, &shape, 1, &design), "distribution_kind");
  REFUSED(rustscape_design_list(&name, 0, &one, 1, &design), "at least one name");
  REFUSED(rustscape_design_list(&name, 1, &one, (size_t)-1, &design), "is not a list");
  CHECK(design == NULL);
  OK(rustscape_simulation_release(run));
}

static void foreign_snapshots(const rustscape_compiled *compiled) {
  rustscape_compiled *other = compile();
  rustscape_simulation *run = simulate(compiled), *stranger = simulate(other);
  rustscape_snapshot *snapshot = NULL;
  OK(rustscape_simulation_start(run));
  OK(rustscape_simulation_snapshot(run, &snapshot));
  WRONG_MODEL(rustscape_simulation_restore(stranger, snapshot), "wrong-snapshot");
  OK(rustscape_snapshot_release(snapshot));
  OK(rustscape_simulation_release(run));
  OK(rustscape_simulation_release(stranger));
  OK(rustscape_compiled_release(other));
}

int main(void) {
  rustscape_compiled *compiled = compile();
  failing_functions(compiled);
  functions_with_other_mistakes(compiled);
  cancelling(compiled);
  null_pointers(compiled);
  released_objects();
  wrong_values(compiled);
  foreign_snapshots(compiled);
  OK(rustscape_compiled_release(compiled));
  return finish();
}
