// clauses: 5.1.3, 5.1.5, 5.1.6
// Quotients go towards zero, remainders have the sign of the first operand.
module t; integer i = -12; reg [15:0] r;
  initial begin
    $display("%0d %0d %0d", 10 % 3, -10 % 3, 11 % -3); $display("%0d %0d", i / 3, -12 / 5);
    $display("%0d", -'d12 / 3); r = -12; $display("%0d %0d", r, r / 3); r = -4'd12; $display("%0d", r);
    $display("%b %b", 4'd1 / 4'd0, 4'b1x + 1); $display("%0d %0d %0d %b", 3 ** 2, 2 ** -1, 0 ** 0, 0 ** -1);
  end
endmodule
//= 1 -1 2
//= -4 -2
//= 1431655761
//= 65524 21841
//= 65524
//= xxxx xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx
//= 9 0 1 xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx
