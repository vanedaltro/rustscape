/* Mechanisms from CAD assemblies. The arm is that of the shared scenario, which
 * tests what its functions give; here are the mistakes and the rest. */

#include "check.h"

static const char ARM[] = SCENARIO "/robot/arm.step";

/* The masses by hand of the stand: a plate of 60 x 40 x 10 mm with a hole that has a
 * radius of 5 mm at (20, 20) mm. */
static void masses(const rustscape_assembly *assembly) {
  const double hole = 3.14159265358979323846 * 25.0 * 10.0, volume = 24000.0 - hole;
  static const char *const names[] = {"arm", "weight#1", "weight#2"};
  static const char *const own[] = {"0.8 kg; [20 0 0] mm; [2 3 4] kg*cm^2", "1000 kg/m^3",
                                    "20 g"};
  rustscape_assembly_options options;
  rustscape_assembly_parts *parts = NULL;
  rustscape_assembly_part part;
  const char *body = NULL;
  size_t count = 0;
  OK(rustscape_assembly_list_parts(assembly, NULL, &parts));
  part.size = sizeof part;
  OK(rustscape_assembly_parts_get(parts, 0, &part));
  CHECK(isnan(part.mass) && part.inertia == NULL && part.problem == NULL);
  CLOSE(part.volume, 1e-9 * volume, 1e-15);
  CHECK(part.volume_error < 1e-9 * part.volume + 1e-15);
  OK(rustscape_assembly_parts_release(parts));

  OK(rustscape_assembly_options_init(&options, sizeof options));
  options.density = 7850.0;
  options.parts = names;
  options.masses = own;
  options.mass_count = 3;
  OK(rustscape_assembly_list_parts(assembly, &options, &parts));
  OK(rustscape_assembly_parts_count(parts, &count));
  CHECK(count == 4);
  OK(rustscape_assembly_parts_get(parts, 0, &part));
  CHECK(strcmp(part.name, "stand") == 0 && part.body_count == 1 && part.solid_count == 1);
  CLOSE(part.mass, 7850e-9 * volume, 1e-12);
  CLOSE(part.centre[0], 1e-3 * (24000.0 * 30.0 - hole * 20.0) / volume, 1e-12);
  OK(rustscape_assembly_parts_body(parts, 0, 0, &body));
  CHECK(strcmp(body, "stand") == 0);
  REFUSED(rustscape_assembly_parts_body(parts, 0, 1, &body), "1");
  OK(rustscape_assembly_parts_get(parts, 1, &part));
  CLOSE(part.mass, 0.8, 0.0);
  CLOSE(part.centre[0], 0.02, 1e-17);
  CLOSE(part.inertia[4], 3e-4, 1e-18);
  CLOSE(part.inertia[1], 0.0, 0.0);
  OK(rustscape_assembly_parts_get(parts, 2, &part));
  CLOSE(part.mass, 1000.0 * part.volume, 1e-15);
  OK(rustscape_assembly_parts_get(parts, 3, &part));
  CLOSE(part.mass, 0.02, 0.0);
  REFUSED(rustscape_assembly_parts_get(parts, 4, &part), "4");
  part.size = 0;
  REFUSED(rustscape_assembly_parts_get(parts, 0, &part), "the size");
  OK(rustscape_assembly_parts_release(parts));
  REFUSED(rustscape_assembly_parts_count(parts, &count), "");
}

static void bodies(const rustscape_assembly *assembly) {
  rustscape_assembly_bodies *bodies = NULL;
  rustscape_assembly_body body;
  size_t count = 0;
  OK(rustscape_assembly_list_bodies(assembly, &bodies));
  OK(rustscape_assembly_bodies_count(bodies, &count));
  CHECK(count == 4);
  body.size = sizeof body;
  OK(rustscape_assembly_bodies_get(bodies, 3, &body));
  CHECK(strcmp(body.name, "far") == 0 && strcmp(body.part, "weight#2") == 0);
  CHECK(strcmp(body.path, "far") == 0);
  CLOSE(body.position[0], 0.16, 1e-15);
  CLOSE(body.rotation[0] + body.rotation[4] + body.rotation[8], 3.0, 0.0);
  OK(rustscape_assembly_bodies_release(bodies));
}

static void mistakes(const rustscape_assembly *assembly) {
  static const size_t first = 0, none = 7;
  static const char *const bolt = "bolt", *const kilogram = "1 kg", *const wrong = "heavy";
  static const char *const arm = "arm", *const welded = "welded";
  rustscape_assembly *other = NULL;
  rustscape_assembly_options options;
  rustscape_assembly_parts *parts = NULL;
  rustscape_assembly_features *features = NULL;
  rustscape_assembly_text *text = NULL, *made = NULL;
  const char *own = NULL;
  WRONG_MODEL(rustscape_assembly_open("missing.step", &other), "missing.step");
  WRONG_MODEL(rustscape_assembly_from_text("bad.step", "solid cube", &other), "bad.step");
  WRONG_MODEL(rustscape_assembly_from_text("bad.step", "", &other), "bad.step");
  CHECK(other == NULL);
  REFUSED(rustscape_assembly_open(NULL, &other), "path");
  WRONG_MODEL(rustscape_assembly_list_features(assembly, "bolt", &features), "no part `bolt`");
  WRONG_MODEL(rustscape_assembly_list_features(assembly, NULL, &features), "");
  CHECK(features == NULL);

  OK(rustscape_assembly_options_init(&options, sizeof options));
  WRONG_MODEL(rustscape_assembly_write(assembly, &options, &text), "density");
  options.density = -1.0;
  REFUSED(rustscape_assembly_write(assembly, &options, &text), "");
  options.density = 2700.0;
  options.parts = &bolt;
  options.masses = &kilogram;
  options.mass_count = 1;
  WRONG_MODEL(rustscape_assembly_list_parts(assembly, &options, &parts), "no part `bolt`");
  options.parts = &arm;
  options.masses = &wrong;
  WRONG_MODEL(rustscape_assembly_list_parts(assembly, &options, &parts), "heavy");
  options.mass_count = 0;
  OK(rustscape_assembly_write(assembly, &options, &text));
  OK(rustscape_assembly_text_get(text, &own));
  REFUSED(rustscape_assembly_accept(assembly, own, &none, NULL, NULL, 1, "stand", &made), "7");
  REFUSED(rustscape_assembly_accept(assembly, own, &first, &welded, NULL, 1, "stand", &made),
          "welded");
  WRONG_MODEL(rustscape_assembly_accept(assembly, own, &first, NULL, NULL, 1, "bench",
                                        &made),
              "bench");
  WRONG_MODEL(rustscape_assembly_accept_clear(assembly, "component x\nend\n", NULL, &made), "");
  CHECK(made == NULL);
  OK(rustscape_assembly_accept_clear(assembly, own, "stand", &made));
  OK(rustscape_assembly_text_release(made));
  OK(rustscape_assembly_text_release(text));
  REFUSED(rustscape_assembly_text_get(text, &own), "");
}

/* A text that has no file of its own finds the STEP file beside its name. */
static void texts_without_files(const rustscape_assembly *assembly) {
  rustscape_assembly_options options;
  rustscape_assembly_text *text = NULL;
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  const char *own = NULL;
  OK(rustscape_assembly_options_init(&options, sizeof options));
  options.density = 2700.0;
  OK(rustscape_assembly_write(assembly, &options, &text));
  OK(rustscape_assembly_text_get(text, &own));
  OK(rustscape_project_from_text(SCENARIO "/robot/arm.scape", own, &project));
  WRONG_MODEL(rustscape_project_model(project, "nothing", NULL, NULL, 0, &model), "nothing");
  OK(rustscape_project_model(project, "arm", NULL, NULL, 0, &model));
  OK(rustscape_model_release(model));
  OK(rustscape_project_release(project));
  OK(rustscape_project_from_text("arm.scape", own, &project));
  WRONG_MODEL(rustscape_project_model(project, "arm", NULL, NULL, 0, &model), "arm.step");
  OK(rustscape_project_release(project));
  OK(rustscape_assembly_text_release(text));
}

int main(void) {
  rustscape_assembly *assembly = NULL;
  rustscape_messages *messages = NULL;
  size_t count = 9;
  OK(rustscape_assembly_open(ARM, &assembly));
  OK(rustscape_assembly_warnings(assembly, &messages));
  OK(rustscape_messages_count(messages, &count));
  CHECK(count == 0);
  OK(rustscape_messages_release(messages));
  masses(assembly);
  bodies(assembly);
  mistakes(assembly);
  texts_without_files(assembly);
  OK(rustscape_assembly_release(assembly));
  REFUSED(rustscape_assembly_warnings(assembly, &messages), "");
  return finish();
}
