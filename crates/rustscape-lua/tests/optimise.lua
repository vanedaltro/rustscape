-- The best design.

local rustscape = require "rustscape"
local support = require "support"
local close, equal, fails = support.close, support.equal, support.fails

-- A load that a spring pulls to its place, with a damper.
local POSITIONER = [[
component positioner
  parameters
    damping = {2, 'N*s/m'};
    price = 0;
    rows = 1;
  end
  variables
    x = {value = {0, 'm'}, priority = priority.high};
    v = {value = {0, 'm/s'}, priority = priority.high};
    cost = 0;
  end
  equations
    der(x) == v;
    {1, 'kg'}*der(v) == {100, 'N/m'}*({1, 'm'} - x) - damping*v;
    cost == price + rows;
  end
end
]]

local function project()
    return rustscape.from_text("positioner.scape", POSITIONER)
end

local function pattern()
    return project():model():compile { adjustable = { "damping" } }:simulate { stop = 3 }
end

-- It should reach 0.9 m as early as possible, but never pass 1.05 m.
local function question()
    return {
        parameters = { { name = "damping", between = { 1, 40 } } },
        goals = { { smallest = { "reaches", "x", 0.9 } } },
        limits = { { measure = { "largest", "x" }, upper = 1.05 } },
    }
end

return {
    { "the best design names what decides", function()
        local seen = 0
        local found = pattern():optimise(question(), {
            progress = function(own)
                assert(own.runs > seen or own.runs == seen)
                seen = own.runs
                if own.goal then
                    assert(own.design.damping >= 1 and own.design.damping <= 40)
                end
            end,
        })
        assert(seen > 0 and seen <= found.runs)
        local best = found.designs[1]
        -- An overshoot of 5 % belongs to this damping ratio.
        local ratio = -math.log(0.05) / math.sqrt(math.pi ^ 2 + math.log(0.05) ^ 2)
        close(best.values.damping / 20, ratio, 1e-3)
        equal(found.kept, true)
        equal(found.coverage, "searched")
        equal(found.combinations, nil)
        equal(best.limits[1].decides, true)
        assert(best.limits[1].price < 0)
        equal(best.goals[1].case, 1)
        equal(best.parameters[1].at, nil)
        equal(#best.parameters[1].slopes, 1)
        assert(found.text:find("decides", 1, true))
        -- The number of threads changes nothing.
        local other = pattern():optimise(question(), { threads = 3 })
        equal(other.designs[1].values.damping, best.values.damping)
    end },

    { "parts, whole numbers and two goals", function()
        local problem = {
            parameters = {
                {
                    name = "damper",
                    parts = {
                        { name = "cheap", values = { price = 1 }, settings = { damping = "4 N*s/m" } },
                        { name = "good", values = { price = 3 }, settings = { damping = "14 N*s/m" } },
                    },
                    guess = "good",
                },
                { name = "rows", whole = { 1, 3 } },
            },
            goals = { { smallest = { "end", "cost" } }, { smallest = { "largest", "x" } } },
        }
        local found = project():optimise(nil, problem, { stop = 3, points = 5 })
        equal(found.coverage, "all")
        equal(found.combinations, 6)
        equal(#found.designs, 2)
        equal(found.designs[1].values.damper, "cheap")
        equal(found.designs[2].values.damper, "good")
        local chosen, rows = found.designs[2].parameters[1], found.designs[2].parameters[2]
        equal(chosen.value, 2)
        equal(rows.at, "lowest")
        -- The other designs of a curve take the place of neighbours.
        equal(#chosen.neighbours, 0)
        problem.goals = { { smallest = { "largest", "x" } } }
        chosen = project():optimise(nil, problem, { stop = 3 }).designs[1].parameters[1]
        equal(chosen.part, "good")
        equal(chosen.neighbours[1].part, "cheap")
        equal(chosen.neighbours[1].value, 1)
    end },

    { "limits that cannot be kept together are named", function()
        local problem = question()
        problem.limits[2] = { measure = { "end", "damping" }, upper = 5 }
        local found = pattern():optimise(problem)
        equal(found.kept, false)
        equal(#found.conflict, 2)
        equal(found.conflict[1], 1)
    end },

    { "a time that never comes is no number", function()
        local problem = question()
        problem.goals[1].smallest[3] = 5
        local seen
        local found = pattern():optimise(problem, { progress = function(own) seen = own end })
        equal(found.kept, false)
        equal(#found.designs[1].parameters[1].slopes, 0)
        equal(seen.goal, nil)
        assert(seen.design.damping >= 1)
    end },

    { "a search can be stopped, and errors end it", function()
        local stop = rustscape.stop()
        local options = { stop = stop, runs = 1e9, starts = 1e6 }
        options.progress = function(own)
            if own.goal then
                stop:stop()
            end
        end
        local found = pattern():optimise(question(), options)
        equal(found.ending, "stopped")
        equal(#found.designs, 1)
        local reason, calls = {}, 0
        options = { progress = function() calls = calls + 1 error(reason) end }
        for _, search in ipairs {
            function() return pattern():optimise(question(), options) end,
            function() return project():optimise(nil, question(), options) end,
        } do
            calls = 0
            local ok, problem = pcall(search)
            equal(ok, false)
            equal(problem.code, "host-function-failed")
            equal(rawequal(problem.original, reason), true)
            equal(calls, 1)
        end
    end },

    { "functions of a model take part", function()
        local run = project():model():compile { adjustable = { "damping", "price" } }
            :simulate { stop = 3 }
        local problem = question()
        problem.goals = { { smallest = { "end", "cost" }, in_case = "dear" } }
        problem.cases = {
            { name = "cheap", values = { price = 1 } }, { name = "dear", values = { price = 3 } },
        }
        local goal = run:optimise(problem, { starts = 1 }).designs[1].goals[1]
        equal(goal.value, 4)
        equal(goal.case, 2)
        equal(goal.readings[1].value, 2)
    end },

    { "mistakes in a question are explained", function()
        local run = pattern()
        local function refused(part, change)
            local problem = question()
            change(problem)
            fails("invalid-argument", part, run.optimise, run, problem)
        end
        refused("needs `goals`", function(own) own.goals = nil end)
        refused("no measure `most`", function(own) own.goals[1].smallest[1] = "most" end)
        refused("has too many items", function(own)
            own.goals[1].smallest = { "reaches", "x", 0.9, "rising", 1 }
        end)
        refused("has too many items", function(own) own.limits[1].measure[3] = 1 end)
        refused("has too many items", function(own)
            -- LuaJIT could not keep them all.
            for k = 1, 100000 do own.goals[1].smallest[k] = "end" end
        end)
        refused("either `smallest` or `largest`", function(own) own.goals[1] = {} end)
        refused("no way `up`", function(own) own.goals[1].smallest[4] = "up" end)
        refused("needs one of", function(own) own.parameters[1].list = { 1 } end)
        refused("a whole number", function(own)
            own.parameters[1] = { name = "damping", whole = { 1.5, 3 } }
        end)
        refused("no part `c`", function(own)
            own.parameters[1] = { name = "d", parts = { { name = "a" } }, guess = "c" }
        end)
        refused("`uper`", function(own) own.limits[1].uper = 3 end)
        refused("either `over`", function(own)
            own.goals[1].over, own.goals[1].in_case = "mean", "a"
        end)
    end },
}
