// clauses: 14
//! unsupported 4
module t(input a, output y); buf (y, a);
  specify (a => y) = 2; endspecify
endmodule
