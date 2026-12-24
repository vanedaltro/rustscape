// clauses: 4.6.3, 7.13.2, 7.14.2
// The net keeps its last value for 20 units and then loses it.
module t; reg d = 1, on = 1; trireg (large) keep; trireg #(0, 0, 20) lose;
  bufif1 (keep, d, on), (lose, d, on);
  initial begin
    #10 on = 0; d = 0; #1 $display("%v %v", keep, lose); #18 $display("%b", lose);
    #2 $display("%b %b", keep, lose);
  end
endmodule
//= La1 Me1
//= 1
//= 1 x
