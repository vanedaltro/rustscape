// clauses: 5.1.7, 5.1.8, 5.1.9
module t; reg [3:0] a = 4'b1x00; reg signed [3:0] s = -2;
  initial begin
    $display("%b%b%b%b", 3 < 5, 5 <= 5, a > 1, s < 1); $display("%b%b", s < 4'd1, s > 4'd1);
    $display("%b%b%b%b", a == 4'b1x00, a === 4'b1x00, a != 4'b0000, a !== 4'b1000);
    $display("%b%b%b%b", 2 && 1, 0 || a, !a, 1 && 1'bx);
  end
endmodule
//= 11x1
//= 01
//= x111
//= 110x
