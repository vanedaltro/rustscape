# Looking at a run while it goes on

A run can be watched while it is computed: the bodies of a mechanism move, and chosen variables draw their curves. Watching never changes a result, not even in the last bit, and the run never waits for the screen. A slow screen gets fewer pictures.

There are three ways: the [model editor](model-editor.md#while-a-run-goes-on), a page that the [command line](#from-the-command-line) shows in your browser, and [your own program](#from-a-program). The editor needs nothing: every run in it is shown at once.

## From the command line

```sh
rustscape run docs/examples/mechanisms driven_arm --stop "20 s" \
    --watch --pace 1 --plot "robot.shoulder.w" --tunable battery.v0
```

The command writes a link. Open it in a browser on the same computer; the run starts then. Drag, Shift and the wheel turn, move and zoom the scene, as on [a page with the motion](multibody.md#a-page-with-the-motion). When the run has ended, the command ends too. The page stays open, and you can play what you saw again.

| Option | Means |
|---|---|
| `--watch` | Shows the run. The table is written only if `--output` asks for it |
| `--plot PATTERN` | A curve for each variable with such a name, also several times |
| `--pace NUMBER` | Seconds of the model in one second of the clock: 1 is real time, 0.1 ten times slower. Without it, the run is as fast as it can be |
| `--tunable NAME` | Lets a parameter be changed during the run. Inputs always can |
| `--save-changes FILE.csv` | Writes which inputs were changed, when, and to what |
| `--changes FILE.csv` | Changes them again at the same times, [with or without `--watch`](#the-same-run-again) |

If the mechanism is in [the sea](water.md#the-sea-in-a-picture), the page shows the surface of the water as it is at the time of the picture, and the mooring lines. **Sea** hides the water.

With `--view FILE.html` the motion is also written to a file, with all moments and not only those that the page was shown.

**Pace:** if the computer cannot keep it, the run goes on as fast as it can, and the page says how many seconds it is behind. The results are the same at every pace.

**Pause, inputs and parameters:** the page has a button to pause, and a field for each input. A change counts from the moment that you see. If the solver was already beyond it, it goes back and makes that step again.

You can load the page again. The run goes on, the fields have the values that you gave, and the curves begin anew.

### Who can see the page

Only your own browser, on this computer, as long as the run goes on:

- The program listens only at the address `127.0.0.1`, which other computers cannot reach.
- The link has a secret of 128 bits that is new for each run. Whoever does not know it gets an empty answer that says "not found". So do not pass the link on to other users of the same computer.
- A page from elsewhere in the same browser gets the same empty answer, even if it knew the link. The program checks for which host and from which page each request comes, so a name on the internet that points to your computer does not help either.
- When the run ends, nobody listens any more.

The page itself loads nothing from anywhere, and the program sends nothing to anybody else.

## The same run again

The run notes each change of an input: the time, the name and the value in SI units.

```text
time,value,name
1.8431372549019607,12.0,battery.v0
```

Given to a run of the same model with the same options, this list repeats the run exactly:

```sh
rustscape run docs/examples/mechanisms driven_arm --stop "20 s" \
    --tunable battery.v0 --changes changes.csv --output again.csv
```

You can also write such a file yourself. It has the changes during a run and not the values at the start, which are those of the model and its options. A change at the end of the run or after it does not happen, and the command says so.

## From a program

One thread runs the simulation, another one looks:

```rust
use rustscape::session::{CompileOptions, Options, Project, RunState, WatchOptions};

let text = "mechanism pendulum
  bodies
    bob = sphere({1, 'kg'}, {0.1, 'm'}, at = {[0.5 0 0], 'm'});
  end
  joints
    hinge = revolute(ground, bob, [0 -1 0]);
  end
end";
let model = Project::from_text("pendulum.scape", text).model(None, &[])?;
let mut run = model.compile(&CompileOptions::default())?.simulate(&Options::until(2.0))?;

// Twenty times as fast as the clock, with the angle in each picture.
let mut watch = run.watch(&WatchOptions::of(&["hinge.q"]).at_pace(20.0))?;
let screen = std::thread::spawn(move || {
    while let Some(picture) = watch.wait(1.0) {
        for (name, pose) in watch.bodies().iter().zip(&picture.places) {
            // Draw the body `name` at `pose.position`, turned by `pose.turn`.
            assert!(!name.is_empty() && pose.position[0].is_finite());
        }
        if picture.state == RunState::Resting {
            return picture.time;
        }
    }
    0.0
});
run.run()?;
assert_eq!(screen.join().unwrap(), 2.0);
# Ok::<(), rustscape::session::Error>(())
```

A program with one thread, such as a game, advances the run in parts with `advance_for(time, seconds)` and looks in between with `latest()`. Where the parts end has no influence on the results. That is different with `advance_by`, which makes steps end at the times that you ask for.

`pause`, `resume`, `set_pace` and `set` of a watch can be called from any thread. `changes` of the simulation has what was changed, `repeat` gives it to another run, and `write_changes` and `read_changes` are the text of the file above. When the last watch is gone, a pause and a pace end, so that no run waits forever.

`shapes` of a simulation in Rust says what the bodies look like, as JSON; the shapes stay the same during a run. For a mechanism in water it also has the waves of the sea, from which a program can compute the surface at any time, and its mooring lines; `bends` of a picture has the places of their points. The names in C, C++, Python and Lua are in [what all languages share](bindings.md#looking-at-a-run). All of them give the same places.

## Limits

- Runs of digital Verilog and mixed runs cannot be watched yet. The command line cannot show a SPICE netlist either, but a program can watch the simulation that `simulate` of a netlist gives.
- With a pace, the results of a run are up to one step ahead of the picture.
- Ramps, input functions and functions of the equations that a program sets during a run are not among the noted changes. Set them again before you repeat the run.
- If a program has returned to a snapshot during a run, its list of changes repeats the run except for rounding.
- With [simulation units](fmi.md#import), a change waits for the end of the step.
- After a fast run, the page of the command line can play only the moments that it was shown. `--view` keeps all of them.
- Sweeps, fits and other analyses make runs of their own, which nobody can watch and in which planned changes do not happen.
