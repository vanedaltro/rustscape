// clauses: 18.1, 18.1.1, 18.1.2, 18.1.3, 18.1.4, 18.1.5, 18.1.6, 18.2
// While the file pauses, all values count as unknown.
//@ dump
module t; reg a = 0; m u(); initial begin #1 $dumpfile("t.vcd"); $dumplimit(100000); $dumpvars(1, t); a = 1; #3 $dumpflush; $dumpoff; #1 a = 0; #1 $dumpon; #1 $dumpall; #1 a = 1; end endmodule
module m; reg b = 0; initial #2 b = 1;
endmodule
//@ t.a 1=1 4=x 6=0 7=0 8=1
//@ t.u.b
