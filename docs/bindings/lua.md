# Lua

The module `rustscape` runs models from Lua 5.4 and LuaJIT 2.1. Names, options and numbers are the same as in all languages; [what all languages share](../bindings.md) explains them. This page shows what they look like in Lua. A test runs its examples with both versions.

## Install

The module is built from source. You need the current stable [Rust](https://rustup.rs) and, on Linux, a C compiler as linker. At the root of the repository, with [LuaRocks](https://luarocks.org):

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

## Memory

Lua collects all objects, in any order; each keeps what it needs of others. But Lua does not see how large results are and may keep them for long. Release large ones with `close()`, or in Lua 5.4 with `local results <close> = run:results()`. Columns that were taken from them stay valid.

All objects belong to the Lua state that made them. While Lua waits for a call of the module, nothing else runs in this state.
