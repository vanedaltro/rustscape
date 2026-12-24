# Rotational parts with angles

Turning where every connection has an angle as well as a speed. Use these parts if the angle of a shaft matters, and [mechanical parts](mechanical.md) if only the motion does. `interface` connects both.

- A part lies between a base `B` and a follower `F`. Its angle is that of `F` minus that of `B`, and its torque is positive if it turns `F` in the positive direction.
- `world` is at the angle zero. Sources act relative to it.
- Angles count full turns.
