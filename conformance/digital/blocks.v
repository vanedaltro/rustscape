// clauses: 9.8, 9.8.1, 9.8.2, 9.8.3, 9.8.4
module t; reg r = 0;
  initial begin
    fork begin #5 $display("b %0t", $time); end #2 $display("a %0t", $time); begin : c reg [3:0] own; own = 7; #9 $display("c %0t %0d", $time, own); end join
    $display("d %0t %0d", $time, c.own);
  end
endmodule
//= a 2
//= b 5
//= c 9 7
//= d 9 7
