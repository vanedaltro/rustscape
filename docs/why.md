# Why a run did what it did

A table of results says what happened. `rustscape why` says what is behind it: it makes the run again and answers one question about it.

| Question | Answer |
|---|---|
| `--of NAME --at TIME` | The equation that gives a variable its value at a moment, with the value, the component and the place of each term |
| `--of NAME --from TIME --to TIME` | How much of a change comes from states that were changing already, from inputs, from the time and from events |
| `--from TIME --to TIME` | What made a stretch of the run slow |

To follow a cause, ask about a variable of the answer. The three models below each have a mistake that is found this way. The [command line](command-line.md#why-a-run-did-what-it-did) lists all options, and [in a program](bindings.md#why-a-run-did-what-it-did) the same questions have the same answers. In the [model editor](model-editor.md#why-a-curve-does-that), choose a moment or a stretch in the curves; the answer marks its parts in the diagram, and a click follows a cause.

## A wrong sign

A heater with 1000 W keeps a room warm while it is 5 °C outside. The room should settle at 25 °C.

```scape
component room
  parameters
    C = {300, 'kJ/K'};         % Air and furniture
    G = {50, 'W/K'};           % Walls and window
    outside = {278.15, 'K'};
  end
  variables
    T = {value = {293.15, 'K'}, priority = priority.high};
    heating = {1000, 'W'};
    loss = {0, 'W'};
  end
  equations
    heating == {1000, 'W'};
    loss == G*(outside - T);
    C*der(T) == heating - loss;
  end
end
```

After two hours it is hotter than 100 °C. Why?

```console
$ rustscape why room.scape --of T --at "2 hr"
`T` is 374.354 K at 7200 s: a state, whose value comes from its past
  `der(T)` is 0.0193674 s^-1*K at 7200 s
    from the equation `C * der(T) = heating - loss` of `room` (room.scape:15:5)
     0.016034 s^-1*K  `-loss / C` in `room`
    0.00333333 s^-1*K  `heating / C` in `room`
```

A temperature is a state: it has its value from its past, and the equation says how fast it changes. The loss adds to the heating instead of taking from it. The next question is about the loss:

```console
$ rustscape why room.scape --of loss --at "2 hr"
`loss` is -4810.21 W at 7200 s
  from the equation `loss = G * (outside - T)` of `room` (room.scape:14:5)
        -4810.21 W  `G * (outside - T)` in `room`
```

Its value is negative although the room is warmer than the air outside: `outside - T` has the wrong sign. With `G*(T - outside)` the room settles at 25 °C.

## A wrong unit

A light-emitting diode has a series resistor, and a voltage divider next to it makes 2 V for something else. The supply should give about 25 mA, but it gives 1 A.

```scape
component lamp
  components
    supply = foundation.electrical.sources.dc_voltage(v0 = {12, 'V'});
    series = foundation.electrical.elements.resistor(R = {470, 'Ohm'});
    led = foundation.electrical.elements.diode;
    upper = foundation.electrical.elements.resistor(R = {10, 'Ohm'});
    lower = foundation.electrical.elements.resistor(R = {2, 'Ohm'});
    ground = foundation.electrical.elements.reference;
  end
  connections
    connect(supply.p, series.p, upper.p);
    connect(series.n, led.p);
    connect(upper.n, lower.p);
    connect(led.n, lower.n, supply.n, ground.V);
  end
end
```

```console
$ rustscape why lamp.scape --of supply.i --at "1 s"
`supply.i` is -1.02424 A at 1 s
  from the equation `supply.i + series.i + upper.i = 0` of `supply.p` (conservation of i at supply.p, series.p, upper.p)
              -1 A  `-upper.i` in `upper`
      -0.0242398 A  `-series.i` in `series`
```

The equation is that of the connection, where all currents add up to zero. Not the lamp takes the current, but the divider:

```console
$ rustscape why lamp.scape --of upper.i --at "1 s"
`upper.i` is 1 A at 1 s
  it is determined together with others; none comes first: `upper.i`, `upper.v`, `lower.v`, `lower.i`, `upper.n.v`
               1 A  enters the group at `upper`
  from the equation `-upper.i + lower.i = 0` of `upper.n` (conservation of i at upper.n, lower.p)
               1 A  `lower.i` in `lower`
```

12 V at 10 Ω and 2 Ω in series make 1 A. The resistors should have 10 kΩ and 2 kΩ; the `k` is missing in the unit. The answer names a group: the current and the voltages of the two resistors follow from equations that only have a solution together, so none of them is the cause of another.

## A controller that saturates

A controller keeps a motor at 100 rad/s. Its load grows to four times the torque after half a second, and the motor stops and turns backwards. More gain does not help.

```scape
component drive
  parameters
    J = {0.01, 'kg*m^2'};
    k = {0.5, 'N*m/A'};
    wanted = {100, 'rad/s'};
    gain = {2, 'A*s/rad'};
    limit = {10, 'A'};
  end
  variables
    w = {value = {98, 'rad/s'}, priority = priority.high};
    demand = {0, 'A'};
    i = {0, 'A'};
    load = {2, 'N*m'};
  end
  equations
    demand == gain*(wanted - w);
    i == (if demand > limit, limit elseif demand < -limit, -limit else demand end);
    load == (if time > {0.5, 's'}, {8, 'N*m'} else {2, 'N*m'} end);
    J*der(w) == k*i - load;
  end
end
```

First, what the change comes from:

```console
$ rustscape why drive.scape --of w --from "0.4 s" --to "1 s"
`w` changes by -150.921 rad/s from 0.4 s to 1 s, from 98 rad/s to -52.9205 rad/s
     -150.92 rad/s  the condition `time > 0.5` at 0.5 s in `drive` (drive.scape:18:5)
  -2.90889e-8 rad/s  one of the conditions `demand < -limit`, `demand > limit` at 0.506932 s in `drive` (drive.scape:17:5)
  -0.000530295 rad/s  not explained
```

The step of the load is behind all of it, as expected. But the controller should have worked against it. How does the speed change at the end?

```console
$ rustscape why drive.scape --of w --at "1 s"
`w` is -52.9205 rad/s at 1 s: a state, whose value comes from its past
  `der(w)` is -300 s^-2 at 1 s
    from the equation `J * der(w) = k * i - load` of `drive` (drive.scape:19:5)
           -800 s^-2  `-load / J` in `drive`
            500 s^-2  `k * i / J` in `drive`
```

The motor gives 5 N·m against 8 N·m. Its current is the next question:

```console
$ rustscape why drive.scape --of i --at "1 s"
`i` is 10 A at 1 s
  from the equation `i = if(demand > limit, limit, if(demand < -limit, -limit, demand))` of `drive` (drive.scape:17:5)
  where `demand > limit`
              10 A  `limit` in `drive`
```

The current is at its `limit`, whatever `demand` says, so `gain` does not matter any more. The motor needs 16 A for this load.

## A slow stretch

The valve of this tank opens above 2 bar and closes just below it:

```scape
component tank
  parameters
    limit = {2, 'bar'};
  end
  variables
    p = {value = {1.5, 'bar'}, priority = priority.high};
  end
  variables (Event = true)
    open = 0;
  end
  events
    when edge(p > limit)
      open = 1;
    elsewhen edge(p < limit - {1, 'mbar'})
      open = 0;
    end
  end
  equations
    {1, 's'}*der(p) == {1, 'bar'} - open*{2, 'bar'};
  end
end
```

```console
$ rustscape why tank.scape --from "0.6 s" --to "2 s"
from 0.6 s to 2 s: 14000 steps of 0.0001 s on average; before, 0.000588235 s
  700 x the event on `p < limit - 100` in `tank` (tank.scape:14:19)
  699 x the event on `p > limit` in `tank` (tank.scape:12:15)
     steps  rejected  iterations    events  component
     13999         0        2038      1399  `tank`
         1         0       14760         0  limits, and events from outside
```

The answer counts only this stretch, so parts that are slow at other times do not appear. [A profile](debugging.md#where-the-time-goes) has the work of a whole run.

## What "why" means here

The word has more than one meaning, and the answers use exactly two:

- **At a moment**, it is the equation that determines the variable. The answer is exact: the terms add up to the value as well as the run solves its equations. Where several variables are determined together, the answer names the group. For its members nothing comes first, and the answer does not claim an order. The shares below the group say what enters it at each component; they come from the linear model of the group at this moment and add up to the value.
- **Over a span**, it is a sum of contributions. The run is replaced by its linear model at each step of the solver, and each change of an input, of the time in an equation and at an event is followed through all steps to the end of the span. States that were changing when the span began count as causes too, since what made them change lies before it. The contributions and the remainder add up to the change. If the remainder is more than a tenth of it, the answer begins with that.

Neither says what would happen without a cause. Take `der(x) = a*b`, where `a` grows from 1 to 3 and `b` from 2 to 4 within 2 s, both evenly. `x` grows by 12.67:

| | Contribution | Difference to a run in which it stays as it was |
|---|---|---|
| `a` | 5.33 | 6.67 |
| `b` | 3.33 | 4.67 |
| `x`, which was changing already | 4 | |

The contributions add up. The differences do not, because what `a` and `b` do together counts in both. To learn about another run, make that run: with `--set`, or in a [sweep](bindings.md#analyses).

Some more rules:

- What happens at an event counts for the condition that came first, with its place in the text. Conditions on which the variable does not depend at this moment are left out, and those that matter and change at the same time are named together. If an input causes the event, the change counts for the input. If a rate has the same direction before and after an event, the smaller of the two still belongs to its older causes.
- An equation that chooses between forms is shown in the form that holds, with its conditions.
- If the solver has combined several equations, the answer shows the original ones.
- The value at a moment is the one after everything that happens there. The solver finds an event within a small tolerance of its time, so exactly at this time the old form can still hold.
- Parts and changes of a temperature in °C or °F are in kelvins, since degrees with an offset do not add up.
- If the terms of a value leave more than a thousandth of the largest one, the answer says how much.

## What it costs

A run keeps nothing for later questions, and does not become slower. A question makes the run again up to the moment or the end of the span, with everything that the program did to it: values of inputs, parameters, functions and starts, at the same steps. Then results are the same to the last bit, and the answer belongs to exactly this run, not to one with today's inputs.

A question about a change keeps every step of its span. If that would need more than 1 GiB, or 256 MB in a browser, the answer is the error `too-large`; ask about a shorter span then.

Repeating a run needs functions of the program that give the same result for the same arguments. If they do not, or if a program did more than 250,000 things to a run, the answer is the error `cannot-repeat`. The same happens if the program has replaced a function that the run used before the moment in question: a run lets go of such a function at once, so ask before you replace it, or keep a snapshot. After `restore`, the repeated run can differ by rounding. Models with a digital part, runs in pieces and netlists have no such answers yet.
