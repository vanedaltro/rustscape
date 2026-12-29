// The scenario that every language computes; `bindings/scenario/README.md`
// describes it.

#include <cinttypes>
#include <complex>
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

  void edges(const std::vector<Edge> &edges) {
    for (const Edge &own : edges) {
      text_ << "text edge " << own.pin << ' ' << own.time << ' ' << own.level << '\n';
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

std::string joined(const std::vector<std::string> &words) {
  std::string text;
  for (const std::string &word : words) {
    text += (text.empty() ? "" : " ") + word;
  }
  return text;
}

Options exact(double stop, std::vector<std::string> names) {
  Options own;
  own.stop = stop;
  own.rtol = 1e-8;
  own.atol = 1e-10;
  own.record = std::move(names);
  return own;
}

void charge(Record &record, const std::string &directory) {
  MixedOptions options;
  options.links = {{End::pin("go"), End::net("charge.go")},
                   {End::threshold("out.V", 2.5), End::pin("half")}};
  const MixedModel model =
      Project::open(directory + "/charge.vams").mixed("", {{"r1.r", "1900"}}, options);
  record.section("mixed");
  for (const Converter &own : model.converters()) {
    record.text("converter", own.path + ' ' + own.module + ' ' + own.above);
  }
  record.text("pins", joined(model.pins()));
  MixedSimulation run = model.simulate(exact(8e-3, {"out.V"}));
  run.record_digital({"charge.*"});
  std::vector<Edge> seen = run.exchange({{1000000000, 0, true}}, 2000000000);
  record.messages(run.take_messages());
  const MixedSnapshot snapshot = run.snapshot();
  for (const Edge &own : run.exchange({}, 6000000000)) {
    seen.push_back(own);
  }
  record.edges(seen);
  record.value("out.V", run.value("out.V"));
  record.value("changes", run.digital_value("charge.changes"));
  run.restore(snapshot);
  record.edges(run.exchange({{2500000000, 0, false}}, 5000000000));
  const Progress progress = run.run();
  record.ended(progress, run.time());
  record.messages(run.take_messages());
  const Results results = run.results();
  record.column("time", results.times());
  record.column("out.V", results.column("out.V"));
  const Trace trace = run.trace("charge.go");
  record.column("go.time", trace.times);
  record.text("go", joined(trace.bits));
  record.text("level", run.level(1));
}

void relay(Record &record, const std::string &directory) {
  const DigitalModel digital = Project::open(directory + "/relay.v").digital();
  const MixedModel model =
      Project::open(directory + "/lag.scape")
          .model()
          .coupled(&digital, {{End::net("relay.on"), End::levels("u", 0.0, 1.0)},
                              {End::threshold("v", 0.6, 0.4), End::net("relay.high")},
                              {End::net("relay.on"), End::pin("on")}});
  MixedSimulation run = model.simulate(exact(3e-3, {"**"}));
  record.section("coupled");
  record.edges(run.exchange({}, 2000000000));
  record.value("v", run.value("v"));
  record.value("switched", run.digital_value("relay.switched"));
  run.set_digital_bits("relay.on", "0");
  run.advance_by(1e-4);
  record.value("v.later", run.value("v"));
  record.text("on", run.digital_bits("relay.on"));
}

void filter(Record &record, const std::string &directory) {
  NetlistOptions reading;
  reading.dialect = "ltspice";
  reading.parameters = {{"c", "2u"}};
  const Netlist netlist = Netlist::open(directory + "/filter.cir", reading);
  Options options;
  options.record = {"out.v"};
  record.section("netlist");
  const std::vector<std::string> analyses = netlist.analyses();
  for (std::size_t index = 0; index < analyses.size(); ++index) {
    const std::string &name = analyses[index];
    record.text("analysis", name);
    if (name == "tran") {
      Simulation run = netlist.simulate(index, options);
      run.run();
      const Results results = run.results();
      record.column("tran.time", results.times());
      record.column("tran.out.v", results.column("out.v"));
    } else {
      const Table table = netlist.run(index, options);
      for (const Table::Head &head : table.heads()) {
        record.column(name + '.' + head.name, table.column(head.name));
      }
    }
  }
}

void parts(Record &record, const std::string &directory) {
  Project project = Project::open(directory + "/swing.scape");
  project.add_robot(directory + "/arm.urdf");
  Options options;
  options.stop = 2.0;
  options.record = {"robot.hinge.q"};
  Simulation run = project.model().compile().simulate(options);
  run.run();
  const Results results = run.results();
  record.section("robot");
  record.column("time", results.times());
  record.column("robot.hinge.q", results.column("robot.hinge.q"));

  Project probe = Project::open(directory + "/probe.scape");
  probe.add_verilog(directory + "/leak.va").set_simulator_value("gmin", 0.001);
  Simulation rest = probe.model().compile().simulate();
  rest.start();
  record.section("simulator-value");
  record.value("source.i", rest.value("source.i"));
}

void feeder(Record &record, const std::string &directory) {
  CompileOptions compiling;
  Options options;
  options.stop = 0.5;
  compiling.phasor = "50 Hz";
  compiling.rotating = {"theta"};
  const Project project = Project::open(directory + "/feeder.scape");
  Simulation run = project.model().compile(compiling).simulate(options);
  run.run();
  const Results results = run.results();
  record.section("phasor");
  record.column("time", results.times());
  for (const char *name : {"i.re", "T", "P"}) {
    record.column(name, results.column(name));
  }
  record.column("amplitude", results.amplitude("i", "mA"));
  record.column("phase", results.phase("i"));
  record.column("waveform", results.waveform("i", {0.0, 0.001, 0.25, 0.5}, "mA"));
  record.value("frequency", results.phasor_frequency().value_or(0.0));
}

void reach(Record &record, const std::string &directory) {
  Options options;
  options.stop = 1.0;
  options.record = {"arm.**"};
  const Project project = Project::open(directory + "/reach");
  Simulation run = project.model("reach").compile().simulate(options);
  run.run();
  const Results results = run.results();
  record.section("mechanism");
  record.column("time", results.times());
  for (const char *name : {"arm.shoulder.q", "arm.elbow.effort", "arm.bearing.fz"}) {
    record.column(name, results.column(name));
  }
  record.value("arm.tip.x", run.value("arm.tip.x", "mm"));
}

void faults(Record &record, const std::string &directory) {
  Options options;
  options.stop = 8e-3;
  options.rtol = 1e-8;
  options.atol = 1e-10;
  options.record = {"coil.i"};
  const Project project = Project::open(directory + "/faults");
  const Model model = project.model_with_faults(
      "circuit", {},
      {"lamp.worn(factor = 5, from = coil.i > {2, 'A'}, growth = 1 ms)",
       "open(coil.p, from = call)"});
  record.section("faults");
  for (const Fault &own : model.stated_faults()) {
    record.text("fault", own.name + (own.grows ? " 1 " : " 0 ") + own.description);
    for (const Fault::Parameter &parameter : own.parameters) {
      record.text("parameter", parameter.name + " " + parameter.value);
    }
  }
  Simulation run = model.compile().simulate(options);
  run.advance_to(5e-3);
  run.start_fault("open(coil.p)");
  run.advance_to(6e-3);
  run.end_fault("open(coil.p)");
  run.run();
  const Results results = run.results();
  record.column("time", results.times());
  record.column("coil.i", results.column("coil.i"));
  for (const FaultChange &own : run.fault_changes()) {
    record.text("change", own.fault + (own.began ? " 1" : " 0"));
    record.value("change.time", own.time);
  }

  FaultStudy study;
  study.component = "circuit";
  study.cases = {"lamp.worn",
                 "lamp.dark(from = 3 ms) + touch(lamp.p, lamp.n, from = 5 ms, until = 6 ms)",
                 "lamp.broken(from = 1 ms)"};
  study.outputs = {"coil.i", "max(lamp.v)"};
  study.run = options;
  study.sweep.threads = 2;
  const FaultTable table = project.fault_study(study);
  record.section("fault-study");
  for (const FaultCase &own : table.cases) {
    record.text("case",
                (own.outcome == SampleOutcome::done ? "done " : "failed ") + own.faults);
    record.column("values", own.values);
    if (own.error) {
      record.text("code", own.error->code());
    }
  }
  std::istringstream lines(table.to_csv());
  for (std::string line; std::getline(lines, line);) {
    record.text("csv", line);
  }
}

void lines(Record &record, const std::string &text) {
  std::istringstream lines(text);
  for (std::string line; std::getline(lines, line);) {
    record.text("line", line);
  }
}

// Runs the motor with a text of the arm.
void drive(Record &record, const std::string &folder, const std::string &text) {
  Options options;
  options.stop = 0.3;
  options.record = {"arm.shoulder.w"};
  Project project = Project::open(folder);
  project.add_text(folder + "/arm.scape", text);
  Simulation run = project.model("drive").compile().simulate(options);
  run.run();
  const Results results = run.results();
  record.column("time", results.times());
  record.column("arm.shoulder.w", results.column("arm.shoulder.w"));
}

void assembly(Record &record, const std::string &directory) {
  const std::string folder = directory + "/robot";
  const Assembly own = Assembly::open(folder + "/arm.step");
  AssemblyOptions options;
  options.name = "arm";
  options.density = 2700.0;
  options.masses = {{"weight#1", "5 g"}};
  record.section("assembly");
  for (const AssemblyPart &part : own.parts(options)) {
    record.text("part", part.name);
    record.value("volume", part.volume.value());
    record.value("mass", part.mass.value());
    record.column("centre", part.centre.value());
    record.column("inertia", part.inertia.value().values);
  }
  for (const AssemblyFeature &feature : own.features("arm")) {
    record.text("feature", feature.kind);
    record.column("position", feature.position);
  }
  for (const AssemblyJoint &joint : own.joints()) {
    record.text("joint", joint.kind + ' ' + joint.confidence + (joint.clear ? " 1 " : " 0 ") +
                             joint.bodies[0] + ' ' + joint.bodies[1]);
    record.column("position", joint.position);
    record.column("axis", joint.axis);
  }
  const std::string text =
      own.accept(own.write(options).text,
                 {{0, "shoulder"}, {1, "", "fixed"}, {2, "far_seat", "fixed"}}, "stand")
          .text;
  lines(record, text);
  drive(record, folder, text);

  AssemblyOptions newer;
  newer.file = "arm_new.step";
  const AssemblyText found = Assembly::open(folder + "/arm_new.step").update(text, newer);
  record.section("assembly-update");
  for (const AssemblyChange &change : found.changes) {
    std::string words = change.kind;
    for (const std::string &body : change.bodies) {
      words += ' ' + body;
    }
    record.text("change", words);
  }
  lines(record, found.text);
  drive(record, folder, found.text);
}

void picture(Record &record, Watch &watch) {
  const std::optional<Picture> own = watch.latest();
  if (!own) {
    throw std::runtime_error("a run that rests has a picture");
  }
  record.value("time", own->time);
  record.column("values", own->values);
  std::vector<double> places;
  for (const Pose &place : own->places) {
    places.insert(places.end(), place.position.begin(), place.position.end());
    places.insert(places.end(), place.turn.begin(), place.turn.end());
  }
  record.column("places", places);
}

void watched(Record &record, const std::string &directory) {
  Options options;
  options.stop = 1.0;
  options.record = {"arm.shoulder.q"};
  const Project project = Project::open(directory + "/reach");
  const CompiledModel compiled = project.model("reach").compile({{"winding.R"}, {}});
  Simulation run = compiled.simulate(options);
  WatchOptions wanted;
  wanted.variables = {"arm.tip.x"};
  Watch watch = run.watch(wanted);
  record.section("watch");
  for (const std::string &body : watch.bodies()) {
    record.text("body", body);
  }
  while (!run.advance_for(0.5, 0.0)) {
  }
  picture(record, watch);
  watch.set("winding.R", 0.01, "kOhm");
  while (!run.advance_for(1.0, 0.0)) {
  }
  picture(record, watch);
  for (const InputChange &own : run.changes()) {
    record.text("change", own.name);
    record.value("change.time", own.time);
    record.value("change.value", own.value);
  }
  Simulation again = compiled.simulate(options);
  again.repeat(read_changes(write_changes(run.changes())));
  again.advance_to(0.5);
  again.advance_to(1.0);
  const Results results = again.results();
  record.column("time", results.times());
  record.column("arm.shoulder.q", results.column("arm.shoulder.q"));
}

const char *word(bool kept) { return kept ? "kept" : "missed"; }

std::vector<double> flat(const std::vector<Reading> &readings) {
  std::vector<double> list;
  for (const Reading &own : readings) {
    list.push_back(own.value.value_or(-1.0));
    list.push_back(own.time.value_or(-1.0));
  }
  return list;
}

std::string code(const Message &own) { return own.code == "general" ? "-" : own.code; }

// Everything about the best design.
void optimum(Record &record, const Optimum &found) {
  static const char *const endings[] = {"complete", "settled", "runs-used", "stopped"};
  static const char *const coverages[] = {"searched", "all", "each"};
  std::ostringstream text;
  text << endings[static_cast<std::size_t>(found.ending)] << ' '
       << coverages[static_cast<std::size_t>(found.coverage)] << ' ' << found.combinations << ' '
       << found.starts << ' ' << found.reached << ' ' << found.runs << ' ' << found.failed;
  record.text("found", text.str());
  for (std::size_t position : found.conflict) {
    record.text("conflict", position);
  }
  for (const FoundDesign &design : found.designs) {
    record.text("design", word(design.kept));
    for (const FoundParameter &own : design.parameters) {
      const char *at = !own.at ? "-" : *own.at == RangeEnd::lower ? "lowest" : "highest";
      record.text("parameter", own.name + ' ' + (own.unit.empty() ? "-" : own.unit) + ' ' +
                                   own.part.value_or("-") + ' ' + at);
      record.value("value", own.value);
      record.column("slopes", own.slopes);
      for (const Neighbour &other : own.neighbours) {
        record.text("neighbour", other.part.value_or("-") + ' ' + word(other.kept));
        record.value("value", other.value);
        record.column("goals", other.goals);
      }
    }
    for (const FoundGoal &own : design.goals) {
      record.text("goal", own.in_case ? std::to_string(*own.in_case) : "mean");
      record.value("value", own.value.value_or(-1.0));
      record.column("readings", flat(own.readings));
    }
    for (const FoundLimit &own : design.limits) {
      record.text("limit", own.text);
      record.text("state", std::string(word(own.kept)) + (own.decides ? " decides " : " - ") +
                               std::to_string(own.in_case));
      record.value("margin", own.margin.value_or(-1.0));
      record.value("price", own.price.value_or(-1.0));
      record.column("readings", flat(own.readings));
    }
  }
  for (const FailedDesign &own : found.failures) {
    record.text("failure", std::to_string(own.in_case) + ' ' + code(own.errors.at(0)));
    record.column("values", own.values);
  }
  for (const Message &own : found.notes) {
    record.text("note", code(own));
  }
}

// The limits and cases of the sections `design` and `design-conflict`.
void add_limits(DesignProblem &problem) {
  problem.at_most(Measure::largest("x"), 1.05)
      .limit(Measure::end("v"), std::nullopt, 0.2, 0.001, "heavy")
      .limit(Measure::integral("v"), 0.9, 1.1)
      .in_case("light", {{"load", 1.0}})
      .in_case("heavy", {{"load", 1.5}});
}

void designs(Record &record, const std::string &directory) {
  const Project project = Project::open(directory + "/lift.scape");
  Options options;
  options.stop = 1.0;
  options.rtol = 1e-8;
  options.atol = 1e-10;
  const Simulation run =
      project.model().compile({{"damping", "stiffness", "load"}, {}}).simulate(options);
  OptimiseOptions search;
  search.starts = 2;
  search.seed = 3;
  search.threads = 2;
  DesignProblem problem;
  problem.between("damping", 1.0, 40.0)
      .guess("damping", 10.0)
      .list("stiffness", {50.0, 100.0, 200.0})
      .minimise(Measure::reaches("x", 0.9));
  add_limits(problem);
  record.section("design");
  optimum(record, run.optimise(problem, search));

  DesignProblem curve;
  curve.whole("filters", 2, 3)
      .list("damping", {10.0, 15.0, 25.0})
      .parts("motor", {{"broken", {{"price", -1.0}}},
                       {"small", {{"price", 1.0}}, {{"strength", "1"}}},
                       {"big", {{"price", 2.0}}, {{"strength", "2.5"}}}})
      .minimise(Measure::end("cost"))
      .minimise(Measure::reaches("x", 0.9, Way::rising))
      .at_most(Measure::largest("x"), 1.05)
      .at_most(Measure::end("noise"), 1.5);
  DesignStudy study;
  study.component = "lift";
  study.overrides = {{"lag", "4 ms"}};
  study.run = options;
  study.search.points = 4;
  study.search.threads = 2;
  record.section("design-curve");
  optimum(record, project.optimise(curve, study));

  DesignProblem conflict;
  conflict.between("damping", 1.0, 3.0).maximise_mean(Measure::mean("x"));
  add_limits(conflict);
  record.section("design-conflict");
  optimum(record, run.optimise(conflict, search));
}

void answer(Record &record, const Explanation &own) {
  const auto word = [](const std::string &text) { return text.empty() ? std::string("-") : text; };
  record.text("answer", own.question + ' ' + word(own.determination) + (own.doubtful ? " 1" : " 0") +
                            (own.solved ? " 1" : " 0"));
  record.value("from", own.from);
  record.value("to", own.to);
  record.value("before", own.before.value_or(-1.0));
  record.value("after", own.after);
  record.value("remainder", own.remainder);
  for (const Reason &reason : own.reasons) {
    std::ostringstream line;
    line << reason.level << ' ' << reason.kind << ' ' << reason.count << ' ' << reason.line << ' '
         << reason.column << ' ' << word(reason.component) << ' ' << word(reason.name);
    record.text("reason", line.str());
    record.value("value", reason.value.value_or(-1.0));
    record.value("time", reason.time.value_or(-1.0));
    for (const std::string &name : reason.variables) {
      record.text("variable", name);
    }
  }
}

void why(Record &record, const CompiledModel &compiled) {
  Simulation run = compiled.simulate(options(200.0));
  run.set("draw", 1500.0);
  run.advance_to(60.0);
  run.set("G", 7.0);
  run.advance_to(120.0);
  run.set("draw", 400.0);
  run.run();
  record.section("why");
  answer(record, run.explain_value("T", 200.0));
  answer(record, run.explain_value("loss", 100.0));
  answer(record, run.explain_change("T", 50.0, 200.0));
  answer(record, run.explain_slow(100.0, 200.0));
}

Options options_until(double stop) {
  Options own;
  own.stop = stop;
  return own;
}

void complex(Record &record, const std::string &name,
             const std::vector<std::complex<double>> &own) {
  std::vector<double> real;
  std::vector<double> imaginary;
  for (const std::complex<double> &number : own) {
    real.push_back(number.real());
    imaginary.push_back(number.imag());
  }
  record.column(name + ".real", real);
  record.column(name + ".imaginary", imaginary);
}

template <typename T, typename Pick>
void picked(Record &record, const std::string &name, const std::vector<T> &all, Pick pick) {
  std::vector<double> list;
  for (const T &own : all) {
    list.push_back(pick(own));
  }
  record.column(name, list);
}

void component_lines(Record &record, const std::string &text) {
  std::istringstream stream(text);
  for (std::string line; std::getline(stream, line);) {
    if (!line.empty()) {
      record.text("line", line);
    }
  }
}

void codes(Record &record, const std::vector<Message> &warnings) {
  for (const Message &own : warnings) {
    record.text("warning", own.code.empty() ? "-" : own.code);
  }
}

void over_time(Record &record, const TimeModel &own) {
  component_lines(record, own.text);
  record.value("error", own.error);
  record.value("worst", own.worst);
  record.value("states", static_cast<double>(own.states));
  record.column("delays", own.delays);
}

template <typename Function>
void failure(Record &record, Function function) {
  try {
    function();
  } catch (const Error &error) {
    record.text("error", error.code());
  }
}

void radio(Record &record, const std::string &directory) {
  const Network file = Network::open(directory + "/radio/filter.s2p");
  const Simulation run = Project::open(directory + "/radio")
                             .model("front")
                             .compile()
                             .simulate(options_until(1.0))
                             .operating_point()
                             .simulation;
  RadioOptions options;
  options.files = {{"filter", &file, true}};
  options.noise = true;
  options.group_delay = true;
  options.temperature = 300.0;
  options.temperatures = {{"amplifier.entry", 77.0}};
  const Network own = run.s_parameters({0.5e9, 1.25e9, 3e9, 5e9}, options);
  record.section("radio");
  for (const std::string &port : own.ports()) {
    record.text("port", port);
  }
  complex(record, "references", own.references());
  for (std::size_t to = 1; to <= 2; ++to) {
    for (std::size_t from = 1; from <= 2; ++from) {
      complex(record, "S", own.element(to, from));
    }
  }
  record.column("decibels", own.decibels(2, 1));
  record.column("delay", own.group_delay(2, 1));
  record.column("gains", own.largest_gains());
  const std::vector<Stability> stable = own.stability();
  picked(record, "k", stable, [](const Stability &own) { return own.k; });
  picked(record, "delta", stable, [](const Stability &own) { return own.delta; });
  picked(record, "mu", stable, [](const Stability &own) { return own.mu; });
  picked(record, "mu_source", stable, [](const Stability &own) { return own.mu_source; });
  picked(record, "available", stable,
         [](const Stability &own) { return own.available_gain.value_or(-1.0); });
  picked(record, "stable", stable, [](const Stability &own) { return own.stable_gain; });
  const std::vector<NoiseParameters> noise = own.noise(2, 1);
  picked(record, "figure", noise, [](const NoiseParameters &own) { return own.figure; });
  picked(record, "minimum_figure", noise,
         [](const NoiseParameters &own) { return own.minimum_figure; });
  picked(record, "minimum", noise, [](const NoiseParameters &own) { return own.minimum; });
  std::vector<std::complex<double>> best;
  for (const NoiseParameters &point : noise) {
    best.push_back(point.best_source);
  }
  complex(record, "best", best);
  picked(record, "resistance", noise, [](const NoiseParameters &own) { return own.resistance; });
  codes(record, own.warnings());
  complex(record, "Y", own.element(1, 2, "Y"));
  component_lines(record, own.text({"2", "", "MA", "MHz", 9}));
  complex(record, "other", own.renormalised({{60.0, 10.0}}).element(2, 1));
  complex(record, "chain", file.then(file).element(2, 1));
  failure(record, [&own] { own.element(3, 1); });

  record.section("network-file");
  over_time(record, file.over_time("filter", {0.001, 12, {}}));
}

void waves(Record &record, const Line &line, double frequency) {
  for (const LineWave &own : line.waves(frequency)) {
    record.column("wave", std::vector<double>{own.impedance, own.permittivity, own.conductor,
                                              own.dielectric, own.wavelength});
  }
}

void strips(Record &record) {
  record.section("line");
  const Board board{4.3, 0.0016, 35e-6, 0.02, 5.8e7, 1e-6};
  const Line strip = Line::with_impedances("microstrip", board, {50.0}, 2e9);
  record.value("width", strip.width().value_or(-1.0));
  record.value("open_end", strip.open_end().value_or(-1.0));
  waves(record, strip, 2e9);
  const Network network = strip.network(0.03, {1e9, 2e9, 20e9}, {50.0, 75.0});
  complex(record, "S", network.element(1, 1));
  complex(record, "S", network.element(2, 1));
  codes(record, strip.warnings(0.1e9, 50e9));
  over_time(record, strip.over_time("strip", 0.03, {10e9, 2e9, 0.002, 20}));

  Board plain;
  plain.permittivity = 2.2;
  plain.height = 0.001;
  waves(record, Line::on_board("coupled-stripline", plain, 0.001, 0.0003), 2e9);
  const Line pair = Line::uniform({60.0, 42.0}, {3.2, 2.8}, {5.0, 0.001, 0.0001, 0.01, 2e9});
  waves(record, pair, 1e9);
  complex(record, "S", pair.network(0.1, {1e9}).element(4, 1));
}

void share(Record &record, const std::string &name, const std::optional<Share> &own) {
  record.value(name, own ? own->value : -1.0);
  record.text(name, own && !own->variable.empty() ? own->variable : "-");
}

void repeating(Record &record, const std::string &directory) {
  const Project project = Project::open(directory + "/radio");
  const Simulation run = project.model("mixer").compile().simulate(options_until(1.0));
  PeriodicOptions options;
  options.harmonics = {5};
  options.order = 6;
  options.tolerance = 1e-10;
  options.drives = {{"signal", 0.01, 1e9}, {"carrier", 0.5, 1.1e9, 0.25, 0.02}};
  const PeriodicState state = run.periodic_state({1e9, 1.1e9}, options);
  record.section("periodic");
  record.column("tones", state.tones());
  const auto products = state.products();
  picked(record, "a", products, [](const auto &own) { return static_cast<double>(own.first.a); });
  picked(record, "b", products, [](const auto &own) { return static_cast<double>(own.first.b); });
  picked(record, "frequency", products, [](const auto &own) { return own.second; });
  record.text("unit", state.unit("output.v"));
  complex(record, "spectrum", state.spectrum("output.v", "mV"));
  const std::complex<double> amplitude = state.amplitude("output.v", {-1, 2});
  record.value("amplitude.real", amplitude.real());
  record.value("amplitude.imaginary", amplitude.imag());
  record.value("value", state.value("output.v", 1e-10));
  const auto [times, values] = state.waveform("output.v", 7);
  record.column("times", times);
  record.column("values", values);
  record.column("power", state.power("output.v", "output.i"));
  const std::complex<double> gain = state.gain("output.v", {-1, 2}, "signal", 1);
  record.value("gain.real", gain.real());
  record.value("gain.imaginary", gain.imag());
  const PeriodicAccuracy accuracy = state.accuracy();
  share(record, "omitted", accuracy.omitted);
  share(record, "truncation", accuracy.truncation);
  share(record, "aliasing", accuracy.aliasing);
  share(record, "highest", accuracy.highest);
  record.value("residual", accuracy.residual);
  codes(record, state.warnings());
  const Followed followed = run.follow_periodic(state, 2);
  share(record, "first", followed.first);
  share(record, "last", followed.last);
  failure(record, [&state] { static_cast<void>(state.unit("nothing")); });

  PeriodicOptions other;
  other.oscillation = "x";
  const PeriodicState beat = project.model("beat")
                                 .compile()
                                 .simulate(options_until(1.0))
                                 .periodic_state({150e3}, other);
  record.column("tones", beat.tones());
  complex(record, "spectrum", beat.spectrum("x"));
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
  charge(record, directory);
  relay(record, directory);
  filter(record, directory);
  parts(record, directory);
  feeder(record, directory);
  reach(record, directory);
  faults(record, directory);
  assembly(record, directory);
  watched(record, directory);
  designs(record, directory);
  why(record, compiled);
  radio(record, directory);
  strips(record);
  repeating(record, directory);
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
