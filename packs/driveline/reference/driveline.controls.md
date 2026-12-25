<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# driveline.controls

## `clutch_timing`

Timing of a clutch
Closes a clutch or a brake at one time and opens it at another, for shifts that
follow a plan.

**Equations:** y rises in a straight line from 0 to 1 within the time rise after
close, and falls back to 0 within the time fall after open.

**Assumptions:** it closes before it opens. A clutch that is closed from the beginning has
a time close before zero.

| Output | Unit | Meaning |
| --- | --- | --- |
| `y` |  | How far the clutch is closed, from 0 to 1, y |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `close` | `0` | `s` | Time at which it begins to close |
| `open` | `1e9` | `s` | Time at which it begins to open |
| `rise` | `0.1` | `s` | Time that closing takes |
| `fall` | `0.1` | `s` | Time that opening takes |

Equations:

```scape
equations
    assert(rise > {0, 's'} && fall > {0, 's'}, 'rise and fall must be greater than 0 s');
    assert(open >= close + rise, 'open must be close + rise or later');
    if time < close
        y == 0;
    elseif time < close + rise
        y == (time - close) / rise;
    elseif time < open
        y == 1;
    elseif time < open + fall
        y == 1 - (time - open) / fall;
    else
        y == 0;
    end
end
```
