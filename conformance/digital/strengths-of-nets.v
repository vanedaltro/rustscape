// clauses: 4.4, 4.4.1, 4.4.2, 6.1.4, 7.9, 7.10, 7.10.1, 17.1.1.5
// The stronger driver wins; equal ones give an unknown value.
module t; wire a, b, c, d; trireg (small) k = 1'bz;
  assign (strong1, weak0) a = 1; assign (weak1, pull0) a = 0;
  assign (pull1, pull0) b = 1; assign (pull1, pull0) b = 0;
  assign (supply1, supply0) c = 0; assign c = 1; assign (highz1, strong0) d = 1;
  initial #1 $display("%v %v %v %v", a, b, c, d);
endmodule
//= St1 PuX Su0 HiZ
