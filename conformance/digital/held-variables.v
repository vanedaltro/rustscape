// clauses: 9.3, 9.3.1, 9.3.2
module t; reg [3:0] q = 0, d = 3; wire w; assign w = 0;
  initial begin
    assign q = d; q = 9; #1 $display("%0d", q); d = 4; #1 $display("%0d", q); deassign q; #1 $display("%0d", q);
    force q = 1; force w = 1; q = 2; #1 $display("%0d %b", q, w); release q; release w; #1 $display("%0d %b", q, w);
  end
endmodule
//= 3
//= 4
//= 4
//= 1 1
//= 1 0
