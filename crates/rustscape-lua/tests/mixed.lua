-- Programs with a digital and an analog part, netlists, robots and simulation
-- units. The models are those of the shared scenario, which has the rest. The
-- expected numbers are closed forms.

local rustscape = require "rustscape"
local support = require "support"
local close, equal, fails = support.close, support.equal, support.fails

local models = "bindings/scenario/"

-- Calls a function with the path of a file that is removed afterwards.
local function with_file(ending, call)
    local name = os.tmpname()
    local ok, problem = pcall(call, name .. ending)
    os.remove(name .. ending)
    os.remove(name)
    assert(ok, problem)
end

return {
    { "a program in Verilog-AMS runs", function()
        local project = rustscape.open(models .. "charge.vams")
        equal(project:is_mixed(), true)
        assert(tostring(project):find("Verilog-AMS", 1, true))
        local links = { { from = { pin = "go" }, to = { net = "charge.go" } } }
        local model = project:mixed("charge", nil, { links = links })
        local own = model:converters()[1]
        equal(own.flow, "both")
        equal(own.analog .. " " .. own.digital, "electrical logic")
        equal(#own.below, 1)
        equal(model:pins()[1], "go")
        equal(#model:warnings(), 0)
        assert(model:digital() and #model:analog():variables() > 0)
        local run = model:simulate { stop = 2e-3, energy = true }
        fails("invalid-request", "", run.trace, run, "charge.go")
        run:start()
        run:record_digital({ "charge.*" }, { "charge.drive" })
        run:set_digital("charge.go", 1)
        equal(run:advance_to(1e-3), "reached")
        -- 5 V charge 1 uF through 1 kilohm.
        close(run:value("out.V", "mV"), 5000 * (1 - math.exp(-1)), 1)
        equal(run:digital_bits("charge.changes"), "0001")
        equal(run:level(1), false)
        run:undrive_digital("charge.go")
        run:advance_by(0)
        equal(run:digital_bits("charge.go"), "0")
        fails("invalid-argument", "no pin 2", run.level, run, 2)
        fails("invalid-argument", "no pin 0", run.level, run, 0)
        local edge = { time = 1000000000, pin = 2, level = true }
        fails("invalid-argument", "no pin 2", run.exchange, run, { edge }, edge.time)
        run:canceller():cancel()
        equal(run:run(), "cancelled")
        equal(run:run(), "reached")
        run:finish()
        assert(#run:signals() >= 3)
        local trace = run:trace("charge.go")
        equal(trace.bits[#trace.bits], "0")
        with_file(".vcd", function(path)
            run:save_digital(path)
            assert(io.open(path)):close()
        end)
        assert(run:summary().steps > 0 and #run:energy().accounts > 0)
        equal(#run:warnings(), 0)
        local other = rustscape.from_text("relax.scape", support.relax_text)
        equal(other:is_mixed(), false)
        fails("invalid-request", "", other.mixed, other)
    end },

    { "links say what is wrong with them", function()
        local model = rustscape.open(models .. "lag.scape"):model()
        local pin = { pin = "high" }
        local function refused(part, from)
            fails("invalid-argument", part, model.coupled, model, nil, { { from = from, to = pin } })
        end
        refused("needs one of `pin`", {})
        refused("needs one of `pin`", { pin = "a", net = "b" })
        refused("needs `rising`", { threshold = "v" })
        refused("`low` has no meaning", { threshold = "v", rising = 1, low = 0 })
        refused("did you mean `threshold`", { treshold = "v" })
        fails("invalid-argument", "needs `to`", model.coupled, model, nil, { { from = pin } })
    end },

    { "functions supply inputs of coupled runs", function()
        local model = rustscape.open(models .. "lag.scape"):model():coupled(nil, {
            { from = { threshold = "v", rising = 0.5 }, to = { pin = "high" } },
        })
        equal(model:digital(), nil)
        local run = model:simulate { stop = 0.01, rtol = 1e-8, atol = 1e-10 }
        local seen = setmetatable({}, { __mode = "k" })
        do
            local cause = {}
            local function source(time)
                if time > 0.02 then
                    error(cause)
                end
                return 1
            end
            seen[source] = true
            run:set_input_function("u", source, { every = 0.005 })
            local edges = run:exchange({}, 10000000000)
            -- The time constant is 1 ms: 0.5 = 1 - exp(-t).
            equal(#edges, 1)
            equal(edges[1].pin, 1)
            equal(edges[1].level, true)
            close(edges[1].time, 1e9 * math.log(2), 1e4)
            local snapshot = run:snapshot()
            local problem = fails("host-function-failed", "", run.advance_to, run, 0.03)
            equal(problem.original, cause)
            run:restore(snapshot)
        end
        collectgarbage()
        assert(next(seen), "the run needs its function")
        run:set("u", 0)
        run:advance_by(1e-3)
        close(run:value("v"), math.exp(-1), 1e-4)
        fails("invalid-request", "", run.exchange, run, {}, 5)
        fails("invalid-argument", "from 1 on", run.exchange, run,
            { { time = 0, pin = 0, level = true } }, 5)
        collectgarbage()
        collectgarbage()
        equal(next(seen), nil)
    end },

    { "a netlist says what to compute", function()
        local text = [[
Divider
v1 in 0 4
r1 in out {r}
r2 out 0 3k
.param r=9k
.op
.tran 1m 10m
.end
]]
        local netlist = rustscape.netlist_from_text("d.cir", text, { parameters = { r = 1000 } })
        equal(netlist:title(), "Divider")
        equal(table.concat(netlist:analyses(), " "), "op tran")
        equal(#netlist:warnings(), 0)
        local found = netlist:run(1)
        equal(#found:warnings(), 0)
        close(found:column("out.v")[1], 3, 1e-9)
        equal(found:columns()[1].unit ~= nil, true)
        with_file(".csv", function(path)
            found:save(path)
            assert(io.open(path)):close()
        end)
        local run = netlist:simulate(2)
        equal(run:run(), "reached")
        close(run:time(), 0.01, 1e-12)
        close(run:value("out.v"), 3, 1e-6)
        local point = netlist:model(1):compile():simulate():operating_point().simulation
        close(point:value("out.v"), 3, 1e-9)
        fails("invalid-argument", "no analysis 3", netlist.run, netlist, 3)
        fails("invalid-argument", "no analysis 0", netlist.run, netlist, 0)
        fails("invalid-argument", "`stop` has no meaning", netlist.simulate, netlist, 2, { stop = 1 })
        fails("unknown-name", "`x`", found.column, found, "x")
        fails("invalid-setting", "other", rustscape.netlist, "d.cir", { dialect = "other" })
        local project = rustscape.project()
        fails("invalid-setting", "other", project.set_dialect, project, "other")
    end },

    { "a unit is written and used", function()
        with_file(".so", function(runtime)
            -- The header of a library for Linux with the mark of the runtime.
            -- Nobody loads it.
            local file = assert(io.open(runtime, "wb"))
            file:write("\127ELF\2\1\1", ("\0"):rep(9), "\3\0\62\0")
            file:write("rustscape-fmu-runtime-format-1;")
            file:close()
            with_file(".fmu", function(path)
                local model = rustscape.open(models .. "lag.scape"):model()
                model:export_unit(path, { runtimes = { runtime }, kinds = "cs", name = "own", stop = 1 })
                fails("invalid-setting", "none", model.export_unit, model, path, { kinds = "none" })
                local project = rustscape.project()
                local use = { kind = "cs", step = 0.5, isolate = true, time_limit = 5 }
                project:add_unit(path, "part", use)
                equal(table.concat(project:components(), " "), "part")
                fails("invalid-setting", "time_limit", project.add_unit, project, path, "other",
                    { time_limit = 0 })
                local run = project:model():compile():simulate()
                fails("unit-failed", "", run.start, run)
            end)
        end)
    end },

    { "everything that compiles takes a phasor", function()
        local model = rustscape.from_text("coil.scape", [[
component coil
  variables
    i = {value = {0, 'A'}, priority = priority.high};
    P = {0, 'W'};
  end
  equations
    {100, 'V'}*sin({100*pi, 'rad/s'}*time) == {10, 'mH'}*der(i) + {2, 'Ohm'}*i;
    P == {2, 'Ohm'}*i^2;
  end
end
]]):model()
        local links = { { from = { threshold = "P", rising = 700 }, to = { pin = "hot" } } }
        local run = model:coupled(nil, links, { phasor = "50 Hz" }):simulate { stop = 0.2 }
        run:run()
        -- The mean power of 26.85 A in 2 Ohm.
        close(run:value("P"), 1e4 / (4 + math.pi ^ 2), 0.05)
        equal(run:results():phasor_frequency(), 50)
        local charge = rustscape.open(models .. "charge.vams")
        fails("phasor-unsupported", "noise", charge.mixed, charge, "charge", nil, { phasor = 50 })
        with_file(".so", function(runtime)
            local file = assert(io.open(runtime, "wb"))
            file:write("\127ELF\2\1\1", ("\0"):rep(9), "\3\0\62\0")
            file:write("rustscape-fmu-runtime-format-1;")
            file:close()
            with_file(".fmu", function(path)
                local options = { runtimes = { runtime }, outputs = { "i.re" }, phasor = 50 }
                model:export_unit(path, options)
                options.phasor = nil
                fails("unknown-name", "i.re", model.export_unit, model, path, options)
            end)
        end)
    end },

    { "a page shows a mechanism", function()
        local project = rustscape.from_text("pendulum.scape", [[
mechanism pendulum
  bodies
    bob = sphere({1, 'kg'}, {0.1, 'm'}, at = {[0.5 0 0], 'm'});
  end
  joints
    hinge = revolute(ground, bob, [0 -1 0]);
  end
end
]])
        local run = project:model():compile():simulate { stop = 0.1 }
        run:run()
        with_file(".html", function(path)
            run:save_view(path)
            run:save_view(path, { plots = { "hinge.*" }, title = "<A pendulum>" })
            local file = assert(io.open(path, "rb"))
            local page = file:read("*a")
            file:close()
            equal(page:sub(1, 15), "<!DOCTYPE html>")
            equal(page:find("&lt;A pendulum&gt;", 1, true) ~= nil, true)
            fails("unknown-name", "nothing", run.save_view, run, path, { plots = { "nothing" } })
        end)
        fails("unreadable-file", "no/folder", project.add_robot, project, "a.urdf", "no/folder")
    end },
}
