use super::*;
use crate::preprocess::{Input, preprocess};

fn tree(text: &str) -> (SyntaxTree, Vec<String>) {
    let input = Input { texts: vec![("a.va".into(), text.into())], ..Input::default() };
    let (tree, reports) = parse(preprocess(&input));
    (tree, reports.into_list().iter().map(ToString::to_string).collect())
}

fn valid(text: &str) -> SyntaxTree {
    let (tree, errors) = tree(text);
    assert_eq!(errors, [""; 0], "{text}");
    tree
}

/// The codes and columns of errors in a text of one line.
fn errors(text: &str) -> Vec<String> {
    let input = Input { texts: vec![("a.va".into(), text.into())], ..Input::default() };
    let (_, reports) = parse(preprocess(&input));
    let short = |error: &Diagnostic| {
        let place = error.labels.first().map_or(String::new(), |(origin, _)| origin.to_string());
        format!("{} {}", error.code.as_deref().unwrap_or_default(), place.replace("a.va:", ""))
    };
    reports.into_list().iter().map(short).collect()
}

/// The value of a parameter as an outline in brackets.
fn expression(text: &str) -> String {
    fn write(node: super::super::Node<'_>, result: &mut String) {
        use super::super::Element;
        let single = node.children().count() == 1 && node.kind().is_expression();
        if !single {
            result.push('[');
        }
        for (index, child) in node.children().enumerate() {
            if index > 0 {
                result.push(' ');
            }
            match child {
                Element::Node(node) => write(node, result),
                Element::Leaf(leaf) => *result += leaf.raw(),
            }
        }
        if !single {
            result.push(']');
        }
    }
    let tree = valid(&format!("module m; parameter p = {text}; endmodule"));
    let parameter = tree.root().child(Kind::Module).and_then(|m| m.child(Kind::Parameter));
    let value = parameter.and_then(|p| p.child(Kind::Declarator)?.expressions().next());
    let mut result = String::new();
    write(value.unwrap(), &mut result);
    result
}

#[test]
fn groups_operators_by_rank() {
    assert_eq!(expression("a+b*c-d"), "[a + [b * c] - d]");
    assert_eq!(expression("-a**b"), "[[- a] ** b]");
    assert_eq!(expression("a**b**c"), "[a ** b ** c]");
    assert_eq!(
        expression("a||b&&c|d^e&f==g<h<<i+j*k"),
        "[a || [b && [c | [d ^ [e & [f == [g < [h << [i + [j * k]]]]]]]]]]"
    );
    assert_eq!(expression("a*b+c"), "[[a * b] + c]");
    assert_eq!(expression("a?b:c?d:e"), "[a ? b : c ? d : e]");
    assert_eq!(expression("a?b?1:2:c"), "[a ? [b ? 1 : 2] : c]");
    assert_eq!(expression("- -!a"), "[- - ! a]");
    assert_eq!(expression("f(a,,b[1].c)"), "[f [( a , [] , [b [[ 1 ]] . c] )]]");
    assert_eq!(expression("'{2{1,-1}}"), "['{ 2 { 1 , [- 1] } }]");
    assert_eq!(expression("8'hff+1"), "[[8 'h ff] + 1]");
    assert_eq!(expression("(1:2:3)"), "[( [1 : 2 : 3] )]");
}

#[test]
fn accepts_analog_modules() {
    valid(
        "(* desc = \"x\", units = \"V\" *) module m #(parameter real a = 1 from (0:inf), b = 2, \
         parameter integer c = 3 exclude 4) (p, .q(n[1:0]), {r, s}, );
         inout electrical p, n; input electrical [0:3] r; output s;
         electrical [0:3] bus; electrical x = 5.0; ground gnd; wire electrical w; wire [1:0] v;
         branch (p, n[1]) b1, b2[0:3]; branch (<p>) bp;
         parameter string t = \"a\" from '{\"a\", \"b\"} exclude (1) exclude [2:3);
         localparam real arr[0:1] = '{1.0, 2.0}; aliasparam z = a; aliasparam mm = $mfactor;
         real y[0:3][1:2] = '{1, 2}, u; integer i; string str; genvar g; event e;
         analog function real f; input a; real a; begin f = a; return a; end endfunction
         analog initial begin u = 1; end
         analog begin : name real k; integer j = 1;
           if (a) V(b1) <+ 1; else if (b) ; else begin end
           case (c) 1, 2: x = 1; default x = 2; endcase
           for (g = 0; g < 4; g = g + 1) I(bus[g]) <+ ddt(V(bus[g], gnd), 1u);
           while (1) break; repeat (3) begin continue; end
           V(p) : V(p, n) == 0; I(<p>) <+ 0;
           @(initial_step(\"dc\", \"tran\") or cross(V(p) - 1, +1,, 2) or timer(0, 1)) k = 1;
           @(posedge x, e) -> e; @e u = 2; @(final_step) $strobe(\"a\",, k); $finish; disable name;
           u = y[1][2] + str.x + inst.branch(p, n) + V(inst.branch(<p>)) + $temperature;
           potential(b1) <+ x.potential.abstol + $vt(3) + analysis(\"ac\");
         end
         sub #(.r(1), .$mfactor(2)) u1 (.a(p), .b()), u2 [0:3] (p, , n);
         sub #(1, 2) (p, n); defparam u1.r = 3, u1.x[1].y = 4;
         if (a) sub u3 (p); else if (b) begin : blk sub u4 (p); end else ;
         case (c) 1: sub u5 (p); default ; endcase
         for (g = 0; g < 2; g = g + 1) begin : l electrical q; analog V(q) <+ 0; end
         generate begin sub u6 (p); end endgenerate
         endmodule",
    );
}

#[test]
fn accepts_what_stands_beside_modules() {
    valid(
        "nature N; abstol = 1e-6; access = A; units = \"x\"; my = 3; endnature
         nature M : N; abstol = 1; endnature nature K : d.potential endnature
         discipline d potential N; flow M; domain continuous; flow.abstol = 1u; enddiscipline
         discipline \\logic ; domain discrete; enddiscipline
         (* a *) paramset ps m; parameter real w = 1 from [0:1]; localparam integer k = 1; real t;
           (* desc=\"a\" *) t = w; if (w > 1) t = 2; .r = w * 2; .$mfactor = 3; endparamset
         connectrules cr; connect a2d merged #(.x(1)) input a, output b; connect l2e a, b;
           connect x, y, z resolveto exclude; connect a, b resolveto c; endconnectrules
         connectmodule cm (a, d); inout a; electrical a; endmodule
         config c; design lib.top top2; default liblist a b; instance top.a.b use lib.x:config;
           cell lib.x liblist; endconfig",
    );
}

#[test]
fn accepts_digital_constructs() {
    valid(
        "macromodule m (input wire [3:0] a, b, output reg signed [1:0] c = 0, inout d);
         supply0 v; tri1 (strong0, pull1) #(1:2:3, 4) x = 1; trireg (small) [3:0] y; wreal w;
         reg [7:0] mem [0:255], r; time t; realtime rt; wire vectored signed [1:0] vv = 2;
         assign (weak0, highz1) #5 x = a & ~|b, y = 'bz; initial begin : i reg q; q = 1; end
         always @(posedge a or negedge b) begin r <= #1 a; r = @(b) c; r = repeat (3) @(b) 1; end
         always @* fork : f #10 r = 1; wait (a) r = 2; join always @(*) forever #1 r = ~r;
         initial begin force r = 1; release r; assign r = 2; deassign r; {r, c} = 3; disable i; end
         initial begin -> e; t1; t1(a, b); $display(\"a\"); casez (a) 2'b1?: r = 1; endcase end
         and (strong0, strong1) #3 g1 (a, b, c), (a, b, c); nmos n1 [0:3] (a, b, c); pullup p (a);
         function automatic signed [3:0] f; input [3:0] a; reg z; f = a >>> 1; endfunction
         function integer h (input a, input integer b); h = a === b; endfunction
         task tk; input a; output b; b = a; endtask task t2 (input a, output reg b); ; endtask
         udp u1 (a, b, c); udp #3 (a, b); udp (strong0, strong1) #(1, 2) u2 (a, b);
         specify specparam ts = 1, td = 1:2:3, PATHPULSE$a$b = (1, 2); showcancelled a, b;
          (a => b) = 1; (a, b *> c) = (1, 2, 3); if (a) (posedge a => (b + : c)) = (1);
          ifnone (a -*> b) = 1, 2; (negedge a[1] *> (c +: d)) = 3;
          $setup(a, posedge b &&& (c == 1), 3, n); $width(edge [01, 10] a, 1,, n); endspecify
         endmodule
         primitive p (o, a, b); output o; reg o; input a, b; initial o = 1'b0;
         table 0 (01) : ? : 1; r * : x : -; b1:0:1; endtable endprimitive
         primitive q (output reg o = 1, input a, b); table 01:1; endtable endprimitive",
    );
}

#[test]
fn reports_several_errors() {
    let text = "module m; real 1; real a; analog begin a = ; a = 2 3; b c; end real x endmodule";
    let expected = ["unexpected 1:16", "unexpected 1:44", "unexpected 1:52", "unexpected 1:57"];
    let mut found = errors(text);
    assert_eq!(found.pop().unwrap(), "unexpected 1:71");
    assert_eq!(found, expected);
}

#[test]
fn names_the_beginning_of_open_blocks() {
    let (_, list) = tree("module m;\nanalog begin\nx = 1;\nendmodule");
    assert_eq!(list.len(), 1);
    assert!(list[0].contains("`begin` has no `end`"), "{}", list[0]);
    assert!(list[0].contains("a.va:2:8") && list[0].contains("a.va:4:1"), "{}", list[0]);
    assert_eq!(errors("module m; real x;"), ["missing-end 1:1"]);
    assert_eq!(
        errors("module m; endmodule endmodule real x; module n; endmodule"),
        ["unexpected 1:21"]
    );
    assert_eq!(errors("module begin; endmodule"), ["unexpected 1:8"]);
}

#[test]
fn limits_nesting() {
    let deep = |count: usize| {
        let (open, close) = ("(".repeat(count), ")".repeat(count));
        errors(&format!("module m; parameter p = {open}1{close}; endmodule"))
    };
    assert_eq!(deep(MAX_NESTING), [""; 0]);
    assert_eq!(deep(MAX_NESTING + 1), ["too-deep 1:226"]);
    assert_eq!(deep(100_000).len(), 1);
    let begin = "begin ".repeat(100_000);
    assert_eq!(errors(&format!("module m; analog {begin}")), ["too-deep 1:1218"]);
    let chain = "+1".repeat(100_000);
    assert_eq!(errors(&format!("module m; parameter p = 1{chain}; endmodule")), [""; 0]);
    let chain = "else if (1) ; ".repeat(100_000);
    assert_eq!(errors(&format!("module m; analog if (0) ; {chain} endmodule")), [""; 0]);
    let signs = "- ".repeat(100_000);
    assert_eq!(errors(&format!("module m; parameter p = {signs}1; endmodule")), [""; 0]);
}
