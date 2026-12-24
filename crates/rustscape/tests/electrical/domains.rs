//! Units and conservation of the electrical, three-phase and magnetic domains.

use crate::bench::{Bench, close, text};

/// Three parts at one junction, with the unit of each across and through
/// variable and the names of the flows into the junction.
#[test]
fn flows_into_a_junction_add_up_to_zero() {
    let electrical = "s = dc_voltage(v0 = {6, 'V'}); a = resistor; b = resistor(R = {3, 'Ohm'});
         end
         connections
           connect(s.p, a.p, b.p);
           connect(s.n, a.n, b.n, *);";
    let magnetic = "s = foundation.magnetic.sources.mmf(mmf0 = {6, 'A'});
           a = foundation.magnetic.elements.reluctance(mu_r = 100);
           b = foundation.magnetic.elements.fundamental_reluctance;
         end
         connections
           connect(s.N, a.N, b.N);
           connect(s.S, a.S, b.S, *);";
    let three_phase =
        "s = three_phase_voltage; a = three_phase_star_load; b = three_phase_delta_load;
         end
         connections
           connect(s.p, a.p, b.p);
           connect(s.n, *);";
    let cases = [
        (electrical, "p.v", "V", "i", "A", 1.0),
        (magnetic, "N.mmf", "A", "phi", "Wb", 1e-6),
        (three_phase, "p.V", "V", "I", "A", 1.0),
    ];
    for (circuit, across, potential, through, flow, size) in cases {
        let bench = Bench::new(&format!("components\n{circuit}\nend"));
        let run = bench.run(0.004);
        let unit = |name: &str| {
            let found = bench.model.variables.iter().find(|variable| variable.name == name);
            found.unwrap_or_else(|| panic!("there is no `{name}`")).unit.to_string()
        };
        let elements: &[&str] = if through == "I" { &["(1)", "(2)", "(3)"] } else { &[""] };
        for element in elements {
            let names = ["s", "a", "b"].map(|part| format!("{part}.{through}{element}"));
            let flows = names.each_ref().map(|name| run.value(name));
            assert!(flows.iter().all(|flow| flow.abs() > size * 0.1), "{flows:?}");
            close(flows.iter().sum(), 0.0, size);
            assert_eq!(names.map(|name| unit(&name)), [flow; 3]);
            // The junction has the name of the first node that was connected.
            assert_eq!(unit(&format!("s.{across}{element}")), potential);
        }
    }
}

#[test]
fn different_domains_cannot_be_connected() {
    let cases = [
        ("three_phase_star_load", "p", "resistor", "p"),
        ("foundation.magnetic.elements.reluctance", "N", "resistor", "p"),
        ("foundation.magnetic.elements.reluctance", "S", "three_phase_star_load", "p"),
    ];
    for (a, at_a, b, at_b) in cases {
        let circuit = format!(
            "components\n a = {a};\n b = {b};\nend\nconnections\n connect(a.{at_a}, b.{at_b});\nend"
        );
        let message = text(&Bench::with(&circuit, &[]).err().unwrap());
        assert!(message.contains("bench.scape"), "{message}");
        assert!(message.contains("a.") && message.contains("b."), "{message}");
    }
}

/// A source of the domain parameters reaches a junction diode far away.
#[test]
fn the_temperature_of_a_network_reaches_its_junctions() {
    let circuit = |temperature: &str| {
        let hot = format!(
            "component hot
               nodes
                 p = foundation.electrical.electrical(Temperature = {{{temperature}, 'K'}});
               end
             end"
        );
        let text = "components
               t = hot;
               s = dc_current(i0 = {1, 'mA'});
               r = resistor;
               d = exponential_diode(R_s = {0, 'Ohm'}, I_s = {1e-12, 'A'});
             end
             connections
               connect(s.n, r.p, t.p);
               connect(r.n, d.p);
               connect(s.p, d.n, *);
             end";
        Bench::with(text, &[("hot", &hot)]).unwrap().at(1.0, ["d.v"])[0]
    };
    let (cold, warm) = (circuit("250"), circuit("375"));
    close(warm / cold, 1.5, 1.0);
}
