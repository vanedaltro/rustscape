# Steps on boards

`boards/` measures how long a step of [generated code](realtime.md#c-source) takes on a small computer. It runs six models, checks their results against values from the desktop, and prints one line of JSON.

## Results

No board has been measured yet.

| Board | Processor and clock | Number | Compiler | Model | Mean step | Longest step | Stack | Model memory | Date, commit |
|---|---|---|---|---|---|---|---|---|---|

A row needs a report from real hardware with `"good":true`. An emulator does not count: it does not model the time of instructions, caches and memory.

## What is measured

| Model | Step | What it has |
|---|---|---|
| `cooled_chip` | 0.1 s | Heat flow with radiation |
| `ripple_filter` | 4.9 us | A pulsed source with events |
| `motor_drive` | 1 ms | Electrical, mechanical and thermal parts with a controller |
| `hoist` | 1 ms | Mechanics that turns and slides |
| `position_control` | 1 ms | A controller and a mass on a spring |
| `ladder` | 0.1 ms | 40 equal sections, large enough for loops over tables |

All but the last are examples of the library. Each runs 1000 steps from its start.

- **Time** is the difference of the processor's cycle counter before and after a step, with interrupts off. The smallest difference around an empty function is subtracted; the report has it as `removed_cycles`. The counter may start again at zero within a step, once at most: 2^32 cycles are 18 s at 240 MHz.
- **`first_cycles`** is the first step, for which code and tables are not in the caches yet. It also counts in the mean and the largest.
- **`largest_cycles`** is the longest step that was seen. It is no proof of an upper limit. Divide it by `cycles_per_second` and compare with `step_nanoseconds` to see how much of the time is left.
- **`stack_bytes`** is what a run needs beyond the measuring itself. The stack is filled with a pattern first, and what has changed afterwards was used. An interrupt during this run is counted too.
- **`model_bytes`** is the memory of one instance. Code and constants are in the output of the `size` tool for the whole program.
- **`failed_checks`** counts values outside their limits. After every 100th step, all integrated variables must be within 1e-9 of those of the engine on the desktop for `double`. For `float`, the limits are 2e-3 around the values of the engine in the steps before and after, because an event may come one step earlier or later.
- **`flags`** has all flags that were set in any step. Others than on the desktop make the case bad.

If the counter does not run, the report has an `error` and no times.

## Writing the models

```sh
cargo run -p rustscape-codegen-c --example boards -- boards/cases/single single
cargo run -p rustscape-codegen-c --example boards -- boards/cases/double double
```

Use `single` where the processor calculates only with 32-bit numbers in hardware. `double` works there too, but slowly, in software. The files are not part of the repository, because they follow from the models.

## ESP32 and ESP32-S3

This needs ESP-IDF 5.1 or later in version 5. It was built with 5.5.7 for the ESP32. On macOS, keep ESP-IDF and the project out of `/tmp`: that is a link, and the build then fails to find its own files.

```sh
cd boards/esp32
idf.py set-target esp32        # or esp32s3
idf.py build size
idf.py -p PORT flash monitor
```

`idf.py -DCASES=double build` measures `double` instead; delete `build` when changing between them. The program runs at 240 MHz on the second core, repeats the report every five seconds, and replaces what was on the board. Code runs from flash through the cache, as in a usual program.

## Cortex-M7

This needs the Arm GNU toolchain and a debugger that supports semihosting. Set the memory of the processor in `memory.ld` and the clock that it has after a reset, which the program does not change:

```sh
cd boards/cortex-m7
make CLOCK_HZ=64000000 CASES=double
make CLOCK_HZ=64000000 CASES=single FPU=fpv5-sp-d16
```

`FPU=fpv5-d16` is for processors that calculate with doubles in hardware, `fpv5-sp-d16` for the others. Load `build/bench-double.elf` with the debugger, switch semihosting on and let it run; the report appears in the debugger. Without a debugger, the program stops at the first output. Caches are on. Data and stack are in the fast memory that `memory.ld` names, which is part of the result: name the memory in the table if it is another.

The program has been compiled and linked, but it has never run.

## Trying it without a board

`cargo test -p rustscape-codegen-c --test boards` runs the common part on the desktop. A simulated clock gives known times, so the test sees whether smallest, mean and largest are right, also when the counter starts again at zero. A second test runs all models and checks their results. Neither gives times of a processor.
