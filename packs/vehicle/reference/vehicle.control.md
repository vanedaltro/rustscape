<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# vehicle.control

## `brake_blending`

Braking with the machine and with the brakes
Divides the force that the driver asks for. The machine drives, and it brakes
as far as it can; the friction brakes do the rest.

**Assumptions:** the gears between the machine and the wheels have no losses here, so the wheels
are braked a little more than asked.

**Equations:** the torque of the machine is force \* radius/ratio, between -limit and most. For
braking, limit = share \* min(most, P\_charge/w) and is reached only above w\_full; from there
it falls in a straight line to zero at w\_none, because a machine brakes badly at rest. The pressure is the
rest of the torque at the wheels divided by brake\_gain. Both signals follow with the
time constant t\_c.

| Input | Unit | Meaning |
| --- | --- | --- |
| `force` | `N` | F |
| `w` | `rad/s` | w |
| `most` | `N*m` | max |

| Output | Unit | Meaning |
| --- | --- | --- |
| `torque` | `N*m` | t |
| `p` | `Pa` | p |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `radius` | `0.31` | `m` | Radius of the wheels |
| `ratio` | `9` |  | Turns of the machine for one turn of the wheels |
| `brake_gain` | `5.76e-4` | `N*m/Pa` | Torque of all brakes together for each pascal |
| `share` | `1` |  | How much of its largest torque the machine may use for braking; 0 brakes with friction only |
| `P_charge` | `50` | `kW` | Largest power of the machine as a generator |
| `w_none` | `25` | `rad/s` | Speed of the machine below which it does not brake |
| `w_full` | `75` | `rad/s` | Speed of the machine above which it brakes fully |
| `t_c` | `50` | `ms` | Time constant of both signals |

Equations:

```scape
intermediates(Access = private)
    asked = force * radius;
    fade = max(0, min(1, (w - w_none) / (w_full - w_none)));
    limit = share * fade * min(most, P_charge / max(w, w_none));
    electric = max(-limit, min(most, asked / ratio));
end

equations
    assert(radius > {0, 'm'}, 'radius must be greater than 0 m');
    assert(ratio > 0, 'ratio must be greater than 0');
    assert(brake_gain > {0, 'N*m/Pa'}, 'brake_gain must be greater than 0 N*m/Pa');
    assert(share >= 0 && share <= 1, 'share must be between 0 and 1');
    assert(P_charge >= {0, 'W'}, 'P_charge must be 0 W or greater');
    assert(w_none > {0, 'rad/s'} && w_full > w_none, 'w_none must be greater than 0 rad/s and less than w_full');
    assert(t_c > {0, 's'}, 't_c must be greater than 0 s');
    t_c * der(t_machine) == electric - t_machine;
    t_c * der(t_brakes) == max(ratio * electric - asked, {0, 'N*m'}) - t_brakes;
    torque == t_machine;
    p == t_brakes / brake_gain;
end
```

## `current_controller`

Control of the currents in the frame of the rotor
Two controllers with a proportional and an integral part, one for each axis, that find
the voltages for an inverter. What the rotation induces is added beforehand, so
both axes work independently of each other.

**Assumptions:** the control works continuously, without a delay for computing. The
parameters are those of the machine.

**Equations:** v\_d = L\_d/t\_c (i\_ref\_d - i\_d) + x\_d - w\_e L\_q i\_q,
v\_q = L\_q/t\_c (i\_ref\_q - i\_q) + x\_q + w\_e (L\_d i\_d + sqrt(3/2) psi\_m), and the integral parts obey
dx/dt = R\_s/t\_c (i\_ref - i). The currents then follow like a first-order lag with the time constant t\_c.
The length of the voltage is limited to that of sine waves with a peak of v\_dc/2. While
it is, the integral parts follow what is left of it instead of growing. u is the voltage
divided by v\_dc/2.

| Input | Unit | Meaning |
| --- | --- | --- |
| `i_ref` | `1 by 2 array A` | ref |
| `i` | `1 by 2 array A` | i |
| `w` | `rad/s` | w |
| `v_dc` | `V` | v |

| Output | Unit | Meaning |
| --- | --- | --- |
| `u` | `1 by 2 array` | u |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `t_c` | `2` | `ms` | Time constant of the currents |
| `pole_pairs` | `4` |  | Number of pairs of poles |
| `R_s` | `10` | `mOhm` | Resistance of a phase |
| `L_d` | `0.15` | `mH` | Inductance along the magnets |
| `L_q` | `0.35` | `mH` | Inductance across the magnets |
| `psi_m` | `0.075` | `Wb` | Peak flux of the magnets through a phase |

Equations:

```scape
intermediates(Access = private)
    w_e = pole_pairs * w;
    gain = [L_d, L_q] / t_c;
    most = sqrt(3 / 2) * v_dc / 2;
    cut = most / max(most, sqrt(v(1)^2 + v(2)^2 + {1, 'mV'}^2));
end

equations
    assert(t_c > {0, 's'}, 't_c must be greater than 0 s');
    assert(R_s > {0, 'Ohm'}, 'R_s must be greater than 0 Ohm');
    assert(L_d > {0, 'H'} && L_q > {0, 'H'}, 'L_d and L_q must be greater than 0 H');
    v(1) == gain(1) * (i_ref(1) - i(1)) + x(1) - w_e * L_q * i(2);
    v(2) == gain(2) * (i_ref(2) - i(2)) + x(2) + w_e * (L_d * i(1) + sqrt(3 / 2) * psi_m);
    der(x) == R_s / t_c * (i_ref - i + (cut - 1) * v ./ gain);
    u == cut * v / (v_dc / 2);
end
```

## `current_reference`

Currents of a machine for a torque
Chooses the currents along the axes of the rotor for a machine with permanent magnets:
the smallest ones that give the torque, or, if the speed is too high for the direct voltage,
those that weaken the field just enough.

**Assumptions:** the parameters are those of the machine, and its currents follow at
once. The voltage across the resistance is part of headroom.

**Equations:** pole\_pairs (psi + (L\_d - L\_q) i\_d) i\_q = t with psi = sqrt(3/2) psi\_m, where t is torque, limited to
most = min(t\_most, P\_most/\|w\|). The least current for a torque has
i\_d = -2 L i\_q^2/(psi + sqrt(psi^2 + 4 L^2 i\_q^2)) with L = L\_q - L\_d. The voltage allows a flux of
headroom sqrt(3/2) v\_dc/2 / \|w\_e\|, which gives a second
i\_d = (sqrt(flux^2 - (L\_q i\_q)^2) - psi)/L\_d. The lower of both is taken.
Limits: needs L\_d \<= L\_q. If t\_most and P\_most are more than the machine can do with the direct
voltage, the currents become larger than they should; i\_most gives a warning.

| Input | Unit | Meaning |
| --- | --- | --- |
| `torque` | `N*m` | t |
| `w` | `rad/s` | w |
| `v_dc` | `V` | v |

| Output | Unit | Meaning |
| --- | --- | --- |
| `i` | `1 by 2 array A` | Currents along d and along q, i |
| `most` | `N*m` | Largest torque at this speed, max |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `pole_pairs` | `4` |  | Number of pairs of poles |
| `L_d` | `0.15` | `mH` | Inductance along the magnets |
| `L_q` | `0.35` | `mH` | Inductance across the magnets |
| `psi_m` | `0.075` | `Wb` | Peak flux of the magnets through a phase |
| `t_most` | `220` | `N*m` | Largest torque |
| `P_most` | `80` | `kW` | Largest power at the shaft |
| `i_most` | `520` | `A` | Largest length of the currents, sqrt(3/2) times the peak of a phase |
| `headroom` | `0.92` |  | Share of the largest voltage that is used before the field is weakened |

Equations:

```scape
intermediates(Access = private)
    w_e = pole_pairs * sqrt(w^2 + {1, 'rad/s'}^2);
    flux = headroom * sqrt(3 / 2) * v_dc / 2 / w_e;
    smallest = -2 * L * i_q^2 / (psi + sqrt(psi^2 + 4 * L^2 * i_q^2));
    weakened = (sqrt(max(flux^2 - (L_q * i_q)^2, (0.01 * flux)^2)) - psi) / L_d;
    i_d = min(smallest, weakened);
end

equations
    assert(pole_pairs >= 1, 'pole_pairs must be 1 or more');
    assert(L_d > {0, 'H'} && L_q >= L_d, 'L_d must be greater than 0 H and not greater than L_q');
    assert(psi_m > {0, 'Wb'}, 'psi_m must be greater than 0 Wb');
    assert(t_most > {0, 'N*m'} && P_most > {0, 'W'}, 't_most and P_most must be greater than 0');
    assert(headroom > 0 && headroom <= 1, 'headroom must be greater than 0 and at most 1');
    assert(i(1)^2 + i(2)^2 <= i_most^2, 'the machine needs more current than i_most', Action = simscape.enum.assert.action.warn);
    most == min(t_most, P_most / sqrt(w^2 + {1, 'rad/s'}^2));
    pole_pairs * (psi - L * i_d) * i_q == max(-most, min(most, torque));
    i(1) == i_d;
    i(2) == i_q;
end
```

## `driver`

Driver
Follows a speed with one signal for both pedals: a force that is positive for
driving and negative for braking. Once the car has to stand and hardly moves, the
driver holds it with the brakes.

**Assumptions:** the driver sees only the present speeds and does not look ahead.

**Equations:** force = gain (wanted - v) + x with dx/dt = gain (wanted - v)/t\_i, between
-most\_braking and most\_driving. While a limit holds, x stops growing. If wanted is
below slow/10 and v below slow, force = -(hold + more) instead and x fades out. On a steep
hill, hold is not enough: while the car moves faster than slow/10, more grows by
gain (\|v\| - slow/10)/(t\_i/10) until force reaches -most\_braking. It fades out when the car
has to drive again.
Limits: made for driving forward.

| Input | Unit | Meaning |
| --- | --- | --- |
| `wanted` | `m/s` | ref |
| `v` | `m/s` | v |

| Output | Unit | Meaning |
| --- | --- | --- |
| `force` | `N` | F |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `gain` | `4000` | `N*s/m` | Force for each metre per second of difference |
| `t_i` | `2` | `s` | Time constant of the integral part |
| `most_driving` | `8000` | `N` | Largest driving force that is asked for |
| `most_braking` | `12000` | `N` | Largest braking force that is asked for |
| `hold` | `3000` | `N` | Braking force while the car stands, if that is enough |
| `slow` | `0.5` | `m/s` | Speed below which the car is stopped for good |

Equations:

```scape
intermediates(Access = private)
    asked = gain * (wanted - v) + x;
end

equations
    assert(gain > {0, 'N*s/m'}, 'gain must be greater than 0 N*s/m');
    assert(t_i > {0, 's'}, 't_i must be greater than 0 s');
    assert(most_driving > {0, 'N'} && most_braking > {0, 'N'}, 'most_driving and most_braking must be greater than 0 N');
    assert(hold >= {0, 'N'}, 'hold must be 0 N or greater');
    assert(slow > {0, 'm/s'}, 'slow must be greater than 0 m/s');
    if wanted < slow / 10 && v < slow
        force == -(hold + more);
        der(x) == -x / (t_i / 10);
    else
        force == max(-most_braking, min(most_driving, asked));
        der(x) == (gain * (wanted - v) + force - asked) / t_i;
    end
    if wanted >= slow / 10
        der(more) == -more / (t_i / 10);
    elseif v < slow && hold + more < most_braking
        der(more) == gain * max(abs(v) - slow / 10, {0, 'm/s'}) / (t_i / 10);
    else
        der(more) == {0, 'N/s'};
    end
end
```
