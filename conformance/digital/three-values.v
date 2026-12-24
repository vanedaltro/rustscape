// clauses: 5.3, 7.14.1
// Typical values are used.
module t; reg a = 0; wire y; buf #(1:2:3, 4:5:6) (y, a);
  initial begin $display("%0d", (1:2:3)); #10 a = 1; #1 $display(y); #2 $display(y); end
endmodule
//= 2
//= 0
//= 1
