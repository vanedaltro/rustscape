// clauses: 14, 15
//! unsupported 4
module t(input d, c);
  specify $setup(d, posedge c, 3); endspecify
endmodule
