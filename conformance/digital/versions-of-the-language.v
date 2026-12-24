// clauses: 19.11
// In the language of 1995, words such as `signed` are free.
`begin_keywords "1364-1995"
module t; reg signed, generate; initial begin signed = 1; generate = 0; $display("%b%b", signed, generate); end endmodule
`end_keywords
//= 10
