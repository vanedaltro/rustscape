//! Parameters of a domain whose default decided how the domain was built. A
//! network that gives them another value must be refused, or the default would
//! silently stay in force.

mod support;

use rustscape_compile::{Options, compile};
use rustscape_ir::{Diagnostic, Model};
use support::models::{brief, project, text, values};

/// A model in which `a.found` reads what `domain` computes from its parameter
/// `k`, and `s` gives its network another value of it.
fn network(domain: &str, found: &str, given: &str) -> Result<Model, Vec<Diagnostic>> {
    let source = format!(
        "component source
          parameters
            own = 1;
          end
          nodes
            n = fluid({given});
          end
        end"
    );
    let probe = format!(
        "component probe
          nodes
            a = fluid;
          end
          variables
            found = 0; q = 0;
          end
          branches
            q : a.q -> *;
          end
          equations
            a.p == 2;
            found == {found};
          end
        end"
    );
    let pair = "component pair
      components
        a = probe; s = source;
      end
      connections
        connect(a.a, s.n);
      end
    end";
    let domain = format!(
        "domain fluid
          variables (Balancing = true)
            q = 0;
          end
          {domain}
        end"
    );
    let files = [
        ("fluid.scape", &*domain),
        ("source.scape", &source),
        ("probe.scape", &probe),
        ("pair.scape", pair),
    ];
    project(&files).model("pair", &[])
}

fn domain(parameter: &str, more: &str) -> String {
    format!("parameters\n{parameter};\nend\nvariables\np = 0;\nend\n{more}")
}

fn found(model: Result<Model, Vec<Diagnostic>>) -> f64 {
    let model = model.unwrap_or_else(|errors| panic!("{}", text(&errors)));
    values(&model, 0.0, &["a.found"])[0]
}

/// Refused with this code, and with messages that name the parameter, the
/// domain, the place that sets it and the place that used it.
fn refused(model: Result<Model, Vec<Diagnostic>>, code: &str) {
    let errors = model.err().unwrap_or_else(|| panic!("expected `{code}`"));
    let message = text(&errors);
    assert!(brief(&errors[0]).starts_with(code), "{message}");
    for part in ["`k`", "`fluid`", "source.scape:6:", "fluid.scape:"] {
        assert!(message.contains(part), "{part} is missing in {message}");
    }
}

/// What a domain computes with ranges, indices or sizes exists only for one
/// value.
#[test]
fn a_default_that_built_the_domain_cannot_be_replaced() {
    let cases = [
        ("intermediates\nm = sum(1:k);\nend", 1.0),
        ("intermediates\nv = [10, 20, 30]; m = v(k);\nend", 10.0),
        ("intermediates\nm = numel(zeros(1, k));\nend", 1.0),
        ("intermediates\nbig = k*ones(100, 100); m = big(5, 5);\nend", 1.0),
    ];
    for (more, usual) in cases {
        let domain = domain("k = 1", more);
        assert_eq!(found(network(&domain, "a.m", "")), usual, "{more}");
        refused(network(&domain, "a.m", "k = 3"), "fixed-parameter");
        // Even if this probe does not look at it, others can.
        refused(network(&domain, "a.p", "k = 3"), "fixed-parameter");
        // The default itself does no harm, also in another form.
        for given in ["k = 1", "k = 2/2", "k = own"] {
            assert_eq!(found(network(&domain, "a.m", given)), usual, "{more} {given}");
        }
    }
    let index = "equations\nlet\nv = [1, 1, 50];\nin\nassert(v(k) < 30);\nend\nend";
    refused(network(&domain("k = 1", index), "a.p", "k = 3"), "fixed-parameter");
}

#[test]
fn a_typical_size_cannot_follow_a_network() {
    let domain = "parameters\nk = 1;\nend\nvariables\np = {value = 0, nominal = k};\nend";
    assert_eq!(found(network(domain, "a.p", "")), 2.0);
    refused(network(domain, "a.p", "k = 3"), "fixed-parameter");
}

#[test]
fn text_and_truth_values_of_a_domain_are_fixed() {
    let text = domain("k = 'one'", "");
    let read = "(if strcmp(a.k, 'one'), 1 else 2 end)";
    assert_eq!(found(network(&text, read, "k = 'one'")), 1.0);
    refused(network(&text, read, "k = 'two'"), "fixed-parameter");
    let truth = domain("k = true", "");
    let read = "(if a.k, 1 else 2 end)";
    assert_eq!(found(network(&truth, read, "k = true")), 1.0);
    refused(network(&truth, read, "k = false"), "fixed-parameter");
}

/// Everything that can follow the value still does.
#[test]
fn other_uses_follow_the_network() {
    let more = "intermediates\ntwice = 2*k; chosen = if k > 2, 10 else 20 end;\nend";
    let domain = domain("k = 1", more);
    for (read, usual, other) in [("a.k", 1.0, 3.0), ("a.twice", 2.0, 6.0), ("a.chosen", 20.0, 10.0)]
    {
        assert_eq!(found(network(&domain, read, "")), usual, "{read}");
        assert_eq!(found(network(&domain, read, "k = 3")), other, "{read}");
    }
}

/// The size of an array is used like a value where no element is.
#[test]
fn a_size_that_was_used_cannot_be_replaced() {
    let inside = domain("k = [1, 2, 3]", "intermediates\nm = numel(k);\nend");
    assert_eq!(found(network(&inside, "a.m", "k = [4, 5, 6]")), 3.0);
    refused(network(&inside, "a.m", "k = [1, 2, 3, 4]"), "size-mismatch");
    let plain = domain("k = [1, 2, 3]", "");
    for read in ["numel(a.k)", "size(a.k, 2)", "length(2*a.k)", "sum(1:numel([1, a.k])) - 7"] {
        assert_eq!(found(network(&plain, read, "k = [4, 5, 6]")), 3.0, "{read}");
        let errors = network(&plain, read, "k = [1, 2, 3, 4]").err().unwrap_or_default();
        let message = text(&errors);
        assert!(message.contains("`a.a.k` has size 1x4"), "{read}: {message}");
        assert!(message.contains("source.scape:6:"), "{read}: {message}");
    }
}

/// A finished model must not offer to adjust such a parameter either.
#[test]
fn such_a_parameter_is_not_adjustable() {
    let adjustable = |more: &str| {
        let model = network(&domain("k = 1", more), "a.p", "");
        let model = model.unwrap_or_else(|errors| panic!("{}", text(&errors)));
        let options = Options { adjustable: vec!["a.a.k".to_owned()], ..Options::default() };
        compile(&model, &options).map(drop)
    };
    assert!(adjustable("intermediates\nm = 2*k;\nend").is_ok());
    let errors = adjustable("intermediates\nm = sum(1:k);\nend").err().unwrap_or_default();
    assert!(text(&errors).contains("a.a.k"), "{}", text(&errors));
}

/// A bundle has no network of its own whose value could count.
#[test]
fn a_bundle_cannot_set_parameters_of_its_parts() {
    let fluid = "domain fluid
          parameters
            k = 1; list = [1, 2, 3];
          end
          variables
            p = 0;
          end
          variables (Balancing = true)
            q = 0;
          end
        end";
    let probe = "component probe
          nodes
            a = pack;
          end
          variables
            found = 0; q = 0;
          end
          branches
            q : a.x.q -> *;
          end
          equations
            a.x.p == 2;
            found == a.x.k + a.x.list(2);
          end
        end";
    let pair = "component pair
          components
            a = probe;
          end
        end";
    let model = |given: &str| {
        let pack = format!("domain pack\nnodes\nx = fluid({given});\nend\nend");
        let files = [
            ("fluid.scape", fluid),
            ("pack.scape", &pack),
            ("probe.scape", probe),
            ("pair.scape", pair),
        ];
        project(&files).model("pair", &[])
    };
    for given in ["", "k = 1", "list = [1, 2, 3]"] {
        assert_eq!(found(model(given)), 3.0, "{given}");
    }
    for (name, given) in [("k", "k = 3"), ("list", "list = [4, 5, 6]"), ("list", "list = [1, 2]")] {
        let errors = model(given).err().unwrap_or_else(|| panic!("`{given}` was ignored"));
        let message = text(&errors);
        assert!(brief(&errors[0]).starts_with("fixed-parameter"), "{message}");
        for part in [&*format!("`{name}`"), "`fluid`", "pack.scape:3:"] {
            assert!(message.contains(part), "{part} is missing in {message}");
        }
    }
}
