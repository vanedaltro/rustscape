-- Runs the examples of the documentation. `--> text` after a line says what it
-- prints; spaces stand for the tabs of `print`.

local function read(path)
    local file = assert(io.open(path, "rb"))
    local text = file:read("*a"):gsub("\r\n", "\n")
    file:close()
    return text
end

-- Runs the blocks of a page as one program.
local function check(page, least)
    local text = read(page)
    local printed, expected = {}, {}
    local environment = setmetatable({
        print = function(...)
            local words = { ... }
            for k = 1, select("#", ...) do
                words[k] = tostring(words[k])
            end
            printed[#printed + 1] = table.concat(words, " ")
        end,
    }, { __index = _G })
    -- The blocks are parts of one program; `local` would end with a block.
    local blocks = {}
    for block in text:gmatch("```lua\n(.-)```") do
        blocks[#blocks + 1] = block:gsub("\nlocal ", "\n"):gsub("^local ", "")
    end
    assert(#blocks >= least, "the examples were not found")
    local program = table.concat(blocks, "\n")
    for line in program:gmatch("[^\n]+") do
        expected[#expected + 1] = line:match("%-%-> (.*)$")
    end
    local chunk
    if setfenv then
        chunk = setfenv(assert(loadstring(program, "=" .. page)), environment)
    else
        chunk = assert(load(program, "=" .. page, "t", environment))
    end
    chunk()
    for k = 1, math.max(#printed, #expected) do
        -- Lua 5.4 writes 25.0 for a number that LuaJIT writes as 25.
        local own = tostring(printed[k])
        local wanted = tostring(expected[k])
        if own ~= wanted and own .. ".0" ~= wanted then
            error(string.format("line %d is `%s`, not `%s`", k, own, wanted))
        end
    end
end

return {
    { "the examples print what they say", function()
        check("docs/bindings/lua.md", 10)
    end },

    { "the example with an assembly prints what it says", function()
        check("docs/cad.md", 1)
    end },
}
