// clauses: 17.1.2, 17.1.3
module t; reg [3:0] a = 0; initial begin $monitor("%0t %0d", $time, a); $strobe("s %0d", a); a = 1; #2 a = 2; a = 3; #2 $monitoroff; a = 4; #2 $monitoron; #1 a = 4; #1 a = 5; end
endmodule
//= s 1
//= 0 1
//= 2 3
//= 6 4
//= 8 5
