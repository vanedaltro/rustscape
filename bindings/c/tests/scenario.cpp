// The scenario that every language computes; `bindings/scenario/README.md`
// describes it.

#include <cinttypes>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fstream>
#include <iostream>
#include <iterator>
#include <limits>
#include <sstream>

#include <rustscape.hpp>

using namespace rustscape;

namespace {

// Lines of the file format.
class Record {
 public:
  void section(const std::string &name) { text_ << "section " << name << '\n'; }

  template <typename List>
  void column(const std::string &name, const List &values) {
    text_ << "column " << name << ' ' << values.size() << '\n';
    for (double value : values) {
      text_ << bits(value) << '\n';
    }
  }

  void value(const std::string &name, double value) {
    text_ << "value " << name << ' ' << bits(value) << '\n';
  }

  template <typename T>
  void text(const std::string &name, const T &text) {
    text_ << "text " << name << ' ' << text << '\n';
  }

  void ended(Progress progress, double time) {
    text("ended", progress == Progress::reached    ? "reached"
                  : progress == Progress::paused   ? "paused"
                  : progress == Progress::finished ? "finished"
                                                   : "cancelled");
    value("time", time);
  }

  void messages(const std::vector<ModelMessage> &messages) {
    static const char *const levels[] = {"output", "info", "warning", "error", "fatal"};
    for (const ModelMessage &own : messages) {
      value("message.time", own.time);
      const std::size_t length = own.text.find_last_not_of('\n') + 1;
      text("message", std::string(levels[static_cast<std::size_t>(own.level)]) + ' ' +
                          own.text.substr(0, length));
    }
  }

  std::string finish() const { return "rustscape-scenario 1\n" + text_.str() + "end\n"; }

 private:
  static std::string bits(double value) {
    std::uint64_t own = 0;
    std::memcpy(&own, &value, sizeof own);
    char digits[17];
    std::snprintf(digits, sizeof digits, "%016" PRIx64, own);
    return digits;
  }

  std::ostringstream text_;
};

Options options(double stop) {
  Options options;
  options.stop = stop;
  options.rtol = 1e-7;
  options.atol = 1e-10;
  options.max_step = 5.0;
  options.record = {"T", "on", "loss"};
  return options;
}

double draw(double time) { return 100.0 + 2.0 * time; }

double room(double time) {
  const double part = time / 300.0;
  const double rest = 1.0 - part;
  return 20.0 + part * rest;
}

void runs(Record &record, const CompiledModel &compiled) {
  Simulation run = compiled.simulate(options(300.0));
  run.set_input_function("draw", InputFunction(draw).every(10.0));
  run.set_input_function("room", InputFunction(room).unit("degC").continuous());
  run.advance_to(60.0);
  const Snapshot snapshot = run.snapshot();
  const std::pair<const char *, double> sections[] = {{"run", 8.0}, {"other", 6.0}, {"again", 8.0}};
  for (const auto &[section, conductance] : sections) {
    if (std::strcmp(section, "run") != 0) {
      run.restore(snapshot);
    }
    run.set("G", conductance / 1000.0, "kW/K");
    run.run();
    const Results results = run.results();
    record.section(section);
    record.column("time", results.times());
    for (const char *name : {"T", "on", "loss"}) {
      record.column(name, results.column(name));
    }
    record.value("T", run.value("T", "degC"));
  }
}

void steps(Record &record, const CompiledModel &compiled) {
  Simulation run = compiled.simulate(options(300.0));
  run.start();
  std::vector<double> times;
  std::vector<double> values;
  for (int k = 0; k < 40; ++k) {
    run.set("draw", k % 2 == 0 ? 500.0 : 1500.0);
    run.advance_by(0.25);
    times.push_back(run.time());
    values.push_back(run.value("T"));
  }
  record.section("steps");
  record.column("time", times);
  record.column("T", values);
}

Simulation pattern(const CompiledModel &compiled) {
  Simulation run = compiled.simulate(options(100.0));
  run.set("draw", 1.8, "kW");
  return run;
}

void analyses(Record &record, const Simulation &run) {
  const OperatingPoint point = run.operating_point();
  record.section("rest");
  record.value("T", point.simulation.value("T"));
  record.value("loss", point.simulation.value("loss"));

  const Linear linear = point.simulation.linearise({"draw"}, {"T"});
  record.section("linear");
  for (const std::complex<double> &pole : linear.poles()) {
    record.value("pole.real", pole.real());
    record.value("pole.imaginary", pole.imag());
  }
  const FrequencyResponse response = linear.frequency_response("T", "draw", {0.0, 1e-4, 1e-3});
  record.column("real", response.real);
  record.column("imaginary", response.imaginary);

  SweepOptions two;
  two.threads = 2;
  std::vector<double> ends;
  const Design design = Design::grid({{"G", {4.0, 8.0}}, {"draw", {1000.0, 1500.0}}});
  for (const Sample &sample : run.sweep(design, {"T"}, two)) {
    ends.push_back(sample.outputs.at(0));
  }
  record.section("sweep");
  record.column("T", ends);

  const Sensitivities found = run.sensitivities({"T"}, {"G", "draw"}, {50.0, 100.0});
  record.section("sensitivities");
  record.column("T", found.values.values);
  record.column("G", found.of("T", "G"));
  record.column("draw", found.of("T", "draw"));

  const Measurement measured{"T", {{25.0, 320.25}, {50.0, 320.5}, {75.0, 320.625}, {100.0, 320.75}}};
  const Fit fit = run.fit({measured}, {Unknown{"G", std::nullopt, 1.0, 20.0}});
  record.section("fit");
  record.value("G", fit.parameters.at(0).value);
  record.value("deviation",
               fit.parameters[0].deviation.value_or(std::numeric_limits<double>::quiet_NaN()));
  record.value("sum_of_squares", fit.sum_of_squares);
}

// The error of the tap, which carries a number.
struct TapClosed {
  int number;
};

void errors(Record &record, const CompiledModel &compiled, const std::string &wrong) {
  Simulation run = compiled.simulate(options(300.0));
  run.set_input_function("draw", InputFunction([](double time) {
                                   if (time > 25.0) {
                                     throw TapClosed{42};
                                   }
                                   return 1000.0;
                                 }).every(10.0));
  record.section("function-error");
  try {
    run.run();
  } catch (const TapClosed &tap) {
    const std::optional<Error> error = last_error();
    record.text("code", error.value().code());
    record.value("time", error->time().value());
    record.text("original", tap.number);
  }
  const Results results = run.results();
  record.column("time", results.times());
  record.column("T", results.column("T"));

  record.section("model-error");
  try {
    static_cast<void>(Project::from_text("wrong.scape", wrong).model());
  } catch (const Error &error) {
    record.text("code", error.code());
    record.text("file", error.file().value_or("-"));
    record.text("line", error.line());
    record.text("column", error.column());
  }
}

void matrices(Record &record, const Simulation &run) {
  const Unknown draw{"draw", std::nullopt, 0.0, 2000.0};
  const Simulation point = run.trim({{{"T", 330.0}}, {draw}, {}}).simulation;
  record.section("trim");
  record.value("draw", point.value("draw"));
  record.value("loss", point.value("loss"));

  const Linear linear = point.linearise({"draw", "room"}, {"T", "loss"});
  const StateSpace space = linear.state_space();
  record.section("state-space");
  record.column("a", space.a.values);
  record.column("b", space.b.values);
  record.column("c", space.c.values);
  record.column("d", space.d.values);
  for (const std::complex<double> &zero : linear.zeros("loss", "room")) {
    record.value("zero.real", zero.real());
    record.value("zero.imaginary", zero.imag());
  }
  const Descriptor own = linear.descriptor();
  record.section("descriptor");
  record.column("e", own.e.values);
  record.column("a", own.a.values);
  record.column("b", own.b.values);
  record.column("c", own.c.values);
  record.column("d", own.d.values);
}

void studies(Record &record, const Simulation &run) {
  SweepOptions two;
  two.threads = 2;
  const Design random =
      Design::random(7, 6,
                     {{"G", Distribution::normal(5.0, 1.0).within(4.0, 6.0)},
                      {"draw", Distribution::uniform(1000.0, 1500.0)}});
  std::vector<double> conductances;
  std::vector<double> draws;
  std::vector<double> ends;
  for (const Sample &sample : run.sweep(random, {"T"}, two)) {
    conductances.push_back(sample.values.at(0));
    draws.push_back(sample.values.at(1));
    ends.push_back(sample.outputs.at(0));
  }
  record.section("random");
  record.column("G", conductances);
  record.column("draw", draws);
  record.column("T", ends);

  const Design list = Design::list({"G", "draw"}, {{5.0, 1800.0}, {8.0, 1700.0}, {10.0, 1600.0}});
  const std::vector<Sample> samples =
      run.sweep_with(list, 2, [](Simulation &own) -> std::vector<double> {
        if (own.value("G") == 8.0) {
          throw TapClosed{42};
        }
        const OperatingPoint point = own.operating_point();
        return {point.simulation.value("T"), point.simulation.value("loss")};
      });
  std::vector<double> temperatures;
  std::vector<double> losses;
  for (const Sample &sample : samples) {
    if (sample.outcome == SampleOutcome::done) {
      temperatures.push_back(sample.outputs.at(0));
      losses.push_back(sample.outputs.at(1));
    }
  }
  record.section("study");
  record.column("T", temperatures);
  record.column("loss", losses);
  for (const Sample &sample : samples) {
    if (sample.original) {
      try {
        std::rethrow_exception(sample.original);
      } catch (const TapClosed &tap) {
        record.text("original", tap.number);
      }
    }
  }
}

void sail(Record &record, const std::string &directory) {
  Project project = Project::open(directory + "/sail.scape");
  project.add_function("push", {"s", "m/s"}, "m/s");
  Options own;
  own.stop = 4.0;
  own.rtol = 1e-7;
  own.atol = 1e-10;
  Simulation run = project.model().compile().simulate(own);
  run.set_function("push", [](Numbers arguments) {
    if (arguments[0] > 3.0) {
      throw TapClosed{42};
    }
    return 3.0 * arguments[1] - arguments[0];
  });
  run.advance_to(2.0);
  record.section("equation-function");
  record.value("v", run.value("v"));
  try {
    run.run();
  } catch (const TapClosed &tap) {
    const std::optional<Error> error = last_error();
    record.text("code", error.value().code());
    record.text("original", tap.number);
    record.value("time", error->time().value());
  }
  const Results results = run.results();
  record.column("time", results.times());
  record.column("v", results.column("v"));
}

void bench(Record &record, const std::string &directory) {
  const std::string output = "stage.b.v";
  Project project = Project::open(directory + "/bench.scape");
  project.add_verilog(directory + "/filter.va");
  const CompiledModel compiled = project.model().compile();
  Options own;
  own.stop = 0.01;
  own.record = {output};
  Simulation run = compiled.simulate(own);
  record.section("verilog-a");
  for (int count = 0; count < 2; ++count) {
    const Progress progress = run.run();
    record.ended(progress, run.time());
  }
  run.finish();
  record.messages(run.take_messages());
  const Results results = run.results();
  record.column("time", results.times());
  record.column(output, results.column(output));

  run = compiled.simulate(own);
  const Simulation point = run.operating_point_for(Analysis::noise).simulation;
  const NoiseSpectrum noise = point.noise(output, "", {1.0, 100.0, 10000.0});
  record.section("noise");
  record.column("density", noise.density);
  for (std::size_t row = 0; row < noise.sources.size(); ++row) {
    std::vector<double> values;
    for (std::size_t k = 0; k < noise.contributions.columns; ++k) {
      values.push_back(noise.contributions(row, k));
    }
    record.column(noise.sources[row].label, values);
  }
  const NoiseTotal total = point.noise_total(output, 1.0, 1000.0);
  record.value("rms", total.rms);
  record.column("powers", total.powers);

  const FrequencyResponse found =
      run.operating_point_for(Analysis::frequency).simulation.stimulated(output, "ac",
                                                                         {0.0, 100.0});
  record.section("stimulated");
  record.column("real", found.real);
  record.column("imaginary", found.imaginary);
}

void counter(Record &record, const std::string &directory) {
  const DigitalModel model = Project::open(directory + "/counter.v").digital("", {{"LAST", "6"}});
  DigitalOptions own;
  own.stop = 60e-9;
  own.record = {"counter.*"};
  DigitalSimulation run = model.simulate(own);
  run.set("counter.enable", 1.0);
  record.section("digital");
  for (int count = 0; count < 2; ++count) {
    const Progress progress = run.run();
    record.ended(progress, run.time());
  }
  record.messages(run.take_messages());
  const Trace trace = run.trace("counter.count");
  record.column("time", trace.times);
  record.column("count", trace.values);
  record.text("count", trace.bits.back());
  run.set("counter.enable", 0.0);
  run.set_bits("counter.bus", "01xz");
  run.advance_by(0.0);
  record.text("bus", run.bits("counter.bus"));
  record.text("level", run.bits("counter.level"));
}

std::string compute(const std::string &directory) {
  std::ifstream file(directory + "/wrong.scape", std::ios::binary);
  const std::string wrong((std::istreambuf_iterator<char>(file)), std::istreambuf_iterator<char>());
  const CompiledModel compiled = Project::open(directory + "/boiler.scape")
                                     .model("", {{"C", "8 kJ/K"}})
                                     .compile({{"G"}, {}});
  Record record;
  runs(record, compiled);
  steps(record, compiled);
  const Simulation run = pattern(compiled);
  analyses(record, run);
  errors(record, compiled, wrong);
  matrices(record, run);
  studies(record, run);
  sail(record, directory);
  bench(record, directory);
  counter(record, directory);
  return record.finish();
}

}  // namespace

int main(int count, char **arguments) {
  if (count != 3) {
    std::cerr << "name the directory of the models and the file to write\n";
    return 2;
  }
  try {
    const std::string text = compute(arguments[1]);
    std::ofstream file(arguments[2], std::ios::binary);
    file << text;
    file.close();
    return file.good() ? 0 : 1;
  } catch (const std::exception &error) {
    std::cerr << error.what() << '\n';
    return 1;
  }
}
