// clauses: 17.11
module t; initial begin $display("%0d %0d %0d", $clog2(1), $clog2(8), $clog2(9)); $display("%0.4f %0.4f %0.4f", $ln(2.0), $exp(1), $sqrt(2)); $display("%0.4f %0.4f %0.1f %0.1f", $sin(1), $atan2(1, 2), $floor(-1.5), $ceil(-1.5)); $display("%0.4f %0.4f", $hypot(3, 4), $tanh(0.5)); end
endmodule
//= 0 3 4
//= 0.6931 2.7183 1.4142
//= 0.8415 0.4636 -2.0 -1.0
//= 5.0000 0.4621
