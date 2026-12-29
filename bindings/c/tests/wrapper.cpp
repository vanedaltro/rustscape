// Uses every part of the C++ interface. The expected numbers are the closed
// forms in `models.h`.

#include <atomic>
#include <cmath>
#include <cstdio>
#include <fstream>
#include <stdexcept>
#include <thread>
#include <type_traits>

#include <rustscape.hpp>

#include "models.h"

using namespace rustscape;

std::size_t components_of(const std::string &text);

namespace {

int failures = 0;

#define CHECK(condition)                                                  \
  do {                                                                    \
    if (!(condition)) {                                                   \
      ++failures;                                                         \
      std::printf("%s:%d: not true: %s\n", __FILE__, __LINE__, #condition); \
    }                                                                     \
  } while (0)

void close(int line, double found, double expected, double tolerance) {
  if (!(std::fabs(found - expected) <= tolerance)) {
    ++failures;
    std::printf("line %d: %.17g instead of %.17g\n", line, found, expected);
  }
}
#define CLOSE(found, expected, tolerance) close(__LINE__, found, expected, tolerance)

// The function must throw an error with a code.
template <typename Function>
Error error_of(int line, const std::string &code, Function function) {
  try {
    function();
  } catch (const Error &error) {
    if (error.code() != code) {
      ++failures;
      std::printf("line %d: %s instead of %s\n", line, error.what(), code.c_str());
    }
    return error;
  }
  ++failures;
  std::printf("line %d: nothing was thrown\n", line);
  return detail::simple_error("nothing", "nothing");
}
#define FAILS(code, ...) error_of(__LINE__, code, [&] { __VA_ARGS__; })

// The filter of the shared scenario behind a source that can change.
const char INPUT[] =
    "component other\n"
    "  inputs\n    u = {0, 'V'};\n  end\n"
    "  components\n"
    "    source = foundation.electrical.sources.controlled_voltage;\n"
    "    stage = filter;\n"
    "    ground = foundation.electrical.elements.reference;\n"
    "  end\n"
    "  connections\n"
    "    connect(u, source.vT);\n"
    "    connect(source.p, stage.a);\n"
    "    connect(source.n, stage.g, ground.V);\n"
    "  end\n"
    "end\n";

constexpr double area = 2.0;
constexpr double drain = 100.0;

double level(double inflow, double resistance, double time) {
  return inflow * resistance * (1.0 - std::exp(-time / (area * resistance)));
}

template <typename T>
constexpr bool moves_only = std::is_nothrow_move_constructible_v<T> &&
                            std::is_nothrow_move_assignable_v<T> &&
                            !std::is_copy_constructible_v<T> && !std::is_copy_assignable_v<T>;
static_assert(moves_only<Project> && moves_only<Model> && moves_only<CompiledModel>);
static_assert(moves_only<Simulation> && moves_only<Snapshot> && moves_only<Canceller>);
static_assert(moves_only<Results> && moves_only<Linear> && moves_only<Design>);
static_assert(moves_only<DigitalModel> && moves_only<DigitalSimulation>);
static_assert(moves_only<DigitalSnapshot> && moves_only<MixedSnapshot>);
static_assert(moves_only<MixedModel> && moves_only<MixedSimulation>);
static_assert(moves_only<Netlist> && moves_only<Table>);
static_assert(std::is_nothrow_copy_constructible_v<Error>);

// The name of a file is that of its component.
CompiledModel compile(const std::string &text, const CompileOptions &options = {}) {
  const std::size_t start = text.find(' ') + 1;
  const std::string name = text.substr(start, text.find('\n') - start);
  return Project::from_text(name + ".scape", text).model().compile(options);
}

Options precise(double stop) {
  Options options;
  options.stop = stop;
  options.rtol = 1e-9;
  options.atol = 1e-12;
  return options;
}

Simulation tank(double stop) { return compile(TANK, {{"drain"}, {}}).simulate(precise(stop)); }

void models() {
  Project project;
  project.add_text("tank.scape", TANK).add_text("parts/lamp.scape", LAMP);
  CHECK((project.components() == std::vector<std::string>{"parts.lamp", "tank"}));
  CHECK(project.check().empty());
  const Model model = project.model("tank", {{"area", "5000 cm^2"}});
  CHECK(model.name() == "tank" && model.parameters().size() == 2 && model.warnings().empty());
  const CompiledModel compiled = model.compile({{"drain"}, {}});
  CHECK(compiled.name() == "tank");
  CHECK(compiled.inputs().at(0).name == "inflow" && compiled.inputs().at(0).unit == "m^3/s");
  CHECK(compiled.parameters().size() == 1 && compiled.variables().size() == 3);
  CHECK(compiled.functions().empty() && compiled.check().empty());
  CLOSE(compiled.to_si("inflow", 1.5, "l/s"), 0.0015, 1e-18);
  CLOSE(compiled.from_si("level", 1.5, "cm"), 150.0, 1e-12);
  CLOSE(seconds("2 ms"), 0.002, 1e-18);
  CHECK(components_of("component some\nend\n") == 1);
  CHECK(version().find('.') != std::string::npos);

  Simulation run = compiled.simulate(precise(50.0));
  run.set("inflow", 0.01);
  CHECK(run.run() == Progress::reached);
  CLOSE(run.value("level"), 0.01 * drain * (1.0 - std::exp(-50.0 / (0.5 * drain))), 1e-7);
}

void running() {
  Simulation run = tank(200.0);
  CHECK(!run.is_started());
  run.set("inflow", 10.0, "l/s");
  run.start();
  CHECK(run.is_started());
  run.advance_to(60.0);
  run.advance_by(40.0);
  CLOSE(run.time(), 100.0, 0.0);
  const Snapshot half = run.snapshot();
  const Results early = run.results();
  run.run();
  const double first = run.value("level");
  CLOSE(first, level(0.01, drain, 200.0), 1e-7);
  run.restore(half);
  run.run();
  CHECK(run.value("level") == first);
  CHECK(early.times().back() == 100.0);

  // Objects move, and what is left refuses to be used.
  Simulation moved = std::move(run);
  CHECK(moved.time() == 200.0);
  FAILS("invalid-argument", static_cast<void>(run.time()));  // NOLINT(bugprone-use-after-move)
  run = std::move(moved);
  CHECK(run.time() == 200.0);
  CHECK(run.warnings().empty() && run.summary().steps > 10);
  CHECK(run.summary().text.find("steps") != std::string::npos);
}

void defaults() {
  // Those of the header are those of the library.
  rustscape_options own{};
  CHECK(rustscape_options_init(&own, sizeof own) == RUSTSCAPE_STATUS_OK);
  const Options options;
  CHECK(options.stop == own.stop && options.rtol == own.rtol && options.atol == own.atol);
  CHECK(own.max_step == 0.0 && own.interval == 0.0 && own.memory_limit == 0);
  CHECK(own.threads == 0 && options.threads == 1);
  CHECK(own.events == 0 && own.conserve_impulses == 0 && own.energy == 0);
  // Null stands for `bdf` and for `**`.
  CHECK(own.method == nullptr || options.method == own.method);
  CHECK(own.record == nullptr && own.without_count == 0);
  rustscape_fit_options fits{};
  CHECK(rustscape_fit_options_init(&fits, sizeof fits) == RUSTSCAPE_STATUS_OK);
  const FitOptions known;
  CHECK(known.evaluations == fits.evaluations && known.tolerance == fits.tolerance);
  CHECK(known.confidence == fits.confidence);
}

void exceptions_of_the_application() {
  const std::size_t before = object_count();
  try {
    Simulation run = tank(10.0);
    run.run();
    const Results results = run.results();
    CHECK(object_count() > before);
    throw std::logic_error("something else went wrong");
  } catch (const std::logic_error &) {
    CHECK(object_count() == before);
  }
}

void results() {
  Simulation run = tank(200.0);
  run.set("inflow", 0.01);
  run.run();
  // A column keeps its results alive.
  const Column kept = run.results().column("level");
  const Results results = run.results();
  const Column times = results.times();
  CHECK(kept.size() == times.size() && results.size() == times.size() && times.size() > 10);
  CHECK(kept.data() == results.column("level").data());
  CHECK(kept.name() == "level" && kept.si_unit() == "m" && times.name() == "time");
  std::size_t row = 0;
  for (double value : kept) {
    CLOSE(value, level(0.01, drain, times[row++]), 1e-7);
  }
  std::vector<std::string> names;
  for (const Column &column : results) {
    names.push_back(column.name());
    CHECK(column.size() == times.size());
    CHECK((column.name() == "level") == (column.data() == kept.data()));
  }
  CHECK(names.size() == 2 && names.size() == results.columns().size());
  CHECK(results.model() == "tank");
  CLOSE(results.values("level", "mm").back(), 1000.0 * kept.back(), 1e-9);
  CHECK(!results.modes("level") && results.events().empty() && results.mode_changes().empty());
  results.save("results.csv", Units::si);
  CHECK(std::remove("results.csv") == 0);
  FAILS("invalid-request", static_cast<void>(results.column_at(99)));
  FAILS("unknown-name", static_cast<void>(results.column("nothing")));

  Options every = precise(10.0);
  every.interval = 2.5;
  every.record = {"level", "inflow"};
  every.without = {"inflow"};
  every.method = "trapezoidal";
  every.max_step = 0.5;
  Simulation sampled = compile(TANK).simulate(every);
  sampled.run();
  const Results few = sampled.results();
  CHECK(few.size() == 5 && few.columns().size() == 1 && few.times()[1] == 2.5);
}

void modes() {
  Simulation run = compile(LAMP).simulate(precise(2.0));
  run.run();
  const Results results = run.results();
  const std::vector<ModeChange> changes = results.mode_changes();
  CHECK(changes.size() == 2 && !changes[0].from && changes[0].to == "off");
  CHECK(changes[1].from == "off" && changes[1].to == "lit");
  CLOSE(changes[1].time, 1.0, 1e-9);
  const auto names = results.modes(changes[1].chart);
  CHECK(names && *names == (std::vector<std::string>{"off", "lit"}));
  CHECK(results.events().size() == 1);
  const auto [before, after] = results.events().at(0);
  const Column light = results.column("light");
  CHECK(light[before] == 0.0 && light[after] == 60.0);
  CHECK(!run.summary().sources.empty());
}

void errors() {
  const Error error = FAILS(
      "unit-mismatch", static_cast<void>(Project::from_text("wrong.scape", WRONG).model()));
  CHECK(error.file() == "wrong.scape" && error.line() == 9 && error.column() >= 5);
  CHECK(!error.message().empty() && !error.time());
  CHECK(std::string(error.what()).find("v == R;") != std::string::npos);
  CHECK(!error.messages().empty() && error.messages()[0].severity == Severity::error);
  CHECK(error.messages()[0].places.at(0).line == 9);
  CHECK(last_error() && last_error()->code() == "unit-mismatch");
  // The third line has no name before `=`.
  const Error syntax = FAILS("missing-expression", static_cast<void>(Project::from_text(
                                           "x.scape", "component x\n  parameters\n    = 3;\n  end\nend\n")
                                           .model()));
  CHECK(syntax.file() == "x.scape" && syntax.line() == 3);
  clear_last_error();
  CHECK(!last_error());

  Simulation run = tank(1.0);
  FAILS("unknown-name", run.set("outflow", 1.0));
  FAILS("unit-mismatch", run.set("inflow", 1.0, "V"));
  FAILS("not-started", static_cast<void>(run.value("level")));
  FAILS("invalid-argument", run.set(std::string("in\0flow", 7), 1.0));
  FAILS("invalid-argument", run.set("\xff", 1.0));
  FAILS("invalid-argument", run.set_input_function("inflow", std::function<double(double)>()));
  FAILS("invalid-argument", run.set_function("law", nullptr));
  FAILS("invalid-argument", Project::from_text("a.scape", std::string("a\0b", 3)));
}

// An exception that is not one of the standard library.
struct Broken {
  int number;
};

void functions_in_equations() {
  Project project = Project::open(SCENARIO "/sail.scape");
  project.add_function("push", {"s", "m/s"}, "m/s");
  FAILS("duplicate-name", project.add_function("push", {}, "1"));
  Options options;
  options.stop = 4.0;
  options.rtol = 1e-9;
  Simulation run = project.model().compile().simulate(options);
  run.set_function("push", [](Numbers arguments) {
    if (arguments[0] > 3.0) {
      throw Broken{77};
    }
    return 3.0 * arguments[1];
  });
  run.advance_to(2.0);
  // 2 der(v) = 3 v - v
  CLOSE(run.value("v"), std::exp(2.0), 1e-6);
  int caught = 0;
  try {
    run.run();
  } catch (const Broken &broken) {
    caught = broken.number;
  }
  CHECK(caught == 77);
}

void exceptions_pass_through() {
  Simulation run = tank(100.0);
  const auto counter = std::make_shared<int>(0);
  run.set_input_function("inflow", [counter](double time) {
    ++*counter;
    if (time > 25.0) {
      throw Broken{1234};
    }
    return 0.01;
  });
  bool caught = false;
  try {
    run.run();
  } catch (const Broken &broken) {
    caught = broken.number == 1234;
  }
  CHECK(caught && *counter > 25);
  // The interval is a hundredth of the run, so 26 s is the first time after 25 s.
  const std::optional<Error> details = last_error();
  CHECK(details && details->code() == "host-function-failed" && details->time() == 26.0);
  CHECK(run.time() <= 26.0 && run.results().size() > 1);
  CLOSE(run.value("level"), level(0.01, drain, run.time()), 1e-7);

  // The run goes on without it, and the function is destroyed.
  run.set("inflow", 0.01);
  CHECK(counter.use_count() == 1);
  run.run();
  CLOSE(run.value("level"), level(0.01, drain, 100.0), 1e-7);

  // An exception of the library inside a function is not confused with others,
  // and a text that is not UTF-8 does no harm.
  run = tank(10.0);
  run.set_input_function("inflow", [](double) -> double {
    static_cast<void>(Project::from_text("wrong.scape", WRONG).model());
    return 0.0;
  });
  FAILS("unit-mismatch", run.run());
  run.set_input_function("inflow",
                         [](double) -> double { throw std::runtime_error("bad \xff text"); });
  caught = false;
  try {
    run.run();
  } catch (const std::runtime_error &error) {
    caught = std::string(error.what()) == "bad \xff text";
  }
  CHECK(caught);
  run.set_input_function("inflow", [](double) { return std::nan(""); });
  FAILS("invalid-value", run.run());
  clear_last_error();
}

void rates_of_change() {
  Simulation run = compile(SLOPE, {{}, {{"u", "supplied"}}}).simulate(precise(1.0));
  run.set_ramp("u", 1.0, 2000.0, "mV");
  run.advance_to(0.5);
  CLOSE(run.value("y"), 2.0, 1e-9);
  run.set_input_function("u", InputFunction([](double time) { return 1000.0 * time * time; })
                                  .rate([](double time) { return 2000.0 * time; })
                                  .continuous()
                                  .unit("mV"));
  run.run();
  CLOSE(run.value("y"), 2.0, 1e-9);

  int calls = 0;
  Simulation sampled = tank(10.0);
  sampled.set_input_function("inflow", InputFunction([&calls](double) {
                                         ++calls;
                                         return 0.0;
                                       }).every(5.0));
  sampled.run();
  CHECK(calls >= 2 && calls <= 6);
}

void energy() {
  Options options = precise(0.01);
  options.energy = true;
  Simulation run = compile(CIRCUIT).simulate(options);
  run.run();
  const Energy energy = run.energy();
  bool found = false;
  for (const EnergyAccount &account : energy.accounts) {
    if (account.component == "store") {
      found = true;
      CLOSE(account.stored, 12.5e-6 * std::pow(1.0 - std::exp(-10.0), 2.0), 1e-11);
    }
  }
  CHECK(found && !energy.text.empty());
  CLOSE(energy.total.supplied, 25e-6 * (1.0 - std::exp(-10.0)), 1e-11);
}

void explanations() {
  Simulation run = compile(CIRCUIT).simulate(precise(0.01));
  run.run();
  const Explanation change = run.explain_change("store.v", 0.0, 0.0005);
  double sum = change.remainder;
  for (const Reason &reason : change.reasons) {
    sum += reason.value.value_or(0.0);
  }
  CHECK(change.question == "change" && change.component == "store" && !change.doubtful);
  CLOSE(sum, change.after - change.before.value_or(0.0), 1e-9);
  const Explanation value = run.explain_value("series.i", 0.0005);
  CHECK(!value.before && !value.determination.empty() && !value.reasons.empty());
  CHECK(value.text.find("`series.i`") != std::string::npos && value.json.front() == '{');
  const Explanation slow = run.explain_slow(0.0, 0.01);
  CHECK(slow.reasons.at(0).name == "steps" && !slow.reasons.at(0).value);
  CHECK(slow.reasons.at(0).count > 10 && slow.name.empty());
  FAILS("unknown-name", run.explain_value("nothing", 0.0));
  FAILS("invalid-request", run.explain_slow(0.0, 1.0));
}

void points_and_linear_models() {
  Simulation run = tank(200.0);
  run.set("inflow", 0.02);
  OperatingPoint point = run.operating_point();
  CHECK(point.satisfied && !point.equations.empty() && point.equations[0].satisfied);
  CLOSE(point.simulation.value("level"), 0.02 * drain, 1e-9);
  CHECK(point.rates.size() == 1 && point.rates[0].name == "level");

  Trim request;
  request.fixed = {{"level", 0.5}};
  request.free = {{"inflow"}};
  CLOSE(run.trim(request).simulation.value("inflow", "l/s"), 5.0, 1e-9);

  const Linear linear = point.simulation.linearise({"inflow"}, {"level"});
  const auto poles = linear.poles();
  CHECK(poles.size() == 1 && linear.zeros("level", "inflow").empty());
  CLOSE(poles.at(0).real(), -1.0 / (area * drain), 1e-14);
  const StateSpace space = linear.state_space();
  CHECK(space.states.at(0).name == "level" && space.inputs.at(0).name == "inflow");
  CLOSE(space.a(0, 0) * -area * drain, 1.0, 1e-12);
  CLOSE(space.b(0, 0) * space.c(0, 0), 1.0 / area, 1e-12);
  CLOSE(space.d(0, 0), 0.0, 0.0);
  const double corner = 1.0 / (2.0 * std::acos(-1.0) * area * drain);
  const FrequencyResponse response = linear.frequency_response("level", "inflow", {0.0, corner});
  CLOSE(response.real[0], drain, 1e-9);
  CLOSE(response.phase[1], -45.0, 1e-9);
  CLOSE(response.gain_db[1], 20.0 * std::log10(drain / std::sqrt(2.0)), 1e-9);
  CHECK(linear.warnings().empty() && logarithmic(1.0, 100.0, 2).size() == 5);
  FAILS("invalid-argument", static_cast<void>(logarithmic(1.0, 1e300, 4000000000u)));
}

void sweeps() {
  Simulation run = tank(200.0);
  const Design design = Design::grid({{"drain", {50.0, 80.0}}, {"inflow", {0.01, 0.02, 0.03}}});
  CHECK(design.size() == 6 && (design.sample(1) == std::vector<double>{50.0, 0.02}));
  SweepOptions options;
  options.threads = 2;
  options.keep = true;
  std::size_t calls = 0;
  options.progress = [&calls](std::size_t finished, std::size_t count) {
    CHECK(finished == ++calls && count == 6);
  };
  const std::vector<Sample> samples = run.sweep(design, {"level"}, options);
  CHECK(calls == 6 && samples.size() == 6);
  for (const Sample &sample : samples) {
    CHECK(sample.outcome == SampleOutcome::done && !sample.error && sample.results);
    CLOSE(sample.outputs.at(0), level(sample.values[1], sample.values[0], 200.0), 1e-7);
    CHECK(sample.results->times().back() == 200.0);
  }

  // Exceptions of functions belong to the sample, those of progress to the caller.
  run.set_input_function("inflow", [](double time) -> double {
    if (time > 100.0) {
      throw Broken{7};
    }
    return 0.01;
  });
  const std::vector<Sample> broken = run.sweep(Design::list({"drain"}, {{50.0}, {80.0}}), {"level"});
  for (const Sample &sample : broken) {
    CHECK(sample.outcome == SampleOutcome::failed && sample.outputs.empty() && !sample.results);
    CHECK(sample.error && sample.error->code() == "host-function-failed" && sample.original);
    int number = 0;
    try {
      if (sample.original) {
        std::rethrow_exception(sample.original);
      }
    } catch (const Broken &own) {
      number = own.number;
    }
    CHECK(number == 7);
  }
  run.set("inflow", 0.01);
  options.progress = [](std::size_t, std::size_t) { throw Broken{8}; };
  int number = 0;
  try {
    static_cast<void>(run.sweep(design, {"level"}, options));
  } catch (const Broken &own) {
    number = own.number;
  }
  CHECK(number == 8);

  const Canceller canceller;
  canceller.cancel();
  SweepOptions stopped;
  stopped.canceller = &canceller;
  CHECK(run.sweep(design, {"level"}, stopped)[5].outcome == SampleOutcome::cancelled);

  const std::vector<std::pair<std::string, Distribution>> shapes = {
      {"drain", Distribution::normal(100.0, 10.0).within(90.0, 105.0)},
      {"inflow", Distribution::uniform(0.01, 0.02)}};
  const Design random = Design::random(3, 200, shapes);
  for (std::size_t index = 0; index < random.size(); ++index) {
    const std::vector<double> sample = random.sample(index);
    CHECK(sample == Design::random(3, 200, shapes).sample(index));
    CHECK(sample[0] >= 90.0 && sample[0] <= 105.0 && sample[1] >= 0.01 && sample[1] <= 0.02);
  }
  FAILS("invalid-argument", Design::list({"a", "b"}, {{1.0}}));
}

void slopes_and_fits() {
  Simulation slow = tank(200.0);
  Simulation fast = tank(200.0);
  slow.set("inflow", 0.01);
  fast.set("inflow", 0.03);
  const Sensitivities found = slow.sensitivities({"level"}, {"drain", "inflow"}, {50.0, 200.0});
  for (std::size_t k = 0; k < 2; ++k) {
    const double part = found.times[k] / (area * drain);
    const double rest = std::exp(-part);
    CLOSE(found.values(k, 0), level(0.01, drain, found.times[k]), 1e-7);
    CLOSE(found.of("level", "drain")[k], 0.01 * (1.0 - rest - part * rest), 1e-8);
    CLOSE(found.of("level", "inflow")[k], drain * (1.0 - rest), 1e-5);
  }
  FAILS("unknown-name", static_cast<void>(found.of("level", "area")));

  Measurement few{"level", {}};
  Measurement many{"level", {}};
  for (double time : {50.0, 100.0, 200.0}) {
    few.points.emplace_back(time, level(0.01, 80.0, time));
    many.points.emplace_back(time, level(0.03, 80.0, time));
  }
  const Unknown unknown{"drain", 120.0, 10.0, 500.0};
  const Fit alone = slow.fit({few}, {unknown});
  CLOSE(alone.parameters.at(0).value, 80.0, 1e-4);
  const Fit both = fit({{&slow, {few}}, {&fast, {many}}}, {unknown});
  CHECK(both.converged && both.parameters[0].name == "drain" && !both.parameters[0].is_at_bound);
  CLOSE(both.parameters[0].value, 80.0, 1e-4);
  CHECK(both.parameters[0].interval && both.residuals.size() == 6 && both.covariance.rows == 1);
  for (const Residual &residual : both.residuals) {
    CLOSE(residual.measured, level(residual.trial == 0 ? 0.01 : 0.03, 80.0, residual.time), 1e-12);
  }
}

/// A zero or a moved object that the program chose is not the same as nothing.
void descriptors() {
  Simulation run = tank(100.0);
  run.start();
  const Descriptor own = run.linearise({"inflow"}, {"level"}).descriptor();
  std::size_t row = 0;
  std::size_t column = 0;
  while (own.variables.at(column).name != "level") {
    ++column;
  }
  while (own.b(row, 0) == 0.0) {
    ++row;
  }
  // area * der(level) == inflow - level/drain, up to a factor.
  CLOSE(own.e(row, column) / own.b(row, 0), area, 1e-12);
  CLOSE(own.a(row, column) / own.b(row, 0), -1.0 / drain, 1e-12);
  CLOSE(own.c(0, column), 1.0, 0.0);
  CLOSE(own.d(0, 0), 0.0, 0.0);
}

void sweeps_with_functions() {
  Simulation run = tank(100.0);
  run.set("inflow", 0.01);
  const Design design = Design::list({"drain"}, {{50.0}, {100.0}, {200.0}});
  std::atomic<int> calls{0};
  std::size_t told = 0;
  SweepOptions options;
  options.threads = 2;
  options.progress = [&told](std::size_t finished, std::size_t) { told = finished; };
  const auto rest = [&calls](Simulation &own) {
    ++calls;
    const Simulation found = own.operating_point().simulation;
    if (own.value("drain") == 100.0) {
      throw std::out_of_range("not this one");
    }
    return std::vector<double>{found.value("level"), own.value("drain")};
  };
  std::vector<Sample> samples = run.sweep_with(design, 2, rest, options);
  CHECK(calls == 3 && told == 3 && samples.size() == 3);
  CLOSE(samples[0].outputs.at(0), 0.5, 1e-9);
  CLOSE(samples[2].outputs.at(0), 2.0, 1e-9);
  CHECK(samples[2].outputs.at(1) == 200.0 && samples[2].values.at(0) == 200.0);
  CHECK(samples[1].outcome == SampleOutcome::failed && samples[1].outputs.empty());
  CHECK(samples[1].error->code() == "host-function-failed");
  try {
    std::rethrow_exception(samples[1].original);
  } catch (const std::out_of_range &error) {
    CHECK(std::string(error.what()) == "not this one");
  }
  // A run that is moved away is released with its new owner.
  std::optional<Simulation> stolen;
  options = {};
  options.threads = 1;
  samples = run.sweep_with(design, 0, [&stolen](Simulation &own) {
    stolen.emplace(std::move(own));
    return std::vector<double>();
  }, options);
  CHECK(samples[2].outcome == SampleOutcome::done);
  FAILS("invalid-argument", stolen->time());
  stolen.reset();
  samples = run.sweep_with(design, 1, [](Simulation &) { return std::vector<double>(); });
  CHECK(samples[0].error->code() == "host-function-failed");
  CHECK(samples[0].error->message().find("0 numbers instead of 1") != std::string::npos);
  FAILS("invalid-argument", run.sweep_with(design, 1, nullptr));
  options.progress = [](std::size_t, std::size_t) { throw 7; };
  try {
    run.sweep_with(design, 0, [](Simulation &) { return std::vector<double>(); }, options);
    CHECK(false);
  } catch (int own) {
    CHECK(own == 7);
  }
  clear_last_error();
}

// The comments in the files say what to expect.
void verilog_a() {
  Project project = Project::open(SCENARIO "/bench.scape");
  project.add_verilog(SCENARIO "/filter.va").add_discipline("electrical", "foundation.electrical.electrical");
  CHECK(!project.is_digital());
  Simulation run = project.model().compile().simulate(precise(10e-3));
  FAILS("invalid-request", run.finish());
  CHECK(run.run() == Progress::paused);
  CHECK(run.run() == Progress::finished);
  run.finish();
  const std::vector<ModelMessage> written = run.take_messages();
  CHECK(written.size() == 4 && run.take_messages().empty());
  CHECK(written[0].text == "starts with 2 V\n" && written[0].level == Level::output);
  CHECK(written[1].level == Level::info);
  CLOSE(written[3].time, 4e-3, 1e-12);

  const Simulation rest = run.operating_point_for(Analysis::noise).simulation;
  const double pi = std::acos(-1.0);
  const NoiseSpectrum noise = rest.noise("stage.b.v", {}, {1.0, 100.0});
  CHECK(noise.output.name == "stage.b.v" && !noise.input && !noise.input_density);
  CHECK(noise.sources.at(0).label == "thermal" && noise.sources.at(1).component == "stage");
  for (std::size_t index = 0; index < 2; ++index) {
    const double frequency = noise.frequencies[index];
    const double gain = 1e6 / (1.0 + std::pow(2e-3 * pi * frequency, 2));
    CLOSE(noise.contributions(0, index) / (4e-24 * gain), 1.0, 1e-9);
    CLOSE(noise.contributions(1, index) / (1e-21 / frequency * gain), 1.0, 1e-9);
    CLOSE(noise.density[index] / ((4e-24 + 1e-21 / frequency) * gain), 1.0, 1e-9);
  }
  const NoiseTotal total = rest.noise_total("stage.b.v", 1.0, 1e3);
  const double white = 4e-18 * (std::atan(2.0 * pi) - std::atan(2e-3 * pi)) / (2e-3 * pi);
  CLOSE(total.powers.at(0) / white, 1.0, 1e-6);
  CLOSE((total.powers.at(0) + total.powers.at(1)) / total.power, 1.0, 1e-12);
  CLOSE(total.rms * total.rms / total.power, 1.0, 1e-12);
  CHECK(total.band.second == 1e3 && total.output.si_unit == "V");

  const Simulation small = run.operating_point_for(Analysis::frequency).simulation;
  const FrequencyResponse found = small.stimulated("stage.b.v", "ac", {0.0, 100.0});
  const double w = 0.2 * pi;
  CLOSE(found.real.at(0), 1.0, 1e-9);
  CLOSE(found.imaginary.at(1), -w / (1.0 + w * w), 1e-9);

  // Noise referred to an input: a voltage behind the same resistor.
  Project other = Project::from_text("other.scape", INPUT);
  other.add_verilog(SCENARIO "/filter.va");
  Simulation driven = other.model().compile().simulate();
  const Simulation quiet = driven.operating_point_for(Analysis::noise).simulation;
  const NoiseSpectrum referred = quiet.noise("stage.b.v", "u", {1.0, 100.0});
  CHECK(referred.input->name == "u");
  // A current of the resistor counts as a voltage that is 1 kOhm larger.
  CLOSE(referred.input_density->at(1) / ((4e-24 + 1e-23) * 1e6), 1.0, 1e-9);
}

void digital() {
  const Project project = Project::open(SCENARIO "/counter.v");
  CHECK(project.is_digital());
  FAILS("unknown-module", project.digital("none"));
  const DigitalModel model = project.digital({}, {{"LAST", "6"}});
  CHECK(model.warnings().empty());
  DigitalOptions options;
  options.stop = 60e-9;
  options.record = {"counter.*"};
  DigitalSimulation run = model.simulate(options);
  std::size_t arrays = 0;
  for (const DigitalSignal &own : run.signals()) {
    if (own.elements) {
      ++arrays;
      CHECK(own.name == "counter.store" && own.elements->second == 3 && own.range->first == 7);
    }
  }
  CHECK(arrays == 1);
  run.set("counter.enable", 1.0);
  CHECK(run.advance_to(10e-9) == Progress::reached);
  const DigitalSnapshot early = run.snapshot();
  CHECK(run.run() == Progress::paused);
  CLOSE(run.time(), 32.5e-9, 1e-24);
  // The assignments with `<=` of this moment are still to come.
  CLOSE(run.next_time().value(), 32.5e-9, 1e-24);
  CHECK(run.bits("counter.bus") == "0110");
  run.advance_by(0.0);
  CLOSE(run.next_time().value(), 35e-9, 1e-24);
  CHECK(run.take_messages().at(0).text == "full at 6\n");
  CHECK(run.bits("counter.bus") == "0111" && run.value("counter.store[2]") == 18.0);
  CHECK(run.run() == Progress::reached);
  const Trace trace = run.trace("counter.count");
  CHECK(trace.times.size() == 13 && trace.values.back() == 12.0 && trace.bits.back() == "1100");
  CHECK(run.trace("counter.share").bits.empty() && run.trace("counter.full").times.size() == 1);
  run.save("wrapper.fst");
  run.restore(early);
  CHECK(run.trace("counter.count").times.size() == 3);
  run.canceller().cancel();
  CHECK(run.run() == Progress::cancelled);
  run.set_bits("counter.bus", "zzz1");
  run.advance_by(0.0);
  CHECK(run.bits("counter.bus") == "001x");
  run.undrive("counter.bus");
  run.advance_by(0.0);
  CHECK(run.bits("counter.bus") == "0010");
  FAILS("invalid-setting", run.advance_to(std::nan("")));
  options.stop = 0.0;
  FAILS("invalid-setting", model.simulate(options));
  DigitalSimulation whole = model.simulate();
  CHECK(whole.run() == Progress::finished && !whole.next_time());
  FAILS("unknown-value", whole.value("counter.enable"));
}

void amplitudes() {
  const double pi = std::acos(-1.0);
  const double size = 100.0 / std::hypot(2.0, pi);
  CompileOptions options;
  options.phasor = "50 Hz";
  options.rotating = {"theta"};
  Simulation run = compile(COIL, options).simulate(precise(0.2));
  run.run();
  const Results results = run.results();
  CHECK(results.phasor_frequency() == 50.0);
  const std::vector<double> sizes = results.amplitude("i", "mA");
  CHECK(sizes.size() == results.size());
  CLOSE(sizes.back(), 1000.0 * size, 1e-3);
  CLOSE(results.phase("i").back(), -std::atan2(pi, 2.0), 1e-7);
  const std::vector<double> waves = results.waveform("i", {0.18, 0.1925});
  CLOSE(waves.at(1), size * std::sin(100.0 * pi * 0.1925 - std::atan2(pi, 2.0)), 1e-5);
  CHECK(results.waveform("i", {}).empty());
  FAILS("unit-mismatch", results.waveform("i", {0.1}, "V"));
  CHECK(!tank(1.0).results().phasor_frequency());

  options.phasor = 50.0;
  CHECK(options.phasor->hertz() == hertz("50 Hz"));
  options.phasor = 0.0;
  FAILS("invalid-setting", compile(COIL, options));
  options.phasor = std::nullopt;
  FAILS("invalid-setting", compile(COIL, options));
  FAILS("invalid-value", options.phasor = "50 V");
}

/// Two networks with something between them.
Model net(const std::string &coupler) {
  return Project::from_text("net.scape", R"(component net
components
  source = foundation.electrical.sources.ac_voltage(amp = {100, 'V'}, frequency = {50, 'Hz'});
  r = foundation.electrical.elements.resistor(R = {1, 'Ohm'});
  line = )" + coupler + R"(;
  c = foundation.electrical.elements.capacitor(c = {20, 'uF'}, r = {0.1, 'Ohm'});
  load = foundation.electrical.elements.resistor(R = {20, 'Ohm'});
  ground = foundation.electrical.elements.reference;
end
connections
  connect(source.p, r.p);
  connect(r.n, line.p);
  connect(line.n, c.p, load.p);
  connect(source.n, c.n, load.n, ground.V);
end
equations
  assert(load.v < {50, 'V'}, 'too much', Action = simscape.enum.assert.action.warn);
end
end
)")
      .model();
}

void pieces() {
  const std::string coupler = "foundation.electrical.couplers.split_inductor";
  const Model model = net(coupler + "(l = {10, 'mH'}, delay_time = {20, 'us'})");
  Options options;
  options.stop = 0.02;
  options.interval = 1e-4;
  const SplitRun one = model.run_split(options);
  options.threads = 4;
  const SplitRun four = model.run_split(options);
  const std::vector<double> voltage = one.results.values("load.v");
  CHECK(voltage.size() == 201 && voltage == four.results.values("load.v"));
  CHECK(one.couplers.size() == 1 && one.couplers[0].name == "line");
  CHECK(one.couplers[0].error > 0.0 && one.couplers[0].error < 0.03 * one.couplers[0].largest);
  CHECK(one.text.find("2 pieces") != std::string::npos);
  CHECK(!one.warnings.empty() && one.warnings[0].text.find("too much") != std::string::npos);
  options.interval.reset();
  FAILS("cannot-split", model.run_split(options));

  const SplitPlaces found =
      net("foundation.electrical.elements.inductor").places_to_split(options);
  CHECK(found.places.size() == 1 && found.places[0].component == "line");
  CHECK(found.places[0].coupler == coupler && found.places[0].delay_time > 0.0);
  CHECK(!found.places[0].together);
  CHECK(found.text.find("gains nothing") != std::string::npos);
}

void refused_choices() {
  const CompiledModel model = compile(TANK);
  Options options;
  options.interval = 0.0;
  FAILS("invalid-setting", model.simulate(options));
  options = Options();
  options.max_step = 0.0;
  FAILS("invalid-setting", model.simulate(options));
  options = Options();
  options.memory_limit = 0;
  Simulation small = model.simulate(options);
  small.run();
  FAILS("not-in-memory", small.results().column("level"));
  CHECK(small.results().values("level").size() > 2);

  Simulation run = tank(10.0);
  const InputFunction still = InputFunction([](double) { return 0.0; }).every(0.0);
  FAILS("invalid-setting", run.set_input_function("inflow", still));
  const Measurement exact{"level", {{1.0, 0.0}}, 0.0};
  FAILS("general", run.fit({exact}, {{"drain"}}));

  Canceller first;
  const Canceller second = std::move(first);
  SweepOptions sweep;
  sweep.canceller = &first;
  const Design design = Design::list({"drain"}, {{50.0}});
  FAILS("invalid-argument", run.sweep(design, {"level"}, sweep));
  sweep.canceller = &second;
  CHECK(run.sweep(design, {"level"}, sweep).at(0).outcome == SampleOutcome::done);
}

// 5 V charge 1 uF through 1 kilohm. The scenario has the rest.
void mixed() {
  const Project project = Project::open(SCENARIO "/charge.vams");
  CHECK(project.is_mixed() && !project.is_digital());
  MixedOptions options;
  options.links = {{End::pin("go"), End::net("charge.go")}};
  const MixedModel model = project.mixed("charge", {}, options);
  const Converter own = model.converters().at(0);
  CHECK(own.flow == "both" && own.analog == "electrical" && own.digital == "logic");
  CHECK(own.below.size() == 1 && !own.parameters.empty() && !own.rule.empty());
  CHECK(model.digital() && model.warnings().empty() && !model.analog().variables().empty());
  Options run_options;
  run_options.stop = 2e-3;
  run_options.energy = true;
  MixedSimulation run = model.simulate(run_options);
  FAILS("invalid-request", run.trace("charge.go"));
  run.start();
  run.record_digital({"charge.*"}, {"charge.drive"});
  run.set_digital("charge.go", 1.0);
  CHECK(run.advance_to(1e-3) == Progress::reached);
  CLOSE(run.value("out.V", "mV"), 5000.0 * (1.0 - std::exp(-1.0)), 1.0);
  CHECK(run.digital_bits("charge.changes") == "0001" && !run.level(0));
  run.undrive_digital("charge.go");
  run.advance_by(0.0);
  CHECK(run.digital_bits("charge.go") == "0");
  FAILS("invalid-argument", run.level(1));
  run.canceller().cancel();
  CHECK(run.run() == Progress::cancelled);
  CHECK(run.run() == Progress::reached);
  run.finish();
  CHECK(run.signals().size() >= 3 && run.trace("charge.go").bits.back() == "0");
  run.save_digital("mixed.vcd");
  CHECK(run.summary().steps > 0 && !run.energy().accounts.empty() && run.warnings().empty());
  FAILS("invalid-request", Project::from_text("tank.scape", TANK).mixed());
}

void functions_in_coupled_runs() {
  const Model tank = Project::from_text("tank.scape", TANK).model();
  const MixedModel model =
      tank.coupled(nullptr, {{End::threshold("level", 0.05), End::pin("full")}}, {{"drain"}, {}});
  CHECK(!model.digital() && model.pins() == std::vector<std::string>{"full"});
  MixedSimulation run = model.simulate(precise(100.0));
  run.set_input_function("inflow", [](double) { return 0.002; });
  run.set("drain", 50.0);
  const std::vector<Edge> edges = run.exchange({}, 100000000000000);
  // 0.05 = 0.1 (1 - exp(-t / 100))
  CHECK(edges.size() == 1 && edges.at(0).level);
  CLOSE(static_cast<double>(edges.at(0).time) * 1e-12, 100.0 * std::log(2.0), 1e-3);
  CLOSE(run.value("level"), level(0.002, 50.0, 100.0), 1e-6);
  run.set_input_function("inflow", [](double) -> double { throw std::range_error("dry"); });
  try {
    run.advance_by(1.0);
    CHECK(false);
  } catch (const std::range_error &error) {
    CHECK(std::string(error.what()) == "dry");
  }
  FAILS("unknown-name", run.set_function("law", [](Numbers) { return 0.0; }));
}

void netlists() {
  NetlistOptions options;
  options.parameters = {{"r", "1k"}};
  const Netlist netlist = Netlist::from_text(
      "d.cir", "Divider\nv1 in 0 4\nr1 in out {r}\nr2 out 0 3k\n.param r=9k\n.op\n.end\n",
      options);
  CHECK(netlist.title() == "Divider" && netlist.warnings().empty());
  CHECK(netlist.analyses() == std::vector<std::string>{"op"});
  const Table table = netlist.run(0);
  CLOSE(table.column("out.v")[0], 3.0, 1e-9);
  CHECK(table.size() == 1 && table.warnings().empty());
  table.save("divider.csv");
  CLOSE(netlist.model(0).compile().simulate().operating_point().simulation.value("out.v"), 3.0,
        1e-9);
  FAILS("invalid-argument", netlist.run(1));
  options.dialect = "other";
  FAILS("invalid-setting", Netlist::open("d.cir", options));
  FAILS("invalid-setting", Project().set_dialect("other"));
}

// The header of a library for Linux with the mark of the runtime. Nobody loads
// it.
void units() {
  const std::string head("\177ELF\2\1\1\0\0\0\0\0\0\0\0\0\3\0\76\0", 20);
  std::ofstream("fmu.so", std::ios::binary) << head << "rustscape-fmu-runtime-format-1;";
  const Model tank = Project::from_text("tank.scape", TANK).model();
  ExportOptions options;
  options.runtimes = {"fmu.so"};
  options.kinds = "cs";
  options.name = "own";
  static_cast<void>(tank.export_unit("tank.fmu", options));
  options.kinds = "none";
  FAILS("invalid-setting", tank.export_unit("tank.fmu", options));
  Project project;
  UnitOptions use;
  use.step = 0.5;
  use.isolate = true;
  static_cast<void>(project.add_unit("tank.fmu", "part", use));
  CHECK(project.components() == std::vector<std::string>{"part"});
  use.time_limit = 0.0;
  FAILS("invalid-setting", project.add_unit("tank.fmu", "other", use));

  // Only a model with amplitudes has this output.
  const Model coil = Project::from_text("coil.scape", COIL).model();
  options.kinds = "cs";
  options.outputs = {"i.re"};
  FAILS("unknown-name", coil.export_unit("coil.fmu", options));
  options.compile.phasor = "50 Hz";
  options.compile.rotating = {"theta"};
  static_cast<void>(coil.export_unit("coil.fmu", options));
  CHECK(coil.coupled(nullptr, {{End::threshold("P", 700.0), End::pin("hot")}}, options.compile)
            .simulate().results().phasor_frequency() == 50.0);
}

void threads() {
  // One model for several threads, and a run that another thread stops.
  const CompiledModel compiled = compile(TANK, {{"drain"}, {}});
  std::atomic<int> good{0};
  std::vector<std::thread> workers;
  for (int index = 1; index <= 4; ++index) {
    workers.emplace_back([&compiled, &good, index] {
      Simulation run = compiled.simulate(precise(100.0));
      run.set("inflow", 0.01 * index);
      run.run();
      good += std::fabs(run.value("level") - level(0.01 * index, drain, 100.0)) < 1e-6 ? 1 : 0;
    });
  }
  for (std::thread &worker : workers) {
    worker.join();
  }
  CHECK(good == 4);

  Simulation run = compiled.simulate(precise(100.0));
  const Canceller canceller = run.canceller();
  std::atomic<bool> inside{false};
  std::atomic<bool> refused{false};
  run.set_input_function("inflow", [&](double time) {
    if (time >= 50.0 && !inside.exchange(true)) {
      // While the run waits here, another thread cannot use the simulation.
      std::thread([&] {
        try {
          static_cast<void>(run.time());
        } catch (const Error &error) {
          refused = error.code() == "invalid-argument";
        }
        canceller.cancel();
      }).join();
    }
    return 0.01;
  });
  CHECK(run.run() == Progress::cancelled);
  CHECK(refused && run.time() < 100.0);
  CHECK(run.run() == Progress::reached);
  CLOSE(run.value("level"), level(0.01, drain, 100.0), 1e-7);
}

void views() {
  Project project = Project::from_text("pendulum.scape", PENDULUM);
  Simulation run = project.model().compile().simulate();
  run.advance_to(0.1);
  run.save_view("wrapper.html");
  run.save_view("wrapper.html", {"hinge.q"}, "A pendulum");
  std::ifstream page("wrapper.html");
  std::string start;
  CHECK(std::getline(page, start) && start == "<!DOCTYPE html>");
  bool failed = false;
  try {
    run.save_view("wrapper.html", {"nothing"});
  } catch (const Error &) {
    failed = true;
  }
  CHECK(failed);
  std::ofstream("wrapper.urdf") << ROBOT;
  project.add_robot("wrapper.urdf", ".");
}

void watching() {
  const CompiledModel compiled = Project::from_text("leaky.scape", LEAKY).model().compile();
  Options options;
  options.stop = 200.0;
  Simulation run = compiled.simulate(options);
  WatchOptions wanted;
  wanted.variables = {"level"};
  wanted.pace = 1.0;
  wanted.paused = true;
  Watch watch = run.watch(wanted);
  CHECK(watch.bodies().empty() && watch.variables().at(0).name == "level");
  CHECK(watch.is_paused() && watch.pace() == 1.0 && !watch.is_over() && !watch.latest());
  std::thread other([&run] { run.run(); });
  const std::optional<Picture> first = watch.wait(10.0);
  CHECK(first && first->time == 0.0 && first->state == RunState::paused && first->number == 1);
  watch.set_pace(std::nullopt);
  watch.resume();
  other.join();
  const std::optional<Picture> last = watch.latest();
  CHECK(last && last->time == 200.0 && last->state == RunState::resting);
  CHECK(last && last->values.size() == 1 && last->values[0] == run.value("level"));
  CHECK(run.changes().empty() && read_changes(write_changes({})).empty());
  bool failed = false;
  try {
    watch.set_pace(0.0);
  } catch (const Error &) {
    failed = true;
  }
  CHECK(failed);
  { const Simulation gone = std::move(run); }
  CHECK(watch.is_over());

  Simulation unseen = compiled.simulate(options);
  Watch late = unseen.watch({});
  unseen.run();
  { const Simulation gone = std::move(unseen); }
  CHECK(!late.is_over());
  const std::optional<Picture> end = late.latest();
  CHECK(end && end->time == 200.0 && late.is_over());
}

void faults() {
  const Project project = Project::from_text("leaky.scape", LEAKY);
  const Model model = project.model_with_faults("", {{"drain", "50 s/m^2"}}, {"leak(from = call)"});
  const std::vector<Fault> stated = model.stated_faults();
  CHECK(stated.size() == 2 && stated[0].name == "leak" && !stated[0].grows);
  CHECK(stated[0].parameters.size() == 1 && stated[0].parameters[0].value == "0.5");
  Options options;
  options.stop = 200.0;
  options.rtol = 1e-9;
  options.atol = 1e-12;
  Simulation run = model.compile().simulate(options);
  run.start();
  run.start_fault("leak");
  run.run();
  CHECK(run.fault_changes().size() == 1 && run.fault_changes()[0].began);
  // Half of 50 s/m^2 is left, for a time constant of 50 s.
  CHECK(std::fabs(run.value("level") - 0.25 * (1.0 - std::exp(-4.0))) < 1e-7);

  FaultStudy study;
  study.overrides = {{"drain", "50 s/m^2"}};
  study.run = options;
  study.sweep.keep = true;
  FaultTable table = project.fault_study(study);
  CHECK(table.cases.size() == 3 && table.outputs.size() == 1 && table.outputs[0].unit == "cm");
  CHECK(!table.cases[0].began && table.cases[1].began == 0.0 && table.cases[1].results);
  CHECK(std::fabs(table.cases[1].values.at(0) - run.value("level")) < 1e-7);
  CHECK(table.cases[2].outcome == SampleOutcome::failed && table.cases[2].error);
  const FaultTable moved = std::move(table);
  CHECK(moved.to_json(Units::si).front() == '{' && moved.to_text() != moved.to_csv());
  int thrown = 0;
  study.sweep.progress = [](std::size_t, std::size_t) { throw std::runtime_error("enough"); };
  try {
    project.fault_study(study);
  } catch (const std::runtime_error &error) {
    thrown += std::string(error.what()) == "enough" ? 1 : 0;
  }
  try {
    FaultTable().to_csv();
  } catch (const Error &) {
    ++thrown;
  }
  CHECK(thrown == 2);
}

// The mass of the stand is 2700 kg/m^3 times 60 x 40 x 10 mm less a round hole.
void assemblies() {
  const Assembly own = Assembly::open(SCENARIO "/robot/arm.step");
  CHECK(own.warnings().empty() && own.notes().empty());
  AssemblyOptions options;
  std::vector<AssemblyPart> parts = own.parts();
  CHECK(parts.size() == 4 && !parts[0].mass && !parts[0].inertia && parts[0].volume);
  options.density = 2700.0;
  options.masses = {{"arm", "0.8 kg; [20 0 0] mm; [2 3 4] kg*cm^2"}};
  parts = own.parts(options);
  CLOSE(parts[0].mass.value(), 2.7e-6 * (24000.0 - 250.0 * std::acos(-1.0)), 1e-12);
  CLOSE(parts[1].centre->at(0), 0.02, 1e-17);
  CLOSE(parts[1].inertia.value()(2, 2), 4e-4, 1e-18);
  CHECK(!parts[1].problem && parts[3].bodies == std::vector<std::string>{"far"});
  const std::vector<AssemblyFeature> features = own.features("stand");
  CHECK(features[0].kind == "hole" && features[0].radius && !features[0].area);
  CHECK(features[1].kind == "flat" && !features[1].radius && features[1].area);
  const std::vector<AssemblyBody> bodies = own.bodies();
  CHECK(bodies[2].name == "near" && bodies[2].part == "weight#1");
  CLOSE(bodies[2].position[0], 0.12, 1e-15);
  CLOSE(bodies[2].rotation(1, 1), 1.0, 0.0);
  const AssemblyText text = own.accept_clear(own.write(options).text, "stand");
  CHECK(text.changes.empty() && text.text.find("revolute(stand, arm") != std::string::npos);

  FAILS("unreadable-file", Assembly::open("missing.step"));
  FAILS("invalid-step", Assembly::from_text("bad.step", "solid cube"));
  FAILS("unknown-part", own.features("bolt"));
  FAILS("unknown-density", own.write(AssemblyOptions()));
  options.masses = {{"bolt", "1 kg"}};
  FAILS("unknown-part", own.parts(options));
  options.masses = {{"arm", "1 second"}};
  FAILS("invalid-value", own.parts(options));
  FAILS("invalid-argument", own.accept(text.text, {9}));
  Assembly moved = Assembly::open(SCENARIO "/robot/arm.step");
  const Assembly taken = std::move(moved);
  CHECK(taken.bodies().size() == 4);
  FAILS("invalid-argument", moved.bodies());
}

void best_designs() {
  const Project project = Project::from_text("tank.scape", TANK);
  Options options;
  options.stop = 100.0;
  options.rtol = 1e-9;
  options.atol = 1e-12;
  Simulation run = project.model().compile({{"drain"}, {}}).simulate(options);
  run.set("inflow", 0.01);
  DesignProblem problem;
  problem.between("drain", 10.0, 500.0)
      .minimise(Measure::end("drain"))
      .at_least(Measure::end("level"), 0.3);
  const Optimum found = run.optimise(problem);
  const FoundDesign &best = found.best();
  CHECK(found.kept() && found.coverage == Coverage::searched && !found.text.empty());
  const double slowest = best.value("drain");
  CLOSE(0.01 * slowest * (1.0 - std::exp(-100.0 / (2.0 * slowest))), 0.3, 1e-5);
  CHECK(best.limits[0].decides && best.limits[0].price && !best.goals[0].readings[0].time);
  CHECK(best.goals[0].in_case == std::size_t{0} && !best.parameters[0].at);

  // An exception of the function for progress reaches the caller.
  OptimiseOptions search;
  search.progress = [](const SearchProgress &own) {
    if (own.goal && own.design.size() == 1) {
      throw std::runtime_error("enough");
    }
  };
  int thrown = 0;
  try {
    run.optimise(problem, search);
  } catch (const std::runtime_error &error) {
    thrown += std::string(error.what()) == "enough" ? 1 : 0;
  }
  CHECK(thrown == 1);
  // A canceller keeps the best design so far.
  const Canceller canceller;
  search.canceller = &canceller;
  search.progress = [&canceller](const SearchProgress &own) {
    if (own.goal) {
      canceller.cancel();
    }
  };
  CHECK(run.optimise(problem, search).ending == Ending::stopped);

  // Whole numbers and parts, for which a project makes the models.
  DesignProblem parts;
  parts.whole("area", 1, 2)
      .parts("pipe", {{"narrow", {}, {{"drain", "100 s/m^2"}}}, {"wide", {{"drain", 50.0}}}})
      .guess("pipe", 1.0)
      .maximise_in("full", Measure::end("level"))
      .limit(Measure::largest("level"), std::nullopt, 0.5, 0.0, "full")
      .in_case("full", {{"inflow", 0.01}})
      .in_case("empty", {{"inflow", 0.0}});
  DesignStudy study;
  study.run = options;
  const Optimum chosen = project.optimise(parts, study);
  CHECK(chosen.coverage == Coverage::all && chosen.combinations == 4 && chosen.kept());
  CHECK(chosen.best().parameters[1].part == "wide" && chosen.best().value("area") == 1.0);
  CHECK(chosen.best().parameters[0].at == RangeEnd::lower);
  CHECK(chosen.best().parameters[1].neighbours.at(0).part == "narrow");

  DesignProblem wrong;
  wrong.between("drain", 10.0, 500.0).minimise(Measure::end("depth"));
  FAILS("general", run.optimise(wrong));
  FAILS("unknown-name", found.best().value("area"));
  DesignProblem negative;
  negative.between("drain", 10.0, 500.0)
      .minimise(Measure::end("drain"))
      .limit(Measure::end("level"), 0.3, std::nullopt, -1.0);
  FAILS("general", run.optimise(negative));
}

// Radio circuits; `radio.c` and the shared scenario have the numbers.
void radio() {
  // A resistor of 100 ohms in series: S11 = S21 = 1/2, and it takes a half of the power.
  const Network own =
      Network::from_matrices({1e9, 2e9}, {50.0, 50.0}, {1.0, 100.0, 0.0, 1.0, 1.0, 100.0, 0.0, 1.0},
                             "ABCD");
  CHECK(own.ports().size() == 2 && own.frequencies()[1] == 2e9);
  CLOSE(own.element(2, 1)[1].real(), 0.5, 1e-12);
  const Network again = Network::from_text("own.s2p", own.text());
  CLOSE(again.element(1, 1)[0].real(), 0.5, 1e-15);
  FAILS("invalid-argument", Network::from_matrices({1e9}, {50.0}, {}));
  FAILS("invalid-argument", static_cast<void>(own.element(1, 1, "Q")));

  const Line air = Line::uniform({100.0}, {1.0});
  const Network quarter = air.network(0.25, {299792458.0}, {50.0, 200.0});
  CLOSE(std::abs(quarter.element(2, 1)[0]), 1.0, 1e-9);
  CHECK(!air.width() && air.warnings(1e6, 1e9).empty());

  // 0 is a frequency and a temperature, not a missing choice.
  Board board;
  board.permittivity = 4.3;
  board.height = 1.6e-3;
  LineOptions options;
  options.highest = 10e9;
  options.at = 0.0;
  const TimeModel still = Line::on_board("microstrip", board, 3e-3).over_time("s", 0.03, options);
  CHECK(still.text.find("as it is at 0 Hz") != std::string::npos);

  const Project project = Project::open(SCENARIO "/radio");
  const Simulation rest =
      project.model("front").compile().simulate().operating_point().simulation;
  const Network filter = Network::open(SCENARIO "/radio/filter.s2p");
  const auto figure = [&](std::optional<double> temperature) {
    RadioOptions own;
    own.noise = true;
    own.files = {{"filter", &filter, false, temperature}};
    return rest.s_parameters({1e9}, own).noise()[0].figure;
  };
  CHECK(figure(0.0) < figure(std::nullopt) - 0.1);
}

void repeating() {
  const Simulation run = Project::from_text("cube.scape",
                                            "component cube\n"
                                            "  inputs\n    u = {0, 'V'};\n  end\n"
                                            "  variables\n    v = {0, 'V'};\n  end\n"
                                            "  equations\n"
                                            "    v == u + {0.1, '1/V^2'}*u^3;\n"
                                            "  end\nend\n")
                             .model()
                             .compile()
                             .simulate();
  PeriodicOptions options;
  options.drives = {{"u", 0.5, 50.0}, {"u", 0.2, 63.0}};
  const PeriodicState state = run.periodic_state({50.0, 63.0}, options);
  CLOSE(state.amplitude("v", {2, -1}).real(), 0.75 * 0.1 * 0.25 * 0.2, 1e-9);
  FAILS("unknown-name", static_cast<void>(state.spectrum("nothing")));
}

}  // namespace

int main() {
  try {
    models();
    running();
    defaults();
    exceptions_of_the_application();
    results();
    modes();
    errors();
    exceptions_pass_through();
    rates_of_change();
    energy();
    explanations();
    points_and_linear_models();
    sweeps();
    slopes_and_fits();
    descriptors();
    functions_in_equations();
    sweeps_with_functions();
    verilog_a();
    digital();
    amplitudes();
    refused_choices();
    pieces();
    mixed();
    functions_in_coupled_runs();
    netlists();
    units();
    threads();
    views();
    faults();
    watching();
    assemblies();
    best_designs();
    radio();
    repeating();
  } catch (const std::exception &error) {
    ++failures;
    std::printf("an exception was not expected: %s\n", error.what());
  }
  clear_last_error();
  CHECK(object_count() == 0);
  std::printf("%d failures\n", failures);
  return failures == 0 ? 0 : 1;
}
