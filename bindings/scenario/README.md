# One scenario for every language

Each binding computes this scenario with its own functions and writes the
numbers to a file. On one machine, the files of all languages must be the same to
the last bit. `boiler.scape` and `wrong.scape` are the models. The Rust version is
`crates/rustscape/examples/scenario.rs`; follow it if this text leaves a doubt.

```sh
just scenario                  # writes target/scenario/rust.txt
just scenario-compare          # compares all files in target/scenario
just scenario-compare A B ...  # compares the named files with the first of them
```

The comparison names the first difference, with its section, column, row and
both values.

## Rules

- All numbers without a unit are in SI units, and all numbers in the file are.
- The input functions use only `+`, `-`, `*` and `/`, in the order written here,
  with one rounding for each. C and C++ compilers may join a product and a sum
  into one operation, which gives other bits: compile with `-ffp-contract=off`
  (`/fp:precise` for MSVC).
- Do not convert units yourself where a section names one; give it to the binding.

## File

Text in UTF-8, one item on each line, ending with a line feed:

```text
rustscape-scenario 1
section NAME
column NAME COUNT            followed by COUNT lines, each one number
value NAME NUMBER
text NAME TEXT
end
```

A NUMBER is the 64-bit IEEE 754 value as 16 lowercase hexadecimal digits, the
sign and exponent first: 1.0 is `3ff0000000000000`. In C, copy the `double` into
a `uint64_t` and print it with `%016" PRIx64`; in Python use
`struct.pack(">d", x).hex()`; in Lua 5.3 and later (LuaJIT needs its `ffi`)
`string.format("%016x", (string.unpack("<i8", string.pack("<d", x))))`.

## Preparation

Open `boiler.scape` as a project. Build its only component with the override
`C` = `8 kJ/K`. Compile it with the adjustable parameter `G`.

"The options" are: `stop` 300, `rtol` 1e-7, `atol` 1e-10, `max_step` 5, `record`
`T`, `on` and `loss`. All others keep their defaults.

## Sections

1. **`run`** Make a simulation with the options. Two functions supply inputs:
   - `draw(t) = 100 + 2*t` in W, sampled every 10 s,
   - `room(t) = 20 + p*(1 - p)` with `p = t/300`, in the unit `degC`, continuous.

   Advance to 60 s and take a snapshot. Set `G` to `8/1000` in the unit `kW/K`.
   Run to the stop time. Write the columns `time`, `T`, `on` and `loss`, then the
   present value of `T` in `degC` as the value `T`. The thermostat switches
   off, on and off again during the run.
2. **`other`** Restore the snapshot, set `G` to `6/1000` `kW/K`, run to the stop
   time, and write the same items.
3. **`again`** Restore the snapshot, set `G` to `8/1000` `kW/K`, run to the stop
   time, and write the same items. They equal those of `run`.
4. **`steps`** Make a new simulation with the options and start it. Do 40 times:
   set `draw` to 500 (first, third, ...) or 1500 (second, fourth, ...), advance by
   0.25 s, and note the time and `T`. Write the columns `time` and `T`.
5. **`rest`** Make a new simulation with the options, but `stop` 100. Set `draw` to
   `1.8` in `kW`. Find the operating point. Write its values `T` and `loss`.
6. **`linear`** Linearise at this operating point from `draw` to `T`. For each pole
   write the values `pole.real` and `pole.imaginary`. Write the response at 0, 1e-4
   and 1e-3 Hz as the columns `real` and `imaginary`.
7. **`sweep`** Sweep the simulation of section 5 on two threads over a grid: `G` =
   4, 8 and `draw` = 1000, 1500, the last changing fastest. Write the values of `T`
   at the end as the column `T`.
8. **`sensitivities`** With the same simulation, find how `T` depends on `G` and
   `draw` at 50 s and 100 s. Write the values of `T` as the column `T` and both
   derivatives as the columns `G` and `draw`.
9. **`fit`** With the same simulation, find `G` between 1 and 20 from its present
   value on, with the default options, from these measurements of `T`: 320.25 at
   25 s, 320.5 at 50 s, 320.625 at 75 s and 320.75 at 100 s. Write the values `G`,
   `deviation` and `sum_of_squares`.
10. **`function-error`** Make a new simulation with the options. `draw` is a
    function, sampled every 10 s, that returns 1000 up to 25 s and then fails with
    an error that carries the number 42. Run it, which must fail. Write the code of
    the error as the text `code`, its time as the value `time`, and the number that
    came back with the original error as the text `original`. Write the columns
    `time` and `T` of what was recorded until then.
11. **`model-error`** Build the only component of the text of `wrong.scape`, given
    as text with this name, which must fail. Write the texts `code`, `file`, `line`
    and `column` of the error.
