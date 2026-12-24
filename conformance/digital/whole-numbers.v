// clauses: 3.5, 3.5.1
module t;
  initial begin
    $display("%b", 6'b10_01); $display("%b", 4'hx); $display("%b", 8'bz1); $display("%b", 12'o7x1);
    $display("%0d", 'h1F); $display("%0d", 4'd18); $display("%0d", -8'sd5); $display("%0d", 'sb1);
    $display("%b", 5 'D 3); $display("%b", 8'bx);
  end
endmodule
//= 001001
//= xxxx
//= zzzzzzz1
//= 000111xxx001
//= 31
//= 2
//= -5
//= 1
//= 00011
//= xxxxxxxx
