<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# vehicle 0.1.0

Electric cars that follow a drive cycle, from the battery to the road

Licence: MIT

Uses: battery 0.1.0, driveline 0.1.0, electrical 0.1.0

## Guides

- [Electric vehicles](guides/start.md)

## [vehicle.cars](vehicle.cars.md)

| Name | Meaning |
| --- | --- |
| [`electric_car`](vehicle.cars.md#electric_car) | Electric car with a driver |

## [vehicle.control](vehicle.control.md)

| Name | Meaning |
| --- | --- |
| [`brake_blending`](vehicle.control.md#brake_blending) | Braking with the machine and with the brakes |
| [`current_controller`](vehicle.control.md#current_controller) | Control of the currents in the frame of the rotor |
| [`current_reference`](vehicle.control.md#current_reference) | Currents of a machine for a torque |
| [`driver`](vehicle.control.md#driver) | Driver |

## [vehicle.cycles](vehicle.cycles.md)

| Name | Meaning |
| --- | --- |
| [`urban`](vehicle.cycles.md#urban) | Urban drive cycle of the US EPA |

## [vehicle.drives](vehicle.drives.md)

| Name | Meaning |
| --- | --- |
| [`averaged_inverter`](vehicle.drives.md#averaged_inverter) | Three-phase inverter, averaged over a turn of the field |
| [`detail`](vehicle.drives.md#detail) | How closely the inverter and the machine are modelled |
| [`magnet_machine`](vehicle.drives.md#magnet_machine) | Permanent-magnet machine without sine waves |
| [`traction_drive`](vehicle.drives.md#traction_drive) | Electric drive for a car |
| [`two_axis`](vehicle.drives.md#two_axis) | Three phases seen from a rotor |

## [vehicle.storage](vehicle.storage.md)

| Name | Meaning |
| --- | --- |
| [`battery_pack`](vehicle.storage.md#battery_pack) | Battery of a car |
| [`power_load`](vehicle.storage.md#power_load) | Load with constant power |

## [Examples](examples.md)

- [A stop that charges the battery](examples.md#a-stop-that-charges-the-battery)
- [Pulses of an inverter for some milliseconds](examples.md#pulses-of-an-inverter-for-some-milliseconds)
- [An electric car in the city](examples.md#an-electric-car-in-the-city)
