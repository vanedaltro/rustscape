-- The scenario that every language computes; `bindings/scenario/README.md`
-- describes it. Run it at the root of the repository:
--
--     lua crates/rustscape-lua/examples/scenario.lua FILE

local rustscape = require "rustscape"

local directory = "bindings/scenario/"

-- The 16 hexadecimal digits of a number, the sign and exponent first.
local digits
if string.pack then
    function digits(number)
        return string.format("%016x", (string.unpack("<i8", string.pack("<d", number))))
    end
else
    local ffi = require "ffi"
    local both = ffi.new "union { double number; uint32_t halves[2]; }"
    local high = ffi.abi "le" and 1 or 0
    function digits(number)
        both.number = number
        return bit.tohex(both.halves[high]) .. bit.tohex(both.halves[1 - high])
    end
end

local lines = { "rustscape-scenario 1" }

local function line(...)
    lines[#lines + 1] = table.concat({ ... }, " ")
end

local function section(name)
    line("section", name)
end

local function column(name, values)
    line("column", name, string.format("%d", #values))
    for k = 1, #values do
        lines[#lines + 1] = digits(values[k])
    end
end

local function value(name, number)
    line("value", name, digits(number))
end

local function text(name, words)
    line("text", name, words)
end

-- The elements of a matrix, row by row.
local function matrices(own, names)
    for name in names:gmatch "." do
        local values = {}
        for row = 1, own[name].rows do
            for k = 1, own[name].columns do
                values[#values + 1] = own[name][row][k]
            end
        end
        column(name, values)
    end
end

local function ended(progress, time)
    text("ended", progress)
    value("time", time)
end

local function messages(list)
    for _, own in ipairs(list) do
        value("message.time", own.time)
        text("message", own.level .. " " .. own.text:gsub("\n+$", ""))
    end
end

local function edges(list)
    for _, own in ipairs(list) do
        -- Lua counts pins from one.
        text("edge", string.format("%d %d %d", own.pin - 1, own.time, own.level and 1 or 0))
    end
end

-- The number that an error carries.
local function original(problem)
    text("original", string.format("%d", problem.original.number))
end

local function options(stop)
    return {
        stop = stop or 300,
        rtol = 1e-7,
        atol = 1e-10,
        max_step = 5,
        record = { "T", "on", "loss" },
    }
end

local project = rustscape.open(directory .. "boiler.scape")
local compiled = project:model(nil, { C = "8 kJ/K" }):compile { adjustable = { "G" } }

-- Sections `run`, `other` and `again`.
do
    local run = compiled:simulate(options())
    run:set_input_function("draw", function(t)
        return 100 + 2 * t
    end, { every = 10 })
    run:set_input_function("room", function(t)
        local p = t / 300
        return 20 + p * (1 - p)
    end, { unit = "degC", continuous = true })
    run:advance_to(60)
    local snapshot = run:snapshot()
    for _, own in ipairs { { "run", 8 }, { "other", 6 }, { "again", 8 } } do
        if own[1] ~= "run" then
            run:restore(snapshot)
        end
        run:set("G", own[2] / 1000, "kW/K")
        run:run()
        local results = run:results()
        section(own[1])
        column("time", results:times())
        for _, name in ipairs { "T", "on", "loss" } do
            column(name, results:column(name))
        end
        value("T", run:value("T", "degC"))
    end
end

-- Section `steps`.
do
    local run = compiled:simulate(options())
    run:start()
    local times, values = {}, {}
    for k = 1, 40 do
        run:set("draw", k % 2 == 1 and 500 or 1500)
        run:advance_by(0.25)
        times[k], values[k] = run:time(), run:value("T")
    end
    section("steps")
    column("time", times)
    column("T", values)
end

-- Sections `rest` to `fit`.
do
    local run = compiled:simulate(options(100))
    run:set("draw", 1.8, "kW")
    local point = run:operating_point().simulation
    section("rest")
    value("T", point:value("T"))
    value("loss", point:value("loss"))

    local linear = point:linearise({ "draw" }, { "T" })
    section("linear")
    for _, pole in ipairs(linear:poles()) do
        value("pole.real", pole.real)
        value("pole.imaginary", pole.imaginary)
    end
    local response = linear:frequency_response("T", "draw", { 0, 1e-4, 1e-3 })
    column("real", response.real)
    column("imaginary", response.imaginary)

    local design = rustscape.grid { { "G", { 4, 8 } }, { "draw", { 1000, 1500 } } }
    local ends = {}
    for k, sample in ipairs(run:sweep(design, { "T" }, { threads = 2 })) do
        ends[k] = sample.outputs.T
    end
    section("sweep")
    column("T", ends)

    local found = run:sensitivities({ "T" }, { "G", "draw" }, { 50, 100 })
    section("sensitivities")
    column("T", found.values.T)
    column("G", found.slopes.T.G)
    column("draw", found.slopes.T.draw)

    local points = { { 25, 320.25 }, { 50, 320.5 }, { 75, 320.625 }, { 100, 320.75 } }
    local fit = run:fit({ { output = "T", points = points } }, { { name = "G", bounds = { 1, 20 } } })
    section("fit")
    value("G", fit.parameters[1].value)
    value("deviation", fit.parameters[1].deviation)
    value("sum_of_squares", fit.sum_of_squares)
end

-- Section `function-error`.
do
    local run = compiled:simulate(options())
    run:set_input_function("draw", function(t)
        if t > 25 then
            error { number = 42 }
        end
        return 1000
    end, { every = 10 })
    local ok, problem = pcall(run.run, run)
    assert(not ok, "the run must fail")
    section("function-error")
    text("code", problem.code)
    value("time", problem.time)
    text("original", string.format("%d", problem.original.number))
    local results = run:results()
    column("time", results:times())
    column("T", results:column("T"))
end

-- Section `model-error`.
do
    local file = assert(io.open(directory .. "wrong.scape", "rb"))
    local wrong = rustscape.from_text("wrong.scape", file:read("*a"))
    file:close()
    local ok, problem = pcall(wrong.model, wrong)
    assert(not ok, "the model must fail")
    section("model-error")
    text("code", problem.code)
    text("file", problem.file)
    text("line", string.format("%d", problem.line))
    text("column", string.format("%d", problem.column))
end

-- Sections `trim` to `study`.
do
    local run = compiled:simulate(options(100))
    run:set("draw", 1.8, "kW")
    local free = { { name = "draw", bounds = { 0, 2000 } } }
    local point = run:trim({ fixed = { T = 330 }, free = free }).simulation
    section("trim")
    value("draw", point:value("draw"))
    value("loss", point:value("loss"))

    local linear = point:linearise({ "draw", "room" }, { "T", "loss" })
    section("state-space")
    matrices(linear:state_space(), "abcd")
    for _, zero in ipairs(linear:zeros("loss", "room")) do
        value("zero.real", zero.real)
        value("zero.imaginary", zero.imaginary)
    end
    section("descriptor")
    matrices(linear:descriptor(), "eabcd")

    local design = rustscape.random(7, 6, {
        { name = "G", distribution = "normal", mean = 5, deviation = 1, lower = 4, upper = 6 },
        { name = "draw", distribution = "uniform", lower = 1000, upper = 1500 },
    })
    local tried, ends = { G = {}, draw = {} }, {}
    for k, sample in ipairs(run:sweep(design, { "T" }, { threads = 2 })) do
        tried.G[k], tried.draw[k] = sample.values.G, sample.values.draw
        ends[k] = sample.outputs.T
    end
    section("random")
    column("G", tried.G)
    column("draw", tried.draw)
    column("T", ends)

    design = rustscape.list({ "G", "draw" }, { { 5, 1800 }, { 8, 1700 }, { 10, 1600 } })
    local samples = run:sweep_with(design, function(own)
        if own:value("G") == 8 then
            error { number = 42 }
        end
        local rest = own:operating_point().simulation
        return { T = rest:value("T"), loss = rest:value("loss") }
    end)
    local temperatures, losses, failed = {}, {}, nil
    for _, sample in ipairs(samples) do
        if sample.status == "done" then
            temperatures[#temperatures + 1] = sample.value.T
            losses[#losses + 1] = sample.value.loss
        else
            failed = sample.error
        end
    end
    section("study")
    column("T", temperatures)
    column("loss", losses)
    original(failed)
end

-- Section `equation-function`.
do
    local sail = rustscape.open(directory .. "sail.scape")
    sail:add_function("push", { "s", "m/s" }, "m/s")
    local run = sail:model():compile():simulate { stop = 4, rtol = 1e-7, atol = 1e-10 }
    run:set_function("push", function(t, v)
        if t > 3 then
            error { number = 42 }
        end
        return 3 * v - t
    end)
    run:advance_to(2)
    section("equation-function")
    value("v", run:value("v"))
    local ok, problem = pcall(run.run, run)
    assert(not ok, "the run must fail")
    text("code", problem.code)
    original(problem)
    value("time", problem.time)
    column("time", run:results():times())
    column("v", run:results():column("v"))
end

-- Sections `verilog-a`, `noise` and `stimulated`.
do
    local output = "stage.b.v"
    local bench = rustscape.open(directory .. "bench.scape")
    bench:add_verilog(directory .. "filter.va")
    local model = bench:model():compile()
    local run = model:simulate { stop = 0.01, record = { output } }
    section("verilog-a")
    for _ = 1, 2 do
        local progress = run:run()
        ended(progress, run:time())
    end
    run:finish()
    messages(run:take_messages())
    column("time", run:results():times())
    column(output, run:results():column(output))

    run = model:simulate { stop = 0.01, record = { output } }
    local point = run:operating_point_for("noise").simulation
    local noise = point:noise(output, { 1, 100, 10000 })
    section("noise")
    column("density", noise.density)
    for k, source in ipairs(noise.sources) do
        column(source.label, noise.contributions[k])
    end
    local total = point:noise_total(output, 1, 1000)
    value("rms", total.rms)
    column("powers", total.powers)

    local found = run:operating_point_for("frequency").simulation:stimulated(output, { 0, 100 })
    section("stimulated")
    column("real", found.real)
    column("imaginary", found.imaginary)
end

-- Section `digital`.
do
    local model = rustscape.open(directory .. "counter.v"):digital(nil, { LAST = "6" })
    local run = model:simulate { stop = 60e-9, record = { "counter.*" } }
    run:set("counter.enable", 1)
    section("digital")
    for _ = 1, 2 do
        local progress = run:run()
        ended(progress, run:time())
    end
    messages(run:take_messages())
    local trace = run:trace("counter.count")
    column("time", trace.times)
    column("count", trace.values)
    text("count", trace.bits[#trace.bits])
    run:set("counter.enable", 0)
    run:set_bits("counter.bus", "01xz")
    run:advance_by(0)
    text("bus", run:bits("counter.bus"))
    text("level", run:bits("counter.level"))
end

-- Section `mixed`.
do
    local links = {
        { from = { pin = "go" }, to = { net = "charge.go" } },
        { from = { threshold = "out.V", rising = 2.5 }, to = { pin = "half" } },
    }
    local project = rustscape.open(directory .. "charge.vams")
    local model = project:mixed(nil, { ["r1.r"] = "1900" }, { links = links })
    section("mixed")
    for _, own in ipairs(model:converters()) do
        text("converter", own.path .. " " .. own.module .. " " .. own.above)
    end
    text("pins", table.concat(model:pins(), " "))
    local run = model:simulate { stop = 8e-3, rtol = 1e-8, atol = 1e-10, record = { "out.V" } }
    run:record_digital { "charge.*" }
    local seen = run:exchange({ { time = 1000000000, pin = 1, level = true } }, 2000000000)
    messages(run:take_messages())
    local snapshot = run:snapshot()
    for _, own in ipairs(run:exchange({}, 6000000000)) do
        seen[#seen + 1] = own
    end
    edges(seen)
    value("out.V", run:value("out.V"))
    value("changes", run:digital_value("charge.changes"))
    run:restore(snapshot)
    edges(run:exchange({ { time = 2500000000, pin = 1, level = false } }, 5000000000))
    local progress = run:run()
    ended(progress, run:time())
    messages(run:take_messages())
    column("time", run:results():times())
    column("out.V", run:results():column("out.V"))
    local trace = run:trace("charge.go")
    column("go.time", trace.times)
    text("go", table.concat(trace.bits, " "))
    text("level", run:level(2) and "1" or "0")
end

-- Section `coupled`.
do
    local digital = rustscape.open(directory .. "relay.v"):digital()
    local model = rustscape.open(directory .. "lag.scape"):model():coupled(digital, {
        { from = { net = "relay.on" }, to = { levels = "u", low = 0, high = 1 } },
        { from = { threshold = "v", rising = 0.6, falling = 0.4 }, to = { net = "relay.high" } },
        { from = { net = "relay.on" }, to = { pin = "on" } },
    })
    local run = model:simulate { stop = 3e-3, rtol = 1e-8, atol = 1e-10 }
    section("coupled")
    edges(run:exchange({}, 2000000000))
    value("v", run:value("v"))
    value("switched", run:digital_value("relay.switched"))
    run:set_digital_bits("relay.on", "0")
    run:advance_by(1e-4)
    value("v.later", run:value("v"))
    text("on", run:digital_bits("relay.on"))
end

-- Section `netlist`.
do
    local options = { dialect = "ltspice", parameters = { c = "2u" } }
    local netlist = rustscape.netlist(directory .. "filter.cir", options)
    section("netlist")
    for k, name in ipairs(netlist:analyses()) do
        text("analysis", name)
        local found = netlist:run(k, { record = { "out.v" } })
        if name == "tran" then
            column(name .. ".time", found:times())
            column(name .. ".out.v", found:column("out.v"))
        else
            for _, own in ipairs(found:columns()) do
                column(name .. "." .. own.name, found:column(own.name))
            end
        end
    end
end

-- Sections `robot` and `simulator-value`.
do
    local project = rustscape.open(directory .. "swing.scape")
    project:add_robot(directory .. "arm.urdf")
    local run = project:model():compile():simulate { stop = 2, record = { "robot.hinge.q" } }
    run:run()
    section("robot")
    column("time", run:results():times())
    column("robot.hinge.q", run:results():column("robot.hinge.q"))

    project = rustscape.open(directory .. "probe.scape")
    project:add_verilog(directory .. "leak.va")
    project:set_simulator_value("gmin", 0.001)
    run = project:model():compile():simulate()
    run:start()
    section("simulator-value")
    value("source.i", run:value("source.i"))
end

-- Section `phasor`.
do
    local model = rustscape.open(directory .. "feeder.scape"):model()
    local compiled = model:compile { phasor = "50 Hz", rotating = { "theta" } }
    local run = compiled:simulate { stop = 0.5 }
    run:run()
    local results = run:results()
    section("phasor")
    column("time", results:times())
    for _, name in ipairs { "i.re", "T", "P" } do
        column(name, results:column(name))
    end
    column("amplitude", results:amplitude("i", "mA"))
    column("phase", results:phase("i"))
    column("waveform", results:waveform("i", { 0, 0.001, 0.25, 0.5 }, "mA"))
    value("frequency", results:phasor_frequency())
end

-- Section `mechanism`.
do
    local model = rustscape.open(directory .. "reach"):model("reach")
    local run = model:compile():simulate { stop = 1, record = { "arm.**" } }
    run:run()
    local results = run:results()
    section("mechanism")
    column("time", results:times())
    for _, name in ipairs { "arm.shoulder.q", "arm.elbow.effort", "arm.bearing.fz" } do
        column(name, results:column(name))
    end
    value("arm.tip.x", run:value("arm.tip.x", "mm"))
end

-- Sections `faults` and `fault-study`.
do
    local options = { stop = 8e-3, rtol = 1e-8, atol = 1e-10, record = { "coil.i" } }
    local project = rustscape.open(directory .. "faults")
    local model = project:model("circuit", nil, {
        "lamp.worn(factor = 5, from = coil.i > {2, 'A'}, growth = 1 ms)",
        "open(coil.p, from = call)",
    })
    section("faults")
    for _, own in ipairs(model:stated_faults()) do
        text("fault", own.name .. (own.grows and " 1 " or " 0 ") .. own.description)
        for _, parameter in ipairs(own.parameters) do
            text("parameter", parameter.name .. " " .. parameter.value)
        end
    end
    local run = model:compile():simulate(options)
    run:advance_to(5e-3)
    run:start_fault("open(coil.p)")
    run:advance_to(6e-3)
    run:end_fault("open(coil.p)")
    run:run()
    column("time", run:results():times())
    column("coil.i", run:results():column("coil.i"))
    for _, change in ipairs(run:fault_changes()) do
        text("change", change.fault .. (change.began and " 1" or " 0"))
        value("change.time", change.time)
    end

    options.cases = {
        "lamp.worn",
        "lamp.dark(from = 3 ms) + touch(lamp.p, lamp.n, from = 5 ms, until = 6 ms)",
        "lamp.broken(from = 1 ms)",
    }
    options.outputs = { "coil.i", "max(lamp.v)" }
    options.threads = 2
    local found = project:fault_study("circuit", options)
    section("fault-study")
    for _, own in ipairs(found:cases()) do
        text("case", own.status .. " " .. own.faults)
        local values = {}
        for k, name in ipairs(own.values and options.outputs or {}) do
            values[k] = own.values[name]
        end
        column("values", values)
        if own.error then
            text("code", own.error.code)
        end
    end
    for row in found:to_csv():gmatch("[^\n]+") do
        text("csv", row)
    end
end

-- Runs the motor with a text of the arm.
local function drive(folder, own)
    local project = rustscape.open(folder)
    project:add_text(folder .. "/arm.scape", own)
    local compiled = project:model("drive"):compile()
    local run = compiled:simulate { stop = 0.3, record = { "arm.shoulder.w" } }
    run:run()
    column("time", run:results():times())
    column("arm.shoulder.w", run:results():column("arm.shoulder.w"))
end

local function text_lines(own)
    for row in own:gmatch "([^\n]*)\n" do
        text("line", row)
    end
end

-- Section `assembly`.
do
    local folder = directory .. "robot"
    local own = rustscape.assembly(folder .. "/arm.step")
    local masses = { ["weight#1"] = "5 g" }
    section("assembly")
    for _, part in ipairs(own:parts { density = 2700, masses = masses }) do
        text("part", part.name)
        value("volume", part.volume)
        value("mass", part.mass)
        column("centre", part.centre)
        local inertia = {}
        for _, row in ipairs(part.inertia) do
            for _, number in ipairs(row) do
                inertia[#inertia + 1] = number
            end
        end
        column("inertia", inertia)
    end
    for _, feature in ipairs(own:features("arm")) do
        text("feature", feature.kind)
        column("position", feature.position)
    end
    for _, joint in ipairs(own:joints()) do
        local clear = joint.clear and " 1 " or " 0 "
        text("joint", joint.kind .. " " .. joint.confidence .. clear .. table.concat(joint.bodies, " "))
        column("position", joint.position)
        column("axis", joint.axis)
    end
    local written = own:write { density = 2700, masses = masses, name = "arm" }.text
    -- Lua counts joints from one.
    written = own:accept(written, {
        { joint = 1, name = "shoulder" },
        { joint = 2, kind = "fixed" },
        { joint = 3, name = "far_seat", kind = "fixed" },
    }, "stand").text
    text_lines(written)
    drive(folder, written)

    local newer = rustscape.assembly(folder .. "/arm_new.step")
    local found = newer:update(written, { file = "arm_new.step" })
    section("assembly-update")
    for _, change in ipairs(found.changes) do
        text("change", change.kind .. " " .. table.concat(change.bodies, " "))
    end
    text_lines(found.text)
    drive(folder, found.text)
end

-- Section `watch`.
do
    local model = rustscape.open(directory .. "reach"):model("reach")
    local compiled = model:compile { adjustable = { "winding.R" } }
    local options = { stop = 1, record = { "arm.shoulder.q" } }
    local run = compiled:simulate(options)
    local watch = run:watch { variables = { "arm.tip.x" } }
    section("watch")
    for _, body in ipairs(watch:bodies()) do
        text("body", body)
    end
    local function advance(time)
        repeat until run:advance_for(time, 0)
        local picture = watch:latest()
        value("time", picture.time)
        column("values", picture.values)
        local places = {}
        for _, own in ipairs(picture.places) do
            for _, list in ipairs { own.position, own.turn } do
                for _, number in ipairs(list) do
                    places[#places + 1] = number
                end
            end
        end
        column("places", places)
    end
    advance(0.5)
    watch:set("winding.R", 0.01, "kOhm")
    advance(1)
    for _, change in ipairs(run:changes()) do
        text("change", change.name)
        value("change.time", change.time)
        value("change.value", change.value)
    end
    local again = compiled:simulate(options)
    again:repeat_changes(rustscape.read_changes(rustscape.write_changes(run:changes())))
    again:advance_to(0.5)
    again:advance_to(1)
    column("time", again:results():times())
    column("arm.shoulder.q", again:results():column("arm.shoulder.q"))
end

-- A number, or -1 if there is none.
local function known(own)
    return own or -1
end

local function readings(own)
    local flat = {}
    for _, reading in ipairs(own.readings) do
        flat[#flat + 1] = known(reading.value)
        flat[#flat + 1] = known(reading.time)
    end
    column("readings", flat)
end

local function word(kept)
    return kept and "kept" or "missed"
end

-- Everything about the best design. Lua counts from one, and the file from zero.
local function optimum(found, parts)
    local function count(number)
        return string.format("%d", number or 0)
    end
    text("found", table.concat({ found.ending, found.coverage, count(found.combinations),
        count(found.starts), count(found.reached), count(found.runs), count(found.failed) }, " "))
    for _, position in ipairs(found.conflict) do
        text("conflict", count(position - 1))
    end
    for _, design in ipairs(found.designs) do
        text("design", word(design.kept))
        for _, own in ipairs(design.parameters) do
            local unit = own.unit == "" and "-" or own.unit
            text("parameter", table.concat({ own.name, unit, own.part or "-", own.at or "-" }, " "))
            value("value", own.part and own.value - 1 or own.value)
            column("slopes", own.slopes)
            for _, other in ipairs(own.neighbours) do
                text("neighbour", (other.part or "-") .. " " .. word(other.kept))
                value("value", other.part and other.value - 1 or other.value)
                column("goals", other.goals)
            end
        end
        for _, own in ipairs(design.goals) do
            text("goal", own.case and count(own.case - 1) or "mean")
            value("value", known(own.value))
            readings(own)
        end
        for _, own in ipairs(design.limits) do
            text("limit", own.text)
            local decides = own.decides and " decides " or " - "
            text("state", word(own.kept) .. decides .. count(own.case - 1))
            value("margin", known(own.margin))
            value("price", known(own.price))
            readings(own)
        end
    end
    for _, own in ipairs(found.failures) do
        text("failure", count(own.case - 1) .. " " .. (own.errors[1].code or "-"))
        local values = {}
        for _, parameter in ipairs(found.designs[1].parameters) do
            local chosen = own.design[parameter.name]
            values[#values + 1] = parts and parts[chosen] or chosen
        end
        column("values", values)
    end
    for _, own in ipairs(found.notes) do
        text("note", own.code or "-")
    end
end

-- Sections `design`, `design-curve` and `design-conflict`.
do
    local project = rustscape.open(directory .. "lift.scape")
    local compiled = project:model():compile { adjustable = { "damping", "stiffness", "load" } }
    local run = compiled:simulate { stop = 1, rtol = 1e-8, atol = 1e-10 }
    local limits = {
        { measure = { "largest", "x" }, upper = 1.05 },
        { measure = { "end", "v" }, upper = 0.2, tolerance = 0.001, only_in = "heavy" },
        { measure = { "integral", "v" }, lower = 0.9, upper = 1.1 },
    }
    local cases = {
        { name = "light", values = { load = 1 } },
        { name = "heavy", values = { load = 1.5 } },
    }
    local search = { starts = 2, seed = 3, threads = 2 }
    section("design")
    optimum(run:optimise({
        parameters = {
            { name = "damping", between = { 1, 40 }, guess = 10 },
            { name = "stiffness", list = { 50, 100, 200 } },
        },
        goals = { { smallest = { "reaches", "x", 0.9 } } },
        limits = limits,
        cases = cases,
    }, search))

    section("design-curve")
    optimum(project:optimise("lift", {
        parameters = {
            { name = "filters", whole = { 2, 3 } },
            { name = "damping", list = { 10, 15, 25 } },
            {
                name = "motor",
                parts = {
                    { name = "broken", values = { price = -1 } },
                    { name = "small", values = { price = 1 }, settings = { strength = "1" } },
                    { name = "big", values = { price = 2 }, settings = { strength = "2.5" } },
                },
            },
        },
        goals = {
            { smallest = { "end", "cost" } },
            { smallest = { "reaches", "x", 0.9, "rising" } },
        },
        limits = { limits[1], { measure = { "end", "noise" }, upper = 1.5 } },
    }, {
        overrides = { lag = "4 ms" }, stop = 1, rtol = 1e-8, atol = 1e-10, points = 4, threads = 2,
    }), { broken = 0, small = 1, big = 2 })

    section("design-conflict")
    optimum(run:optimise({
        parameters = { { name = "damping", between = { 1, 3 } } },
        goals = { { largest = { "mean", "x" }, over = "mean" } },
        limits = limits,
        cases = cases,
    }, search))
end

-- Section `why`.
do
    local function word(own)
        return own == "" and "-" or own
    end

    local function answer(own)
        text("answer", table.concat({
            own.question, word(own.determination), own.doubtful and 1 or 0, own.solved and 1 or 0,
        }, " "))
        value("from", own.from)
        value("to", own.to)
        value("before", own.before or -1)
        value("after", own.after)
        value("remainder", own.remainder)
        for _, reason in ipairs(own.reasons) do
            text("reason", string.format("%d %s %d %d %d %s %s", reason.level, reason.kind,
                reason.count, reason.line, reason.column, word(reason.component),
                word(reason.name)))
            value("value", reason.value or -1)
            value("time", reason.time or -1)
            for _, name in ipairs(reason.variables) do
                text("variable", name)
            end
        end
    end

    local model = rustscape.open(directory .. "boiler.scape"):model(nil, { C = "8 kJ/K" })
    local run = model:compile({ adjustable = { "G" } }):simulate {
        stop = 200, rtol = 1e-7, atol = 1e-10, max_step = 5, record = { "T", "on", "loss" },
    }
    run:set("draw", 1500)
    run:advance_to(60)
    run:set("G", 7)
    run:advance_to(120)
    run:set("draw", 400)
    run:run()
    section("why")
    answer(run:explain_value("T", 200))
    answer(run:explain_value("loss", 100))
    answer(run:explain_change("T", 50, 200))
    answer(run:explain_slow(100, 200))
end

-- Writes complex numbers as two columns.
local function complex(name, own)
    column(name .. ".real", own.real)
    column(name .. ".imaginary", own.imaginary)
end

local function text_lines(own)
    for words in own:gmatch "[^\n]+" do
        text("line", words)
    end
end

local function codes(list)
    for _, own in ipairs(list) do
        text("warning", own.code or "-")
    end
end

local function over_time(own)
    text_lines(own.text)
    value("error", own.error)
    value("worst", own.worst)
    value("states", own.states)
    column("delays", own.delays)
end

-- Sections `radio` and `network-file`.
do
    local file = rustscape.network(directory .. "radio/filter.s2p")
    local model = rustscape.open(directory .. "radio"):model("front"):compile()
    local run = model:simulate({ stop = 1 }):operating_point().simulation
    local own = run:s_parameters({ 0.5e9, 1.25e9, 3e9, 5e9 }, {
        files = { filter = { network = file, hold = true } },
        noise = true,
        group_delay = true,
        temperature = 300,
        temperatures = { ["amplifier.entry"] = 77 },
    })
    section("radio")
    for _, port in ipairs(own:ports()) do
        text("port", port)
    end
    complex("references", own:references())
    for to = 1, 2 do
        for from = 1, 2 do
            complex("S", own:element(to, from))
        end
    end
    column("decibels", own:decibels(2, 1))
    column("delay", own:group_delay(2, 1))
    column("gains", own:largest_gains())
    local stable = own:stability()
    for _, name in ipairs { "k", "delta", "mu", "mu_source" } do
        column(name, stable[name])
    end
    local available = {}
    for k, gain in ipairs(stable.available_gain) do
        available[k] = gain ~= gain and -1 or gain
    end
    column("available", available)
    column("stable", stable.stable_gain)
    local noise = own:noise(2, 1)
    column("figure", noise.figure)
    column("minimum_figure", noise.minimum_figure)
    column("minimum", noise.minimum)
    complex("best", noise.best_source)
    column("resistance", noise.resistance)
    codes(own:warnings())
    complex("Y", own:element(1, 2, "Y"))
    text_lines(own:text { version = "2", format = "MA", unit = "MHz", digits = 9 })
    complex("other", own:renormalised({ { real = 60, imaginary = 10 } }):element(2, 1))
    complex("chain", file:followed_by(file):element(2, 1))
    local _, error = pcall(own.element, own, 3, 1)
    text("error", error.code)

    section("network-file")
    over_time(file:over_time("filter", { error = 0.001, poles = 12 }))
end

-- Section `line`.
do
    local function waves(own, frequency)
        for _, wave in ipairs(own:waves(frequency)) do
            column("wave", {
                wave.impedance, wave.permittivity, wave.conductor, wave.dielectric, wave.wavelength,
            })
        end
    end

    section("line")
    local strip = rustscape.line_with_impedances("microstrip", {
        permittivity = 4.3,
        height = 0.0016,
        thickness = 35e-6,
        loss_tangent = 0.02,
        conductivity = 5.8e7,
        roughness = 1e-6,
    }, 50, 2e9)
    value("width", strip:width())
    value("open_end", strip:open_end())
    waves(strip, 2e9)
    local network = strip:network(0.03, { 1e9, 2e9, 20e9 }, { 50, 75 })
    complex("S", network:element(1, 1))
    complex("S", network:element(2, 1))
    codes(strip:warnings(0.1e9, 50e9))
    over_time(strip:over_time("strip", 0.03, {
        highest = 10e9, at = 2e9, error = 0.002, poles = 20,
    }))

    local board = { permittivity = 2.2, height = 0.001 }
    waves(rustscape.line_on_board("coupled-stripline", board, 0.001, 0.0003), 2e9)
    local pair = rustscape.line({ 60, 42 }, { 3.2, 2.8 }, {
        resistance = 5, skin = 0.001, conductance = 0.0001, loss_tangent = 0.01, frequency = 2e9,
    })
    waves(pair, 1e9)
    complex("S", pair:network(0.1, { 1e9 }, 50):element(4, 1))
end

-- Section `periodic`.
do
    local function share(name, number, variable)
        value(name, number or -1)
        text(name, (variable or "") == "" and "-" or variable)
    end

    local project = rustscape.open(directory .. "radio")
    local run = project:model("mixer"):compile():simulate { stop = 1 }
    local state = run:periodic_state({ 1e9, 1.1e9 }, {
        harmonics = 5,
        order = 6,
        tolerance = 1e-10,
        drives = {
            { input = "signal", amplitude = 0.01, frequency = 1e9 },
            { input = "carrier", amplitude = 0.5, frequency = 1.1e9, phase = 0.25, mean = 0.02 },
        },
    })
    section("periodic")
    column("tones", state:tones())
    local products = { a = {}, b = {}, frequency = {} }
    for k, own in ipairs(state:products()) do
        for name, list in pairs(products) do
            list[k] = own[name]
        end
    end
    column("a", products.a)
    column("b", products.b)
    column("frequency", products.frequency)
    text("unit", state:unit("output.v"))
    complex("spectrum", state:spectrum("output.v", "mV"))
    local amplitude = state:amplitude("output.v", { -1, 2 })
    value("amplitude.real", amplitude.real)
    value("amplitude.imaginary", amplitude.imaginary)
    value("value", state:value("output.v", 1e-10))
    local wave = state:waveform("output.v", 7)
    column("times", wave.times)
    column("values", wave.values)
    column("power", state:power("output.v", "output.i"))
    local gain = state:gain("output.v", { -1, 2 }, "signal", 1)
    value("gain.real", gain.real)
    value("gain.imaginary", gain.imaginary)
    local accuracy = state:accuracy()
    for _, name in ipairs { "omitted", "truncation", "aliasing", "highest" } do
        local own = accuracy[name] or {}
        share(name, own.value, own.variable)
    end
    value("residual", accuracy.residual)
    codes(state:warnings())
    local moved = run:follow_periodic(state, 2)
    share("first", moved.first, moved.first_variable)
    share("last", moved.last, moved.last_variable)
    local _, error = pcall(state.unit, state, "nothing")
    text("error", error.code)

    local beat = project:model("beat"):compile():simulate { stop = 1 }
    state = beat:periodic_state(150e3, { oscillation = "x" })
    column("tones", state:tones())
    complex("spectrum", state:spectrum("x"))
end

line("end")
local name = assert(arg[1], "name the file to write")
local file = assert(io.open(name, "wb"))
assert(file:write(table.concat(lines, "\n"), "\n"))
assert(file:close())
