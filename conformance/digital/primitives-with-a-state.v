// clauses: 8.1.2, 8.1.3, 8.1.5, 8.3, 8.4, 8.5, 8.7, 8.8
// A latch, and a register with a clear that wins against the clock.
primitive latch(q, g, d); output q; reg q; input g, d; table 1 0 : ? : 0; 1 1 : ? : 1; 0 ? : ? : -; endtable endprimitive
primitive register(q, c, d, r); output q; reg q; input c, d, r; initial q = 1'b1;
  table r 0 ? : ? : 0; r 1 ? : ? : 1; n ? 0 : ? : -; ? * 0 : ? : -; ? ? 1 : ? : 0; ? ? (?0) : ? : -; endtable
endprimitive
module t; reg r = 0, d = 0, g = 0; wire l, q; latch (l, g, d); register (q, g, d, r);
  initial begin
    #1 $display("%b%b", l, q); g = 1; #1 $display("%b%b", l, q); g = 0; #1 d = 1; #1 $display("%b%b", l, q);
    g = 1; #1 $display("%b%b", l, q); d = 0; #1 $display("%b%b", l, q); r = 1; #1 $display("%b%b", l, q);
    g = 0; #1 d = 1; #1 g = 1; #1 $display("%b%b", l, q);
  end
endmodule
//= x1
//= 00
//= 00
//= 11
//= 01
//= 00
//= 10
