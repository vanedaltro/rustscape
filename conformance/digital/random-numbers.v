// clauses: 17.9, 17.9.1, 17.9.2
// The published numbers for the first calls; the distributions keep to their limits.
module t; integer s = 1, i, n, bad = 0; real sum = 0; initial begin
    $display("%h", $random); $display("%h", $random);
    for (i = 0; i < 4000; i = i + 1) begin n = $dist_uniform(s, -3, 5); if (n < -3 || n > 5) bad = bad + 1; sum = sum + n; end
    $display("%0d %b", bad, sum / 4000 > 0.8 && sum / 4000 < 1.2); sum = 0;
    for (i = 0; i < 4000; i = i + 1) sum = sum + $dist_normal(s, 100, 10) + $dist_exponential(s, 50) + $dist_poisson(s, 20);
    $display("%b", sum / 4000 > 165 && sum / 4000 < 175);
  end
endmodule
//= 12153524
//= c0895e81
//= 0 1
//= 1
