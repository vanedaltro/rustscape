// clauses: 9.7.3
module t; event go, done; integer n = 0; always @go begin n = n + 1; -> done; end
  initial begin #1 -> go; #1 @done $display("%0t %0d", $time, n); end initial #3 -> go;
endmodule
//= 3 2
