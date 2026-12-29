# rustscape in C++

`rustscape.hpp` is a C++17 interface with the [four concepts of all bindings](../bindings.md). It has only headers and uses the C library, so programs can be compiled with another compiler than the library. [c.md](c.md#install) says how to install it.

```cmake
find_package(rustscape REQUIRED)
target_link_libraries(program PRIVATE rustscape::cpp)    # or rustscape::cpp_static
```

## First program

```cpp
#include <cstdio>

#include <rustscape.hpp>

const char *const tank = R"(
component tank
  inputs
    inflow = {0, 'm^3/s'};
  end
  parameters
    area = {2, 'm^2'};
    drain = {100, 's/m^2'};
  end
  variables
    level = {value = {0, 'm'}, priority = priority.high};
  end
  equations
    area*der(level) == inflow - level/drain;
  end
end
)";

int main() {
  const auto project = rustscape::Project::from_text("tank.scape", tank);
  const auto compiled = project.model("tank", {{"area", "15000 cm^2"}}).compile();

  rustscape::Options options;
  options.stop = 300.0;
  options.interval = 100.0;
  auto run = compiled.simulate(options);
  run.set("inflow", 10.0, "l/s");
  run.run();

  const auto results = run.results();
  for (const auto &column : results) {
    std::printf("%s [%s]:", column.name().c_str(), column.si_unit().c_str());
    for (double value : column) {
      std::printf(" %.3f", value);
    }
    std::printf("\n");
  }
}
```

```text
inflow [m^3/s]: 0.010 0.010 0.010 0.010
level [m]: 0.000 0.487 0.736 0.865
```

`Project::open` reads a file or a directory.

- Objects can be moved but not copied, and release themselves. An object that was moved away throws an `Error` when it is used.
- A later object keeps what it needs of an earlier one. That is why the project and the model above can disappear.
- A `Column` gives the numbers of the results without a copy, in SI units, and keeps them alive. `results.values("level", "mm")` copies and converts.
- An empty text as unit stands for the SI unit.
- Values that are not known are missing `std::optional`s, which the header finds by NaN. Do not compile it with `-ffast-math` or `-ffinite-math-only`, with which a compiler may assume that there is no NaN and no infinity.

## Errors and exceptions

Failures throw `rustscape::Error` with `code()`, `message()`, `file()`, `line()`, `column()`, `help()`, `time()` and all `messages()`. `what()` is the complete text with source lines.

If a function of the program throws, the run stops at the last good step, and its caller gets this exception itself, whatever type it has. `rustscape::last_error()` then tells more, such as the time.

```cpp
#include <cstdio>

#include <rustscape.hpp>

const char *const tank = R"(
component tank
  inputs
    inflow = {0, 'm^3/s'};
  end
  variables
    level = {value = {0, 'm'}, priority = priority.high};
  end
  equations
    {2, 'm^2'}*der(level) == inflow;
  end
end
)";

struct PumpBroke {
  int serial_number;
};

int main() {
  auto run = rustscape::Project::from_text("tank.scape", tank).model().compile().simulate();
  try {
    run.set("inflow", 1.0, "kg/s");
  } catch (const rustscape::Error &error) {
    std::printf("%s\n", error.code().c_str());
  }

  run.set_input_function("inflow", rustscape::InputFunction([](double time) {
                                     if (time > 6.0) {
                                       throw PumpBroke{1234};
                                     }
                                     return 0.1;
                                   }).every(1.0));
  try {
    run.run();
  } catch (const PumpBroke &pump) {
    std::printf("pump %d broke at %.0f s\n", pump.serial_number,
                rustscape::last_error()->time().value());
  }

  // The run goes on with another pump.
  run.set("inflow", 0.2);
  run.run();
  std::printf("%.2f m\n", run.value("level"));
}
```

```text
unit-mismatch
pump 1234 broke at 7 s
0.65 m
```

The library keeps the last error of each thread, and with it the exception. `rustscape::clear_last_error()` forgets both. Do this before unloading a library that the type of the exception belongs to.

## Functions

`set_input_function` takes a function of time. `InputFunction` has the choices `every`, `continuous`, `rate` and `unit`. `Project::add_function("wind", {"s"}, "m/s")` declares a function that equations call as `wind(time)`, with the units of its arguments and its result. `set_function` supplies it to a simulation; it takes a `rustscape::Numbers`, the list of the arguments. Functions are kept as long as a simulation, snapshot or study needs them, so what they capture by reference must live as long.

A function can be called by several threads at the same time during a sweep, unless `threads` is 1.

## Analyses

```cpp
#include <cmath>
#include <cstdio>

#include <rustscape.hpp>

const char *const tank = R"(
component tank
  inputs
    inflow = {0, 'm^3/s'};
  end
  parameters
    drain = {100, 's/m^2'};
  end
  variables
    level = {value = {0, 'm'}, priority = priority.high};
  end
  equations
    {2, 'm^2'}*der(level) == inflow - level/drain;
  end
end
)";

int main() {
  rustscape::CompileOptions adjustable;
  adjustable.adjustable = {"drain"};
  const auto compiled =
      rustscape::Project::from_text("tank.scape", tank).model().compile(adjustable);
  rustscape::Options options;
  options.stop = 200.0;
  auto run = compiled.simulate(options);
  run.set("inflow", 0.01);

  // Where it comes to rest, and how fast it returns there.
  const auto rest = run.operating_point();
  const auto linear = rest.simulation.linearise({"inflow"}, {"level"});
  std::printf("rests at %.2f m, pole at %.4f 1/s\n", rest.simulation.value("level"),
              linear.poles().at(0).real());

  // The level after 200 s with several drains.
  const auto design = rustscape::Design::grid({{"drain", {50.0, 100.0}}});
  for (const auto &sample : run.sweep(design, {"level"})) {
    std::printf("drain %3.0f: %.3f m\n", sample.values[0], sample.outputs.at(0));
  }

  // The drain that explains a measurement.
  rustscape::Measurement measured{"level", {{200.0, 0.5}}};
  const auto fit = run.fit({measured}, {{"drain", 60.0, 10.0, 500.0}});
  const double drain = fit.parameters[0].value;
  std::printf("%s\n", std::fabs(0.01 * drain * (1.0 - std::exp(-100.0 / drain)) - 0.5) < 1e-4
                          ? "the fit agrees"
                          : "the fit is wrong");
}
```

```text
rests at 1.00 m, pole at -0.0050 1/s
drain  50: 0.432 m
drain 100: 0.632 m
the fit agrees
```

`trim`, `sensitivities`, `noise`, `noise_total`, `stimulated` and the free function `fit` for several simulations work alike. `sweep_with(design, count, function)` calls a function with a simulation for each sample, and keeps the `count` numbers that it returns. [bindings.md](../bindings.md#analyses) describes them.

If a sample of a sweep fails, it has the outcome `failed`, an `error` and, if a function threw, the exception as `original`. If `progress` throws, the sweep stops and its caller gets the exception. A `Canceller` stops a run or a sweep from another thread.

## Amplitudes at one frequency

With `phasor`, a compiled model computes [amplitudes](../phasors.md) instead of waves, and `rotating` names angles that turn with the network. `phasor` takes a number in hertz or a text with a unit. This [coil](../../bindings/scenario/feeder.scape) has a source whose speed settles:

```cpp
#include <cstdio>

#include <rustscape.hpp>

int main() {
  rustscape::CompileOptions options;
  options.phasor = "50 Hz";
  options.rotating = {"theta"};
  const auto project = rustscape::Project::open("../bindings/scenario/feeder.scape");
  auto run = project.model().compile(options).simulate();
  run.advance_to(0.5);
  const auto results = run.results();
  std::printf("%.1f A, and %.1f A at 5 ms\n", results.amplitude("i").back(),
              results.waveform("i", {0.005})[0]);
}
```

```text
77.1 A, and 91.8 A at 5 ms
```

`phase` gives the phase in radians, and `phasor_frequency` the frequency, or nothing for a model without phasors.

## Faults

`Project::model_with_faults` builds a model with [faults](../faults.md), and `Project::fault_study` compares several:

```cpp
#include <cstdio>

#include <rustscape.hpp>

int main() {
  const auto project = rustscape::Project::open("../bindings/scenario/faults");
  rustscape::FaultStudy study;
  study.component = "circuit";
  study.cases = {"lamp.worn", "lamp.broken(from = 1 ms)"};
  study.outputs = {"coil.i"};
  study.run.stop = 50e-3;
  const rustscape::FaultTable table = project.fault_study(study);
  for (const rustscape::FaultCase &own : table.cases) {
    if (own.error) {
      std::printf("%s failed: %s\n", own.faults.c_str(), own.error->code().c_str());
    } else {
      std::printf("%s %.3f A\n", own.faults.empty() ? "none" : own.faults.c_str(), own.values[0]);
    }
  }
}
```

```text
none 3.000 A
lamp.worn 1.000 A
lamp.broken(from = 1 ms) failed: no-solution
```

`Model::stated_faults` lists the faults of the parts. `Simulation::start_fault` and `end_fault` call a fault that was chosen with `from = call`, and `fault_changes` tells what began and ended. [bindings.md](../bindings.md#faults) describes all of them.

## Why a run did what it did

A run can say [why it did what it did](../why.md). This asks a [boiler](../../bindings/scenario/boiler.scape) what is behind the heat that it loses after 5 s:

```cpp
#include <cstdio>

#include <rustscape.hpp>

int main() {
  const auto project = rustscape::Project::open("../bindings/scenario/boiler.scape");
  auto run = project.model().compile().simulate();
  run.run();
  for (const rustscape::Reason &own : run.explain_value("loss", 5.0).reasons) {
    std::printf("%s %s\n", own.kind.c_str(), own.name.c_str());
  }
}
```

```text
equation loss = G * (T - room)
term G * (T - room)
```

`explain_change` and `explain_slow` answer the other questions. `text` in each answer is for people. [bindings.md](../bindings.md#why-a-run-did-what-it-did) describes the rest.

## Radio circuits

`Simulation::s_parameters` gives the `Network` between the ports of a model, and `Network::open` reads one from a Touchstone file. A `Line` is a cable or a strip on a board, here one with 50 ohms:

```cpp
#include <cstdio>

#include <rustscape.hpp>

int main() {
  rustscape::Board board;
  board.permittivity = 4.3;
  board.height = 1.6e-3;
  const auto strip = rustscape::Line::with_impedances("microstrip", board, {50.0}, 2.4e9);
  std::printf("%.2f mm wide\n", 1e3 * strip.width().value());
  const rustscape::Network piece = strip.network(0.03, {1e9, 2.4e9});
  std::printf("matched: %s\n", piece.decibels(1, 1)[1] < -40.0 ? "yes" : "no");
}
```

```text
3.12 mm wide
matched: yes
```

`Simulation::periodic_state` finds [states that repeat](../periodic.md) as a `PeriodicState`. [bindings.md](../bindings.md#radio-circuits) lists all operations.

## The best design

A `DesignProblem` says what can be chosen, what for, and what must hold. This [load](../../bindings/scenario/lift.scape) should come to its place as early as possible, but never more than 5 cm too far:

```cpp
#include <cstdio>

#include <rustscape.hpp>

int main() {
  using rustscape::Measure;
  const auto project = rustscape::Project::open("../bindings/scenario/lift.scape");
  rustscape::DesignProblem problem;
  problem.between("damping", 1.0, 40.0)
      .list("stiffness", {50.0, 100.0, 200.0})
      .minimise(Measure::reaches("x", 0.9))
      .at_most(Measure::largest("x"), 1.05);
  rustscape::DesignStudy study;
  study.run.stop = 1.0;
  const rustscape::Optimum found = project.optimise(problem, study);
  for (const rustscape::FoundParameter &own : found.best().parameters) {
    std::printf("%s = %.2f %s\n", own.name.c_str(), own.value, own.unit.c_str());
  }
  std::printf("the limit %s\n", found.best().limits[0].decides ? "decides" : "does not matter");
}
```

```text
damping = 21.65 N*s/m
stiffness = 200.00 N/m
the limit decides
```

`Simulation::optimise` does the same with the adjustable parameters of a simulation. If no design keeps all limits, `kept()` is false and nothing is thrown. `OptimiseOptions` has a function `progress`; an exception that it throws ends the search and reaches the caller. A `Canceller` ends it with the best design so far. [bindings.md](../bindings.md#the-best-design) describes the problem, the options and the answer.

## Verilog

`Project::open` also opens programs in Verilog-A and digital Verilog, and `add_verilog` adds modules in Verilog-A to components. `take_messages` gives what a program wrote. A design in [digital Verilog](../bindings.md#digital-verilog) has a `DigitalModel` and a `DigitalSimulation`. This program runs a [counter](../../bindings/scenario/counter.v) whose clock rises at 2.5 ns and every 5 ns after it:

```cpp
#include <cstdio>

#include <rustscape.hpp>

int main() {
  const auto project = rustscape::Project::open("../bindings/scenario/counter.v");
  auto run = project.digital().simulate();
  run.set("counter.enable", 1.0);
  run.advance_to(20e-9);
  std::printf("%.0f or %s\n", run.value("counter.count"), run.bits("counter.count").c_str());
}
```

```text
4 or 0100
```

## Digital and analog parts

`Project::mixed` builds a program in Verilog-AMS, and `Model::coupled` joins a model with a digital design or with pins of your program. Pins change at exact times, in picoseconds. This [program](../../bindings/scenario/charge.vams) charges a capacitor from 0 V to 5 V within 1 ms, and a pin tells when it has 2.5 V:

```cpp
#include <cstdio>

#include <rustscape.hpp>

int main() {
  using rustscape::End;
  rustscape::MixedOptions options;
  options.links = {{End::pin("go"), End::net("charge.go")},
                   {End::threshold("out.V", 2.5), End::pin("half")}};
  const auto model = rustscape::Project::open("../bindings/scenario/charge.vams").mixed("", {}, options);
  rustscape::Options precise;
  precise.stop = 5e-3;
  precise.rtol = 1e-8;
  auto run = model.simulate(precise);
  for (const auto &edge : run.exchange({{1000000000, 0, true}}, 5000000000)) {
    std::printf("%s %d at %.3f ms\n", model.pins()[edge.pin].c_str(), edge.level, 1e-9 * static_cast<double>(edge.time));
  }
}
```

```text
half 1 at 1.693 ms
```

## Netlists, robots and simulation units

`Netlist::open` reads a [SPICE netlist](../spice.md), which says itself what to compute. `run` gives a `Table` for an operating point, a sweep or a frequency response, and `simulate` a `Simulation` for an analysis over time:

```cpp
#include <cstdio>

#include <rustscape.hpp>

int main() {
  rustscape::NetlistOptions options;
  options.dialect = "ltspice";
  const auto netlist = rustscape::Netlist::open("../bindings/scenario/filter.cir", options);
  for (std::size_t k = 0; k < netlist.analyses().size(); ++k) {
    std::printf("%s ", netlist.analyses()[k].c_str());
  }
  std::printf("%.3f\n", netlist.run(0).column("out.v")[0]);
}
```

```text
op dc ac tran 2.000
```

`Project::add_robot` adds a robot from a file, and its meshes if you name their folder. `Simulation::save_view` writes [a page that shows the motion](../multibody.md#a-page-with-the-motion). `set_simulator_value` answers programs in Verilog-A, and `set_dialect` says how to read netlists. `Project::add_unit` uses a simulation unit, in a process of its own if `UnitOptions::isolate` is set, and `Model::export_unit` writes one. [bindings.md](../bindings.md#simulation-units) has all options.

`Assembly::open` reads the assembly in a STEP file and makes a mechanism from it; [cad.md](../cad.md#in-each-language) has a program.

## While a run goes on

`Simulation::watch` gives a `Watch`, which shows [a run while another thread computes it](../live-view.md): `wait` or `latest` give a `Picture` with the places of the bodies and the values of chosen variables, and `pause`, `resume`, `set_pace` and `set` steer the run. With one thread, call `advance_for` again and again, and look in between. `changes` has the inputs that were changed, and `repeat` lets this happen in another run. [bindings.md](../bindings.md#looking-at-a-run) has all operations.

## Threads

A simulation can move to another thread, but only one can use it at a time; a second one gets an `Error`. A `Watch` can be used while it runs. Everything else can be shared.

`Options::threads` lets several threads compute a [large network](../large-networks.md), with the same results. `Model::run_split` runs it in pieces, split at the couplers in it, and `Model::places_to_split` proposes places for couplers.

[c.md](c.md#what-the-library-notices-and-what-it-cannot) says which mistakes the library notices.
