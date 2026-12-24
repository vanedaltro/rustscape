// clauses: 3.6, 5.2.3
module t; reg [8*5:1] s; reg [8*3:1] u;
  initial begin
    s = "abc"; $display("<%s>", s); u = "abcde"; $display("<%s>", u); $display("%h", "A\tB");
    $display("%0d", "a" < "b"); $display("tab\\ \"q\" \101"); s = {"x", "y"}; $display("%0s", s);
  end
endmodule
//= <  abc>
//= <cde>
//= 410942
//= 1
//= tab\ "q" A
//= xy
