// clauses: 7.1.3, 7.4, 7.14
module t; reg d = 1, c = 0; wire y, n; bufif1 #(3, 4, 5) (y, d, c); notif0 (n, d, c);
  initial begin #10 $display(n); c = 1; #10 d = 0; #10 c = 0; end
endmodule
//= 0
//@ t.y 0=x 5=z 13=1 24=0 35=z
