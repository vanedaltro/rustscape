// clauses: 5.1.10, 5.1.11, 5.1.12
// Each letter pair stands for one combination of 0, 1, x and z.
module t; reg [15:0] a = 16'b0000_1111_xxxx_zzzz, b = 16'b01xz_01xz_01xz_01xz; reg signed [7:0] s = -16;
  initial begin
    $display("%b", a & b); $display("%b", a | b); $display("%b", a ^ b); $display("%b", a ~^ b);
    $display("%b%b%b%b%b%b", &4'b1111, ~&4'b11x1, |4'b0000, ~|4'b01x0, ^4'b0111, ~^4'b0111);
    $display("%b%b", &4'b0x11, |4'b0z00); $display("%b %b", 4'b1001 << 1, 4'b1001 >> 2);
    $display("%0d %0d %b", s >>> 2, s >> 2, 4'b1000 >>> 1);
  end
endmodule
//= 000001xx0xxx0xxx
//= 01xx1111x1xxx1xx
//= 01xx10xxxxxxxxxx
//= 10xx01xxxxxxxxxx
//= 1x0010
//= 0x
//= 0010 0010
//= -4 60 0100
