# Lua

The module `rustscape` runs models from Lua 5.4 and LuaJIT 2.1. Names, options and numbers are the same as in all languages; [what all languages share](../bindings.md) explains them. This page shows what they look like in Lua. A test runs its examples with both versions.

## Install

Files of the [release](../install.md) have the finished module for Lua 5.4 (`rustscape-lua5.4-`) and for LuaJIT (`rustscape-luajit-`). Unpack the one for your system, and tell Lua where it is, on Windows with `?.dll`:

```sh
LUA_CPATH="$PWD/rustscape-lua5.4-0.1.0-x86_64-unknown-linux-gnu/?.so;;" lua my_script.lua
```

With Rust, `luarocks install rustscape` builds it. To build the module from a copy of the repository, you need the current stable [Rust](https://rustup.rs) and, on Linux, a C compiler as linker. At the root of the repository, with [LuaRocks](https://luarocks.org):

```sh
luarocks make crates/rustscape-lua/rustscape-dev-1.rockspec
```

For LuaJIT, tell LuaRocks where it is: `luarocks --lua-version=5.1 --lua-dir=DIRECTORY make ...`. Without LuaRocks, this builds the module for the Lua that runs the script, and writes it into a directory:

```sh
lua crates/rustscape-lua/build.lua build
LUA_CPATH="build/?.so;;" lua my_script.lua
```

On Windows the file is `rustscape.dll`, and it finds Lua in `lua54.dll` or `lua51.dll`.

## A first run

```lua
local rustscape = require "rustscape"

local project = rustscape.from_text("tank.scape", [[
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
]])
local model = project:model("tank", { area = "5000 cm^2" })
local tank = model:compile { adjustable = { "drain" } }

local run = tank:simulate { stop = 120, interval = 30 }
run:set("inflow", 1, "l/s")
run:advance_to(60)
run:set("drain", 200)
run:run()
print(string.format("%.2f cm", run:value("level", "cm"))) --> 12.86 cm
```

`rustscape.open(path)` loads a file or directory, and `rustscape.project()` begins with only the library. `project:model()` without a name builds the only component. Its second argument has values for parameters: texts with units as for `--set` on the command line, or plain numbers.

Functions of `rustscape` are called with a point, and methods of objects with a colon.

## Results

```lua
local results = run:results()
print(#results) --> 5

-- A number gives a row and a name a column.
print(string.format("%.4f", results[3].level)) --> 0.0699
print(string.format("%.4f", results.level[3])) --> 0.0699

for row, time in results:times():each() do
    if row % 2 == 1 then
        print(string.format("%g s: %.1f mm", time, 1000 * results.level[row]))
    end
end
--> 0 s: 0.0 mm
--> 60 s: 69.9 mm
--> 120 s: 128.6 mm
```

- Rows, columns and samples count from 1, as everything in Lua.
- A column reads the values where they are, without a copy. `column:values()` and `results:values(name, unit)` copy them into a table, which is faster if you need many of them.
- `each` goes through a list of the module in both versions of Lua. `ipairs` does this only in Lua 5.4.
- `results:column(name)` also finds variables whose name is that of a method, such as `events`.
- `results:save("tank.csv")` writes the declared units and `results:save("tank.csv", "si")` SI units. The ending chooses CSV, Parquet or Arrow.

## Step by step

A game or an instrument advances a simulation with its own clock, and sets inputs between the steps:

```lua
local game = tank:simulate { stop = 60 }
for frame = 1, 120 do
    game:set("inflow", frame <= 60 and 2 or 0, "l/s")
    game:advance_by(1 / 60)
end
print(string.format("%.3f s, %.2f mm", game:time(), game:value("level", "mm"))) --> 2.000 s, 3.88 mm
```

Set `stop` to the length of the whole run even then, because the longest step of the solver depends on it. Read single values with `value`; `results` in every frame would copy all of them each time.

`advance_to`, `advance_by` and `run` return `"reached"`, or `"cancelled"` if a canceller stopped them. A snapshot goes back:

```lua
local before = game:snapshot()
game:advance_by(10)
game:restore(before)
print(string.format("%.3f s", game:time())) --> 2.000 s
```

## While a run goes on

`advance_for` computes a run in parts that take about as long as you say, and `watch` shows [where the bodies and chosen variables are](../live-view.md) in between. The results are those of a run in one go:

```lua
local run = tank:simulate { stop = 60 }
local watch = run:watch { variables = { "level" } }
repeat
    local ended = run:advance_for(60, 0.02)
    local picture = watch:latest()
    if picture then
        -- Draw `picture.places` and `picture.values` here.
        assert(#picture.places == #watch:bodies())
    end
until ended
print(string.format("%.0f s", run:time())) --> 60 s
```

`watch:pause()`, `watch:resume()`, `watch:set_pace(0.5)` and `watch:set("inflow", 1, "l/s")` steer the run. `run:changes()` has what was changed, and `repeat_changes` lets it happen in another run.

## Errors

Every failure raises an error object. `pcall` catches it, and `tostring` gives the messages with file, line and the place in your script:

```lua
local broken = rustscape.from_text("broken.scape", [[
component broken
  parameters
    R = {1, 'kOhm'};
  end
  variables
    v = {0, 'V'};
  end
  equations
    v == R;
  end
end
]])
local ok, problem = pcall(broken.model, broken)
print(ok, problem.code) --> false unit-mismatch
print(problem.file, problem.line, problem.column) --> broken.scape 9 5
print((tostring(problem):match("[^\n]+"))) --> error[unit-mismatch]: cannot equate `V` and `kOhm`
```

The fields are `code`, `message`, `file`, `line`, `column`, `help`, `time`, `original`, and `messages` with all messages. `where` is the place in the script, and `text` everything without it. Fields that do not apply are nil. `rustscape.is_error(value)` tells whether an error comes from the module.

Unknown options are errors too:

```lua
local ok, problem = pcall(tank.simulate, tank, { stpo = 5 })
print(problem.message) --> `stpo` has no meaning in the options of `simulate`
print((problem.help:match("[^?]+"))) --> did you mean `stop`
```

## Functions as inputs

A function of the time in seconds can supply an input:

```lua
local rain = tank:simulate { stop = 60 }
rain:set_input_function("inflow", function(t)
    return 1 + t / 60
end, { unit = "l/s", every = 5 })
rain:run()
print(string.format("%.1f mm", rain:value("level", "mm"))) --> 108.7 mm
```

The options are `every`, `continuous`, `rate` (a function too) and `unit`. If the function raises an error, the run stops, and `original` is the very value that was raised:

```lua
rain = tank:simulate { stop = 60 }
rain:set_input_function("inflow", function(t)
    if t > 20 then
        error { sensor = 3 }
    end
    return 0.001
end, { every = 5 })
local ok, problem = pcall(rain.run, rain)
print(problem.code, problem.original.sensor, problem.time) --> host-function-failed 3 25.0
```

A function can use other simulations, whose functions can use others again, up to 10 inside each other. It can use neither the simulation that calls it nor `coroutine.yield`. To stop the run without an error, take `local canceller = run:canceller()` before and call `canceller:cancel()` inside.

Equations can call a function too. Declare its name, the units of its arguments and the unit of its result before building the model, and supply it to each run:

```lua
local lake = rustscape.from_text("boat.scape", [[
component boat
  variables
    v = {value = {0, 'm/s'}, priority = priority.high};
  end
  equations
    {2, 's'}*der(v) == wind(time) - v;
  end
end
]])
lake:add_function("wind", { "s" }, "m/s")
local boat = lake:model():compile():simulate { stop = 10 }
boat:set_function("wind", function(t)
    return 1 + t
end)
boat:run()
print(string.format("%.3f m/s", boat:value("v"))) --> 9.007 m/s
```

## Analyses

They begin from a simulation, with its options and present inputs, and leave it as it is.

```lua
local pattern = tank:simulate { stop = 100 }
pattern:set("inflow", 1, "l/s")

-- At rest, and with an input that holds a level.
local point = pattern:operating_point()
print(string.format("%.1f mm", point.simulation:value("level", "mm"))) --> 100.0 mm
point = pattern:trim { fixed = { level = 0.3 }, free = { "inflow" } }
print(string.format("%.1f l/s", point.simulation:value("inflow", "l/s"))) --> 3.0 l/s

local linear = point.simulation:linearise({ "inflow" }, { "level" })
print(string.format("%.3f rad/s", linear:poles()[1].real)) --> -0.020 rad/s
local response = linear:frequency_response("level", "inflow", rustscape.logarithmic(0.001, 1, 10))
print(#response.gain_db) --> 31

local design = rustscape.grid { { "drain", { 50, 100 } }, { "inflow", { 0.001, 0.002 } } }
for _, sample in ipairs(pattern:sweep(design, { "level" })) do
    print(string.format("%g %g: %.4f", sample.values.drain, sample.values.inflow, sample.outputs.level))
end
--> 50 0.001: 0.0491
--> 50 0.002: 0.0982
--> 100 0.001: 0.0865
--> 100 0.002: 0.1729

local found = pattern:sensitivities({ "level" }, { "inflow" }, { 50, 100 })
print(string.format("%.2f %.2f", found.slopes.level.inflow[1], found.slopes.level.inflow[2])) --> 63.21 86.47

local points = { { 25, 0.0787 }, { 50, 0.1264 }, { 100, 0.1729 } }
pattern:set("inflow", 2, "l/s")
local fit = pattern:fit({ { output = "level", points = points } }, { { name = "drain", guess = 80 } })
print(string.format("%.0f s/m^2", fit.parameters[1].value)) --> 100 s/m^2
```

| Request | Written as |
|---|---|
| Values to hold and to find, for `trim` | `{ fixed = { x = 1 }, free = { "u" }, moving = { "s" } }` |
| Something to find, for `trim` and `fit` | its name, or `{ name = "u", guess = 1, bounds = { 0, 2 } }` |
| Every combination; the last name changes fastest | `rustscape.grid { { "R", { 1, 2 } }, { "C", { 3, 4 } } }` |
| Single combinations | `rustscape.list({ "R", "C" }, { { 1, 3 }, { 2, 4 } })` |
| Random values | `rustscape.random(seed, count, { { name = "R", distribution = "normal", mean = 5, deviation = 1 } })` |
| Measurements, for `fit` | `{ { output = "x", points = { { time, value }, ... }, deviation = 0.1 } }` |
| Several simulations in one fit | `rustscape.fit({ { simulation = run, measurements = ... }, ... }, unknowns, options)` |

A distribution is `uniform` with `lower` and `upper`, `normal` with `mean` and `deviation`, or `log_normal` with `median` and `deviation`. The last two can also have bounds.

A sample of a sweep has a `status`: `"done"` with `outputs`, and `results` with the option `keep`; `"failed"` with `error`; or `"cancelled"`. The option `stop` takes an object from `rustscape.stop()`, whose method `stop()` ends the sweep, for example from the function `progress`. A sweep that calls functions of Lua uses one thread, whatever `threads` says; other sweeps use all processors.

Matrices are lists of rows with the fields `rows` and `columns`. To study something other than values at the end of a run, use a function. It gets a run that has the values of the sample and has not started. What it returns is the `value` of the sample:

```lua
local drains = rustscape.grid { { "drain", { 50, 200 } } }
local samples = pattern:sweep_with(drains, function(own)
    local linear = own:operating_point().simulation:linearise({ "inflow" }, { "level" })
    return linear:poles()[1].real
end)
for _, sample in ipairs(samples) do
    print(string.format("%.2f", sample.value))
end
--> -0.04
--> -0.01
```

If the function raises an error, only its sample fails, and `sample.error.original` is what was raised.

`noise(output, frequencies, { input = name })`, `noise_total(output, lowest, highest)` and `stimulated(output, frequencies, { analysis = "ac" })` look at small signals around the present point. Ask the `simulation` of `operating_point_for("noise")` or `operating_point_for("frequency")`.

## Amplitudes at one frequency

With `phasor`, a compiled model computes [amplitudes](../phasors.md) instead of waves, and `rotating` names angles that turn with the network. `phasor` is a number in hertz or a string with a unit. This [coil](../../bindings/scenario/feeder.scape) has a source whose speed settles:

```lua
local feeder = rustscape.open("bindings/scenario/feeder.scape"):model()
local coil = feeder:compile { phasor = "50 Hz", rotating = { "theta" } }:simulate()
coil:advance_to(0.5)
local slow = coil:results()
local sizes = slow:amplitude("i", "A")
print(string.format("%.1f A", sizes[#sizes])) --> 77.1 A
print(string.format("%.1f A", slow:waveform("i", { 0.005 }, "A")[1])) --> 91.8 A
print(slow:phasor_frequency()) --> 50.0
```

`slow:phase("i")` gives the phase in radians.

## Faults

`project:model(component, overrides, faults)` builds a model with [faults](../faults.md), and `project:fault_study` compares several:

```lua
local lamps = rustscape.open("bindings/scenario/faults")
local dimmed = lamps:model("circuit", nil, { "lamp.worn(from = call)" }):compile():simulate { stop = 8e-3 }
dimmed:advance_to(2e-3)
dimmed:start_fault("lamp.worn")
dimmed:run()
local change = dimmed:fault_changes()[1]
print(change.fault, change.time) --> lamp.worn 0.002

local study = lamps:fault_study("circuit", {
    cases = { "lamp.worn", "lamp.broken(from = 1 ms)" },
    outputs = { "coil.i" },
    stop = 50e-3,
})
for _, case in ipairs(study:cases()) do
    local current = case.values and string.format("%.3f", case.values["coil.i"])
    print(#case.faults > 0 and case.faults or "none", case.status, current)
end
--> none done 3.000
--> lamp.worn done 1.000
--> lamp.broken(from = 1 ms) failed nil
```

`model:stated_faults()` lists the faults of the parts. The table of a study also has `outputs()`, `to_csv(units)`, `to_json(units)` and `to_text(units)`. [bindings.md](../bindings.md#faults) has all options; a `progress` function needs one thread, which is then the default.

## Why a run did what it did

A run can say [why it did what it did](../why.md). This asks a [boiler](../../bindings/scenario/boiler.scape) what is behind the heat that it loses after 100 s:

```lua
local boiler = rustscape.open("bindings/scenario/boiler.scape"):model():compile():simulate { stop = 200 }
boiler:run()
for _, reason in ipairs(boiler:explain_value("loss", 100).reasons) do
    print(reason.kind .. " " .. reason.name)
end
--> equation loss = G * (T - room)
--> term G * (T - room)
```

`explain_change(name, from, to)` and `explain_slow(from, to)` answer the other questions. `text` in each answer is for people. [bindings.md](../bindings.md#why-a-run-did-what-it-did) describes the rest.

## Radio circuits

`s_parameters` gives the network between the ports of a model, and `rustscape.network` that of a Touchstone file. A line needs no model. This strip has 50 ohms on a board 1.6 mm thick, and a piece of it lies between ports:

```lua
local board = { permittivity = 4.3, height = 1.6e-3 }
local strip = rustscape.line_with_impedances("microstrip", board, 50, 2.4e9)
print(string.format("%.2f mm wide", 1e3 * strip:width())) --> 3.12 mm wide
local piece = strip:network(0.03, { 1e9, 2.4e9 })
local through = piece:element(2, 1)
print(#through.real, #piece:text() > 0) --> 2 true
```

Complex numbers are tables with the lists or numbers `real` and `imaginary`. `simulation:periodic_state(tones, options)` finds [states that repeat](../periodic.md). [bindings.md](../bindings.md#radio-circuits) lists all operations.

## The best design

`optimise` finds values that make a measure of a run as small or as large as possible while limits hold. This [load](../../bindings/scenario/lift.scape) should come to its place as early as possible, but never more than 5 cm too far:

```lua
local lift = rustscape.open("bindings/scenario/lift.scape")
local best = lift:optimise(nil, {
    parameters = {
        { name = "damping", between = { 1, 40 } },
        { name = "stiffness", list = { 50, 100, 200 } },
    },
    goals = { { smallest = { "reaches", "x", 0.9 } } },
    limits = { { measure = { "largest", "x" }, upper = 1.05 } },
}, { stop = 1 })
local chosen = best.designs[1]
print(string.format("%.2f %.0f", chosen.values.damping, chosen.values.stiffness)) --> 21.65 200
print(chosen.limits[1].decides) --> true
```

`simulation:optimise(problem, options)` does the same with the adjustable parameters of a simulation.

| Part of a problem | Written as |
|---|---|
| Parameters | `{ name = "R", between = { 1, 40 }, guess = 5 }`, `{ name = "teeth", whole = { 12, 40 } }`, `{ name = "R", list = { 1, 2.2, 4.7 } }` |
| | `{ name = "motor", parts = { { name = "small", values = { price = 1 }, settings = { R = "2 Ohm" } }, ... } }` |
| A measure | `{ "end", "x" }`, also with `largest`, `smallest`, `mean` or `integral`; `{ "reaches", "x", 0.9 }`, with `"rising"` or `"falling"` as a fourth item |
| Goals, one or two | `{ smallest = measure }` or `{ largest = measure }`, with `over = "mean"` or `in_case = "heavy"` |
| Limits | `{ measure = measure, lower = 0, upper = 1, tolerance = 0.01, only_in = "heavy" }` |
| Cases | `{ name = "heavy", values = { load = 1.5 } }` |

If no design keeps all limits, `kept` is false and nothing is raised. The option `progress` takes a function, which gets a table with `runs`, `failed`, `goal`, `kept` and `design`. The search then uses one thread. An error in it ends the search and is the `original` of the error that `optimise` raises. An object from `rustscape.stop()`, given as `stop` or, for a project, as `canceller`, ends it with the best design so far. [bindings.md](../bindings.md#the-best-design) describes the options and the answer.

## Verilog

`rustscape.open` also opens programs in Verilog-A and digital Verilog, and `project:add_verilog(path)` adds modules in Verilog-A to components. `run:take_messages()` gives what a program wrote. A design in [digital Verilog](../bindings.md#digital-verilog) has a run of its own:

```lua
local design = rustscape.open("bindings/scenario/counter.v"):digital(nil, { LAST = 2 })
local digital = design:simulate { record = { "counter.*" } }
digital:set("counter.enable", 1)
print(digital:run(), (digital:take_messages()[1].text:gsub("\n", ""))) --> paused full at 2
digital:advance_by(0)
print(string.format("%d", digital:value("counter.count")), digital:bits("counter.count")) --> 3 0011
print(#digital:trace("counter.count").times) --> 4
```

## Digital and analog parts

`project:mixed()` builds a program in Verilog-AMS, and `model:coupled(digital, links)` joins a model with a digital design or with pins of your program. Pins change at exact times, in picoseconds, and their positions count from one. This [program](../../bindings/scenario/charge.vams) charges a capacitor from 0 V to 5 V within 1 ms, and a pin tells when it has 2.5 V:

```lua
local program = rustscape.open("bindings/scenario/charge.vams")
local mixed = program:mixed(nil, nil, { links = {
    { from = { pin = "go" }, to = { net = "charge.go" } },
    { from = { threshold = "out.V", rising = 2.5 }, to = { pin = "half" } },
} })
local both = mixed:simulate { stop = 5e-3, rtol = 1e-8, atol = 1e-10 }
local edges = both:exchange({ { time = 1000000000, pin = 1, level = true } }, 5000000000)
print(mixed:pins()[edges[1].pin], edges[1].level) --> half true
print(string.format("%.3f ms", edges[1].time * 1e-9)) --> 1.693 ms
print(both:digital_bits("charge.changes")) --> 0001
```

The ends of a link are `{ pin = name }`, `{ net = path }`, `{ levels = input, low = 0, high = 5 }`, `{ threshold = variable, rising = 3, falling = 2 }` and `{ number = name }`. [bindings.md](../bindings.md#digital-and-analog-parts) lists what a run can do.

## Large networks

The option `threads` lets several threads compute a [large network](../large-networks.md), and `model:run_split` runs it in pieces, split at the couplers in it. Both give the same numbers with any number of threads:

```lua
local coil = [[
component coil
  components
    source = foundation.electrical.sources.dc_voltage(v0 = {12, 'V'});
    line = foundation.electrical.couplers.split_inductor(l = {10, 'mH'}, delay_time = {20, 'us'});
    load = foundation.electrical.elements.resistor(R = {10, 'Ohm'});
    ground = foundation.electrical.elements.reference;
  end
  connections
    connect(source.p, line.p);
    connect(line.n, load.p);
    connect(source.n, load.n, ground.V);
  end
end
]]
local split = rustscape.from_text("coil.scape", coil):model():run_split {
    stop = 0.01, interval = 1e-4, threads = 2,
}
local current = split.results:column("load.i")
print(string.format("%.3f A", current[#current])) --> 1.200 A
print(split.couplers[1].name) --> line
```

`split.text` is what the command line shows, and `model:places_to_split` proposes places for couplers.

## Netlists, robots and simulation units

`rustscape.netlist(path, options)` and `rustscape.netlist_from_text(name, text, options)` read a [SPICE netlist](../spice.md), which says itself what to compute:

```lua
local filter = rustscape.netlist("bindings/scenario/filter.cir", { dialect = "ltspice" })
print(table.concat(filter:analyses(), " ")) --> op dc ac tran
print(string.format("%.3f", filter:run(1):column("out.v")[1])) --> 2.000
print(string.format("%.3f", filter:run(4):column("out.v")[1])) --> 2.000
```

`netlist:run(k)` gives a table with `columns()` and `column(name)` for `op`, `dc` and `ac`, and the results of a run for `tran`. `project:add_robot(path, meshes)` adds a robot from a file, and its meshes if you name their folder. `run:save_view("run.html", { plots = { "robot.*.q" } })` writes [a page that shows the motion](../multibody.md#a-page-with-the-motion). `project:set_simulator_value("gmin", 1e-12)` answers programs in Verilog-A, and `project:set_dialect("ltspice")` says how to read netlists. `project:add_unit(path, name, { isolate = true })` uses a simulation unit in a process of its own, and `model:export_unit("tank.fmu", { runtimes = { "librustscape_fmu.so" } })` writes one. [bindings.md](../bindings.md#simulation-units) has all options.

`rustscape.assembly(path)` and `rustscape.assembly_from_text(name, text)` read the assembly in a STEP file and make a mechanism from it; [cad.md](../cad.md#in-each-language) has a program.

## Memory

Lua collects all objects, in any order; each keeps what it needs of others. But Lua does not see how large results are and may keep them for long. Release large ones with `close()`, or in Lua 5.4 with `local results <close> = run:results()`. Columns that were taken from them stay valid.

All objects belong to the Lua state that made them. While Lua waits for a call of the module, nothing else runs in this state.
