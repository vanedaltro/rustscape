//! What a checked design has in it. The expected values were worked out by
//! hand from the programs.

mod support;

use rustscape_vams::model::{
    AnalogOperator, BranchKind, Design, Direction, Domain, Event, ExpressionId, ExpressionKind,
    Module, ModuleNode, RemoteBranch, StatementKind, SystemParameter, Type, Value, Variability,
};
use rustscape_vams::{Place, Program, Project};

fn program(text: &str) -> Program {
    let text = format!("`include \"disciplines.vams\"\n{text}");
    Project::new().source("test.va", text).parse()
}

fn design(text: &str, tops: &[&str]) -> Design {
    program(text).design(tops, &[]).unwrap_or_else(|errors| {
        let errors: Vec<String> = errors.iter().map(ToString::to_string).collect();
        panic!("{}", errors.join("\n"))
    })
}

/// The codes and texts of what is wrong with a design.
fn errors(text: &str, tops: &[&str]) -> Vec<String> {
    let errors = program(text).design(tops, &[]).expect_err("this has mistakes");
    errors.iter().map(|error| format!("{} {error}", error.code.as_deref().unwrap())).collect()
}

fn module<'d>(design: &'d Design, path: &str) -> &'d Module {
    &design.instance(path).unwrap_or_else(|| panic!("no instance {path}")).module
}

fn values(module: &Module, name: &str) -> Vec<Value> {
    let id = module.parameter(name).unwrap_or_else(|| panic!("no parameter {name}"));
    module.parameters[id.index()].values.clone()
}

fn real(design: &Design, path: &str, name: &str) -> f64 {
    values(module(design, path), name)[0].real().unwrap()
}

/// The paths of all nets that belong to the same node.
fn node(design: &Design, path: &str, net: &str) -> usize {
    let instance = design.instance(path).unwrap_or_else(|| panic!("no instance {path}"));
    let net = instance.module.net(net).unwrap();
    instance.nodes[instance.module.nets[net.index()].first.index()]
}

const PART: &str = "
module part(p, n);
    inout p, n;
    electrical p, n;
    parameter real r = 1 from (0:inf);
    parameter integer k = 2;
    localparam real g = 1 / r;
    aliasparam res = r;
    analog I(p, n) <+ V(p, n) * g;
endmodule
";

#[test]
fn calculates_constants() {
    let design = design(
        r#"
module m;
    parameter integer whole = 7 / 2;
    parameter integer minus = -7 / 2;
    parameter integer rest = -7 % 3;
    parameter real half = 7 / 2.0;
    parameter integer up = 2.5;
    parameter integer down = -2.5;
    parameter real power = 2 ** 3 ** 2;
    parameter integer bits = (12 & 10) | (1 << 6) ^ 3;
    parameter integer inverse = ~5;
    parameter integer shifted = -1 >> 28;
    parameter string text = {"a", {2{"bc"}}};
    parameter integer order = "abc" < "abd" && 3 > 2 || 1 / 0;
    parameter real chosen = 0 ? 1 / 0 : 2.5;
    parameter real list[1:3] = '{1.5, 1.5, 4};
    parameter real grid[0:1][2:1] = '{'{1, 2}, '{3, 4}};
    parameter real element = grid[1][2] + list[3];
    parameter real scaled = 1.5M + 2m + 3K;
    parameter integer based = 'hFF + 8'sb1111_1111 + 'o17;
    parameter real twice = $sqrt(16) + double(3) + $mfactor;
    analog function real double;
        input a;
        real a;
        double = 2 * a;
    endfunction
endmodule"#,
        &["m"],
    );
    let m = module(&design, "m");
    let single = |name: &str| values(m, name)[0].clone();
    assert_eq!(single("whole"), Value::Integer(3));
    assert_eq!(single("minus"), Value::Integer(-3));
    assert_eq!(single("rest"), Value::Integer(-1));
    assert_eq!(single("half"), Value::Real(3.5));
    assert_eq!(single("up"), Value::Integer(3));
    assert_eq!(single("down"), Value::Integer(-3));
    // Powers group from the left, unlike in most languages.
    assert_eq!(single("power"), Value::Real(64.0));
    // 8 | (64 ^ 3): `^` binds stronger than `|`.
    assert_eq!(single("bits"), Value::Integer(75));
    assert_eq!(single("inverse"), Value::Integer(-6));
    // `>>` fills with zeros.
    assert_eq!(single("shifted"), Value::Integer(15));
    assert_eq!(single("text"), Value::String("abcbc".into()));
    assert_eq!(single("order"), Value::Integer(1));
    assert_eq!(single("chosen"), Value::Real(2.5));
    assert_eq!(values(m, "list"), [1.5, 1.5, 4.0].map(Value::Real));
    // grid[1] is '{3, 4} and its index 2 comes first.
    assert_eq!(single("element"), Value::Real(7.0));
    assert_eq!(single("scaled"), Value::Real(1_503_000.002));
    // 255 - 1 + 15
    assert_eq!(single("based"), Value::Integer(269));
    assert_eq!(single("twice"), Value::Real(11.0));
}

#[test]
fn gives_parameters_their_values() {
    let text = format!(
        "{PART}
module top;
    electrical a, b;
    parameter real base = 5;
    part #(.r(base)) by_name (a, b);
    part #(3, 4) by_order (a, b);
    part #(.res(8)) by_alias (a, b);
    part #(.r(1)) replaced (a, b);
    part many[2:3] (a, b);
    defparam replaced.r = base * 4, many[3].k = 9;
endmodule"
    );
    let built = design(&text, &["top"]);
    assert_eq!(real(&built, "top.by_name", "r"), 5.0);
    assert_eq!(real(&built, "top.by_name", "g"), 0.2);
    assert_eq!(real(&built, "top.by_order", "r"), 3.0);
    assert_eq!(real(&built, "top.by_order", "k"), 4.0);
    assert_eq!(real(&built, "top.by_alias", "r"), 8.0);
    assert_eq!(real(&built, "top.replaced", "r"), 20.0);
    assert_eq!(real(&built, "top.many[2]", "k"), 2.0);
    assert_eq!(real(&built, "top.many[3]", "k"), 9.0);
    let paths: Vec<&str> = built.instances.iter().map(|i| i.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "top",
            "top.by_name",
            "top.by_order",
            "top.by_alias",
            "top.replaced",
            "top.many[2]",
            "top.many[3]"
        ]
    );
    // Values from outside go to the first of the modules.
    let program = program(&text);
    let built = program.design(&["top"], &[("base", vec![Value::Integer(7)])]).unwrap();
    assert_eq!(real(&built, "top.by_name", "r"), 7.0);
    let wrong = program.design(&["top"], &[("bass", vec![Value::Real(7.0)])]).unwrap_err();
    assert_eq!(wrong[0].code.as_deref(), Some("unknown-parameter"));
    let wrong = program.design(&["part"], &[("r", vec![Value::Real(-1.0)])]).unwrap_err();
    assert_eq!(wrong[0].code.as_deref(), Some("parameter-range"));
}

#[test]
fn ranges_decide_about_values() {
    let text = "
module m;
    parameter real x = 1 from (0:5] from [7:8) exclude 3 exclude [4:4.5];
endmodule";
    let program = program(text);
    for (value, permitted) in [
        (0.0, false),
        (0.1, true),
        (3.0, false),
        (3.9, true),
        (4.0, false),
        (4.5, false),
        (5.0, true),
        (6.0, false),
        (7.0, true),
        (8.0, false),
    ] {
        let result = program.design(&["m"], &[("x", vec![Value::Real(value)])]);
        assert_eq!(result.is_ok(), permitted, "{value}");
    }
}

#[test]
fn a_design_needs_valid_defaults() {
    let text = "
module m;
    parameter real x = 5 from [0:1];
endmodule";
    // The module itself is right as long as its user gives a value.
    assert_eq!(program(text).check().len(), 0);
    assert!(errors(text, &["m"])[0].starts_with("parameter-range"));
}

#[test]
fn joins_connected_nets() {
    let built = design(
        &format!(
            "{PART}
module middle(.outer(inner), other);
    inout inner, other;
    electrical inner, other;
    part a (inner, between);
    part b (.n(other), .p(between));
endmodule
module top;
    electrical x, y, gnd;
    electrical [1:2] bus;
    ground gnd;
    middle m (.other(gnd), .outer(x));
    part each[0:1] (bus, y);
    part same (bus[1], );
endmodule"
        ),
        &["top"],
    );
    assert_eq!(node(&built, "top.m.a", "p"), node(&built, "top", "x"));
    assert_eq!(node(&built, "top.m.a", "n"), node(&built, "top.m.b", "p"));
    let reference = node(&built, "top.m.b", "n");
    assert!(built.nodes[reference].ground);
    assert_eq!(built.nodes[reference].name, "top.gnd");
    assert_eq!(node(&built, "top.each[0]", "p"), node(&built, "top.same", "p"));
    assert_ne!(node(&built, "top.each[0]", "p"), node(&built, "top.each[1]", "p"));
    assert_eq!(node(&built, "top.each[0]", "n"), node(&built, "top.each[1]", "n"));
    // x, y, gnd, two of the bus, the net between and the open port
    assert_eq!(built.nodes.len(), 7);
    assert_eq!(built.instance("top.same").unwrap().connected, [true, false]);
    // The net between has no discipline of its own but gets that of the port.
    let between = &built.nodes[node(&built, "top.m.a", "n")];
    assert_eq!(&*built.natures[between.discipline.unwrap()].name, "electrical");
}

#[test]
fn nodes_take_the_smallest_tolerance() {
    let text = "
nature Fine : Voltage; abstol = 1e-9; endnature
discipline precise; potential Fine; flow Current; enddiscipline
module inner(p); inout p; precise p; endmodule
module top; electrical a = 2.5; inner i (a); endmodule";
    let built = design(text, &["top"]);
    assert_eq!(built.nodes.len(), 1);
    assert_eq!(built.nodes[0].potential_abstol, Some(1e-9));
    assert_eq!(built.nodes[0].flow_abstol, Some(1e-12));
    assert_eq!(built.nodes[0].start, Some(2.5));
}

#[test]
fn shares_equal_modules() {
    let built = design(
        &format!(
            "{PART}
module top;
    electrical a, b;
    part x[0:9] (a, b);
    part #(.r(2)) y (a, b);
endmodule"
        ),
        &["top"],
    );
    let first = &built.instance("top.x[0]").unwrap().module;
    let last = &built.instance("top.x[9]").unwrap().module;
    assert!(std::sync::Arc::ptr_eq(first, last));
    assert!(!std::sync::Arc::ptr_eq(first, &built.instance("top.y").unwrap().module));
}

#[test]
fn builds_generate_blocks() {
    let built = design(
        &format!(
            "{PART}
module top;
    parameter integer n = 3;
    electrical a, b;
    genvar i;
    for (i = 0; i < n; i = i + 1) begin
        part #(.r(i + 1)) u (a, b);
        if (i == 1) begin : special
            part v (a, b);
        end
    end
    if (n > 5) begin : big part w (a, b); end
    else begin : tiny part w (a, b); end
endmodule"
        ),
        &["top"],
    );
    let paths: Vec<&str> = built.instances.iter().skip(1).map(|i| i.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "top.genblk1[0].u",
            "top.genblk1[1].u",
            "top.genblk1[1].special.v",
            "top.genblk1[2].u",
            "top.tiny.w"
        ]
    );
    assert_eq!(real(&built, "top.genblk1[2].u", "r"), 3.0);
}

#[test]
fn defparams_change_which_instances_there_are() {
    let built = design(
        &format!(
            "{PART}
module inner;
    parameter integer n = 1;
    electrical a, b;
    genvar i;
    for (i = 0; i < n; i = i + 1) begin : g
        part u (a, b);
    end
endmodule
module top;
    inner x ();
    defparam x.n = 3;
    defparam x.g[2].u.r = 42;
endmodule"
        ),
        &["top"],
    );
    assert_eq!(built.instances.len(), 5);
    assert_eq!(real(&built, "top.x.g[2].u", "r"), 42.0);
}

#[test]
fn several_tops_and_parameters_of_other_modules() {
    let built = design(
        &format!(
            "{PART}
module constants; localparam real c = 6; parameter real d = c * 2; endmodule
module top; electrical a, b; part #(.r(constants.d)) u (a, b); endmodule
module annotate; defparam top.u.k = 11; endmodule"
        ),
        &["top", "annotate"],
    );
    assert_eq!(real(&built, "top.u", "r"), 12.0);
    assert_eq!(real(&built, "top.u", "k"), 11.0);
}

#[test]
fn system_parameters_go_down() {
    let built = design(
        &format!(
            "{PART}
module middle; electrical a, b; part #(.$mfactor(3), .$xposition(1)) u (a, b); endmodule
module top; middle #(.$mfactor(2), .$xposition(5)) m (); endmodule"
        ),
        &["top"],
    );
    let system = built.instance("top.m.u").unwrap().system;
    assert_eq!(system.get(SystemParameter::Multiplicity), 6.0);
    assert_eq!(system.get(SystemParameter::XPosition), 6.0);
}

#[test]
fn chooses_paramsets() {
    let text = "
module device(a, b);
    inout a, b;
    electrical a, b;
    parameter real l = 1, w = 1;
    (* desc = \"area\" *) real area;
    (* desc = \"length\" *) real length;
    analog begin area = l * w; length = l; end
endmodule
paramset choice device;
    parameter real size = 1 from [0:2];
    .l = size; .w = 10;
endparamset
paramset choice device;
    parameter real size = 1 from (2:9];
    parameter real other = 1;
    (* desc = \"twice\" *) real twice;
    real length;
    .l = size * 100; .w = other;
    twice = 2 * .area;
    .area = .area + 1;
endparamset
module top;
    electrical x, y;
    choice #(.size(2)) little (x, y);
    choice #(.size(3)) great (x, y);
    choice #(.size(1), .other(1)) nothing (x, y);
endmodule";
    let failed = errors(text, &["top"]);
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert!(failed[0].starts_with("no-paramset"));
    let text = text.replace("choice #(.size(1), .other(1)) nothing (x, y);", "");
    let built = design(&text, &["top"]);
    assert_eq!(real(&built, "top.little", "l"), 2.0);
    assert_eq!(real(&built, "top.little", "w"), 10.0);
    assert_eq!(real(&built, "top.great", "l"), 300.0);
    let set = &built.instance("top.great").unwrap().paramsets[0];
    assert_eq!(&*set.name, "choice");
    assert_eq!(set.body.statements.len(), 1);
    assert_eq!(set.outputs.len(), 1);
    // `length` of the paramset hides that of the module.
    let variables = &module(&built, "top.great").body.variables;
    let hidden: Vec<&str> = set.hidden.iter().map(|id| &*variables[id.index()].name).collect();
    assert_eq!(hidden, ["length"]);
    assert_eq!(&*variables[set.outputs[0].0.index()].name, "area");
}

#[test]
fn checked_statements_have_types_and_names() {
    let built = design(
        "
module m(p, n);
    inout p, n;
    electrical p, n;
    branch (p, n) b;
    parameter integer on = 0;
    genvar i;
    real x[0:1];
    integer k;
    analog begin
        for (i = 0; i < 2; i = i + 1) x[i] = i * V(b);
        k = V(n, p);
        I(b) <+ ddt(x[1]) + $param_given(on) + $temperature * 0;
        @(cross(V(p) - 1, +1)) k = 1;
    end
endmodule",
        &["m"],
    );
    let m = module(&built, "m");
    assert_eq!(m.ports[1].direction, Direction::InOut);
    let kinds: Vec<&StatementKind> = m.body.statements.iter().map(|s| &s.kind).collect();
    let [
        StatementKind::Assign(first, _),
        StatementKind::Assign(second, _),
        StatementKind::Assign(k, rounded),
        StatementKind::Contribute(access, sum),
        StatementKind::Event(events, inner),
    ] = kinds[..]
    else {
        panic!("{kinds:?}")
    };
    // The loop over the genvar is unrolled.
    let index = |id: ExpressionId| &m.body[id].kind;
    assert_eq!(index(first.indices[0]), &ExpressionKind::Literal(Value::Integer(0)));
    assert_eq!(index(second.indices[0]), &ExpressionKind::Literal(Value::Integer(1)));
    assert_eq!(&*m.body.variables[k.variable.index()].name, "k");
    let ExpressionKind::Convert(probe) = m.body[*rounded].kind else { panic!() };
    assert_eq!((m.body[*rounded].ty, m.body[probe].ty), (Type::Integer, Type::Real));
    // V(n, p) belongs to no named branch.
    let ExpressionKind::Probe(probe) = m.body[probe].kind else { panic!() };
    let branch = &m.branches[probe.branch.index()];
    assert_eq!((branch.name.as_deref(), branch.kind), (None, BranchKind::Own));
    assert!(access.flow && !access.reversed);
    assert_eq!(m.branches[access.branch.index()].name.as_deref(), Some("b"));
    assert_eq!(m.body[*sum].variability, Variability::Varying);
    let operators = m
        .body
        .expressions
        .iter()
        .filter(|e| matches!(e.kind, ExpressionKind::Operator(AnalogOperator::Ddt, _)));
    assert_eq!(operators.count(), 1);
    // `$param_given` is known when the design is built.
    let system = m.body.expressions.iter().filter(|e| matches!(e.kind, ExpressionKind::System(..)));
    assert_eq!(system.count(), 1);
    assert!(matches!(events[..], [Event::Cross(_)]) && inner.len() == 1);
    // Operands come before what uses them.
    for (index, expression) in m.body.expressions.iter().enumerate() {
        assert!(expression.kind.operands().iter().all(|id| (id.0 as usize) < index));
    }
}

#[test]
fn both_directions_of_a_pair_are_one_branch() {
    let built = design(
        "
module m;
    electrical a, b;
    analog begin
        I(a, b) <+ V(b, a);
        I(b, a) <+ 1;
    end
endmodule",
        &["m"],
    );
    let m = module(&built, "m");
    assert_eq!(m.branches.len(), 1);
    let reversed: Vec<bool> = m
        .body
        .expressions
        .iter()
        .filter_map(|e| if let ExpressionKind::Probe(a) = e.kind { Some(a.reversed) } else { None })
        .collect();
    assert_eq!(reversed, [true]);
}

#[test]
fn finds_names_of_other_instances() {
    let text = format!(
        "{PART}
module watcher;
    electrical own;
    analog I(own) <+ V(top.u.p) + I(top.u.branch(p, n)) + top.u.r + V(own);
endmodule
module top;
    electrical a, b;
    part #(.r(4)) u (a, b);
    watcher w ();
endmodule"
    );
    let built = design(&text, &["top"]);
    let watcher = module(&built, "top.w");
    let instance = built.instance("top.w").unwrap();
    let remote = watcher.nodes.iter().position(|n| matches!(n, ModuleNode::Remote(..))).unwrap();
    assert_eq!(instance.nodes[remote], node(&built, "top", "a"));
    assert!(watcher.branches.iter().any(|branch| matches!(
        branch.kind,
        BranchKind::Remote(id, RemoteBranch::Unnamed(..)) if built.instances[id.index()].path == "top.u"
    )));
    let four = |e: &&rustscape_vams::model::Expression| matches!(e.kind, ExpressionKind::Literal(Value::Real(value)) if value == 4.0);
    assert_eq!(watcher.body.expressions.iter().filter(four).count(), 1);
    let missing = errors(&text.replace("branch(p, n)", "branch(p)"), &["top"]);
    assert!(missing.len() == 1 && missing[0].starts_with("unknown-name"), "{missing:?}");
}

#[test]
fn a_module_can_give_the_net_of_another_a_discipline() {
    let built = design(
        "
module inner; wire w; endmodule
module top; inner i (); electrical i.w; inner j (); endmodule",
        &["top"],
    );
    assert_eq!(built.nodes.len(), 2);
    let node_of = |path: &str| &built.nodes[node(&built, path, "w")];
    assert!(node_of("top.i").discipline.is_some());
    assert!(node_of("top.j").discipline.is_none());
}

#[test]
fn natures_have_their_values() {
    let built = design(
        "
nature Base; units = \"b\"; access = Bs; abstol = 2 * 1u; custom = 3 + 4; endnature
nature Derived : Base; abstol = 1n; endnature
discipline changed; potential Derived; flow Base; flow.abstol = 5u; enddiscipline
module m; electrical a; endmodule",
        &["m"],
    );
    let natures = &built.natures;
    let nature = &natures[natures.nature("Derived").unwrap()];
    assert_eq!((nature.abstol, &*nature.access, &*nature.units), (1e-9, "Bs", "b"));
    let changed = natures.discipline("changed").unwrap();
    assert_eq!(natures[changed].domain, Some(Domain::Continuous));
    assert_eq!(natures[natures.bound(changed, true).unwrap()].abstol, 5e-6);
    let current = &natures[natures.nature("Current").unwrap()];
    assert_eq!((current.abstol, &*current.units), (1e-12, "A"));
}

#[test]
fn messages_name_use_and_definition_of_a_macro() {
    let text = "`define HALF(x) (x) / missing\nmodule m;\n    real a;\n    analog a = `HALF(3);\nendmodule";
    let messages = Project::new().source("m.va", text).parse().check();
    assert_eq!(messages.len(), 1);
    let places: Vec<String> = messages[0].labels.iter().map(|(at, _)| at.to_string()).collect();
    assert!(places[0].contains("m.va:4:16"), "{places:?}");
    assert!(places.iter().any(|place| place.contains("m.va:1:23")), "{places:?}");
}

#[test]
fn directives_reach_the_module() {
    let built = design(
        "`timescale 10us / 1ns\n`default_transition 3n\nmodule m; endmodule\n`resetall\nmodule n; endmodule",
        &["m", "n"],
    );
    let m = module(&built, "m");
    assert_eq!(m.default_transition, Some(3e-9));
    let (unit, precision) = m.timescale.unwrap();
    assert!((unit - 1e-5).abs() < 1e-18 && (precision - 1e-9).abs() < 1e-22);
    assert_eq!(module(&built, "n").default_transition, None);
}

#[test]
fn places_lead_back_to_the_text() {
    let program = program("module m;\n  electrical node_name;\nendmodule");
    let design = program.design(&["m"], &[]).unwrap();
    let place: Place = module(&design, "m").nets[0].place;
    let tree = program.syntax();
    let token = tree.tokens()[place.first as usize];
    assert_eq!(tree.sources().text(token.span), "node_name");
}

#[test]
fn the_result_is_always_the_same() {
    for (path, text) in support::corpus("valid") {
        let build = || {
            let program = Project::new().source("x.va", text.as_str()).parse();
            let top = program.modules().last().map(ToString::to_string).unwrap();
            let design = program.design(&[&top], &[]).unwrap();
            format!("{:?}{:?}{:?}", design.instances, design.nodes, design.warnings)
        };
        assert!(build() == build(), "{}", path.display());
    }
}

#[test]
fn simulator_parameters_are_known_in_constants() {
    let text = "module m; parameter real r = 2 * $simparam(\"minr\", 1m); endmodule";
    let value = |project: Project| {
        let design = project.source("m.va", text).parse().design(&["m"], &[]).unwrap();
        let value = design.instances[0].module.parameters[0].values[0].clone();
        let Value::Real(value) = value else { panic!("{value:?}") };
        value
    };
    assert!((value(Project::new()) - 2e-3).abs() < 1e-15);
    assert!((value(Project::new().simulator_value("minr", 5.0)) - 10.0).abs() < 1e-12);
    let text = "module m; parameter real r = $simparam(\"minr\"); endmodule";
    let errors = Project::new().source("m.va", text).parse().check();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].code.as_deref(), Some("not-constant"));
}

#[test]
fn texts_can_go_on_in_the_next_line() {
    let text = "`define T \"ab\\\nc\"\nmodule m; parameter string s = `T; endmodule";
    let design = Project::new().source("m.va", text).parse().design(&["m"], &[]).unwrap();
    let codes: Vec<_> = design.warnings.iter().filter_map(|w| w.code.as_deref()).collect();
    assert_eq!(codes, ["continued-text"]);
    assert_eq!(design.instances[0].module.parameters[0].values[0], Value::String("abc".into()));
}

#[test]
fn arguments_take_the_type_of_the_function() {
    let text = "
module m;
    parameter real quotient = outer(3);
    parameter integer grand = fits(1);
    analog function real divide;
        inout x, y;
        real x, y;
        divide = x / y;
    endfunction
    analog function real outer;
        input a;
        integer a, k, l;
        real unused;
        begin
            k = a;
            l = 2;
            outer = divide(k, l);
        end
    endfunction
    analog function real store;
        output to;
        input start;
        real to, start;
        to = start;
    endfunction
    analog function integer fits;
        input a;
        integer a, k;
        real unused;
        begin
            unused = store(k, 1e3);
            fits = k;
        end
    endfunction
endmodule";
    let built = design(text, &["m"]);
    // 3.0 / 2.0 and not the division of whole numbers
    assert_eq!(values(module(&built, "m"), "quotient"), [Value::Real(1.5)]);
    assert_eq!(values(module(&built, "m"), "grand"), [Value::Integer(1000)]);
    let failed = errors(&text.replace("1e3", "1e12"), &["m"]);
    assert!(failed.len() == 1 && failed[0].starts_with("invalid-value"), "{failed:?}");
}

#[test]
fn texts_cannot_be_repeated_a_negative_number_of_times() {
    let text = "module m; parameter integer n = 0; parameter string s = {n{\"ab\"}}; endmodule";
    assert_eq!(values(module(&design(text, &["m"]), "m"), "s"), [Value::String("".into())]);
    let failed = errors(&text.replace("n = 0", "n = -1"), &["m"]);
    assert!(failed.len() == 1 && failed[0].starts_with("invalid-value"), "{failed:?}");
}

#[test]
fn phases_of_an_analysis_have_their_own_variability() {
    let built = design(
        "module m; real x; analog x = analysis(\"ac\") + 2 * phase(1);
analog function real phase; input a; real a; phase = analysis(\"ic\") * a; endfunction
endmodule",
        &["m"],
    );
    let body = &module(&built, "m").body;
    let of = |wanted: fn(&ExpressionKind) -> bool| {
        body.expressions.iter().find(|e| wanted(&e.kind)).unwrap().variability
    };
    assert_eq!(of(|kind| matches!(kind, ExpressionKind::Analysis(_))), Variability::Analysis);
    assert_eq!(of(|kind| matches!(kind, ExpressionKind::Call(..))), Variability::Phase);
}

#[test]
fn blocks_without_a_name_avoid_all_other_names() {
    let built = design(
        "
module leaf; endmodule
module m #(parameter integer genblk2 = 1) ();
    if (1) begin leaf a (); end
    if (1) begin leaf a (); end
    if (1) begin : genblk1 leaf a (); end
endmodule",
        &["m"],
    );
    let paths: Vec<&str> = built.instances.iter().skip(1).map(|i| i.path.as_str()).collect();
    assert_eq!(paths, ["m.genblk01.a", "m.genblk02.a", "m.genblk1.a"]);
}

#[test]
fn every_missing_file_is_reported() {
    let directory =
        std::env::temp_dir().join(format!("rustscape-vams-missing-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let present = directory.join("present.va");
    std::fs::write(&present, "`include \"missing.va\"\nmodule m; endmodule").unwrap();
    let project = Project::new().file(directory.join("absent.va")).file(&present);
    let codes: Vec<_> = project.parse().check().into_iter().filter_map(|e| e.code).collect();
    std::fs::remove_dir_all(&directory).unwrap();
    assert_eq!(codes.len(), 2, "{codes:?}");
    assert!(codes.iter().any(|code| &**code == "unreadable-file"));
    assert!(codes.iter().any(|code| &**code == "unknown-file"));
}

#[test]
fn names_of_modules_around_have_their_present_values() {
    let text = "
module leaf; parameter real x = 1; endmodule
module middle;
    parameter integer k = 2;
    leaf #(.x(top.b)) a ();
    leaf #(.x(middle.k)) b ();
    if (top.b > 6) begin : more leaf c (); end
endmodule
module top; parameter real b = 3; middle #(.k(5)) m (); endmodule
module other; leaf #(.x(top.b)) a (); endmodule";
    let program = program(text);
    let built = program.design(&["top", "other"], &[("b", vec![Value::Real(7.0)])]).unwrap();
    assert_eq!(real(&built, "top.m.a", "x"), 7.0);
    assert_eq!(real(&built, "top.m.b", "x"), 5.0);
    assert_eq!(real(&built, "other.a", "x"), 7.0);
    assert!(built.instance("top.m.more.c").is_some());
    // Without `top` in the design, its default value counts.
    let built = program.design(&["other"], &[]).unwrap();
    assert_eq!(real(&built, "other.a", "x"), 3.0);
    // Here the value of `top` is changed too late to be used.
    let late = format!("{text}\nmodule change; defparam top.b = 7; endmodule");
    let failed = errors(&late, &["other", "top", "change"]);
    assert!(failed.len() == 1 && failed[0].starts_with("not-constant"), "{failed:?}");
    assert_eq!(real(&design(&late, &["top", "other", "change"]), "other.a", "x"), 7.0);
}

#[test]
fn checking_chooses_paramsets_by_their_ranges() {
    let text = "
module device; parameter real l = 1; endmodule
paramset choice device; parameter real size = 5 from [0:1); .l = 10 + size; endparamset
paramset choice device; parameter real size = 5 from [1:9); .l = 20 + size; endparamset
module top; choice u (); endmodule";
    assert_eq!(real(&design(text, &["top"]), "top.u", "l"), 25.0);
    // The first one fits only outside of its range.
    let messages = program(text).check();
    assert!(messages.is_empty(), "{messages:?}");
    // A value that only the user of `top` can give is no mistake of `top`.
    let open = text.replace("size = 5", "size = 50");
    assert_eq!(program(&open).check().len(), 0);
    assert!(errors(&open, &["top"])[0].starts_with("no-paramset"));
}
