# Large networks

This page shows how long networks with many parts take, what more threads bring, and how to split a network into pieces that are computed apart. In short:

- One run of a network takes about as long as it has parts. Most models need nothing from this page.
- `--threads` lets several threads work on each step. The results are the same to the last bit. The gain is small, at best 1.3 times as fast, so it is off unless you ask for it.
- `--split` gives the parts on both sides of a *coupler* their own steps. This pays if one part needs far shorter steps than a large rest, such as a switched converter in a network. It changes the results a little, and the run says how much.
- `--places` runs a model once and says where a coupler would help, or why none would.

## How long networks take

Three kinds of networks with 10 to 2,000 parts were measured:

- **battery**: cells in series, each with tables, two time constants and heat to its neighbour and the air
- **feeder**: a power line with three phases, with a section of line and a load for each part
- **pipes**: pipes in a row, with a pump and a tank

All times are in seconds, on a computer with an Apple M2, 8 processors and 24 GB of memory, with one thread. Other programs ran at the same time, so differences of 20 % mean nothing.

| Column | What it is |
|---|---|
| Reading and compiling | Reading the files and the library, and forming the equations |
| Analysis | Finding out how the equations hang together, and making lists of instructions |
| Start | Finding values that fulfil all equations at the beginning |
| Equations, slopes | Computing the equations and their derivatives in each iteration |
| Factorisation, solution | Solving the linear equations of each iteration |
| Choice of states | Choosing which variables are integrated where constraints link them |
| Whole run | Everything except reading and compiling |

### Before

| Network | Parts | Unknowns | Steps | Reading and compiling | Analysis | Start | Equations | Slopes | Factorisation | Solution | Choice of states | Events | Recording | Step control | Whole run | MB |
|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| battery | 10 | 208 | 402 | 0.04 | 0.01 | 0.01 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 | 0.01 | 0.00 | 0.01 | 0.04 | 60 |
| battery | 50 | 1,048 | 395 | 0.09 | 0.03 | 0.03 | 0.02 | 0.02 | 0.01 | 0.01 | 0.00 | 0.04 | 0.02 | 0.05 | 0.23 | 137 |
| battery | 200 | 4,198 | 402 | 0.32 | 0.14 | 0.17 | 0.07 | 0.07 | 0.03 | 0.05 | 0.00 | 0.15 | 0.07 | 0.14 | 0.89 | 378 |
| battery | 500 | 10,498 | 401 | 0.54 | 0.37 | 0.40 | 0.18 | 0.17 | 0.08 | 0.13 | 0.00 | 0.33 | 0.25 | 0.37 | 2.28 | 843 |
| battery | 1,000 | 20,998 | 405 | 1.14 | 1.00 | 1.03 | 0.37 | 0.34 | 0.17 | 0.28 | 0.00 | 0.68 | 0.64 | 0.77 | 5.27 | 1,668 |
| battery | 2,000 | 41,998 | 421 | 2.54 | 3.04 | 3.02 | 0.95 | 0.71 | 0.36 | 0.77 | 0.00 | 1.51 | 1.39 | 2.01 | 13.8 | 3,468 |
| feeder | 10 | 192 | 321 | 0.03 | 0.00 | 0.01 | 0.00 | 0.00 | 0.00 | 0.00 | 0.03 | 0.00 | 0.00 | 0.01 | 0.06 | 51 |
| feeder | 50 | 992 | 403 | 0.04 | 0.01 | 0.03 | 0.01 | 0.00 | 0.02 | 0.01 | 0.32 | 0.00 | 0.01 | 0.03 | 0.45 | 81 |
| feeder | 200 | 3,992 | 469 | 0.07 | 0.07 | 0.12 | 0.07 | 0.02 | 0.10 | 0.08 | 3.10 | 0.00 | 0.05 | 0.17 | 3.76 | 162 |
| feeder | 500 | 9,992 | 432 | 0.16 | 0.27 | 0.47 | 0.18 | 0.05 | 0.30 | 0.23 | 17.6 | 0.00 | 0.22 | 0.54 | 19.9 | 331 |
| feeder | 1,000 | 19,992 | 410 | 0.33 | 0.69 | 0.97 | 0.32 | 0.09 | 0.54 | 0.40 | 55.3 | 0.00 | 0.38 | 0.91 | 59.6 | 586 |
| feeder | 2,000 | 39,992 | 430 | 0.48 | 1.30 | 1.67 | 0.65 | 0.18 | 1.09 | 0.78 | 204.5 | 0.00 | 0.70 | 1.74 | 212.6 | 1,112 |
| pipes | 10 | 111 | 341 | 0.03 | 0.01 | 0.01 | 0.01 | 0.01 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 | 0.00 | 0.03 | 50 |
| pipes | 50 | 551 | 373 | 0.06 | 0.03 | 0.02 | 0.04 | 0.03 | 0.00 | 0.01 | 0.00 | 0.01 | 0.00 | 0.02 | 0.17 | 87 |
| pipes | 200 | 2,201 | 414 | 0.11 | 0.18 | 0.13 | 0.17 | 0.16 | 0.02 | 0.04 | 0.00 | 0.03 | 0.02 | 0.13 | 0.89 | 222 |
| pipes | 500 | 5,501 | 416 | 0.25 | 0.45 | 0.39 | 0.45 | 0.44 | 0.06 | 0.12 | 0.00 | 0.09 | 0.09 | 0.39 | 2.47 | 485 |
| pipes | 1,000 | 11,001 | 416 | 0.46 | 1.10 | 0.85 | 0.90 | 0.87 | 0.11 | 0.26 | 0.00 | 0.17 | 0.22 | 0.80 | 5.29 | 899 |
| pipes | 2,000 | 22,001 | 416 | 0.91 | 3.52 | 2.12 | 1.73 | 1.73 | 0.24 | 0.50 | 0.00 | 0.34 | 0.42 | 1.47 | 12.1 | 1,878 |

Two things stand out. The choice of states took nearly all the time of a feeder and grew with the square of its length, because each equation was compared with all others. And for long networks the analysis grew faster than the network.

### Now

Both are gone: the choice looks only at the rows that share a variable, or is not repeated where it cannot change, and sums of many flows are differentiated term by term. The recorded values are the same to the last bit in all 18 cases. Times are for reading, compiling and running together.

| Network | Parts | Before | Now | Factor | MB before | MB now |
|---|--:|--:|--:|--:|--:|--:|
| battery | 10 | 0.08 | 0.07 | 1.1 | 60 | 61 |
| battery | 50 | 0.33 | 0.25 | 1.3 | 137 | 137 |
| battery | 200 | 1.21 | 0.99 | 1.2 | 378 | 376 |
| battery | 500 | 2.82 | 2.91 | 1.0 | 843 | 842 |
| battery | 1,000 | 6.41 | 5.52 | 1.2 | 1,668 | 1,610 |
| battery | 2,000 | 16.3 | 15.2 | 1.1 | 3,468 | 3,122 |
| feeder | 10 | 0.08 | 0.05 | 1.7 | 51 | 52 |
| feeder | 50 | 0.49 | 0.16 | 3.1 | 81 | 83 |
| feeder | 200 | 3.83 | 0.66 | 5.8 | 162 | 164 |
| feeder | 500 | 20.0 | 1.84 | 10.9 | 331 | 328 |
| feeder | 1,000 | 59.9 | 3.28 | 18.3 | 586 | 608 |
| feeder | 2,000 | 213.1 | 8.37 | 25.5 | 1,112 | 1,170 |
| pipes | 10 | 0.07 | 0.06 | 1.1 | 50 | 50 |
| pipes | 50 | 0.22 | 0.18 | 1.2 | 87 | 85 |
| pipes | 200 | 1.00 | 0.73 | 1.4 | 222 | 220 |
| pipes | 500 | 2.72 | 1.99 | 1.4 | 485 | 496 |
| pipes | 1,000 | 5.75 | 3.81 | 1.5 | 899 | 854 |
| pipes | 2,000 | 13.0 | 8.48 | 1.5 | 1,878 | 1,646 |

From 200 to 2,000 parts, ten times as many, a run takes 12 to 15 times as long. The memory also grows with the number of parts, about 0.6 to 1.6 MB for each, most of it for compiled equations and recorded values. `--record` and `--interval` reduce the latter.

The table comes from `cargo bench -p rustscape --bench networks`, whose last column shows whether two runs recorded the same values.

## Threads

`--threads NUMBER` lets several threads compute the equations and their derivatives; 0 stands for all processors. Each value is computed by the same operations in the same order as with one thread, so the results do not depend on the number. Whole runs in seconds:

| Network | Parts | 1 thread | 2 | 4 | 8 | Best factor |
|---|--:|--:|--:|--:|--:|--:|
| battery | 500 | 1.91 | 1.80 | 2.26 | 2.21 | 1.06 |
| battery | 2,000 | 10.97 | 11.64 | 10.86 | 10.96 | 1.01 |
| feeder | 500 | 1.50 | 1.68 | 1.69 | 1.89 | 1.00 |
| feeder | 2,000 | 7.11 | 7.26 | 7.09 | 7.07 | 1.01 |
| pipes | 500 | 1.68 | 1.89 | 1.34 | 1.28 | 1.31 |
| pipes | 2,000 | 7.82 | 7.65 | 6.93 | 7.04 | 1.13 |

With 16 threads, more than the computer has processors, results are the same too, and no run is faster.

More is not possible this way, because the equations are only a part of the work: a sixth of the time for batteries, a ninth for power lines and a third for pipes. The rest goes to the analysis, the start, the steps themselves and the linear equations. Several threads for the factorisation were built and measured as well. They gained nothing, because it takes less than a sixth of a run and long networks leave few branches to compute at the same time, so they were left out.

Therefore the default is one thread. Small models, those that use functions of your program, and programs for a browser always use one. For many runs of one model, a study with one run on each processor gains far more.

## Pieces

In reality nothing arrives everywhere at once: a wave needs time to pass a line. A coupler is a component with such a delay. What happens on one side reaches the other only after `delay_time`, and until then both sides can be computed without each other. With `--split`, each side is a piece with its own steps, order and events. After each delay, the pieces exchange what went through the coupler.

| Coupler in `foundation` | Takes the place of | What the delay adds |
|---|---|---|
| `electrical.couplers.wave_line` | a line with inductance and capacitance spread evenly | nothing: the delay belongs to the line |
| `electrical.couplers.split_inductor` | an inductor | a capacitance to the ground of `4*delay_time^2/l` |
| `electrical.couplers.split_capacitor` | a capacitor to the ground | an inductance of `4*delay_time^2/c` between its ports |
| `thermal.elements.split_mass` | a thermal mass | a difference of temperature between its ports |
| `isothermal_liquid.elements.split_volume` | a volume of liquid | an inertia of the liquid between its ports |
| `mechanical.translational.split_spring`, `mechanical.rotational.split_spring` | a spring | a small mass or inertia |

For example, a source and its load on both sides of a choke:

```text
choke = foundation.electrical.couplers.split_inductor(l = {10, 'mH'}, delay_time = {20, 'us'});
```

```console
$ rustscape run net.scape --stop 0.02 --interval 1e-4 --split -o net.csv
2 pieces that exchange values every 2.000e-5 s
  piece 1: 4 unknowns, 1157 steps
  piece 2: 7 unknowns, 1153 steps
largest error of each coupler, beside the tolerances of the solver
  choke: 3.930e-2 of 4.831e0 (0.814 %)
```

You choose the places; a model is never split unasked. Without `--split`, the same model with its couplers runs in one piece. `--split` needs `--interval`, because the pieces have steps of their own and agree only on given times. The threads compute the pieces, and their number does not change the results.

If two parts are also connected in another way than through couplers, they stay in one piece. A common ground, or another point with a fixed value, does not connect them. If that leaves only one piece, the run ends with the error `cannot-split`.

### What the error means

The run reports for each coupler the largest difference between what it passes on and what the ordinary component would pass at the same moment: for an inductor a current, for a capacitor a voltage. Both sides are looked at after each of their steps. It comes only from the delay, and shrinks with the square of `delay_time` as long as the network is slow compared with it. In the tests, the difference from the network without couplers is never larger for the variable that the coupler passes on. The error of the solver, which `--rtol` sets, comes on top. `wave_line` reports 0.

A coupler never supplies energy, so it cannot make a stable network unstable. But a delay that is too long bends the results. `limit` ends the run with a message that names the coupler as soon as the error becomes larger. By default there is no limit.

An energy account cannot tell how much of the energy is on its way in a coupler, and calls it unresolved.

### What pieces gain

| Network | In one piece | In pieces | Factor | Difference |
|---|--:|--:|--:|--:|
| A source that switches at 20 kHz, behind a filter whose capacitor is the coupler, and a network of 1,000 unknowns | 40.6 s | 12.7 s, with 2 threads 11.3 s | 3.2 to 3.6 | 0.06 %; reported 0.36 % |
| Four equal networks of 1,000 unknowns each, joined by inductors | 7.8 s | 1 thread 9.2 s, 2 threads 7.1 s, 4 threads 6.5 s | 1.2 | 0.06 % |
| The first network, split at an inductor directly behind the switches (another measurement) | 43.7 s | 44 to 55 s | none | |
| A circuit with 6 unknowns, the example above | 0.03 s | 0.7 s | none | |

So the gain comes from steps, not from threads. Splitting pays if

- one side needs much shorter steps than the other, and the other is large, and
- the coupler keeps the fast changes to itself. A ripple that passes makes the other side take short steps too, and
- the delay can be much longer than the steps of the fast side without a noticeable error.

It does not pay for a uniform network, even a large one. Equal pieces gain only through threads, and lose much of that again because no step can be longer than the delay. The batteries, feeders and pipes above have no place for a single coupler at all: a feeder has three phases side by side, and cells and pipes share their air or tank.

### Finding places

`rustscape run --places` runs the model in one piece and looks for inductors and springs that are the only connection between two parts. It proposes a coupler with a delay for an error of about 1 %, and lists the gain and the error to expect. If nothing is to be gained, it says why. Here `plain.scape` is the network from above with an ordinary inductor as `choke`:

```console
$ rustscape run plain.scape --stop 0.02 --places
splitting this model gains nothing: with one thread, pieces only gain if one of them needs much shorter steps than a large rest, which this estimate cannot see
places, each with its gain and error if it is the only one:
  choke: 0.03 times as fast, 45 % and 55 % of the network, error 4.7e-2 of 4.8e0 (1.0 %)
    foundation.electrical.couplers.split_inductor(delay_time = 1.8e-5)
A coupler has no losses; a resistance needs a component of its own.
```

These are estimates with limits:

- The gain assumes that all pieces need the steps of the whole model, and that each thread is as fast as a single one. On a busy computer the four equal networks reached 1.2 instead of 2.8. It does not see what a slow piece gains by longer steps, so for a switched converter it says too little. Measure it.
- Capacitors, masses, volumes, lines with three phases and rings that need two couplers are not proposed, although you can put couplers there.

## In each language

`Options::threads` in Rust, and `threads` elsewhere, work as in the command line. The [reference of the languages](bindings.md) lists the functions.

| | Run in pieces | Proposals |
|---|---|---|
| Rust | `model.split(&compiling)?.simulate(&options)?` | `model.places_to_split(&compiling, &options)` |
| C | `rustscape_model_run_split` | `rustscape_model_places_to_split` |
| C++ | `model.run_split(options)` | `model.places_to_split(options)` |
| Python | `model.run_split(stop=1, interval=1e-3)` | `model.places_to_split(stop=1)` |
| Lua | `model:run_split { stop = 1, interval = 1e-3 }` | `model:places_to_split { stop = 1 }` |

In a browser, and so in the editor on the site, everything has one thread. Faults, phasors, energy accounts, profiles and views of mechanisms are not available for a run in pieces, nor are digital parts and SPICE netlists.
