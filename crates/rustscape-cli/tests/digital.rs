//! `rustscape run` and `rustscape check` with programs in digital Verilog.

mod common;

use common::Directory;

const COUNTER: &str = "module counter #(parameter W = 4) (input clk, output reg [W-1:0] q);
  initial q = 0;
  always @(posedge clk) q <= #1 q + 1;
endmodule
";

const BENCH: &str = "`timescale 1ns/100ps
module bench;
  reg clk = 0;
  wire [3:0] q;
  counter #(.W(4)) u(clk, q);
  always #5 clk = ~clk;
  initial begin
    $dumpfile(\"own.vcd\");
    $dumpvars(0, bench);
    #42 $display(\"q = %0d at %0t\", q, $time);
    $finish;
  end
endmodule
";

fn files() -> Directory {
    Directory::with(&[("bench.v", BENCH), ("parts/counter.v", COUNTER)])
}

const BASE: [&str; 4] = ["run", "bench.v", "--verilog", "parts/counter.v"];

/// The values of a waveform in a VCD, with their times.
fn waveform(text: &str, name: &str) -> Vec<(u64, String)> {
    let line = text.lines().find(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        words.first() == Some(&"$var") && words.get(4) == Some(&name)
    });
    let sign = line.unwrap().split_whitespace().nth(3).unwrap();
    let (mut time, mut result) = (0, Vec::new());
    for line in text.split("$enddefinitions $end").nth(1).unwrap().lines() {
        if let Some(own) = line.strip_prefix('#') {
            time = own.parse().unwrap();
        } else if let Some(value) = line.strip_suffix(sign) {
            result.push((time, value.trim().to_owned()));
        }
    }
    result
}

#[test]
fn a_test_bench_runs_and_writes_its_waveforms() {
    let here = files();
    let done = here.run(&BASE).with(0);
    // Edges at 5, 15, 25 and 35 ns.
    assert_eq!(done.output, "q = 4 at 420\n", "{done:?}");
    assert_eq!(done.errors, "");
    let text = here.read("own.vcd");
    assert!(text.contains("$timescale 100 ps $end"), "{text}");
    let clock = waveform(&text, "clk");
    let expected: Vec<(u64, String)> =
        (0..=8).map(|count| (count * 50, (count % 2).to_string())).collect();
    assert_eq!(clock, expected);
    let count: Vec<(u64, String)> = [(0, 0), (60, 1), (160, 2), (260, 3), (360, 4)]
        .iter()
        .map(|(time, value): &(u64, u8)| (*time, format!("b{value:b}")))
        .collect();
    assert_eq!(waveform(&text, "q"), count);
    // The same program, the same file.
    here.run(&BASE).with(0);
    assert_eq!(here.read("own.vcd"), text);
}

#[test]
fn options_choose_the_file_the_signals_and_the_end() {
    let here = files();
    let more = ["-o", "all.vcd", "--stop", "20 ns", "--record", "bench.u.*", "--without", "**.clk"];
    let done = here.run(&[&BASE[..], &more].concat()).with(0);
    assert_eq!(done.output, "");
    let text = here.read("all.vcd");
    assert!(!text.contains("clk") && text.contains(" q "), "{text}");
    assert!(text.trim_end().ends_with("#200"), "{text}");
    // The program has no say then.
    assert!(!here.0.join("own.vcd").exists());
    let set = ["--set", "WIDTH=3"];
    let done = here.run(&[&BASE[..], &set].concat()).with(1);
    assert!(done.errors.contains("error[unknown-parameter]"), "{done:?}");
    here.write("p.v", "module p; parameter N = 1; initial $display(\"%0d\", N); endmodule");
    let done = here.run(&["run", "p.v", "p", "--set", "N='h10"]).with(0);
    assert_eq!(done.output, "16\n");
    here.run(&[&BASE[..], &["-o", "wave.fst"]].concat()).with(0);
    assert!(std::fs::metadata(here.0.join("wave.fst")).unwrap().len() > 300);
}

#[test]
fn a_program_writes_only_waveforms_below_its_directory() {
    let here = Directory::new();
    for (index, name) in ["../out.vcd", "/out.vcd", "bench.v", "Makefile"].iter().enumerate() {
        let file = format!("bad{index}.v");
        let text = format!(
            "module t; reg a; initial begin $dumpfile(\"{name}\"); $dumpvars; #1 $display(\"on\"); end \
             endmodule"
        );
        here.write(&file, text);
        let done = here.run(&["run", &file]).with(0);
        assert_eq!(done.output, "on\n");
        assert!(done.errors.contains(name) && done.errors.contains("--output"), "{done:?}");
        assert!(!here.0.join(name).exists());
    }
}

#[test]
fn memories_are_read_next_to_the_program() {
    let here = Directory::new();
    let text = "module t; reg [7:0] m [0:3]; initial begin $readmemh(\"data.hex\", m); \
        $display(\"%h %h %h %h\", m[0], m[1], m[2], m[3]); end endmodule";
    here.write("sub/t.v", text);
    here.write("sub/data.hex", "// four\n0a 1x @3 ff\n");
    let done = here.run(&["run", "sub/t.v"]).with(0);
    assert_eq!(done.output, "0a 1x xx ff\n");
    here.write("sub/data.hex", "zz\nqq\n");
    let done = here.run(&["run", "sub/t.v"]).with(1);
    assert!(done.errors.contains("error[invalid-number]"), "{done:?}");
    // The file is read word by word, so the first mistake counts.
    here.write("sub/data.hex", "1 2 3 4 5 zz?q");
    let done = here.run(&["run", "sub/t.v"]).with(1);
    assert!(done.errors.contains("error[out-of-range]"), "{done:?}");
}

#[test]
fn mistakes_have_their_line_and_exit_code() {
    let here = files();
    let done = here.run(&["check", "bench.v"]).with(1);
    assert!(done.output.contains("error[unknown-module]"), "{done:?}");
    assert!(done.output.contains("bench.v:5:"), "{done:?}");
    let done = here.run(&["check", "bench.v", "parts/counter.v", "--model", "bench"]).with(0);
    assert_eq!(done.errors, "2 files, 0 errors, 0 warnings or notes\n");
    here.write("loop.v", "module t;\n  reg a = 0;\n  always a = ~a;\nendmodule\n");
    let done = here.run(&["run", "loop.v", "-o", "loop.vcd"]).with(1);
    assert!(done.errors.contains("error[endless-loop]"), "{done:?}");
    assert!(done.errors.contains("loop.v:3:"), "{done:?}");
    assert!(done.errors.contains("always a = ~a;"), "{done:?}");
    here.write("sw.v", "module t;\n  wire a, b;\n  tran (a, b);\nendmodule\n");
    let done = here.run(&["run", "sw.v"]).with(1);
    assert!(done.errors.contains("`tran`") && done.errors.contains("7.6"), "{done:?}");
    for wrong in [
        &["run", "missing.v"][..],
        &["run", "bench.v", "--energy"],
        &["run", "bench.v", "--record", "x"],
        &["run", "bench.v", "-o", "x.csv"],
        &["run", "bench.v", "--verilog", "x.va"],
        &["run", "loop.v", "-o", "x.vcd", "--record", "nothing"],
        &["run", "loop.v", "--stop", "1e30"],
    ] {
        here.run(wrong).with(2);
    }
}
