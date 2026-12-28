<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# mechanics.data\_sheets

## `coil_spring`

Rate and stress of a coil spring from its size
Gives rate, the shear stress at load, and the length block at which its turns touch, for a round wire. diameter
is the mean one, turns are those that bend and end\_turns those that lie flat.

**Equations:** rate = shear\_modulus \* wire^4/(8 \* diameter^3 \* turns), and with c = diameter/wire the stress is (c +
0.5)/(c - 0.75) \* 8 \* diameter \* load/(pi \* wire^3). A load that gives more stress than strength is refused, and
so is a wire that cannot be wound: diameter/wire must be between 3 and 30.

```scape
[rate, stress, block] = coil_spring(wire, diameter, turns, end_turns, shear_modulus, load, strength)
```

## `damped_stop`

Damping of a stop for a mass that arrives
For mechanics.guides.damped\_stop. mass arrives with speed and is pushed by push at the same time, for example by
a cylinder or its weight; 0 N if it only rolls. force is the even force with which the stop then brakes.

**Equations:** the kinetic energy and the work of push on stroke become heat, so force = mass \* speed^2/(2 stroke) +
push. The speed falls with the root of the way that is left, and damping = force/speed^2. The spring of the stop
is neglected.

```scape
[damping, force] = damped_stop(mass, speed, stroke, push)
```

## `gas_spring`

Force, friction and gas of a gas spring from the forces of its data sheet
For mechanics.springs.gas\_spring at 20 degC. out\_push and in\_push are the forces that push the rod slowly in, at
the beginning and at the end of travel, and out\_pull is the force with which the rod comes out at the beginning.
travel and exponent are those of the spring; data sheets measure slowly, so exponent is near 1.

**Equations:** force = (out\_push + out\_pull)/2 and friction = (out\_push - out\_pull)/2. With r as the ratio of the
pressures of the gas at the end and at the beginning, gas\_len = travel/(1 - r^(-1/exponent)). Numbers that
contradict each other are refused.

```scape
[force, friction, gas_len] = gas_spring(out_push, out_pull, in_push, travel, rod, exponent)
```

## `rubber_mount`

Further stiffness and relaxation of a rubber mount from its dynamic values
For mechanics.mounts.rubber\_mount. stiffness is the static one, dynamic\_stiffness the part of the stiffness in
step with the way at frequency, and loss\_factor the part in step with the speed relative to that, which is the
tangent of the loss angle.

**Equations:** with w = 2 pi frequency, d = dynamic\_stiffness - stiffness and l = loss\_factor \* dynamic\_stiffness, w
\* relax\_time = d/l and extra = (d^2 + l^2)/d. The mount has these values at this frequency only.

```scape
[extra, relax_time] = rubber_mount(stiffness, dynamic_stiffness, loss_factor, frequency)
```

## `torsion_spring`

Rate and stress of a coil spring that is twisted by its legs
Gives spr\_rate for foundation.mechanical.rotational.spring, and the bending stress in the round wire at the
torque load, which has to wind the spring up.

**Equations:** the wire is a beam with the length pi \* diameter \* turns, so rate = modulus \* wire^4/(64 \* diameter \*
turns) for each radian. With c = diameter/wire, the stress at the inside is (4 c^2 - c - 1)/(4 c (c - 1)) \* 32 \*
load/(pi \* wire^3), where the first factor is that of A. M. Wahl. The legs count as stiff. A load that gives
more stress than strength is refused.

```scape
[rate, stress] = torsion_spring(wire, diameter, turns, modulus, load, strength)
```

## `tuned_damper`

Best frequency and damping of a tuned damper
For mechanics.mounts.tuned\_damper on a machine with machine\_mass on a spring without damping, whose natural
frequency is machine\_frequency. largest is the largest amplitude of the machine at any frequency, relative to
its way under the same force at rest.

**Equations:** with r = mass/machine\_mass, J. P. Den Hartog found frequency = machine\_frequency/(1 + r), damping =
sqrt(3 r/(8 (1 + r))) and largest = sqrt(1 + 2/r), for a force on the machine whose size does not depend on the
frequency. The two peaks are equal at these values to within a few thousandths.

```scape
[frequency, damping, largest] = tuned_damper(machine_mass, machine_frequency, mass)
```
