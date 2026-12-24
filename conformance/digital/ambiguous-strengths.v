// clauses: 7.10.2, 7.10.3, 7.10.4
// A driver that may be off cannot decide against a certain one.
module t; reg en = 1'bx; wire a, b, c;
  bufif1 (strong1, strong0) (a, 1'b1, en);
  bufif1 (pull1, pull0) (b, 1'b1, en); assign b = 0;
  bufif1 (strong1, strong0) (c, 1'b1, en); assign (weak1, weak0) c = 1;
  initial #1 $display("%v %b %b", a, b, c);
endmodule
//= StH 0 1
