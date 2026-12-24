// clauses: 4.6, 4.6.1, 4.6.2, 4.6.4, 4.6.6, 7.13, 7.13.1, 7.13.3
// The two drivers of each net are 0 and 1, then 1 and z.
module t; reg a = 0, b = 1; tri w; triand n; wor o; tri0 d; tri1 u; supply0 g; supply1 v;
  assign w = a, w = b, n = a, n = b, o = a, o = b;
  initial begin
    #1 $display("%b%b%b", w, n, o); a = 1; b = 1'bz; #1 $display("%b%b%b", w, n, o);
    $display("%v %v %v %v", d, u, g, v);
  end
endmodule
//= x01
//= 111
//= Pu0 Pu1 Su0 Su1
