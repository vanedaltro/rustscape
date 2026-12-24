//! Procedures: the order of events, timing, tasks and loops.

use crate::common::{engine, errors, run, say, written};

#[test]
fn registers_swap_with_non_blocking_assignments() {
    // The scenario of the specification: both read the old values.
    let swap = |sign: &str| {
        run(&format!(
            "module t; reg clk = 0; reg [3:0] a = 3, b = 12;\n\
             always @(posedge clk) a {sign} b;\nalways @(posedge clk) b {sign} a;\n\
             initial begin #5 clk = 1; #1 $display(\"%0d %0d\", a, b); $finish; end endmodule"
        ))
    };
    assert_eq!(swap("<="), "12 3\n");
    // With `=`, the second process sees what the first one has done.
    assert_eq!(swap("="), "12 12\n");
}

#[test]
fn regions_follow_each_other() {
    let text = "a <= 1; #0 $display(\"inactive %b\", a); $strobe(\"end %b\", a); \
        a <= 0; a <= 1; $display(\"active %b\", a);";
    // `#0` comes before the updates of `<=`, `$strobe` after everything.
    let expected = "inactive 0\nactive 0\nend 1\n";
    assert_eq!(say("reg a = 0;", text), expected);
}

#[test]
fn last_non_blocking_assignment_wins() {
    let text = "a <= 1; a <= 2; a[3] <= 1; #1 $display(a); a <= #5 3; a <= #2 4; #3 $display(a); \
        #3 $display(a); a = #2 a + 1; $display(a, $time);";
    assert_eq!(say("reg [3:0] a;", text), "10\n 4\n 3\n 4                   9\n");
}

#[test]
fn races_have_the_same_result_each_time() {
    let text = "module t; reg clk = 0; integer log = 0;\n\
        always @(posedge clk) log = log * 10 + 1;\nalways @(posedge clk) log = log * 10 + 2;\n\
        always @(posedge clk) log = log * 10 + 3;\ninitial begin repeat (4) #1 clk = ~clk; end\n\
        initial #9 $display(\"%0d\", log); endmodule";
    let first = run(text);
    assert_eq!(first, "123123\n");
    for _ in 0..20 {
        assert_eq!(run(text), first);
    }
}

#[test]
fn delays_have_the_unit_of_their_module() {
    let text = "`timescale 1ns/100ps\nmodule t; b b();\ninitial begin #1.26 $display($realtime,, $time); \
        $timeformat(-12, 1, \" ps\", 10); $display(\"%t|\", $realtime); $printtimescale; \
        end endmodule\n`timescale 10ns/10ps\nmodule b; initial #0.125 $display(\"%t\", $realtime); \
        endmodule";
    let mut engine = engine(text);
    assert_eq!(engine.program().tick, -11);
    // 1.26 ns rounds to 1.3 ns; `b` waits for 1.25 ns.
    let expected = "                 125\n1.3                    1\n 1300.0 ps|\nTime scale of (t) is 1ns / 100ps\n";
    let shown = written(&mut engine, 1000);
    assert_eq!(shown, expected);
}

#[test]
fn events_and_edges() {
    let text = "module t; reg a = 0; reg [1:0] v = 0; event e; integer n = 0, p = 0, c = 0, m = 0;\n\
        always @(posedge a) p = p + 1;\nalways @(negedge a) n = n + 1;\n\
        always @(a or v) c = c + 1;\nalways @e m = m + 1;\nalways @(posedge v) $display(\"v %b\", v);\n\
        initial begin #1 a = 1; #1 a = 1'bx; #1 a = 1'bz; #1 a = 0; #1 v = 2; #1 v = 1; -> e; \
        #1 -> e; #1 $display(p,, n,, c,, m); end endmodule";
    // 0-1 and x... : rising 0-1 only; falling 1-x and z-0. `posedge` of a
    // vector looks at its lowest bit.
    assert_eq!(run(text), "v 01\n          1           2           6           2\n");
}

#[test]
fn waits_and_repeats() {
    let text = "module t; reg clk = 0; always #5 clk = ~clk; reg go = 0; integer i;\n\
        initial begin wait (go) $display(\"go\", $time); wait (go) $display(\"still\", $time);\n\
        i = repeat (3) @(posedge clk) 7; $display(i, $time); i <= repeat (2) @(negedge clk) 9;\n\
        $display(i, $time); #20 $display(i, $time); $finish; end\n\
        initial #12 go = 1; endmodule";
    // Rising at 5, 15, 25, 35; falling at 10, 20, 30, 40, 50.
    assert_eq!(
        run(text),
        "go                  12\nstill                  12\n          7                  35\n\
         \x20         7                  35\n          9                  55\n"
    );
}

#[test]
fn combinational_blocks_see_all_inputs() {
    let text = "module t; reg [3:0] a = 1, b = 2; reg s = 0; reg [3:0] y; reg [3:0] m [0:3]; reg [1:0] i = 0;\n\
        reg [3:0] z; always @* if (s) y = a; else y = b;\nalways @(*) z = m[i];\n\
        initial begin #1 $display(y); s = 1; #1 $display(y); a = 9; #1 $display(y); b = 7; #1 \
        $display(y); m[0] = 4; #1 $display(z); m[1] = 5; i = 1; #1 $display(z); end endmodule";
    assert_eq!(run(text), " x\n 1\n 9\n 9\n 4\n 5\n");
}

#[test]
fn case_statements_choose() {
    let own = "reg [3:0] v; reg [7:0] r;";
    let text = "v = 4'b1x0z; case (v) 4'b1000: r = 1; 4'b1x0z: r = 2; default: r = 3; endcase \
        $display(r); casez (v) 4'b0???: r = 4; 4'b1?0?: r = 5; endcase $display(r); \
        casex (4'b1010) 4'b0xxx: r = 6; 4'bxx1x, 4'b0: r = 7; default r = 8; endcase $display(r); \
        case (1'b1) v[2]: r = 9; v[3]: r = 10; endcase $display(r); \
        case (4'd3) 5'b10011: r = 11; default: r = 12; endcase $display(r); \
        if (v[2]) $display(\"yes\"); else $display(\"no\");";
    assert_eq!(say(own, text), "  2\n  5\n  7\n 10\n 12\nno\n");
}

#[test]
fn loops_and_disable() {
    let own = "integer i, n; reg [3:0] c;";
    let text = "n = 0; for (i = 0; i < 5; i = i + 1) n = n + i; $display(n); \
        begin : outer forever begin : inner n = n + 1; if (n == 13) disable inner; \
        if (n > 14) disable outer; end end $display(n); repeat (-1) n = 0; repeat (3'bx) n = 0; \
        while (n > 3) n = n >> 1; $display(n); \
        fork #3 $display(\"c\"); #1 $display(\"a\"); begin #2 $display(\"b\"); end join \
        $display(\"d\", $time); fork : f #10 $display(\"never\"); #1 disable f; join \
        $display($time);";
    assert_eq!(
        say(own, text),
        "         10\n         15\n          3\na\nb\nc\nd                   3\n                   4\n"
    );
}

#[test]
fn tasks_have_static_or_own_variables() {
    let text = "module t; integer r, s;\n\
        task automatic sum(input integer n, output integer s); integer below; begin\n\
        if (n == 0) s = 0; else begin sum(n - 1, below); s = below + n; end end endtask\n\
        task add; input [7:0] a; inout [7:0] b; output c; begin #2 {c, b} = a + b; end endtask\n\
        task wait_for(input integer n); begin #n $display(\"%0d at %0d\", n, $time); end endtask\n\
        task automatic own(input integer n); begin #n $display(\"%0d at %0d\", n, $time); end endtask\n\
        reg [7:0] b; reg c; integer calls = 0;\n\
        function [7:0] twice(input [7:0] x); begin calls = calls + 1; twice = 2 * x; end endfunction\n\
        initial begin sum(10, r); $display(r); b = 200; add(100, b, c); $display(b, c, $time); \
        $display(twice(twice(3)), calls);\n\
        fork wait_for(3); #1 wait_for(5); join fork own(3); #1 own(5); join end endmodule";
    // The static task is called again before it reads its argument, so both
    // calls see the last one.
    assert_eq!(
        run(text),
        "         55\n 441                   2\n 12          2\n5 at 5\n5 at 8\n3 at 11\n5 at 14\n"
    );
}

#[test]
fn a_disabled_task_returns_at_once() {
    let text = "module t; reg [3:0] q = 1; task slow(output [3:0] o); begin o = 2; #10 o = 3; end \
        endtask\ninitial begin slow(q); $display(q, $time); end initial #4 disable slow; endmodule";
    assert_eq!(run(text), " 2                   4\n");
}

#[test]
fn force_and_assign_hold_values() {
    let text = "module t; reg [3:0] q = 0, d = 1; wire [3:0] w = d; \n\
        initial begin assign q = d; #1 q = 9; #1 $display(q); d = 2; #1 $display(q); deassign q; \
        d = 3; #1 $display(q,, w); force w = 7; force q = d + 1; #1 $display(q,, w); d = 5; q = 0; \
        #1 $display(q,, w); release w; release q; #1 $display(q,, w); q = 1; #1 $display(q); \
        end endmodule";
    // After `release`, a variable keeps its value and a net follows its drivers.
    assert_eq!(run(text), " 1\n 2\n 2  3\n 4  7\n 6  7\n 6  5\n 1\n");
}

#[test]
fn monitors_show_changes() {
    let text = "module t; reg [3:0] a = 0; initial begin $monitor(\"%0d %0d\", $time, a); \
        #1 a = 1; #1; #1 a = 1; #1 a = 2; a = 3; #1 $monitoroff; a = 4; #1 a = 5; $monitoron; \
        #1 a = 6; end endmodule";
    assert_eq!(run(text), "0 0\n1 1\n4 3\n6 5\n7 6\n");
}

#[test]
fn endless_loops_are_found() {
    for body in ["always a = ~a;", "initial forever a = 1;", "wire w; assign w = w === 1'b0;"] {
        let mut engine = engine(&format!("module t; reg a;\n{body}\nendmodule"));
        let error = engine.advance(10).expect_err(body);
        assert_eq!(error.code.as_deref(), Some("endless-loop"), "{body}");
        assert!(error.to_string().contains("test.v:2"), "{error}");
    }
}

#[test]
fn finds_mistakes_in_procedures() {
    for (body, code) in [
        ("function f(input a); begin #1 f = a; end endfunction", "misplaced"),
        ("function f(input a); f <= a; endfunction", "misplaced"),
        ("initial begin reg x; x = 1; end", "missing-name"),
        ("initial nothing;", "unknown-name"),
        ("task k(input a); ; endtask initial k;", "wrong-arguments"),
        ("reg a; initial -> a;", "type-mismatch"),
        ("reg a; initial disable a;", "unknown-name"),
        ("task automatic k(input a); a <= 1; endtask", "invalid-target"),
        ("reg a; initial case (a) default ; default ; endcase", "duplicate-value"),
        ("real r; initial @(posedge r) ;", "type-mismatch"),
    ] {
        let found = errors(&format!("module t;\n{body}\nendmodule"));
        assert!(found.iter().any(|(own, _)| own == code), "{body}: {found:?}");
    }
}

#[test]
fn delays_that_time_cannot_count_are_errors() {
    // 10^20 ticks, and an infinite one.
    for delay in ["1000", "(1.0 / 0.0)"] {
        let text = "`timescale 100s/1fs\nmodule t; initial #";
        let error = engine(&format!("{text}{delay} $display; endmodule")).advance(1);
        assert_eq!(error.unwrap_err().code.as_deref(), Some("too-large"), "{delay}");
    }
    let found = errors("`timescale 100s/1fs\nmodule t; wire #1000 a = 1; endmodule");
    assert_eq!(found[0].0, "invalid-value", "{found:?}");
}
