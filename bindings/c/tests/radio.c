/* Radio circuits and states that repeat. The shared scenario tests what the functions
 * give; here are closed forms, the mistakes and the rest. */

#include <stdlib.h>

#include "check.h"

/* `v = u + u^3/10`, and a part that needs the time. */
static const char CURVE[] =
    "component curve\n"
    "  inputs\n"
    "    u = {0, 'V'};\n"
    "  end\n"
    "  variables\n"
    "    v = {0, 'V'};\n"
    "    w = {0, 'V'};\n"
    "  end\n"
    "  equations\n"
    "    v == u + {0.1, '1/V^2'}*u^3;\n"
    "    der(w) == (u - w)/{1, 'ms'};\n"
    "  end\n"
    "end\n";

static rustscape_simulation *curve(void) {
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *compiled = NULL;
  rustscape_simulation *run = NULL;
  OK(rustscape_project_from_text("curve.scape", CURVE, &project));
  OK(rustscape_project_model(project, NULL, NULL, NULL, 0, &model));
  OK(rustscape_model_compile(model, NULL, &compiled));
  OK(rustscape_compiled_simulate(compiled, NULL, &run));
  OK(rustscape_compiled_release(compiled));
  OK(rustscape_model_release(model));
  OK(rustscape_project_release(project));
  return run;
}

/* A resistor of 100 ohms in series between ports of 50 ohms: S11 = S21 = 1/2. */
static void networks(void) {
  static const double frequencies[] = {1e9, 2e9}, fifty[] = {50.0, 50.0};
  static const double real[] = {1.0, 100.0, 0.0, 1.0, 1.0, 100.0, 0.0, 1.0};
  static const double falling[] = {2e9, 1e9};
  rustscape_network *network = NULL, *again = NULL;
  rustscape_touchstone_options writing;
  const double *found = NULL;
  double a[2], b[2];
  char *text;
  size_t count = 0;
  OK(rustscape_network_from_matrices(frequencies, 2, fifty, NULL, 2, "ABCD", real, NULL,
                                     &network));
  OK(rustscape_network_frequencies(network, &found, &count));
  CHECK(count == 2 && found[1] == 2e9);
  OK(rustscape_network_element(network, "S", 1, 1, a, b, 2, &count));
  CHECK(count == 2);
  CLOSE(a[0], 0.5, 1e-12);
  CLOSE(b[0], 0.0, 1e-12);
  OK(rustscape_network_decibels(network, 2, 1, a, 2, &count));
  CLOSE(a[1], 20.0 * log10(0.5), 1e-12);

  /* A text that is read again has the same numbers. */
  OK(rustscape_touchstone_options_init(&writing, sizeof writing));
  OK(rustscape_network_text(network, NULL, NULL, 0, &count));
  text = malloc(count + 1);
  CHECK(text != NULL);
  if (text != NULL) {
    OK(rustscape_network_text(network, &writing, text, count + 1, &count));
    CHECK(strlen(text) == count);
    OK(rustscape_network_from_text("own.s2p", text, &again));
    OK(rustscape_network_element(again, "S", 2, 1, a, b, 2, &count));
    CLOSE(a[0], 0.5, 1e-15);
    OK(rustscape_network_release(again));
    free(text);
  }
  OK(rustscape_network_save(network, "own.s2p", &writing));
  OK(rustscape_network_open("own.s2p", &again));
  OK(rustscape_network_release(again));

  writing.format = "XY";
  REFUSED(rustscape_network_save(network, "own.s2p", &writing), "XY");
  REFUSED(rustscape_network_element(network, "Q", 1, 1, NULL, NULL, 0, &count), "Q");
  CHECK(rustscape_network_element(network, "S", 0, 1, NULL, NULL, 0, &count) !=
        RUSTSCAPE_STATUS_OK);
  CHECK(rustscape_network_from_matrices(falling, 2, fifty, NULL, 2, "S", real, NULL, &again) !=
        RUSTSCAPE_STATUS_OK);
  CHECK(rustscape_network_from_text("bad.s2p", "# GHz S RI R 50\n1 2 3\n", &again) !=
        RUSTSCAPE_STATUS_OK);
  CHECK(rustscape_network_open("missing.s2p", &again) != RUSTSCAPE_STATUS_OK);
  REFUSED(rustscape_network_open(NULL, &again), "null");
  OK(rustscape_network_release(network));
  OK(rustscape_network_release(NULL));
}

/* A quarter of a wave with 100 ohms makes 200 ohms of 50 ohms. */
static void lines(void) {
  static const double hundred = 100.0, one = 1.0, references[] = {50.0, 200.0};
  static const double frequency = 299792458.0;
  rustscape_line *line = NULL;
  rustscape_network *network = NULL;
  rustscape_board board;
  double real = 0.0, imaginary = 0.0;
  size_t count = 0;
  OK(rustscape_line_uniform(&hundred, &one, 1, NULL, &line));
  OK(rustscape_line_network(line, 0.25, &frequency, 1, references, NULL, 2, &network));
  OK(rustscape_network_element(network, "S", 2, 1, &real, &imaginary, 1, &count));
  CLOSE(real, 0.0, 1e-9);
  CLOSE(imaginary, -1.0, 1e-9);
  OK(rustscape_network_release(network));
  OK(rustscape_line_release(line));

  OK(rustscape_board_init(&board, sizeof board, 4.3, 1.6e-3));
  REFUSED(rustscape_line_on_board("rope", &board, 1e-3, NAN, &line), "rope");
  CHECK(rustscape_line_on_board("microstrip", &board, -1.0, NAN, &line) != RUSTSCAPE_STATUS_OK);
}

/* For `m + A cos`, the gain is `1 + 3 a (m^2 + A^2/4)`. */
static void periodic(void) {
  static const double tone = 50.0, tones[] = {50.0, 63.0};
  rustscape_simulation *run = curve();
  rustscape_periodic_state *state = NULL;
  rustscape_periodic_request request;
  rustscape_drive drives[2];
  rustscape_followed followed;
  rustscape_names *names = NULL;
  double real = 0.0, imaginary = 0.0;
  size_t count = 0;
  memset(drives, 0, sizeof drives);
  drives[0].input = drives[1].input = "u";
  drives[0].amplitude = 0.2;
  drives[0].mean = 0.5;
  drives[0].frequency = 50.0;
  OK(rustscape_periodic_request_init(&request, sizeof request));
  request.tones = &tone;
  request.tone_count = 1;
  request.drives = drives;
  request.drive_count = 1;
  OK(rustscape_simulation_periodic_state(run, &request, &state));
  OK(rustscape_periodic_state_gain(state, "v", 1, 0, "u", 1, 0, &real, &imaginary));
  CLOSE(real, 1.0 + 0.3 * (0.25 + 0.01), 1e-9);
  CLOSE(imaginary, 0.0, 1e-9);
  followed.size = sizeof followed;
  OK(rustscape_simulation_follow_periodic(run, state, 2, &followed));
  CHECK(followed.last < 1e-3);
  OK(rustscape_periodic_state_names(state, &names));
  OK(rustscape_names_count(names, &count));
  CHECK(count >= 3);
  OK(rustscape_names_release(names));
  WRONG_MODEL(rustscape_periodic_state_value(state, "nothing", 0.0, NULL, &real), "nothing");
  OK(rustscape_periodic_state_release(state));

  /* Two waves for one input are added, and give products. */
  drives[0].amplitude = 0.5;
  drives[0].mean = 0.0;
  drives[1].amplitude = 0.2;
  drives[1].frequency = 63.0;
  request.tones = tones;
  request.tone_count = 2;
  request.drive_count = 2;
  OK(rustscape_simulation_periodic_state(run, &request, &state));
  OK(rustscape_periodic_state_amplitude(state, "v", 2, -1, "mV", &real, &imaginary));
  CLOSE(real, 1e3 * 0.75 * 0.1 * 0.25 * 0.2, 1e-6);
  OK(rustscape_periodic_state_release(state));

  drives[1].input = "nothing";
  state = NULL;
  WRONG_MODEL(rustscape_simulation_periodic_state(run, &request, &state), "nothing");
  CHECK(state == NULL);
  request.tone_count = 0;
  CHECK(rustscape_simulation_periodic_state(run, &request, &state) != RUSTSCAPE_STATUS_OK);
  OK(rustscape_simulation_release(run));
}

int main(void) {
  networks();
  lines();
  periodic();
  return finish();
}
