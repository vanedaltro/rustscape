-- Runs all tests of the module with the present version of Lua:
--
--     lua crates/rustscape-lua/tests/run.lua [NAME]
--
-- Run it at the root of the repository. With a name, only tests whose names
-- contain it run.

package.path = "crates/rustscape-lua/tests/?.lua;" .. package.path

local failed, count = 0, 0
for _, group in ipairs { "loading", "running", "watch", "functions", "analyses", "verilog", "mixed", "faults", "optimise", "assembly", "radio", "memory", "guide" } do
    for _, test in ipairs(require(group)) do
        local name = group .. ": " .. test[1]
        if not arg[1] or name:find(arg[1], 1, true) then
            count = count + 1
            local ok, problem = xpcall(test[2], function(problem)
                return debug.traceback(tostring(problem), 2)
            end)
            if not ok then
                failed = failed + 1
                print("FAILED " .. name .. "\n" .. problem)
            end
        end
    end
end
print(string.format("%d tests with %s, %d failed", count, jit and jit.version or _VERSION, failed))
os.exit(failed == 0 and count > 0 and 0 or 1)
