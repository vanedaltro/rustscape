# Tasks

## 1. Parts

- [ ] 1.1 Implement brushless motors with loss in iron, bearings and heat, from the numbers of a data sheet, and verify speed and current without load, efficiency, temperature and energy against closed forms
- [ ] 1.2 Implement speed controllers with throttle, limits of current and voltage, braking and losses in three depths, with six steps and with sine waves, and verify that the depths agree and the account of energy closes
- [ ] 1.3 Implement lithium polymer cells for high currents and packs of them, and verify the voltage under load, heat and charge, with a public measurement if its licence allows it
- [ ] 1.4 Implement the standard atmosphere and propellers that use it, with curves that also depend on the speed, and verify them against published tables and public measurements

## 2. Drives

- [ ] 2.1 Join the parts into drives for a quadcopter, an aeroplane and a VTOL aircraft, run a flight from a table, and verify time, temperatures and the account of all losses
- [ ] 2.2 Add faults: a lost phase, a stuck controller, a weak cell and a broken blade, and verify what is left of the thrust

## 3. For other simulators

- [ ] 3.1 Write curves of a drive as tables, and find the values of a simple motor and battery with the existing fit, and verify them with a drive whose values are known
- [ ] 3.2 Give the values and tables of one drive to rustaerial, compare thrust, current and voltage of both, and publish the difference

## 4. Use

- [ ] 4.1 Write a tutorial from data sheets to the flight time, with examples in the model editor within its limits of size, and verify every number of it by a run
