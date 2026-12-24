// clauses: 12.3.7
module send(output [63:0] b); real r = 2.5; assign b = $realtobits(r); endmodule
module t; wire [63:0] b; send s(b); initial #1 $display($bitstoreal(b));
endmodule
//= 2.5
