<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electronics.data\_sheets

## `brushed_motor`

Brushed motor from four numbers of its data sheet
Finds resistance, constant and friction of a direct-current motor with magnets, for
electrical.machines.dc\_permanent\_magnet, from the speed w\_free and the current I\_free
without load and the torque t\_stall at rest, all at the voltage V. Without a value for
I\_free, 0 A gives a motor without friction.

**Equations:** K = V/(w\_free + V I\_free/t\_stall), R\_a = K V/t\_stall and
D = K I\_free/w\_free, which are the solution of V = R\_a I\_free + K w\_free,
K I\_free = D w\_free and t\_stall = K V/R\_a.

```scape
[R_a, K, D] = brushed_motor(V, w_free, I_free, t_stall)
```

## `brushless_motor`

Brushless motor from the numbers of its data sheet
Finds the values of one winding for electronics.motors.brushless. K\_v is the speed for each
volt without load, K\_t the torque for each ampere, and R\_line and L\_line are measured
between two terminals.

**Equations:** R\_s = R\_line/2, L\_s = L\_line/2 and K = 1/(2 K\_v), because two windings in series
carry the current. Energy demands K\_t = 1/K\_v; data sheets round, so a difference of up to
10 % is accepted, and K\_v counts.

```scape
[R_s, L_s, K] = brushless_motor(K_v, K_t, R_line, L_line)
```

## `diode_curve`

Diode or light-emitting diode from two points of its curve
Finds the saturation current and the series resistance for the forward voltages V\_1 at I\_1 and
V\_2 at I\_2, with the emission coefficient n\_e at the temperature T.

**Equations:** with v\_t = n\_e k T/q, R\_s = (V\_2 - V\_1 - v\_t log(I\_2/I\_1))/(I\_2 - I\_1) and
I\_s = I\_1/exp((V\_1 - R\_s I\_1)/v\_t).

```scape
[I_s, R_s] = diode_curve(V_1, I_1, V_2, I_2, n_e, T)
```

## `fuse_current`

Smallest current that melts a fuse
Finds I\_min of electronics.protection.fuse from the melting integral I2t and one point of
the melting curve: the current I\_test melts the fuse after the time t\_test.

**Equations:** t\_test = -tau log(1 - (I\_min/I\_test)^2) with tau = I2t/I\_min^2. With
u = (I\_min/I\_test)^2 and a = t\_test I\_test^2/I2t this is u = 1 - exp(-a u), solved by the
method of Newton. At best the point lies at a = 1, where nothing cools the fuse.

```scape
I_min = fuse_current(I2t, I_test, t_test)
```

## `gear_motor`

Motor with a gear from the numbers of its data sheet
Finds resistance, constant and friction of the motor and the efficiency of the gear. The
speed w\_free and the torque t\_stall are those of the output shaft, and ratio is the number of
turns of the motor for one turn of the output. A motor without a gear has the ratio 1.

**Equations:** R\_a = V/I\_stall, K = (V - R\_a I\_free)/(ratio w\_free),
D = K I\_free/(ratio w\_free) and efficiency = t\_stall/(ratio K I\_stall).
The numbers contradict each other if more than all of the torque of the motor would have to
arrive at the output.

```scape
[R_a, K, D, efficiency] = gear_motor(V, w_free, I_free, t_stall, I_stall, ratio)
```

## `relay_coil`

Coil of a relay from the numbers of its data sheet
Finds the currents at which the armature moves, and how long it is on its way, for
electronics.protection.relay. V\_pull and V\_drop are the voltages at which the relay operates
and releases, and t\_operate and t\_release the times that this takes at V\_rated, without a
diode at the coil.

**Equations:** I\_pull = V\_pull/R, I\_drop = V\_drop/R,
t\_close = t\_operate - L/R log(1/(1 - V\_pull/V\_rated)) and t\_open = t\_release. The logarithm is
the time in which the current rises to I\_pull.

```scape
[I_pull, I_drop, t_close, t_open] = relay_coil(V_rated, R, L, V_pull, V_drop, t_operate, t_release)
```

## `stepper_motor`

Stepper motor from the numbers of its data sheet
Finds the number of teeth of the rotor and the constant of the torque for
electronics.motors.stepper. The holding torque t\_hold holds for the current I\_rated in both
windings at once, as usual, and V\_rated is the voltage that gives I\_rated in one of them.

**Equations:** teeth = 90 deg/step\_angle and K = t\_hold/(sqrt(2) I\_rated). The voltage must be
R I\_rated within 10 %.

```scape
[teeth, K] = stepper_motor(step_angle, t_hold, I_rated, V_rated, R)
```

## `thermistor_constant`

Constant B of a thermistor from two points
The resistance is R\_1 at the temperature T\_1 and R\_2 at T\_2.

**Equations:** B = log(R\_1/R\_2)/(1/T\_1 - 1/T\_2), with temperatures in kelvin.

```scape
B = thermistor_constant(T_1, R_1, T_2, R_2)
```

## `varistor_exponent`

Exponent of a varistor from two points of its curve
V\_1 is usually the voltage at 1 mA, and V\_2 the clamping voltage at the current I\_2.

**Equations:** alpha = log(I\_2/I\_1)/log(V\_2/V\_1), from I = I\_1 (V/V\_1)^alpha.

```scape
alpha = varistor_exponent(V_1, I_1, V_2, I_2)
```
