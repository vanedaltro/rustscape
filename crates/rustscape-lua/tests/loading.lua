-- Projects, models, compiled models and error objects.

local rustscape = require "rustscape"
local support = require "support"
local close, equal, fails = support.close, support.equal, support.fails

local wrong = [[
component wrong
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
]]

local function names(list)
    local own = {}
    for k, item in ipairs(list) do
        own[k] = item.name
    end
    return table.concat(own, " ")
end

return {
    { "a wrong model gives file and line in a protected call", function()
        local project = rustscape.from_text("parts/wrong.scape", wrong)
        local ok, problem = pcall(function()
            local model = project:model()
            return model
        end)
        equal(ok, false)
        equal(problem.code, "unit-mismatch")
        equal(problem.file, "parts/wrong.scape")
        equal(problem.line, 9)
        equal(problem.column, 5)
        equal(problem.original, nil)
        local text = tostring(problem)
        assert(text:find("error[unit-mismatch]", 1, true), text)
        assert(text:find("parts/wrong.scape:9:5", 1, true), text)
        -- The source line, and the line of this script.
        assert(text:find("v == R;", 1, true), text)
        assert(text:find("loading.lua:%d+$"), text)
        equal("failed: " .. problem, "failed: " .. text)
        local first = problem.messages[1]
        equal(first.severity, "error")
        equal(first.code, "unit-mismatch")
        equal(first.places[1].line, 9)
        equal(rustscape.is_error(problem), true)
        equal(rustscape.is_error({}), false)
        equal(rustscape.is_error("text"), false)
    end },

    { "files are found and missing ones reported", function()
        local project = rustscape.open("bindings/scenario/boiler.scape")
        equal(table.concat(project:components(), " "), "boiler")
        equal(#project:check(), 0)
        local all = rustscape.project()
        equal(#all:components(), 0)
        all:add_path("bindings/scenario")
        equal(table.concat(all:components(), " "),
            "bench boiler faults.bulb faults.circuit feeder lag lift probe radio.beat radio.box radio.front radio.gate radio.mixer radio.stage reach.reach reach.reacher robot.drive robot.driven sail swing tests.ramp wrong")
        assert(#all:check() > 0)
        fails("unknown-name", "several components", all.model, all)
        equal(all:model("boiler"):name(), "boiler")
        fails("unreadable", "nowhere.scape", rustscape.open, "nowhere.scape")
        fails("invalid-argument", "`path` of `open`", rustscape.open)
        fails("invalid-argument", "UTF-8", rustscape.open, "\255.scape")
    end },

    { "overrides are texts with units or plain numbers", function()
        local project = rustscape.from_text("relax.scape", support.relax_text)
        local function present(overrides)
            local compiled = project:model(nil, overrides):compile { adjustable = { "tau" } }
            return compiled:simulate():value("tau")
        end
        close(present { tau = "50 ms" }, 0.05, 1e-15)
        close(present { tau = "{2, 'min'}" }, 120, 1e-12)
        local problem = fails("unit-mismatch", "tau", project.model, project, nil, { tau = "3 V" })
        equal(problem.file, "override of `tau`")
        fails("invalid-argument", "`tau` in the argument `overrides`", project.model, project, nil,
            { tau = {} })
        for _, number in ipairs { 0 / 0, 1 / 0, -1 / 0 } do
            fails("invalid-argument", "must be a finite number", project.model, project, nil,
                { tau = number })
        end
        fails("invalid-argument", "`component` of `model`", project.model, project, {})

        local free = rustscape.from_text("free.scape", [[
component free
  parameters
    n = 1;
  end
  outputs
    y = 0;
  end
  equations
    y == n;
  end
end
]])
        for _, number in ipairs { 3, 0.1, -2.5e-300, 1.7e300, 1 / 3 } do
            local run = free:model(nil, { n = number }):compile():simulate()
            run:start()
            equal(run:value("y"), number)
        end
    end },

    { "models and compiled models describe themselves", function()
        local project = rustscape.from_text("relax.scape", support.relax_text)
        local model = project:model()
        equal(model:name(), "relax")
        equal(names(model:parameters()), "tau level")
        equal(#model:warnings(), 0)
        local compiled = model:compile { adjustable = { "tau" } }
        equal(compiled:name(), "relax")
        equal(names(compiled:inputs()), "u")
        equal(names(compiled:parameters()), "tau")
        assert((" " .. names(compiled:variables()) .. " "):find(" x ", 1, true))
        equal(#compiled:functions(), 0)
        equal(#compiled:check(), 0)
        local input = compiled:inputs()[1]
        equal(input.unit, "V")
        close(compiled:to_si("x", 20, "mV"), 0.02, 1e-15)
        close(compiled:from_si("x", 0.02, "mV"), 20, 1e-12)
        fails("unit-mismatch", "`x`", compiled.to_si, compiled, "x", 1, "A")
        equal(tostring(compiled), "rustscape compiled model `relax`")
        fails("unknown-name", "`x`", model.compile, model, { adjustable = { "x" } })
    end },

    { "what is known about inputs is an option", function()
        local slope = rustscape.from_text("slope.scape", [[
component slope
  inputs
    u = {0, 'V'};
  end
  outputs
    y = {0, 'V/s'};
  end
  equations
    y == der(u);
  end
end
]]):model()
        local compiled = slope:compile { input_derivatives = { u = "supplied" } }
        local run = compiled:simulate { stop = 1 }
        run:set_ramp("u", 1, 3)
        run:advance_to(0.5)
        close(run:value("u"), 2.5, 1e-12)
        close(run:value("y"), 3, 1e-12)
        slope:compile { input_derivatives = { u = "10 ms" } }
        fails("invalid-setting", "never", slope.compile, slope, { input_derivatives = { u = "never" } })
        fails("invalid-argument", "`u`", slope.compile, slope, { input_derivatives = { u = 3 } })
    end },

    { "unknown options and wrong types are refused", function()
        local compiled = support.relax()
        local function refused(part, options)
            return fails("invalid-argument", part, compiled.simulate, compiled, options)
        end
        assert(refused("`stopp`", { stopp = 1 }).help:find("did you mean `stop`?", 1, true))
        assert(refused("`max-step`", { ["max-step"] = 1 }).help:find("`max_step`", 1, true))
        local help = refused("`colour`", { colour = 1 }).help
        assert(not help:find("did you mean", 1, true) and help:find("`rtol`", 1, true), help)
        refused("`stop` in the options of `simulate` must be a number, not a string", { stop = "2 ms" })
        refused("must be a string, not 1", { 5 })
        refused("must be a table, not 5", 5)
        refused("`events`", { interval = 1, events = 1 })
        refused("list", { record = "x" })
        refused("list", { record = { "x", nil, "u" } })
        refused("list", { record = { x = "x" } })
        refused("item 2", { record = { "x", 3 } })
        refused("whole number", { memory_limit = -1 })
        refused("whole number", { memory_limit = 1.5 })
        refused("whole number", { memory_limit = 0 / 0 })
        fails("invalid-setting", "`euler`", compiled.simulate, compiled, { method = "euler" })
        fails("invalid-setting", "stop", compiled.simulate, compiled, { stop = 0 / 0 })
        fails("unknown-name", "nothing", compiled.simulate, compiled, { record = { "nothing" } })
        local model = rustscape.from_text("relax.scape", support.relax_text):model()
        fails("invalid-argument", "did you mean `adjustable`", model.compile, model, { adjustible = {} })
    end },

    { "wrong calls are explained", function()
        local compiled = support.relax()
        local run = compiled:simulate()
        assert(fails("invalid-argument", "is a method of a simulation", run.run).help:find("colon", 1, true))
        fails("invalid-argument", "is a method of a simulation", run.run, compiled)
        fails("invalid-argument", "is a method of a simulation", run.run, 3)
        fails("invalid-argument", "too many arguments", run.advance_to, run, 2, "ms")
        fails("invalid-argument", "`time` of `advance_to`", run.advance_to, run, "2")
        fails("invalid-argument", "`time` of `advance_to` must be a number, not nil", run.advance_to, run)
        fails("invalid-argument", "`snapshot`", run.restore, run, run)
        equal(run.no_such_method, nil)
        close(rustscape.seconds("2 ms"), 0.002, 1e-18)
        fails("invalid-value", "2 V", rustscape.seconds, "2 V")
        equal(type(rustscape.version), "string")
        assert(io.type(io.stdout) and not pcall(run.run, io.stdout))
    end },
}
