-- Runs, stepping, going back and results.

local support = require "support"
local close, equal, fails = support.close, support.equal, support.fails
local exp = math.exp

return {
    { "a frame loop advances by the time of each frame", function()
        local run = support.relax():simulate(support.precise(10))
        local frame = 1 / 60
        local expected, voltage = 0, 0
        for k = 1, 120 do
            local input = k <= 60 and 4 or -2
            run:set("u", input)
            equal(run:advance_by(frame), "reached")
            expected = expected + frame
            equal(run:time(), expected)
            voltage = input + (voltage - input) * exp(-frame / 2)
            close(run:value("x"), voltage, 1e-7)
        end
        close(run:time(), 2, 1e-12)
    end },

    { "inputs, ramps and parameters have units", function()
        local run = support.relax():simulate(support.precise(4))
        equal(run:is_started(), false)
        fails("not-started", "`x`", run.value, run, "x")
        run:set("u", 1500, "mV")
        close(run:value("u"), 1.5, 1e-15)
        run:set("tau", 500, "ms")
        run:start()
        equal(run:is_started(), true)
        equal(run:time(), 0)
        equal(run:run(), "reached")
        equal(run:time(), 4)
        close(run:value("x", "mV"), 1500 * (1 - exp(-8)), 1e-4)
        -- From x0 with a ramp a + b t: a + b (t - tau) + (x0 - a + b tau) exp(-t / tau)
        local other = support.relax():simulate(support.precise(4))
        other:set_ramp("u", 1000, 500, "mV")
        other:run()
        close(other:value("x"), 1 + 0.5 * (4 - 2) + (0 - 1 + 0.5 * 2) * exp(-2), 1e-7)
        fails("unknown-name", "`darw`", run.set, run, "darw", 1)
        fails("unit-mismatch", "`u`", run.set, run, "u", 1, "A")
        assert(not pcall(run.set, run, "u", 0 / 0))
        fails("invalid-argument", "`value` of `set` must be a number, not a string", run.set, run, "u", "3 V")
        assert(not pcall(run.advance_to, run, 1))
        assert(not pcall(run.advance_by, run, 0 / 0))
    end },

    { "snapshots return to a moment", function()
        local run = support.relax():simulate(support.precise(4))
        run:advance_to(1)
        local snapshot = run:snapshot()
        local rows = #run:results()
        run:set("u", 0)
        run:run()
        close(run:value("x"), 4 * (1 - exp(-0.5)) * exp(-1.5), 1e-7)
        for _ = 1, 2 do
            run:restore(snapshot)
            equal(run:time(), 1)
            equal(#run:results(), rows)
            run:run()
            close(run:value("x"), 4 * (1 - exp(-2)), 1e-7)
        end
        fails("wrong-snapshot", "another", support.relax():simulate().restore,
            support.relax():simulate(), snapshot)
    end },

    { "a canceller stops the next advance once", function()
        local run = support.relax():simulate(support.precise(4))
        run:canceller():cancel()
        equal(run:run(), "cancelled")
        assert(run:time() < 4)
        equal(run:run(), "reached")
        close(run:value("x"), 4 * (1 - exp(-2)), 1e-7)
    end },

    { "results have a length, rows, columns and iteration", function()
        local run = support.relax():simulate(support.precise(4, { interval = 0.5, record = { "x" } }))
        run:run()
        local results = run:results()
        equal(results:model(), "relax")
        equal(#results, 9)
        equal(#results:columns(), 1)
        equal(results:columns()[1].name, "x")
        local times, x = results:times(), results.x
        equal(#x, 9)
        equal(x:name(), "x")
        for k = 1, 9 do
            equal(times[k], (k - 1) * 0.5)
            close(x[k], 4 * (1 - exp(-times[k] / 2)), 1e-7)
            equal(results[k].time, times[k])
            equal(results[k].x, x[k])
        end
        for _, outside in ipairs { 0, 10, -1, 1.5, 1e300, 0 / 0 } do
            equal(x[outside], nil)
            equal(results[outside], nil)
        end
        local count = 0
        for k, value in x:each() do
            count = count + 1
            equal(k, count)
            equal(value, x[k])
        end
        equal(count, 9)
        count = 0
        for k, row in results:each() do
            count = count + 1
            equal(row.x, x[k])
        end
        equal(count, 9)
        local copy = results:values("x", "mV")
        equal(type(copy), "table")
        close(copy[9], 1000 * x[9], 1e-9)
        equal(x:values()[9], x[9])
        fails("unknown-name", "`y`", function()
            return results.y
        end)
        fails("unknown-name", "`high`", results.column, results, "high")
        fails("unit-mismatch", "`x`", results.values, results, "x", "A")
        fails("invalid-argument", "no `y`", function()
            return x.y
        end)
        equal(tostring(results), "rustscape results of `relax` with 9 rows")
    end },

    { "results do not change when the simulation goes on", function()
        local run = support.relax():simulate(support.precise(4, { interval = 1 }))
        run:advance_to(2)
        local early = run:results()
        local x = early:column("x")
        local value = x[3]
        run:run()
        equal(#early, 3)
        equal(#x, 3)
        equal(x[3], value)
        equal(#run:results(), 5)
    end },

    { "events and modes are found", function()
        local run = support.relax():simulate(support.precise(4, { interval = 4, events = true }))
        run:run()
        local results = run:results()
        local events = results:events()
        equal(#events, 1)
        local before, after = results[events[1].before], results[events[1].after]
        equal(before.high, 0)
        equal(after.high, 1)
        -- 4 (1 - exp(-t / 2)) = 3
        close(after.time, 2 * math.log(4), 1e-6)
        equal(results:modes("x"), nil)
        equal(#results:mode_changes(), 0)
        local summary = run:summary()
        equal(summary.events, 1)
        equal(summary.model, "relax")
        equal(summary.time, 4)
        equal(summary.sources[1].count, 1)
        equal(summary.sources[1].line, 16)
        assert(summary.steps > 0 and summary.text:find("steps", 1, true))
        equal(#run:warnings(), 0)
    end },

    { "charts give the names of their modes", function()
        local rustscape = require "rustscape"
        local compiled = rustscape.from_text("gate.scape", [[
component gate
  outputs
    y = 0;
  end
  modecharts
    m = modechart
      modes
        mode closed
          equations
            y == 0;
          end
        end
        mode open
          equations
            y == 1;
          end
        end
      end
      transitions
        closed -> open : time > {1, 's'};
      end
      initial
        closed : true;
      end
    end
  end
end
]]):model():compile()
        local run = compiled:simulate { stop = 2 }
        run:run()
        equal(run:value("y"), 1)
        local changes = run:results():mode_changes()
        equal(#changes, 2)
        equal(changes[1].from, nil)
        equal(changes[1].to, "closed")
        equal(changes[2].from, "closed")
        equal(changes[2].to, "open")
        close(changes[2].time, 1, 1e-6)
        local modes = run:results():modes(changes[1].chart)
        equal(table.concat(modes, " "), "closed open")
    end },

    { "results are saved in both kinds of units", function()
        local compiled = require "rustscape".from_text("grow.scape", [[
component grow
  variables
    x = {value = {0, 'mm'}, priority = priority.high};
  end
  equations
    der(x) == {2, 'mm/s'};
  end
end
]]):model():compile()
        local run = compiled:simulate { stop = 1, interval = 1 }
        run:run()
        local function last(units)
            local path = os.tmpname()
            os.remove(path)
            path = path .. ".csv"
            run:results():save(path, units)
            local file = assert(io.open(path))
            local text = file:read("*a")
            file:close()
            os.remove(path)
            local line = text:match("([^\n]+)\n?$")
            return tonumber(line:match(",([^,]+)$"))
        end
        close(last(), 2, 1e-9)
        close(last("declared"), 2, 1e-9)
        close(last("si"), 0.002, 1e-12)
        local results = run:results()
        fails("invalid-request", "`.csv`", results.save, results, "results.txt")
        fails("invalid-argument", "`metric`", results.save, results, "a.csv", "metric")
        fails("unwritable", "nowhere", results.save, results, "nowhere/at/all.csv")
        for _, ending in ipairs { "parquet", "arrow" } do
            local path = os.tmpname()
            os.remove(path)
            path = path .. "." .. ending
            results:save(path)
            local file = assert(io.open(path, "rb"))
            local mark = file:read(4)
            file:close()
            os.remove(path)
            equal(mark, ending == "parquet" and "PAR1" or "ARRO")
        end
    end },

    { "a memory limit moves values to a file", function()
        local run = support.relax():simulate(support.precise(4, { interval = 0.001, memory_limit = 0 }))
        run:run()
        local results = run:results()
        fails("not-in-memory", "copy the values", results.column, results, "x")
        local x = results:values("x")
        equal(#x, 4001)
        close(x[4001], 4 * (1 - exp(-2)), 1e-7)
    end },

    { "a network runs in pieces", function()
        local rustscape = require "rustscape"
        local function net(coupler)
            local text = [[component net
components
    source = foundation.electrical.sources.ac_voltage(amp = {100, 'V'}, frequency = {50, 'Hz'});
    r = foundation.electrical.elements.resistor(R = {1, 'Ohm'});
    line = COUPLER;
    c = foundation.electrical.elements.capacitor(c = {20, 'uF'}, r = {0.1, 'Ohm'});
    load = foundation.electrical.elements.resistor(R = {20, 'Ohm'});
    ground = foundation.electrical.elements.reference;
end
connections
    connect(source.p, r.p);
    connect(r.n, line.p);
    connect(line.n, c.p, load.p);
    connect(source.n, c.n, load.n, ground.V);
end
equations
    assert(load.v < {50, 'V'}, 'too much', Action = simscape.enum.assert.action.warn);
end
end
]]
            text = text:gsub("COUPLER", coupler)
            return rustscape.from_text("net.scape", text):model()
        end
        local coupler = "foundation.electrical.couplers.split_inductor"
        local model = net(coupler .. "(l = {10, 'mH'}, delay_time = {20, 'us'})")
        local one = model:run_split { stop = 0.02, interval = 1e-4 }
        local four = model:run_split { stop = 0.02, interval = 1e-4, threads = 4 }
        local first, second = one.results:values("load.v"), four.results:values("load.v")
        equal(#first, 201)
        for k = 1, #first do
            equal(first[k], second[k])
        end
        equal(#one.couplers, 1)
        equal(one.couplers[1].name, "line")
        assert(one.couplers[1].error > 0 and one.couplers[1].error < 0.03 * one.couplers[1].largest)
        assert(one.text:find("2 pieces", 1, true))
        assert(tostring(one.warnings[1].message):find("too much", 1, true))
        fails("cannot-split", "interval", model.run_split, model, { stop = 0.02 })

        local found = net("foundation.electrical.elements.inductor")
            :places_to_split { stop = 0.02, threads = 2 }
        equal(found.places[1].component, "line")
        equal(found.places[1].coupler, coupler)
        equal(#found.together, 0)
        assert(found.text:find(found.reason, 1, true))
    end },

    { "energy accounts balance", function()
        local rustscape = require "rustscape"
        local project = rustscape.open("docs/tutorial/circuit/rc.scape")
        local compiled = project:model():compile()
        local run = compiled:simulate { stop = 0.1, energy = true, rtol = 1e-8 }
        run:run()
        local report = run:energy()
        local by_name = {}
        for _, account in ipairs(report.accounts) do
            by_name[account.component] = account
        end
        -- 1 uF at 9 V: C V^2 / 2 is stored, and as much is lost in any resistor.
        local energy = 1e-6 * 9 ^ 2 / 2
        close(by_name.store.stored, energy, 1e-4 * energy)
        close(by_name.series.dissipated, energy, 1e-3 * energy)
        close(report.total.supplied, 2 * energy, 1e-3 * energy)
        local other = compiled:simulate()
        fails("invalid-request", "option `energy`", other.energy, other)
    end },

    { "amplitudes at one frequency", function()
        local rustscape = require "rustscape"
        local model = rustscape.from_text("coil.scape", [[
component coil
  parameters
    L = {10, 'mH'};
  end
  variables
    i = {value = {0, 'A'}, priority = priority.high};
    theta = {value = {0, 'rad'}, priority = priority.high};
    P = {0, 'W'};
  end
  equations
    der(theta) == {100*pi, 'rad/s'};
    {100, 'V'}*sin(theta) == L*der(i) + {2, 'Ohm'}*i;
    P == {2, 'Ohm'}*i^2;
  end
end
]]):model()
        local compiled = model:compile { phasor = "50 Hz", rotating = { "theta" } }
        local run = compiled:simulate(support.precise(0.2))
        run:run()
        local results = run:results()
        equal(results:phasor_frequency(), 50)
        -- 100 V over 2 Ohm and 10 mH, whose current is behind.
        local size, angle = 100 / math.sqrt(4 + math.pi ^ 2), -math.atan(math.pi / 2)
        local sizes, phases = results:amplitude("i", "mA"), results:phase("i")
        equal(#sizes, #results)
        close(sizes[#sizes], 1000 * size, 1e-3)
        close(phases[#phases], angle, 1e-7)
        local waves = results:waveform("i", { 0.18, 0.1925 })
        close(waves[2], size * math.sin(100 * math.pi * 0.1925 + angle), 1e-5)
        fails("unit-mismatch", "`i`", results.waveform, results, "i", { 0.1 }, "V")
        fails("invalid-argument", "`times`", results.waveform, results, "i", 0.1)
        equal(support.relax():simulate():results():phasor_frequency(), nil)

        close(rustscape.hertz("0.4 kHz"), 400, 1e-9)
        model:compile { phasor = 50, rotating = { "theta" } }
        local function refused(code, part, options)
            fails(code, part, model.compile, model, options)
        end
        refused("invalid-value", "50 V", { phasor = "50 V" })
        refused("invalid-argument", "`phasor`", { phasor = true })
        refused("invalid-setting", "frequency", { phasor = 0 })
        refused("invalid-setting", "`phasor`", { rotating = { "theta" } })
    end },
}
