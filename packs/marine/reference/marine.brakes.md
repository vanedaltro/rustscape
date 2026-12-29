<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# marine.brakes

## `latch`

Brake that latches a body
Holds R at C each time the velocity crosses zero, and lets it go later. A body whose own period is shorter than that of the waves
then moves in step with them and takes much more power from them, without any power for the brake.

**Assumptions:** the brake closes and opens at once and does not slip. While it is open it does not rub.

**Equations:** no force while R is free and no velocity while it is held. It holds as soon as the velocity
changes its sign after it was above v\_least, and lets go by the rule.
What it knows: after\_time uses only a clock, but the best hold\_time depends on the period of the waves, for which
marine.tuning.hold\_time gives a first value. In an irregular sea nobody knows the next period, so this value is a
guess. at\_force uses only the force on the brake, which can be measured. by\_signal leaves the choice to another part. If
that part looks at waves that have not arrived, it needs a forecast that a real converter does not have.
Energy: stores none and loses none.
Limits: R needs a mass. With at\_force, the brake opens at once if the force is already above release\_force when it closes, and
a body stays held for as long as the sea is too weak for release\_force. So this number must be a little below the largest force of
the waves. The run warns above F\_max, where a real brake would slip.
The default values are round numbers for marine.bodies.round\_float in waves of 8 s.

| Node | Domain | Meaning |
| --- | --- | --- |
| `R` | `foundation.mechanical.translational.translational` | R |
| `C` | `foundation.mechanical.translational.translational` | C |

| Input | Unit | Meaning |
| --- | --- | --- |
| `release` |  | Lets go above 0.5 with the rule by\_signal, s |

| Output | Unit | Meaning |
| --- | --- | --- |
| `held` |  | 1 while it holds, held |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `rule` | `marine.control.release_rule.after_time` | [`marine.control.release_rule`](marine.control.md#release_rule): `after_time`, `at_force`, `by_signal` | When it lets go |
| `hold_time` | `1.8` | `s` | Time for which it holds (after\_time) |
| `release_force` | `200` | `kN` | Force at which it lets go (at\_force) |
| `v_least` | `5` | `mm/s` | Speed that the body must reach before it is held again |
| `F_max` | `2000` | `kN` | Largest force that the brake can hold |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `m/s` | Velocity of R relative to C |
| `f` | `0` | `N` | Force from R to C |

Equations from `foundation.mechanical.translational.branch`:

```scape
branches
  f : R.f -> C.f;
end

equations
  v == R.v - C.v;
end
```

Equations:

```scape
intermediates(Access = private)
    ready = if rule == marine.control.release_rule.after_time, time - since - hold_time ...
        elseif rule == marine.control.release_rule.at_force, (abs(f) / release_force - 1) * {1, 's'} else (release - 0.5) * {1, 's'} end;
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    rubbed = f * v;
end

equations
    assert(hold_time > {0, 's'}, 'hold_time must be greater than 0 s');
    assert(release_force > {0, 'N'}, 'release_force must be greater than 0 N');
    assert(v_least > {0, 'm/s'}, 'v_least must be greater than 0 m/s');
    assert(F_max > {0, 'N'}, 'F_max must be greater than 0 N');
    assert(abs(f) <= F_max, 'the force on the latch is above F_max, so a real one would slip', Action = simscape.enum.assert.action.warn);
    held == (if brake == 3, 1 else 0 end);
end

modecharts(ExternalAccess = observe)
    brake = modechart
        modes
            mode OPEN  % Free and slow, as at the start
                equations
                    f == {0, 'N'};
                end
            end
            mode FORWARD
                equations
                    f == {0, 'N'};
                end
            end
            mode BACKWARD
                equations
                    f == {0, 'N'};
                end
            end
            mode HELD
                entry
                    since = time;
                end
                equations
                    v == {0, 'm/s'};
                end
            end
        end
        transitions
            OPEN -> FORWARD : v > v_least;
            OPEN -> BACKWARD : v < -v_least;
            FORWARD -> HELD : v <= {0, 'm/s'};
            BACKWARD -> HELD : v >= {0, 'm/s'};
            HELD -> OPEN : ready >= {0, 's'};
        end
    end
end
```
