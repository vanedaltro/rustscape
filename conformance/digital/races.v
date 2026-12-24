// clauses: 11.4.1, 11.4.2, 11.5
// own rule: Of several processes for one event, the first in the text runs first.
module t; reg c = 0; reg [7:0] v = 0; always @c v = v + 1; always @c v = v * 2; always @c v = v + 3;
  initial begin #1 c = 1; #1 $display("%0d", v); c = 0; #1 $display("%0d", v); end
endmodule
//= 5
//= 15
