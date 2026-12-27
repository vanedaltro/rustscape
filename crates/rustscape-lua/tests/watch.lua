-- Looking at a run while it goes on.

local rustscape = require "rustscape"
local support = require "support"
local close, equal, fails = support.close, support.equal, support.fails

return {
    { "a watch shows where a run is and changes nothing", function()
        local alone = support.relax():simulate(support.precise(4))
        alone:run()
        local run = support.relax():simulate(support.precise(4))
        local watch = run:watch { variables = { "x" }, rate = 1000 }
        equal(#watch:bodies(), 0)
        equal(watch:variables()[1].name, "x")
        equal(watch:latest(), nil)
        local parts, count, before = 0, 0, -1
        repeat
            parts = parts + 1
            local ended = run:advance_for(4, 0)
            local picture = watch:latest()
            if picture then
                assert(picture.time > before or picture.state == "resting")
                before, count = picture.time, count + 1
                if picture.state == "resting" then
                    equal(picture.values[1], run:value("x"))
                end
            end
        until ended
        assert(parts > 10 and count > 0 and before == 4)
        equal(run:value("x"), alone:value("x"))
        equal(#run:results(), #alone:results())
        equal(#run:changes(), 0)
        equal(watch:is_over(), false)
        fails("invalid-setting", "rate", run.watch, run, { rate = 0 })
        fails("invalid-argument", "`speed`", run.watch, run, { speed = 1 })
    end },

    { "a run waits and repeats what changed", function()
        local run = support.relax():simulate(support.precise(1))
        local watch = run:watch { paused = true, pace = 2 }
        equal(run:advance_for(1, 0.01), nil)
        equal(run:time(), 0)
        equal(watch:latest().state, "paused")
        equal(watch:is_paused(), true)
        equal(watch:pace(), 2)
        watch:set("u", 1500, "mV")
        watch:set_pace()
        equal(watch:pace(), nil)
        watch:resume()
        equal(run:run(), "reached")
        fails("unit-mismatch", "`u`", watch.set, watch, "u", 1, "A")
        fails("unknown-name", "`w`", watch.set, watch, "w", 1)
        local changes = run:changes()
        equal(#changes, 1)
        equal(changes[1].name, "u")
        equal(changes[1].value, 1.5)
        local again = support.relax():simulate(support.precise(1))
        again:repeat_changes(rustscape.read_changes(rustscape.write_changes(changes)))
        again:run()
        equal(again:value("x"), run:value("x"))
        assert(not pcall(again.repeat_changes, again, { { time = 0.5, name = "u", value = 1 } }))
        fails("invalid-value", "line 1", rustscape.read_changes, "time")
    end },

    { "a pause ends when nobody can end it", function()
        local run = support.relax():simulate(support.precise(1))
        run:watch { paused = true }
        collectgarbage()
        collectgarbage()
        equal(run:run(), "reached")
    end },
}
