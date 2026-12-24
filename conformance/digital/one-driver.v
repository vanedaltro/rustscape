// clauses: 4.6.5
module t; uwire a; assign a = 1; initial #1 $display(a);
endmodule
//= 1
