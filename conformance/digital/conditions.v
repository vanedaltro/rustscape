// clauses: 9.4, 9.4.1
// An unknown condition counts as false, and `else` belongs to the nearest `if`.
module t; reg x; integer i;
  initial begin
    if (x) $display("a"); else $display("b"); if (1) if (0) $display("c"); else $display("d");
    for (i = 0; i < 3; i = i + 1) if (i == 0) $display("0"); else if (i == 1) $display("1"); else $display("more");
  end
endmodule
//= b
//= d
//= 0
//= 1
//= more
