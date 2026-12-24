// clauses: 4.3, 4.3.1, 4.3.2, 5.2.1
// A range can go up or down and begin anywhere, also below zero.
module t; reg [7:0] d = 8'h2c; reg [0:7] u = 8'h2c; reg [2:-1] n = 4'b0110;
  wire scalared [3:0] s = 4'b0011; wire vectored [3:0] v = 4'b0101; integer i;
  initial begin
    #1 $display("%b %b %b %b", d[2], u[2], n[-1], n[1]); $display("%b %b", d[5:2], u[2:5]);
    i = 3; $display("%b %b %b", d[i +: 3], d[i -: 2], u[i +: 3]); $display("%b", s[1:0]);
    $display("%b %b", d[9], d[8:6]); d[i] = 0; d[7 -: 2] = 2'b11; $display("%h %b", d, v);
  end
endmodule
//= 1 1 0 1
//= 1011 1011
//= 101 11 011
//= 11
//= x x00
//= e4 0101
