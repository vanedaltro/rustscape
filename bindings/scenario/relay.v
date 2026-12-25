// Switches off 10 us after the voltage is high, and on 10 us after it is low.
`timescale 1us / 1ns
module relay(input high);
  reg on = 1;
  integer switched = 0;

  always @(high) begin
    #10 on = ~high;
    switched = switched + 1;
  end
endmodule
