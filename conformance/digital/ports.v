// clauses: 12.3, 12.3.1, 12.3.2, 12.3.3, 12.3.4, 12.3.5, 12.3.6, 12.3.8, 12.3.9, 12.3.11
module old(a, .b({p, q}), c); input signed [3:0] a; output p, q; inout c; assign p = a < 0, q = a[0]; assign c = q ? 1'b0 : 1'bz; endmodule
module new(input wire signed [3:0] a, output reg [4:0] y, z); always @* begin y = a; z = a + 1; end endmodule
module t; reg [3:0] v; wire [1:0] o; tri1 c; wire [4:0] y, z; old x(v, o, c); new n(.z(z), .a(v), .y(y));
  initial begin v = 4'b1001; #1 $display("%b %b %b %b", o, c, y, z); v = 2; #1 $display("%b %b %b %b", o, c, y, z); end
endmodule
//= 11 0 11001 11010
//= 00 1 00010 00011
