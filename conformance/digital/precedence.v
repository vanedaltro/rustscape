// clauses: 5.1, 5.1.2, 5.1.4
module t; integer n = 0; function f(input x); begin n = n + 1; f = x; end endfunction
  initial begin
    $display("%0d %0d %0d", 2 + 3 * 4, 10 - 4 - 3, 1 << 2 + 1); $display("%0d", 6 & 3 == 3);
    $display("%0d", 1 ? 2 : 0 ? 3 : 4); $display("%0d", -2 ** 2); $display("%b", !1 == 0);
    $display("%b", 1 | 0 && 0);
  end
endmodule
//= 14 3 8
//= 0
//= 2
//= 4
//= 1
//= 0
