<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# Examples

## Tracking of the point of most power

![Parts and connections](diagrams/examples.charging_from_a_module.svg)

```scape
component charging_from_a_module
    % Tracking of the point of most power
    % A converter begins at 25 V and walks in steps of 0.2 V to the voltage at which a module gives the most power, while it charges a
    % battery.
    %
    % The module can give 260 W at 31 V, and 254 W of that are left behind the converter.
    %

    components
        light = foundation.signal.sources.constant(c = {1000, 'W/m^2'});  % at(1, 1)
        panel = energy.solar.module;                                      % at(2, 1)
        converter = energy.converters.solar_converter(P_n = {300, 'W'}, T = {0.1, 's'}, v_begin = {25, 'V'}, ...
            v_step = {0.2, 'V'}, v_min = {5, 'V'}, v_max = {45, 'V'});               % at(3, 1)
        store = battery.cells.lfp_cell(series = 8, parallel = 40, soc.value = 0.5);  % at(4, 1)
        ground = foundation.electrical.elements.reference;                           % at(3, 2)
    end

    connections
        connect(light.y, panel.E);
        connect(panel.p, converter.p);
        connect(converter.o, store.p);
        connect(panel.n, converter.n, store.n, ground.V);
    end
end
```

After 10 s, `converter.P_out` is 254 W.

## Fuel cell from three points of its curve

![Parts and connections](diagrams/examples.fuel_cell_from_its_curve.svg)

```scape
component fuel_cell_from_its_curve
    % Fuel cell from three points of its curve
    % The data sheet of a stack with 50 cells tells 41 V at 5 A, 34.4 V at 40 A and 30 V at 80 A, all at 60 degC with hydrogen at
    % 1 bar and air. The part then gives 34.4 V at 40 A.
    %
    % By the law of Faraday, it uses 50 * 40 A/(2 F) = 10.4 mmol/s of hydrogen, or 0.0209 g/s.
    %

    parameters(Access = protected)
        [alpha, j_0, r] = energy.data_sheets.fuel_cell(50, {100, 'cm^2'}, {[5, 40, 80], 'A'}, {[41, 34.4, 30], 'V'}, ...
            {333.15, 'K'}, {1, 'bar'}, {0.21, 'bar'}, {1.5, 'A/cm^2'});
    end

    components
        stack = energy.hydrogen.fuel_cell(cells = 50, area = {100, 'cm^2'}, alpha = alpha, j_0 = j_0, r = r, ...
            j_lim = {1.5, 'A/cm^2'}, j_leak = {0, 'A/cm^2'});             % at(1, 1)
        load = foundation.electrical.sources.dc_current(i0 = {40, 'A'});  % at(2, 1)
        ground = foundation.electrical.elements.reference;                % at(2, 2)
    end

    connections
        connect(stack.p, load.p);
        connect(stack.n, load.n, ground.V);
    end
end
```

After 1 s, `stack.v` is 34.4 V and `stack.hydrogen` is 2.09e-5 kg/s.

## Generator set whose load doubles

![Parts and connections](diagrams/examples.generator_with_more_load.svg)

```scape
component generator_with_more_load
    % Generator set whose load doubles
    % A set for 12 kW feeds 5 kW, and 10 kW after half a second. Speed and voltage sink, until the governor has opened the throttle and the control
    % has raised the field.
    %
    % In the end the engine turns with 1500 rpm = 157.1 rad/s again. The stator loses 0.22 kW, so the shaft needs 10.22 kW/157.1 rad/s =
    % 65 N*m. With 18 N*m for friction and 38 % of 42.5 MJ/kg, that is 0.81 g/s of fuel.
    % With phasors the run is much quicker: rustscape run --phasor "50 Hz" --rotating set.machine.theta
    %

    components
        set = energy.generators.generator_set;                                                                 % at(1, 1)
        active = foundation.signal.sources.step(before = {5, 'kW'}, after = {10, 'kW'}, t_step = {0.5, 's'});  % at(1, 2)
        reactive = foundation.signal.sources.constant(c = {3, 'kvar'});                                        % at(1, 3)
        load = energy.converters.variable_load;                                                                % at(2, 1)
        ground = foundation.electrical.elements.reference;                                                     % at(2, 2)
    end

    connections
        connect(active.y, load.P);
        connect(reactive.y, load.Q);
        connect(set.a, load.a);
        connect(set.n, ground.V);
    end
end
```

After 5 s, `set.speed` is 157 rad/s and `set.meter.V` is 400 V and `set.fuel_flow` is 8.1e-4 kg/s.

## House with solar modules and a battery

![Parts and connections](diagrams/examples.house_day.svg)

```scape
component house_day
    % House with solar modules and a battery
    % A house with 12 modules, a battery and an inverter on the grid of a village, on a clear 21 June at 11 h in universal time.
    %
    % At 48 degrees north and 10 degrees east, the program pvlib finds 1003 W/m^2 on the roof and 2381 W at 93 V, of which 2.33 kW are left behind
    % the converter. The local solar time is 11.67 h, for which the table of the load gives 600 W. The rest charges the battery.
    %
    % For the whole day, set the hour to 0 and compute amplitudes instead of waves:
    % rustscape run --set home.hour=0 --phasor "50 Hz" --stop "24 hr"
    %

    components
        home = energy.systems.house(hour = 11);               % at(1, 1)
        grid = electrical.networks.grid(S_k = {500, 'kVA'});  % at(2, 1)
        ground = foundation.electrical.elements.reference;    % at(2, 2)
    end

    connections
        connect(home.a, grid.p);
        connect(grid.n, ground.V);
    end
end
```

After 0.2 s, `home.P_solar` is 2.33e3 W and `home.P_load` is 600 W.

## Electrolyser that fills a tank

![Parts and connections](diagrams/examples.hydrogen_in_a_tank.svg)

```scape
component hydrogen_in_a_tank
    % Electrolyser that fills a tank
    % 100 A pass 20 cells for ten minutes. The hydrogen fills a tank of 50 l, whose walls stay at 300 K, and the oxygen leaves into the open.
    %
    % By the law of Faraday, 20 (100 A - 0.5 A)/(2 F) is 10.3 mmol/s, where 0.5 A stand for the gas that is lost through the membrane.
    % After 600 s, that is 6.19 mol or 12.5 g, which raise the pressure from 2 bar to 5.09 bar.
    %

    components
        supply = foundation.electrical.sources.dc_current(i0 = {100, 'A'});                                                          % at(1, 1)
        ground = foundation.electrical.elements.reference;                                                                           % at(1, 2)
        cells = energy.hydrogen.electrolyser(gas_ports = true);                                                                      % at(2, 1)
        fuel = energy.hydrogen.hydrogen_gas;                                                                                         % at(3, 0)
        other = energy.hydrogen.oxygen_gas;                                                                                          % at(3, 2)
        tank = foundation.gas.elements.constant_volume_chamber(volume = {0.05, 'm^3'}, p.value = {2, 'bar'}, T.value = {300, 'K'});  % at(4, 0)
        open = foundation.gas.elements.reservoir;                                                                                    % at(4, 2)
        room = foundation.thermal.sources.constant_temperature(T0 = {300, 'K'});                                                     % at(5, 0)
        zero = foundation.thermal.elements.reference;                                                                                % at(5, 1)
    end

    connections
        connect(supply.n, cells.p);
        connect(supply.p, cells.n, ground.V);
        connect(cells.H2, tank.A, fuel.A);
        connect(cells.O2, open.A, other.A);
        connect(tank.H, room.B);
        connect(room.A, zero.H);
    end
end
```

After 600 s, `tank.p` is 5.09e5 Pa.

## Sun and light on a roof

![Parts and connections](diagrams/examples.light_on_a_roof.svg)

```scape
component light_on_a_roof
    % Sun and light on a roof
    % From midnight in universal time to 10 h on 21 June, the sun rises over a roof at 48 degrees north and 10 degrees east that
    % faces south with a tilt of 35 degrees. The sky is clear.
    %
    % The algorithm of NREL for the position of the sun and the clear sky of Ineichen in the program pvlib give an elevation of 60.55 degrees, or
    % 1.057 rad, and 943 W/m^2. Cells with a nominal temperature of 45 degC are then 29.5 K warmer than the air of 20 degC.
    %

    components
        sun = energy.sun.position(year = 2026, month = 6, day = 21, hour = 0, latitude = {48, 'deg'}, longitude = {10, 'deg'});  % at(1, 1)
        sky = energy.sun.clear_sky(altitude = {500, 'm'}, turbidity = 3);                                                        % at(2, 1)
        roof = energy.sun.tilted_plane(tilt = {35, 'deg'}, facing = {180, 'deg'});                                               % at(3, 1)
        cells = energy.solar.nominal_temperature(T_nominal = {318.15, 'K'});                                                     % at(4, 1)
    end

    connections
        connect(sun.direction, sky.direction, roof.direction);
        connect(sun.strength, sky.strength);
        connect(sky.direct, roof.direct);
        connect(sky.diffuse, roof.diffuse);
        connect(roof.E, cells.E);
    end
end
```

After 10 hr, `sun.elevation` is 1.057 rad and `roof.E` is 943 W/m^2 and `cells.T` is 322.6 K.

## Solar module at its point of most power

![Parts and connections](diagrams/examples.module_at_a_load.svg)

```scape
component module_at_a_load
    % Solar module at its point of most power
    % A module with 31.0 V and 8.40 A at the point of most power feeds a resistance of 31.0 V/8.40 A at
    % 1000 W/m^2 and 25 degC.
    %

    parameters(Access = protected)
        [I_ph, I_01, n_1, R_s, R_sh] = energy.data_sheets.solar_module({38, 'V'}, {9, 'A'}, {31, 'V'}, {8.4, 'A'}, ...
            {4.5, 'mA/K'}, {-118, 'mV/K'}, 60);
    end

    components
        panel = energy.solar.cell(series = 60, I_ph = I_ph, I_01 = I_01, n_1 = n_1, R_s = R_s, R_sh = R_sh);
        light = foundation.signal.sources.constant(c = {1000, 'W/m^2'});
        load = foundation.electrical.elements.resistor(R = {31 / 8.4, 'Ohm'});
        ground = foundation.electrical.elements.reference;
    end

    connections
        connect(light.y, panel.E);
        connect(panel.p, load.p);
        connect(panel.n, load.n, ground.V);
    end
end
```

After 1 s, `panel.v` is 31.0 V and `panel.power` is 260 W.

## Parts from the numbers of data sheets

![Parts and connections](diagrams/examples.parts_from_data_sheets.svg)

```scape
component parts_from_data_sheets
    % Parts from the numbers of data sheets
    % A module with 60 cells of two diodes gives 31.0 V and 8.40 A at its point of most power. A converter holds this voltage and charges a row of
    % 20 supercapacitors. It has an efficiency of 96 % at its nominal power, which is just reached here: 260.4 W * 0.96 = 250 W.
    %

    parameters(Access = protected)
        [I_ph, I_01, I_02, R_s] = energy.data_sheets.solar_module_two_diodes({38, 'V'}, {9, 'A'}, {31, 'V'}, {8.4, 'A'}, {400, 'Ohm'}, 60);
        [k_0, k_1, k_2] = energy.data_sheets.converter_losses([0.1, 0.5, 1], [0.92, 0.965, 0.96]);
        [C_0, C_v, R_1, C_2, R_2, R_leak] = energy.data_sheets.supercapacitor({2.7, 'V'}, {350, 'F'}, {1.276, 'kJ'}, {3.2, 'mOhm'}, ...
            {0.5, 'mA'}, 0.2, 0.1, {240, 's'});
    end

    components
        light = foundation.signal.sources.constant(c = {1000, 'W/m^2'});                                                              % at(1, 1)
        panel = energy.solar.cell(series = 60, I_ph = I_ph, I_01 = I_01, n_1 = 1, I_02 = I_02, R_s = R_s, R_sh = {400 / 60, 'Ohm'});  % at(2, 1)
        wanted = foundation.signal.sources.constant(c = {31, 'V'});                                                                   % at(2, 0)
        stage = energy.converters.voltage_stage(P_n = {250, 'W'}, k_0 = k_0, k_1 = k_1, k_2 = k_2);                                   % at(3, 1)
        store = energy.storage.supercapacitor(series = 20, C_0 = C_0, C_v = C_v, R_1 = R_1, C_2 = C_2, R_2 = R_2, R_leak = R_leak, ...
            v_1.value = {2, 'V'}, v_2.value = {2, 'V'});    % at(4, 1)
        ground = foundation.electrical.elements.reference;  % at(3, 2)
    end

    connections
        connect(light.y, panel.E);
        connect(wanted.y, stage.v_ref);
        connect(panel.p, stage.p);
        connect(stage.o, store.p);
        connect(panel.n, stage.n, store.n, ground.V);
    end
end
```

After 5 s, `panel.power` is 260 W and `stage.P_out` is 250 W.

## Solar array with a shadow

![Parts and connections](diagrams/examples.shaded_array.svg)

```scape
component shaded_array
    % Solar array with a shadow
    % Two strings of two modules feed a line of 60 V. A chimney leaves 20 % of the light on the last two groups of cells in the
    % second string. That string cannot reach 60 V with four groups alone, so it gives only the current of the shaded ones.
    %
    % The curves of the groups, bypass diodes and blocking diodes, solved one by one, give 8.56 A for the first string and
    % 1.78 A for the second.
    %

    components
        light = foundation.signal.sources.constant(c = {1000, 'W/m^2'});                            % at(1, 1)
        shadow = foundation.signal.sources.constant(c = [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0.2, 0.2]);  % at(1, 2)
        roof = energy.solar.array(strings = 2, modules = 2, blocking = true);                       % at(2, 1)
        line = foundation.electrical.sources.dc_voltage(v0 = {60, 'V'});                            % at(3, 1)
        ground = foundation.electrical.elements.reference;                                          % at(3, 2)
    end

    connections
        connect(light.y, roof.E);
        connect(shadow.y, roof.light);
        connect(roof.p, line.p);
        connect(roof.n, line.n, ground.V);
    end
end
```

After 1 s, `line.i` is 10.3 A and `roof.string(2).i` is -1.78 A.

## Small wind turbine from its data sheet

![Parts and connections](diagrams/examples.small_wind_turbine.svg)

```scape
component small_wind_turbine
    % Small wind turbine from its data sheet
    % A turbine for 5 kW at 10 m/s has a rotor of 5.4 m that turns at 260 rpm then, and a generator with an efficiency of 90 %. The
    % generator heats water. If the wind became stronger, the control would turn the blades at 28 rad/s.
    %
    % At 260 rpm the generator makes 10 V*s/rad * 27.2 rad/s = 272 V. 5 kW/0.9 on the shaft are 20.4 A, for which it needs
    % 1.334 Ohm in its winding and 12.01 Ohm in the heater. It starts at a lower speed.
    %

    parameters(Access = protected)
        [C_p_max, lambda_opt] = energy.data_sheets.wind_turbine({5, 'kW'}, {10, 'm/s'}, {5.4, 'm'}, {260, 'rpm'}, 0.9, {1.225, 'kg/m^3'});
    end

    components
        wind = foundation.signal.sources.constant(c = {10, 'm/s'});                                           % at(1, 1)
        control = energy.wind.pitch_control(w_max = {28, 'rad/s'});                                           % at(1, 2)
        rotor = energy.wind.turbine(radius = {2.7, 'm'}, C_p_max = C_p_max, lambda_opt = lambda_opt);         % at(2, 1)
        motion = foundation.mechanical.sensors.rotational_motion;                                             % at(2, 2)
        shaft = foundation.mechanical.rotational.inertia(inertia = {15, 'kg*m^2'}, w.value = {20, 'rad/s'});  % at(3, 1)
        machine = electrical.machines.dc_permanent_magnet(R_a = {1.3344, 'Ohm'}, L_a = {5, 'mH'}, K = {10, 'V*s/rad'}, ...
            J = {0.5, 'kg*m^2'}, D = {0, 'N*m*s/rad'}, w_rotor.priority = priority.none);  % at(4, 1)
        heater = foundation.electrical.elements.resistor(R = {12.01, 'Ohm'});              % at(5, 1)
        tower = foundation.mechanical.rotational.reference;                                % at(3, 2)
        ground = foundation.electrical.elements.reference;                                 % at(5, 2)
    end

    connections
        connect(wind.y, rotor.wind);
        connect(motion.W, control.w);
        connect(control.pitch, rotor.pitch);
        connect(rotor.R, shaft.I, motion.R);
        connect(shaft.J, machine.R);
        connect(rotor.C, machine.C, motion.C, tower.W);
        connect(machine.p, heater.p);
        connect(machine.n, heater.n, ground.V);
    end
end
```

After 60 s, `shaft.w` is 27.2 rad/s and `rotor.power` is 5.56e3 W and `heater.v` is 245 V.

## Supercapacitor after a quick charge

![Parts and connections](diagrams/examples.supercapacitor_at_rest.svg)

```scape
component supercapacitor_at_rest
    % Supercapacitor after a quick charge
    % A cell was charged to 2.5 V within seconds. Nobody uses it, yet its voltage falls within a quarter of an hour, because charge
    % moves deep into its pores.
    %
    % The charge 280 F * 2.5 V + 17.5 F/V * (2.5 V)^2 = 809 C stays, apart from the small leakage. It belongs to both branches in the end,
    % (280 F + 30 F) v + 17.5 F/V * v^2 = 809 C at v = 2.31 V.
    %

    components
        cell = energy.storage.supercapacitor(v_1.value = {2.5, 'V'});       % at(1, 1)
        meter = foundation.electrical.elements.resistor(R = {1e6, 'Ohm'});  % at(2, 1)
        ground = foundation.electrical.elements.reference;                  % at(1, 2)
    end

    connections
        connect(cell.p, meter.p);
        connect(cell.n, meter.n, ground.V);
    end
end
```

After 1000 s, `cell.v` is 2.31 V.
