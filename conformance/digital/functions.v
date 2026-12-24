// clauses: 10.4, 10.4.1, 10.4.2, 10.4.3, 10.4.4, 10.4.5
module t; localparam W = width(200); reg [W-1:0] v;
  function integer width(input integer n); for (width = 0; n > 0; width = width + 1) n = n >> 1; endfunction
  function automatic [31:0] fib; input [7:0] n; fib = n < 2 ? n : fib(n - 1) + fib(n - 2); endfunction
  function signed [3:0] neg(input signed [3:0] x); neg = -x; endfunction function real half(input real x); half = x / 2; endfunction
  initial begin v = ~0; $display("%b", v); $display("%0d %0d %0.2f", fib(15), neg(5), half(0.5)); end
endmodule
//= 11111111
//= 610 -5 0.25
