<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# Examples

## Cells of an arm with and without balance

![Parts and connections](diagrams/examples.balance_of_cells.svg)

```scape
import foundation.electrical.sources.controlled_current;
import foundation.thermal.sources.constant_temperature;
import electrical.converters.*;

component balance_of_cells
    % Cells of an arm with and without balance
    % The same current flows through three arms of five cells, which start between 1850 V and
    % 2150 V. It is 50 A + 150 A cos(w t), and the share of inserted cells is
    % (1 - 2/3 cos(w t))/2, so that the arms take no power in the mean. Sorting brings the cells
    % together until they differ by less than 200 A/(2 kHz * 3 mF) = 33 V. Cells that are always
    % inserted in the same order drift apart. The average has no single cells. The sum of their
    % voltages is the same in all three arms, at the end of a period that of the start.
    %
    components
        current = foundation.signal.sources.sine(amp = {150, 'A'}, offset = {50, 'A'}, frequency = {50, 'Hz'}, shift = pi / 2);
        share = foundation.signal.sources.sine(amp = 1 / 3, offset = 0.5, frequency = {50, 'Hz'}, shift = -pi / 2);
        source = controlled_current;
        average = averaged_cell_arm(N = 5, V_start = {2, 'kV'});
        sorted = switching_cell_arm(N = 5, v_cell.value = {[1850, 1925, 2000, 2075, 2150], 'V'});
        fixed = switching_cell_arm(N = 5, balance = cell_balance.fixed, v_cell.value = {[1850, 1925, 2000, 2075, 2150], 'V'});
        housing = constant_temperature(T0 = {25, 'degC'});
    end
    variables
        difference = {0, 'V'};  % Between the highest and the lowest cell with sorting
        drift = {0, 'V'};       % The same without sorting
    end
    connections
        connect(current.y, source.iT);
        connect(share.y, average.d, sorted.d, fixed.d);
        connect(source.n, average.p);
        connect(average.n, sorted.p);
        connect(sorted.n, fixed.p);
        connect(fixed.n, source.p, *);
        connect(average.H, sorted.H, fixed.H, housing.B);
        connect(housing.A, *);
    end
    equations
        difference == max(sorted.v_cell) - min(sorted.v_cell);
        drift == max(fixed.v_cell) - min(fixed.v_cell);
    end
end
```

After 40 ms, `average.v_sum` is 10.00 kV and `sorted.v_sum` is 10.0 kV and `difference` is 12 V and `drift` is 0.8 kV.

## Buck converter with the temperature of its chips

![Parts and connections](diagrams/examples.buck_converter.svg)

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sources.dc_voltage;
import foundation.thermal.sources.constant_temperature;

component buck_converter
    % Buck converter with the temperature of its chips
    % The average model of a half bridge gives half of 600 V to a load, less the voltages
    % of its devices. Its losses heat the chips, which changes the losses. By hand, both
    % settle at 413 W and 89.5 degC, and 98.6 % of the 30.1 kW from the source reach the load.
    %
    components
        source = dc_voltage(v0 = {600, 'V'});
        share = foundation.signal.sources.constant(c = 0.5);
        bridge = electrical.converters.averaged_half_bridge(f_sw = {10, 'kHz'});
        l = inductor(l = {0.5, 'mH'}, i_L = {value = {99, 'A'}, priority = priority.high});
        r = resistor(R = {3, 'Ohm'});
        layers = electrical.thermal.cauer_network(T_start = {40, 'degC'});
        housing = constant_temperature(T0 = {40, 'degC'});
    end
    connections
        connect(share.y, bridge.d);
        connect(source.p, bridge.p);
        connect(bridge.a, l.p);
        connect(l.n, r.p);
        connect(source.n, bridge.n, r.n, *);
        connect(bridge.H, layers.A);
        connect(layers.B, housing.B);
        connect(housing.A, *);
    end
end
```

After 5 s, `l.i_L` is 99.5 A and `bridge.loss` is 413 W and `bridge.H.T` is 89.5 degC and `source.i` is -50.2 A.

## Charger that also takes power back from a battery

![Parts and connections](diagrams/examples.charger_in_both_directions.svg)

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sources.dc_voltage;
import foundation.thermal.sources.constant_temperature;

component charger_in_both_directions
    % Charger that also takes power back from a battery
    % A dual active bridge between a line of 400 V and a battery of 350 V. At first its
    % shift of 0.25 charges the battery with 400 V*0.25*0.75/(2*50 kHz*30 uH) = 25 A. After
    % 1 ms the shift is -0.25, and nearly the same current flows back. The current of the
    % transformer has corners at 37.5 A and 25 A, so its effective value is 28.9 A, and
    % the resistance makes 50 mOhm*(28.9 A)^2 = 41.7 W of heat. To see every pulse, put
    % switching_dual_active_bridge in the place of the converter.
    %
    components
        line = dc_voltage(v0 = {400, 'V'});
        share = foundation.signal.sources.step(before = 0.25, after = -0.25, t_step = {1, 'ms'});
        converter = electrical.converters.averaged_dual_active_bridge;
        battery = dc_voltage(v0 = {350, 'V'});
        housing = constant_temperature(T0 = {25, 'degC'});
    end
    connections
        connect(share.y, converter.d);
        connect(line.p, converter.p);
        connect(line.n, converter.n, *);
        connect(converter.o, battery.p);
        connect(converter.m, battery.n, *);
        connect(converter.H, housing.B);
        connect(housing.A, *);
    end
end
```

After 2 ms, `converter.i_2` is -25.0 A and `converter.loss` is 41.7 W.

## Chopper with one switch

![Parts and connections](diagrams/examples.chopper.svg)

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sources.dc_voltage;
import foundation.thermal.sources.constant_temperature;

component chopper
    % Chopper with one switch
    % An IGBT and a diode supply a load of 4 Ohm from 600 V. The switch conducts for 0.4
    % of the time. In the middle of a pulse the current is close to its mean value,
    % (0.4 (600 V - V_switch) - 0.6 V_diode)/4 Ohm = 59.7 A.
    %
    components
        source = dc_voltage(v0 = {600, 'V'});
        pulses = foundation.signal.sources.pulse_train(t_width = {80, 'us'}, t_period = {200, 'us'});
        t = electrical.semiconductors.igbt;
        d = electrical.semiconductors.diode;
        l = inductor(l = {5, 'mH'}, i_L = {value = {59, 'A'}, priority = priority.high});
        r = resistor(R = {4, 'Ohm'});
        housing = constant_temperature(T0 = {25, 'degC'});
    end
    connections
        connect(pulses.y, t.g);
        connect(source.p, t.p);
        connect(t.n, d.n, l.p);
        connect(l.n, r.p);
        connect(source.n, d.p, r.n, *);
        connect(t.H, d.H, housing.B);
        connect(housing.A, *);
    end
end
```

After 10.04 ms, `l.i_L` is 60 A.

## A diode that heats itself

![Parts and connections](diagrams/examples.diode_on_a_heat_sink.svg)

```scape
import foundation.electrical.sources.dc_current;
import foundation.thermal.sources.constant_temperature;

component diode_on_a_heat_sink
    % A diode that heats itself
    % 75 A flow through a diode whose case is held at 40 degC. The forward voltage
    % depends on the temperature of the chip, and this on the voltage: 0.12 K/W times
    % 75 A times 1.298 V are 11.7 K.
    %
    components
        source = dc_current(i0 = {75, 'A'});
        d = electrical.semiconductors.diode;
        path = electrical.thermal.foster_network;
        housing = constant_temperature(T0 = {40, 'degC'});
    end
    connections
        connect(source.n, d.p);
        connect(d.n, source.p, *);
        connect(d.H, path.A);
        connect(path.B, housing.B);
        connect(housing.A, *);
    end
end
```

After 3 s, `d.v` is 1.298 V and `d.H.T` is 51.7 degC.

## Synchronous generator that gets a load

![Parts and connections](diagrams/examples.generator_with_load.svg)

```scape
import foundation.electrical.sources.dc_voltage;
import foundation.electrical.elements.three_phase_star_load;
import foundation.mechanical.sources.constant_angular_velocity;

component generator_with_load
    % Synchronous generator that gets a load
    % The field current of 20 A gives 400 V without load. At 50 ms a breaker connects 0.32 Ohm
    % to each phase. With the reactances of the two axes, X_d = 0.384 Ohm and X_q = 0.224 Ohm,
    % the voltage falls to 264 V in the end, unless somebody raises the field.
    %
    % The voltage of the field is R_f 20 A. The datasheet has R_f only indirectly:
    % k^2 (L_ad + L_F)/T_d01 in the terms of the reference page.
    %
    parameters(Access = private)
        L_base = {0.16, 'Ohm'} / {100 * pi, 'rad/s'};
        L_ad = 2.32 * L_base;
        L_F = 2.32 * 0.12 / 2.2 * L_base;
        k = {400, 'V'} / ({100 * pi, 'rad/s'} * L_ad * {20, 'A'});
        T_field = {0.3, 's'};
    end
    components
        drive = constant_angular_velocity(w0 = {50 * pi, 'rad/s'});
        field = dc_voltage(v0 = k^2 * (L_ad + L_F) / T_field * {20, 'A'});
        machine = electrical.machines.synchronous(T_d01 = T_field, w_rotor.value = {50 * pi, 'rad/s'}, ...
            i_f = {value = {20, 'A'}, priority = priority.high}, psi_F.priority = priority.none, ...
            i_D = {value = {0, 'A'}, priority = priority.high}, psi_D.priority = priority.none);
        closing = foundation.signal.sources.step(t_step = {50, 'ms'});
        switch_1 = electrical.networks.breaker;
        meter = electrical.networks.power_meter;
        load = three_phase_star_load(R = {0.32, 'Ohm'});
    end
    connections
        connect(drive.R, machine.R);
        connect(drive.C, machine.C, *);
        connect(field.p, machine.f);
        connect(field.n, machine.g, *);
        connect(closing.y, switch_1.closed);
        connect(machine.s, switch_1.p);
        connect(switch_1.n, meter.p);
        connect(meter.n, load.p);
        connect(load.n, *);
    end
end
```

After 2 s, `machine.i_f` is 20.0 A and `meter.A` is 477 A.

## Generator with magnets and three resistors

![Parts and connections](diagrams/examples.generator_with_magnets.svg)

```scape
import foundation.mechanical.sources.constant_angular_velocity;
import foundation.electrical.elements.three_phase_star_load;

component generator_with_magnets
    % Generator with magnets and three resistors
    % At 200 rad/s and two pairs of poles, magnets of 0.1 Wb give a peak of 40 V in each phase.
    % The windings have 0.5 Ohm and a reactance of 1.6 Ohm, the load 4.5 Ohm.
    %
    % The machine starts with the speed of its drive. Without this, its own start with 0 rad/s
    % would contradict the drive.
    %
    components
        drive = constant_angular_velocity(w0 = {200, 'rad/s'});
        machine = electrical.machines.permanent_magnet_synchronous(w_rotor.value = {200, 'rad/s'});
        meter = electrical.networks.power_meter;
        load = three_phase_star_load(R = {4.5, 'Ohm'});
    end
    connections
        connect(drive.R, machine.R);
        connect(drive.C, machine.C, *);
        connect(machine.s, meter.p);
        connect(meter.n, load.p);
        connect(load.n, *);
    end
end
```

After 0.1 s, `meter.A` is 5.388 A and `meter.V` is 41.99 V.

## Load flow of the IEEE network with 14 buses

![Parts and connections](diagrams/examples.ieee_14_bus.svg)

```scape
import electrical.networks.*;

component ieee_14_bus
    % Load flow of the IEEE network with 14 buses
    % A known test network of five generators, 17 lines and three transformers. The
    % powers of all loads and generators are given, and the voltages of the buses with
    % generators. The network finds the voltages and angles of the others.
    %
    % Data: IEEE 14 Bus Test Case of the Power Systems Test Case Archive, copyright
    % 1999 by R. D. Christie, University of Washington, licensed under CC BY 4.0
    % (https://creativecommons.org/licenses/by/4.0/). The archive has values relative
    % to 100 MV A; the nominal voltages of 132, 33 and 11 kV and the values for unequal
    % phases are our own. The expected voltages and angles are those of the archive.
    %
    parameters(Access = private)
        Z_132 = {132^2 / 100, 'Ohm/km'};  % Base of the impedances at 132 kV
        Z_33 = {33^2 / 100, 'Ohm/km'};    % Base of the impedances at 33 kV
    end

    nodes(Access = private)
        b1 = foundation.electrical.three_phase;   % Bus 1, 132 kV
        b2 = foundation.electrical.three_phase;   % Bus 2, 132 kV
        b3 = foundation.electrical.three_phase;   % Bus 3, 132 kV
        b4 = foundation.electrical.three_phase;   % Bus 4, 132 kV
        b5 = foundation.electrical.three_phase;   % Bus 5, 132 kV
        b6 = foundation.electrical.three_phase;   % Bus 6, 33 kV
        b7 = foundation.electrical.three_phase;   % Bus 7, 33 kV
        b8 = foundation.electrical.three_phase;   % Bus 8, 11 kV
        b9 = foundation.electrical.three_phase;   % Bus 9, 33 kV
        b10 = foundation.electrical.three_phase;  % Bus 10, 33 kV
        b11 = foundation.electrical.three_phase;  % Bus 11, 33 kV
        b12 = foundation.electrical.three_phase;  % Bus 12, 33 kV
        b13 = foundation.electrical.three_phase;  % Bus 13, 33 kV
        b14 = foundation.electrical.three_phase;  % Bus 14, 33 kV
    end

    outputs
        V = zeros(1, 14);               % Voltages of the buses, relative to the nominal ones
        angle = {zeros(1, 14), 'deg'};  % Angles ahead of bus 1
    end

    components
        slack = foundation.electrical.sources.three_phase_voltage(amp = {1.06 * sqrt(2 / 3) * 132, 'kV'}, frequency = {60, 'Hz'});           % Generator at bus 1, which balances the powers
        source_2 = electrical.networks.droop_source(P = {40, 'MW'}, S_n = {100, 'MVA'}, V_n = {1.045 * 132, 'kV'}, frequency = {60, 'Hz'});  % Generator at bus 2
        source_3 = electrical.networks.droop_source(P = {0, 'MW'}, S_n = {100, 'MVA'}, V_n = {1.01 * 132, 'kV'}, frequency = {60, 'Hz'});    % Synchronous condenser at bus 3
        source_6 = electrical.networks.droop_source(P = {0, 'MW'}, S_n = {100, 'MVA'}, V_n = {1.07 * 33, 'kV'}, frequency = {60, 'Hz'});     % Synchronous condenser at bus 6
        source_8 = electrical.networks.droop_source(P = {0, 'MW'}, S_n = {100, 'MVA'}, V_n = {1.09 * 11, 'kV'}, frequency = {60, 'Hz'});     % Synchronous condenser at bus 8
        load_2 = electrical.networks.power_load(P = {21.7, 'MW'}, Q = {12.7, 'Mvar'}, V_n = {132, 'kV'}, V_min = {92.4, 'kV'});
        load_3 = electrical.networks.power_load(P = {94.2, 'MW'}, Q = {19.0, 'Mvar'}, V_n = {132, 'kV'}, V_min = {92.4, 'kV'});
        load_4 = electrical.networks.power_load(P = {47.8, 'MW'}, Q = {-3.9, 'Mvar'}, V_n = {132, 'kV'}, V_min = {92.4, 'kV'});
        load_5 = electrical.networks.power_load(P = {7.6, 'MW'}, Q = {1.6, 'Mvar'}, V_n = {132, 'kV'}, V_min = {92.4, 'kV'});
        load_6 = electrical.networks.power_load(P = {11.2, 'MW'}, Q = {7.5, 'Mvar'}, V_n = {33, 'kV'}, V_min = {23.1, 'kV'});
        load_9 = electrical.networks.power_load(P = {29.5, 'MW'}, Q = {16.6, 'Mvar'}, V_n = {33, 'kV'}, V_min = {23.1, 'kV'});
        load_10 = electrical.networks.power_load(P = {9.0, 'MW'}, Q = {5.8, 'Mvar'}, V_n = {33, 'kV'}, V_min = {23.1, 'kV'});
        load_11 = electrical.networks.power_load(P = {3.5, 'MW'}, Q = {1.8, 'Mvar'}, V_n = {33, 'kV'}, V_min = {23.1, 'kV'});
        load_12 = electrical.networks.power_load(P = {6.1, 'MW'}, Q = {1.6, 'Mvar'}, V_n = {33, 'kV'}, V_min = {23.1, 'kV'});
        load_13 = electrical.networks.power_load(P = {13.5, 'MW'}, Q = {5.8, 'Mvar'}, V_n = {33, 'kV'}, V_min = {23.1, 'kV'});
        load_14 = electrical.networks.power_load(P = {14.9, 'MW'}, Q = {5.0, 'Mvar'}, V_n = {33, 'kV'}, V_min = {23.1, 'kV'});
        shunt_9 = electrical.networks.impedance_load(P = {0, 'W'}, Q = {-19, 'Mvar'}, V_n = {33, 'kV'}, frequency = {60, 'Hz'});  % Capacitors at bus 9
        line_1_2 = electrical.networks.line(len = {1, 'km'}, frequency = {60, 'Hz'}, R = 0.01938 * Z_132, X = 0.05917 * Z_132, B = 0.0528 / Z_132 / {1, 'km^2'}, R_0 = 3 * 0.01938 * Z_132, X_0 = 3 * 0.05917 * Z_132, B_0 = 0.6 * 0.0528 / Z_132 / {1, 'km^2'});
        line_1_5 = electrical.networks.line(len = {1, 'km'}, frequency = {60, 'Hz'}, R = 0.05403 * Z_132, X = 0.22304 * Z_132, B = 0.0492 / Z_132 / {1, 'km^2'}, R_0 = 3 * 0.05403 * Z_132, X_0 = 3 * 0.22304 * Z_132, B_0 = 0.6 * 0.0492 / Z_132 / {1, 'km^2'});
        line_2_3 = electrical.networks.line(len = {1, 'km'}, frequency = {60, 'Hz'}, R = 0.04699 * Z_132, X = 0.19797 * Z_132, B = 0.0438 / Z_132 / {1, 'km^2'}, R_0 = 3 * 0.04699 * Z_132, X_0 = 3 * 0.19797 * Z_132, B_0 = 0.6 * 0.0438 / Z_132 / {1, 'km^2'});
        line_2_4 = electrical.networks.line(len = {1, 'km'}, frequency = {60, 'Hz'}, R = 0.05811 * Z_132, X = 0.17632 * Z_132, B = 0.034 / Z_132 / {1, 'km^2'}, R_0 = 3 * 0.05811 * Z_132, X_0 = 3 * 0.17632 * Z_132, B_0 = 0.6 * 0.034 / Z_132 / {1, 'km^2'});
        line_2_5 = electrical.networks.line(len = {1, 'km'}, frequency = {60, 'Hz'}, R = 0.05695 * Z_132, X = 0.17388 * Z_132, B = 0.0346 / Z_132 / {1, 'km^2'}, R_0 = 3 * 0.05695 * Z_132, X_0 = 3 * 0.17388 * Z_132, B_0 = 0.6 * 0.0346 / Z_132 / {1, 'km^2'});
        line_3_4 = electrical.networks.line(len = {1, 'km'}, frequency = {60, 'Hz'}, R = 0.06701 * Z_132, X = 0.17103 * Z_132, B = 0.0128 / Z_132 / {1, 'km^2'}, R_0 = 3 * 0.06701 * Z_132, X_0 = 3 * 0.17103 * Z_132, B_0 = 0.6 * 0.0128 / Z_132 / {1, 'km^2'});
        line_4_5 = electrical.networks.line(len = {1, 'km'}, frequency = {60, 'Hz'}, R = 0.01335 * Z_132, X = 0.04211 * Z_132, B = 0 / Z_132 / {1, 'km^2'}, R_0 = 3 * 0.01335 * Z_132, X_0 = 3 * 0.04211 * Z_132, B_0 = 0.6 * 0 / Z_132 / {1, 'km^2'});
        transformer_4_7 = electrical.networks.transformer(S_n = {100, 'MVA'}, V_1 = {132, 'kV'}, V_2 = {33, 'kV'}, frequency = {60, 'Hz'}, r_k = 0, x_k = 0.20912, p_0 = 0, i_0 = 0, tap = 0.978, connection_1 = winding.star, connection_2 = winding.star);
        transformer_4_9 = electrical.networks.transformer(S_n = {100, 'MVA'}, V_1 = {132, 'kV'}, V_2 = {33, 'kV'}, frequency = {60, 'Hz'}, r_k = 0, x_k = 0.55618, p_0 = 0, i_0 = 0, tap = 0.969, connection_1 = winding.star, connection_2 = winding.star);
        transformer_5_6 = electrical.networks.transformer(S_n = {100, 'MVA'}, V_1 = {132, 'kV'}, V_2 = {33, 'kV'}, frequency = {60, 'Hz'}, r_k = 0, x_k = 0.25202, p_0 = 0, i_0 = 0, tap = 0.932, connection_1 = winding.star, connection_2 = winding.star);
        line_6_11 = electrical.networks.line(len = {1, 'km'}, frequency = {60, 'Hz'}, R = 0.09498 * Z_33, X = 0.1989 * Z_33, B = 0 / Z_33 / {1, 'km^2'}, R_0 = 3 * 0.09498 * Z_33, X_0 = 3 * 0.1989 * Z_33, B_0 = 0.6 * 0 / Z_33 / {1, 'km^2'});
        line_6_12 = electrical.networks.line(len = {1, 'km'}, frequency = {60, 'Hz'}, R = 0.12291 * Z_33, X = 0.25581 * Z_33, B = 0 / Z_33 / {1, 'km^2'}, R_0 = 3 * 0.12291 * Z_33, X_0 = 3 * 0.25581 * Z_33, B_0 = 0.6 * 0 / Z_33 / {1, 'km^2'});
        line_6_13 = electrical.networks.line(len = {1, 'km'}, frequency = {60, 'Hz'}, R = 0.06615 * Z_33, X = 0.13027 * Z_33, B = 0 / Z_33 / {1, 'km^2'}, R_0 = 3 * 0.06615 * Z_33, X_0 = 3 * 0.13027 * Z_33, B_0 = 0.6 * 0 / Z_33 / {1, 'km^2'});
        transformer_7_8 = electrical.networks.transformer(S_n = {100, 'MVA'}, V_1 = {33, 'kV'}, V_2 = {11, 'kV'}, frequency = {60, 'Hz'}, r_k = 0, x_k = 0.17615, p_0 = 0, i_0 = 0, tap = 1, connection_1 = winding.star, connection_2 = winding.star);
        line_7_9 = electrical.networks.line(len = {1, 'km'}, frequency = {60, 'Hz'}, R = 0 * Z_33, X = 0.11001 * Z_33, B = 0 / Z_33 / {1, 'km^2'}, R_0 = 3 * 0 * Z_33, X_0 = 3 * 0.11001 * Z_33, B_0 = 0.6 * 0 / Z_33 / {1, 'km^2'});
        line_9_10 = electrical.networks.line(len = {1, 'km'}, frequency = {60, 'Hz'}, R = 0.03181 * Z_33, X = 0.0845 * Z_33, B = 0 / Z_33 / {1, 'km^2'}, R_0 = 3 * 0.03181 * Z_33, X_0 = 3 * 0.0845 * Z_33, B_0 = 0.6 * 0 / Z_33 / {1, 'km^2'});
        line_9_14 = electrical.networks.line(len = {1, 'km'}, frequency = {60, 'Hz'}, R = 0.12711 * Z_33, X = 0.27038 * Z_33, B = 0 / Z_33 / {1, 'km^2'}, R_0 = 3 * 0.12711 * Z_33, X_0 = 3 * 0.27038 * Z_33, B_0 = 0.6 * 0 / Z_33 / {1, 'km^2'});
        line_10_11 = electrical.networks.line(len = {1, 'km'}, frequency = {60, 'Hz'}, R = 0.08205 * Z_33, X = 0.19207 * Z_33, B = 0 / Z_33 / {1, 'km^2'}, R_0 = 3 * 0.08205 * Z_33, X_0 = 3 * 0.19207 * Z_33, B_0 = 0.6 * 0 / Z_33 / {1, 'km^2'});
        line_12_13 = electrical.networks.line(len = {1, 'km'}, frequency = {60, 'Hz'}, R = 0.22092 * Z_33, X = 0.19988 * Z_33, B = 0 / Z_33 / {1, 'km^2'}, R_0 = 3 * 0.22092 * Z_33, X_0 = 3 * 0.19988 * Z_33, B_0 = 0.6 * 0 / Z_33 / {1, 'km^2'});
        line_13_14 = electrical.networks.line(len = {1, 'km'}, frequency = {60, 'Hz'}, R = 0.17093 * Z_33, X = 0.34802 * Z_33, B = 0 / Z_33 / {1, 'km^2'}, R_0 = 3 * 0.17093 * Z_33, X_0 = 3 * 0.34802 * Z_33, B_0 = 0.6 * 0 / Z_33 / {1, 'km^2'});
    end

    connections
        connect(b1, slack.p, line_1_2.p, line_1_5.p);
        connect(b2, source_2.p, load_2.p, line_1_2.n, line_2_3.p, line_2_4.p, line_2_5.p);
        connect(b3, source_3.p, load_3.p, line_2_3.n, line_3_4.p);
        connect(b4, load_4.p, line_2_4.n, line_3_4.n, line_4_5.p, transformer_4_7.p, transformer_4_9.p);
        connect(b5, load_5.p, line_1_5.n, line_2_5.n, line_4_5.n, transformer_5_6.p);
        connect(b6, source_6.p, load_6.p, transformer_5_6.s, line_6_11.p, line_6_12.p, line_6_13.p);
        connect(b7, transformer_4_7.s, transformer_7_8.p, line_7_9.p);
        connect(b8, source_8.p, transformer_7_8.s);
        connect(b9, load_9.p, shunt_9.p, transformer_4_9.s, line_7_9.n, line_9_10.p, line_9_14.p);
        connect(b10, load_10.p, line_9_10.n, line_10_11.p);
        connect(b11, load_11.p, line_6_11.n, line_10_11.n);
        connect(b12, load_12.p, line_6_12.n, line_12_13.p);
        connect(b13, load_13.p, line_6_13.n, line_12_13.n, line_13_14.p);
        connect(b14, load_14.p, line_9_14.n, line_13_14.n);
        connect(slack.n, source_2.n, source_3.n, source_6.n, source_8.n, ...
            shunt_9.n, transformer_4_7.n1, transformer_4_7.n2, ...
            transformer_4_9.n1, transformer_4_9.n2, transformer_5_6.n1, ...
            transformer_5_6.n2, transformer_7_8.n1, transformer_7_8.n2, *);
    end

    equations
        V(1) == electrical.networks.effective(b1.V) / {132, 'kV'};
        angle(1) == electrical.networks.ahead(b1.V, b1.V);
        V(2) == electrical.networks.effective(b2.V) / {132, 'kV'};
        angle(2) == electrical.networks.ahead(b2.V, b1.V);
        V(3) == electrical.networks.effective(b3.V) / {132, 'kV'};
        angle(3) == electrical.networks.ahead(b3.V, b1.V);
        V(4) == electrical.networks.effective(b4.V) / {132, 'kV'};
        angle(4) == electrical.networks.ahead(b4.V, b1.V);
        V(5) == electrical.networks.effective(b5.V) / {132, 'kV'};
        angle(5) == electrical.networks.ahead(b5.V, b1.V);
        V(6) == electrical.networks.effective(b6.V) / {33, 'kV'};
        angle(6) == electrical.networks.ahead(b6.V, b1.V);
        V(7) == electrical.networks.effective(b7.V) / {33, 'kV'};
        angle(7) == electrical.networks.ahead(b7.V, b1.V);
        V(8) == electrical.networks.effective(b8.V) / {11, 'kV'};
        angle(8) == electrical.networks.ahead(b8.V, b1.V);
        V(9) == electrical.networks.effective(b9.V) / {33, 'kV'};
        angle(9) == electrical.networks.ahead(b9.V, b1.V);
        V(10) == electrical.networks.effective(b10.V) / {33, 'kV'};
        angle(10) == electrical.networks.ahead(b10.V, b1.V);
        V(11) == electrical.networks.effective(b11.V) / {33, 'kV'};
        angle(11) == electrical.networks.ahead(b11.V, b1.V);
        V(12) == electrical.networks.effective(b12.V) / {33, 'kV'};
        angle(12) == electrical.networks.ahead(b12.V, b1.V);
        V(13) == electrical.networks.effective(b13.V) / {33, 'kV'};
        angle(13) == electrical.networks.ahead(b13.V, b1.V);
        V(14) == electrical.networks.effective(b14.V) / {33, 'kV'};
        angle(14) == electrical.networks.ahead(b14.V, b1.V);
    end
end
```

After 0.5 s, `V(9)` is 1.056 and `V(14)` is 1.036 and `angle(9)` is -14.9 deg and `angle(13)` is -15.2 deg.

## Induction machine at an inverter

![Parts and connections](diagrams/examples.inverter_and_induction_machine.svg)

```scape
import foundation.electrical.sources.dc_voltage;
import foundation.mechanical.sources.constant_torque;
import foundation.thermal.sources.constant_temperature;

component inverter_and_induction_machine
    % Induction machine at an inverter
    % An inverter without losses makes 400 V between phases from 700 V. The machine is braked
    % with 25 N*m. In its equivalent circuit this torque belongs to a slip of 3.99 %, with
    % 7.46 A in each phase and 4.16 kW from the inverter.
    %
    components
        source = dc_voltage(v0 = {700, 'V'});
        signal = electrical.signals.three_phase_sine(amp = 400 * sqrt(2 / 3) / 350);
        inverter = electrical.converters.two_level(model = electrical.converters.fidelity.averaged, ...
            V_switch = {zeros(6, 2), 'V'}, V_diode = {zeros(6, 2), 'V'}, E_on = {zeros(6, 2), 'J'}, E_off = {zeros(6, 2), 'J'}, E_rec = {zeros(6, 2), 'J'});
        meter = electrical.networks.power_meter;
        machine = electrical.machines.induction(J = {0.02, 'kg*m^2'});
        brake = constant_torque(t0 = {-25, 'N*m'});
        housing = constant_temperature(T0 = {25, 'degC'});
    end
    connections
        connect(signal.y, inverter.u);
        connect(source.p, inverter.p);
        connect(source.n, inverter.n, *);
        connect(inverter.a, meter.p);
        connect(meter.n, machine.s);
        connect(machine.R, brake.R);
        connect(machine.C, brake.C, *);
        connect(inverter.H, housing.B);
        connect(housing.A, *);
    end
end
```

After 1 s, `meter.V` is 400 V and `meter.A` is 7.46 A and `meter.P` is 4.16 kW and `machine.w` is 150.8 rad/s.

## Modular multilevel inverter with a load

![Parts and connections](diagrams/examples.modular_multilevel_inverter.svg)

```scape
import foundation.electrical.sources.dc_voltage;
import foundation.electrical.elements.three_phase_star_load;
import foundation.thermal.sources.constant_temperature;

component modular_multilevel_inverter
    % Modular multilevel inverter with a load
    % Six arms of ten cells make three phases with 11 levels from 10 kV. A signal of 0.9 gives a
    % peak of about 4.5 kV. Besides the load of 14 Ohm and 12 mH, half of the 8 mH and 0.54 Ohm of
    % an arm are in the way of the current: 4.5 kV/15.1 Ohm = 298 A. The ripple of the cells adds
    % about 1 %, so the meter shows an effective value of 213 A.
    %
    components
        top = dc_voltage(v0 = {5, 'kV'});
        bottom = dc_voltage(v0 = {5, 'kV'});
        signal = electrical.signals.three_phase_sine(amp = 0.9);
        inverter = electrical.converters.modular_multilevel(N = 10, R_arm = {0.5, 'Ohm'});
        meter = electrical.networks.power_meter;
        load = three_phase_star_load(R = {14, 'Ohm'}, L = {12, 'mH'});
        housing = constant_temperature(T0 = {25, 'degC'});
    end
    connections
        connect(signal.y, inverter.u);
        connect(top.p, inverter.p);
        connect(top.n, bottom.p, *);
        connect(bottom.n, inverter.n);
        connect(inverter.a, meter.p);
        connect(meter.n, load.p);
        connect(inverter.H, housing.B);
        connect(housing.A, *);
    end
end
```

After 60 ms, `meter.A` is 213 A.

## Direct-current motor at a full bridge

![Parts and connections](diagrams/examples.motor_drive.svg)

```scape
import foundation.electrical.sources.dc_voltage;
import foundation.mechanical.sources.constant_torque;
import foundation.thermal.sources.constant_temperature;

component motor_drive
    % Direct-current motor at a full bridge
    % The bridge gives half of 48 V to a motor that is braked with 0.3 N*m. Its switches are
    % MOSFETs of 5 mOhm. The tables show how to write this down: a voltage in proportion to
    % the current, in both directions. With i = 0.3 N*m/K, the speed is
    % (24 V - 0.51 Ohm i)/K.
    %
    parameters(Access = private)
        I_table = {[0, 10], 'A'};
        V_table = {[0, 0; 0.05, 0.05], 'V'};
        none = {[0, 0; 0, 0], 'J'};
    end
    components
        source = dc_voltage(v0 = {48, 'V'});
        share = foundation.signal.sources.constant(c = 0.5);
        bridge = electrical.converters.full_bridge(model = electrical.converters.fidelity.averaged, ...
            I_data = I_table, V_switch = V_table, V_diode = V_table, E_on = none, E_off = none, E_rec = none);
        motor = electrical.machines.dc_permanent_magnet(J = {1e-4, 'kg*m^2'});
        brake = constant_torque(t0 = {-0.3, 'N*m'});
        housing = constant_temperature(T0 = {25, 'degC'});
    end
    connections
        connect(share.y, bridge.u);
        connect(source.p, bridge.p);
        connect(source.n, bridge.n, *);
        connect(bridge.a, motor.p);
        connect(bridge.b, motor.n);
        connect(motor.R, brake.R);
        connect(motor.C, brake.C, *);
        connect(bridge.H, housing.B);
        connect(housing.A, *);
    end
end
```

After 0.2 s, `motor.i` is 4.29 A and `motor.w` is 311.6 rad/s.

## Pulses against single devices

![Parts and connections](diagrams/examples.pulses_and_averages.svg)

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sources.dc_voltage;
import foundation.thermal.sources.constant_temperature;

component pulses_and_averages
    % Pulses against single devices
    % Two half bridges get the same signal. The first has pulses without a dead time and
    % the second consists of single devices. Its dead time of 1 us costs
    % 600 V * 1 us * 5 kHz = 3 V, or 0.7 A in 4 Ohm. Both currents are read in the middle
    % of a pulse, close to their mean values of 59.7 A and 58.9 A.
    %
    components
        source = dc_voltage(v0 = {600, 'V'});
        share = foundation.signal.sources.constant(c = 0.4);
        pulsed = electrical.converters.switching_half_bridge(f_sw = {5, 'kHz'});
        single = electrical.converters.detailed_half_bridge(f_sw = {5, 'kHz'});
        l1 = inductor(l = {5, 'mH'}, i_L = {value = {59, 'A'}, priority = priority.high});
        r1 = resistor(R = {4, 'Ohm'});
        l2 = inductor(l = {5, 'mH'}, i_L = {value = {59, 'A'}, priority = priority.high});
        r2 = resistor(R = {4, 'Ohm'});
        housing = constant_temperature(T0 = {25, 'degC'});
    end
    connections
        connect(share.y, pulsed.d, single.d);
        connect(source.p, pulsed.p, single.p);
        connect(pulsed.a, l1.p);
        connect(l1.n, r1.p);
        connect(single.a, l2.p);
        connect(l2.n, r2.p);
        connect(source.n, pulsed.n, single.n, r1.n, r2.n, *);
        connect(pulsed.H, single.H, housing.B);
        connect(housing.A, *);
    end
end
```

After 10 ms, `l1.i_L` is 60 A and `l2.i_L` is 59 A.

## Resonant supply of 1 kW that starts gently

![Parts and connections](diagrams/examples.resonant_supply.svg)

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sources.dc_voltage;
import foundation.thermal.sources.constant_temperature;

component resonant_supply
    % Resonant supply of 1 kW that starts gently
    % The bridge begins with 250 kHz and comes down to its resonance of 99.47 kHz within
    % 1 ms, so that the empty capacitor at the output takes no very high current. At
    % the resonance the turns alone give 0.12*400 V = 48 V. The diodes take 1 V of it and
    % the resistances 0.2 V, so that 46.8 V are left on average, at any load of this
    % size. The ripple takes another 0.1 V at the end of the run.
    %
    components
        source = dc_voltage(v0 = {400, 'V'});
        frequency = foundation.signal.sources.ramp(slope = {-150.53e6, 'Hz/s'}, start = {250, 'kHz'}, t_stop = {1, 'ms'});
        converter = electrical.converters.llc_converter;
        load = resistor(R = {2.3, 'Ohm'});
        housing = constant_temperature(T0 = {25, 'degC'});
    end
    connections
        connect(frequency.y, converter.f);
        connect(source.p, converter.p);
        connect(source.n, converter.n, *);
        connect(converter.o, load.p);
        connect(converter.m, load.n, *);
        connect(converter.H, housing.B);
        connect(housing.A, *);
    end
end
```

After 3 ms, `load.v` is 46.7 V.

## Three phases seen from a rotor

![Parts and connections](diagrams/examples.rotor_frame.svg)

```scape
component rotor_frame
    % Three phases seen from a rotor
    % Three voltages with a peak of 100 V are 30 degrees ahead of the d axis of a rotor that
    % turns with them. In its frame they stand still, with a length of sqrt(3/2) 100 V. The
    % second transform gives the phases back.
    %
    variables
        difference = {0, 'V'};  % Of the first phase, after both transforms
    end
    components
        phases = electrical.signals.three_phase_sine(amp = {100, 'V'}, shift = {120, 'deg'});
        angle = foundation.signal.sources.ramp(slope = {100 * pi, 'rad/s'});
        there = electrical.signals.to_rotor_frame(like = {1, 'V'});
        back = electrical.signals.from_rotor_frame(like = {1, 'V'});
    end
    connections
        connect(phases.y, there.x);
        connect(angle.y, there.theta, back.theta);
        connect(there.y, back.y);
    end
    equations
        difference == back.x(1) - phases.y(1);
    end
end
```

After 12 ms, `there.y(1)` is 106.1 V and `there.y(2)` is 61.2 V and `there.y(3)` is 0.0 V and `difference` is 0.0 V.

## Short circuit at the end of a cable

![Parts and connections](diagrams/examples.short_circuit.svg)

```scape
component short_circuit
    % Short circuit at the end of a cable
    % A transformer of 400 kV A supplies 100 kW over 100 m of cable. At 0.1 s all phases are
    % connected to ground at the load. The impedances of transformer, cable and fault leave
    % only some thousand amperes, and the voltage at the transformer falls.
    %
    components
        supply = electrical.networks.grid(V_n = {20, 'kV'}, S_k = {500, 'MVA'});
        t = electrical.networks.transformer;
        meter = electrical.networks.power_meter;
        cable = electrical.networks.line(len = {0.1, 'km'}, R = {0.2, 'Ohm/km'}, X = {0.08, 'Ohm/km'}, B = {0, '1/(Ohm*km)'});
        load = electrical.networks.impedance_load(P = {100, 'kW'});
        short = electrical.networks.fault(t_start = {0.1, 's'}, duration = {1, 's'}, R_fault = {10, 'mOhm'});
    end
    connections
        connect(supply.p, t.p);
        connect(t.s, meter.p);
        connect(meter.n, cable.p);
        connect(cable.n, load.p, short.p);
        connect(supply.n, t.n2, load.n, *);
    end
end
```

After 0.4 s, `meter.A` is 5.53 kA and `meter.V` is 297 V.

## Motor with its field winding in parallel

![Parts and connections](diagrams/examples.shunt_motor.svg)

```scape
import foundation.electrical.sources.dc_voltage;
import foundation.mechanical.sources.constant_torque;

component shunt_motor
    % Motor with its field winding in parallel
    % Armature and field winding share a supply of 220 V. The field current of 1 A gives
    % 1.2 V for each radian per second. Against 20 N*m, the armature needs 16.7 A, so the
    % speed is (220 V - 16.7 A * 1 Ohm)/1.2 V*s.
    %
    components
        source = dc_voltage(v0 = {220, 'V'});
        motor = electrical.machines.dc_wound(i_f.value = {1, 'A'});
        brake = constant_torque(t0 = {-20, 'N*m'});
    end
    connections
        connect(source.p, motor.p, motor.f);
        connect(source.n, motor.n, motor.g, *);
        connect(motor.R, brake.R);
        connect(motor.C, brake.C, *);
    end
end
```

After 3 s, `motor.i` is 16.7 A and `motor.w` is 169.4 rad/s.

## Supply of 3 kW from 400 V to some 50 V, isolated

![Parts and connections](diagrams/examples.supply_with_shifted_phases.svg)

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sources.dc_voltage;
import foundation.thermal.sources.constant_temperature;

component supply_with_shifted_phases
    % Supply of 3 kW from 400 V to some 50 V, isolated
    % With a shift of 0.8, the turns of 5 to 1 would give 64 V. The leakage takes away
    % 4*0.2*65 A*10 uH*100 kHz/400 V = 0.13 of the shift, which is 10.4 V, the diodes
    % 1 V and the resistances 0.4 V, which leaves 52.2 V. While the current turns round it
    % is a little below its mean, because of its ripple, and this gives 0.1 V back.
    %
    components
        source = dc_voltage(v0 = {400, 'V'});
        share = foundation.signal.sources.constant(c = 0.8);
        bridge = electrical.converters.phase_shifted_full_bridge(i_o = {value = {60, 'A'}, priority = priority.high});
        store = capacitor(c = {200, 'uF'}, vc = {value = {50, 'V'}, priority = priority.high});
        load = resistor(R = {0.8, 'Ohm'});
        housing = constant_temperature(T0 = {25, 'degC'});
    end
    connections
        connect(share.y, bridge.d);
        connect(source.p, bridge.p);
        connect(source.n, bridge.n, *);
        connect(bridge.o, store.p, load.p);
        connect(bridge.m, store.n, load.n, *);
        connect(bridge.H, housing.B);
        connect(housing.A, *);
    end
end
```

After 2 ms, `load.v` is 52.3 V.

## Step-down converter with two MOSFETs

![Parts and connections](diagrams/examples.synchronous_buck.svg)

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sources.dc_voltage;
import foundation.thermal.sources.constant_temperature;

component synchronous_buck
    % Step-down converter with two MOSFETs
    % The lower MOSFET takes the current while the upper one is off, so no diode has to
    % carry it for long. The upper one begins 0.2 us late, which costs
    % 800 V * 0.2 us * 20 kHz = 3.2 V: the current is (200 V - 3.2 V)/(4 Ohm + 16 mOhm).
    %
    components
        source = dc_voltage(v0 = {800, 'V'});
        share = foundation.signal.sources.constant(c = 0.25);
        pulses = electrical.converters.pulse_generator(f_sw = {20, 'kHz'}, t_dead = {0.2, 'us'});
        upper = electrical.semiconductors.mosfet;
        lower = electrical.semiconductors.mosfet;
        l = inductor(l = {2, 'mH'}, i_L = {value = {49, 'A'}, priority = priority.high});
        r = resistor(R = {4, 'Ohm'});
        housing = constant_temperature(T0 = {25, 'degC'});
    end
    connections
        connect(share.y, pulses.d);
        connect(pulses.upper, upper.g);
        connect(pulses.lower, lower.g);
        connect(source.p, upper.p);
        connect(upper.n, lower.p, l.p);
        connect(l.n, r.p);
        connect(source.n, lower.n, r.n, *);
        connect(upper.H, lower.H, housing.B);
        connect(housing.A, *);
    end
end
```

After 5 ms, `l.i_L` is 49 A.

## Three-level inverter with a load

![Parts and connections](diagrams/examples.three_level_inverter.svg)

```scape
import foundation.electrical.sources.dc_voltage;
import foundation.electrical.elements.three_phase_star_load;
import foundation.thermal.sources.constant_temperature;

component three_level_inverter
    % Three-level inverter with a load
    % Without losses, a signal of 0.8 and two sources of 300 V give a peak of 240 V in each
    % phase. The load has 4 Ohm and, at 50 Hz, 2.51 Ohm of reactance.
    %
    components
        top = dc_voltage(v0 = {300, 'V'});
        bottom = dc_voltage(v0 = {300, 'V'});
        signal = electrical.signals.three_phase_sine(amp = 0.8);
        inverter = electrical.converters.three_level(model = electrical.converters.fidelity.averaged, ...
            V_switch = {zeros(6, 2), 'V'}, V_diode = {zeros(6, 2), 'V'}, E_on = {zeros(6, 2), 'J'}, E_off = {zeros(6, 2), 'J'}, E_rec = {zeros(6, 2), 'J'});
        meter = electrical.networks.power_meter;
        load = three_phase_star_load(R = {4, 'Ohm'}, L = {8, 'mH'});
        housing = constant_temperature(T0 = {25, 'degC'});
    end
    connections
        connect(signal.y, inverter.u);
        connect(top.p, inverter.p);
        connect(top.n, bottom.p, inverter.o, *);
        connect(bottom.n, inverter.n);
        connect(inverter.a, meter.p);
        connect(meter.n, load.p);
        connect(inverter.H, housing.B);
        connect(housing.A, *);
    end
end
```

After 0.1 s, `meter.A` is 35.92 A and `meter.P` is 15.49 kW.

## One phase of a three-level converter in three ways

![Parts and connections](diagrams/examples.three_level_legs.svg)

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sources.dc_voltage;
import foundation.thermal.sources.constant_temperature;
import electrical.converters.*;

component three_level_legs
    % One phase of a three-level converter in three ways
    % The average, pulses and single devices give half of 300 V to loads of 3 Ohm, less the
    % voltages of two devices in series. The dead time of the last one costs
    % 300 V * 1 us * 5 kHz = 1.5 V. The currents are read close to their mean values,
    % of which the last is 48.7 A.
    %
    components
        top = dc_voltage(v0 = {300, 'V'});
        bottom = dc_voltage(v0 = {300, 'V'});
        signal = foundation.signal.sources.constant(c = 0.5);
        average = averaged_three_level_leg(f_sw = {5, 'kHz'});
        pulsed = switching_three_level_leg(f_sw = {5, 'kHz'});
        single = detailed_three_level_leg(f_sw = {5, 'kHz'});
        l1 = inductor(l = {5, 'mH'}, i_L = {value = {49, 'A'}, priority = priority.high});
        l2 = inductor(l = {5, 'mH'}, i_L = {value = {49, 'A'}, priority = priority.high});
        l3 = inductor(l = {5, 'mH'}, i_L = {value = {49, 'A'}, priority = priority.high});
        r1 = resistor(R = {3, 'Ohm'});
        r2 = resistor(R = {3, 'Ohm'});
        r3 = resistor(R = {3, 'Ohm'});
        housing = constant_temperature(T0 = {25, 'degC'});
    end
    connections
        connect(signal.y, average.u, pulsed.u, single.u);
        connect(top.p, average.p, pulsed.p, single.p);
        connect(bottom.n, average.n, pulsed.n, single.n);
        connect(top.n, bottom.p, average.o, pulsed.o, single.o, r1.n, r2.n, r3.n, *);
        connect(average.a, l1.p);
        connect(pulsed.a, l2.p);
        connect(single.a, l3.p);
        connect(l1.n, r1.p);
        connect(l2.n, r2.p);
        connect(l3.n, r3.p);
        connect(average.H, pulsed.H, single.H, housing.B);
        connect(housing.A, *);
    end
end
```

After 10 ms, `l1.i_L` is 49.2 A and `l2.i_L` is 49 A and `l3.i_L` is 49 A.

## Rectifier with thyristors

![Parts and connections](diagrams/examples.thyristor_rectifier.svg)

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sources.three_phase_voltage;
import foundation.thermal.sources.constant_temperature;

component thyristor_rectifier
    % Rectifier with thyristors
    % Mains of 400 V behind 0.2 mH feed the winding of a magnet through a bridge that fires at
    % 45 degrees. Without losses the mean voltage is 3 sqrt(2)/pi 400 V cos(45 degrees) = 382 V.
    % The commutation costs 3 w L I/pi = 60 mOhm I, and the thyristors take 1.7 V + 2 mOhm I. With
    % the 2 Ohm of the winding, the current is 380.3 V/2.062 Ohm = 184.4 A on average.
    %
    components
        source = three_phase_voltage(amp = {326.6, 'V'});
        mains = electrical.networks.line(len = {1, 'km'}, R = {0, 'Ohm/km'}, R_0 = {0, 'Ohm/km'}, X = {0.0628, 'Ohm/km'}, B = {0, '1/(Ohm*km)'});
        angle = foundation.signal.sources.constant(c = {45, 'deg'});
        bridge = electrical.converters.thyristor_bridge(L_mains = {0.2, 'mH'});
        winding = inductor(l = {20, 'mH'}, i_L = {value = {0, 'A'}, priority = priority.high});
        copper = resistor(R = {2, 'Ohm'});
        meter = foundation.electrical.sensors.current;
        mean = foundation.signal.periodic_operators.average;
        housing = constant_temperature(T0 = {25, 'degC'});
    end
    connections
        connect(source.p, mains.p);
        connect(source.n, *);
        connect(mains.n, bridge.a);
        connect(angle.y, bridge.alpha);
        connect(bridge.p, meter.p);
        connect(meter.I, mean.I);
        connect(meter.n, winding.p);
        connect(winding.n, copper.p);
        connect(copper.n, bridge.n);
        connect(bridge.H, housing.B);
        connect(housing.A, *);
    end
end
```

After 0.1 s, `mean.O` is 184.5 A.

## Inverter with twelve pulses

![Parts and connections](diagrams/examples.twelve_pulse_inverter.svg)

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sources.*;
import foundation.thermal.sources.constant_temperature;

component twelve_pulse_inverter
    % Inverter with twelve pulses
    % A source of 925 V feeds mains of 10 kV through two thyristor bridges in series. At 140
    % degrees their mean voltage is 2 * 3 sqrt(2)/pi 400 V cos(140 degrees) = -828 V, so the
    % current flows against it. Of the 97.4 V that are left, four thyristors take 3.4 V. The
    % other 94 V drive the current through 0.5 Ohm, 92 mOhm for the commutation, 32 mOhm of
    % the transformers and 4 mOhm of the thyristors: 94 V/0.628 Ohm = 149.7 A.
    %
    components
        mains = three_phase_voltage(amp = {8165, 'V'});
        angle = foundation.signal.sources.constant(c = {140, 'deg'});
        bridge = electrical.converters.twelve_pulse_bridge;
        source = dc_voltage(v0 = {925, 'V'});
        coil = inductor(l = {10, 'mH'}, i_L = {value = {0, 'A'}, priority = priority.high});
        way = resistor(R = {0.5, 'Ohm'});
        meter = foundation.electrical.sensors.current;
        mean = foundation.signal.periodic_operators.average;
        housing = constant_temperature(T0 = {25, 'degC'});
    end
    connections
        connect(mains.p, bridge.a);
        connect(mains.n, source.n, *);
        connect(angle.y, bridge.alpha);
        connect(bridge.p, meter.p);
        connect(meter.I, mean.I);
        connect(meter.n, coil.p);
        connect(coil.n, way.p);
        connect(way.n, source.n);
        connect(source.p, bridge.n);
        connect(bridge.H, housing.B);
        connect(housing.A, *);
    end
end
```

After 0.14 s, `mean.O` is 150 A.
