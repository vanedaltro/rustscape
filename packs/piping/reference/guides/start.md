# Piping and heating

Pumps, valves, pipes, tanks and heaters for water, and fans and ducts for air. Most parameters are the numbers of a data sheet.

```toml
[dependencies]
piping = { version = "0.1", path = "../piping" }
```

The package needs no other package. It uses the networks `foundation.thermal_liquid` and `foundation.gas` of the library, so its parts join with the pipes, chambers, sources and sensors there.

## Which part to take

| You want to | Take |
|---|---|
| Move water with a motor that you model | [centrifugal_pump](../piping.pumps.md#centrifugal_pump) |
| Move water in a heating circuit | [circulator](../piping.pumps.md#circulator), which keeps a speed or a head |
| Draw water with a jet | [jet_pump](../piping.pumps.md#jet_pump) |
| Control a flow | [control_valve](../piping.valves.md#control_valve) with a characteristic, [mixing_valve](../piping.valves.md#mixing_valve), [thermostatic_valve](../piping.valves.md#thermostatic_valve) |
| Open or close a pipe | [shut_off_valve](../piping.valves.md#shut_off_valve) as a gate, ball or butterfly valve |
| Share the flow between branches | [balancing_valve](../piping.valves.md#balancing_valve), or [flow_limiter](../piping.valves.md#flow_limiter), which finds its position by itself |
| Limit a pressure | [safety_valve](../piping.valves.md#safety_valve) for water, [safety_valve](../piping.air.md#safety_valve) for gas |
| Count the losses of a pipe | [fitting](../piping.fittings.md#fitting), [bend](../piping.fittings.md#bend), [tee](../piping.fittings.md#tee), [sudden_change](../piping.fittings.md#sudden_change), [elevation](../piping.fittings.md#elevation) |
| Find what a pipe loses in heat | [insulated_pipe](../piping.pipes.md#insulated_pipe), [buried_pipe](../piping.pipes.md#buried_pipe) |
| Find water hammer | [wave_pipe](../piping.pipes.md#wave_pipe) |
| Store water | [open_tank](../piping.storage.md#open_tank), [closed_tank](../piping.storage.md#closed_tank), [expansion_vessel](../piping.storage.md#expansion_vessel), [buffer_tank](../piping.storage.md#buffer_tank) |
| Heat | [boiler](../piping.heating.md#boiler), [radiator](../piping.heating.md#radiator), [floor_heating](../piping.heating.md#floor_heating), [solar_collector](../piping.heating.md#solar_collector), with a [room](../piping.heating.md#room) and a [heating_curve](../piping.heating.md#heating_curve) |
| Blow air | [fan](../piping.air.md#fan), [duct](../piping.air.md#duct), [damper](../piping.air.md#damper), [fitting](../piping.air.md#fitting) |

One system joins them: [heating_circuit](../piping.systems.md#heating_circuit) heats a flat with two radiators and a warm floor over a day.

## Conventions

- Pressures at the ports are absolute and total ones, as in water at rest. A part therefore takes only what is really lost. In the pipe behind a pump a gauge shows less, by the dynamic pressure.
- Settings of safety valves and the gas in an expansion vessel are pressures above that of the air, as on their labels.
- `Kv` and `Kvs` are plain numbers: the flow in m³/h of water at 1 bar.
- The signal of a valve goes from 0 for closed to 1 for open.
- Without a part that says something else, a network of `foundation.thermal_liquid` contains water.
- Defaults are typical values and not those of a product.

## Energy and mass

No part makes or loses water, apart from tanks that run over. Losses of pressure warm the water. What a pump loses warms its casing, which gives the heat to the water that leaves. An elevation takes up the weight of the water. The accounts of `rustscape run --energy` show all of this.

## Numbers from data sheets

```matlab
parameters (Access = protected)
  [Q_n, exponent] = piping.data_sheets.radiator({1500, 'W'}, {50, 'K'}, {772, 'W'}, {30, 'K'}, {50, 'K'});
  Kvs = piping.data_sheets.kv_from_flow({2, 'm^3/hr'}, {0.4, 'bar'}, {998, 'kg/m^3'});
end
```

There are functions for [curves of pumps and fans](../piping.data_sheets.md#pump_curve), their [power](../piping.data_sheets.md#power_curve), a [flow coefficient from one flow](../piping.data_sheets.md#kv_from_flow), a [radiator](../piping.data_sheets.md#radiator), a [heated floor](../piping.data_sheets.md#floor_resistance), the [size of an expansion vessel](../piping.data_sheets.md#expansion_vessel), the [loss of a bend](../piping.data_sheets.md#bend_loss) and the [speed of waves](../piping.data_sheets.md#wave_speed). Pumps and fans take the points of their curves directly. Numbers that contradict each other are refused with a message.

## Traps

- A closed circuit needs an expansion vessel. Without one, the smallest warming raises the pressure by many bar.
- Give all parts of a circuit nearly the same `p_start`. Otherwise the run begins with a blow.
- Circulators and fans start at rest and run up in a second or two. Set `speed_start = 1` to begin with a running one.
- Water at rest between two parts exchanges heat as if 1 mm of it lay between them, and in valves 1 cm. This stands for the slow turning of the water, and it is about 0.6 W/K and 0.06 W/K.
- A mixing valve only mixes if the water that returns reaches its port B before the returns of other branches join.
- A tank that runs empty lets less water flow and warns. A pump behind it then finds no pressure; the run stops below 0.1 bar.
- A wave pipe does not follow a column that breaks. The run stops when the pressure falls to 0.1 bar, the lowest of the water of the library.
- Water that rises by its warmth needs an [elevation](../piping.fittings.md#elevation) in the warm and one in the cold pipe, each between volumes with the temperature of its pipe. With a volume at one end only, the run does not start.
- A solar collector without flow becomes hotter than the 100 °C at which the water of the library ends.
- A safety valve at a small volume opens and closes many times a second, which costs steps.

## How it was checked

The tests in `crates/rustscape/tests/pack_piping` compare the flows of pumps and fans with the place where the curves cross, in series, in parallel and at other speeds, the jet pump with the balance of momentum in its throat, also backwards, valves with the definition of Kv, with IEC 60534-2-1 where hot water boils and with the measurements of Weisbach, and tees with the formulas of Gardel for dividing and joining, and within 0.15 with a table of handbooks. Pipes agree with the closed forms for their heat, waves with Joukowsky, Michaud and the period 4 L/c, tanks with Torricelli and Boyle, and a buffer tank with a row of mixed vessels. Water that goes round by its warmth alone agrees with the difference of the weights. Radiators, floors, collectors and rooms are solved a second time without the parts. In the flat, the energy of a whole day and the mass of the water close. Every fault and every refused parameter has a test. No part was compared with a measurement of a real one.

## What is missing

Pumps as turbines, side channel pumps, fans that stall, the inertia of pump shafts (add it at R), columns of water that break, heat stored in the ground, moist air, noise, dampers with several blades, and boilers with a store for hot water.
