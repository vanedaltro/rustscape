// clauses: 5.5, 5.5.1, 5.5.2, 5.5.3, 5.5.4, 17.8
// One operand without a sign makes the whole expression one.
module t; reg [7:0] a = 8'hfc; reg signed [7:0] s = -4; reg signed [15:0] w;
  initial begin
    w = $signed(a); $display("%0d", w); w = $unsigned(s); $display("%0d", w); w = s; $display("%0d", w);
    w = s + 8'd0; $display("%0d", w); w = s[7:0]; $display("%0d", w); $display("%b%b", s < 1, s < 1'b1);
    w = {s}; $display("%0d", w); w = s * 4'sd2; $display("%0d", w); w = 4'sbx011; $display("%b", w);
  end
endmodule
//= -4
//= 252
//= -4
//= 252
//= 252
//= 10
//= 252
//= -8
//= xxxxxxxxxxxxx011
