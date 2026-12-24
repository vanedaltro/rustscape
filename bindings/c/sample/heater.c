/* A project outside of rustscape. The room ends power/loss = 25 K warmer than
 * the outside, except for exp(-t*loss/capacity), which is exp(-8) here. */

#include <math.h>
#include <stdio.h>

#include <rustscape.h>

int main(void) {
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  rustscape_options options;
  double warmer = 0.0;
  int failed;

  if (!rustscape_abi_is_compatible(RUSTSCAPE_ABI_MAJOR, RUSTSCAPE_ABI_MINOR)) {
    fprintf(stderr, "the library is %s, which is too old or too new\n", rustscape_version());
    return 1;
  }
  /* The error of each step is that of the first one that failed. */
  failed = rustscape_options_init(&options, sizeof options) ||
           rustscape_project_open(MODELS "/heater.scape", &project) ||
           rustscape_project_model(project, NULL, NULL, NULL, 0, &model) ||
           rustscape_model_compile(model, NULL, &compiled);
  options.stop = 10000.0;
  failed = failed || rustscape_compiled_simulate(compiled, &options, &run) ||
           rustscape_simulation_set(run, "power", 1.0, "kW") ||
           rustscape_simulation_run(run, NULL) ||
           rustscape_simulation_value(run, "warmer", NULL, &warmer);
  if (failed) {
    fprintf(stderr, "%s\n", rustscape_last_error_text());
  } else {
    printf("%.2f K warmer\n", warmer);
    failed = fabs(warmer - 25.0 * (1.0 - exp(-8.0))) > 0.01;
  }
  rustscape_simulation_release(run);
  rustscape_compiled_release(compiled);
  rustscape_model_release(model);
  rustscape_project_release(project);
  return failed;
}
