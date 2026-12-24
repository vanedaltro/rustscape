-- Builds the module for the Lua that runs this script.
--
--     lua crates/rustscape-lua/build.lua DIRECTORY [PROFILE]
--
-- Run it at the root of the repository. It writes `rustscape.so`, or
-- `rustscape.dll` on Windows, into the directory. The profile is one of Cargo,
-- by default `release`.

local directory, profile = arg[1], arg[2] or "release"
if not directory then
    io.stderr:write("usage: lua crates/rustscape-lua/build.lua DIRECTORY [PROFILE]\n")
    os.exit(2)
end

local feature
if rawget(_G, "jit") then
    feature = "luajit"
elseif _VERSION == "Lua 5.4" then
    feature = "lua54"
else
    io.stderr:write("rustscape needs Lua 5.4 or LuaJIT; this is " .. _VERSION .. "\n")
    os.exit(1)
end

local is_windows = package.config:sub(1, 1) == "\\"

local function quoted(text)
    if is_windows then
        return '"' .. text .. '"'
    end
    return "'" .. text:gsub("'", "'\\''") .. "'"
end

local function run(command)
    -- Lua 5.4 gives true, LuaJIT the number 0.
    local result = os.execute(command)
    if result ~= true and result ~= 0 then
        io.stderr:write("this command failed: " .. command .. "\n")
        os.exit(1)
    end
end

run("cargo build --locked --package rustscape-lua --features " .. feature
    .. " --profile " .. quoted(profile))

-- Cargo gives two profiles the directory of another name.
local folder = ({ dev = "debug", test = "debug", bench = "release" })[profile] or profile
local target = os.getenv("CARGO_TARGET_DIR") or "target"

local function open_library()
    local names = { "librustscape_lua.so", "librustscape_lua.dylib", "rustscape_lua.dll" }
    for _, name in ipairs(names) do
        local file = io.open(target .. "/" .. folder .. "/" .. name, "rb")
        if file then
            return file
        end
    end
    error("Cargo built no library in " .. target .. "/" .. folder)
end

local library = open_library()
local contents = library:read("*a")
library:close()

if is_windows then
    local path = quoted((directory:gsub("/", "\\")))
    run("if not exist " .. path .. " mkdir " .. path)
else
    run("mkdir -p " .. quoted(directory))
end
local path = directory .. "/rustscape." .. (is_windows and "dll" or "so")
-- macOS remembers the signature of a file that is overwritten in place, and
-- stops programs that load the new contents.
os.remove(path)
local copy = assert(io.open(path, "wb"))
assert(copy:write(contents))
assert(copy:close())
print("built " .. path .. " for " .. (feature == "luajit" and "LuaJIT" or _VERSION))
