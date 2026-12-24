# Netlists for tests

All netlists here were written for rustscape. `expected` has values for them from ngspice 47, an independent program, computed with

```text
.control
option reltol=1e-7 abstol=1e-15 vntol=1e-10 chgtol=1e-20
set wr_singlescale
set numdgt=12
```

followed by the analysis of the netlist and `wrdata`. For `.tran`, the file has 24 times, between whose neighbours in the output of ngspice the values were interpolated linearly. No value comes from rustscape itself.

`crates/rustscape/tests/netlists` compares both with a limit of 0.1 percent: of each value for `.ac`, and of the largest value of the column for `.dc` and `.tran`. `ltspice.cir` has no such file; its test computes the values by hand.
