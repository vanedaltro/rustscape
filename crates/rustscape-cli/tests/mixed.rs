//! `rustscape run` and `rustscape check` with a digital and an analog part.

mod common;

use common::Directory;

/// A clock with 1 ns and a net that follows it: `x` is 5 V for a level of one,
/// behind 100 Ohm of the converter and with 400 Ohm to ground.
const PROGRAM: &str = "`include \"connect.vams\"
`timescale 1ns/1ps
module clock(output q);
  logic q; reg q;
  initial begin q = 0; #10 q = 1; $display(\"up at %0t\", $time); end
endmodule
module top;
  electrical x;
  parameter real ohms = 400;
  clock c(x);
  analog I(x) <+ V(x) / ohms;
endmodule
";

/// The last value in a column of a table.
fn last(table: &str, column: &str) -> f64 {
    let mut lines = table.lines();
    let head = lines.next().unwrap();
    let index = head.split(',').position(|name| name.starts_with(column)).unwrap();
    lines.next_back().unwrap().split(',').nth(index).unwrap().parse().unwrap()
}

#[test]
fn a_program_with_both_parts_gives_a_table_waveforms_and_its_converters() {
    let here = Directory::with(&[("top.vams", PROGRAM)]);
    let base = ["run", "top.vams", "--stop", "1us", "--converters"];
    let more = ["--waves", "run.vcd", "-o", "run.csv", "--set", "ohms=100"];
    let done = here.run(&[&base[..], &more].concat()).with(0);
    assert_eq!(done.errors, "up at 10000\n");
    for part in [
        "logic_to_electrical (logic -> electrical) between `top.x` and `top.c.q`",
        "instance: top.x__logic_to_electrical__logic",
        "rule: connect logic_to_electrical",
        "rout = 100",
    ] {
        assert!(done.output.contains(part), "{part}: {}", done.output);
    }
    assert!((last(&here.read("run.csv"), "x.V") - 2.5).abs() < 1e-3);
    let waves = here.read("run.vcd");
    assert!(waves.contains(" q $end") && waves.contains("#10000000"), "{waves}");
    assert!(!waves.contains("#mixed") && !waves.contains("#value"), "{waves}");

    // Without a file, the table goes to standard output.
    let done = here.run(&base).with(0);
    assert!((last(&done.output, "x.V") - 4.0).abs() < 1e-3, "{}", done.output);
    assert!(done.errors.contains("logic_to_electrical"));
}

#[test]
fn a_model_in_scape_runs_with_digital_verilog() {
    let lag = "component lag\n  inputs\n    u = 0;\n  end\n  variables\n    \
        y = {value = 0, priority = priority.high};\n  end\n  equations\n    \
        {1, 'us'}*der(y) == u - y;\n  end\nend\n";
    // It is one until `y` is above 0.6, and zero until it is below 0.4.
    let control = "`timescale 1ns/1ns\nmodule control(input mark, output reg q);\n  \
        integer count = 0;\n  initial q = 1;\n  always @(mark) begin\n    q = ~mark;\n    \
        if ($time > 0) count = count + 1;\n  end\n  initial #9000 $display(\"%0d\", count);\nendmodule\n";
    let here = Directory::with(&[("lag.scape", lag), ("control.v", control)]);
    let base = ["run", "lag.scape", "--digital", "control.v", "--stop", "10us", "-o", "y.csv"];
    let links = ["--link", "u=control.q,0,1", "--link", "control.mark=y,0.4,0.6"];
    let done = here.run(&[&base[..], &links].concat()).with(0);
    // The first time is ln(1 / 0.4) = 0.916 us and each other one ln(1.5) =
    // 0.405 us, so there are 1 + 19 changes up to 9 us.
    assert_eq!(done.errors, "20\n", "{done:?}");
    let y = last(&here.read("y.csv"), "y");
    assert!((0.4 - 1e-3..0.6 + 1e-3).contains(&y), "{y}");

    let wrong = here.run(&[&base[..], &["--link", "u=y"]].concat()).with(2);
    assert!(wrong.errors.contains("neither `u` nor `y` is a net"), "{}", wrong.errors);
}

#[test]
fn mistakes_are_found_before_the_run() {
    let missing = PROGRAM.replace("connect.vams", "disciplines.vams");
    let files = [("top.vams", PROGRAM), ("bad.vams", &*missing), ("rc.scape", common::RC)];
    let here = Directory::with(&files);
    here.run(&["check", "top.vams"]).with(0);
    let done = here.run(&["check", "bad.vams"]).with(1);
    assert!(done.output.contains("no-connect-rule"), "{done:?}");
    assert!(done.output.contains("top.x") && done.output.contains("electrical"), "{done:?}");
    let run = ["run", "top.vams", "--stop", "1us"];
    for (more, part) in [
        (["--connect-rules", "other"], "there are no `connectrules other`"),
        (["--discipline-resolution", "best"], "`basic` or `detailed`, not `best`"),
        (["--waves", "a.csv"], "must end in `.vcd` or `.fst`"),
        (["--link", "a=b"], "is for models in Scape"),
        (["--record", "nothing"], "no variable matches `nothing`"),
    ] {
        let done = here.run(&[&run[..], &more].concat());
        assert!(done.errors.contains(part), "{part}: {done:?}");
    }
    let done = here.run(&["run", "rc.scape", "--stop", "1s", "--waves", "a.vcd"]).with(2);
    assert!(done.errors.contains("`--waves` is for a file in Verilog-AMS"), "{done:?}");
}
