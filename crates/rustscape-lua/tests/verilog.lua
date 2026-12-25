-- Programs in Verilog-A and digital Verilog, noise, and studies with a function.
-- The models are those of the shared scenario, whose comments say what to
-- expect.

local rustscape = require "rustscape"
local support = require "support"
local close, equal, fails = support.close, support.equal, support.fails
local pi = math.pi

local models = "bindings/scenario/"

local function bench()
    local project = rustscape.open(models .. "bench.scape")
    project:add_verilog(models .. "filter.va")
    equal(project:is_digital(), false)
    return project:model():compile():simulate { stop = 10e-3 }
end

local function counter(options)
    return rustscape.open(models .. "counter.v"):digital(nil, { LAST = 6 }):simulate(options)
end

local function trimmed(text)
    return (text:gsub("%s+$", ""))
end

return {
    { "programs pause, end and write", function()
        local run = bench()
        fails("invalid-request", "not started", run.finish, run)
        equal(run:run(), "paused")
        close(run:time(), 2e-3, 1e-12)
        equal(run:run(), "finished")
        run:finish()
        local written = run:take_messages()
        equal(#written, 4)
        equal(trimmed(written[1].text), "starts with 2 V")
        equal(written[1].level, "output")
        equal(written[2].level, "info")
        equal(trimmed(written[4].text), "ends after 4 ms")
        close(written[4].time, 4e-3, 1e-12)
        equal(#run:take_messages(), 0)
        local project = rustscape.project()
        fails("unreadable", "none.va", project.add_verilog, project, "none.va")
        project:add_discipline("lane", "foundation.electrical.electrical")
        fails("invalid-argument", "`domain`", project.add_discipline, project, "lane")
    end },

    { "noise has the density of theory", function()
        local run = bench()
        local rest = run:operating_point_for("noise").simulation
        local frequencies = { 1, 100, 1e4 }
        local noise = rest:noise("stage.b.v", frequencies)
        equal(noise.sources[1].label, "thermal")
        equal(noise.sources[2].component, "stage")
        equal(noise.output.si_unit, "V")
        equal(noise.input, nil)
        for k, f in ipairs(frequencies) do
            local gain = 1e6 / (1 + (2e-3 * pi * f) ^ 2)
            close(noise.contributions[1][k] / (4e-24 * gain), 1, 1e-9)
            close(noise.contributions[2][k] / (1e-21 / f * gain), 1, 1e-9)
            close(noise.density[k] / ((4e-24 + 1e-21 / f) * gain), 1, 1e-9)
        end
        -- Between 1 Hz and 1 kHz, atan(w) / 1 ms / 2 pi.
        local total = rest:noise_total("stage.b.v", 1, 1000)
        local white = 4e-18 * (math.atan(2 * pi) - math.atan(2e-3 * pi)) / (2e-3 * pi)
        close(total.powers[1] / white, 1, 1e-6)
        close((total.powers[1] + total.powers[2]) / total.power, 1, 1e-12)
        close(total.rms ^ 2 / total.power, 1, 1e-12)
        equal(total.band[2], 1000)
        fails("invalid-setting", "`ac`", run.operating_point_for, run, "ac")
        fails("invalid-argument", "did you mean `input`", rest.noise, rest, "stage.b.v", { 1 }, { inputs = "u" })
    end },

    { "stimuli give responses", function()
        local rest = bench():operating_point_for("frequency").simulation
        local found = rest:stimulated("stage.b.v", { 0, 100 })
        local w = 0.2 * pi
        close(found.real[1], 1, 1e-9)
        close(found.real[2], 1 / (1 + w * w), 1e-9)
        close(found.imaginary[2], -w / (1 + w * w), 1e-9)
        close(found.phase[2], -math.atan(w) * 180 / pi, 1e-6)
        equal(rest:stimulated("stage.b.v", { 0 }, { analysis = "other" }).real[1], 0)
    end },

    { "descriptor forms have every variable", function()
        local rest = support.relax():simulate():operating_point().simulation
        local own = rest:linearise({ "u" }, { "x" }):descriptor()
        local column, row
        for k, variable in ipairs(own.variables) do
            column = variable.name == "x" and k or column
        end
        for k = 1, own.b.rows do
            row = own.b[k][1] ~= 0 and k or row
        end
        -- tau*der(x) == u - x with tau = 2, up to a factor.
        close(own.e[row][column] / own.b[row][1], 2, 1e-12)
        close(own.a[row][column] / own.b[row][1], -1, 1e-12)
        close(own.c[1][column], 1, 0)
        close(own.d[1][1], 0, 0)
        equal(own.inputs[1].name, "u")
        equal(own.outputs[1].name, "x")
    end },

    { "functions study each sample", function()
        local run = support.relax():simulate(support.precise(4))
        run:set_input_function("u", function() return 5 end)
        local design = rustscape.list({ "tau" }, { { 1 }, { 2 }, { 4 } })
        local seen, cause = {}, { message = "not this one" }
        local samples = run:sweep_with(design, function(own)
            equal(own:is_started(), false)
            local tau = own:value("tau")
            seen[#seen + 1] = string.format("%g", tau)
            if tau == 2 then
                error(cause)
            end
            -- The source can be read meanwhile, but not changed.
            equal(run:time(), 0)
            fails("invalid-argument", "computing", run.run, run)
            -- Its functions take part.
            own:run()
            return { tau = tau, x = own:value("x"), run = own }
        end)
        equal(table.concat(seen, " "), "1 2 4")
        equal(#samples, 3)
        equal(samples[1].status, "done")
        equal(samples[1].index, 1)
        close(samples[1].value.x, 5 * (1 - math.exp(-4)), 1e-7)
        close(samples[3].value.x, 5 * (1 - math.exp(-1)), 1e-7)
        equal(samples[3].values.tau, 4)
        -- What the function returned is not a copy.
        equal(samples[3].value.run:time(), 4)
        equal(samples[2].status, "failed")
        equal(samples[2].error.code, "host-function-failed")
        equal(rawequal(samples[2].error.original, cause), true)
        equal(samples[2].value, nil)

        -- The error has the time that the run has reached.
        samples = run:sweep_with(design, function(own)
            own:advance_to(3)
            if own:value("tau") == 4 then
                own:close()
            end
            error("late")
        end)
        close(samples[1].error.time, 3, 0)
        close(samples[3].error.time, 0, 0)

        samples = run:sweep_with(design, function() end)
        equal(samples[2].status, "done")
        equal(samples[2].value, nil)
        local stop, count = rustscape.stop(), 0
        samples = run:sweep_with(design, function()
            count = count + 1
            stop:stop()
        end, { stop = stop })
        equal(count, 1)
        equal(samples[3].status, "cancelled")
        fails("host-function-failed", "enough", run.sweep_with, run, design, function() end, {
            progress = function() error("enough") end,
        })
        fails("invalid-argument", "a function", run.sweep_with, run, design, 7)
        fails("invalid-argument", "`keep`", run.sweep_with, run, design, print, { keep = true })
    end },

    { "digital signals have values and bits", function()
        local run = counter { record = { "counter.**" } }
        local signals = {}
        for _, own in ipairs(run:signals()) do
            signals[own.name] = own
        end
        equal(signals["counter.level"].is_signed, true)
        equal(signals["counter.level"].width, 8)
        equal(signals["counter.level"].range[1], 7)
        equal(signals["counter.store"].elements[2], 3)
        equal(signals["counter.count"].elements, nil)
        close(run:precision(), 1e-10, 1e-25)
        run:advance_to(0)
        fails("unknown-value", "counter.enable", run.value, run, "counter.enable")
        run:set("counter.enable", 1)
        equal(run:advance_to(12.5e-9), "reached")
        equal(run:value("counter.count"), 3)
        equal(run:bits("counter.level"), "11111010")
        equal(run:value("counter.store[2]"), 6)
        run:set("counter.enable", 0)
        run:set_bits("counter.bus", "01xz")
        run:advance_by(0)
        equal(run:bits("counter.bus"), "01xz")
        run:undrive("counter.bus")
        run:advance_by(0)
        equal(run:bits("counter.bus"), "zzzz")
        fails("invalid-value", "8 bits", run.set, run, "counter.level", 256)
        fails("invalid-argument", "a string", run.set_bits, run, "counter.bus", 1)
    end },

    { "digital runs pause, end and go back", function()
        local run = counter { stop = 60e-9, record = { "counter.*" } }
        run:set("counter.enable", 1)
        run:advance_to(10e-9)
        local early = run:snapshot()
        -- The clock rises at 2.5 ns + 5 ns k; the seventh edge finds the count 6.
        equal(run:run(), "paused")
        close(run:time(), 32.5e-9, 1e-24)
        local written = run:take_messages()
        equal(#written, 1)
        equal(written[1].text, "full at 6\n")
        equal(written[1].file, nil)
        equal(run:run(), "reached")
        local trace = run:trace("counter.count")
        equal(#trace.times, 13)
        for k = 1, 12 do
            close(trace.times[k + 1], (5 * k - 2.5) * 1e-9, 1e-22)
            equal(trace.values[k + 1], k)
        end
        equal(trace.bits[13], "1100")
        local path = os.tmpname()
        fails("invalid-request", ".vcd", run.save, run, path)
        run:save(path .. ".vcd")
        os.remove(path .. ".vcd")
        os.remove(path)
        run:restore(early)
        equal(#run:trace("counter.count").times, 3)
        run:canceller():cancel()
        equal(run:run(), "cancelled")
        run = counter()
        fails("wrong-snapshot", "another design", run.restore, run, early)
        equal(run:run(), "finished")
        equal(run:next_time(), nil)
        close(run:time(), 100e-9, 1e-22)
        run:close()
        fails("invalid-argument", "after `close`", run.time, run)
    end },

    { "digital projects are another kind", function()
        local project = rustscape.open(models .. "counter.v")
        equal(project:is_digital(), true)
        assert(tostring(project):find("digital Verilog", 1, true))
        fails("unknown-module", "`none`", project.digital, project, "none")
        assert(not pcall(project.model, project))
        local model = project:digital("counter")
        equal(#model:warnings(), 0)
        fails("invalid-argument", "did you mean `record`", model.simulate, model, { records = {} })
    end },
}
