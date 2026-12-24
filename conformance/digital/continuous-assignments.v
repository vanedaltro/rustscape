// clauses: 6.1, 6.1.1, 6.1.2, 11.6.1
module t; reg [3:0] a = 3, b = 4; wire [3:0] s = a + b; wire c, d; wire [1:0] e;
  assign {c, e} = a, d = &b; assign e[1] = 1'bz;
  initial begin #1 $display("%0d %b%b%b", s, c, e, d); a = 7; b = 15; #1 $display("%0d %b%b%b", s, c, e, d); end
endmodule
//= 7 0110
//= 6 1111
