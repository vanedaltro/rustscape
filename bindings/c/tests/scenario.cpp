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

void analyses(Record &record, const CompiledModel &compiled) {
  Simulation run = compiled.simulate(options(100.0));
  run.set("draw", 1.8, "kW");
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

std::string compute(const std::string &directory) {
  std::ifstream file(directory + "/wrong.scape", std::ios::binary);
  const std::string wrong((std::istreambuf_iterator<char>(file)), std::istreambuf_iterator<char>());
  const CompiledModel compiled = Project::open(directory + "/boiler.scape")
                                     .model("", {{"C", "8 kJ/K"}})
                                     .compile({{"G"}, {}});
  Record record;
  runs(record, compiled);
  steps(record, compiled);
  analyses(record, compiled);
  errors(record, compiled, wrong);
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
