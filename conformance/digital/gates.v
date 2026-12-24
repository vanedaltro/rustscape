// clauses: 7.1, 7.1.2, 7.1.4, 7.1.6, 7.2, 7.3
// All combinations of two inputs; each column is one gate.
module t; reg a, b; wire n1, n2, n3; wire [5:0] y;
  and g1(y[5], a, b); nand (y[4], a, b); or (y[3], a, b); nor (y[2], a, b); xor (y[1], a, b); xnor (y[0], a, b);
  and three(n1, a, b, 1'b1); buf (n2, n3, a);
  integer i;
  initial begin
    for (i = 0; i < 4; i = i + 1) begin {a, b} = i; #1 $display("%b", y); end
    $display("%b%b%b", n1, n2, n3); b = 1'bz; #1 $display("%b", y); a = 0; #1 $display("%b", y);
  end
endmodule
//= 010101
//= 011010
//= 011010
//= 101001
//= 111
//= xx10xx
//= 01xxxx
