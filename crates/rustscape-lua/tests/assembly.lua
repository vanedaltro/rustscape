-- Mechanisms from CAD assemblies. The arm is that of the shared scenario, which
-- compares what the functions give with other languages.

local rustscape = require "rustscape"
local support = require "support"
local close, equal, fails = support.close, support.equal, support.fails

local folder = "bindings/scenario/robot/"

return {
    { "masses of parts by density and by hand", function()
        local own = rustscape.assembly(folder .. "arm.step")
        equal(#own:warnings(), 0)
        equal(tostring(own):find("4 bodies", 1, true) ~= nil, true)
        -- A plate of 60 x 40 x 10 mm with a hole that has a radius of 5 mm.
        local hole = math.pi * 250
        local stand = own:parts()[1]
        equal(stand.name, "stand")
        equal(stand.bodies[1], "stand")
        equal(stand.mass, nil)
        equal(stand.inertia, nil)
        close(stand.volume, 1e-9 * (24000 - hole), 1e-15)
        local by_hand = "0.8 kg; [20 0 0] mm; [2 3 4] kg*cm^2"
        local parts = own:parts { density = 7850, masses = { arm = by_hand, ["weight#2"] = "20 g" } }
        close(parts[1].mass, 7850e-9 * (24000 - hole), 1e-12)
        close(parts[1].centre[1], 1e-3 * (24000 * 30 - hole * 20) / (24000 - hole), 1e-12)
        close(parts[2].mass, 0.8, 0)
        close(parts[2].centre[1], 0.02, 1e-17)
        close(parts[2].inertia[3][3], 4e-4, 1e-18)
        close(parts[4].mass, 0.02, 0)
        equal(parts[2].problem, nil)
    end },

    { "bodies, features and joints", function()
        local own = rustscape.assembly(folder .. "arm.step")
        local near = own:bodies()[3]
        equal(near.name .. " " .. near.path .. " " .. near.part, "near near weight#1")
        close(near.position[1], 0.12, 1e-15)
        close(near.rotation[2][2], 1, 0)
        local features = own:features("stand")
        equal(features[1].kind, "hole")
        close(features[1].radius, 0.005, 1e-15)
        equal(features[1].area, nil)
        equal(features[2].kind, "flat")
        equal(features[2].radius, nil)
        local joints = own:joints()
        equal(#joints, 3)
        equal(joints[1].kind .. " " .. table.concat(joints[1].bodies, " "), "revolute stand arm")
        equal(joints[1].clear, true)
        equal(#own:notes(), 0)
        local text = own:write { density = 2700 }.text
        local clear = own:accept_clear(text, "stand").text
        assert(clear:find("revolute(stand, arm", 1, true), clear)
        -- Numbers of joints can stand alone.
        equal(own:accept(text, { 1, 2, 3 }, "stand").text, clear)
    end },

    { "a changed file", function()
        local own = rustscape.assembly(folder .. "arm.step")
        local newer = rustscape.assembly(folder .. "arm_new.step")
        local text = own:write { density = 2700 }.text
        equal(#own:update(text).changes, 0)
        local changes = newer:update(text).changes
        equal(#changes, 2)
        equal(changes[1].kind .. " " .. changes[1].bodies[1], "moved near")
        equal(changes[2].kind .. " " .. changes[2].bodies[1], "reshaped near")
        assert(#changes[1].text > 0)
    end },

    { "a text without a file finds the STEP file beside its name", function()
        local text = rustscape.assembly(folder .. "arm.step"):write({ density = 2700 }).text
        -- All of a relative path is a part of the name, but not that of a directory
        -- of the project.
        local alone = rustscape.from_text(folder .. "arm.scape", text)
        equal(alone:model():name(), "bindings.scenario.robot.arm")
        local together = rustscape.open(folder)
        together:add_text(folder .. "arm.scape", text)
        equal(together:model("arm"):name(), "arm")
        fails("unreadable-file", "arm.step", function()
            rustscape.from_text("arm.scape", text):model()
        end)
    end },

    { "mistakes with assemblies", function()
        fails("unreadable-file", "missing.step", rustscape.assembly, "missing.step")
        fails("invalid-step", "bad.step", rustscape.assembly_from_text, "bad.step", "solid cube")
        local own = rustscape.assembly(folder .. "arm.step")
        local text = own:write { density = 2700 }.text
        fails("unknown-part", "bolt", own.features, own, "bolt")
        fails("unknown-part", "bolt", own.parts, own, { masses = { bolt = "1 kg" } })
        fails("invalid-value", "second", own.parts, own, { masses = { arm = "1 second" } })
        fails("unknown-density", "density", own.write, own)
        fails("invalid-argument", "densty", own.write, own, { densty = 1 })
        fails("invalid-argument", "there are 3", own.accept, own, text, { 4 }, "stand")
        fails("invalid-argument", "there are 3", own.accept, own, text, { 0 }, "stand")
        fails("invalid-argument", "number", own.accept, own, text, { "1" }, "stand")
        fails("invalid-argument", "joint", own.accept, own, text, { { name = "x" } }, "stand")
        fails("invalid-argument", "welded", own.accept, own, text, { { joint = 1, kind = "welded" } }, "stand")
    end },
}
