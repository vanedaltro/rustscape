// clauses: 6.1.3
// Pulses that are shorter than the delay are lost.
module t; reg a = 0; wire #4 y = a; wire z; assign #(2, 6) z = a;
  initial begin #10 a = 1; #3 a = 0; #10 a = 1; #20 a = 0; end
endmodule
//@ t.y 0=x 4=0 27=1 47=0
//@ t.z 0=x 6=0 12=1 19=0 25=1 49=0
