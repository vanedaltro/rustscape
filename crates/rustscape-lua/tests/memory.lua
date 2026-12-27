-- Objects are collected in any order, and closed ones explain themselves.

local rustscape = require "rustscape"
local support = require "support"
local close, equal, fails = support.close, support.equal, support.fails

local function collect()
    -- An object is finalised in one cycle, and what it kept goes in the next.
    for _ = 1, 4 do
        collectgarbage()
    end
end

-- One object of each kind, and a check that it still works alone.
local function everything()
    local project = rustscape.from_text("relax.scape", support.relax_text)
    local model = project:model()
    local compiled = model:compile { adjustable = { "tau" } }
    local run = compiled:simulate(support.precise(4, { interval = 1 }))
    run:set_input_function("u", function()
        return 4
    end, { every = 1 })
    run:advance_to(2)
    local snapshot = run:snapshot()
    local results = run:results()
    local point = run:operating_point().simulation
    local design = rustscape.grid { { "tau", { 1, 2 } } }
    local x2 = 4 * (1 - math.exp(-1))
    local x4 = 4 * (1 - math.exp(-2))
    return {
        { project, function(own)
            equal(own:model():name(), "relax")
        end },
        { model, function(own)
            equal(own:compile():name(), "relax")
        end },
        { compiled, function(own)
            own:simulate({ stop = 1 }):run()
        end },
        { run, function(own)
            -- The canceller below may have been used before.
            if own:run() == "cancelled" then
                own:run()
            end
            close(own:value("x"), x4, 1e-7)
        end },
        { snapshot, function(own)
            assert(tostring(own):find("snapshot", 1, true))
        end },
        { results, function(own)
            close(own.x[3], x2, 1e-7)
        end },
        { results.x, function(own)
            close(own[3], x2, 1e-7)
        end },
        { results:times(), function(own)
            equal(own[3], 2)
        end },
        { point, function(own)
            own:run()
            close(own:value("x"), 4, 1e-6)
        end },
        { point:linearise({ "u" }, { "x" }), function(own)
            close(own:poles()[1].real, -0.5, 1e-9)
        end },
        { design, function(own)
            equal(own[2].tau, 2)
        end },
        { run:canceller(), function(own)
            own:cancel()
        end },
    }
end

return {
    { "each object works after all others are gone", function()
        for k = 1, #everything() do
            local one = everything()[k]
            local object, check = one[1], one[2]
            one = nil -- luacheck: ignore
            collect()
            check(object)
        end
    end },

    { "objects are collected in any order", function()
        -- Orders from a fixed sequence, so that a failure repeats.
        local state = 1
        local function choose(most)
            state = state * 16807 % 2147483647
            return state % most + 1
        end
        for _ = 1, 20 do
            local objects = everything()
            while #objects > 0 do
                local object = table.remove(objects, choose(#objects))
                if choose(2) == 1 then
                    object[2](object[1])
                end
                object = nil -- luacheck: ignore
                collectgarbage()
            end
        end
    end },

    { "a function that refers to its simulation is collected", function()
        local alive = setmetatable({}, { __mode = "k" })
        local function count()
            collect()
            local own = 0
            for _ in pairs(alive) do
                own = own + 1
            end
            return own
        end
        -- LuaJIT can keep an object for one more round in a place of the stack that
        -- nobody uses any more. What really leaks stays for good.
        local function expect(wanted)
            for _ = 1, 5 do
                if count() == wanted then
                    return
                end
            end
            equal(count(), wanted)
        end
        local function make(keep)
            local mark = {}
            alive[mark] = true
            local run = support.relax():simulate(support.precise(4))
            local snapshot
            run:set_input_function("u", function()
                -- Refers to everything that could keep it alive.
                return (mark and run and snapshot or true) and 4
            end, { every = 1 })
            run:advance_to(1)
            snapshot = run:snapshot()
            return keep and run or nil
        end
        make(false)
        expect(0)
        local run = make(true)
        equal(count(), 1)
        run:run()
        close(run:value("x"), 4 * (1 - math.exp(-2)), 1e-7)
        -- A value replaces the function, but the snapshot still has it.
        run:set("u", 1)
        run = nil -- luacheck: ignore
        expect(0)
    end },

    { "replaced functions are released", function()
        local alive = setmetatable({}, { __mode = "k" })
        local run = support.relax():simulate { stop = 1000 }
        for _ = 1, 50 do
            local mark = {}
            alive[mark] = true
            run:set_input_function("u", function()
                return mark and 1
            end)
            run:advance_by(0.01)
        end
        collect()
        local count = 0
        for _ in pairs(alive) do
            count = count + 1
        end
        equal(count, 1)
    end },

    { "setting the same function again takes no memory", function()
        local run = support.relax():simulate()
        local function own()
            return 1
        end
        -- One of Lua and one of C, which is never collected.
        for _, call in ipairs { own, math.abs } do
            run:set_input_function("u", call)
            collect()
            local before = collectgarbage("count")
            for _ = 1, 20000 do
                run:set_input_function("u", call)
            end
            collect()
            local grown = collectgarbage("count") - before
            assert(grown < 50, "it grew by " .. grown .. " KiB")
        end
    end },

    { "an object can run its simulation when it is collected", function()
        local outcome
        local function make()
            local run = support.relax():simulate { stop = 1 }
            run:set_input_function("u", function()
                return 4
            end)
            local function finish()
                local ok, result = pcall(run.run, run)
                outcome = tostring(ok and run:value("x") or result)
            end
            if newproxy then
                getmetatable(newproxy(true)).__gc = finish
            else
                setmetatable({}, { __gc = finish })
            end
        end
        make()
        collect()
        close(tonumber(outcome) or error(outcome), 4 * (1 - math.exp(-0.5)), 1e-4)
    end },

    { "raised values are released", function()
        local alive = setmetatable({}, { __mode = "k" })
        local run = support.relax():simulate { stop = 1 }
        run:set_input_function("u", function()
            local reason = { run = run }
            alive[reason] = true
            error(reason)
        end)
        for _ = 1, 3 do
            assert(not pcall(run.run, run))
        end
        collect()
        equal(next(alive), nil)
    end },

    { "closed objects explain themselves", function()
        local run = support.relax():simulate { stop = 1 }
        run:run()
        local results = run:results()
        local x = results.x
        results:close()
        results:close()
        fails("invalid-argument", "results cannot be used after", function()
            return #results
        end)
        assert(x[1] == 0)
        run:close()
        fails("invalid-argument", "simulation cannot be used after", run.run, run)
        equal(tostring(run), "rustscape simulation (closed)")
    end },

    { "Lua 5.4 closes objects at the end of a block", function()
        local load = loadstring or load
        local chunk = load [[
            local make = ...
            local outside
            do
                local run <close> = make()
                outside = run
            end
            return outside
        ]]
        -- LuaJIT does not know this syntax.
        equal(chunk ~= nil, _VERSION == "Lua 5.4")
        if chunk then
            local run = chunk(function()
                return support.relax():simulate()
            end)
            fails("invalid-argument", "cannot be used after", run.run, run)
        end
    end },

    { "the module opens again", function()
        package.loaded.rustscape = nil
        local again = require "rustscape"
        local run = again.from_text("relax.scape", support.relax_text):model():compile():simulate()
        run:run()
        assert(again.is_error(select(2, pcall(run.set, run, "w", 1))))
        package.loaded.rustscape = rustscape
    end },
}
