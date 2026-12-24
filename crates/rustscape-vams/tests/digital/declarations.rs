//! Modules, parameters, ports and generated blocks.

use crate::common::{engine, engine_with, errors, letters, run, written};

#[test]
fn parameters_reach_instances_in_three_ways() {
    let text = "module leaf #(parameter W = 1, parameter [3:0] V = 1, localparam D = 2 * W);\n\
        initial $display(\"%m %0d %0d %0d\", W, V, D); endmodule\n\
        module t; leaf a(); leaf #(3) b(); leaf #(.V(20), .W(4)) c(); leaf #(5) d();\n\
        defparam d.W = 6; defparam c.V = 7; endmodule";
    assert_eq!(run(text), "t.a 1 1 2\nt.b 3 1 6\nt.c 4 7 8\nt.d 6 1 12\n");
}

#[test]
fn defparam_can_change_the_hierarchy() {
    let text = "module t; parameter N = 1; genvar i; generate for (i = 0; i < N; i = i + 1) begin : g\n\
        parameter K = 10 * i; initial $display(\"%m %0d\", K); end endgenerate endmodule\n\
        module top; t u(); defparam u.N = 3; defparam u.g[2].K = 5; endmodule";
    assert_eq!(run(text), "top.u.g[0] 0\ntop.u.g[1] 10\ntop.u.g[2] 5\n");
}

#[test]
fn values_from_outside_change_parameters() {
    let text = "module t; parameter N = 1; parameter M = \"no\"; u #(4) u(); initial \
        $display(\"%0d %s\", N, M); endmodule module u; parameter P = 0; \
        initial $display(\"%h\", P); endmodule";
    let mut engine = engine_with(text, &[("N", "'h1F"), ("M", "\"yes\""), ("u.P", "8'd255")]);
    assert_eq!(written(&mut engine, 1), "ff\n31 yes\n");
    let program = rustscape_vams::Project::new().source("t.v", text).parse();
    let wrong = program.digital(&[], &[("X", "1")]).unwrap_err();
    assert_eq!(wrong[0].code.as_deref(), Some("unknown-parameter"));
}

#[test]
fn ports_connect_by_order_and_name() {
    let text = "module add(a, b, .sum({c, s})); input [3:0] a, b; output c; output [3:0] s;\n\
        assign {c, s} = a + b; endmodule\n\
        module t; reg [3:0] x = 9, y = 8; wire [4:0] p, q; wire [3:0] hi; wire lo;\n\
        add one(x, y, p); add two(.b(y), .a(4'd1), .sum({hi, lo})); \n\
        initial #1 $display(\"%0d %0d %b\", p, hi, lo); endmodule";
    assert_eq!(run(text), "17 4 1\n");
}

#[test]
fn inouts_and_buses_share_a_net() {
    let text = "module drive(inout [1:0] b, input en, input [1:0] d); assign b = en ? d : 2'bz; endmodule\n\
        module t; wire [3:0] bus; reg [1:0] en = 1; drive low(bus[1:0], en[0], 2'b01);\n\
        drive high(bus[2:1], en[1], 2'b11); initial begin #1 $displayb(bus); en = 3; #1 \
        $displayb(bus); en = 2; #1 $displayb(bus); end endmodule";
    // Bits 1: 0 against 1 is unknown.
    assert_eq!(run(text), "zz01\nz1x1\nz11z\n");
}

#[test]
fn a_bus_with_conflicting_drivers_is_unknown() {
    let text = "module t; reg [1:0] a = 2'b01, b = 2'b11; wire [1:0] w; wand [1:0] n; wor [1:0] o;\n\
        assign w = a; assign w = b; assign n = a; assign n = b; assign o = a; assign o = b;\n\
        wire s; assign (strong1, weak0) s = 1; assign (pull1, pull0) s = 0;\n\
        tri1 u; tri0 d; supply1 one; trireg k; reg e = 1; assign k = e ? 1'b0 : 1'bz;\n\
        initial begin #1 $displayb(w,, n,, o,, s,, u, d, one, k); e = 0; #1 $displayb(k); end endmodule";
    assert_eq!(run(text), "x1 01 11 1 1010\n0\n");
}

#[test]
fn generate_chooses_and_repeats() {
    let text = "module t; parameter KIND = 2, N = 4; wire [N:0] c; reg [N-1:0] a = 4'b0111; assign c[0] = 1;\n\
        genvar i; for (i = 0; i < N; i = i + 1) begin : s wire x; assign x = a[i]; assign c[i + 1] = c[i] & x; end\n\
        case (KIND) 1: initial $display(\"one\"); 2, 3: begin : two initial $display(\"%m\"); end\n\
        default: nothing n(); endcase\n\
        if (N > 9) nothing m(); else if (N > 3) initial $display(\"%m\");\n\
        initial #1 $displayb(c,, s[2].x,, s[3].x); endmodule";
    assert_eq!(run(text), "t.two\nt.genblk3\n01111 1 0\n");
}

#[test]
fn arrays_of_instances_share_or_split_buses() {
    let text = "module inv(output y, input a, input en); assign y = en ? ~a : 1'b0; endmodule\n\
        module t; reg [3:0] a = 4'b0101; reg en = 1; wire [3:0] y, z; inv u[3:0](y, a, en);\n\
        and g[0:3](z, a, 4'b0110); initial #1 $displayb(y,, z); endmodule";
    // The last index of the range belongs to the lowest bits.
    assert_eq!(run(text), "1010 0100\n");
}

#[test]
fn names_are_found_upwards_and_downwards() {
    let text = "module t; reg [7:0] v = 1; u u(); task shout; $display(\"task\"); endtask\n\
        initial begin #1 $display(u.w,, t.u.b.k,, u.b.k); u.w = 9; #2 $display(u.w); end endmodule\n\
        module u; reg [7:0] w = 5; initial begin : b reg [7:0] k; k = 7; #2 $display(t.v); shout; \
        $display(\"%m\"); end endmodule";
    assert_eq!(run(text), "  5   7   7\n  1\ntask\nt.u.b\n  9\n");
}

#[test]
fn widths_adapt_at_ports() {
    let text = "module w(input [7:0] a, output [3:0] y); assign y = a[7:4]; endmodule\n\
        module t; wire [7:0] y; w u(4'b1111, y); initial #1 $displayb(u.a,, y); endmodule";
    assert_eq!(run(text), "00001111 00000000\n");
}

#[test]
fn unconnected_inputs_float_or_are_pulled() {
    let text = "module a(input x); endmodule\n`unconnected_drive pull1\nmodule b(input x); endmodule\n\
        `nounconnected_drive\nmodule t; a a(); b b(.x()); endmodule";
    let mut engine = engine(text);
    engine.advance(1).unwrap();
    assert_eq!([letters(&engine, "t.a.x"), letters(&engine, "t.b.x")], ["z", "1"]);
}

#[test]
fn implicit_nets_have_the_default_type() {
    let text = "`default_nettype wand\nmodule t; assign w = 1; assign w = 0; not (n, w); \
        initial #1 $displayb(w, n); endmodule";
    assert_eq!(run(text), "01\n");
    let none = errors("`default_nettype none\nmodule t; assign w = 1; endmodule");
    assert_eq!(none[0].0, "unknown-name");
}

#[test]
fn finds_mistakes_in_the_hierarchy() {
    for (body, code) in [
        ("m m(); endmodule module m(a); endmodule module n;", "no-direction"),
        ("m m(1, 2); endmodule module m(input a);", "wrong-arguments"),
        ("m m(.b(1)); endmodule module m(input a);", "unknown-port"),
        ("m m(.a(1), .a(1)); endmodule module m(input a);", "duplicate-value"),
        ("m #(.Q(1)) m(); endmodule module m(input a);", "unknown-parameter"),
        ("reg r; m m(r); endmodule module m(output a);", "invalid-target"),
        ("mm m(); endmodule module m;", "unknown-module"),
        ("reg a; wire a;", "duplicate-name"),
        ("t u();", "recursive-module"),
        ("defparam x.y = 1;", "unused-override"),
        ("uwire u; assign u = 1; assign u = 0;", "several-drivers"),
        ("genvar i; for (i = 0; i < 2; i = i) begin : g end", "duplicate-name"),
        ("wire [3:0] a; m m(a); endmodule module m(input real a);", "misplaced"),
    ] {
        let found = errors(&format!("module t;\n{body}\nendmodule"));
        assert!(found.iter().any(|(own, _)| own == code), "{body}: {found:?}");
    }
}
