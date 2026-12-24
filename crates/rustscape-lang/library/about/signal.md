# Signal blocks

Calculations with a direction, for control and measurement. A signal goes from one output to any number of inputs.

- **Units** come from what is connected. A block without a unit in its table, marked *any*, works with every signal: 1 V through a gain in `A/V` gives a current. What does not fit together, such as the sum of a voltage and a current, is an error.
- `unit(u)` in a table is the unit of the signal or parameter `u`. The limits of a block for a voltage are voltages.
- **Truth values** are the numbers 1 and 0. An input counts as true above 0.5.
- **Several signals** for one input are joined in the connection, as in `connect([a.y, b.y], total.u)`.
- **Sampled blocks** act only at `t_start`, `t_start + T`, `t_start + 2*T` and so on. All blocks that act at the same moment read the values from just before it. If one block feeds another with the same period, the second therefore receives each value one period later. The order of the blocks never matters, and instants of different periods coincide in spite of rounding.
- **Jumps** of a block, such as those of a relay, are located exactly.
