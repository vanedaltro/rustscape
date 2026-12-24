// clauses: 4.1, 4.2, 4.2.1, 4.2.2, 4.7
// Variables start unknown and nets without a driver are off.
module t; reg r; integer i; time tm; real d; wire w; wire [1:0] v; reg [3:0] a = 4'b10xz;
  initial begin
    $display("%b %b %b %0.1f %b %b", r, i, tm, d, w, v);
    $display("%b", a & 4'b1100); $display("%b", ~a); $display("%b", a == 4'b10xz);
  end
endmodule
//= x xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx 0.0 z zz
//= 1000
//= 01xx
//= x
