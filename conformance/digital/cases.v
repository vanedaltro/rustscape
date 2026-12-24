// clauses: 9.5, 9.5.1, 9.5.2
module t; reg [2:0] v; integer i;
  initial begin
    for (i = 0; i < 4; i = i + 1) begin
      v = i; if (i == 3) v = 3'b0x1;
      case (v) 0, 1: $display("low"); 3'b0x1: $display("odd"); default: $display("else"); endcase
    end
    casez (3'b1z0) 3'b0??: $display("no"); 3'b110: $display("z fits"); endcase
    casex (3'b1x0) 3'b0??: $display("no"); 3'b110: $display("x fits"); endcase
    case (1) v[2]: $display("two"); v[0]: $display("zero"); endcase
  end
endmodule
//= low
//= low
//= else
//= odd
//= z fits
//= x fits
//= zero
