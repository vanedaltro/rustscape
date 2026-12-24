// clauses: 17.2.9
module t; reg [7:0] m [0:7]; reg [3:0] b [3:0]; integer i;
  initial begin
    $readmemh("contents.hex", m); for (i = 0; i < 8; i = i + 1) $write("%h ", m[i]); $write("\n");
    $readmemb("contents.bin", b, 2, 1); $display("%b %b %b %b", b[0], b[1], b[2], b[3]);
  end
endmodule
//= 01 a0 xx xx 3x ff xx xx
//= xxxx 0z10 0001 xxxx
