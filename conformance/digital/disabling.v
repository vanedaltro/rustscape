// clauses: 10.3
// Leaving a block, a round of a loop, a task and another process.
module t; integer i; reg [3:0] n = 0;
  task work; begin #3 $display("never"); end endtask
  initial begin : outer
    for (i = 0; i < 4; i = i + 1) begin : round if (i == 1) disable round; $display("%0d", i); if (i == 2) disable outer; end
  end
  initial begin work; $display("%0t", $time); end initial #2 disable work; initial begin : tick forever #2 n = n + 1; end
  initial begin #5 disable tick; #5 $display("%0d", n); end
endmodule
//= 0
//= 2
//= 2
//= 2
