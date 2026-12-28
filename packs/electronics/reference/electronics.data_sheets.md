<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electronics.data\_sheets

## `bipolar_transistor`

Bipolar transistor from the numbers of its data sheet
Finds I\_s, beta\_F and R\_c of electronics.semiconductors.bipolar\_transistor. V\_be is the voltage of the base and h\_FE the gain at the current I\_c
and the voltage V\_ce of the collector. V\_sat is the voltage of the collector in saturation with the currents I\_csat of the collector and I\_bsat of
the base. Take the Early voltage V\_A as I\_c divided by the output conductance h\_oe if that is given, and otherwise 100 V. beta\_R is rarely given; 4 is typical. T is the temperature.

**Equations:** with v\_t = k T/q, I\_s = I\_c/((1 + V\_ce/V\_A)(exp(V\_be/v\_t) - 1)) and beta\_F = h\_FE/(1 + V\_ce/V\_A). In saturation,
the currents through both junctions follow from I\_csat and I\_bsat, i\_F = (I\_csat + (beta\_R + 1) I\_bsat)/(1 + (beta\_R + 1)/beta\_F) and i\_R = beta\_R (I\_bsat - i\_F/beta\_F), and
R\_c = (V\_sat - v\_t log(i\_F/i\_R))/I\_csat. The resistance R\_b of the base is left out, so give the transistor a small one.

```scape
[I_s, beta_F, R_c] = bipolar_transistor(V_be, I_c, h_FE, V_ce, V_A, V_sat, I_csat, I_bsat, beta_R, T)
```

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

## `converter_control`

Control for a converter from its coil, its capacitor and its frequency
Finds the values of electronics.converters.voltage\_control. V is the voltage by which the switch changes that of the coil: the input for step\_down, the output for step\_up, and their sum for step\_up\_down; for flyback, with L of the
winding at p, it is v\_in + v\_o/ratio. C is the capacitor at the output.

**Equations:** the current of the coil follows up to f\_i = f/15, so K\_i = 2 pi f\_i L/V and T\_i = 3/(2 pi f\_i). The voltage follows up to f\_v = f\_i/6, so K\_v = 2 pi f\_v C and T\_v = 3/(2 pi f\_v).
Limits: step\_up, step\_up\_down and flyback answer to a longer pulse with less output at first, near the frequency R (1 - duty)^2/(2 pi L) and below. If f\_v is not clearly below that, divide K\_v by the same factor as T\_v grows.

```scape
[K_v, T_v, K_i, T_i] = converter_control(L, C, V, f)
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

## `field_effect_transistor`

Field-effect transistor from the numbers of its data sheet
Finds K, V\_th and R\_d of electronics.semiconductors.field\_effect\_transistor. V\_gsth is the voltage of the gate at the small current I\_th, with gate
and drain connected. g\_fs is the transconductance at the current I\_d, and R\_on the resistance at the voltage V\_gs of the gate and a small current.

**Equations:** K = g\_fs^2/(2 I\_d), V\_th = V\_gsth - sqrt(2 I\_th/K) and R\_d = R\_on - 1/(K (V\_gs - V\_th)).

```scape
[K, V_th, R_d] = field_effect_transistor(V_gsth, I_th, g_fs, I_d, R_on, V_gs)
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

## `peltier_element`

Peltier element from the numbers of its data sheet
Finds S, R and K of electronics.transducers.peltier\_element. I\_max is the current at which the largest difference dT\_max of the temperatures is reached without a load, V\_max the voltage
at this point, and T\_h the temperature of the warm side for which the numbers hold.

**Equations:** S = V\_max/T\_h, R = V\_max (T\_h - dT\_max)/(I\_max T\_h) and K = V\_max I\_max (T\_h - dT\_max)/(2 T\_h dT\_max), which follow from the condition that the heat Q\_c from the cold side has its
largest value at I\_max and is zero at dT\_max.

```scape
[S, R, K] = peltier_element(I_max, V_max, dT_max, T_h)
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

## `transit_time`

Transit time of a bipolar transistor from its transition frequency
f\_T is the frequency at which the gain of the current falls to 1 at the current I\_c.

**Equations:** 1/(2 pi f\_T) = t\_F + (C\_be + C\_bc) k T/(q I\_c).

```scape
t_F = transit_time(f_T, I_c, C_be, C_bc, T)
```

## `varistor_exponent`

Exponent of a varistor from two points of its curve
V\_1 is usually the voltage at 1 mA, and V\_2 the clamping voltage at the current I\_2.

**Equations:** alpha = log(I\_2/I\_1)/log(V\_2/V\_1), from I = I\_1 (V/V\_1)^alpha.

```scape
alpha = varistor_exponent(V_1, I_1, V_2, I_2)
```

## `zener_diode`

Knee of a Zener diode from its dynamic resistance at two currents
Finds V\_k and R\_s of electronics.semiconductors.zener\_diode. Z\_z is the dynamic resistance at I\_z, and Z\_k the larger one at the small current I\_k.

**Equations:** Z = V\_k/I + R\_s at both currents.

```scape
[V_k, R_s] = zener_diode(I_z, Z_z, I_k, Z_k)
```
