// clauses: 3.2, 3.3, 3.4, 3.7, 3.7.1, 3.7.2, 3.7.3, 3.7.4, 3.8
// Escaped names, comments, attributes and names that differ in case only.
(* top = 1 *) module t; /* a block
comment */ reg \a+b ; reg \plain ; reg Case, case_; // the rest
  initial begin
    \a+b = 1; plain = 0; Case = 1; case_ = 0;
    $display("%b%b%b%b", \a+b , \plain , Case & (* mode *) 1'b1, case_);
  end
endmodule
//= 1010
