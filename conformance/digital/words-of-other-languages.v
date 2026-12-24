// clauses: 3.7.2
// Words that only Verilog-AMS reserves are names here.
module t; reg ground, analog, branch, from; reg [3:0] min, exp, units; wire potential = ground;
  function [3:0] abs(input [3:0] flow); abs = flow; endfunction
  initial begin
    ground = 1; analog = 0; branch = 1; from = 0; min = 3; exp = abs(min) + 1; units = 7;
    #1 $display("%b%b%b%b%b %0d %0d", ground, analog, branch, from, potential, exp, units);
  end
endmodule
//= 10101 4 7
