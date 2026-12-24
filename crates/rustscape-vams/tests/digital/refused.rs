//! What the standard has but rustscape does not: each error names the
//! construct and its clause.

use crate::common::errors;

#[test]
fn unsupported_constructs_name_their_clause() {
    for (body, name, clause) in [
        ("wire a, b, c; nmos (a, b, c);", "`nmos`", "7.5"),
        ("wire a, b; tran (a, b);", "`tran`", "7.6"),
        ("wire a, b, c, d; cmos (a, b, c, d);", "`cmos`", "7.7"),
        ("input a; output b; specify (a => b) = 1; endspecify", "`specify`", "14"),
        ("specparam s = 1;", "`specparam`", "4.10.3"),
        ("integer f; initial f = $fopen(\"x\");", "`$fopen`", "17.2"),
        ("initial $fdisplay(1, \"x\");", "`$fdisplay`", "17.2"),
        ("reg a; initial a = $test$plusargs(\"x\");", "`$test$plusargs`", "17.10"),
        ("initial $q_initialize(1, 1, 1, 1);", "`$q_initialize`", "17.6"),
        (
            "reg [1:0] m [0:1]; reg a; initial $async$and$array(m, a, a);",
            "`$async$and$array`",
            "17.5",
        ),
        ("initial $dumpports(t);", "`$dumpports`", "18.3"),
        ("reg d; wire w; assign #d w = 1;", "delay", "6.1.3"),
        ("event e [1:0];", "events", "9.7.3"),
        ("endmodule config c; design t; endconfig module u;", "configuration", "13"),
    ] {
        let found = errors(&format!("module t;\n{body}\nendmodule"));
        let error = found.iter().find(|(code, _)| code == "unsupported");
        let Some((_, text)) = error else { panic!("{body}: {found:?}") };
        assert!(text.contains(name), "{text}");
        assert!(
            text.contains(&format!("clause {clause} "))
                || text.contains(&format!("clause {clause}.")),
            "{text}"
        );
        assert!(text.contains("test.v:2"), "{text}");
    }
}

#[test]
fn analog_parts_need_mixed_signal_simulation() {
    let text = "`begin_keywords \"VAMS-2023\"\nmodule t; wreal w; endmodule\n`end_keywords";
    let found = errors(text);
    assert_eq!(found[0].0, "needs-mixed-signal", "{found:?}");
}
