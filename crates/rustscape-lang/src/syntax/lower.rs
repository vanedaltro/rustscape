//! Turns the syntax tree into plain data.

use super::ast::{
    Annotation, Argument, Assert, Assignment, Attribute, Base, BinaryOperator, Block, Branch,
    Clause, Comment, Component, Conditional, Connect, Definition, Domain, Edition, Enumeration,
    EnumerationMember, Equation, Expr, ExprKind, Fault, File, ForSection, ForStatement, Function,
    Import, InitialMode, Let, MechanismSection, Member, MemberClass, MemberSection, Mode,
    ModeChart, Name, NamedStatement, PartClass, Path, Section, Statement, Target, Transition,
    UnaryOperator, When, WhenClause,
};
use super::kind::SyntaxKind;
use super::span::Span;
use super::tree::{SyntaxNode, SyntaxToken, SyntaxTree};

/// Converts a whole file. The main definition is the first one; what follows
/// it is for use in this file only.
pub(super) fn file(tree: &SyntaxTree) -> File {
    let root = tree.root();
    let mut file = File {
        edition: None,
        imports: Vec::new(),
        definition: None,
        functions: Vec::new(),
        enumerations: Vec::new(),
        span: Span::new(0, tree.source().len()),
    };
    for node in root.child_nodes() {
        let found = match node.kind() {
            SyntaxKind::Edition => {
                file.edition = edition(node);
                continue;
            }
            SyntaxKind::Import => {
                file.imports.push(import(node));
                continue;
            }
            SyntaxKind::Component => Definition::Component(component(node)),
            SyntaxKind::Domain => Definition::Domain(domain(node)),
            SyntaxKind::Function => Definition::Function(function(node)),
            SyntaxKind::Enumeration | SyntaxKind::EnumerationClass => {
                Definition::Enumeration(enumeration(node))
            }
            _ => continue,
        };
        if file.definition.is_none() {
            file.definition = Some(found);
            continue;
        }
        match found {
            Definition::Function(function) => file.functions.push(function),
            Definition::Enumeration(enumeration) => file.enumerations.push(enumeration),
            // The parser has reported a second component or domain.
            Definition::Component(_) | Definition::Domain(_) => {}
        }
    }
    file
}

/// The nodes in the body of a block.
fn items(node: SyntaxNode<'_>) -> impl Iterator<Item = SyntaxNode<'_>> {
    node.child(SyntaxKind::Body).into_iter().flat_map(SyntaxNode::child_nodes)
}

fn first_text(node: SyntaxNode<'_>) -> &str {
    node.child_tokens().next().map_or("", SyntaxToken::text)
}

fn has_token(node: SyntaxNode<'_>, kind: SyntaxKind) -> bool {
    node.child_tokens().any(|token| token.kind() == kind)
}

fn name(node: SyntaxNode<'_>) -> Name {
    Name { text: first_text(node).to_owned(), span: node.span() }
}

/// The name directly below a node.
fn name_in(node: SyntaxNode<'_>) -> Name {
    node.child(SyntaxKind::Name).map_or_else(|| absent_name(node), name)
}

fn absent_name(node: SyntaxNode<'_>) -> Name {
    let end = node.span().end;
    Name { text: String::new(), span: Span::new(end, end) }
}

fn names(node: SyntaxNode<'_>) -> Vec<Name> {
    node.child_nodes().filter(|child| child.kind() == SyntaxKind::Name).map(name).collect()
}

fn path(node: SyntaxNode<'_>) -> Path {
    Path { names: names(node), span: node.span() }
}

fn path_in(node: SyntaxNode<'_>) -> Path {
    node.child(SyntaxKind::Path)
        .map_or_else(|| Path { names: Vec::new(), span: absent_name(node).span }, path)
}

fn edition(node: SyntaxNode<'_>) -> Option<Edition> {
    let number = node.child_tokens().find(|token| token.kind() == SyntaxKind::Number)?;
    Some(Edition { year: number.text().parse().ok()?, span: node.span() })
}

fn import(node: SyntaxNode<'_>) -> Import {
    let wildcard = has_token(node, SyntaxKind::DotStar);
    let alias = node.child(SyntaxKind::Name).map(name);
    Import { path: path_in(node), wildcard, alias, span: node.span() }
}

fn component(node: SyntaxNode<'_>) -> Component {
    let base = node.child(SyntaxKind::Extends).map(|base| Base {
        path: path_in(base),
        overrides: arguments_in(base),
        span: base.span(),
    });
    Component {
        mechanism: first_text(node) == "mechanism",
        attributes: attributes(node),
        name: name_in(node),
        base,
        description: description(node),
        sections: sections(node),
        span: node.span(),
    }
}

fn domain(node: SyntaxNode<'_>) -> Domain {
    Domain {
        attributes: attributes(node),
        name: name_in(node),
        description: description(node),
        sections: sections(node),
        span: node.span(),
    }
}

fn function(node: SyntaxNode<'_>) -> Function {
    let list = |kind| node.child(kind).map_or_default(names);
    let mut body = Vec::new();
    for item in items(node) {
        if item.kind() == SyntaxKind::Definitions {
            body.extend(items(item).filter_map(statement));
        } else {
            body.extend(statement(item));
        }
    }
    Function {
        outputs: list(SyntaxKind::Outputs),
        name: name_in(node),
        inputs: list(SyntaxKind::Inputs),
        description: description(node),
        body,
        span: node.span(),
    }
}

fn enumeration(node: SyntaxNode<'_>) -> Enumeration {
    let is_class = node.kind() == SyntaxKind::EnumerationClass;
    let mut found = Enumeration {
        name: name_in(node),
        base: node.child(SyntaxKind::Path).map(path),
        description: description(node),
        members: Vec::new(),
        methods: Vec::new(),
        span: node.span(),
    };
    if !is_class {
        found.members = items(node).filter_map(enumeration_member).collect();
        return found;
    }
    for block in items(node) {
        match block.kind() {
            SyntaxKind::EnumerationBlock => {
                found.members.extend(items(block).filter_map(enumeration_member));
            }
            SyntaxKind::Methods => {
                let functions = items(block).filter(|n| n.kind() == SyntaxKind::Function);
                found.methods.extend(functions.map(function));
            }
            _ => {}
        }
    }
    found
}

fn enumeration_member(node: SyntaxNode<'_>) -> Option<EnumerationMember> {
    if node.kind() != SyntaxKind::EnumerationMember {
        return None;
    }
    let value = match node.child(SyntaxKind::Arguments) {
        Some(arguments) => arguments.child_nodes().next().map(expression),
        None => node.child_nodes().nth(1).map(expression),
    };
    Some(EnumerationMember {
        name: name_in(node),
        value,
        comment: comment_after(node),
        span: node.span(),
    })
}

// Comments.

fn comment(token: SyntaxToken<'_>) -> Comment {
    let text = token.text();
    let text = text.strip_prefix('%').unwrap_or(text).trim().to_owned();
    Comment { text, span: token.span() }
}

/// The comment lines between the header of a definition and what follows them.
fn description(node: SyntaxNode<'_>) -> Vec<Comment> {
    // A comment next to the header does not describe the definition.
    first_comments(node, 0)
}

/// The comments at the begin of a body, if at least one line has ended before.
fn first_comments(node: SyntaxNode<'_>, mut line_ends: usize) -> Vec<Comment> {
    let Some(body) = node.child(SyntaxKind::Body) else { return Vec::new() };
    let mut comments = Vec::new();
    for token in body.tokens() {
        match token.kind() {
            SyntaxKind::Newline => line_ends += 1,
            SyntaxKind::Whitespace => continue,
            SyntaxKind::LineComment if line_ends > 0 => {
                comments.push(comment(token));
                line_ends = 0;
                continue;
            }
            SyntaxKind::LineComment => {}
            _ => break,
        }
        if line_ends > 1 && !comments.is_empty() {
            break;
        }
    }
    comments
}

/// The comment that follows a node on the same line.
fn comment_after(node: SyntaxNode<'_>) -> Option<Comment> {
    let mut token = node.tokens().next_back()?.next()?;
    loop {
        match token.kind() {
            SyntaxKind::LineComment => return Some(comment(token)),
            SyntaxKind::Whitespace | SyntaxKind::Semicolon | SyntaxKind::Comma => {
                token = token.next()?;
            }
            _ => return None,
        }
    }
}

// Sections.

fn attributes(node: SyntaxNode<'_>) -> Vec<Attribute> {
    node.child(SyntaxKind::Attributes).map_or_default(named)
}

/// The nodes of the form `name = value` directly below a node.
fn named(node: SyntaxNode<'_>) -> Vec<Attribute> {
    node.child_nodes()
        .filter(|child| child.kind() == SyntaxKind::Named)
        .map(|child| Attribute {
            name: name_in(child),
            value: operand(child, 1),
            span: child.span(),
        })
        .collect()
}

fn sections(node: SyntaxNode<'_>) -> Vec<Section> {
    items(node).filter_map(section).collect()
}

fn section(node: SyntaxNode<'_>) -> Option<Section> {
    Some(match node.kind() {
        SyntaxKind::MemberSection if let Some(class) = part_class(first_text(node)) => {
            Section::Mechanism(MechanismSection {
                class,
                members: items(node).filter_map(member).collect(),
                span: node.span(),
            })
        }
        SyntaxKind::MemberSection => Section::Members(MemberSection {
            class: member_class(first_text(node)),
            attributes: attributes(node),
            members: items(node).filter_map(member).collect(),
            span: node.span(),
        }),
        SyntaxKind::BranchSection => Section::Branches(block(node, branch)),
        SyntaxKind::ConnectionSection => Section::Connections(block(node, connect)),
        SyntaxKind::EquationSection => Section::Equations(block(node, statement)),
        SyntaxKind::EventSection => Section::Events(block(node, when)),
        SyntaxKind::ModeChartSection => Section::ModeCharts(block(node, mode_chart)),
        SyntaxKind::FaultSection => Section::Faults(block(node, fault)),
        SyntaxKind::AnnotationSection => Section::Annotations(block(node, annotation)),
        SyntaxKind::IfSection => Section::If(conditional(node, section)),
        SyntaxKind::ForSection => Section::For(ForSection {
            index: name_in(node),
            range: loop_range(node),
            sections: sections(node),
            span: node.span(),
        }),
        SyntaxKind::Function => Section::Function(function(node)),
        _ => return None,
    })
}

fn block<T>(node: SyntaxNode<'_>, item: fn(SyntaxNode<'_>) -> Option<T>) -> Block<T> {
    Block {
        attributes: attributes(node),
        items: items(node).filter_map(item).collect(),
        span: node.span(),
    }
}

fn part_class(word: &str) -> Option<PartClass> {
    Some(match word {
        "bodies" => PartClass::Bodies,
        "joints" => PartClass::Joints,
        "constraints" => PartClass::Constraints,
        "contacts" => PartClass::Contacts,
        "ports" => PartClass::Ports,
        "sensors" => PartClass::Sensors,
        _ => return None,
    })
}

fn member_class(word: &str) -> MemberClass {
    match word {
        "variables" => MemberClass::Variables,
        "inputs" => MemberClass::Inputs,
        "outputs" => MemberClass::Outputs,
        "nodes" => MemberClass::Nodes,
        "intermediates" => MemberClass::Intermediates,
        "components" => MemberClass::Components,
        _ => MemberClass::Parameters,
    }
}

fn member(node: SyntaxNode<'_>) -> Option<Member> {
    if node.kind() != SyntaxKind::Member {
        return None;
    }
    let (target, value) = sides(node);
    Some(Member {
        target: target_of(target),
        value: (value.kind != ExprKind::Missing).then_some(value),
        comment: comment_after(node),
        span: node.span(),
    })
}

fn branch(node: SyntaxNode<'_>) -> Option<Branch> {
    (node.kind() == SyntaxKind::Branch).then(|| Branch {
        variable: operand(node, 0),
        from: operand(node, 1),
        to: operand(node, 2),
        span: node.span(),
    })
}

fn connect(node: SyntaxNode<'_>) -> Option<Connect> {
    (node.kind() == SyntaxKind::Call)
        .then(|| Connect { ports: arguments_in(node), span: node.span() })
}

fn when(node: SyntaxNode<'_>) -> Option<When> {
    if node.kind() != SyntaxKind::When {
        return None;
    }
    let clauses = node.child_nodes().map(|clause| WhenClause {
        event: operand(clause, 0),
        updates: items(clause).filter_map(assignment).collect(),
        span: clause.span(),
    });
    Some(When { clauses: clauses.collect(), span: node.span() })
}

fn mode_chart(node: SyntaxNode<'_>) -> Option<ModeChart> {
    if node.kind() != SyntaxKind::ModeChart {
        return None;
    }
    let of = |kind| items(node).filter(move |child| child.kind() == kind).flat_map(items);
    Some(ModeChart {
        name: name_in(node),
        modes: of(SyntaxKind::ModeSection).filter_map(mode).collect(),
        transitions: of(SyntaxKind::TransitionSection).filter_map(transition).collect(),
        initial: of(SyntaxKind::InitialSection).filter_map(initial_mode).collect(),
        span: node.span(),
    })
}

fn mode(node: SyntaxNode<'_>) -> Option<Mode> {
    if node.kind() != SyntaxKind::Mode {
        return None;
    }
    let of = |kind| items(node).filter(move |child| child.kind() == kind);
    Some(Mode {
        name: name_in(node),
        entry: of(SyntaxKind::EntrySection).flat_map(items).filter_map(assignment).collect(),
        equations: of(SyntaxKind::EquationSection).map(|n| block(n, statement)).collect(),
        span: node.span(),
    })
}

fn fault(node: SyntaxNode<'_>) -> Option<Fault> {
    if node.kind() != SyntaxKind::Fault {
        return None;
    }
    let of = |kind| items(node).filter(move |child| child.kind() == kind);
    Some(Fault {
        name: name_in(node),
        // Next to the name, there is room for a short one.
        description: first_comments(node, 1),
        parameters: of(SyntaxKind::MemberSection).flat_map(items).filter_map(member).collect(),
        changes: of(SyntaxKind::ChangeSection).flat_map(items).filter_map(assignment).collect(),
        equations: of(SyntaxKind::EquationSection).map(|n| block(n, statement)).collect(),
        span: node.span(),
    })
}

fn transition(node: SyntaxNode<'_>) -> Option<Transition> {
    if node.kind() != SyntaxKind::Transition {
        return None;
    }
    // The condition can be a name too, so only names before `:` are modes.
    let colon = node.child_tokens().find(|token| token.kind() == SyntaxKind::Colon)?;
    let is_mode = |name: &Name| name.span.start < colon.span().start;
    let mut modes = names(node).into_iter().filter(is_mode);
    let from = modes.next()?;
    let second = modes.next()?;
    let third = modes.next();
    let condition = node.child_nodes().next_back().map(expression)?;
    let (through, to) = match third {
        Some(to) => (Some(second), to),
        None => (None, second),
    };
    Some(Transition { from, through, to, condition, span: node.span() })
}

fn initial_mode(node: SyntaxNode<'_>) -> Option<InitialMode> {
    (node.kind() == SyntaxKind::InitialMode).then(|| InitialMode {
        mode: name_in(node),
        condition: operand(node, 1),
        span: node.span(),
    })
}

fn annotation(node: SyntaxNode<'_>) -> Option<Annotation> {
    if node.kind() != SyntaxKind::Annotation {
        return None;
    }
    let span = node.span();
    if !has_token(node, SyntaxKind::Colon) {
        let setting = Attribute { name: name_in(node), value: operand(node, 1), span };
        return Some(Annotation { members: Vec::new(), settings: vec![setting], span });
    }
    let members = match target_of(operand(node, 0)) {
        Target::Name(name) | Target::Element(name, _) => vec![name],
        Target::List(names) => names.into_iter().flatten().collect(),
        Target::Other(_) => Vec::new(),
    };
    Some(Annotation { members, settings: named(node), span })
}

// Statements.

fn conditional<T>(
    node: SyntaxNode<'_>,
    item: impl Fn(SyntaxNode<'_>) -> Option<T>,
) -> Conditional<T> {
    let mut found = Conditional {
        clauses: Vec::new(),
        otherwise: None,
        elementwise: has_token(node, SyntaxKind::DotEnd),
        span: node.span(),
    };
    for clause in node.child_nodes() {
        let content = items(clause).filter_map(&item).collect();
        if matches!(first_text(clause), "else" | ".else") {
            found.otherwise = Some(content);
        } else {
            found.clauses.push(Clause {
                condition: operand(clause, 0),
                items: content,
                span: clause.span(),
            });
        }
    }
    found
}

fn statement(node: SyntaxNode<'_>) -> Option<Statement> {
    Some(match node.kind() {
        SyntaxKind::Equation => {
            let (left, right) = sides(node);
            Statement::Equation(Equation { left, right, span: node.span() })
        }
        SyntaxKind::NamedStatement => Statement::Named(Box::new(NamedStatement {
            name: name_in(node),
            statement: node.child_nodes().last().and_then(statement)?,
            span: node.span(),
        })),
        SyntaxKind::Assert => {
            let arguments = node.child(SyntaxKind::Call).map_or_default(arguments_in);
            Statement::Assert(Assert { arguments, span: node.span() })
        }
        SyntaxKind::IfStatement => Statement::If(conditional(node, statement)),
        SyntaxKind::LetStatement => Statement::Let(let_block(node, statement)),
        SyntaxKind::Assignment => Statement::Assignment(assignment(node)?),
        SyntaxKind::ForStatement => Statement::For(ForStatement {
            index: name_in(node),
            range: loop_range(node),
            statements: items(node).filter_map(statement).collect(),
            span: node.span(),
        }),
        SyntaxKind::ExpressionStatement => Statement::Expression(operand(node, 0)),
        _ => return None,
    })
}

fn assignment(node: SyntaxNode<'_>) -> Option<Assignment> {
    if node.kind() != SyntaxKind::Assignment {
        return None;
    }
    let (target, value) = sides(node);
    Some(Assignment { target: target_of(target), value, span: node.span() })
}

/// The two sides of an equation or assignment. The operator is part of this
/// node or, if it is `==`, of the expression in it.
fn sides(node: SyntaxNode<'_>) -> (Expr, Expr) {
    if !has_token(node, SyntaxKind::Assign)
        && let Some(comparison) = node.child(SyntaxKind::Binary)
    {
        return (operand(comparison, 0), operand(comparison, 1));
    }
    (operand(node, 0), operand(node, 1))
}

fn target_of(expr: Expr) -> Target {
    match expr.kind {
        ExprKind::Name(text) => Target::Name(Name { text, span: expr.span }),
        ExprKind::Call(callee, arguments) if matches!(callee.kind, ExprKind::Name(_)) => {
            let ExprKind::Name(text) = callee.kind else {
                return Target::Other(Expr { kind: ExprKind::Missing, span: expr.span });
            };
            Target::Element(Name { text, span: callee.span }, arguments)
        }
        ExprKind::Matrix(rows) if rows.len() == 1 && rows[0].iter().all(is_output) => {
            let names = rows.into_iter().flatten().map(|element| match element.kind {
                ExprKind::Name(text) => Some(Name { text, span: element.span }),
                _ => None,
            });
            Target::List(names.collect())
        }
        kind => Target::Other(Expr { kind, span: expr.span }),
    }
}

fn is_output(expr: &Expr) -> bool {
    matches!(expr.kind, ExprKind::Name(_) | ExprKind::Placeholder)
}

fn let_block<T>(node: SyntaxNode<'_>, item: impl Fn(SyntaxNode<'_>) -> Option<T>) -> Let<T> {
    let mut bodies = node.child_nodes().filter(|child| child.kind() == SyntaxKind::Body);
    let definitions = bodies.next().into_iter().flat_map(SyntaxNode::child_nodes);
    let definitions = definitions.filter_map(statement).collect();
    let content = bodies.next().into_iter().flat_map(SyntaxNode::child_nodes);
    Let { definitions, items: content.filter_map(item).collect(), span: node.span() }
}

/// The values of a loop: what follows the index in its header.
fn loop_range(node: SyntaxNode<'_>) -> Expr {
    let range = node.child_nodes().nth(1).filter(|child| child.kind() != SyntaxKind::Body);
    range.map_or_else(|| absent(node), expression)
}

// Expressions.

fn absent(node: SyntaxNode<'_>) -> Expr {
    Expr { kind: ExprKind::Missing, span: absent_name(node).span }
}

/// The expression at an index among the nodes below a node.
fn operand(node: SyntaxNode<'_>, index: usize) -> Expr {
    let child = node.child_nodes().nth(index).filter(|child| child.kind() != SyntaxKind::Body);
    child.map_or_else(|| absent(node), expression)
}

fn boxed(node: SyntaxNode<'_>, index: usize) -> Box<Expr> {
    Box::new(operand(node, index))
}

fn expression(node: SyntaxNode<'_>) -> Expr {
    let kind = match node.kind() {
        SyntaxKind::Literal => literal(node),
        SyntaxKind::Name => ExprKind::Name(first_text(node).to_owned()),
        SyntaxKind::Paren => ExprKind::Paren(boxed(node, 0)),
        SyntaxKind::Matrix => {
            let rows = rows(node).map(|row| row.child_nodes().map(expression).collect());
            ExprKind::Matrix(rows.collect())
        }
        SyntaxKind::Braces => braces(node),
        SyntaxKind::Field => match node.child_nodes().nth(1) {
            Some(field) => ExprKind::Field(boxed(node, 0), name(field)),
            None => ExprKind::Missing,
        },
        SyntaxKind::Call => ExprKind::Call(boxed(node, 0), arguments_in(node)),
        SyntaxKind::Unary => {
            let operator = match first_text(node) {
                "-" => UnaryOperator::Minus,
                "+" => UnaryOperator::Plus,
                _ => UnaryOperator::Not,
            };
            ExprKind::Unary(operator, boxed(node, 0))
        }
        SyntaxKind::Binary => {
            let mut tokens = node.child_tokens();
            match tokens.find_map(|token| BinaryOperator::from_token(token.kind())) {
                Some(operator) => ExprKind::Binary(operator, boxed(node, 0), boxed(node, 1)),
                None => ExprKind::Missing,
            }
        }
        SyntaxKind::TransposeExpression => ExprKind::Transpose(boxed(node, 0)),
        SyntaxKind::Range => {
            let count = node.child_nodes().count();
            ExprKind::Range {
                start: boxed(node, 0),
                step: (count > 2).then(|| boxed(node, 1)),
                stop: boxed(node, count.saturating_sub(1)),
            }
        }
        SyntaxKind::IfExpression => {
            ExprKind::If(Box::new(conditional(node, |n| Some(expression(n)))))
        }
        SyntaxKind::LetExpression => {
            ExprKind::Let(Box::new(let_block(node, |n| Some(expression(n)))))
        }
        SyntaxKind::All => ExprKind::All,
        SyntaxKind::Last => ExprKind::Last,
        SyntaxKind::Reference => ExprKind::Reference,
        SyntaxKind::Placeholder => ExprKind::Placeholder,
        _ => ExprKind::Missing,
    };
    Expr { kind, span: node.span() }
}

fn rows(node: SyntaxNode<'_>) -> impl Iterator<Item = SyntaxNode<'_>> {
    node.child_nodes().filter(|child| child.kind() == SyntaxKind::Row)
}

fn literal(node: SyntaxNode<'_>) -> ExprKind {
    let text = first_text(node);
    let is_number = !text.starts_with(['\'', '"']);
    if is_number {
        // MATLAB also accepts `d` before an exponent.
        let number = text.replace(['d', 'D'], "e").parse().ok();
        return number.map_or(ExprKind::Missing, ExprKind::Number);
    }
    let quote = &text[..1];
    let inner = text[1..].strip_suffix(quote).unwrap_or(&text[1..]);
    ExprKind::Text(inner.replace(&quote.repeat(2), quote))
}

fn braces(node: SyntaxNode<'_>) -> ExprKind {
    let mut rows: Vec<Vec<Argument>> =
        rows(node).map(|row| row.child_nodes().map(argument).collect()).collect();
    let count: usize = rows.iter().map(Vec::len).sum();
    let named = rows.iter().flatten().filter(|argument| argument.name.is_some()).count();
    if count > 0 && named == count {
        return ExprKind::Fields(rows.into_iter().flatten().collect());
    }
    if count == 2 && named == 0 {
        let mut elements = rows.drain(..).flatten().map(|argument| Box::new(argument.value));
        if let (Some(value), Some(unit)) = (elements.next(), elements.next()) {
            return ExprKind::Quantity(value, unit);
        }
    }
    ExprKind::Cell(rows)
}

fn arguments_in(node: SyntaxNode<'_>) -> Vec<Argument> {
    let list = node.child(SyntaxKind::Arguments);
    list.into_iter().flat_map(SyntaxNode::child_nodes).map(argument).collect()
}

fn argument(node: SyntaxNode<'_>) -> Argument {
    if node.kind() != SyntaxKind::Named {
        let value = expression(node);
        return Argument { name: None, span: value.span, value };
    }
    let name = operand(node, 0);
    let name = name.as_path().unwrap_or_else(|| Path { names: Vec::new(), span: name.span });
    Argument { name: Some(name), value: operand(node, 1), span: node.span() }
}
