// clauses: 17.3, 17.3.1, 17.3.2, 17.7, 19.8
// Each delay is rounded to the precision of its module.
`timescale 1ns / 10ps
module t; m u(); initial begin #1.234 $display("%0t", $realtime); $display($realtime); $timeformat(-12, 0, " ps", 8); $display("%t", $realtime); $printtimescale(u); #1 $display("%0d %0d", $time, $stime); end endmodule
`timescale 10ns / 1ns
module m; initial #0.36 $display("m %0t", $realtime);
endmodule
//= 123
//= 1.23
//=  1230 ps
//= Time scale of (t.u) is 10ns / 1ns
//= 2 2
//= m 4000 ps
