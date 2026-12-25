/* Programs with a digital and an analog part, netlists, robots, values for the
 * simulator, and simulation units. The scenario of all languages checks the
 * numbers; this is about everything else. */

#include <stdlib.h>

#include "check.h"
#include "models.h"

static const char CHARGE[] = SCENARIO "/charge.vams";

static rustscape_mixed_model *build(rustscape_links *links) {
  rustscape_project *project = NULL;
  rustscape_mixed_model *model = NULL;
  int32_t mixed = 9;
  OK(rustscape_project_open(CHARGE, &project));
  OK(rustscape_project_is_mixed(project, &mixed));
  CHECK(mixed == 1);
  OK(rustscape_project_mixed(project, "charge", NULL, NULL, 0, NULL, links, NULL, &model));
  OK(rustscape_project_release(project));
  return model;
}

static rustscape_mixed *simulate(double stop) {
  rustscape_links *links = NULL;
  rustscape_end pin = {.size = sizeof pin, .kind = "pin", .name = "go"};
  rustscape_end net = {.size = sizeof net, .kind = "net", .name = "charge.go"};
  rustscape_mixed_model *model;
  rustscape_mixed *run = NULL;
  rustscape_options options;
  OK(rustscape_links_new(&links));
  OK(rustscape_links_add(links, &pin, &net));
  model = build(links);
  OK(rustscape_links_release(links));
  OK(rustscape_options_init(&options, sizeof options));
  options.stop = stop;
  options.energy = 1;
  OK(rustscape_mixed_model_simulate(model, &options, &run));
  OK(rustscape_mixed_model_release(model));
  return run;
}

static void converters(void) {
  rustscape_mixed_model *model = build(NULL);
  rustscape_converters *list = NULL;
  rustscape_converter own = {.size = sizeof own};
  rustscape_compiled *analog = NULL;
  rustscape_digital_model *digital = NULL;
  rustscape_channels *variables = NULL;
  rustscape_messages *warnings = NULL;
  const char *name = NULL, *value = NULL;
  size_t count = 0, index, found = 0;
  OK(rustscape_mixed_model_converters(model, &list));
  OK(rustscape_converters_count(list, &count));
  CHECK(count == 1);
  OK(rustscape_converters_get(list, 0, &own));
  CHECK(strcmp(own.flow, "both") == 0 && strcmp(own.analog, "electrical") == 0);
  CHECK(strcmp(own.digital, "logic") == 0 && strcmp(own.above, "charge.drive") == 0);
  CHECK(strstr(own.path, "charge.") == own.path && strstr(own.rule, "connect") != NULL);
  CHECK(own.below_count == 1);
  OK(rustscape_converters_below(list, 0, 0, &name));
  CHECK(strncmp(name, "charge.r1", 9) == 0);
  for (index = 0; index < own.parameter_count; ++index) {
    OK(rustscape_converters_parameter(list, 0, index, &name, &value));
    /* The resistance of 100 ohms that the model says. */
    found += strcmp(value, "100") == 0 || strcmp(value, "100.0") == 0;
  }
  CHECK(found > 0);
  REFUSED(rustscape_converters_get(list, 1, &own), "no converter");
  REFUSED(rustscape_converters_below(list, 0, 1, &name), "no net");
  REFUSED(rustscape_converters_parameter(list, 0, 99, &name, &value), "no parameter");
  OK(rustscape_converters_release(list));
  OK(rustscape_mixed_model_analog(model, &analog));
  OK(rustscape_compiled_variables(analog, &variables));
  OK(rustscape_channels_count(variables, &count));
  CHECK(count > 2);
  OK(rustscape_channels_release(variables));
  OK(rustscape_compiled_release(analog));
  OK(rustscape_mixed_model_digital(model, &digital));
  CHECK(digital != NULL);
  OK(rustscape_digital_model_release(digital));
  OK(rustscape_mixed_model_warnings(model, &warnings));
  OK(rustscape_messages_release(warnings));
  OK(rustscape_mixed_model_release(model));
}

/* 5 V charge 1 uF through 1 kilohm. */
static void runs(void) {
  static const char *const all[] = {"charge.*"}, *const drive[] = {"charge.drive"};
  rustscape_mixed *run = simulate(4e-3);
  rustscape_mixed_snapshot *snapshot = NULL;
  rustscape_canceller *canceller = NULL;
  rustscape_digital_signals *signals = NULL;
  rustscape_trace *trace = NULL;
  rustscape_energy *energy = NULL;
  rustscape_summary *summary = NULL;
  rustscape_messages *warnings = NULL;
  double value = 0.0, time = -1.0;
  int32_t progress = 9;
  size_t count = 0;
  char bits[8];
  FILE *file;
  OK(rustscape_mixed_start(run));
  WRONG_MODEL(rustscape_mixed_trace(run, "charge.go", &trace), "record");
  OK(rustscape_mixed_record_digital(run, all, 1, drive, 1));
  OK(rustscape_mixed_set_digital(run, "charge.go", 1.0));
  OK(rustscape_mixed_advance_to(run, 1e-3, &progress));
  CHECK(progress == RUSTSCAPE_PROGRESS_REACHED);
  OK(rustscape_mixed_value(run, "out.V", "mV", &value));
  CLOSE(value, 5000.0 * (1.0 - exp(-1.0)), 1.0);
  OK(rustscape_mixed_digital_bits(run, "charge.changes", bits, sizeof bits, &count));
  CHECK(count == 4 && strcmp(bits, "0001") == 0);
  REFUSED(rustscape_mixed_digital_bits(run, "charge.changes", bits, 4, NULL), "room");
  OK(rustscape_mixed_take_snapshot(run, &snapshot));
  OK(rustscape_mixed_undrive_digital(run, "charge.go"));
  OK(rustscape_mixed_advance_by(run, 0.0, NULL));
  /* Nothing drives it but the pin, which is zero. */
  OK(rustscape_mixed_digital_bits(run, "charge.go", bits, sizeof bits, NULL));
  CHECK(strcmp(bits, "0") == 0);
  OK(rustscape_mixed_canceller(run, &canceller));
  OK(rustscape_canceller_cancel(canceller));
  OK(rustscape_mixed_run(run, &progress));
  CHECK(progress == RUSTSCAPE_PROGRESS_CANCELLED);
  OK(rustscape_canceller_release(canceller));
  OK(rustscape_mixed_restore(run, snapshot));
  OK(rustscape_mixed_run(run, &progress));
  OK(rustscape_mixed_time(run, &time));
  CLOSE(time, 4e-3, 0.0);
  OK(rustscape_mixed_value(run, "out.V", NULL, &value));
  CLOSE(value, 5.0 * (1.0 - exp(-4.0)), 1e-3);
  OK(rustscape_mixed_get_signals(run, &signals));
  OK(rustscape_digital_signals_count(signals, &count));
  CHECK(count >= 3);
  OK(rustscape_digital_signals_release(signals));
  WRONG_MODEL(rustscape_mixed_trace(run, "charge.drive", &trace), "not recorded");
  OK(rustscape_mixed_save_digital(run, "waves.vcd"));
  file = fopen("waves.vcd", "rb");
  CHECK(file != NULL && fclose(file) == 0);
  WRONG_MODEL(rustscape_mixed_save_digital(run, "waves.txt"), ".vcd");
  OK(rustscape_mixed_energy(run, &energy));
  OK(rustscape_energy_release(energy));
  OK(rustscape_mixed_summary(run, &summary));
  OK(rustscape_summary_release(summary));
  OK(rustscape_mixed_warnings(run, &warnings));
  OK(rustscape_messages_release(warnings));
  OK(rustscape_mixed_finish(run));
  OK(rustscape_mixed_snapshot_release(snapshot));
  OK(rustscape_mixed_release(run));
}

static int32_t rising(void *user, double time, double *result) {
  (void)user;
  *result = 2.0 * time;
  return 0;
}

/* v' = (u - v) / 1 ms with inputs of the program, without a digital part. */
static void inputs(void) {
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_mixed_model *mixed = NULL;
  rustscape_digital_model *digital = NULL;
  rustscape_mixed *run = NULL;
  rustscape_input_function function;
  rustscape_links *links = NULL;
  rustscape_end from = {.size = sizeof from, .kind = "threshold", .name = "v"};
  rustscape_end to = {.size = sizeof to, .kind = "pin", .name = "high"};
  rustscape_edges *edges = NULL;
  rustscape_edge edge = {0, 5, 1};
  double value = 0.0;
  int32_t level = 9;
  size_t count = 9;
  from.low = from.high = 0.5;
  OK(rustscape_links_new(&links));
  OK(rustscape_links_add(links, &from, &to));
  from.kind = "wire";
  WRONG_MODEL(rustscape_links_add(links, &from, &to), "wire");
  from.kind = NULL;
  REFUSED(rustscape_links_add(links, &from, &to), "null");
  REFUSED(rustscape_links_add(links, NULL, &to), "null");
  OK(rustscape_project_open(SCENARIO "/lag.scape", &project));
  OK(rustscape_project_model(project, NULL, NULL, NULL, 0, &model));
  OK(rustscape_model_couple(model, NULL, links, NULL, &mixed));
  OK(rustscape_mixed_model_digital(mixed, &digital));
  CHECK(digital == NULL);
  OK(rustscape_mixed_model_simulate(mixed, NULL, &run));
  OK(rustscape_mixed_set(run, "u", 1000.0, "mV"));
  REFUSED(rustscape_mixed_exchange(run, NULL, 1, 1, &edges), "null");
  WRONG_MODEL(rustscape_mixed_exchange(run, &edge, 1, 1, &edges), "no pin 5");
  OK(rustscape_mixed_exchange(run, NULL, 0, 1000000000u, &edges));
  OK(rustscape_edges_count(edges, &count));
  CHECK(count == 1);
  OK(rustscape_edges_get(edges, 0, &edge));
  CLOSE((double)edge.time * 1e-12, 1e-3 * log(2.0), 1e-6);
  CHECK(edge.pin == 0 && edge.level == 1);
  REFUSED(rustscape_edges_get(edges, 1, &edge), "no edge");
  OK(rustscape_edges_release(edges));
  OK(rustscape_mixed_level(run, 0, &level));
  CHECK(level == 1);
  REFUSED(rustscape_mixed_level(run, 1, &level), "no pin 1");
  WRONG_MODEL(rustscape_mixed_digital_value(run, "x", &value), "no digital part");
  /* Long after its start, the voltage is late by 1 ms. */
  OK(rustscape_mixed_set_ramp(run, "u", 1.0, 3.0, NULL));
  OK(rustscape_mixed_advance_to(run, 0.021, NULL));
  OK(rustscape_mixed_value(run, "v", NULL, &value));
  CLOSE(value, 1.0 + 3.0 * 0.019, 1e-3);
  OK(rustscape_input_function_init(&function, sizeof function));
  function.value = rising;
  function.continuous = 1;
  OK(rustscape_mixed_set_input_function(run, "u", &function));
  OK(rustscape_mixed_advance_to(run, 0.051, NULL));
  OK(rustscape_mixed_value(run, "v", NULL, &value));
  CLOSE(value, 2.0 * 0.05, 1e-3);
  WRONG_MODEL(rustscape_mixed_set_function(run, "law", NULL, NULL, NULL) == RUSTSCAPE_STATUS_OK
                  ? RUSTSCAPE_STATUS_OK
                  : RUSTSCAPE_STATUS_ERROR,
              "null");
  OK(rustscape_mixed_release(run));
  OK(rustscape_mixed_model_release(mixed));
  OK(rustscape_model_release(model));
  OK(rustscape_project_release(project));
  OK(rustscape_links_release(links));
}

/* 1 kilohm and 3 kilohms, and 1 mF. */
static void netlists(void) {
  static const char text[] =
      "Divider\nv1 in 0 dc 4 pulse(0 4 0 1u 1u 1)\nr1 in out {r}\nr2 out 0 3k\n"
      ".param r=9k\n.op\n.tran 1u 10u\n.end\n";
  static const char *const name = "r", *const ohms = "1k";
  rustscape_netlist_options reading;
  rustscape_netlist *netlist = NULL;
  rustscape_names *analyses = NULL;
  rustscape_messages *messages = NULL;
  rustscape_table *table = NULL;
  rustscape_simulation *run = NULL;
  rustscape_model *model = NULL;
  rustscape_project *project = NULL;
  const double *values = NULL;
  const char *title = NULL;
  size_t count = 0;
  double value = 0.0;
  OK(rustscape_netlist_options_init(&reading, sizeof reading));
  reading.dialect = "spice9";
  WRONG_MODEL(rustscape_netlist_from_text("d.cir", text, &reading, &netlist), "spice9");
  reading.dialect = NULL;
  reading.parameter_names = &name;
  reading.parameter_values = &ohms;
  reading.parameter_count = 1;
  OK(rustscape_netlist_from_text("d.cir", text, &reading, &netlist));
  OK(rustscape_netlist_title(netlist, &title));
  CHECK(strcmp(title, "Divider") == 0);
  OK(rustscape_netlist_warnings(netlist, &messages));
  OK(rustscape_messages_release(messages));
  OK(rustscape_netlist_analyses(netlist, &analyses));
  OK(rustscape_names_count(analyses, &count));
  CHECK(count == 2);
  OK(rustscape_names_release(analyses));
  OK(rustscape_netlist_run(netlist, 0, NULL, &table));
  OK(rustscape_table_column(table, "out.v", &values, &count));
  CHECK(count == 1);
  CLOSE(values[0], 3.0, 1e-9);
  OK(rustscape_table_warnings(table, &messages));
  OK(rustscape_messages_release(messages));
  WRONG_MODEL(rustscape_table_column(table, "none", &values, &count), "none");
  REFUSED(rustscape_table_head(table, 99, &title, &title), "no column");
  OK(rustscape_table_save(table, "table.csv"));
  WRONG_MODEL(rustscape_table_save(table, "table.arrow"), "CSV");
  OK(rustscape_table_release(table));
  WRONG_MODEL(rustscape_netlist_run(netlist, 1, NULL, &table), "run over time");
  WRONG_MODEL(rustscape_netlist_simulate(netlist, 0, NULL, &run), "not a run over time");
  REFUSED(rustscape_netlist_run(netlist, 2, NULL, &table), "no analysis");
  OK(rustscape_netlist_simulate(netlist, 1, NULL, &run));
  OK(rustscape_simulation_advance_to(run, 5e-6, NULL));
  OK(rustscape_simulation_value(run, "out.v", NULL, &value));
  CLOSE(value, 3.0, 1e-6);
  OK(rustscape_simulation_release(run));
  OK(rustscape_netlist_model(netlist, 0, &model));
  OK(rustscape_model_release(model));
  OK(rustscape_netlist_release(netlist));
  OK(rustscape_project_new(&project));
  WRONG_MODEL(rustscape_project_set_dialect(project, "spice9"), "spice9");
  OK(rustscape_project_set_dialect(project, "pspice"));
  OK(rustscape_project_release(project));
}

/* The header of a library for Linux with the mark of the runtime. Nobody loads
 * it. */
static void runtime(void) {
  static const char head[] = "\177ELF\2\1\1\0\0\0\0\0\0\0\0\0\3\0\76\0";
  static const char mark[] = "rustscape-fmu-runtime-format-1;";
  FILE *file = fopen("fmu.so", "wb");
  CHECK(file != NULL);
  CHECK(fwrite(head, 1, sizeof head - 1, file) == sizeof head - 1);
  CHECK(fwrite(mark, 1, sizeof mark - 1, file) == sizeof mark - 1);
  CHECK(fclose(file) == 0);
}

static void units(void) {
  static const char *const library = "fmu.so", *const wrong = "absent.so";
  static const char part[] =
      "component whole\n  components\n    own = low;\n  end\nend\n";
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  rustscape_messages *notes = NULL;
  rustscape_export_options export;
  rustscape_unit_options options;
  runtime();
  OK(rustscape_project_open(SCENARIO "/lag.scape", &project));
  OK(rustscape_project_model(project, NULL, NULL, NULL, 0, &model));
  OK(rustscape_project_release(project));
  OK(rustscape_export_options_init(&export, sizeof export));
  export.runtimes = &wrong;
  export.runtime_count = 1;
  WRONG_MODEL(rustscape_model_export_unit(model, "x.fmu", &export, NULL, NULL, NULL), wrong);
  export.runtimes = &library;
  export.kinds = "all";
  WRONG_MODEL(rustscape_model_export_unit(model, "x.fmu", &export, NULL, NULL, NULL), "all");
  export.kinds = "cs";
  export.name = "low";
  OK(rustscape_model_export_unit(model, "low.fmu", &export, NULL, NULL, &notes));
  OK(rustscape_messages_release(notes));
  WRONG_MODEL(rustscape_model_export_unit(model, "absent/x.fmu", &export, NULL, NULL, NULL),
              "cannot write");
  OK(rustscape_model_release(model));

  OK(rustscape_unit_options_init(&options, sizeof options));
  OK(rustscape_project_from_text("whole.scape", part, &project));
  options.kind = "fast";
  WRONG_MODEL(rustscape_project_add_unit(project, "low.fmu", NULL, &options, NULL), "fast");
  options.kind = "me";
  WRONG_MODEL(rustscape_project_add_unit(project, "low.fmu", NULL, &options, NULL),
              "Model Exchange");
  options.kind = "cs";
  options.step = 1e-3;
  options.time_limit = -1.0;
  WRONG_MODEL(rustscape_project_add_unit(project, "low.fmu", NULL, &options, NULL), "time_limit");
  options.time_limit = 5.0;
  options.isolate = 1;
  options.host = "absent-host";
  OK(rustscape_project_add_unit(project, "low.fmu", "low", &options, &notes));
  OK(rustscape_messages_release(notes));
  WRONG_MODEL(rustscape_project_add_unit(project, "low.fmu", "low", NULL, NULL), "two units");
  OK(rustscape_project_model(project, "whole", NULL, NULL, 0, &model));
  OK(rustscape_model_compile(model, NULL, &compiled));
  /* It fails since the program does not exist, or for another system since the
   * unit has no library for it. */
  if (rustscape_compiled_simulate(compiled, NULL, &run) == RUSTSCAPE_STATUS_OK) {
    CHECK(rustscape_simulation_run(run, NULL) == RUSTSCAPE_STATUS_ERROR);
    OK(rustscape_simulation_release(run));
  }
  printf("%s\n", rustscape_last_error_text());
  OK(rustscape_compiled_release(compiled));
  OK(rustscape_model_release(model));
  OK(rustscape_project_release(project));
}

/* Everything that compiles takes the choice of amplitudes. */
static void amplitudes(void) {
  static const char *const theta = "theta", *const library = "fmu.so", *const output = "i.re";
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_mixed_model *mixed = NULL;
  rustscape_mixed *run = NULL;
  rustscape_links *links = NULL;
  rustscape_compile_options compile;
  rustscape_export_options export;
  rustscape_options options;
  rustscape_end power = {.size = sizeof power, .kind = "threshold", .name = "P", .low = 700.0,
                         .high = 700.0};
  rustscape_end pin = {.size = sizeof pin, .kind = "pin", .name = "hot"};
  double value = 0.0;
  runtime();
  OK(rustscape_compile_options_init(&compile, sizeof compile));
  compile.phasor = 50.0;
  OK(rustscape_project_open(CHARGE, &project));
  WRONG_MODEL(rustscape_project_mixed(project, "charge", NULL, NULL, 0, NULL, NULL, &compile,
                                      &mixed),
              "noise");
  OK(rustscape_project_release(project));
  OK(rustscape_project_from_text("coil.scape", COIL, &project));
  OK(rustscape_project_model(project, NULL, NULL, NULL, 0, &model));
  OK(rustscape_project_release(project));
  compile.rotating = &theta;
  compile.rotating_count = 1;
  OK(rustscape_links_new(&links));
  OK(rustscape_links_add(links, &power, &pin));
  OK(rustscape_model_couple(model, NULL, links, &compile, &mixed));
  OK(rustscape_links_release(links));
  OK(rustscape_options_init(&options, sizeof options));
  options.stop = 0.2;
  OK(rustscape_mixed_model_simulate(mixed, &options, &run));
  OK(rustscape_mixed_run(run, NULL));
  OK(rustscape_mixed_value(run, "P", NULL, &value));
  /* The mean power of 26.85 A in 2 Ohm. */
  CLOSE(value, 1e4 / (4.0 + 9.869604401), 0.05);
  OK(rustscape_mixed_release(run));
  OK(rustscape_mixed_model_release(mixed));
  OK(rustscape_export_options_init(&export, sizeof export));
  export.runtimes = &library;
  export.runtime_count = 1;
  export.outputs = &output;
  export.output_count = 1;
  OK(rustscape_model_export_unit(model, "coil.fmu", &export, &compile, NULL, NULL));
  WRONG_MODEL(rustscape_model_export_unit(model, "coil.fmu", &export, NULL, NULL, NULL), output);
  OK(rustscape_model_release(model));
}

int main(void) {
  converters();
  runs();
  inputs();
  netlists();
  units();
  amplitudes();
  return finish();
}
