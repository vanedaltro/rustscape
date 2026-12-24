// clauses: 12.3.10
// A plain net takes the kind of the one that it is connected to.
module m(inout a); wand a; assign a = 1; endmodule
module t; wire w; m u(w); assign w = 0; initial #1 $display("%b", w);
endmodule
//= 0
