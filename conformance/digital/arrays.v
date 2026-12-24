// clauses: 4.9, 4.9.1, 4.9.2, 4.9.3, 5.2.2
module t; reg [7:0] m [0:3]; reg [3:0] g [1:0][3:2]; wire w [0:1]; integer n [2:1]; integer i;
  assign w[0] = 1, w[1] = 0;
  initial begin
    for (i = 0; i < 4; i = i + 1) m[i] = i * 17; #1 $display("%h %h", m[2], m[3][7:4]);
    $display("%b", m[4]); m[4] = 1; g[1][2] = 5; g[0][3] = 6; $display("%0d %0d %b", g[1][2], g[0][3], g[0][2]);
    $display("%b%b", w[0], w[1]); n[2] = -4; $display("%0d", n[2]); m[m[0]] = 8'haa; $display("%h", m[0]);
  end
endmodule
//= 22 3
//= xxxxxxxx
//= 5 6 xxxx
//= 10
//= -4
//= aa
