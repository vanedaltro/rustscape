// clauses: 6.2, 6.2.1, 6.2.2, 9.2, 9.2.1
// A first value is there before anything runs.
module t; reg [3:0] a = 4'h4, b; integer i = 0, j; initial begin b = a; j = i + 1; a = b + j; $display("%0d %0d %0d", a, b, j); end
endmodule
//= 5 4 1
