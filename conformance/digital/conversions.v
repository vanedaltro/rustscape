// clauses: 17.8
module t; real r; reg [63:0] b; integer i;
  initial begin
    b = $realtobits(-2.0); $display("%h", b); r = $bitstoreal(64'h3ff8000000000000); $display(r);
    i = $rtoi(2.9); $display("%0d", i); r = $itor(-3); $display(r / 2);
  end
endmodule
//= c000000000000000
//= 1.5
//= 2
//= -1.5
