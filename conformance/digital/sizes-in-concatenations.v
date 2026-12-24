// clauses: 5.1.14
//! wrong-size 3
module t; reg [7:0] a; initial a = {1, 2'b01};
endmodule
