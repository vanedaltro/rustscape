-- Radio circuits and states that repeat. The shared scenario tests the numbers of a
-- larger circuit; here are closed forms and mistakes.

local rustscape = require "rustscape"
local support = require "support"
local close, equal, fails = support.close, support.equal, support.fails

-- `v = u + u^3/10`, and a part that needs the time.
local CURVE = [[
component curve
  inputs
    u = {0, 'V'};
  end
  variables
    v = {0, 'V'};
    w = {0, 'V'};
  end
  equations
    v == u + {0.1, '1/V^2'}*u^3;
    der(w) == (u - w)/{1, 'ms'};
  end
end
]]

local function curve()
    return rustscape.from_text("curve.scape", CURVE):model():compile():simulate {}
end

-- A resistor of 100 ohms in series between ports of 50 ohms: S11 = S21 = 1/2.
local function resistor()
    local one = { { 1, 100 }, { 0, 1 } }
    return rustscape.network_from_matrices({ 1e9, 2e9 }, { one, one }, { references = 50, parameter = "ABCD" })
end

return {
    {
        "networks and their files",
        function()
            local own = resistor()
            equal(#own:ports(), 2)
            equal(own:frequencies()[2], 2e9)
            local through = own:element(2, 1)
            close(through.real[1], 0.5, 1e-12)
            close(through.imaginary[1], 0, 1e-12)
            close(own:decibels(1, 1)[2], 20 * math.log(0.5) / math.log(10), 1e-12)
            local again = rustscape.network_from_text("own.s2p", own:text())
            close(again:element(1, 1).real[1], 0.5, 1e-15)
            -- Two of them are one of 200 ohms: S21 = 100/(100 + 200).
            close(own:followed_by(own):element(2, 1).real[1], 1 / 3, 1e-12)
            fails("invalid-argument", "Q", own.element, own, 1, 1, "Q")
            fails("invalid-argument", "XY", own.text, own, { format = "XY" })
            fails("unreadable", "missing.s2p", rustscape.network, "missing.s2p")
            -- As many numbers as three rows of two, but not in such rows.
            fails("invalid-argument", "same length", rustscape.network_from_matrices, { 1e9 },
                { { { 1, 0 }, { 0 }, { 0, 0, 1 } } })
        end,
    },
    {
        "lines",
        function()
            local air = rustscape.line(100, 1)
            local quarter = air:network(0.25, { 299792458 }, { 50, 200 })
            close(quarter:element(2, 1).imaginary[1], -1, 1e-9)
            local board = { permittivity = 4.3, height = 1.6e-3 }
            local strip = rustscape.line_with_impedances("microstrip", board, 50, 2.4e9)
            close(strip:waves(2.4e9)[1].impedance, 50, 1e-6)
            fails("invalid-argument", "rope", rustscape.line_on_board, "rope", board, 1e-3)
        end,
    },
    {
        "states that repeat",
        function()
            local run = curve()
            local drives = { { input = "u", amplitude = 0.2, frequency = 50, mean = 0.5 } }
            local state = run:periodic_state(50, { drives = drives })
            -- For `m + A cos`, the gain is `1 + 3 a (m^2 + A^2/4)`.
            local gain = state:gain("v", 1, "u", 1)
            close(gain.real, 1 + 0.3 * (0.25 + 0.01), 1e-9)
            assert(run:follow_periodic(state, 2).last < 1e-3)

            drives = {
                { input = "u", amplitude = 0.5, frequency = 50 },
                { input = "u", amplitude = 0.2, frequency = 63 },
            }
            state = run:periodic_state({ 50, 63 }, { drives = drives })
            close(state:amplitude("v", { 2, -1 }).real, 0.75 * 0.1 * 0.25 * 0.2, 1e-9)
            fails("unknown-name", "nothing", state.spectrum, state, "nothing")
            fails("invalid-argument", "colour", run.periodic_state, run, 50, { colour = 1 })
        end,
    },
}
