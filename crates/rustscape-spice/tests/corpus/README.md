# Netlists for tests

All netlists here were written for rustscape. `expected` has values for them from ngspice 47, an independent program, computed with

```text
.control
option reltol=1e-7 abstol=1e-15 vntol=1e-10 chgtol=1e-20
set wr_singlescale
set numdgt=12
```

followed by the analysis of the netlist and `wrdata`. For `.tran`, the file has 24 times, between whose neighbours in the output of ngspice the values were interpolated linearly. No value comes from rustscape itself.

`devices` has many small circuits for each kind of diode and transistor. Each begins with `= ` and a title, then come its netlist with one analysis, a line `- FLOOR COLUMNS`, and a row for each point. Differences below the floor do not count, because ngspice itself is not more exact there. The values are from the same program and options, with these additions:

- For levels 2 and 3 of MOS transistors, and for level 1 with a bulk that conducts, the conductances are slopes of the current of `.dc`, from points 0.2 mV on either side. Those of `.ac` in ngspice 47 are not the derivatives of its own currents there.
- Left out are points at which ngspice itself is not exact or not continuous: a bulk near -0.2 V at 125 degrees, `.ac` with a base resistance that depends on the current, diodes with `ikr`, and the leakage of a diode with both `bv` and `rs`. The area of bipolar transistors is left out too, because ngspice 47 scales the collector junction twice; `semiconductors.rs` compares it with a card that was scaled by hand.

`crates/rustscape/tests/netlists` compares both with a limit of 0.1 percent: of each value for `.ac`, and of the largest value of the column for `.dc` and `.tran`. For `devices` it is 0.1 percent of each value above the floor, and of the largest one for `.tran`. `ltspice.cir` has no such file; its test computes the values by hand.
