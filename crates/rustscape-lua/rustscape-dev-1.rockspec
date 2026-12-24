rockspec_format = "3.0"
package = "rustscape"
version = "dev-1"

source = {
    url = "git+https://github.com/vanedaltro/rustscape",
    branch = "main",
}

description = {
    summary = "Open multi-domain physical simulation engine",
    detailed = [[
        Describe systems as connected components and equations, then simulate
        them, step by step or as a whole. Operating points, linear models,
        sweeps, sensitivities and parameter fits are included.
        Building it needs the current stable Rust.
    ]],
    homepage = "https://github.com/vanedaltro/rustscape",
    license = "MIT",
}

-- Lua 5.1 stands for LuaJIT; `build.lua` refuses the versions between.
dependencies = { "lua >= 5.1, < 5.5" }

build = {
    type = "command",
    build_command = "$(LUA) crates/rustscape-lua/build.lua target/lua/rock",
    install = {
        lib = { rustscape = "target/lua/rock/rustscape.so" },
    },
    platforms = {
        windows = {
            install = {
                lib = { rustscape = "target/lua/rock/rustscape.dll" },
            },
        },
    },
    copy_directories = {},
}

test = {
    type = "command",
    command = "lua crates/rustscape-lua/tests/run.lua",
}
