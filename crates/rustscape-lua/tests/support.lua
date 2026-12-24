-- What several groups of tests use.

local rustscape = require "rustscape"

local support = {}

-- A voltage that follows an input: x' = (u - x) / tau, from x = 0.
support.relax_text = [[
component relax
  inputs
    u = {4, 'V'};
  end
  parameters
    tau = {2, 's'};
    level = {3, 'V'};
  end
  variables
    x = {value = {0, 'V'}, priority = priority.high};
  end
  variables (Event = true)
    high = 0;
  end
  events
    when edge(x > level)
      high = 1;
    end
  end
  equations
    tau*der(x) == u - x;
  end
end
]]

function support.relax()
    local project = rustscape.from_text("relax.scape", support.relax_text)
    return project:model():compile { adjustable = { "tau", "level" } }
end

function support.precise(stop, more)
    local options = { stop = stop, rtol = 1e-9, atol = 1e-12 }
    for name, value in pairs(more or {}) do
        options[name] = value
    end
    return options
end

function support.close(value, expected, tolerance)
    if not (math.abs(value - expected) <= tolerance) then
        error(string.format("%.17g is not %.17g", value, expected), 2)
    end
end

function support.equal(value, expected)
    if value ~= expected then
        error(string.format("%s is not %s", tostring(value), tostring(expected)), 2)
    end
end

-- Calls a function that must fail with a code and a text in its message.
function support.fails(code, part, call, ...)
    local ok, problem = pcall(call, ...)
    if ok then
        error("this should fail with " .. code, 2)
    end
    if not rustscape.is_error(problem) then
        error("this is not an error of the module: " .. tostring(problem), 2)
    end
    if problem.code ~= code or not tostring(problem):find(part, 1, true) then
        error(string.format("`%s` with `%s` was expected, not:\n%s", code, part, tostring(problem)), 2)
    end
    return problem
end

return support
