// clauses: 9.2.2, 11.1, 11.2, 11.3, 11.4
// Both registers read before either changes. A zero delay comes before that,
// and the end of the moment after it.
module t; reg clk = 0; reg [3:0] a = 1, b = 2;
  always @(posedge clk) a <= b; always @(posedge clk) b <= a;
  initial begin
    #5 clk = 1; $strobe("end %0d %0d", a, b); $display("active %0d %0d", a, b); #0 $display("zero %0d %0d", a, b);
    #1 a <= 7; a <= 8; #0 $display("%0d", a); #1 $display("%0d", a);
  end
endmodule
//= active 1 2
//= zero 1 2
//= end 2 1
//= 2
//= 8
