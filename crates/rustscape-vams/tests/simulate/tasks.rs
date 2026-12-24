//! Functions and tasks of the simulator.

use rustscape_ir::Level;
use rustscape_solve::Simulator;

use super::{close, errors, model, project, ready, started};

fn texts(run: &Simulator) -> Vec<&str> {
    run.messages().iter().map(|message| message.text.as_str()).collect()
}

#[test]
fn messages_with_formats() {
    let mut run = started(
        "module top; real x; integer n; string s;
           analog begin
             x = 1500.0 * $abstime;
             @(timer(1m)) begin
               n = 42; s = \"abc\";
               $strobe(\"x = %g, n = %4d|%h|%b, %s %m%%\", x, n, n, 5, s);
               $write(x, \" \", n);
               $warning(\"careful %.2f\", x);
             end
           end
         endmodule",
    );
    run.advance(2e-3).unwrap();
    assert_eq!(texts(&run), ["x = 1.5, n =   42|2a|101, abc top%\n", "1.5 42", "careful 1.50"]);
    let levels: Vec<Level> = run.messages().iter().map(|message| message.level).collect();
    assert_eq!(levels, [Level::Output, Level::Output, Level::Warning]);
}

#[test]
fn a_text_can_depend_on_the_simulation() {
    let mut run = started(
        "module top; string s;
           analog begin
             s = $abstime > 1.5m ? \"late\" : \"early\";
             @(timer(1m, 1m)) $display(\"[%6s]\", s);
           end
         endmodule",
    );
    run.advance(2.5e-3).unwrap();
    assert_eq!(texts(&run), ["[ early]\n", "[  late]\n"]);
}

#[test]
fn output_at_every_solution() {
    let mut run = started(
        "module top; electrical a, gnd; ground gnd;
           analog begin
             V(a, gnd) <+ 1;
             $strobe(\"%g\", V(a));
             $monitor(\"%d\", $abstime > 1m);
             @(timer(1m, 1m)) ;
           end
         endmodule",
    );
    run.advance(3e-3).unwrap();
    let list = texts(&run);
    assert_eq!(list.iter().filter(|text| **text == "0\n").count(), 1);
    let solved = list.iter().filter(|text| **text == "1\n").count();
    assert!(solved >= 4, "{list:?}");
}

#[test]
fn finish_and_fatal_end_the_simulation() {
    let mut run = started(
        "module top; analog begin
           @(timer(1m)) $finish;
           @(final_step) $strobe(\"bye\");
         end endmodule",
    );
    run.advance(5e-3).unwrap();
    assert!((run.time() - 1e-3).abs() < 1e-12);
    assert_eq!(texts(&run), ["$finish in `top`", "bye\n"]);

    let mut run = started(
        "module top; analog if ($abstime > 1m) $fatal(1, \"too late: %g\", $abstime * 0); endmodule",
    );
    let list = run.advance(5e-3).unwrap_err();
    assert_eq!(list[0].code.as_deref(), Some("stopped-by-model"));
    assert!(list[0].message.contains("too late: 0"), "{}", list[0]);
}

#[test]
fn temperature_and_simulation_parameters() {
    let text = "module top; (* desc = \"\" *) real a, b, c, d, e;
        analog begin
          a = $temperature; b = $vt; c = $vt(100); d = $simparam(\"gmin\", 7);
          e = $simparam(\"other\", 8);
        end endmodule";
    let conditions = rustscape_vams::Conditions { temperature: 400.0 };
    let model =
        project(text).simulator_value("gmin", 1e-9).model_at("top", &[], &conditions).unwrap();
    let run = ready(&model);
    close(&run, "a", 400.0, 0.0);
    // The thermal voltage at 1 K from the exact constants.
    let k = 8.617_333_262e-5;
    close(&run, "b", 400.0 * k, 1e-10);
    close(&run, "c", 100.0 * k, 1e-10);
    close(&run, "d", 1e-9, 0.0);
    close(&run, "e", 8.0, 0.0);
    let list = errors("module top; real x; analog x = $simparam(\"nothing\"); endmodule");
    assert_eq!(list[0].code.as_deref(), Some("unknown-name"));
}

#[test]
fn tables() {
    let run = started(
        "module top; parameter real xs[0:2] = '{0, 1, 3}; parameter real ys[0:2] = '{0, 10, 20};
           (* desc = \"\" *) real a, b, c;
           analog begin
             a = $table_model(2.0 + 0 * $abstime, xs, ys, \"1L\");
             b = $table_model(4, xs, ys, \"1L\");
             c = $table_model(4, xs, ys, \"1C\");
           end endmodule",
    );
    close(&run, "a", 15.0, 1e-12);
    close(&run, "b", 25.0, 1e-12);
    close(&run, "c", 20.0, 1e-12);
    let text = "module top; (* desc = \"\" *) real a;
        analog a = $table_model(1.5, 20, \"data.tbl\", \"1L,1L\"); endmodule";
    // The value is x + y at every point.
    let data = "# x y value\n1 10 11\n1 30 31\n2 10 12\n2 30 32\n";
    let model = project(text).include("data.tbl", data).model("top", &[]).unwrap();
    close(&ready(&model), "a", 21.5, 1e-12);
    let missing = project(text).model("top", &[]).unwrap_err();
    assert_eq!(missing[0].code.as_deref(), Some("unknown-file"));
}

#[test]
fn random_numbers_repeat_and_vary() {
    let text = "module top; integer seed; (* desc = \"\" *) real a, b; (* desc = \"\" *) integer n;
        analog begin
          @(initial_step) begin seed = 7; a = $rdist_uniform(seed, 2, 3); n = $dist_uniform(seed, 1, 6);
          end
          @(timer(1m, 1m)) b = $rdist_normal(seed, 0, 1);
        end endmodule";
    let mut runs = [started(text), started(text)];
    let mut before = None;
    for time in [1.5e-3, 2.5e-3, 3.5e-3] {
        let values = runs.each_mut().map(|run| {
            run.advance(time).unwrap();
            run.value("b").unwrap()
        });
        assert_eq!(values[0], values[1]);
        assert_ne!(Some(values[0]), before);
        before = Some(values[0]);
    }
    let value = |name| runs[0].value(name).unwrap();
    assert!((2.0..3.0).contains(&value("a")), "{}", value("a"));
    assert!((1.0..=6.0).contains(&value("n")) && value("n").fract() == 0.0);
}

#[test]
fn whole_random_numbers_include_both_ends() {
    let mut run = started(
        "module top; integer seed = 3, k; (* desc = \"\" *) integer low = 9, high, outside;
           analog @(timer(1u, 1u)) begin
             k = $dist_uniform(seed, 1, 3);
             low = min(low, k); high = max(high, k);
             if (k < 1 || k > 3) outside = 1;
           end endmodule",
    );
    run.advance(100.5e-6).unwrap();
    close(&run, "low", 1.0, 0.0);
    close(&run, "high", 3.0, 0.0);
    close(&run, "outside", 0.0, 0.0);
}

#[test]
fn questions_about_parameters_and_ports() {
    let run = started(
        "module part(a, b); inout a, b; electrical a, b; parameter real p = 1, q = 2;
           (* desc = \"\" *) integer n;
           analog n = $param_given(p) + 2 * $param_given(q) + 4 * $port_connected(a)
             + 8 * $port_connected(b);
         endmodule
         module top; electrical x; ground x; part #(.q(5)) y(x, ); endmodule",
    );
    close(&run, "y.n", 6.0, 0.0);
}

#[test]
fn an_excluded_value_names_the_instance_and_the_range() {
    let list = errors(
        "module r(p, n); inout p, n; electrical p, n; parameter real r = 1 from (0:inf);
           analog I(p, n) <+ V(p, n) / r; endmodule
         module top; electrical a; ground a; r #(.r(-3)) load(a, a); endmodule",
    );
    let text = list[0].to_string();
    for part in ["load", "`r`", "-3", "(0:inf)"] {
        assert!(text.contains(part), "{part} in {text}");
    }
}

#[test]
fn the_digital_part_asks_for_mixed_signal_simulation() {
    let list = errors("module top; reg q; initial q = 1; endmodule");
    assert!(list.iter().any(|one| one.code.as_deref() == Some("needs-mixed-signal")), "{list:?}");
    assert!(list[0].to_string().contains("mixed-signal"));
    // Also outside of the modules.
    let list = errors("connectrules both; endconnectrules module top; endmodule");
    assert_eq!(list[0].code.as_deref(), Some("needs-mixed-signal"), "{list:?}");
}

#[test]
fn refused_functions_are_errors() {
    for (task, code) in [
        ("$fstrobe(1, \"x\")", "unsupported"),
        ("n = $fopen(\"x\")", "unsupported"),
        ("$strobe(\"%q\")", "invalid-format"),
        ("$strobe(\"%d\")", "argument-count"),
        ("$bound_step(0 * p)", "invalid-value"),
        ("n = 1 / (p - 1)", "invalid-value"),
        ("n = a[p + 5]", "index-range"),
        ("n = 1e10 * p", "invalid-value"),
    ] {
        let list = errors(&format!(
            "module top; parameter integer p = 1; integer n, a[0:3]; analog begin {task}; end endmodule"
        ));
        assert_eq!(list.first().and_then(|one| one.code.as_deref()), Some(code), "{task} {list:?}");
        assert!(list[0].to_string().contains("test.va:3"), "{}", list[0]);
    }
}

#[test]
fn faults_while_it_runs_name_the_place() {
    let mut run = started(
        "module top; integer n, a[0:3]; (* desc = \"\" *) integer x;
           analog begin n = 1000 * $abstime; x = a[n]; end endmodule",
    );
    run.advance(3e-3).unwrap();
    let list = run.advance(9e-3).unwrap_err();
    let text = list[0].to_string();
    assert!(text.contains("outside the range") && text.contains("test.va:4"), "{text}");
}

#[test]
fn parameters_of_instances_can_be_replaced() {
    let text = "module part; parameter real r = 1; parameter integer list[0:1] = '{1, 2};
          (* desc = \"\" *) real x; analog x = r + 10 * list[1]; endmodule
        module top; parameter real k = 4; part #(.r(k)) a[0:1](); endmodule";
    let run = ready(&model(text, &[("k", "0.5k")]));
    close(&run, "a[1].x", 520.0, 0.0);
    let run = ready(&model(text, &[("a[1].r", "2.5"), ("k", "3")]));
    close(&run, "a[0].x", 23.0, 0.0);
    close(&run, "a[1].x", 22.5, 0.0);
    for (name, value, code) in [
        ("q", "1", "unknown-parameter"),
        ("k", "x", "invalid-value"),
        ("a;b.c", "1", "unknown-name"),
    ] {
        let list = project(text).model("top", &[(name, value)]).unwrap_err();
        assert_eq!(list[0].code.as_deref(), Some(code), "{}", list[0]);
    }
}

#[test]
fn paramsets_replace_outputs() {
    let run = started(
        "module part(p, n); inout p, n; electrical p, n; parameter real r = 1;
           (* desc = \"\" *) real power, plain;
           analog begin I(p, n) <+ V(p, n) / r; power = V(p, n) * I(p, n); plain = r; end
         endmodule
         paramset set part; parameter real w = 2; .r = 10 / w;
           (* desc = \"\" *) real doubled; doubled = 2 * .power; .power = 1000 * .power;
         endparamset
         module top; electrical a, gnd; ground gnd; analog V(a, gnd) <+ 10;
           set #(.w(5)) x(a, gnd);
         endmodule",
    );
    close(&run, "x.plain", 2.0, 1e-12);
    close(&run, "x.doubled", 100.0, 1e-6);
    close(&run, "x.power", 50_000.0, 1e-3);
}

#[test]
fn warnings_do_not_stop_a_model() {
    for (body, code) in [
        ("V(a) <+ 1; x = 2 * $abstime; @(timer(1m)) x = 5;", "lost-assignment"),
        ("V(a) <+ 1; x = $limit(V(a), \"other\", 1);", "unknown-limiter"),
    ] {
        let model = model(
            &format!(
                "module top; electrical a; (* desc = \"\" *) real x;
                   analog begin {body} end endmodule"
            ),
            &[],
        );
        let codes: Vec<_> = model.warnings.iter().filter_map(|one| one.code.as_deref()).collect();
        assert_eq!(codes, [code]);
        ready(&model);
    }
}

/// The mean and variance of many numbers of each kind. The bounds are five
/// standard deviations of such an estimate, those of the variance more.
#[test]
fn random_numbers_follow_their_laws() {
    const COUNT: u32 = 4000;
    let huge = 2.0_f64.powi(64) / 12.0;
    for (call, mean, variance) in [
        ("$rdist_uniform(seed, 2, 5)", 3.5, 0.75),
        ("$rdist_normal(seed, 1, 2)", 1.0, 4.0),
        ("$rdist_exponential(seed, 3)", 3.0, 9.0),
        ("$rdist_poisson(seed, 4)", 4.0, 4.0),
        ("$rdist_chi_square(seed, 5)", 5.0, 10.0),
        ("$rdist_t(seed, 8)", 0.0, 8.0 / 6.0),
        ("$rdist_erlang(seed, 3, 6)", 6.0, 12.0),
        // Rounding to whole numbers adds 1/12 to the variance.
        ("$dist_uniform(seed, 1, 6)", 3.5, 35.0 / 12.0),
        ("$dist_normal(seed, 10, 5)", 10.0, 25.0 + 1.0 / 12.0),
        ("$dist_exponential(seed, 40)", 40.0, 1600.0),
        ("$dist_poisson(seed, 4)", 4.0, 4.0),
        ("$dist_chi_square(seed, 20)", 20.0, 40.0),
        ("$dist_t(seed, 8)", 0.0, 8.0 / 6.0 + 1.0 / 12.0),
        ("$dist_erlang(seed, 3, 60)", 60.0, 1200.0),
        ("$random(seed)", -0.5, huge),
        ("$random", -0.5, huge),
        ("$arandom(seed)", -0.5, huge),
    ] {
        let mut run = started(&format!(
            "module top; integer seed = 11; real x; (* desc = \"\" *) real sum, squares;
               analog @(timer(1u, 1u)) begin
                 x = {call}; sum = sum + x; squares = squares + x * x;
               end endmodule"
        ));
        run.advance((f64::from(COUNT) + 0.5) * 1e-6).unwrap();
        let [sum, squares] = ["sum", "squares"].map(|name| run.value(name).unwrap());
        let count = f64::from(COUNT);
        let found = sum / count;
        let spread = squares / count - found * found;
        let within = 5.0 * (variance / count).sqrt();
        assert!((found - mean).abs() < within, "{call}: mean {found}, not {mean}");
        assert!(
            (spread / variance - 1.0).abs() < 0.25,
            "{call}: variance {spread}, not {variance}"
        );
    }
}

#[test]
fn levels_and_the_other_tasks_for_output() {
    let mut run = started(
        "module part(p); inout p; electrical p; parameter real gain = 3; endmodule
         module top; electrical a; ground a; string s; integer n; part x1(a);
           analog @(timer(1m)) begin
             n = -5;
             $debug(\"debug\"); $info(\"info %0d\", n); $error(\"error\");
             $swrite(s, \"n=\", n); $display(s);
             $sformat(s, \"%o %c\", 8, 65); $display(\"%s\", s);
             $display(\"%s in %s\", $simparam$str(\"module\"), $simparam$str(\"path\"));
             $display(\"%g %g\", $simprobe(\"x1\", \"gain\"), $simprobe(\"x1\", \"loss\", 7));
           end endmodule",
    );
    run.advance(2e-3).unwrap();
    let expected = ["debug\n", "info -5", "error", "n=-5\n", "10 A\n", "top in top\n", "3 7\n"];
    assert_eq!(texts(&run), expected);
    let levels: Vec<Level> = run.messages()[1..3].iter().map(|message| message.level).collect();
    assert_eq!(levels, [Level::Info, Level::Error]);
}

#[test]
fn functions_for_numbers() {
    let run = started(
        "module top; (* desc = \"\" *) integer n[0:5]; (* desc = \"\" *) real x[0:5]; real one;
           analog begin
             one = 1 + $abstime * 0;
             n[0] = $clog2(1000 * one); n[1] = $clog2(1024 * one); n[2] = $rtoi(-2.9 * one);
             n[3] = $test$plusargs(\"x\"); n[4] = -2.5 * one; n[5] = $clog2(one);
             x[0] = $itor(n[2]); x[1] = hypot(3 * one, 4); x[2] = expm1(1e-12 * one);
             x[3] = ln1p(1e-12 * one); x[4] = atan2(one, -one); x[5] = pow(2 * one, 10);
           end endmodule",
    );
    for (k, expected) in [10.0, 10.0, -2.0, 0.0, -3.0, 0.0].into_iter().enumerate() {
        close(&run, &format!("n[{k}]"), expected, 0.0);
    }
    let pi = std::f64::consts::PI;
    for (k, expected) in [-2.0, 5.0, 1e-12, 1e-12, 0.75 * pi, 1024.0].into_iter().enumerate() {
        close(&run, &format!("x[{k}]"), expected, 1e-15 * f64::max(expected, 1.0) + 1e-24);
    }
}

#[test]
fn a_pause_returns_and_the_run_goes_on() {
    let mut run = started(
        "module top; (* desc = \"\" *) integer n;
           analog begin
             @(timer(1m, 1m)) n = n + 1;
             @(timer(1.5m)) begin $discontinuity(0); $stop; end
           end endmodule",
    );
    run.advance(4e-3).unwrap();
    assert!((run.time() - 1.5e-3).abs() < 1e-12, "{}", run.time());
    run.advance(3.5e-3).unwrap();
    close(&run, "n", 3.0, 0.0);
}

#[test]
fn a_condition_as_a_number_equals_only_zero_or_one() {
    let run = started(
        "module top; electrical a, gnd; ground gnd; (* desc = \"\" *) integer half, other, one, zero;
           analog begin
             V(a, gnd) <+ 1;
             half = (V(a) > 5) == 0.5;
             other = (V(a) > 5) != 0.5;
             one = (V(a) > 0) == 1;
             zero = (V(a) > 5) == 0;
           end
         endmodule",
    );
    for (name, value) in [("half", 0.0), ("other", 1.0), ("one", 1.0), ("zero", 1.0)] {
        close(&run, name, value, 0.0);
    }
}

#[test]
fn the_smallest_whole_number_can_be_reached() {
    let program = |value: &str| {
        format!(
            "module top; electrical a, gnd; ground gnd; (* desc = \"\" *) integer n, m;
               analog begin V(a, gnd) <+ 1; n = V(a) * {value}; m = $rtoi(V(a) * {value}); end
             endmodule"
        )
    };
    let mut run = started(&program("(-2147483648.0)"));
    run.advance(1e-3).unwrap();
    close(&run, "n", -2_147_483_648.0, 0.0);
    close(&run, "m", -2_147_483_648.0, 0.0);
    let mut run = started(&program("2147483647.25"));
    run.advance(1e-3).unwrap();
    close(&run, "n", 2_147_483_647.0, 0.0);
    close(&run, "m", 2_147_483_647.0, 0.0);
    let error = started(&program("2147483648.0")).advance(1e-3).unwrap_err();
    assert!(error[0].message.contains("32 bits"), "{error:?}");
}
