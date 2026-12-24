// clauses: 12.4, 12.4.1, 12.4.2, 12.4.3
module t; parameter N = 3; genvar i, j; wire [N*2-1:0] w;
  generate
    for (i = 0; i < N; i = i + 1) begin : row for (j = 0; j < 2; j = j + 1) begin : col localparam K = i * 2 + j; assign w[K] = i > j; end end
    if (N == 3) begin reg [1:0] own = 2; end else begin reg none; end case (N) 1: wire a; 2, 3: begin : pick reg b = 1; end endcase
  endgenerate
  initial #1 $display("%b %0d %b %0d", w, genblk2.own, pick.b, row[2].col[1].K);
endmodule
//= 110100 2 1 5
