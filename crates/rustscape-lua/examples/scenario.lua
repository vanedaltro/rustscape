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

line("end")
local name = assert(arg[1], "name the file to write")
local file = assert(io.open(name, "wb"))
assert(file:write(table.concat(lines, "\n"), "\n"))
assert(file:close())
