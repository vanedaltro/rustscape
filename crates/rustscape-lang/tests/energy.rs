//! What components say about their energy.
#![allow(clippy::unwrap_used)]

mod support;

use rustscape_ir::{EnergyKind, FlowEnergy};
use support::models::{error_of, errors_of, model_of};

const COIL: &str = "component coil < foundation.electrical.branch
  parameters
    l = {2, 'H'}; r = {3, 'Ohm'};
  end
  variables
    j = {value = {0, 'A'}, priority = priority.high};
  end
  intermediates (Access = private, Energy = stored)
    field = l*j^2/2;
  end
  intermediates (Access = private, Energy = lost)
    warmth = r*j^2;
  end
  equations
    i == j; v == l*der(i) + r*i;
  end
end";

fn kinds(files: &[(&str, &str)], name: &str) -> Vec<(String, EnergyKind)> {
    let model = model_of(files, name, &[]);
    model.energies.iter().map(|term| (term.owner.clone(), term.kind)).collect()
}

#[test]
fn statements_reach_the_model_with_their_owner() {
    use EnergyKind::{Lost, Stored};
    let hot = "component hot < coil
      intermediates (Energy = lost)
        more = {1, 'mW'};
      end
    end";
    let circuit = "component circuit
      components
        c = hot; g = foundation.electrical.elements.reference;
      end
      connections
        connect(c.p, c.n, g.V);
      end
    end";
    let files = [("coil.scape", COIL), ("hot.scape", hot), ("circuit.scape", circuit)];
    let mut found = kinds(&files, "circuit");
    found.retain(|(owner, _)| owner == "c");
    found.sort_by_key(|(_, kind)| *kind == Lost);
    // Those of the component that is extended count too.
    let c = |kind| ("c".to_owned(), kind);
    assert_eq!(found, [c(Stored), c(Lost), c(Lost)]);
}

#[track_caller]
fn refused(code: &str, from: &str, to: &str, part: &str) {
    let text = COIL.replace(from, to);
    assert_ne!(text, COIL);
    let message = error_of(code, &[("coil.scape", &text)], "coil", &[]);
    assert!(message.contains(part), "{message}");
}

#[test]
fn mistakes_are_explained() {
    refused("incomplete-energy", ", Energy = lost", "", "not what it loses");
    refused("incomplete-energy", ", Energy = stored", "", "not what it stores");
    refused("invalid-attribute", "= stored", "= kept", "`stored`");
    refused("unit-mismatch", "l*j^2/2", "l*j", "J");
    refused("unit-mismatch", "r*j^2", "r*j", "W");
    refused("misplaced", "l*j^2/2", "l*j^2/2 + 0*{1, 's'}*l*j*der(j)", "`der`");
    // An operator would become a part of the simulated model.
    refused("misplaced", "l*j^2/2", "l*j^2/2 + integ({1, 'W'}*(v/v))", "`integ`");
    refused(
        "misplaced",
        "r*j^2",
        "r*delay(j, {1, 'ms'}, History = {0, 'A'}, MaximumDelay = {1, 's'})^2",
        "`delay`",
    );
    refused("type-mismatch", "r*j^2", "r*[j, j].^2", "sum");
}

#[test]
fn it_is_a_native_addition() {
    let messages = errors_of(&[("coil.ssc", COIL)], "coil", &[]);
    assert_eq!(messages.len(), 2);
    assert!(
        messages.iter().all(|m| m.contains("scape-only") && m.contains("energy")),
        "{messages:?}"
    );
}

#[test]
fn only_intermediates_of_components_say_it() {
    let text = COIL.replace("  variables\n", "  variables (Energy = stored)\n");
    let message = error_of("unknown-attribute", &[("coil.scape", &text)], "coil", &[]);
    assert!(message.contains("Energy"), "{message}");
}

const CIRCUIT: &str = "component circuit
  components
    c = coil; g = foundation.electrical.elements.reference;
  end
  connections
    connect(c.p, c.n, g.V);
  end
end";

/// Another intermediate can hide the operator.
#[test]
fn an_operator_is_found_behind_names() {
    let hidden = COIL.replace(
        "  intermediates (Access = private, Energy = stored)",
        "  intermediates\n    total = integ(r*j^2);\n    twice = 2*total;\n  end
  intermediates (Access = private, Energy = stored)",
    );
    let used = hidden.replace("l*j^2/2", "l*j^2/2 + twice");
    let message = error_of("misplaced", &[("coil.scape", &used)], "coil", &[]);
    assert!(message.contains("`integ`") && message.contains("in the equations"), "{message}");
    // Beside the statements it is allowed, and so is a variable that has its result.
    assert_eq!(kinds(&[("coil.scape", &hidden), ("circuit.scape", CIRCUIT)], "circuit").len(), 2);
    let named = COIL
        .replace("    j = {", "    e = {0, 'J'};\n    j = {")
        .replace("l*j^2/2", "l*j^2/2 + e - e")
        .replace("i == j;", "i == j; e == integ(r*j^2);");
    assert_eq!(kinds(&[("coil.scape", &named), ("circuit.scape", CIRCUIT)], "circuit").len(), 2);
}

/// A statement adds no unknowns and no equations. A table that ends a run beyond
/// its data does so in a statement as well, or the energy would be wrong
/// without a word.
#[test]
fn a_statement_adds_only_the_check_of_its_table() {
    let table = COIL.replace(
        "l*j^2/2",
        "l*j^2/2*tablelookup([0, 1], [1, 1], j/{1, 'A'}, extrapolation = error)",
    );
    let count = |coil: &str| {
        let model = model_of(&[("coil.scape", coil), ("circuit.scape", CIRCUIT)], "circuit", &[]);
        (model.variables.len(), model.equations.len(), model.assertions.len(), model.queries.len())
    };
    let (variables, equations, assertions, queries) = count(COIL);
    assert_eq!(count(&table), (variables, equations, assertions, queries + 1));
}

const FIELD: &str = "domain field
  variables
    mmf = {0, 'A'};
  end
  variables (Balancing = true, Energy = rate)
    phi = {0, 'Wb'};
  end
end";

const LOOP: &str = "component circuit
  nodes
    n = field;
  end
  variables
    phi = {0, 'Wb'};
  end
  branches
    phi : n.phi -> *;
  end
  equations
    n.mmf == phi*{1, 'A/Wb'};
  end
end";

#[test]
fn a_domain_says_what_carries_energy() {
    for (word, wanted) in
        [("rate", Some(FlowEnergy::Rate)), ("none", Some(FlowEnergy::Nothing)), ("", None)]
    {
        let own = if word.is_empty() { String::new() } else { format!(", Energy = {word}") };
        let field = FIELD.replace(", Energy = rate", &own);
        let model = model_of(&[("field.scape", &field), ("circuit.scape", LOOP)], "circuit", &[]);
        let found: Vec<FlowEnergy> = model.stated_flows.iter().map(|own| own.energy).collect();
        assert_eq!(found, wanted.into_iter().collect::<Vec<_>>(), "{word}");
    }
}

#[test]
fn what_a_domain_says_must_make_sense() {
    let refused = |code: &str, from: &str, to: &str, part: &str| {
        let field = FIELD.replace(from, to);
        assert_ne!(field, FIELD);
        let files = [("field.scape", field.as_str()), ("circuit.scape", LOOP)];
        let message = error_of(code, &files, "circuit", &[]);
        assert!(message.contains(part), "{message}");
    };
    refused("invalid-attribute", "= rate", "= stored", "`rate`");
    refused("unit-mismatch", "= rate", "= power", "phi");
    refused("unit-mismatch", "= rate", "= product", "phi");
    refused("misplaced", "Balancing = true, ", "", "Balancing");
}
