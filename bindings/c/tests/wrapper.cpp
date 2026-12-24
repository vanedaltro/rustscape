// Uses every part of the C++ interface. The expected numbers are the closed
// forms in `models.h`.

#include <atomic>
#include <cmath>
#include <cstdio>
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
    points_and_linear_models();
    sweeps();
    slopes_and_fits();
    refused_choices();
    threads();
  } catch (const std::exception &error) {
    ++failures;
    std::printf("an exception was not expected: %s\n", error.what());
  }
  clear_last_error();
  CHECK(object_count() == 0);
  std::printf("%d failures\n", failures);
  return failures == 0 ? 0 : 1;
}
