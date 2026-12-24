-- The part of the module that is easier in Lua than in Rust.
--
-- Functions in Rust return `true` and their results, or `false` and an error
-- object. Only Lua can raise an object of its own as an error.

local error, getmetatable, pcall = error, getmetatable, pcall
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

return {
    pcall = pcall,
    error = Error,
    -- Objects that nothing else keeps alive.
    weak = setmetatable({}, { __mode = "v" }),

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
