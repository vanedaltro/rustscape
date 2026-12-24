// clauses: 17.4, 17.4.1
module t; initial begin #5 $display("%0t", $time); $finish; $display("still now"); end initial #6 $display("never");
endmodule
//= 5
