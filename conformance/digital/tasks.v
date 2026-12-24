// clauses: 10.1, 10.2, 10.2.1, 10.2.2, 10.2.3
// Variables of a task are shared by its calls, unless it is automatic.
module t; integer s, calls = 0;
  task add(input integer a, b, output integer sum); begin calls = calls + 1; #1 sum = a + b; end endtask
  task keep; reg [3:0] n; begin if (n === 4'bx) n = 0; n = n + 1; $display("keep %0d", n); end endtask
  task automatic fresh; reg [3:0] n; begin if (n === 4'bx) n = 0; n = n + 1; $display("fresh %0d", n); end endtask
  task automatic later(input integer k); begin #k $display("%0t %0d", $time, k); end endtask
  initial begin
    add(2, 3, s); $display("%0d %0d", s, calls); keep; keep; fresh; fresh; fork later(5); later(2); join
  end
endmodule
//= 5 1
//= keep 1
//= keep 2
//= fresh 1
//= fresh 1
//= 3 2
//= 6 5
