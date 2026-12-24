-- The part of the module that is easier in Lua than in Rust.
--
-- Functions in Rust return `true` and their results, or `false` and an error
-- object. Only Lua can raise an object of its own as an error.

local error, getmetatable, pairs, pcall = error, getmetatable, pairs, pcall
local setmetatable, tostring = setmetatable, tostring

local Error = { __name = "rustscape.error" }

function Error.__tostring(self)
    local text = tostring(self.text)
    if self.where then
        text = text .. "\n  called from " .. tostring(self.where)
    end
    return text
end

function Error.__concat(left, right)
    return tostring(left) .. tostring(right)
end

local function finish(ok, ...)
    if ok then
        return ...
    end
    local problem = ...
    -- `error` puts the place of the caller before a text: 1 is `pcall`, 2 this
    -- function, and 3 the script, because the function between ended with a
    -- tail call.
    local _, place = pcall(error, "", 3)
    place = tostring(place):gsub(":%s*$", "")
    if place ~= "" then
        problem.where = place
    end
    error(setmetatable(problem, Error), 0)
end

local function step(list, position)
    local value = list[position + 1]
    if value ~= nil then
        return position + 1, value
    end
end

-- Functions of the program and their numbers. Neither table keeps a function
-- alive. A function has the same number each time, because an entry stays as
-- long as its function does.
local functions = setmetatable({}, { __mode = "v" })
local numbers = setmetatable({}, { __mode = "k" })
local last = 0

local function find(number)
    local own = functions[number]
    if own ~= nil then
        return own
    end
    -- Before Lua 5.4 calls `__gc` of an object, it clears weak values that only
    -- this object refers to, but not yet weak keys.
    for candidate, present in pairs(numbers) do
        if present == number then
            return candidate
        end
    end
end

return {
    error = Error,

    -- The number of a function.
    number = function(own)
        local number = numbers[own]
        if not number then
            last = last + 1
            number = last
            numbers[own] = number
        end
        functions[number] = own
        return number
    end,

    -- Calls a function by its number. `pcall` keeps the value that was raised.
    call = function(number, ...)
        return pcall(find(number), ...)
    end,

    -- Makes a function of the module from one in Rust.
    raising = function(call)
        return function(...)
            return finish(call(...))
        end
    end,

    -- `object[key]` is a method, or else what `item` finds.
    index = function(methods, item)
        return function(self, key)
            local method = methods[key]
            if method ~= nil then
                return method
            end
            return item(self, key)
        end
    end,

    -- `for position, value in list:each() do`, which `ipairs` of LuaJIT cannot.
    each = function(list)
        return step, list, 0
    end,

    is_error = function(value)
        return getmetatable(value) == Error
    end,
}
