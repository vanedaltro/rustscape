# Events, modes and the past

Most equations describe gradual change. Some things happen at a moment: a switch opens, a counter goes up, a ball hits the floor. This page describes the parts of the language for that, and those that look back in time. The rest of the language is in [reference.md](reference.md).

Every example on this page is a complete model that the tests build and run.

## Event variables

A variable under `variables (Event = true)` keeps its value until an event changes it. Equations can read it like any other variable, but do not determine it. `when` says at which event it gets which value.

```scape
component sampler
% Holds the value that a wave has every time a clock rises
  parameters
    period = {0.2, 's'};
  end
  variables
    wave = {0, 'V'};
    clock = 0;
    out = {0, 'V'};
  end
  variables (Event = true)
    held = {0, 'V'};
  end
  events
    when edge(clock > 0)
      held = wave;
    end
  end
  equations
    wave == {3, 'V'}*sin(time*{1, 'rad/s'});
    clock == -cos(2*pi*time/period);
    out == held;
  end
end
```

The declared value is the value at the start. It may depend on parameters. An event variable can be a number with or without a unit, a truth value, a member of an enumeration, or an array of one of these. A variable for members of an enumeration accepts only members of that enumeration; in results and in arithmetic it is their number.

An initial equation `n == value` also sets an event variable at the start. There, `value` can use other variables, as in `tripped == (i > limit)`. If the event variable is on the right and another variable on the left, the equation gives a value to that other variable.

## When an event happens

| Event | Happens |
|---|---|
| `edge(condition)` | at the moment at which the condition becomes true |
| `initialevent` | once, after the values at the start are found and before time runs |

A condition that is true for a whole second is one event. A condition that is true from the start is no edge; use `initialevent` for that. This includes conditions that are true because of an initial equation: event variables get those values before the start.

The moment is located within a small tolerance, whatever steps the solver takes. If a condition has parts, as in `time >= a && time < b`, the solver looks for the moment of each part, so a condition is also found if it holds only for a small part of a step. What must be left to the solver is a single comparison that becomes true and false again between two steps, such as a short peak of a smooth signal; a longest step helps there. It also helps if a part of the condition counts something so fast that it changes thousands of times in the run without an event, such as the periods of a carrier: the solver then no longer looks for each of these moments. All this also holds for conditions with `nozc`, which has no effect in an event.

Events can be combined with conditions and with each other:

| Form | Happens |
|---|---|
| `a \|\| b` | at `a` and at `b` |
| `a && b` | if both happen at the same moment |
| `a && condition` | at `a`, if the condition holds then |
| `a && ~b` | at `a`, unless `b` happens at the same moment |

What holds for some time is no event. So `when x > 1` is an error, and so are `edge(a) || x > 1` and `~edge(a)` alone.

## What an event does

```scape
component turnstile
% Counts pulses in pairs, and starts again after four seconds
  variables
    pulse = 0;
  end
  variables (Event = true)
    count = 0;
    last = -1;
    before = -2;
  end
  events
    when edge(time > {4, 's'})
      count = 0;
    elsewhen edge(pulse > 0)
      count = count + 1;
      last = before;
      before = last;
    end
  end
  equations
    pulse == sin(2*pi*(time/{1, 's'} - 0.25));
  end
end
```

**Priority.** If several branches of one `when` happen together, only the first of them counts. There is no `else`.

**Old values.** All values on the right are those from just before the event. The new ones take effect together. So the two last assignments above exchange `last` and `before`.

**One writer.** One `when` may assign a variable in several branches, but two separate ones may not, because the result would depend on their order. Entry actions of a mode chart count as one more writer. The error shows both places.

**Consequences.** After an event the equations are solved again with the new values. That can make other conditions true, which causes further events at the same moment. This goes on until nothing changes. If it does not end after a number of rounds (`micro_step_limit` in the settings of the solver, 1000 by default), the run stops, and the message lists the time and the conditions involved.

## Mode charts

A chart describes a thing that behaves in one of several ways. Each mode has its own equations, and exactly one mode is active.

```scape
component stiction
% A block that is pulled by a spring and moves in jerks
  parameters
    mass = {0.5, 'kg'};
    stiffness = {200, 'N/m'};
    pull = {0.1, 'm/s'};
    still = {6, 'N'};
    sliding = {4, 'N'};
  end
  variables
    x = {value = {0, 'm'}, priority = priority.high};
    v = {0, 'm/s'};
    f = {0, 'N'};
  end
  variables (Event = true)
    slips = 0;
  end
  modecharts (ExternalAccess = observe)
    friction = modechart
      modes
        mode stick
          equations
            v == {0, 'm/s'};
          end
        end
        mode slip
          entry
            slips = slips + 1;
          end
          equations
            f == sliding;
          end
        end
      end
      transitions
        stick -> slip : f > still;
        slip -> stick : v < {0, 'm/s'};
      end
    end
  end
  equations
    der(x) == v;
    mass*der(v) == stiffness*(pull*time - x) - f;
  end
end
```

**Equations.** All modes of a chart must have the same number of equations, like the branches of an `if`. A mode may also contain `assert`, which counts only while the mode is active.

**Transitions.** `a -> b : condition` leaves mode `a` as soon as the condition holds. If several transitions of the active mode are possible, the first in the text is taken. A mode without transitions stays for good.

**Entry actions.** The assignments under `entry` are made once each time a transition enters the mode. They read the values from just before.

**The start.** `initial` lists modes with conditions, and the first whose condition holds is the one at the start. If none holds or there is no list, it is the first mode of the chart. These conditions can use only parameters. A transition that is possible at once is taken before time runs. For the mode in which a run starts, no entry action is made.

**Results.** The name of a chart is a variable with the number of the active mode: 0 for the first mode, 1 for the next. Equations and programs that read results get this number; the tables that `rustscape run` writes show the name of the mode instead, such as `stick`. The mode is recorded at every change, as `friction` here or `brake.friction` for a chart in a part. Equations and the parent of the component can read it, but not set it.

### Sudden changes

A transition can pass through a mode in between, which is active only for that moment. Its equations hold together with the others once, so it can set a new speed:

```scape
component bouncer
% A ball that returns from the floor with a part of its speed
  parameters
    keep = 0.6;
  end
  variables
    height = {value = {1, 'm'}, priority = priority.high};
    speed = {value = {0, 'm/s'}, priority = priority.high};
  end
  variables (Event = true)
    leaving = {0, 'm/s'};
  end
  modecharts
    contact = modechart
      modes
        mode flight
          equations
            der(speed) == {-9.81, 'm/s^2'};
          end
        end
        mode impact
          entry
            leaving = -keep*speed;
          end
          equations
            speed == leaving;
          end
        end
      end
      transitions
        flight -> impact -> flight : height < {0, 'm'} && speed < {0, 'm/s'};
      end
    end
  end
  equations
    der(height) == speed;
  end
end
```

The condition must be false after the change. With `height < {0, 'm'}` alone, the ball would hit again and again at one moment, and the run would stop at the limit for events. The message names the transition.

The bounces follow each other faster and faster, infinitely many of them before about 1.8 s. This model has no mode for a ball at rest, so a run must end before that:

```text
rustscape run bouncer.scape --stop 1.5
```

A longer run, also one with the usual 10 s, stops at about 1.8 s with the error `never-settles`.

If a mode joins two moving bodies, their speeds change at once. With the setting `conserve_impulses` of the solver, the sudden forces between them are taken into account, so that momentum is kept. The same holds if an input jumps, as with a step of voltage across capacitors in series. Without the setting, the new speeds only satisfy the equations. They can then be wrong, and energy accounts leave out what such a jump exchanges; there is a warning.

A jump needs forces without limit. If a condition for leaving a mode limits a force, as in a surface that sticks until `f > breakaway`, the mode cannot bear them: this transition is taken at once, and the jump is computed again in the mode it leads to. So a body that rests on a surface moves off when something hits it.

### Starting in a chosen mode

```scape
component relay
  parameters
    closed_at_start = true;
    R = {5, 'Ohm'};
  end
  variables
    v = {0, 'V'};
    i = {0, 'A'};
  end
  modecharts
    contact = modechart
      modes
        mode OPEN
          equations
            i == {0, 'A'};
          end
        end
        mode CLOSED
          equations
            v == {0, 'V'};
          end
        end
      end
      transitions
        CLOSED -> OPEN : time > {1, 's'};
      end
      initial
        CLOSED : closed_at_start;
      end
    end
  end
  equations
    {10, 'V'} == v + R*i;
  end
end
```

## Values from the past

`delay(u, t)` is the value that `u` had the time `t` ago.

| Option | Meaning |
|---|---|
| `History = value` | the result until the delay has passed since the start; zero if left out. It can use parameters and `time`, which is the present time and not the time looked back to |
| `MaximumDelay = time` | the longest delay; needed if the delay is not fixed before the run |

```scape
component conveyor
% What is put on a belt arrives later; the belt becomes slower
  parameters
    len = {2, 'm'};
  end
  variables
    load = {0, 'kg'};
    fixed = {0, 'kg'};
    slower = {0, 'kg'};
    travel = {1, 's'};
  end
  equations
    load == {1, 'kg/s'}*time;
    travel == {1, 's'} + time/4;
    fixed == delay(load, len/{4, 'm/s'}, History = {5, 'kg'});
    slower == delay(load, travel, MaximumDelay = {3, 's'});
  end
end
```

A delay must be longer than zero. If a varying delay exceeds its maximum, the run stops, and the message has both times. A delayed signal has no rate of change: `der(delay(u, t))` is an error that shows both places. Write `delay(der(u), t)` instead.

`integ(u)` is the integral of `u` over time since the start. `integ(u, t)` covers only the last `t`, and counts everything before the start as zero. The window `t` is fixed before the run.

```scape
component average
% Mean of the last second, and the total
  variables
    u = {0, 'W'};
    mean_power = {0, 'W'};
    energy = {0, 'J'};
  end
  equations
    u == {2, 'W'};
    mean_power == integ(u, {1, 's'})/{1, 's'};
    energy == integ(u);
  end
end
```

Both work on arrays, element by element. In the results they appear as variables with names such as `delay_1` and `integ_2`, numbered in one row.
