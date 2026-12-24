// clauses: 19.1, 19.3, 19.4, 19.5, 19.6, 19.7, 19.10
`include "shared.vh"
`define ADD(a, b) ((a) + (b))
`celldefine
module t; initial begin
`ifdef SHARED
  $display("%0d", `SHARED);
`else
  $display("no");
`endif
`undef SHARED
`ifndef SHARED
  $display("%0d", 2 * `ADD(3, 4));
`endif
`line 7 "other.v" 0
end endmodule
`endcelldefine
`pragma nothing
`resetall
//= 42
//= 14
