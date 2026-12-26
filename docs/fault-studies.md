# What happens when a part fails

The parts of the [library](library/README.md) and of the [packages](packages.md) state their usual [faults](faults.md): resistors that open or drift, windings with shorted turns, valves that stick, leak or clog, worn pumps and bearings, magnets that got weaker, sensors without a signal. The reference page of each part lists them, and `rustscape faults MODEL --list` lists those of a model.

This page uses them for two questions about machines from the packages. The commands run in the folder of the repository, and the tests compare what they print.

## A motor that loses a phase

A bridge drives the brushless motor of a fan in six steps, and three Hall sensors tell it which two windings are next. What if one of its three wires breaks?

```console
$ rustscape faults packs/electronics/examples/drive_loses_a_phase.scape --stop "4 s" --show speed --fault "motor.lost_phase(from = 1 s)" --fault "bridge.leg_1.dead(from = 1 s)" --fault "motor.lost_sensor(from = 1 s)" --fault "motor.weakened(from = 1 s)" --fault "motor.lost_phase(phase = 2)"
fault                          began  ended  speed [rad/s]
(none)                             -      -        195.645
motor.lost_phase(from = 1 s)     1 s      -        119.376
bridge.leg_1.dead(from = 1 s)    1 s      -        119.377
motor.lost_sensor(from = 1 s)    1 s      -        177.925
motor.weakened(from = 1 s)       1 s      -        207.002
motor.lost_phase(phase = 2)      0 s      -     0.00490045
```

- **The motor runs on, but slower.** With a lost phase, only two of the six steps still give a torque, and the mass of the fan carries it through the others. A third of the torque of the bridge equals that of the fan at `(2 K 12 V/R)/3 = (4 K²/(3 R) + D) w`, with `R` = 0.8 Ohm of two windings and two switches: 121 rad/s instead of 197 rad/s. The table is a little below because the currents need time to build up in each step.
- **A dead leg of the bridge does the same.** From the speed alone, nobody can tell the two apart.
- **A Hall sensor without a signal costs less speed.** In some positions the bridge then chooses wrong windings or none.
- **It may not start again.** In the last line the phase is missing from the start, and the motor stands where the bridge wants to use just this winding. It would need a push.
- **Weaker magnets make it faster.** The voltage of the motor balances the supply only at a higher speed. The price is more current for the same torque.

Which position the motor has at rest decides whether it starts. Without phase 1 it does:

```console
$ rustscape faults packs/electronics/examples/drive_loses_a_phase.scape --stop "4 s" --show speed --fault "motor.lost_phase(phase = 1)" --fault "motor.lost_phase(phase = 2)" --fault "motor.lost_phase(phase = 3)"
fault                        began  ended  speed [rad/s]
(none)                           -      -        195.645
motor.lost_phase(phase = 1)    0 s      -        119.196
motor.lost_phase(phase = 2)    0 s      -     0.00490045
motor.lost_phase(phase = 3)    0 s      -     0.00543479
```

The fault leaves 100 kOhm of the lost wire, so a tiny current and a slow creep remain. There is no arc where the wire breaks.

## A power unit whose cooling fails

A pump drives oil through a throttle, and all of its power ends as heat in the oil. The tank gives it off through its walls with 20 W/K, helped by a fan. After ten hours the oil is 43 K warmer than the room. Then something fails, and ten hours later the oil has its new temperature:

```console
$ rustscape faults packs/fluid_power/examples/cooling_fails.scape --stop "20 hr" --show oil --show power --show unit.throttle.dp --fault "unit.tank.fan_stopped(from = 10 hr, share = 0.6)" --fault "unit.pump.worn(from = 10 hr, leaks = 5)" --fault "unit.throttle.clogged(from = 10 hr, left = 0.7)" --fault "unit.tank.fan_stopped(from = 10 hr, share = 0.6) + unit.pump.worn(from = 10 hr, leaks = 5)"
fault                                                                                         began  ended  oil [K]  power [W]  unit.throttle.dp [Pa]
(none)                                                                                            -      -  335.648    849.951              3.84642e6
unit.tank.fan_stopped(from = 10 hr, share = 0.6)                                            36000 s      -  358.431    783.499              3.62087e6
unit.pump.worn(from = 10 hr, leaks = 5)                                                     36000 s      -  330.825    753.501              3.35755e6
unit.throttle.clogged(from = 10 hr, left = 0.7)                                             36000 s      -  363.723    1411.46              6.60723e6
unit.tank.fan_stopped(from = 10 hr, share = 0.6) + unit.pump.worn(from = 10 hr, leaks = 5)  36000 s      -  347.622    653.676              2.97426e6
```

- In each line the oil is `power/K` warmer than the room, with 12 W/K instead of 20 W/K for the fan that stopped.
- **Hot oil helps a little against heat.** It is thinner, so more of it leaks back through the pump. The pressure falls, and with it the power.
- **A clogged throttle warms the oil more than the lost fan** does here, because the pump pushes nearly the same flow through a smaller opening. The relief valve opens only at 120 bar.
- **A worn pump leaves the oil cooler.** The machine that it drives is the one that notices, by a lower pressure.

By default, the walls keep only 30 % of their conductance without the fan. That is too little:

```console
$ rustscape faults packs/fluid_power/examples/cooling_fails.scape --stop "20 hr" --show oil --fault "unit.tank.fan_stopped(from = 10 hr)"
fault                                  began  ended  oil [K]
(none)                                     -      -  335.648
unit.tank.fan_stopped(from = 10 hr)  36000 s      -   failed

unit.tank.fan_stopped(from = 10 hr) failed: [assertion] at 45078.58022112484 s: assertion violated at 45078.580221124896 s: the temperature is above the range of the liquid
1 of 2 runs failed
```

A run that fails does not stop the study. The message says when: two and a half hours after the fan, the oil is hotter than the 110 °C to which its data reach. This is the time that somebody has to notice.

## What the faults leave out

Each description says what its fault neglects. Some of this matters for the choice of a fault:

- A wire that opens has no arc. The energy of a coil whose current it interrupts becomes heat in the interruption at once.
- The current that shorted turns drive among themselves is missing. It would warm the winding and brake the machine.
- Broken bars in the rotor of an induction machine are spread over all bars, so the torque falls but does not pulsate.
- Bearings that seize brake with a constant torque; nothing bends or breaks.
- Sensors of the library can lose their signal, stick, or show a wrong scale and zero. A noisy signal needs `electronics.sensors.readout` from the packages behind the sensor, whose fault `noisy` adds noise.
- Defaults such as 1 MOhm for an open wire or 1 mOhm for a short circuit suit usual circuits. Between much larger or smaller resistances, choose other values.
