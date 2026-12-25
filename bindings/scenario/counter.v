// Counts while it is enabled, and shows the count on a bus with other drivers.
`timescale 1ns / 100ps
module counter(input enable, inout [3:0] bus);
  parameter LAST = 5;
  reg clock = 0;
  reg [3:0] count = 0;
  reg signed [7:0] level = -3;
  reg [7:0] store [0:3];
  real share = 0;
  event full;

  assign bus = enable ? count : 4'bz;

  always #2.5 clock = ~clock;
  always @(posedge clock)
    if (enable) begin
      count <= count + 1;
      store[count[1:0]] <= 3 * count;
      level <= level - 1;
      share = share + 0.125;
      if (count == LAST) begin
        -> full;
        $display("full at %0d", count);
        $stop;
      end
    end
  initial #100 $finish;
endmodule
