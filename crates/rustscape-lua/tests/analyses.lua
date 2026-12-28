-- Operating points, linear models, sweeps, sensitivities and fits.

local rustscape = require "rustscape"
local support = require "support"
local close, equal, fails = support.close, support.equal, support.fails
local exp = math.exp

-- The voltage of `relax` from zero.
local function answer(u, tau, t)
    return u * (1 - exp(-t / tau))
end

return {
    { "operating points rest", function()
        local run = support.relax():simulate(support.precise(4))
        run:set("u", 2.5)
        local point = run:operating_point()
        equal(point.satisfied, true)
        close(point.simulation:value("x"), 2.5, 1e-9)
        assert(#point.equations > 0)
        assert(point.equations[1].text:find("tau", 1, true))
        for _, equation in ipairs(point.equations) do
            equal(equation.satisfied, true)
        end
        equal(#point.rates, 1)
        equal(point.rates[1].name, "x")
        close(point.rates[1].value, 0, 1e-9)
        equal(run:is_started(), false)
        -- It is a simulation like any other.
        point.simulation:set("u", 0)
        point.simulation:run()
        close(point.simulation:value("x"), 2.5 * exp(-2), 1e-7)
    end },

    { "answers say why", function()
        local run = support.relax():simulate(support.precise(2))
        run:run()
        local value = run:explain_value("x", 1)
        equal(value.question, "value")
        equal(value.determination, "state")
        equal(value.before, nil)
        close(value.after, answer(4, 2, 1), 1e-7)
        equal(value.reasons[1].kind, "rate")
        local sum = 0
        for _, reason in ipairs(value.reasons) do
            sum = sum + (reason.kind == "term" and reason.value or 0)
        end
        close(sum, value.reasons[1].value, 1e-9)
        local change = run:explain_change("x", 0, 2)
        sum = change.remainder
        for _, reason in ipairs(change.reasons) do
            sum = sum + reason.value
        end
        close(sum, change.after - change.before, 1e-9)
        equal(change.doubtful, false)
        local slow = run:explain_slow(0, 2)
        equal(slow.reasons[1].name, "steps")
        equal(slow.reasons[1].value, nil)
        assert(slow.reasons[1].count > 0 and slow.text ~= "")
        fails("unknown-name", "nothing", run.explain_value, run, "nothing", 1)
        assert(not pcall(run.explain_slow, run, 1, 3))
    end },

    { "trimming finds inputs", function()
        local run = support.relax():simulate()
        local point = run:trim { fixed = { x = 1.25 }, free = { "u" } }
        close(point.simulation:value("u"), 1.25, 1e-9)
        point = run:trim { fixed = { x = 1.25 }, free = { { name = "u", guess = 1, bounds = { 0, 2 } } } }
        close(point.simulation:value("u"), 1.25, 1e-9)
        -- With x = 1 V rising by 2 V/s, u is 1 + 2 tau.
        point = run:trim { fixed = { x = 1, ["der(x)"] = 2 }, free = { "u" }, moving = { "x" } }
        close(point.simulation:value("u"), 5, 1e-9)
        assert(not pcall(run.trim, run, { fixed = { x = 9 }, free = { { name = "u", bounds = { 0, 2 } } } }))
        fails("invalid-argument", "did you mean `fixed`", run.trim, run, { fixd = {} })
        fails("invalid-argument", "2 items", run.trim, run, { free = { { name = "u", bounds = { 1 } } } })
        fails("invalid-argument", "needs `name`", run.trim, run, { free = { {} } })
    end },

    { "linear models have matrices, poles and responses", function()
        local point = support.relax():simulate():operating_point().simulation
        local linear = point:linearise({ "u" }, { "x" })
        local space = linear:state_space()
        equal(space.states[1].name, "x")
        equal(space.a.rows, 1)
        equal(space.a.columns, 1)
        close(space.a[1][1], -0.5, 1e-9)
        close(space.b[1][1] * space.c[1][1], 0.5, 1e-9)
        close(space.d[1][1], 0, 1e-12)
        local poles = linear:poles()
        equal(#poles, 1)
        close(poles[1].real, -0.5, 1e-9)
        equal(poles[1].imaginary, 0)
        equal(#linear:zeros("x", "u"), 0)
        -- At its corner frequency, a low pass gives half of the power.
        local corner = 1 / (2 * math.pi * 2)
        local response = linear:frequency_response("x", "u", { corner })
        close(response.real[1], 0.5, 1e-9)
        close(response.imaginary[1], -0.5, 1e-9)
        close(response.gain_db[1], -10 * math.log(2) / math.log(10), 1e-7)
        close(response.phase[1], -45, 1e-7)
        equal(#linear:warnings(), 0)
        fails("unknown-name", "`y`", linear.zeros, linear, "y", "u")

        local frequencies = rustscape.logarithmic(1, 100, 1)
        equal(#frequencies, 3)
        close(frequencies[2], 10, 1e-12)
        fails("invalid-argument", "no frequencies", rustscape.logarithmic, 0, 1, 10)
        fails("invalid-argument", "too many frequencies", rustscape.logarithmic, 1, 1e300, 4e9)
    end },

    { "designs are lists of samples", function()
        local grid = rustscape.grid { { "tau", { 1, 2 } }, { "u", { 3, 4, 5 } } }
        equal(#grid, 6)
        equal(table.concat(grid:names(), " "), "tau u")
        equal(grid[2].tau, 1)
        equal(grid[2].u, 4)
        equal(grid[4].tau, 2)
        equal(grid[7], nil)
        equal(grid[0], nil)
        local count = 0
        for k, sample in grid:each() do
            count = count + 1
            equal(sample.u, grid[k].u)
        end
        equal(count, 6)
        local list = rustscape.list({ "tau", "u" }, { { 1, 2 }, { 3, 4 } })
        equal(#list, 2)
        equal(list[2].u, 4)

        local random = rustscape.random(7, 2000, {
            { name = "tau", distribution = "uniform", lower = 1, upper = 3 },
            { name = "u", distribution = "normal", mean = 5, deviation = 2, lower = 0 },
            { name = "level", distribution = "log_normal", median = 3, deviation = 0.1 },
        })
        equal(#random, 2000)
        local sum, below = 0, 0
        for _, sample in random:each() do
            assert(sample.tau >= 1 and sample.tau <= 3 and sample.u >= 0 and sample.level > 0)
            sum = sum + sample.tau
            below = below + (sample.level < 3 and 1 or 0)
        end
        -- Five standard deviations of the mean and of the count.
        close(sum / 2000, 2, 5 * (2 / math.sqrt(12)) / math.sqrt(2000))
        close(below / 2000, 0.5, 5 * 0.5 / math.sqrt(2000))

        fails("invalid-argument", "`cauchy`", rustscape.random, 1, 1, {
            { name = "u", distribution = "cauchy" },
        })
        fails("invalid-argument", "has no `mean`", rustscape.random, 1, 1, {
            { name = "u", distribution = "uniform", lower = 0, upper = 1, mean = 1 },
        })
        fails("invalid-argument", "needs `deviation`", rustscape.random, 1, 1, {
            { name = "u", distribution = "normal", mean = 1 },
        })
        fails("invalid-argument", "2 items", rustscape.grid, { { "u" } })
        fails("invalid-argument", "item 2 of the argument `rows` of `list` must have 1 item, not 2",
            rustscape.list, { "u" }, { { 1 }, { 1, 2 } })
        fails("invalid-argument", "item 2 of", rustscape.grid, { { "u", { 1, "2" } } })
    end },

    { "sweeps give the same with any number of threads", function()
        local run = support.relax():simulate(support.precise(4))
        local design = rustscape.grid { { "tau", { 1, 2 } }, { "u", { 3, 4 } } }
        local first
        for _, threads in ipairs { 1, 3, 0 } do
            local samples = run:sweep(design, { "x", "u" }, { threads = threads })
            equal(#samples, 4)
            for k, sample in ipairs(samples) do
                equal(sample.index, k)
                equal(sample.status, "done")
                equal(sample.results, nil)
                equal(sample.outputs.u, sample.values.u)
                close(sample.outputs.x, answer(sample.values.u, sample.values.tau, 4), 1e-7)
                if first then
                    equal(sample.outputs.x, first[k].outputs.x)
                end
            end
            first = first or samples
        end
        local kept = run:sweep(design, { "x" }, { keep = true })
        local x = kept[3].results.x
        equal(x[#x], kept[3].outputs.x)
        fails("unknown-name", "`y`", run.sweep, run, design, { "y" })
        fails("invalid-argument", "`design`", run.sweep, run, {}, { "x" })
    end },

    { "sweeps call functions and report failures of single samples", function()
        local run = support.relax():simulate(support.precise(4))
        local reason = {}
        run:set_input_function("u", function(t)
            if t > 1 then
                error(reason)
            end
            return 4
        end, { every = 0.5 })
        -- The value of the design takes the place of the function.
        local design = rustscape.grid { { "u", { 1, 2 } } }
        for _, sample in ipairs(run:sweep(design, { "x" }, { threads = 4 })) do
            close(sample.outputs.x, answer(sample.values.u, 2, 4), 1e-7)
        end
        design = rustscape.grid { { "tau", { 1, 2 } } }
        local reports = {}
        local samples = run:sweep(design, { "x" }, {
            progress = function(done, all)
                reports[#reports + 1] = string.format("%d/%d", done, all)
            end,
        })
        equal(table.concat(reports, " "), "1/2 2/2")
        for _, sample in ipairs(samples) do
            equal(sample.status, "failed")
            equal(rustscape.is_error(sample.error), true)
            equal(sample.error.code, "host-function-failed")
            equal(sample.error.time, 1.5)
            equal(rawequal(sample.error.original, reason), true)
            equal(sample.outputs, nil)
        end
    end },

    { "lists can be longer than the stack of LuaJIT", function()
        local many = 10000
        local rows, names, points = {}, {}, {}
        for k = 1, many do
            rows[k] = { 1 + k / many }
            names[k] = "p" .. k
            points[k] = { 4 * k / many, answer(4, 1.25, 4 * k / many) }
        end
        local design = rustscape.list({ "tau" }, rows)
        equal(#design, many)
        equal(design[many].tau, 2)
        equal(#rustscape.list(names, {}):names(), many)
        local run = support.relax():simulate(support.precise(4))
        local fit = run:fit({ { output = "x", points = points } }, { "tau" })
        equal(#fit.residuals, many)
        close(fit.parameters[1].value, 1.25, 1e-5)

        local trials = {}
        for k = 1, many do
            trials[k] = { simulation = run, measurements = {} }
        end
        trials[many].measurements = { { output = "x", points = points } }
        fit = rustscape.fit(trials, { "tau" })
        equal(fit.residuals[many].trial, many)
        close(fit.parameters[1].value, 1.25, 1e-5)

        -- Each sample fails with a value of its own.
        run = support.relax():simulate { stop = 0.01 }
        local count = 0
        run:set_input_function("u", function()
            count = count + 1
            error { number = count }
        end)
        local samples = run:sweep(design, { "x" })
        equal(#samples, many)
        for k, sample in ipairs(samples) do
            equal(sample.error.original.number, k)
        end
    end },

    { "sweeps can be stopped", function()
        local run = support.relax():simulate(support.precise(4))
        local design = rustscape.grid { { "u", { 1, 2, 3 } } }
        local stop = rustscape.stop()
        equal(stop:is_stopped(), false)
        local samples = run:sweep(design, { "x" }, {
            stop = stop,
            progress = function()
                stop:stop()
            end,
        })
        equal(stop:is_stopped(), true)
        equal(samples[1].status, "done")
        equal(samples[2].status, "cancelled")
        equal(samples[3].status, "cancelled")

        local reason, calls = {}, 0
        local problem = fails("host-function-failed", "progress", run.sweep, run, design, { "x" }, {
            progress = function()
                calls = calls + 1
                error(reason)
            end,
        })
        equal(rawequal(problem.original, reason), true)
        equal(calls, 1)
    end },

    { "sensitivities are derivatives", function()
        local run = support.relax():simulate(support.precise(4))
        local found = run:sensitivities({ "x" }, { "tau", "u" }, { 1, 3 })
        equal(found.outputs[1].name, "x")
        equal(found.parameters[2].name, "u")
        for k, t in ipairs { 1, 3 } do
            equal(found.times[k], t)
            close(found.values.x[k], answer(4, 2, t), 1e-6)
            close(found.slopes.x.u[k], 1 - exp(-t / 2), 1e-6)
            close(found.slopes.x.tau[k], -4 * t / 4 * exp(-t / 2), 1e-6)
        end
        equal(#found.warnings, 0)
        assert(not pcall(run.sensitivities, run, { "x" }, { "u" }, { 3, 1 }))
    end },

    { "fits find parameters", function()
        local function measured(u)
            local points = {}
            for k = 1, 8 do
                points[k] = { k / 2, answer(u, 1.25, k / 2) }
            end
            return { { output = "x", points = points } }
        end
        local run = support.relax():simulate(support.precise(4))
        local fit = run:fit(measured(4), { "tau" })
        equal(fit.converged, true)
        equal(fit.parameters[1].name, "tau")
        close(fit.parameters[1].value, 1.25, 1e-5)
        equal(fit.parameters[1].is_at_bound, false)
        equal(#fit.residuals, 8)
        equal(fit.residuals[1].trial, 1)
        equal(fit.covariance.rows, 1)
        local interval = fit.parameters[1].interval
        assert(interval[1] <= fit.parameters[1].value and fit.parameters[1].value <= interval[2])

        -- One time constant for two runs with different inputs.
        local other = support.relax():simulate(support.precise(4))
        other:set("u", 1)
        fit = rustscape.fit({
            { simulation = run, measurements = measured(4) },
            { simulation = other, measurements = measured(1) },
        }, { { name = "tau", guess = 3, bounds = { 0.5, 5 } } }, { tolerance = 1e-10 })
        close(fit.parameters[1].value, 1.25, 1e-5)
        equal(fit.residuals[9].trial, 2)

        fit = run:fit(measured(4), { { name = "tau", bounds = { 1.5, 5 } } }, { evaluations = 50 })
        equal(fit.parameters[1].is_at_bound, true)
        equal(fit.parameters[1].value, 1.5)
        equal(fit.parameters[1].deviation, nil)
        equal(fit.parameters[1].interval, nil)
        fails("invalid-argument", "did you mean `output`", run.fit, run, { { outpt = "x", points = {} } }, {})
        fails("invalid-argument", "`simulation`", rustscape.fit, { { simulation = 3, measurements = {} } }, {})
    end },
}
