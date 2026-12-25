<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# Examples

## A stop that charges the battery

![Parts and connections](diagrams/examples.braking.svg)

```scape
import foundation.thermal.sources.constant_temperature;
import foundation.signal.sources.time_table;

component braking
    % A stop that charges the battery
    % A car slows down from 15 m/s to a stop within 12 s. With all turning parts, it had 187 kJ. A
    % separate calculation in the tests of this package says where they go: 20 kJ to the air and
    % the tyres, 7 kJ to the gears, 11 kJ to the machine and the inverter, 4 kJ to everything else that needs
    % electricity and 1 kJ to the disk brakes. The battery gets 143 kJ, which are 0.040 kW*hr.
    %
    components
        plan = time_table(t_table = {[0, 12], 's'}, y_table = {[15, 0], 'm/s'});  % at(1, 1)
        car = vehicle.cars.electric_car(v_start = {15, 'm/s'});                   % at(2, 1)
        coolant = constant_temperature(T0 = {25, 'degC'});                        % at(2, 2)
    end
    connections
        connect(plan.y, car.wanted);
        connect(car.H, coolant.B);
        connect(coolant.A, *);
    end
end
```

After 14 s, `car.used` is -0.040 kW*hr.

## Pulses of an inverter for some milliseconds

![Parts and connections](diagrams/examples.drive_with_pulses.svg)

```scape
import foundation.electrical.sources.dc_voltage;
import foundation.mechanical.sources.constant_angular_velocity;
import foundation.signal.sources.constant;
import foundation.thermal.sources.constant_temperature;

component drive_with_pulses
    % Pulses of an inverter for some milliseconds
    % The drive of a car at 100 rad/s is asked for 50 N*m, once with averages and once with every
    % pulse of its inverter, which add a ripple. The torque rises with the time constant of the
    % currents, 2 ms. The voltage that the switches lose, about 1 V, is not known to the control, so some
    % N*m are missing at first; the integral parts of the control add them within some 30 ms.
    %
    components
        source = dc_voltage(v0 = {360, 'V'});                                                                    % at(1, 2)
        wanted = constant(c = {50, 'N*m'});                                                                      % at(1, 1)
        averages = vehicle.drives.traction_drive(w_start = {100, 'rad/s'});                                      % at(2, 1)
        pulses = vehicle.drives.traction_drive(model = vehicle.drives.detail.pulses, w_start = {100, 'rad/s'});  % at(2, 3)
        road1 = constant_angular_velocity(w0 = {100, 'rad/s'});                                                  % at(3, 1)
        road2 = constant_angular_velocity(w0 = {100, 'rad/s'});                                                  % at(3, 3)
        coolant = constant_temperature(T0 = {25, 'degC'});                                                       % at(2, 4)
    end
    connections
        connect(wanted.y, averages.torque, pulses.torque);
        connect(source.p, averages.p, pulses.p);
        connect(source.n, averages.n, pulses.n, *);
        connect(averages.R, road1.R);
        connect(pulses.R, road2.R);
        connect(averages.C, pulses.C, road1.C, road2.C, *);
        connect(averages.H, pulses.H, coolant.B);
        connect(coolant.A, *);
    end
end
```

After 5 ms, `averages.machine.t_e` is 42 N*m.

## An electric car in the city

![Parts and connections](diagrams/examples.urban_cycle.svg)

```scape
import foundation.thermal.sources.constant_temperature;

component urban_cycle
    % An electric car in the city
    % A driver follows the urban cycle of the US EPA. This run ends after 50 s, when the car has
    % started once and drives at about 36 km/h. A separate calculation in the tests of this
    % package gives 0.048 kW*hr for the way. The whole cycle takes 1369 s.
    %
    components
        plan = vehicle.cycles.urban;                        % at(1, 1)
        car = vehicle.cars.electric_car;                    % at(2, 1)
        coolant = constant_temperature(T0 = {25, 'degC'});  % at(2, 2)
    end
    connections
        connect(plan.v, car.wanted);
        connect(car.H, coolant.B);
        connect(coolant.A, *);
    end
end
```

After 50 s, `car.distance` is 0.23 km and `car.used` is 0.05 kW*hr.
