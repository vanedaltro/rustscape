// clauses: 7.1.1, 7.8
module t; wire a, b, c; pullup (a); pulldown (b); pullup (strong1) (c); assign (weak1, weak0) a = 0;
  nor (pull1, weak0) (b, 1'b0, 1'b0); initial #1 $display("%v %v %v", a, b, c);
endmodule
//= Pu1 PuX St1
