// clauses: 9.6
module t; integer i, n = 0;
  initial begin : all
    for (i = 3; i > 0; i = i - 1) n = n * 10 + i; $display("%0d", n); repeat (4) n = n / 2; $display("%0d", n);
    while (n > 5) n = n - 5; $display("%0d", n); forever begin #3 n = n + 1; if (n > 7) disable all; end
  end
  initial #100 $display("%0d %0d", n, i);
endmodule
//= 321
//= 20
//= 5
//= 8 0
