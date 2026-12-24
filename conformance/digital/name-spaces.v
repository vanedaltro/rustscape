// clauses: 4.11
// Modules and nets, texts of macros and blocks have names of their own.
`define a 3
module a; initial $display("module"); endmodule
module t; reg a = 1; a b(); initial #1 $display("%0d %0d", a, `a);
endmodule
//= module
//= 1 3
