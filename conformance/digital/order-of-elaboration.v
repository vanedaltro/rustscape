// clauses: 12.8
// A changed parameter decides how many instances there are.
module leaf; parameter P = 0; initial $display("%m %0d", P); endmodule
module rows; parameter N = 1; genvar i; for (i = 0; i < N; i = i + 1) begin : r leaf #(i) l(); end endmodule
module t; rows u(); defparam u.N = 2;
endmodule
//= t.u.r[0].l 0
//= t.u.r[1].l 1
