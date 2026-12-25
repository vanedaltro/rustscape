//! What components say about their energy.
#![allow(clippy::unwrap_used)]

mod support;

use rustscape_ir::EnergyKind;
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
