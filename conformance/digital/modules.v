// clauses: 12.1, 12.1.1
// Every module that no other one uses is at the top.
module one; initial $display("%m"); endmodule
module two; part p(); endmodule
macromodule part; initial $display("%m"); endmodule
//= one
//= two.p
