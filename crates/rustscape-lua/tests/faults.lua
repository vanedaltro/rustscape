-- Faults of parts and connections.

local rustscape = require "rustscape"
local support = require "support"
local close, equal, fails = support.close, support.equal, support.fails
local exp = math.exp

-- `tau*der(x) == -x`, which can take longer.
local FADE = [[
component fade
  outputs
    level = {0, 'mV'};
  end
  parameters
    tau = {2, 's'};
  end
  variables
    x = {value = {1, 'V'}, priority = priority.high};
  end
  equations
    level == x;
    law : tau*der(x) == -x;
  end
  faults
    fault slow % It takes longer
      parameters
        factor = 2; % How many times
      end
      changes
        tau = tau*(1 + (factor - 1)*severity);
      end
    end
    fault wrong
      equations
        law : tau*der(x) == {1, 'V'}*sqrt(-1 - x/{1, 'V'}*0);
      end
    end
  end
end
]]

local function fade()
    return rustscape.from_text("fade.scape", FADE)
end

return {
    { "faults are listed and called", function()
        local model = fade():model(nil, nil, { "slow(from = call, factor = 4)" })
        local stated = model:stated_faults()
        local slow, wrong = stated[1], stated[2]
        equal(#stated, 2)
        equal(slow.name, "slow")
        equal(slow.description, "It takes longer")
        equal(slow.grows, true)
        equal(slow.parameters[1].name, "factor")
        equal(slow.parameters[1].value, "2")
        equal(slow.parameters[1].description, "How many times")
        equal(wrong.grows, false)
        local run = model:compile():simulate(support.precise(3))
        run:advance_to(1)
        run:start_fault("slow")
        run:advance_to(2)
        run:end_fault("slow")
        run:run()
        close(run:value("x"), exp(-0.5 - 0.125 - 0.5), 1e-8)
        local changes = run:fault_changes()
        equal(#changes, 2)
        equal(changes[1].fault, "slow")
        equal(changes[1].began, true)
        close(changes[2].time, 2, 1e-9)
        fails("unknown-fault", "wrong", run.start_fault, run, "wrong")
    end },

    { "mistakes in faults are explained", function()
        local project = fade()
        fails("unknown-fault", "did you mean `slow`", project.model, project, nil, nil, { "slo" })
        fails("invalid-argument", "faults", project.model, project, nil, nil, "slow")
        fails("unknown-fault", "`fast`", project.fault_study, project, nil, { cases = { "fast" } })
        fails("invalid-argument", "case", project.fault_study, project, nil, { case = { "slow" } })
    end },

    { "a study compares faults", function()
        local project = fade()
        local seen = {}
        local options = support.precise(2, {
            overrides = { tau = "1 s" },
            cases = { "slow(from = 1 s)", "wrong(from = 1 s)" },
            outputs = { "x", "min(level)" },
            keep = true,
            progress = function(done, all)
                -- The project can be used in the meantime.
                project:add_text("other.scape", "")
                seen[#seen + 1] = done .. "/" .. all
            end,
        })
        local found = project:fault_study("fade", options)
        equal(table.concat(seen, " "), "1/3 2/3 3/3")
        equal(found:outputs()[2].unit, "mV")
        local cases = found:cases()
        equal(#cases, 3)
        equal(cases[1].faults, "")
        equal(cases[1].began, nil)
        close(cases[1].values.x, exp(-2), 1e-8)
        close(cases[2].values["min(level)"], exp(-1.5), 1e-8)
        close(cases[2].began, 1, 1e-9)
        equal(#cases[2].changes, 1)
        close(cases[2].results:column("x")[1], 1, 0)
        equal(cases[3].status, "failed")
        equal(cases[3].values, nil)
        equal(rustscape.is_error(cases[3].error), true)
        assert(tostring(cases[3].error):find("fault `wrong`", 1, true))
        assert(found:to_csv():find("fault,began [s],ended [s],status,x [V]", 1, true) == 1)
        assert(found:to_json("si"):sub(1, 1) == "{")
        assert(found:to_text():find("(none)", 1, true))
        fails("invalid-argument", "units", found.to_csv, found, "inches")

        -- The order and the numbers do not depend on the number of threads.
        options.progress = nil
        for _, threads in ipairs { 1, 3 } do
            options.threads = threads
            equal(project:fault_study("fade", options):to_csv(), found:to_csv())
        end
    end },

    { "a study can be stopped", function()
        local stop = rustscape.stop()
        local options = { canceller = stop }
        options.progress = function() stop:stop() end
        local cases = fade():fault_study(nil, options):cases()
        equal(cases[1].status, "done")
        equal(cases[3].status, "cancelled")
        local reason = {}
        options = { progress = function() error(reason) end }
        local ok, problem = pcall(function() return fade():fault_study(nil, options) end)
        equal(ok, false)
        equal(rawequal(problem.original, reason), true)
    end },
}
