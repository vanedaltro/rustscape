// clauses: 17.4.2
module t; initial begin #5 $stop; #1 $display("never"); end initial #4 $display("before");
endmodule
//= before
