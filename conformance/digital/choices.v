// clauses: 5.1.13, 5.1.14
module t; reg c = 1'bx; reg [3:0] a = 4'b0011;
  initial begin
    $display("%b %b", c ? 4'b0101 : 4'b0110, 1 ? 4'd1 : 4'd2); $display("%b", {a, 2'b0z, a[1]});
    $display("%b", {3{2'b01}}); $display("%0d", {a, {2{a}}}); {c, a} = 5'b1_1010; $display("%b %b", c, a);
    $display("%b", {{0{1'b1}}, a});
  end
endmodule
//= 01xx 0001
//= 00110z1
//= 010101
//= 819
//= 1 1010
//= 1010
