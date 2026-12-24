// clauses: 17.5
//! unsupported 3
module t; reg [1:2] m [1:2]; reg a, b, y, z; initial $async$and$array(m, {a, b}, {y, z});
endmodule
