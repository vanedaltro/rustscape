# Translational parts with positions

Motion along a line where every connection has a position as well as a velocity. Use these parts if it matters where something is, and [mechanical parts](mechanical.md) if only the motion does. `interface` connects both.

- A part lies between a base `B` and a follower `F`. Its length is the position of `F` minus that of `B`, and its force is positive if it pushes `F` in the positive direction.
- `world` is at the position zero. Sources act relative to it.
- `properties` sets gravity and the incline of the rail for its whole network.
