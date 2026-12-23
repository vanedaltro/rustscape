//! No input may bring the compiler down.

mod support;

use std::sync::LazyLock;

use proptest::prelude::*;
use rustscape_lang::model::Project;
use rustscape_lang::syntax::{Profile, parse};
use support::generate::{Random, any_text, mutate, valid_file};

/// Texts that build, for changes that leave most of a file in order.
const SEEDS: [&str; 9] = [
    "component m < foundation.electrical.branch\nparameters\n R = {1, 'Ohm'}; n = 2;\n (*)\nend\nend",
    "component m
       parameters
         n = 3; R = {[1, 2, 3], 'Ohm'}; t = {20, 'degC'}; s = 'text'; on = true;
       end
       parameters (Access = private)
         k = n*2;
       end
       variables
         x = {value = {[1; 2; 3], 'm'}, priority = priority.high, nominal = {2, 'cm'}, imin = {0, 'm'}};
         y = zeros(n, 1);
       end
       intermediates
         w = x/{1, 'm'};
       end
       equations
         let a = w.*y; b = if n > 2, a else 2*a end; in
           der(x) == {b, 'm/s'};
         end
         if time > {1, 's'}
           y == sin(w);
         elseif x(1) > {2, 'm'} && on
           y == max(w, 2);
         else
           [y(1); y(2:end)] == w(end:-1:1);
         end
       end
     end",
    "component m
       parameters
         N = 4;
       end
       for k = 1:N
         components
           r(k) = foundation.electrical.elements.resistor(R = {k, 'Ohm'});
           c(k) = foundation.electrical.elements.capacitor(vc = {value = {k, 'V'}, priority = priority.low});
         end
         connections
           connect(r(k).n, c(k).p);
           connect(c(k).n, *);
         end
       end
       for k = 1:N-1
         connections
           connect(r(k).n, r(k+1).p);
         end
       end
       if N > 3
         connections
           connect(r(1).p, *);
         end
       end
     end",
    "component m
       inputs
         u = {0, 'm'}; free;
       end
       outputs
         y; z = {0, 'cm'};
       end
       nodes
         p = foundation.mechanical.translational.translational;
       end
       variables
         f = {0, 'N'};
       end
       branches
         f : p.f -> *;
       end
       equations
         y == 2*u; z == u + free*{1, 'm'}; f == p.v*{3, 'N*s/m'};
       end
       connections
         connect(p, *);
       end
     end",
    "domain m
       parameters
         a = {1, 'm'};
       end
       variables
         v = {value = {[0, 0, 0], 'V'}, nominal = {1, 'V'}};
       end
       variables (Balancing = true)
         i = {[0, 0, 0], 'A'};
       end
       intermediates
         s = sum(v);
       end
       equations
         v(1) == -v(2);
       end
     end",
    "component m
       parameters
         h = {1, 's'}; n = 2;
       end
       variables
         x = {value = {0, 'm'}, priority = priority.high}; a = {0, 'm'}; q = {0, 'm*s'};
       end
       variables (Event = true)
         count = 0; held = {[0, 0], 'm'}; on = true;
       end
       events
         when edge(x > {n, 'm'} && ~(a < {0, 'm'}))
           count = count + 1; held = [x, held(1)];
         elsewhen initialevent || edge(time > {2, 's'})
           count = if on, 0 else 3 end; on = ~on;
         end
       end
       equations
         der(x) == if on, {1, 'm/s'} else {0, 'm/s'} end;
         a == delay(x, h, History = {0, 'm'}) + delay(held(2), h*n, MaximumDelay = {5, 's'});
         q == integ(x, h);
         assert(count < 100, 'too often', Action = simscape.enum.assert.action.warn);
       end
     end",
    "component m
       parameters
         start = true; top = {2, 'm'};
       end
       variables
         x = {value = {1, 'm'}, priority = priority.high}; v = {0, 'm/s'};
       end
       variables (Event = true)
         out = {0, 'm/s'};
       end
       modecharts (ExternalAccess = observe)
         c = modechart
           modes
             mode up
               equations
                 v == {1, 'm/s'};
               end
             end
             mode down
               entry
                 out = -v;
               end
               equations
                 v == out;
               end
             end
           end
           transitions
             up -> down : x > top;
             down -> up -> down : x < {0, 'm'};
           end
           initial
             down : ~start && top > {1, 'm'};
             up : start;
           end
         end
       end
       equations
         der(x) == v;
       end
     end",
    "import simscape.enum.*;
     component m
       parameters
         axis = [1, 2, 4]; kind = colour.red; beyond = extrapolation.nearest;
       end
       parameters (Access = private)
         data = [twice(axis); axis; axis.^2]; [low, high] = both(data);
       end
       variables
         x = 0; y = [0, 0, 0];
       end
       equations
         x == tablelookup(axis, axis, data, time/{1, 's'}, x, interpolation = smooth, extrapolation = beyond) ...
           + scatteredlookup([0, 1, 0], [0, 0, 1], axis, x, 1);
         y == .if axis > low, twice(axis)*x .elseif axis > high, 1 .else 0 .end;
         if kind == colour.blue
           assert(x > 0);
         else
         end
       end
     end
     function y = twice(x)
       definitions
         if x(1) > 0
           y = 2*x;
         else
           y = x + x;
         end
       end
     end
     function [a, b] = both(x)
       definitions
         a = min(x(:)); b = max(twice(x(:)));
       end
     end
     enumeration colour
       red = 1; blue; azure = 2
     end",
    "component m < foundation.electrical.branch(i.nominal = {1, 'mA'}, v.value = {2, 'V'})
       parameters
         m = 3;
       end
       nodes
         k = repmat(foundation.electrical.electrical, 1, m);
       end
       for j = 1:m
         components
           r(j) = foundation.electrical.elements.resistor(R = {j, 'Ohm'}, i.priority = priority.low);
         end
       end
       connections
         connect(k, [r.p]);
         connect(r.n, *);
         connect([p, k(2)], [k(1), k(3)], reshape(k(1:2), 1, 2));
       end
       equations
         v == {1, 'V'}*numel(r);
       end
       annotations
         p : Side = left; Icon = 'm.svg'; Faults = Fault('a');
         [m, r] : ExternalAccess = none;
       end
     end",
];

/// Everything that a user can do with a text, whether it makes sense or not.
fn exercise(name: &str, text: &str) {
    for ending in ["scape", "ssc"] {
        let project = Project::new().source(format!("{name}.{ending}"), text);
        let project = project.source("y.scape", "component y\nparameters\n z = 2;\nend\nend");
        for message in project.check() {
            assert!(message.code.is_some(), "no code: {message}");
            let _ = message.to_string();
        }
        for overrides in [&[][..], &[("N", "2")], &[("n", "1"), ("x", "3 mm"), ("R", "[1, 2]")]] {
            match project.model(name, overrides) {
                Ok(model) => {
                    drop(rustscape_compile::compile(
                        &model,
                        &rustscape_compile::Options::default(),
                    ));
                }
                Err(errors) => {
                    let internal = errors.iter().any(|e| e.code.as_deref() == Some("internal"));
                    assert!(!internal, "an error without a reason:\n{text}");
                    let errors =
                        errors.iter().filter(|e| e.severity == rustscape_ir::Severity::Error);
                    assert!(errors.count() > 0, "only warnings:\n{text}");
                }
            }
        }
    }
}

#[test]
fn corpus_files_give_messages_and_no_panic() {
    for directory in ["valid", "invalid", "format"] {
        for (path, text) in support::corpus(directory) {
            let name = support::file_name(&path);
            let project = Project::new().source(name.as_str(), text);
            for message in project.check() {
                assert!(message.code.is_some(), "{name}: {message}");
            }
            for component in project.components() {
                let _ = project.model(&component, &[]);
            }
        }
    }
}

#[test]
fn seeds_mean_something() {
    let mut built = 0;
    for seed in SEEDS {
        match Project::new().source("m.scape", seed).model("m", &[]) {
            Ok(_) => built += 1,
            Err(errors) => println!("{}", support::models::text(&errors)),
        }
    }
    assert_eq!(built, 7);
}

static CORPUS: LazyLock<Vec<String>> = LazyLock::new(support::corpus_texts);

/// The words, numbers and signs of a text, with their places.
fn words(text: &str) -> Vec<(usize, &str)> {
    let kind = |c: char| if c.is_alphanumeric() || c == '_' { ' ' } else { c };
    let mut words: Vec<(usize, &str)> = Vec::new();
    let mut start = 0;
    let mut last = None;
    for (at, character) in text.char_indices().chain([(text.len(), '\n')]) {
        if last.is_some_and(|last| last != kind(character)) {
            words.push((start, &text[start..at]));
            start = at;
        }
        last = Some(kind(character));
    }
    words.retain(|(_, word)| !word.trim().is_empty());
    words
}

/// Puts a word of one text in the place of a word of another.
fn exchange(random: &mut Random, text: &str, other: &str) -> String {
    let (old, new) = (words(text), words(other));
    if old.is_empty() || new.is_empty() {
        return text.to_owned();
    }
    let (at, word) = old[random.below(old.len())];
    // Only words of the same kind have a chance to fit.
    let is_word = |word: &str| word.starts_with(|c: char| c.is_alphanumeric());
    let fitting: Vec<_> = new.iter().filter(|(_, new)| is_word(new) == is_word(word)).collect();
    let new = if fitting.is_empty() { word } else { fitting[random.below(fitting.len())].1 };
    format!("{}{new}{}", &text[..at], &text[at + word.len()..])
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1500, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn changed_files_never_panic(seed in any::<u64>(), which in 0..SEEDS.len(), changes in 1..12) {
        let mut random = Random(seed);
        let mut text = SEEDS[which].to_owned();
        for _ in 0..changes {
            let other = SEEDS[random.below(SEEDS.len())];
            let changed = if random.below(3) == 0 {
                mutate(&mut random, &text, other)
            } else {
                exchange(&mut random, &text, other)
            };
            // What cannot be read is not compiled, and is tested elsewhere.
            if parse("m.scape", &changed, Profile::Native).is_valid() {
                text = changed;
            }
        }
        exercise("m", &text);
    }

    #[test]
    fn generated_files_never_panic(seed in any::<u64>()) {
        let mut random = Random(seed);
        exercise("x", &valid_file(&mut random));
        exercise("ladder", &any_text(&mut random, &CORPUS));
    }

    #[test]
    fn overrides_never_panic(name in "[a-zN.]{0,4}", value in "[-0-9a-z'{}\\[\\], .*;%()\u{e9}]{0,12}") {
        let project = Project::new().source("m.scape", SEEDS[1]);
        let _ = project.model("m", &[(&name, &value)]);
        let _ = project.model("m", &[("n", &value)]);
        let _ = project.model("m", &[("x", &value)]);
    }
}
