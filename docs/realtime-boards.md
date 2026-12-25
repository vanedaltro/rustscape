# Steps on boards

`boards/` measures how long a step of [generated code](realtime.md#c-source) takes on a small computer. It runs six models, checks their results against values from the desktop, and prints one line of JSON.

## Results

On an ESP32, four of the six models keep up with real time in both kinds of numbers. `ripple_filter` and `ladder` do not: with `float`, a mean step takes 23 and 10 times as long as the time that it computes. The longest step is always the first one, for which code and tables come from the flash. In `motor_drive` with `double` it takes 98 percent of the time that there is.

Each row has the largest mean and the longest step of three reports, one of them right after a reset. All 540 checks of each report were met.

| Board | Processor and clock | Number | Compiler | Model | Mean step | Longest step | Stack | Model memory | Date, commit |
|---|---|---|---|---|---|---|---|---|---|
| ESP32-WROOM-32 | ESP32-D0WD-V3, 240 MHz | `float` | GCC 14.4.0 | `cooled_chip` | 8.9 us | 184 us | 240 B | 216 B | 2026-12-25, 22da717 |
| ESP32-WROOM-32 | ESP32-D0WD-V3, 240 MHz | `float` | GCC 14.4.0 | `ripple_filter` | 114.6 us | 473 us | 400 B | 312 B | 2026-12-25, 22da717 |
| ESP32-WROOM-32 | ESP32-D0WD-V3, 240 MHz | `float` | GCC 14.4.0 | `motor_drive` | 40.4 us | 474 us | 288 B | 512 B | 2026-12-25, 22da717 |
| ESP32-WROOM-32 | ESP32-D0WD-V3, 240 MHz | `float` | GCC 14.4.0 | `hoist` | 3.0 us | 91 us | 192 B | 208 B | 2026-12-25, 22da717 |
| ESP32-WROOM-32 | ESP32-D0WD-V3, 240 MHz | `float` | GCC 14.4.0 | `position_control` | 18.1 us | 324 us | 240 B | 272 B | 2026-12-25, 22da717 |
| ESP32-WROOM-32 | ESP32-D0WD-V3, 240 MHz | `float` | GCC 14.4.0 | `ladder` | 1011.3 us | 4248 us | 1392 B | 2896 B | 2026-12-25, 22da717 |
| ESP32-WROOM-32 | ESP32-D0WD-V3, 240 MHz | `double` | GCC 14.4.0 | `cooled_chip` | 43.8 us | 322 us | 288 B | 384 B | 2026-12-25, 22da717 |
| ESP32-WROOM-32 | ESP32-D0WD-V3, 240 MHz | `double` | GCC 14.4.0 | `ripple_filter` | 943.2 us | 1807 us | 496 B | 560 B | 2026-12-25, 22da717 |
| ESP32-WROOM-32 | ESP32-D0WD-V3, 240 MHz | `double` | GCC 14.4.0 | `motor_drive` | 285.5 us | 980 us | 432 B | 920 B | 2026-12-25, 22da717 |
| ESP32-WROOM-32 | ESP32-D0WD-V3, 240 MHz | `double` | GCC 14.4.0 | `hoist` | 19.3 us | 162 us | 224 B | 352 B | 2026-12-25, 22da717 |
| ESP32-WROOM-32 | ESP32-D0WD-V3, 240 MHz | `double` | GCC 14.4.0 | `position_control` | 199.8 us | 696 us | 224 B | 448 B | 2026-12-25, 22da717 |
| ESP32-WROOM-32 | ESP32-D0WD-V3, 240 MHz | `double` | GCC 14.4.0 | `ladder` | 7452.7 us | 8254 us | 2304 B | 5128 B | 2026-12-25, 22da717 |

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
