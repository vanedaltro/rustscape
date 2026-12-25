-- Functions in Lua that supply inputs.

local rustscape = require "rustscape"
local support = require "support"
local close, equal, fails = support.close, support.equal, support.fails
local exp = math.exp

local function run_with(call, options, stop)
    local run = support.relax():simulate(support.precise(stop or 4))
    run:set_input_function("u", call, options)
    return run
end

return {
    { "inputs are sampled unless declared continuous", function()
        local calls = 0
        local function line(t)
            calls = calls + 1
            return 1000 + 500 * t
        end
        local run = run_with(line, { unit = "mV", continuous = true })
        run:run()
        -- The start of the ramp is chosen so that the exponential part vanishes.
        close(run:value("x"), 1 + 0.5 * (4 - 2), 1e-6)

        calls = 0
        run = run_with(line, { unit = "mV", every = 1 })
        run:advance_to(3.9)
        equal(calls, 4)
        run:run()
        local x = 0
        for _, u in ipairs { 1, 1.5, 2, 2.5 } do
            x = u + (x - u) * exp(-0.5)
        end
        close(run:value("x"), x, 1e-7)

        calls = 0
        run = run_with(line)
        run:advance_to(3.99)
        equal(calls, 100)

        run:set("u", 3)
        equal(run:value("u"), 3)
    end },

    { "a rate can be supplied", function()
        -- Sampled once, the input still grows with the rate.
        local run = run_with(function(t)
            return 1 + 0.5 * t
        end, {
            every = 10,
            rate = function()
                return 0.5
            end,
        })
        run:run()
        close(run:value("x"), 1 + 0.5 * (4 - 2), 1e-6)
    end },

    { "the original error comes back and the run can go on", function()
        local broken = true
        local object = { port = 7, message = "port 7 is silent" }
        local run = run_with(function(t)
            if broken and t > 1.45 then
                error(object)
            end
            return 4
        end, { every = 0.5 })
        local problem = fails("host-function-failed", "port 7 is silent", run.run, run)
        equal(rawequal(problem.original, object), true)
        equal(problem.time, 1.5)
        local times = run:results():times()
        assert(times[#times] > 1 and times[#times] <= 1.5)
        broken = false
        equal(run:run(), "reached")
        close(run:value("x"), 4 * (1 - exp(-2)), 1e-7)
    end },

    { "any value can be raised", function()
        local readable = setmetatable({}, {
            __tostring = function()
                return "out of ink"
            end,
        })
        -- Texts need not be UTF-8.
        local run = run_with(function()
            error("caf\233 is closed", 0)
        end)
        equal(fails("host-function-failed", "is closed", run.run, run).original, "caf\233 is closed")
        local function own() end
        for _, raised in ipairs { readable, "only a text", 17, true, own, coroutine.create(own) } do
            run = run_with(function()
                error(raised, 0)
            end)
            local problem = fails("host-function-failed", tostring(raised), run.run, run)
            equal(rawequal(problem.original, raised), true)
            equal(problem.time, 0)
        end
        run = run_with(function()
            error()
        end)
        equal(fails("host-function-failed", "", run.run, run).original, nil)
        -- A mistake in the function has its place in the script.
        run = run_with(function(t)
            return t + nil
        end)
        local problem = fails("host-function-failed", "functions.lua:", run.run, run)
        assert(problem.original:find("arithmetic", 1, true))
    end },

    { "results that are no numbers are refused", function()
        local function result(value)
            return run_with(function()
                return value
            end)
        end
        for _, value in ipairs { "4", {}, true } do
            local run = result(value)
            fails("host-function-failed", "instead of a number", run.run, run)
        end
        local run = result(nil)
        fails("host-function-failed", "gave nil instead", run.run, run)
        for _, value in ipairs { 0 / 0, 1 / 0, -1 / 0 } do
            run = result(value)
            fails("invalid-value", "`u`", run.run, run)
        end
    end },

    { "functions and their options are checked at once", function()
        local run = support.relax():simulate()
        local function give()
            return 1
        end
        local function refused(code, part, ...)
            return fails(code, part, run.set_input_function, run, ...)
        end
        refused("invalid-argument", "`function` of `set_input_function`", "u", 3)
        refused("unknown-name", "`w`", "w", give)
        refused("unit-mismatch", "`u`", "u", give, { unit = "A" })
        refused("invalid-argument", "did you mean `every`", "u", give, { evry = 1 })
        refused("invalid-argument", "either sampled", "u", give, { every = 1, continuous = true })
        refused("invalid-argument", "`rate`", "u", give, { rate = 1 })
        assert(not pcall(run.set_input_function, run, "u", give, { every = -1 }))
        fails("unknown-name", "`f`", run.set_function, run, "f", give)
        run:run()
        close(run:value("x"), 4 * (1 - exp(-5)), 1e-4)
    end },

    { "equations call the program", function()
        local project = rustscape.open("bindings/scenario/sail.scape")
        project:add_function("push", { "s", "m/s" }, "m/s")
        fails("duplicate-name", "twice", project.add_function, project, "push", {}, "1")
        fails("invalid-unit", "parsnip", project.add_function, project, "pull", {}, "parsnip")
        fails("invalid-argument", "`arguments`", project.add_function, project, "pull", "s", "1")
        local run = project:model():compile():simulate(support.precise(4))
        fails("missing-host-function", "`push`", run.run, run)
        local calm = { "calm" }
        run:set_function("push", function(t, v)
            if t > 3 then
                error(calm)
            end
            return 3 * v
        end)
        run:advance_to(2)
        -- 2 der(v) = 3 v - v
        close(run:value("v"), exp(2), 1e-6)
        local problem = fails("host-function-failed", "", run.run, run)
        equal(rawequal(problem.original, calm), true)
        run:set_function("push", function() return "wind" end)
        fails("host-function-failed", "instead of a number", run.run, run)
    end },

    { "a function cannot use the simulation that calls it", function()
        local run
        run = run_with(function()
            return run:value("x")
        end)
        local problem = fails("host-function-failed", "is computing", run.run, run)
        equal(problem.original.code, "invalid-argument")
        assert(tostring(run):find("relax", 1, true))
        run = run_with(function()
            run:close()
            return 1
        end)
        fails("host-function-failed", "is computing", run.run, run)
    end },

    { "a function can use other simulations", function()
        local inner = support.relax():simulate(support.precise(100))
        local run = run_with(function(t)
            inner:advance_to(t)
            return inner:value("x")
        end, { every = 1 })
        run:run()
        local x = 0
        for t = 0, 3 do
            local u = 4 * (1 - exp(-t / 2))
            x = u + (x - u) * exp(-0.5)
        end
        close(run:value("x"), x, 1e-6)

        -- An error inside is the original error outside, with its own original.
        local deep = {}
        local failing = run_with(function()
            error(deep)
        end)
        run = run_with(function()
            failing:run()
        end)
        local problem = fails("host-function-failed", "", run.run, run)
        equal(problem.original.code, "host-function-failed")
        equal(rawequal(problem.original.original, deep), true)
    end },

    { "functions that nest without end are stopped", function()
        local design = rustscape.grid { { "tau", { 1 } } }
        local measured = { { output = "x", points = { { 1, 1 }, { 2, 2 } } } }
        for _, call in ipairs {
            function(run)
                run:run()
            end,
            function(run)
                run:fit(measured, { "tau" })
            end,
            function(run)
                error(run:sweep(design, { "x" })[1].error)
            end,
        } do
            local deepest = 0
            local function nest(depth)
                call(run_with(function()
                    deepest = depth
                    nest(depth + 1)
                    return 1
                end))
            end
            local problem = fails("host-function-failed", "", nest, 1)
            equal(deepest, 10)
            while problem.original do
                problem = problem.original
            end
            equal(problem.code, "invalid-argument")
            assert(problem.message:find("wait for each other", 1, true), problem.message)
        end
    end },

    { "the deepest calls fit into the stack of a thread", function()
        if package.config:sub(1, 1) == "\\" then
            return -- There the stack has 1 MiB in the test above.
        end
        local command = string.format(
            "ulimit -s 512 && '%s' crates/rustscape-lua/tests/run.lua 'nest without end' > /dev/null",
            arg[-1]
        )
        local result = os.execute(command)
        assert(result == true or result == 0, "it failed with a stack of 512 KiB")
    end },

    { "a function can stop its run", function()
        local canceller
        local run = run_with(function(t)
            if t > 1.5 then
                canceller:cancel()
            end
            return 4
        end, { every = 1 })
        canceller = run:canceller()
        equal(run:run(), "cancelled")
        assert(run:time() >= 1.5 and run:time() < 4)
    end },

    { "runs work inside coroutines", function()
        local worker = coroutine.wrap(function()
            local run = run_with(function(t)
                return 4 + 0 * t
            end)
            while run:time() < 4 do
                run:advance_by(1)
                coroutine.yield(run:value("x"))
            end
        end)
        for t = 1, 4 do
            close(worker(), 4 * (1 - exp(-t / 2)), 1e-7)
        end
        -- A function of a run cannot leave it.
        local run = run_with(function()
            coroutine.yield(1)
            return 1
        end)
        local ok, problem = coroutine.wrap(function()
            return pcall(run.run, run)
        end)()
        equal(ok, false)
        equal(problem.code, "host-function-failed")
        assert(tostring(problem):find("yield", 1, true))
    end },

    { "snapshots remember input functions", function()
        local run = run_with(function()
            return 4
        end, { every = 0.5 })
        run:advance_to(1)
        local snapshot = run:snapshot()
        run:set("u", 0)
        run:advance_to(2)
        run:restore(snapshot)
        collectgarbage()
        collectgarbage()
        run:run()
        close(run:value("x"), 4 * (1 - exp(-2)), 1e-7)
    end },
}
