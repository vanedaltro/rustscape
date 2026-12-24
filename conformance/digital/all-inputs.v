// clauses: 9.7.5
// The block sees all that it reads, also in functions' arguments and indices.
module t; reg a = 0, b = 0, s = 0; reg [3:0] v; reg [1:0] i; reg y, z;
  function inv(input x); inv = !x; endfunction always @* begin y = s ? inv(a) : b; end always @(*) z = v[i];
  initial begin
    v = 4'b0110; i = 0; #1 b = 1; #1 $display("%b%b", y, z); s = 1; i = 1; #1 $display("%b%b", y, z); a = 1; v = 0; #1 $display("%b%b", y, z);
  end
endmodule
//= 10
//= 11
//= 00
