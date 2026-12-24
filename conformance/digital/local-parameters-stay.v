// clauses: 4.10.2
//! unknown-parameter 4
module m; localparam L = 1; endmodule
module t; m #(.L(2)) u();
endmodule
