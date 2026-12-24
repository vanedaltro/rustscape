// clauses: 17.2.3
module t; reg [8*12:1] s; initial begin $sformat(s, "n=%0d", 12); $display("%0s", s); $swrite(s, 4'd3, "b"); $display("%0s", s); end
endmodule
//= n=12
//=  3b
