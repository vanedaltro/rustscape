<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# marine.converters

## `force_converter`

Converter that makes a generator brake with a wanted force
Joins marine.generators.linear\_generator at p and n to a line for direct voltage between P and N, and lets such a
current flow that the generator has the force F. Power passes in both directions.

**Assumptions:** averages over the pulses. The converter knows K, L and the current, as a real one does, and
holds the current with a controller that has a proportional and an integral part. The voltage at p follows at once.

**Equations:** the wanted current out of the generator is F/K, but at most i\_max. With the error d between this
and the current, the voltage of p above n is -(b L d + b^2 L/4 times the integral of d) with b = bandwidth. The
power that enters at p and n leaves at P and N except for heat = P\_fixed + V\_drop \|i\| + R\_on i^2.
The controller does not know the induced voltage, so a little current goes before the wanted one: the rod feels as if it
had 4 K^2/(L bandwidth^2) more mass, which is 1.6 t with the default values.
Energy: stores none, and gives heat away as a loss.
Limits: the voltage of P above N must be greater than 0. The run warns if the generator would need more than
this voltage. A force of the losses in the iron of the generator comes on top of F.
Take electrical.converters.full\_bridge if pulses matter. For marine.generators.rotary\_generator, F and K count for the angle:
F/{1, 'm'} is a torque and K/{1, 'm'} its constant, so give both the numbers of that generator.
The default values are round numbers for the default generator.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `P` | `foundation.electrical.electrical` | P |
| `N` | `foundation.electrical.electrical` | N |

| Input | Unit | Meaning |
| --- | --- | --- |
| `F` | `N` | Force that shall brake the generator, F |

| Output | Unit | Meaning |
| --- | --- | --- |
| `delivered` | `W` | Power that leaves at P and N, Pe |
| `heat` | `W` | Loss, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `K` | `2000` | `N/A` | Force of the generator for each ampere |
| `L` | `10` | `mH` | Inductance of the generator |
| `i_max` | `600` | `A` | Largest current |
| `bandwidth` | `1000` | `1/s` | Rate with which the current follows |
| `P_fixed` | `200` | `W` | Loss without current |
| `V_drop` | `2` | `V` | Loss in proportion to the current |
| `R_on` | `5` | `mOhm` | Loss in proportion to the square of the current |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i` | `0` | `A` | Current into p |
| `i_line` | `0` | `A` | Current out of P |
| `v` | `0` | `V` | Voltage of p above n |
| `v_line` | `1000` | `V` | Voltage of P above N |
| `held` | `0` | `V` | Voltage from the integral part |

Equations:

```scape
branches
    i : p.i -> n.i;
    i_line : N.i -> P.i;
end

intermediates(Access = private)
    wanted = nozc(min(max(F / K, -i_max), i_max));
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = heat;
end

equations
    assert(K > {0, 'N/A'} && L > {0, 'H'}, 'K and L must be greater than 0');
    assert(i_max > {0, 'A'}, 'i_max must be greater than 0 A');
    assert(bandwidth > {0, '1/s'}, 'bandwidth must be greater than 0 1/s');
    assert(P_fixed >= {0, 'W'} && V_drop >= {0, 'V'} && R_on >= {0, 'Ohm'}, 'P_fixed, V_drop and R_on must be 0 or more');
    assert(v_line > {0, 'V'}, 'the line at P has no voltage: connect a source or a charged store there');
    assert(abs(v) <= v_line, 'the generator needs more voltage than the line has', Action = simscape.enum.assert.action.warn);
    v == p.v - n.v;
    v_line == P.v - N.v;
    v == -(bandwidth * L * (wanted - i) + held);
    der(held) == bandwidth^2 * L / 4 * (wanted - i);
    heat == P_fixed + V_drop * nozc(abs(i)) + R_on * i^2;
    delivered == v * i - heat;
    % With no voltage at all the run must still find a start, so that the check above can say what is wrong.
    max(v_line, {1, 'mV'}) * i_line == delivered;
end
```
