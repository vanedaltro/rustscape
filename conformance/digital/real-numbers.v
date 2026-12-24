// clauses: 3.5.2, 3.5.3, 4.8, 4.8.1, 4.8.2, 5.1.1
// Conversion rounds halves away from zero; a real number has no bits.
module t; real r; realtime rt; integer i; time tm;
  initial begin
    r = 1.5e1; $display(r); r = 2_3.2_5; $display(r); i = 35.5; $display(i); i = -1.5; $display(i);
    i = 1.4; $display(i); r = 7 / 2; $display(r); r = 7 / 2.0; $display(r);
    $display(1.0 == 1, 2.5 > 3, !0.0, 1.5 && 0.0); rt = 0.5; $display(rt); tm = 5.7; $display(tm);
    r = 3'b1x1; $display(r);
  end
endmodule
//= 15
//= 23.25
//=          36
//=          -2
//=           1
//= 3
//= 3.5
//= 1010
//= 0.5
//=                    6
//= 5
