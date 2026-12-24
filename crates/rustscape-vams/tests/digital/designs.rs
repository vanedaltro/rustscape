//! Complete designs with their test benches.

use rustscape_digital::{Bits, Engine, Value};

use crate::common::{engine, letters, run, written};

#[test]
fn counters_count() {
    let text = "module counter #(parameter W = 4) (input clk, rst_n, en, output reg [W-1:0] q, output wrap);\n\
        assign wrap = en & (&q); always @(posedge clk or negedge rst_n) if (!rst_n) q <= 0; else if (en) q <= q + 1; endmodule\n\
        module t; reg clk = 0, rst_n = 1, en = 0; always #5 clk = ~clk; wire [3:0] a; wire [1:0] b; wire wrap;\n\
        counter one(clk, rst_n, en, a, wrap); counter #(2) two(clk, rst_n, wrap, b, );\n\
        initial begin #1 rst_n = 0; #1 rst_n = 1; en = 1; end endmodule";
    let mut engine = engine(text);
    // Rising edges at 5, 15, 25, ...
    for edges in 1..=70_u64 {
        engine.advance(edges * 10 - 4).unwrap();
        let count = edges % 64;
        assert_eq!(letters(&engine, "t.a"), format!("{:04b}", count % 16), "{edges}");
        assert_eq!(letters(&engine, "t.b"), format!("{:02b}", count / 16), "{edges}");
    }
}

#[test]
fn a_state_machine_finds_overlapping_patterns() {
    let text = "module find(input clk, rst, x, output reg hit);\n\
        localparam [1:0] NONE = 0, ONE = 1, TWO = 2, THREE = 3; reg [1:0] state, next;\n\
        always @(posedge clk) if (rst) state <= NONE; else state <= next;\n\
        always @* begin next = NONE; hit = 0; case (state)\n\
        NONE: next = x ? ONE : NONE; ONE: next = x ? ONE : TWO; TWO: next = x ? THREE : NONE;\n\
        THREE: begin next = x ? ONE : TWO; hit = x; end endcase end endmodule\n\
        module t; reg clk = 0, rst = 1; reg [31:0] bits = 32'b1011_0110_1101_1000_1011_1010_1101_1011;\n\
        wire hit; find f(clk, rst, bits[31], hit); integer hits = 0; reg [31:0] seen = 0; integer i;\n\
        initial begin #1 clk = 1; #1 clk = 0; rst = 0; for (i = 0; i < 32; i = i + 1) begin #1;\n\
        seen = {seen[30:0], hit}; #1 clk = 1; #1 clk = 0; bits = bits << 1; end $displayb(seen); end endmodule";
    // Every 1011, also those that share bits, marked at its last bit.
    let input = 0b1011_0110_1101_1000_1011_1010_1101_1011_u32;
    let expected: String = (0..32)
        .map(|index| {
            let found = index >= 3 && input >> (31 - index) & 0b1111 == 0b1011;
            if found { '1' } else { '0' }
        })
        .collect();
    assert_eq!(run(text).trim_end(), expected);
}

const FIFO: &str = "module fifo #(parameter W = 8, D = 4) (input clk, rst, push, pop, input [W-1:0] din,\n\
    output [W-1:0] dout, output full, empty);\n\
    reg [W-1:0] mem [0:D-1]; reg [$clog2(D):0] wp, rp; localparam A = $clog2(D);\n\
    assign empty = wp == rp; assign full = wp[A] != rp[A] && wp[A-1:0] == rp[A-1:0];\n\
    assign dout = mem[rp[A-1:0]];\n\
    always @(posedge clk) if (rst) begin wp <= 0; rp <= 0; end else begin\n\
    if (push && !full) begin mem[wp[A-1:0]] <= din; wp <= wp + 1; end\n\
    if (pop && !empty) rp <= rp + 1; end endmodule\n";

#[test]
fn a_fifo_keeps_the_order() {
    let text = format!(
        "{FIFO}module t; reg clk = 0, rst = 1, push = 0, pop = 0; reg [7:0] din = 0; wire [7:0] dout; wire full, empty;\n\
         fifo f(clk, rst, push, pop, din, dout, full, empty);\n\
         reg [31:0] seed = 1; always #5 clk = ~clk; initial #12 rst = 0;\n\
         always @(negedge clk) if (!rst) begin push = $random(seed); pop = $random(seed); din = $random(seed); \n\
         #4 $display(\"%b %b %0d %b %b %0d\", push, pop, din, full, empty, dout); end endmodule"
    );
    let shown = written(&mut engine(&text), 5000);
    // The same with a queue.
    let mut queue = std::collections::VecDeque::new();
    let (mut fullest, mut rows) = (0, 0);
    for line in shown.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        assert_eq!(words[3] == "1", queue.len() == 4, "{line}");
        assert_eq!(words[4] == "1", queue.is_empty(), "{line}");
        if let Some(first) = queue.front() {
            assert_eq!(words[5], *first, "{line}");
        }
        let (push, pop) = (words[0] == "1" && queue.len() < 4, words[1] == "1");
        if pop {
            queue.pop_front();
        }
        if push {
            queue.push_back(words[2].to_owned());
        }
        fullest = fullest.max(queue.len());
        rows += 1;
    }
    assert!(rows > 400 && fullest == 4, "{rows} {fullest}");
}

#[test]
fn three_adders_agree() {
    // From gates, from primitives in generated blocks, and with an operator.
    let text = "module full(output s, c, input a, b, i); wire p, g, h; xor (p, a, b); xor (s, p, i); and (g, a, b); and (h, p, i); or (c, g, h); endmodule\n\
        module gates(output [3:0] s, output co, input [3:0] a, b, input ci); wire [2:0] c;\n\
        full f[3:0](s, {co, c}, a, b, {c, ci}); endmodule\n\
        primitive sum(s, a, b, c); output s; input a, b, c; table 0 0 0 : 0; 0 0 1 : 1; 0 1 0 : 1; 0 1 1 : 0; 1 0 0 : 1; 1 0 1 : 0; 1 1 0 : 0; 1 1 1 : 1; endtable endprimitive\n\
        primitive carry(o, a, b, c); output o; input a, b, c; table 0 0 ? : 0; 0 ? 0 : 0; ? 0 0 : 0; 1 1 ? : 1; 1 ? 1 : 1; ? 1 1 : 1; endtable endprimitive\n\
        module tables(output [3:0] s, output co, input [3:0] a, b, input ci); wire [4:0] c; assign c[0] = ci; assign co = c[4]; genvar i;\n\
        generate for (i = 0; i < 4; i = i + 1) begin : bits sum u(s[i], a[i], b[i], c[i]); carry v(c[i+1], a[i], b[i], c[i]); end endgenerate endmodule\n\
        module behaviour(output reg [3:0] s, output reg co, input [3:0] a, b, input ci); always @* {co, s} = a + b + ci; endmodule\n\
        module t; reg [8:0] v; wire [4:0] x, y, z; gates g(x[3:0], x[4], v[3:0], v[7:4], v[8]);\n\
        tables p(y[3:0], y[4], v[3:0], v[7:4], v[8]); behaviour b(z[3:0], z[4], v[3:0], v[7:4], v[8]);\n\
        initial begin v = 0; repeat (512) begin #1 $display(\"%0d %0d %0d %0d\", v, x, y, z); v = v + 1; end end endmodule";
    let shown = run(text);
    let mut rows = 0;
    for (value, line) in (0_u32..).zip(shown.lines()) {
        let sum = (value & 15) + (value >> 4 & 15) + (value >> 8);
        assert_eq!(line, format!("{value} {sum} {sum} {sum}"));
        rows += 1;
    }
    assert_eq!(rows, 512);
}

#[test]
fn snapshots_bring_a_design_back() {
    let text = format!(
        "{FIFO}module t; reg clk = 0, rst = 1; always #5 clk = ~clk; initial #12 rst = 0; wire [7:0] o; wire f, e;\n\
         reg [7:0] d = 0; fifo u(clk, rst, 1'b1, d[0], d, o, f, e); always @(negedge clk) d <= #2 d + $random; \n\
         task automatic show(input [7:0] v); #1 $display(\"%0d %0d\", $time, v); endtask always @o show(o); endmodule"
    );
    let mut own = engine(&text);
    let before = written(&mut own, 303);
    let snapshot = own.snapshot();
    let first = written(&mut own, 1000);
    assert!(before.lines().count() > 5 && first.lines().count() > 20);
    own.restore(&snapshot);
    assert_eq!(own.time(), 303);
    // In other steps, too.
    let mut again = String::new();
    for time in (304..=1000).step_by(3) {
        again += &written(&mut own, time);
    }
    again += &written(&mut own, 1000);
    assert_eq!(again, first);
}

/// What a coupling to another solver does: values from outside, and going back.
#[test]
fn values_from_outside_drive_a_design() {
    let text = "module half(input a, b, output y); assign y = a & b; endmodule\n\
        module t; reg clk; reg [3:0] d = 3, q = 0; real level = 0; wire [1:0] w; wire a, y; event e;\n\
        reg [3:0] m [0:1]; assign w = 2'bz1; half h(a, d[0], y); always @(posedge clk) q <= d;\n\
        wire high = level > 1.5; wire #3 late = a; endmodule";
    let mut own = engine(text);
    let put = |own: &mut Engine, path: &str, value: &str| {
        let item = own.find(path).unwrap_or_else(|| panic!("there is no {path}"));
        own.set(item, &Value::Bits(Bits::from_letters(value).unwrap())).unwrap()
    };
    own.advance(2).unwrap();
    // `late` changes from x to z after its delay.
    assert_eq!(own.next_time(), Some(3));
    assert!(put(&mut own, "t.clk", "0"));
    own.advance(5).unwrap();
    let before = own.snapshot();
    assert!(put(&mut own, "t.clk", "1"));
    // It waits at the present time.
    assert_eq!((own.next_time(), letters(&own, "t.q")), (Some(5), "0000".into()));
    own.advance(5).unwrap();
    assert_eq!(letters(&own, "t.q"), "0011");
    own.restore(&before);
    assert_eq!((own.next_time(), letters(&own, "t.q")), (None, "0000".into()));
    // A net gets one more driver, also through a port of an instance.
    assert_eq!(letters(&own, "t.y"), "x");
    assert!(put(&mut own, "t.h.a", "1"));
    own.advance(7).unwrap();
    assert_eq!((letters(&own, "t.a"), letters(&own, "t.y")), ("1".into(), "1".into()));
    assert_eq!(letters(&own, "t.late"), "z");
    own.advance(8).unwrap();
    assert_eq!(letters(&own, "t.late"), "1");
    for (value, expected) in [("0z", "01"), ("10", "1x"), ("zz", "z1")] {
        assert!(put(&mut own, "t.w", value));
        own.advance(8).unwrap();
        assert_eq!(letters(&own, "t.w"), expected, "{value}");
    }
    let level = own.find("t.level").unwrap();
    assert!(own.set(level, &Value::Real(1.6)).unwrap());
    own.advance(9).unwrap();
    assert_eq!(letters(&own, "t.high"), "1");
    // Neither an event nor an array has a value, and bits are no real number.
    assert!(!put(&mut own, "t.level", "1") && !put(&mut own, "t.e", "1"));
    assert!(!put(&mut own, "t.m", "1"));
    assert!(!own.set(u32::MAX, &Value::Real(1.0)).unwrap());
}
