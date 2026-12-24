// clauses: 4.5, 19.2
module m(input a, output y); assign y = !a; endmodule
module t; reg r = 0; m u(r, one); not (two, one); assign three = two;
  initial #1 $display("%b%b%b", one, two, three);
endmodule
`default_nettype none
module n; endmodule
//= 100
