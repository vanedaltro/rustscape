//! Differences between two versions of a component.
//!
//! What must differ follows by hand from the texts.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use rustscape_diagram::{ChangeKind, Comparison, Sheet};
use rustscape_lang::model::Project;
use rustscape_multibody::Vocabulary;

const FILTER: &str = "component filter
    % A low-pass filter
    parameters
        gain = 2; % Amplification
    end
    outputs
        y = {0, 'V'}; % Output:right
    end
    components
        source = foundation.electrical.sources.dc_voltage(v0 = {5, 'V'}); % at(0, 0)
        R1 = foundation.electrical.elements.resistor(R = {1, 'kOhm'}); % at(1, 0)
        C1 = foundation.electrical.elements.capacitor(c = {1, 'uF'}); % at(2, 0)
        ground = foundation.electrical.elements.reference;
    end
    connections
        connect(source.p, R1.p);
        connect(R1.n, C1.p);
        connect(source.n, C1.n, ground.V);
    end
    equations
        y == gain*C1.v;
    end
end
";

fn sheet(files: &[(&str, &str)], name: &str) -> Sheet {
    let project = Project::new().mechanics(Arc::new(Vocabulary));
    let project = files.iter().fold(project, |all, (path, text)| all.source(*path, *text));
    Sheet::new(&Arc::new(project), name).unwrap_or_else(|errors| panic!("{errors:#?}"))
}

fn compare(old: &str, new: &str) -> Comparison {
    let sheet = |text| sheet(&[("filter.scape", text)], "filter");
    Comparison::new(Some(&sheet(old)), Some(&sheet(new))).unwrap()
}

/// Every part that differs with its changes.
fn parts(found: &Comparison) -> Vec<(&str, &[ChangeKind])> {
    found.parts.iter().map(|part| (part.name.as_str(), &part.changes[..])).collect()
}

/// The names of the blocks in the picture that are marked.
fn marked(svg: &str) -> Vec<(&str, &str)> {
    let blocks = svg.split("data-name=\"").skip(1);
    let blocks = blocks.map(|rest| {
        let (name, rest) = rest.split_once('"').unwrap();
        let change = rest.strip_prefix(" data-change=\"").unwrap();
        (name, change.split_once('"').unwrap().0)
    });
    blocks.filter(|(_, change)| !change.is_empty()).collect()
}

fn count(text: &str, wanted: &str) -> usize {
    text.matches(wanted).count()
}

#[test]
fn another_resistor_is_the_only_thing_that_is_marked() {
    let found = compare(FILTER, &FILTER.replace("{1, 'kOhm'}", "{2.2, 'kOhm'}"));
    assert_eq!(parts(&found), [("R1", &[ChangeKind::Changed][..])]);
    let resistor = &found.parts[0];
    let [value] = &resistor.values[..] else { panic!("{resistor:?}") };
    assert_eq!(value.name, "R");
    assert_eq!(value.old.as_deref(), Some("{1, 'kOhm'}"));
    assert_eq!(value.new.as_deref(), Some("{2.2, 'kOhm'}"));
    assert_eq!((resistor.old_line, resistor.new_line), (Some(11), Some(11)));
    assert_eq!((found.count(), found.is_same()), (1, false));
    let svg = found.svg();
    assert_eq!(marked(&svg), [("R1", "changed")]);
    assert!(svg.contains("R: {1, 'kOhm'} \u{2192} {2.2, 'kOhm'}"));
    assert_eq!((count(&svg, "class=\"net same\""), count(&svg, "class=\"net")), (4, 4));
    assert_eq!(
        found.to_text(),
        "filter: 1 difference\n\nparts\n  changed R1 (resistor) [line 11]\n    \
         R: {1, 'kOhm'} -> {2.2, 'kOhm'}\n"
    );
}

#[test]
fn spaces_comments_and_order_make_no_difference() {
    let other = "component filter % other words
parameters, gain=2.0; end % 2
components
  ground = foundation.electrical.elements.reference
  C1 = foundation.electrical.elements.capacitor(c={1e0 'uF'}) % Stores charge at(2, 0)
  R1 = foundation.electrical.elements.resistor(R = ... the resistance
     {1,'kOhm'}); % at(1,0)
  source = foundation.electrical.sources.dc_voltage(v0 = {5, 'V'}); % at(0, 0)
end
connections
  connect(C1.p, R1.n)
  connect(source.n, C1.n)
  connect(ground.V, source.n)
  connect(R1.p, source.p)
end
outputs
  y = {0,'V'};
end
equations
  %{
  y == 3*C1.v;
  %}
  y == gain * C1.v
end
end";
    let found = compare(FILTER, other);
    assert!(found.is_same(), "{}", found.to_text());
    assert_eq!(found.count(), 0);
    assert_eq!(found.to_text(), "filter: both versions are the same model\n");
    let svg = found.svg();
    assert_eq!(marked(&svg), []);
    assert!(svg.contains("Both versions are the same model."));
}

#[test]
fn spaces_that_change_a_matrix_are_a_difference() {
    let with = |value: &str| FILTER.replace("gain = 2;", &format!("gain = sum([{value}]);"));
    let found = compare(&with("1 -2"), &with("1 - 2"));
    assert_eq!(found.count(), 1, "{}", found.to_text());
    assert_eq!(found.others[0].name.as_deref(), Some("gain"));
    assert!(compare(&with("1 -2"), &with("1,  -2")).is_same());
}

#[test]
fn a_moved_part_is_the_same_model_at_another_place() {
    let new = FILTER.replace("at(2, 0)", "at(2, 1) turn(90)");
    let found = compare(FILTER, &new);
    assert_eq!(parts(&found), [("C1", &[ChangeKind::Moved][..])]);
    let (old, new) = (found.parts[0].old_position.unwrap(), found.parts[0].new_position.unwrap());
    assert_eq!((old.place, old.turn), (Some((2, 0)), 0));
    assert_eq!((new.place, new.turn), (Some((2, 1)), 90));
    assert!(found.is_same());
    assert!(found.to_text().contains("place: (2, 0) -> (2, 1) turned by 90"));
    assert_eq!(marked(&found.svg()), [("C1", "moved")]);
}

#[test]
fn a_part_between_two_others_changes_the_connections() {
    let new = FILTER
        .replace(
            "        ground =",
            "        R2 = foundation.electrical.elements.resistor;\n        ground =",
        )
        .replace("connect(R1.n, C1.p);", "connect(R1.n, R2.p);\n        connect(R2.n, C1.p);");
    let found = compare(FILTER, &new);
    assert_eq!(parts(&found), [("R2", &[ChangeKind::New][..])]);
    // The wire R1.n - C1.p has become R1.n - R2.p and R2.n - C1.p. It goes on in
    // the first of them.
    let [first, second] = &found.connections[..] else { panic!("{}", found.to_text()) };
    assert_eq!((first.change, &first.ends[..]), (ChangeKind::Changed, &["R1.n".to_owned()][..]));
    assert_eq!(
        (&first.added[..], &first.removed[..]),
        (&["R2.p".into()][..], &["C1.p".into()][..])
    );
    assert_eq!((&first.old_lines[..], &first.new_lines[..]), (&[17][..], &[18][..]));
    assert_eq!((second.change, &second.new_lines[..]), (ChangeKind::New, &[19][..]));
    let svg = found.svg();
    assert_eq!(marked(&svg), [("R2", "new")]);
    assert_eq!((count(&svg, "class=\"net new\""), count(&svg, "class=\"net removed\"")), (2, 1));

    // The other way round, what was new is removed.
    let back = compare(&new, FILTER);
    assert_eq!(parts(&back), [("R2", &[ChangeKind::Removed][..])]);
    let svg = back.svg();
    assert_eq!(marked(&svg), [("R2", "removed")]);
    assert_eq!((count(&svg, "class=\"net new\""), count(&svg, "class=\"net removed\"")), (1, 2));
    assert!(svg.contains("class=\"name gone\""));
}

#[test]
fn a_renamed_part_is_one_part() {
    let new = FILTER.replace("C1", "storage");
    let found = compare(FILTER, &new);
    assert_eq!(parts(&found), [("storage", &[ChangeKind::Renamed][..])]);
    assert_eq!(found.parts[0].old_name.as_deref(), Some("C1"));
    // The equation and the connections only follow the name.
    assert_eq!(found.count(), 1, "{}", found.to_text());
    assert!(!found.is_same());
    assert_eq!(marked(&found.svg()), [("storage", "renamed")]);

    // Two neighbours at once.
    let found = compare(FILTER, &new.replace("R1", "damping"));
    let renamed = &[ChangeKind::Renamed][..];
    assert_eq!(parts(&found), [("damping", renamed), ("storage", renamed)]);
    assert_eq!(found.count(), 2, "{}", found.to_text());

    // With another value, nobody can know that it is the same part.
    let found = compare(FILTER, &new.replace("'uF'", "'nF'"));
    let (is_new, removed) = (&[ChangeKind::New][..], &[ChangeKind::Removed][..]);
    assert_eq!(parts(&found), [("storage", is_new), ("C1", removed)]);
}

#[test]
fn two_equal_parts_are_not_taken_for_each_other() {
    let twins = |a: &str, b: &str| {
        let part = "foundation.electrical.elements.resistor";
        let parts = format!("        {a} = {part};\n        {b} = {part};\n        ground =");
        let wires = format!("connect(R1.n, {a}.p, {b}.p);\n        connect({a}.n, {b}.n, C1.p);");
        FILTER.replace("        ground =", &parts).replace("connect(R1.n, C1.p);", &wires)
    };
    let found = compare(&twins("a", "b"), &twins("c", "d"));
    assert!(found.parts.iter().all(|part| part.old_name.is_none()), "{}", found.to_text());
    assert_eq!(found.parts.len(), 4);
}

#[test]
fn a_reference_can_come_and_go() {
    let new = FILTER.replace("ground.V", "*");
    let found = compare(FILTER, &new);
    let [wire] = &found.connections[..] else { panic!("{}", found.to_text()) };
    assert_eq!((&wire.added[..], &wire.removed[..]), (&["*".into()][..], &["ground.V".into()][..]));
    assert!(found.svg().contains("<title>reference</title>"));
    assert!(compare(&new, FILTER).svg().contains("<title>reference</title>"));
}

#[test]
fn everything_else_is_told_in_words() {
    let new = FILTER
        .replace("gain = 2;", "gain = 3;\n        offset = {1, 'V'};")
        .replace("gain*C1.v;", "gain*C1.v + offset;");
    let found = compare(FILTER, &new);
    assert_eq!(parts(&found), []);
    let told: Vec<_> = found
        .others
        .iter()
        .map(|own| {
            let text = |own: &Option<rustscape_diagram::Written>| {
                own.as_ref().map(|own| (own.text.clone(), own.line))
            };
            (own.section.as_str(), own.name.as_deref(), text(&own.old), text(&own.new))
        })
        .collect();
    let written = |text: &str, line| Some((text.to_owned(), line));
    assert_eq!(
        told,
        [
            ("parameters", Some("gain"), written("gain = 2", 4), written("gain = 3", 4)),
            ("parameters", Some("offset"), None, written("offset = {1, 'V'}", 5)),
            (
                "equations",
                None,
                written("y == gain*C1.v", 21),
                written("y == gain*C1.v + offset", 22)
            ),
        ]
    );
    assert!(found.svg().contains("equations: y == gain*C1.v \u{2192} y == gain*C1.v + offset"));
}

#[test]
fn a_condition_belongs_to_what_it_decides() {
    let with = |condition: &str| {
        FILTER.replace(
            "    equations",
            &format!(
                "    if {condition}\n        equations\n            assert(gain > 0);\n        \
                 end\n    end\n    equations"
            ),
        )
    };
    let found = compare(&with("gain > 1"), &with("gain > 1.5"));
    let [own] = &found.others[..] else { panic!("{}", found.to_text()) };
    let text = |own: &Option<rustscape_diagram::Written>| own.as_ref().unwrap().text.clone();
    assert_eq!(text(&own.old), "if gain > 1: assert(gain > 0)");
    assert_eq!(text(&own.new), "if gain > 1.5: assert(gain > 0)");
}

/// The picture has one of the declarations and no conditions, so the words say
/// what is missing there.
#[test]
fn what_the_picture_cannot_show_of_a_part_is_told() {
    let with = |condition: &str, attribute: &str, then: &str, other: &str| {
        let load = |ohm: &str| {
            format!(
                "components{attribute}\n load = foundation.electrical.elements.resistor(R = \
                 {{{ohm}, 'Ohm'}});\n end\n connections\n connect(source.p, load.p);\n \
                 connect(source.n, load.n);\n end\n"
            )
        };
        let text =
            format!("if {condition}\n {} else\n {} end\n equations", load(then), load(other));
        FILTER.replace("    equations", &text)
    };
    let old = with("gain > 1", "", "2", "3");
    let told = |new: &str| {
        let found = compare(&old, new);
        assert_eq!(parts(&found), [("load", &[ChangeKind::Changed][..])], "{}", found.to_text());
        found.to_text()
    };
    // The value of the other branch.
    let text = told(&with("gain > 1", "", "4", "5"));
    assert!(text.contains("removed if not (gain > 1): load = "), "{text}");
    assert!(text.contains("resistor(R = {5, 'Ohm'})"), "{text}");
    // A condition and a value at the same time.
    let text = told(&with("gain > 1.5", "", "4", "3"));
    assert!(text.contains("new if gain > 1.5: load = "), "{text}");
    let text = told(&with("gain > 1", "(ExternalAccess=none)", "4", "3"));
    assert!(text.contains("(ExternalAccess=none): load = "), "{text}");
    // What the picture says is not told again.
    assert!(!told(&with("gain > 1", "", "4", "3")).contains("other"));
}

#[test]
fn a_part_whose_definition_changed_is_marked() {
    let files = |ohm: &str| {
        let lossy = format!(
            "component lossy\n nodes\n  p = foundation.electrical.electrical;\n  \
             n = foundation.electrical.electrical;\n end\n components\n  \
             inner = parts.core(r = {ohm});\n end\n connections\n  connect(p, inner.p);\n  \
             connect(n, inner.n);\n end\nend"
        );
        let core = "component core\n nodes\n  p = foundation.electrical.electrical;\n  \
                    n = foundation.electrical.electrical;\n end\n parameters\n  \
                    r = {1, 'Ohm'};\n end\n components\n  \
                    R = foundation.electrical.elements.resistor(R = r);\n end\n connections\n  \
                    connect(p, R.p);\n  connect(n, R.n);\n end\nend";
        let bench = "component bench\n components\n  a = parts.lossy;\n  b = parts.core;\n end\n \
                     connections\n  connect(a.p, b.p);\n  connect(a.n, b.n, *);\n end\nend";
        let files = [
            ("parts/lossy.scape", lossy.as_str()),
            ("parts/core.scape", core),
            ("bench.scape", bench),
        ];
        sheet(&files, "bench")
    };
    let found = Comparison::new(Some(&files("{1, 'Ohm'}")), Some(&files("{2, 'Ohm'}"))).unwrap();
    assert_eq!(parts(&found), [("a", &[ChangeKind::Changed][..])]);
    assert!(found.parts[0].definition);
    assert_eq!(found.definitions, ["parts.lossy"]);
    assert!(!found.is_same());
    assert!(found.svg().contains("its definition has changed"));
}

#[test]
fn one_version_can_be_missing() {
    let own = sheet(&[("filter.scape", FILTER)], "filter");
    let found = Comparison::new(None, Some(&own)).unwrap();
    assert!(!found.is_same());
    assert!(found.parts.iter().all(|part| part.changes == [ChangeKind::New]));
    assert_eq!((found.parts.len(), found.connections.len()), (5, 4));
    assert!(found.to_text().starts_with("filter: only the new version has this component\n"));
    assert!(found.svg().contains("data-change=\"new\""));
    let found = Comparison::new(Some(&own), None).unwrap();
    assert!(found.parts.iter().all(|part| part.changes == [ChangeKind::Removed]));
}

#[test]
fn bodies_of_a_mechanism_are_compared_by_their_values() {
    let arm = |length: &str| {
        format!(
            "mechanism filter\n bodies\n  upper = cylinder(height = {length}, radius = {{1, 'cm'}}, mass = {{1, 'kg'}});\n \
             end\n joints\n  shoulder = revolute(ground, upper, axis = [0, 0, 1]);\n end\nend"
        )
    };
    let found = compare(&arm("{0.5, 'm'}"), &arm("{0.6, 'm'}"));
    assert_eq!(parts(&found), [("upper", &[ChangeKind::Changed][..])]);
    assert_eq!(found.parts[0].values[0].name, "height");
    assert_eq!(found.count(), 1, "{}", found.to_text());
}

#[test]
fn a_text_cannot_become_marks_in_the_picture() {
    let new = FILTER.replace("assert", "").replace(
        "y == gain*C1.v;",
        "y == gain*C1.v;\n        assert(gain > 0, '</text><script>x</script>');",
    );
    let svg = compare(FILTER, &new).adaptive_svg();
    assert!(!svg.contains("<script>"));
    assert!(svg.contains("&lt;script&gt;"));
}
