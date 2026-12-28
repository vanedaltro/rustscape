<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electronics.devices

## `thermostat`

Thermostat with a Peltier element
Keeps what is connected to H warm from two battery cells. A comparator compares a thermistor with a resistor and switches a Peltier element, which takes a part of the heat out of the air at C. A lamp shines while it warms.

**Assumptions:** those of its parts. The thermistor touches what H stands for.

**Equations:** those of its parts. Reference, thermistor and three resistors make a bridge, so the voltage of the reference does not matter for the temperature. It switches when the thermistor has the resistance
R\_25 exp(B (1/T\_set - 1/298.15 K)); the hysteresis V\_hys is about V\_hys 4 T\_set^2/(V\_ref B) in K.
Energy: that of its parts. What the cells give reaches H, C or the parts as heat, and a little leaves as light.
Limits: it can only warm. What H stands for overshoots by the time that the thermistor needs to follow. A diode protects against cells that are the wrong way round and costs some of their voltage.
The default values are typical of a small bottle warmer.

![Parts and connections of `thermostat`](diagrams/electronics.devices.thermostat.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `C` | `foundation.thermal.thermal` | C |
| `H` | `foundation.thermal.thermal` | H |

| Output | Unit | Meaning |
| --- | --- | --- |
| `T` | `K` | Temperature of the thermistor, T |
| `current` | `A` | Current of the Peltier element, i |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `T_set` | `310.15` | `K` | Temperature at which it switches |
| `V_hys` | `10` | `mV` | Hysteresis of the comparator |
| `I_max` | `3` | `A` | Largest useful current of the Peltier element |
| `V_max` | `15` | `V` | Its voltage at this current |
| `dT_max` | `67` | `K` | Its largest difference of temperatures |

| Part | Component | Meaning |
| --- | --- | --- |
| `guard` | `foundation.electrical.elements.diode` | at(1, 1) |
| `regulator` | [`electronics.supplies.switching_regulator`](electronics.supplies.md#switching_regulator) | at(2, 1) |
| `series` | `foundation.electrical.elements.resistor` | at(3, 1) |
| `reference` | [`electronics.analog.voltage_reference`](electronics.analog.md#voltage_reference) | at(3, 2) |
| `bridge_1` | `foundation.electrical.elements.resistor` | at(4, 1) |
| `probe` | [`electronics.sensors.thermistor`](electronics.sensors.md#thermistor) | at(4, 2) |
| `bridge_2` | `foundation.electrical.elements.resistor` | at(5, 1) |
| `bridge_3` | `foundation.electrical.elements.resistor` | at(5, 2) |
| `compare` | [`electronics.analog.comparator`](electronics.analog.md#comparator) | at(6, 2) |
| `gate` | [`electronics.semiconductors.field_effect_transistor`](electronics.semiconductors.md#field_effect_transistor) | at(7, 2) |
| `pump` | [`electronics.transducers.peltier_element`](electronics.transducers.md#peltier_element) | at(7, 1) |
| `lamp` | [`electronics.lights.led`](electronics.lights.md#led) | at(8, 3) |
| `limit` | `foundation.electrical.elements.resistor` | at(8, 2) |

Equations:

```scape
connections
    connect(p, guard.p);
    connect(guard.n, regulator.p, pump.p, limit.p);
    connect(n, regulator.n, reference.a, probe.n, bridge_3.n, compare.n, gate.s);
    % 5 V
    connect(regulator.o, series.p, compare.p);
    connect(series.n, reference.k, reference.r, bridge_1.p, bridge_2.p);
    connect(bridge_1.n, probe.p, compare.a);
    connect(bridge_2.n, bridge_3.p, compare.b);
    connect(compare.y, gate.g);
    connect(pump.n, lamp.n, gate.d);
    connect(limit.n, lamp.p);
    connect(pump.C, C);
    connect(pump.H, probe.H, H);
end

equations
    assert(T_set > {273.15, 'K'} && T_set < {373.15, 'K'}, 'T_set must be between 0 and 100 degC');
    T == probe.T;
    current == pump.i;
end
```
