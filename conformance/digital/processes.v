// clauses: 9.1, 9.9, 9.9.1, 9.9.2
module t; reg c = 0; integer n = 0; initial begin #1 $display("once"); end always #4 c = !c; always @(posedge c) n = n + 1;
  initial #41 begin $display("%0d", n); $finish; end
endmodule
//= once
//= 5
