// clauses: 19.9
`unconnected_drive pull1
module m(input a, b); initial #1 $display("%b%b", a, b); endmodule
`nounconnected_drive
module n(input a); initial #2 $display("%b", a); endmodule
module t; m u(, 1'b0); n v();
endmodule
//= 10
//= z
