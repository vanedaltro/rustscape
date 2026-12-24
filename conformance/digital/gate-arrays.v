// clauses: 7.1.5, 12.1.2
module bit_(output y, input a, input inv); xor (y, a, inv); endmodule
module t; reg [2:0] a = 3'b011; reg i = 1; wire [2:0] y, z; not n[2:0](y, a); bit_ b[0:2](z, a, i);
  initial #1 $display("%b %b", y, z);
endmodule
//= 100 100
