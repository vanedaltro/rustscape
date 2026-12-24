//! Gates, primitives, strengths and delays.

use crate::common::{engine, errors, letters, run};

#[test]
fn gates_have_their_tables() {
    // Both inputs go through 0, 1, x and z.
    let text = "module t; reg a, b; wire [7:0] y; integer i, j; reg [3:0] v = 4'bzx10;\n\
        and (y[0], a, b); nand (y[1], a, b); or (y[2], a, b); nor (y[3], a, b); xor (y[4], a, b);\n\
        xnor (y[5], a, b); buf (y[6], a); not (y[7], a);\n\
        initial for (i = 0; i < 4; i = i + 1) for (j = 0; j < 4; j = j + 1) begin\n\
        a = v[i]; b = v[j]; #1 $displayb(y); end endmodule";
    let found = run(text);
    let rows: Vec<&str> = found.lines().collect();
    assert_eq!(rows.len(), 16);
    // Worked out from the tables: a, b, then y from not a down to a and b.
    let level = |row: usize| ['0', '1', 'x', 'x'][row];
    for (index, row) in rows.iter().enumerate() {
        let (a, b) = (level(index / 4), level(index % 4));
        let not = |v: char| match v {
            '0' => '1',
            '1' => '0',
            _ => 'x',
        };
        let and = match (a, b) {
            ('0', _) | (_, '0') => '0',
            ('1', '1') => '1',
            _ => 'x',
        };
        let or = match (a, b) {
            ('1', _) | (_, '1') => '1',
            ('0', '0') => '0',
            _ => 'x',
        };
        let xor = match (a, b) {
            ('x', _) | (_, 'x') => 'x',
            _ if a == b => '0',
            _ => '1',
        };
        let wanted: String =
            [not(a), a, not(xor), xor, not(or), or, not(and), and].into_iter().collect();
        assert_eq!(*row, wanted, "{a} {b}");
    }
}

#[test]
fn three_state_gates_may_be_off() {
    let text = "module t; reg d, e; wire p, q, r, s; bufif1 (p, d, e); bufif0 (q, d, e); \
        notif1 (r, d, e); notif0 (s, d, e); initial begin d = 1; e = 1; #1 $displayb(p, q, r, s); \
        e = 0; #1 $displayb(p, q, r, s); e = 1'bx; #1 $displayb(p, q, r, s); #1 \
        $display(\"%v %v\", p, r); e = 1; d = 1'bz; #1 $displayb(p); end endmodule";
    // With an unknown control, the output is H or L, which shows as x.
    assert_eq!(run(text), "1z0z\nz1z0\nxxxx\nStH StL\nx\n");
}

#[test]
fn delays_differ_for_each_edge_and_drop_short_pulses() {
    let text = "module t; reg a = 0; wire y, z; buf #(3, 5) (y, a); bufif1 #(1, 2, 4) (z, 1'b1, a);\n\
        initial $monitor(\"%0d %b %b\", $time, y, z);\n\
        initial begin #10 a = 1; #10 a = 0; #10 a = 1; #2 a = 0; #20 $finish; end endmodule";
    // The pulse of two units is too short for `y`; `z` turns on after 1 and
    // off after 4.
    assert_eq!(run(text), "0 x x\n4 x z\n5 0 z\n11 0 1\n13 1 1\n24 1 z\n25 0 z\n31 0 1\n36 0 z\n");
}

#[test]
fn nets_have_delays_and_charges_decay() {
    let text = "module t; reg a = 0, e = 1; wire #4 w; assign #2 w = a; trireg #(0, 0, 10) k; \
        assign k = e ? 1'b1 : 1'bz; initial begin #20 a = 1; #5 $displayb(w); #1 $displayb(w); \
        e = 0; #9 $displayb(k); #1 $displayb(k); end endmodule";
    assert_eq!(run(text), "0\n1\n1\nx\n");
}

#[test]
fn primitives_follow_their_tables() {
    let text = "primitive mux(y, s, a, b); output y; input s, a, b; table 0 1 ? : 1; 0 0 ? : 0; \
        1 ? 1 : 1; 1 ? 0 : 0; x 0 0 : 0; x 1 1 : 1; endtable endprimitive\n\
        primitive ff(output reg q = 1'b0, input d, input c); table\n\
        // d c : q : q+\n0 r : ? : 0; 1 r : ? : 1; ? (1?) : ? : -; ? (?0) : ? : -; * ? : ? : -; endtable endprimitive\n\
        module t; reg s, a, b; wire y; mux (y, s, a, b); reg d = 1, c = 0; wire q; ff #2 f(q, d, c);\n\
        initial begin s = 0; a = 1; b = 0; #1 $displayb(y); s = 1; #1 $displayb(y); s = 1'bx; \
        #1 $displayb(y); b = 1; #1 $displayb(y); $displayb(q); c = 1; #1 $displayb(q); #1 \
        $displayb(q); d = 0; #5 $displayb(q); c = 0; #5 c = 1; #5 $displayb(q); end endmodule";
    assert_eq!(run(text), "1\n0\nx\n1\n0\n0\n1\n1\n0\n");
}

#[test]
fn pulls_and_supplies_have_their_strengths() {
    let text = "module t; wire a, b, c; pullup (a); pullup (b); pulldown (supply0) (c); assign b = 0; \
        assign c = 1; endmodule";
    let mut engine = engine(text);
    engine.advance(1).unwrap();
    assert_eq!(["t.a", "t.b", "t.c"].map(|path| letters(&engine, path)), ["1", "0", "0"]);
}

#[test]
fn finds_mistakes_in_gates() {
    for (body, code) in [
        ("reg r; and (r, 1, 1);", "invalid-target"),
        ("wire w; bufif1 (w, 1);", "wrong-arguments"),
        ("wire w; and #(1, 2, 3) (w, 1, 1);", "wrong-arguments"),
        (
            "wire w; p (w); endmodule primitive p(o, i); output o; input i; table 0 : 1; endtable endprimitive module x;",
            "wrong-arguments",
        ),
        (
            "endmodule primitive p(o, i); output o; input i; table 0 0 : 1; endtable endprimitive module x;",
            "invalid-format",
        ),
        (
            "endmodule primitive p(o, i); output o; input i; table r : 1; endtable endprimitive module x;",
            "invalid-format",
        ),
        ("wire w; assign (highz1, highz0) w = 1;", "invalid-value"),
    ] {
        let found = errors(&format!("module t;\n{body}\nendmodule"));
        assert!(found.iter().any(|(own, _)| own == code), "{body}: {found:?}");
    }
}

#[test]
fn drivers_of_other_bits_of_a_net_do_not_disturb_each_other() {
    // `a` and `b` meet in the bits 3 and 2; `c` has the bits 7 and 6 alone.
    let text = "module t; wire [7:0] w; reg [3:0] a, b; reg [1:0] c;\n\
        assign w[3:0] = a; assign w[5:2] = b; assign w[7:6] = c;\n\
        initial begin a = 4'b0110; b = 4'b0001; c = 2'b10; #1 $displayb(w);\n\
        b = 4'b0010; #1 $displayb(w); force w[7] = 0; c = 2'b11; #1 $displayb(w);\n\
        release w[7]; #1 $displayb(w); end endmodule";
    assert_eq!(run(text), "10000110\n1000xx10\n0100xx10\n1100xx10\n");
}

#[test]
fn readers_of_some_bits_notice_their_changes() {
    let text = "module t; reg [129:0] v = 0; reg [7:0] i = 1; wire [1:0] fixed = v[64:63];\n\
        wire chosen = v[i]; wire both = v[0] ^ v[129];\n\
        initial begin #1 $displayb(fixed, chosen, both); v[64] = 1; #1 $displayb(fixed, chosen, both);\n\
        v = 0; v[63] = 1; v[1] = 1; #1 $displayb(fixed, chosen, both);\n\
        v[129] = 1; i = 129; #1 $displayb(fixed, chosen, both);\n\
        v[0] = 1; i = 130; #1 $displayb(fixed, chosen, both); end endmodule";
    assert_eq!(run(text), "0000\n1000\n0110\n0111\n01x0\n");
}

#[test]
fn a_gate_that_may_be_off_changes_after_its_shortest_delay() {
    // Such an output counts as unknown, although it can only be zero or off.
    let text = "module t; reg c = 1; wire o; bufif1 #(5, 7, 9) (o, 1'b0, c); \
        always @o $display(\"%0t %v\", $time, o); initial #20 c = 1'bx; endmodule";
    assert_eq!(run(text), "7 St0\n25 StL\n");
}
