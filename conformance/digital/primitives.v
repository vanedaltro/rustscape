// clauses: 8.1, 8.1.1, 8.1.4, 8.1.6, 8.2, 8.6
// What the table does not list is unknown, and z counts as x.
primitive choose(y, s, a, b); output y; input s, a, b;
  table 0 1 ? : 1; 0 0 ? : 0; 1 ? 1 : 1; 1 ? 0 : 0; x 1 1 : 1; endtable
endprimitive
module t; reg s, a, b; wire y, late; choose u(y, s, a, b); choose #(3, 5) (late, s, a, b);
  initial begin
    s = 0; a = 1; b = 0; #1 $display(y); s = 1; #1 $display(y); s = 1'bz; #1 $display(y); b = 1; #1 $display(y);
    #10 s = 0; a = 0; #4 $display(late); #2 $display(late);
  end
endmodule
//= 1
//= 0
//= x
//= 1
//= 1
//= 0
