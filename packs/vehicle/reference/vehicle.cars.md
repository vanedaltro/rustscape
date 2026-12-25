<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# vehicle.cars

## `electric_car`

Electric car with a driver
A battery drives the front wheels through an inverter, a permanent-magnet machine, a
reduction gear and a differential. A driver follows the speed wanted, and braking is shared
between the machine, which charges the battery, and disk brakes on all wheels.

**Assumptions:** those of the parts. The car drives straight ahead. The rear tyre and the rear brake stand
for both wheels there. The heat of battery, inverter and machine goes to the
coolant at H; that of brakes, tyres and gears leaves the model.

**Equations:** those of the parts. used is the integral of the power P that leaves the terminals of the
battery, and consumption = used/distance after the first 10 m.
Limits: a drive with model = phases or pulses is for short stretches only.
The default values are typical of a small car with 63 kWh and 80 kW.

![Parts and connections of `electric_car`](diagrams/vehicle.cars.electric_car.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |

| Input | Unit | Meaning |
| --- | --- | --- |
| `wanted` | `m/s` | Speed that the driver follows, v |
| `slope` | `deg` | Angle of the road, positive uphill, slope |
| `wind` | `m/s` | Speed of the wind from the front, wind |

| Output | Unit | Meaning |
| --- | --- | --- |
| `v` | `m/s` | Speed, v |
| `distance` | `m` | Distance, x |
| `soc` |  | State of charge, soc |
| `P` | `W` | Power from the terminals of the battery, P |
| `used` | `kW*hr` | Energy from the terminals of the battery, E |
| `consumption` | `W*hr/km` | Energy used for each distance, cons |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `model` | `vehicle.drives.detail.turns` | [`vehicle.drives.detail`](vehicle.drives.md#detail): `turns`, `phases`, `pulses` | How closely the drive is modelled |
| `v_start` | `0` | `m/s` | Speed at the start |
| `soc_start` | `0.9` |  | State of charge at the start |
| `T_start` | `298.15` | `K` | Temperature of the parts at the start |
| `series` | `96` |  | Cells in series |
| `parallel` | `36` |  | Rows of cells in parallel |
| `aux_power` | `300` | `W` | Power of everything besides the drive |
| `mass` | `1600` | `kg` | Mass with load |
| `drag_area` | `0.65` | `m^2` | Drag coefficient times frontal area |
| `radius` | `0.31` | `m` | Rolling radius of the wheels |
| `rolling` | `0.01` |  | Rolling resistance relative to the load |
| `wheel_inertia` | `0.9` | `kg*m^2` | Moment of inertia of one wheel |
| `gear_ratio` | `2.5` |  | Turns of the machine for one turn of the final drive |
| `gear_efficiency` | `0.98` |  | Share of the power that the reduction gear passes on |
| `bearing_drag` | `1e-3` | `N*m*s/rad` | Drag of its bearings |
| `final_ratio` | `3.6` |  | Turns of the final drive for one turn of the wheels |
| `final_efficiency` | `0.98` |  | Share of the power that the final drive passes on |
| `regeneration` | `1` |  | Share of its torque that the machine may use for braking, from 0 to 1 |
| `P_charge` | `50` | `kW` | Largest power of the machine as a generator |

| Part | Component | Meaning |
| --- | --- | --- |
| `driver` | [`vehicle.control.driver`](vehicle.control.md#driver) | at(1, 1) |
| `blending` | [`vehicle.control.brake_blending`](vehicle.control.md#brake_blending) | at(2, 1) |
| `pack` | [`vehicle.storage.battery_pack`](vehicle.storage.md#battery_pack) | at(1, 2) |
| `others` | [`vehicle.storage.power_load`](vehicle.storage.md#power_load) | at(1, 3) |
| `drive` | [`vehicle.drives.traction_drive`](vehicle.drives.md#traction_drive) | at(2, 2) |
| `gear` | `driveline.gears.simple_gear` | at(3, 2) |
| `final` | `driveline.gears.differential` | at(4, 2) |
| `left` | `foundation.mechanical.rotational.inertia` | at(5, 1) |
| `right` | `foundation.mechanical.rotational.inertia` | at(5, 2) |
| `rear` | `foundation.mechanical.rotational.inertia` | at(5, 3) |
| `brake_left` | `driveline.brakes.disk_brake` | at(6, 1) |
| `brake_right` | `driveline.brakes.disk_brake` | at(6, 2) |
| `brake_rear` | `driveline.brakes.disk_brake` | at(6, 3) |
| `tyre_left` | `driveline.vehicles.tyre` | at(7, 1) |
| `tyre_right` | `driveline.vehicles.tyre` | at(7, 2) |
| `tyre_rear` | `driveline.vehicles.tyre` | at(7, 3) |
| `half` | `foundation.signal.arithmetic.gain` | at(7, 4) |
| `body` | `driveline.vehicles.vehicle_body` | at(8, 2) |
| `frame` | `foundation.mechanical.rotational.reference` | at(3, 4) |
| `ground` | `foundation.electrical.elements.reference` | at(1, 4) |
| `speed` | `foundation.mechanical.sensors.translational_motion` | at(8, 1) |
| `road` | `foundation.mechanical.translational.reference` | at(8, 4) |

Equations:

```scape
connections
    connect(wanted, driver.wanted);
    connect(speed.V, driver.v, v);
    connect(driver.force, blending.force);
    connect(drive.w, blending.w);
    connect(drive.most, blending.most);
    connect(blending.torque, drive.torque);
    connect(blending.p, brake_left.p, brake_right.p, brake_rear.p);
    connect(pack.p, drive.p, others.p);
    connect(pack.n, drive.n, others.n, ground.V);
    connect(pack.H, drive.H, H);
    connect(drive.R, gear.S);
    connect(gear.O, final.D);
    connect(final.A, left.I);
    connect(final.B, right.I);
    connect(left.J, brake_left.R, tyre_left.A);
    connect(right.J, brake_right.R, tyre_right.A);
    connect(rear.J, brake_rear.R, tyre_rear.A);
    connect(drive.C, brake_left.C, brake_right.C, brake_rear.C, frame.W);
    connect(tyre_left.P, tyre_right.P, tyre_rear.P, body.H, speed.R);
    connect(speed.C, road.V);
    connect(body.load_front, half.u);
    connect(half.y, tyre_left.load, tyre_right.load);
    connect(body.load_rear, tyre_rear.load);
    connect(slope, body.slope);
    connect(wind, body.wind);
    connect(pack.soc, soc);
    connect(pack.P, P);
end

equations
    distance == body.x;
    der(E) == P;
    used == E;
    consumption == E / max(body.x, {10, 'm'});
end
```
