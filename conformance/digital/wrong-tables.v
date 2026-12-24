// clauses: 8.1.4
//! invalid-format 3
primitive p(y, a); output y; input a; table 0 0 : 1; endtable endprimitive
module t; wire y; p (y, 1'b1); endmodule
