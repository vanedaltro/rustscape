// clauses: 17.1, 17.1.1, 17.1.1.1, 17.1.1.2, 17.1.1.3, 17.1.1.4, 17.1.1.6, 17.1.1.7
// Without a number, a format takes the place of the largest value.
module t; reg [9:0] v = 10'd37; reg [3:0] p = 4'b1x0z; integer n = -1;
  initial begin
    $display("[%d][%0d][%h][%0h][%o][%b]", v, v, v, v, v, v); $display("[%d][%d][%h][%h]", p, 4'bx, p, 8'bx); $write("a", "b"); $write("\n");
    $display(v,, n); $displayb(p); $displayh(v); $displayo(v); $display("%c%s %%", 72, "i"); $display("%e|%f|%g", 0.5, 0.5, 0.5); $display("%m");
    $display("%d", 8'bz);
  end
endmodule
//= [  37][37][025][25][0045][0000100101]
//= [ X][ x][X][xx]
//= ab
//=   37          -1
//= 1x0z
//= 025
//= 0045
//= Hi %
//= 5.000000e-01|0.500000|0.5
//= t
//=   z
