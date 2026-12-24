//! Values, sizes and signs of expressions.

use crate::common::{errors, run, say};

/// Shows expressions in binary, one in each line.
fn binary(declarations: &str, expressions: &[&str]) -> Vec<String> {
    let lines: Vec<String> = expressions.iter().map(|one| format!("$displayb({one});")).collect();
    let lines = lines.join("\n");
    say(declarations, &lines).lines().map(str::to_owned).collect()
}

fn check(declarations: &str, pairs: &[(&str, &str)]) {
    let expressions: Vec<&str> = pairs.iter().map(|(one, _)| *one).collect();
    let found = binary(declarations, &expressions);
    assert_eq!(found.len(), pairs.len());
    for ((expression, expected), found) in pairs.iter().zip(found) {
        assert_eq!(found, *expected, "{expression}");
    }
}

#[test]
fn operators_follow_their_truth_tables() {
    let own = "reg [3:0] a = 4'b01xz, b = 4'b0011; reg signed [3:0] m = -4'sd3;";
    check(
        own,
        &[
            ("a & b", "00xx"),
            ("a | b", "0111"),
            ("a ^ b", "01xx"),
            ("a ~^ b", "10xx"),
            ("~a", "10xx"),
            ("&a", "0"),
            ("|a", "1"),
            ("^a", "x"),
            ("~&b", "1"),
            ("~|b", "0"),
            ("!a", "0"),
            ("!2'b0x", "x"),
            // One bit differs for certain.
            ("a == b", "0"),
            ("a === 4'b01xz", "1"),
            ("a !== b", "1"),
            ("a == 4'b01x0", "x"),
            ("b != 4'b0111", "1"),
            ("b != 4'bx011", "x"),
            ("a + b", "xxxx"),
            ("b / 4'd0", "xxxx"),
            ("m < 0", "1"),
            ("m < 4'd0", "0"),
            ("m >>> 1", "1110"),
            ("m >> 1", "0110"),
            ("b << 2", "1100"),
            ("b << 1'bx", "xxxx"),
            ("1'bx ? 4'b0011 : 4'b0101", "0xx1"),
            ("1'b0 && a[1]", "0"),
            ("1'b1 || a[1]", "1"),
            ("1'b1 && a[1]", "x"),
            ("{a, b[1:0]}", "01xz11"),
            ("{2{a[3:2], 1'b1}}", "011011"),
            ("3 > 2 > 1", "0"),
            ("-7 / 2", "11111111111111111111111111111101"),
            ("-7 % 4", "11111111111111111111111111111101"),
        ],
    );
}

#[test]
fn sizes_come_from_the_whole_expression() {
    let own = "reg [3:0] a = 15, b = 1; reg [7:0] w; reg signed [3:0] s = -1; reg [4:0] sum;";
    check(
        own,
        &[
            ("a + b", "0000"),
            ("{a + b}", "0000"),
            ("a + b + 5'd0", "10000"),
            ("(a + b) >> 1", "0000"),
            ("(a + b + 0) >> 1", "00000000000000000000000000001000"),
            ("s + 8'sd0", "11111111"),
            ("s + 8'd0", "00001111"),
            ("$signed(a) + 8'sd0", "11111111"),
            ("1 ? s : 8'sd0", "11111111"),
            ("a == 5'b11111", "0"),
            ("s == 5'sb11111", "1"),
            ("~a == 0", "0"),
            ("a - 5'd16", "11111"),
            ("4'd9 * 4'd2", "0010"),
            ("2 ** 3", "00000000000000000000000000001000"),
            ("a[0] + a[1]", "0"),
        ],
    );
    let text = "sum = a + b; w = s; $displayb(sum); $displayb(w); w = a; $displayb(w); \
        w = ~a; $displayb(w); w = 300; $displayb(w); w = 'bz; $displayb(w); w = 2.5; \
        $displayb(w); w = \"ab\"; $display(\"%s\", w);";
    assert_eq!(
        say(own, text),
        "10000\n11111111\n00001111\n11110000\n00101100\nzzzzzzzz\n00000011\nb\n"
    );
}

#[test]
fn selects_bits_and_elements() {
    let own = "reg [7:0] v = 8'b1100_0101; reg [0:7] u = 8'b1100_0101; reg [7:0] m [2:5]; \
        reg [3:0] n [0:1][3:0]; integer i; wire [11:4] w = 8'h5a;";
    let text = "i = 2; $displayb(v[i],, u[i],, v[9],, v[i +: 3],, v[i -: 3],, u[i +: 3],, \
        u[i -: 3]); m[5] = 8'h33; m[i] = 8'h0f; m[7] = 1; m[i][1:0] = 2'b0x; m[5][i] = 1; \
        $displayb(m[5],, m[2],, m[3],, m[6]); n[1][2] = 5; n[0][2] = 6; $display(n[1][2],, \
        n[0][2],, n[1][3]); #1 $displayb(w[i + 2],, w[5],, w[11:8]); v[i +: 2] = 2'b10; \
        v[0 -: 2] = 2'b01; v[9] = 0; $displayb(v);";
    // `v[0 -: 2]` puts the upper bit into bit 0; the other one does not exist.
    assert_eq!(
        say(own, text),
        "1 0 x 001 101 000 110\n00110111 0000110x xxxxxxxx xxxxxxxx\n 5  6  x\n0 1 0101\n11001000\n"
    );
}

#[test]
fn numbers_and_reals_mix() {
    let own = "real r; integer i; time t; reg [63:0] b;";
    let text = "r = 7 / 2; $display(r); r = 7 / 2.0; $display(r); i = 2.5; $display(i); i = -2.5; \
        $display(i); i = $rtoi(-2.9); $display(i); r = $itor(3) / 2; $display(r); \
        $display(1.5 < 2, 2 ** 0.5 > 1.4, !0.0); b = $realtobits(1.0); $display(\"%h\", b); \
        $display($bitstoreal(b)); $display($clog2(1), $clog2(9)); r = (1 / 2) + 0.5; \
        $display(r); $display($sqrt(16.0), $pow(2, 10));";
    assert_eq!(
        say(own, text),
        "3\n3.5\n          3\n         -3\n         -2\n1.5\n111\n3ff0000000000000\n1\n          0          4\n0.5\n41024\n"
    );
}

#[test]
fn formats_values() {
    let own = "reg [11:0] a = 12'habc; reg [3:0] x = 4'b1x0z; reg signed [7:0] s = -5; wire w; \
        assign (pull1, strong0) w = 1;";
    let text = "$display(\"%h|%o|%b|%d|%0d|%5d|%-6d|%x\", a, a, a, a, a, a, a, x); \
        $display(\"%d|%0d|%d|%%|%c|%s|%m\", s, s, x, 8'd65, \"hi\"); $write(a); $write(\"-\"); \
        $displayh(a,,s); #1 $display(\"%v %v\", w, x[2]); $display(\"%e %f %g %5.1f\", 1.5, 1.5, \
        1.5, 2.25); $display;";
    assert_eq!(
        say(own, text),
        "abc|5274|101010111100|2748|2748| 2748|2748  |X\n  -5|-5| X|%|A|hi|t\n2748-abc fb\n\
         Pu1 StX\n1.500000e+00 1.500000 1.5   2.2\n\n"
    );
}

#[test]
fn constant_functions_run_before_the_design() {
    let text = "module t; parameter N = 100; localparam W = bits(N), F = fact(5);\n\
        function integer bits(input integer n); begin bits = 0; while (n > 0) begin \
        bits = bits + 1; n = n >> 1; end end endfunction\n\
        function automatic integer fact(input integer n); fact = n < 2 ? 1 : n * fact(n - 1);\n\
        endfunction\nreg [W-1:0] v; initial begin v = ~0; $display(\"%b %0d\", v, F); end endmodule";
    assert_eq!(run(text), "1111111 120\n");
}

#[test]
fn random_numbers_follow_the_standard() {
    let text = "$display(\"%h\", $random); $display(\"%h\", $random); s = 0; \
        $display(\"%h\", $random(s)); r = $random(s); $display(\"%h\", r); \
        r = $dist_uniform(s, 3, 3); $display(r);";
    // The first numbers are known from other simulators.
    assert_eq!(say("integer s, r;", text), "12153524\nc0895e81\n12153524\nc0895e81\n          3\n");
}

#[test]
fn finds_mistakes_in_expressions() {
    for (body, code) in [
        ("reg [3:0] a; initial a = {1, 2'd1};", "wrong-size"),
        ("reg [3:0] a; initial a = b;", "unknown-name"),
        ("reg [3:0] a; initial a = a[1.5];", "type-mismatch"),
        ("reg [3:0] a; initial a = 1.5 % 2;", "type-mismatch"),
        ("reg [3:0] a; initial a = a[0:3];", "index-range"),
        ("reg [3:0] a [0:1]; initial a = 0;", "index-range"),
        ("reg [70000:0] a;", "too-large"),
        ("reg a; initial a = 4'b2;", "invalid-number"),
        ("reg a; reg [a:0] b;", "not-constant"),
        ("reg a; initial a = $foo(1);", "unknown-function"),
        ("initial $display(\"%d\");", "wrong-arguments"),
        ("initial $display(\"%q\", 1);", "invalid-format"),
        ("wire w; initial w = 1;", "invalid-target"),
        ("reg r; assign r = 1;", "invalid-target"),
    ] {
        let found = errors(&format!("module t;\n{body}\nendmodule"));
        assert!(found.iter().any(|(own, _)| own == code), "{body}: {found:?}");
    }
}

#[test]
fn values_repeated_zero_times_disappear_beside_others() {
    let text = "parameter P = 8; reg [7:0] a = 8'h5a;";
    assert_eq!(
        say(text, "$displayb({{8-P{1'b1}}, a[P-1:0]}, {2{{0{a}}, 2'b10}});"),
        "010110101010\n"
    );
    for alone in ["{0{1'b1}}", "{{0{1'b1}}}", "{{0{1'b1}}, {0{2'b01}}}", "{2{{0{1'b1}}}}"] {
        let found = errors(&format!("module t; initial $display({alone}); endmodule"));
        assert_eq!(found.len(), 1, "{alone}: {found:?}");
        assert_eq!(found[0].0, "invalid-value", "{alone}");
    }
}

#[test]
fn operands_that_cannot_matter_are_skipped() {
    let text = "integer n = 0; reg r; function f(input x); begin n = n + 1; f = x; end endfunction";
    let shown = |code: &str| say(text, &format!("r = {code}; $display(\"%b %0d\", r, n);"));
    for (code, expected) in [
        ("0 && f(1)", "0 0\n"),
        ("1 || f(1)", "1 0\n"),
        ("1'bx && f(0)", "0 1\n"),
        ("1 ? f(1) : f(0)", "1 1\n"),
        ("1'bx ? f(1) : f(1)", "1 2\n"),
    ] {
        assert_eq!(shown(code), expected, "{code}");
    }
}
