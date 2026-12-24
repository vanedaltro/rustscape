// clauses: 4.10, 4.10.1, 4.10.2, 12.2, 12.2.1, 12.2.2, 12.2.3
// Values depend on others, also after a change from outside.
module m; parameter W = 4, D = 2 * W; parameter signed [3:0] S = -1; parameter real R = W / 8.0;
  localparam L = D + 1; initial $display("%m %0d %0d %0d %0.2f %0d", W, D, S, R, L);
endmodule
module t; m a(); m #(8) b(); m #(.D(3), .S(9)) c(); m d(); defparam d.W = 2;
endmodule
//= t.a 4 8 -1 0.50 9
//= t.b 8 16 -1 1.00 17
//= t.c 4 3 -7 0.50 4
//= t.d 2 4 -1 0.25 5
