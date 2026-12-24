// clauses: 9.7, 9.7.1, 9.7.2, 9.7.4, 9.7.6, 9.7.7
module t; reg a = 0, b = 0, c; reg [3:0] v = 0; integer edges = 0;
  always @(posedge a, negedge b) edges = edges + 1; always @(v) c = ^v;
  initial begin
    #2 a = 1; #2 a = 0; b = 1; #2 b = 0; v <= #3 9; v = #1 7; c = @(posedge a) 0; $display("%0t %b", $time, c);
    wait (v == 9) #1 $display("%0t %0d", $time, edges);
  end
  initial #12 a = 1;
endmodule
//= 12 0
//= 13 3
//@ t.v 0=0000 7=0111 9=1001
