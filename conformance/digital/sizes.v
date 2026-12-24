// clauses: 5.4, 5.4.1, 5.4.2, 5.6
// The carry is lost unless the context has a place for it.
module t; reg [3:0] a = 15, b = 1; reg [4:0] s; reg [7:0] w; reg signed [3:0] n = -3;
  initial begin
    s = a + b; $display("%0d", s); w = (a + b) >> 1; $display("%0d", w); w = {a + b}; $display("%0d", w);
    $display("%b", a + b); w = 9'h1ff; $display("%h", w); w = n; $display("%h", w); w = 4'sb1000; $display("%h", w);
    $display("%b%b", a + b == 0, a + b == 4'd0); $display("%b", a + b == 5'd16);
  end
endmodule
//= 16
//= 8
//= 0
//= 0000
//= ff
//= fd
//= f8
//= 01
//= 1
