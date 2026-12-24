// clauses: 12.5, 12.6, 12.7
module t; integer v = 1; a x(); initial begin #2 $display("%0d %0d", x.y.v, t.x.v); x.y.v = 8; end endmodule
module a; integer v = 2; b y(); task say; $display("task %0d", v); endtask endmodule
module b; integer v = 3; initial begin #1 say; $display("%0d", a.v); begin : c integer v; v = 4; $display("%0d %0d", v, b.v); end #2 $display("%0d", v); end
endmodule
//= task 2
//= 2
//= 4 3
//= 3 2
//= 8
