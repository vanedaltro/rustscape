<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# Examples

## Balance the branches of a circuit

![Parts and connections](diagrams/examples.balanced_branches.svg)

```scape
component balanced_branches
    % Balance the branches of a circuit
    % One pump supplies a short branch and a long one. A balancing valve in the short one is closed so far that both get the same flow. The third branch has a limiter, which finds its flow by itself.
    %

    components
        supply = foundation.thermal_liquid.elements.reservoir(p0 = {2, 'bar'});  % at(1, 2)
        back = foundation.thermal_liquid.elements.reservoir(p0 = {2, 'bar'});    % at(5, 2)
        pump = piping.pumps.circulator;                                          % at(2, 2)
        full = foundation.signal.sources.constant(c = 1);                        % at(2, 0)
        short = piping.valves.balancing_valve(turns = 1.23);                     % at(3, 1)
        near = piping.fittings.fitting(K = 10, diameter = {16, 'mm'});           % at(4, 1)
        far = piping.fittings.fitting(K = 120, diameter = {16, 'mm'});           % at(4, 2)
        limiter = piping.valves.flow_limiter;                                    % at(3, 3)
        third = piping.fittings.fitting(K = 10, diameter = {16, 'mm'});          % at(4, 3)
    end

    connections
        connect(supply.A, pump.A);
        connect(full.y, pump.u);
        connect(pump.B, short.A, far.A, limiter.A);
        connect(short.B, near.A);
        connect(limiter.B, third.A);
        connect(near.B, far.B, third.B, back.A);
    end
end
```

After 5 s, `short.mdot` is 0.186 kg/s and `far.mdot` is 0.186 kg/s and `limiter.mdot` is 0.084 kg/s.

## Hot water boils in a valve

![Parts and connections](diagrams/examples.boiling_in_a_valve.svg)

```scape
component boiling_in_a_valve
    % Hot water boils in a valve
    % The pressure behind a valve falls from 4 bar to 0.5 bar. The flow grows until the water of 80 degC boils in the narrowest section, at a pressure difference of about 2.9 bar.
    % From then on it stays the same, and there is a warning.
    %

    components
        hot = foundation.thermal_liquid.elements.reservoir(p0 = {4, 'bar'}, T0 = {80, 'degC'});                    % at(1, 1)
        valve = piping.valves.control_valve(Kvs = 10);                                                             % at(2, 1)
        open = foundation.signal.sources.constant(c = 1);                                                          % at(2, 0)
        behind = foundation.thermal_liquid.elements.controlled_reservoir;                                          % at(3, 1)
        falls = foundation.signal.sources.ramp(slope = {-0.35, 'bar/s'}, start = {4, 'bar'}, t_stop = {10, 's'});  % at(4, 1)
        cold = foundation.signal.sources.constant(c = {80, 'degC'});                                               % at(4, 2)
    end

    connections
        connect(hot.A, valve.A);
        connect(open.y, valve.s);
        connect(valve.B, behind.A);
        connect(falls.y, behind.P);
        connect(cold.y, behind.S);
    end
end
```

After 10 s, `valve.mdot` is 4.64 kg/s.

## A flat over a winter day

![Parts and connections](diagrams/examples.heated_flat.svg)

```scape
component heated_flat
    % A flat over a winter day
    % A boiler heats two rooms with radiators and a third with a warm floor, while it is between -5 degC and 5 degC outside. The warmer it is outside, the cooler the water.
    %

    components
        flat = piping.systems.heating_circuit;
    end
end
```

After 24 hr, `flat.T_room_1` is 292.5 K.

## Jet pump lifts water

![Parts and connections](diagrams/examples.jet_pump_lifts_water.svg)

```scape
component jet_pump_lifts_water
    % Jet pump lifts water
    % Water at 3 bar drives a jet pump, which draws more from a well 1 m below into a tank with 0.4 bar more. A jet pump has no moving parts.
    %

    components
        main = foundation.thermal_liquid.elements.reservoir(p0 = {3, 'bar'});     % at(1, 1)
        well = foundation.thermal_liquid.elements.reservoir;                      % at(1, 3)
        rise = piping.fittings.elevation(rise = {1, 'm'});                        % at(1, 2)
        jet = piping.pumps.jet_pump;                                              % at(2, 1)
        drain = foundation.thermal_liquid.elements.reservoir(p0 = {1.4, 'bar'});  % at(3, 1)
    end

    connections
        connect(main.A, jet.P);
        connect(well.A, rise.A);
        connect(rise.B, jet.S);
        connect(jet.D, drain.A);
    end
end
```

After 2 s, `jet.ratio` is 1.1.

## Pump and pipe

![Parts and connections](diagrams/examples.operating_point.svg)

```scape
component operating_point
    % Pump and pipe
    % A pump moves water through a long pipe. The flow is where the curve of the pump meets that of the pipe. After 5 s a valve closes half way.
    %

    components
        supply = foundation.thermal_liquid.elements.reservoir;                                                    % at(1, 1)
        motor = foundation.mechanical.sources.constant_angular_velocity(w0 = {2900, 'rpm'});                      % at(2, 0)
        base = foundation.mechanical.rotational.reference;                                                        % at(3, 0)
        pump = piping.pumps.centrifugal_pump;                                                                     % at(2, 1)
        pipe = foundation.thermal_liquid.elements.pipe(length = {20, 'm'}, diameter = {25, 'mm'}, segments = 1);  % at(3, 1)
        valve = piping.valves.control_valve(Kvs = 6, t_stroke = {0.5, 's'});                                      % at(4, 1)
        closes = foundation.signal.sources.step(t_step = {5, 's'}, before = 1, after = 0.3);                      % at(4, 0)
        drain = foundation.thermal_liquid.elements.reservoir;                                                     % at(5, 1)
    end

    connections
        connect(supply.A, pump.A);
        connect(motor.R, pump.R);
        connect(motor.C, pump.C, base.W);
        connect(pump.B, pipe.A);
        connect(pipe.B, valve.A);
        connect(valve.B, drain.A);
        connect(closes.y, valve.s);
    end
end
```

After 10 s, `pump.H` is 5.57 m.

## Parts from the numbers of data sheets

![Parts and connections](diagrams/examples.parts_from_data_sheets.svg)

```scape
component parts_from_data_sheets
    % Parts from the numbers of data sheets
    % A radiator that gives 1500 W at 50 K and 772 W at 30 K, a valve that lets 2 m^3/h pass at 0.4 bar, a plastic pipe whose wall stretches with a wave, and an expansion vessel for 200 l of water.
    %

    parameters(Access = private)
        [Q_n, exponent] = piping.data_sheets.radiator({1500, 'W'}, {50, 'K'}, {772, 'W'}, {30, 'K'}, {50, 'K'});
        Kvs = piping.data_sheets.kv_from_flow({2, 'm^3/hr'}, {0.4, 'bar'}, {998, 'kg/m^3'});
        c = piping.data_sheets.wave_speed({50, 'mm'}, {4.6, 'mm'}, {1, 'GPa'}, {2.18, 'GPa'}, {998, 'kg/m^3'});
        V_vessel = piping.data_sheets.expansion_vessel({200, 'l'}, {999.7, 'kg/m^3'}, {971.8, 'kg/m^3'}, {1, 'bar'}, {2.5, 'bar'}, {1.01325, 'bar'}, {3, 'l'});
    end

    outputs
        wave = {0, 'm/s'};  % Speed of a wave in the plastic pipe
        size = {0, 'l'};    % Volume of the vessel
    end

    equations
        wave == c;
        size == V_vessel;
    end

    components
        hot = foundation.thermal_liquid.elements.reservoir(p0 = {2.05, 'bar'}, T0 = {70, 'degC'});  % at(1, 1)
        valve = piping.valves.control_valve(Kvs = Kvs);                                             % at(2, 1)
        open = foundation.signal.sources.constant(c = 0.02);                                        % at(2, 0)
        radiator = piping.heating.radiator(Q_n = Q_n, exponent = exponent, p_start = {2, 'bar'});   % at(3, 1)
        back = foundation.thermal_liquid.elements.reservoir(p0 = {2, 'bar'});                       % at(4, 1)
        room = foundation.thermal.sources.constant_temperature(T0 = {20, 'degC'});                  % at(3, 0)
        zero = foundation.thermal.elements.reference;                                               % at(4, 0)
    end

    connections
        connect(hot.A, valve.A);
        connect(open.y, valve.s);
        connect(valve.B, radiator.A);
        connect(radiator.B, back.A);
        connect(radiator.H, room.B);
        connect(room.A, zero.H);
    end
end
```

After 1 hr, `radiator.P` is 710 W and `wave` is 297 m/s.

## Radiator with a thermostatic valve

![Parts and connections](diagrams/examples.room_with_thermostat.svg)

```scape
component room_with_thermostat
    % Radiator with a thermostatic valve
    % A radiator warms a cold room. As the room becomes warm, the valve closes, until the radiator gives as much heat as the room loses.
    %

    components
        supply = foundation.thermal_liquid.elements.reservoir(p0 = {2.1, 'bar'}, T0 = {60, 'degC'});  % at(1, 1)
        valve = piping.valves.thermostatic_valve(T_start = {15, 'degC'});                             % at(2, 1)
        radiator = piping.heating.radiator(p_start = {2, 'bar'});                                     % at(3, 1)
        back = foundation.thermal_liquid.elements.reservoir(p0 = {2, 'bar'});                         % at(4, 1)
        room = piping.heating.room(T_start = {15, 'degC'});                                           % at(3, 0)
        outside = foundation.thermal.sources.constant_temperature(T0 = {0, 'degC'});                  % at(4, 0)
        zero = foundation.thermal.elements.reference;                                                 % at(5, 0)
    end

    connections
        connect(supply.A, valve.A);
        connect(valve.B, radiator.A);
        connect(radiator.B, back.A);
        connect(radiator.H, valve.S, room.H);
        connect(room.O, outside.B);
        connect(outside.A, zero.H);
    end
end
```

After 24 hr, `room.T` is 293.6 K.

## Safety valve of a heated vessel

![Parts and connections](diagrams/examples.safety_valve_opens.svg)

```scape
component safety_valve_opens
    % Safety valve of a heated vessel
    % A boiler heats a closed circuit whose expansion vessel is much too small. The pressure rises to the 3 bar of the safety valve, which opens and lets some water out until it has fallen by a fifth, and so on.
    %

    components
        boiler = piping.heating.boiler(Q_max = {20, 'kW'}, p_start = {2.5, 'bar'});                                      % at(1, 1)
        fire = foundation.signal.sources.constant(c = 1);                                                                % at(1, 0)
        water = foundation.thermal_liquid.elements.constant_volume_chamber(volume = {30, 'l'}, p.value = {2.5, 'bar'});  % at(2, 2)
        warm = foundation.thermal.elements.perfect_insulator;                                                            % at(3, 2)
        pump = piping.pumps.circulator;                                                                                  % at(1, 2)
        half = foundation.signal.sources.constant(c = 0.5);                                                              % at(0, 2)
        vessel = piping.storage.expansion_vessel(V_nominal = {2, 'l'}, p_start = {2.5, 'bar'}, p_max = {4, 'bar'});      % at(3, 1)
        safety = piping.valves.safety_valve;                                                                             % at(2, 1)
        drain = foundation.thermal_liquid.elements.reservoir;                                                            % at(2, 0)
    end

    connections
        connect(fire.y, boiler.u);
        connect(boiler.B, water.A, safety.A, vessel.A, pump.A);
        connect(pump.B, boiler.A);
        connect(half.y, pump.u);
        connect(water.H, warm.H);
        connect(safety.B, drain.A);
    end
end
```

After 8 min, `safety.count` is 2.

## Solar heat for a store

![Parts and connections](diagrams/examples.solar_store.svg)

```scape
component solar_store
    % Solar heat for a store
    % A collector warms a store of 300 l over a sunny day. The pump runs with the light, and the layers in the store stay apart, so the top is hot long before all of it is.
    %

    components
        light = foundation.signal.sources.sine(amp = {900, 'W/m^2'}, frequency = {1 / 86400, 'Hz'});  % at(1, 0)
        air = foundation.signal.sources.constant(c = {15, 'degC'});                                   % at(2, 0)
        collector = piping.heating.solar_collector(p_start = {2.5, 'bar'});                           % at(1, 1)
        speed = foundation.signal.arithmetic.gain(K = {0.4 / 900, 'm^2/W'});                          % at(2, 1)
        pump = piping.pumps.circulator;                                                               % at(2, 2)
        store = piping.storage.buffer_tank(volume = {300, 'l'}, p_start = {2.5, 'bar'});              % at(3, 1)
        vessel = piping.storage.expansion_vessel(p_start = {2.5, 'bar'});                             % at(3, 2)
        cellar = foundation.thermal.sources.constant_temperature(T0 = {15, 'degC'});                  % at(4, 1)
        zero = foundation.thermal.elements.reference;                                                 % at(5, 1)
    end

    connections
        connect(light.y, collector.G, speed.u);
        connect(air.y, collector.T_air);
        connect(speed.y, pump.u);
        connect(collector.B, store.A);
        connect(store.B, pump.A, vessel.A);
        connect(pump.B, collector.A);
        connect(cellar.B, store.H, vessel.H);
        connect(cellar.A, zero.H);
    end
end
```

After 12 hr, `store.S_top` is 342.8 K.

## A tank runs empty

![Parts and connections](diagrams/examples.tank_runs_empty.svg)

```scape
component tank_runs_empty
    % A tank runs empty
    % Water runs out of an open tank, faster at first than later (E. Torricelli): the root of the level falls evenly. Below 2 cm, air enters the port and the flow ends.
    %

    components
        tank = piping.storage.open_tank(level_start = {0.8, 'm'});  % at(2, 1)
        lid = foundation.thermal_liquid.elements.reservoir;         % at(1, 0)
        drain = foundation.thermal_liquid.elements.reservoir;       % at(1, 2)
    end

    connections
        connect(tank.A, drain.A);
        connect(tank.T, lid.A);
    end
end
```

After 200 s, `tank.level` is 2.9 mm.

## Two pumps in series and in parallel

![Parts and connections](diagrams/examples.two_pumps.svg)

```scape
component two_pumps
    % Two pumps in series and in parallel
    % Two alike pumps behind each other add their heads, and side by side their flows. Which of both moves more water depends on the loss behind them: here it is large, and the row wins.
    %

    components
        supply = foundation.thermal_liquid.elements.reservoir;  % at(1, 2)
        drain = foundation.thermal_liquid.elements.reservoir;   % at(5, 2)
        full = foundation.signal.sources.constant(c = 1);       % at(1, 0)
        first = piping.pumps.circulator;                        % at(2, 1)
        second = piping.pumps.circulator;                       % at(3, 1)
        row_loss = piping.fittings.fitting(K = 60);             % at(4, 1)
        left = piping.pumps.circulator;                         % at(2, 3)
        right = piping.pumps.circulator;                        % at(2, 4)
        side_loss = piping.fittings.fitting(K = 60);            % at(4, 3)
    end

    connections
        connect(full.y, first.u, second.u, left.u, right.u);
        connect(supply.A, first.A, left.A, right.A);
        connect(first.B, second.A);
        connect(second.B, row_loss.A);
        connect(left.B, right.B, side_loss.A);
        connect(row_loss.B, side_loss.B, drain.A);
    end
end
```

After 2 s, `row_loss.mdot` is 0.68 kg/s and `side_loss.mdot` is 0.58 kg/s.

## Fan, duct and damper

![Parts and connections](diagrams/examples.ventilation.svg)

```scape
component ventilation
    % Fan, duct and damper
    % A fan blows fresh air through a duct. After 10 s a damper closes half way: the flow falls, and the pressure behind the fan rises along its curve.
    %

    components
        outside = foundation.gas.elements.reservoir(T0 = {5, 'degC'});                         % at(1, 1)
        fan = piping.air.fan;                                                                  % at(2, 1)
        full = foundation.signal.sources.constant(c = 1);                                      % at(2, 0)
        duct = piping.air.duct;                                                                % at(3, 1)
        damper = piping.air.damper;                                                            % at(4, 1)
        closes = foundation.signal.sources.step(t_step = {10, 's'}, before = 1, after = 0.5);  % at(4, 0)
        room = foundation.gas.elements.reservoir;                                              % at(5, 1)
        attic = foundation.thermal.sources.constant_temperature(T0 = {10, 'degC'});            % at(3, 0)
        zero = foundation.thermal.elements.reference;                                          % at(3, 2)
    end

    connections
        connect(outside.A, fan.A);
        connect(full.y, fan.u);
        connect(fan.B, duct.A);
        connect(duct.B, damper.A);
        connect(damper.B, room.A);
        connect(closes.y, damper.s);
        connect(attic.B, duct.H);
        connect(attic.A, zero.H);
    end
end
```

After 20 s, `fan.V` is 276 m^3/hr.

## Water hammer

![Parts and connections](diagrams/examples.water_hammer.svg)

```scape
component water_hammer
    % Water hammer
    % A valve at the end of a main of 1 km closes within a tenth of a second. The pressure in front of it rises by rho c v, here 1000 kg/m^3 * 1200 m/s * 0.6 m/s = 7.2 bar,
    % and falls by as much below that of the reservoir when the wave comes back from there after 2 L/c = 1.7 s.
    %

    components
        reservoir = foundation.thermal_liquid.elements.reservoir(p0 = {20, 'bar'});                                                                        % at(1, 1)
        main = piping.pipes.wave_pipe(length = {1, 'km'}, diameter = {0.2, 'm'}, c = {1200, 'm/s'}, p_start = {20, 'bar'}, mdot_start = {18.85, 'kg/s'});  % at(2, 1)
        valve = foundation.thermal_liquid.sources.mass_flow;                                                                                               % at(3, 1)
        flow = foundation.signal.sources.ramp(slope = {-188.5, 'kg/s^2'}, start = {18.85, 'kg/s'}, t_start = {1, 's'}, t_stop = {1.1, 's'});               % at(3, 0)
        drain = foundation.thermal_liquid.elements.reservoir;                                                                                              % at(4, 1)
    end

    connections
        connect(reservoir.A, main.A);
        connect(main.B, valve.A);
        connect(flow.y, valve.S);
        connect(valve.B, drain.A);
    end
end
```

After 8 s, `main.B.p` is 26.4 bar.
