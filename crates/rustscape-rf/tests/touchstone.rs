//! Touchstone files of all kinds, whole and damaged.
#![allow(clippy::unwrap_used, clippy::cast_precision_loss, clippy::cast_possible_truncation)]

use rustscape_rf::{
    Complex, Format, FrequencyUnit, Matrix, Network, NoiseParameters, Parameter, Touchstone,
    Version, WriteOptions,
};

const FORMATS: [Format; 3] = [Format::RealImaginary, Format::MagnitudeAngle, Format::DecibelAngle];
const UNITS: [FrequencyUnit; 4] = [
    FrequencyUnit::Hertz,
    FrequencyUnit::Kilohertz,
    FrequencyUnit::Megahertz,
    FrequencyUnit::Gigahertz,
];
const PARAMETERS: [Parameter; 5] =
    [Parameter::S, Parameter::Y, Parameter::Z, Parameter::H, Parameter::G];

fn c(re: f64, im: f64) -> Complex {
    Complex::new(re, im)
}

/// A network without symmetry whose numbers all differ.
fn sample(ports: usize, references: &[f64]) -> Network {
    let frequencies = vec![0.0, 1e6, 1.234_567_89e9, 2.4e9];
    let one = |k: usize| {
        let entry = |n: usize| {
            let (a, b) = (n as f64, k as f64);
            c(0.6 / (1.5 + a), 0.05 * (a - 1.5) - 0.02 * b)
        };
        Matrix::from_rows(ports, ports, (0..ports * ports).map(entry).collect()).unwrap()
    };
    let s = (0..frequencies.len()).map(one).collect();
    let references = references.iter().map(|own| c(*own, 0.0)).collect();
    Network::new(frequencies, references, s).unwrap()
}

fn far(a: &Network, b: &Network) -> f64 {
    let pairs = a.matrices().iter().zip(b.matrices());
    pairs.map(|(a, b)| a.minus(b).largest_gain()).fold(0.0, f64::max)
}

#[track_caller]
fn read(text: &str, ports: usize) -> Touchstone {
    Touchstone::parse("own.snp", text, Some(ports))
        .unwrap_or_else(|error| panic!("{error}\n{text}"))
}

#[test]
fn every_kind_of_file_comes_back() {
    for ports in [1, 2, 3, 4, 5, 9] {
        let network = sample(ports, &vec![75.0; ports]);
        for version in [Version::One, Version::Two] {
            for parameter in PARAMETERS {
                if ports != 2 && matches!(parameter, Parameter::H | Parameter::G) {
                    continue;
                }
                for format in FORMATS {
                    for unit in UNITS {
                        let options =
                            WriteOptions { version, parameter, format, unit, digits: None };
                        let text = Touchstone::new(network.clone()).text(&options).unwrap();
                        let back = read(&text, ports);
                        assert_eq!(back.network.frequencies(), network.frequencies(), "{text}");
                        assert_eq!(back.network.references(), network.references());
                        assert_eq!((back.version, back.parameter), (version, parameter));
                        let left = far(&network, &back.network);
                        assert!(left < 1e-12, "{options:?}: {left}\n{text}");
                        assert_eq!(back.warnings, []);
                        if (parameter, format) == (Parameter::S, Format::RealImaginary) {
                            assert_eq!(back.network, network, "not the same bits");
                        }
                        let short =
                            |own: &str| own.starts_with('[') || own.split_whitespace().count() <= 9;
                        assert!(text.lines().all(short));
                    }
                }
            }
        }
    }
}

#[test]
fn each_port_can_have_its_reference() {
    let network = sample(3, &[50.0, 75.0, 12.5]);
    let own = Touchstone::new(network.clone());
    let error = own.text(&WriteOptions::default()).unwrap_err();
    assert!(error.to_string().contains("same reference"), "{error}");
    let options = WriteOptions { version: Version::Two, ..WriteOptions::default() };
    assert_eq!(read(&own.text(&options).unwrap(), 3).network, network);
    // A complex reference has no place in a file.
    let complex = network.renormalised(&[c(50.0, 1.0), c(75.0, 0.0), c(12.5, 0.0)]).unwrap();
    let error = Touchstone::new(complex).text(&options).unwrap_err();
    assert!(error.to_string().contains("complex reference"), "{error}");
}

#[test]
fn a_file_by_hand_has_the_places_of_the_standard() {
    // Two-ports have the way forth before the way back.
    let text = "! an amplifier\n# MHz S MA R 50\n100 0.5 90 3 0 0.1 180 0.25 -90 ! low\n";
    let own = read(text, 2);
    let s = &own.network.matrices()[0];
    assert_eq!(own.network.frequencies(), [1e8]);
    assert_eq!([s[(0, 0)], s[(1, 0)]], [c(0.0, 0.5), c(3.0, 0.0)]);
    assert_eq!([s[(0, 1)], s[(1, 1)]], [c(-0.1, 0.0), c(0.0, -0.25)]);
    assert_eq!(own.comments, ["an amplifier"]);
    // Three ports go row by row.
    let text = "# Hz S RI\n5 11 0 12 0 13 0\n21 0 22 0 23 0\n31 0 32 0 33 0\n";
    let own = read(text, 3);
    assert_eq!(own.network.s(1, 2), [c(12.0, 0.0)]);
    assert_eq!(own.network.s(3, 1), [c(31.0, 0.0)]);
    // An older file divides impedances by the reference, and a new one does not.
    let old = read("# GHz Z RI R 75\n1 2 0\n", 1);
    assert!((old.network.impedances().unwrap()[0][(0, 0)] - c(150.0, 0.0)).abs() < 1e-12);
    let new = "[Version] 2.0\n# GHz Z RI R 75\n[Number of Ports] 1\n[Number of Frequencies] 1\n\
               [Network Data]\n1 150 0\n[End]\n";
    assert!(far(&old.network, &read(new, 1).network) < 1e-15);
    // Everything in the options has a usual value.
    let own = read("#\n1 1 0\n", 1);
    assert_eq!(own.network.frequencies(), [1e9]);
    assert_eq!(own.network.references(), [c(50.0, 0.0)]);
}

#[test]
fn version_two_has_orders_shapes_and_free_lines() {
    let head = "[Version] 2.0\n! text\n# MHz s ri r 50\n[Number of Ports] 2\n";
    let own = |order: &str| {
        let text = format!(
            "{head}[Two-Port Data Order] {order}\n[number of frequencies] 1\n[Reference] 50\n25.0\n\
             [Begin Information]\nanything [Goes] here\n[End Information]\n[Network Data]\n\
             1 0.11 0\n0.12 0 0.21 0\n0.22 0 ! end\n[End]\n"
        );
        read(&text, 2).network
    };
    assert_eq!(own("12_21").s(1, 2), [c(0.12, 0.0)]);
    assert_eq!(own("21_12").s(1, 2), [c(0.21, 0.0)]);
    assert_eq!(own("21_12").references(), [c(50.0, 0.0), c(25.0, 0.0)]);
    let shape = |name: &str, numbers: &str| {
        let text = format!(
            "[Version] 2.0\n# Hz S RI\n[Number of Ports] 3\n[Matrix Format] {name}\n\
             [Number of Frequencies] 1\n[Network Data]\n1 {numbers}\n[End]"
        );
        read(&text, 3).network
    };
    let lower = shape("Lower", "11 0\n21 0 22 0\n31 0 32 0 33 0");
    let upper = shape("upper", "11 0 21 0 31 0 22 0 32 0 33 0");
    assert_eq!(lower, upper);
    assert_eq!((lower.s(1, 3), lower.s(3, 2)), (vec![c(31.0, 0.0)], vec![c(32.0, 0.0)]));
}

#[test]
fn noise_comes_back() {
    let mut own = Touchstone::new(sample(2, &[50.0, 50.0]));
    let one = NoiseParameters::new(1.3, c(0.2, 0.4), 9.0, c(50.0, 0.0)).unwrap();
    own.noise = vec![(1e6, one), (2e9, NoiseParameters { minimum: 1.6, ..one })];
    for version in [Version::One, Version::Two] {
        for unit in UNITS {
            let options = WriteOptions { version, unit, ..WriteOptions::default() };
            let text = own.text(&options).unwrap();
            let back = read(&text, 2);
            assert_eq!(back.network, own.network);
            assert_eq!(back.noise.len(), 2, "{text}");
            for ((f, a), (g, b)) in own.noise.iter().zip(&back.noise) {
                assert_eq!(f, g);
                assert!((a.minimum - b.minimum).abs() < 1e-12);
                assert!((a.resistance() - b.resistance()).abs() < 1e-12);
                assert!((a.best_source - b.best_source).abs() < 1e-12);
            }
        }
    }
    // A resistance across the way has a short circuit as its best source.
    let mut short = own.clone();
    short.noise = vec![(1e6, NoiseParameters { best_source: c(-1.0, 0.0), ..one })];
    let error = short.text(&WriteOptions::default()).unwrap_err().to_string();
    assert!(error.contains("cannot have the noise"), "{error}");
    // Resistances are multiples of the reference in the older files only.
    let data = "2 0 0 1 0 0 0 0 0\n1 3 0.5 90 0.2\n";
    let old = read(&format!("# GHz S MA R 50\n{data}"), 2);
    assert!((old.noise[0].1.resistance() - 10.0).abs() < 1e-12);
    assert!((old.noise[0].1.minimum_figure() - 3.0).abs() < 1e-12);
    assert_eq!(old.noise[0].1.best_source, c(0.0, 0.5));
    // The noise of a new file belongs to the reference of its options.
    let new = "[Version] 2.0\n# GHz S RI R 50\n[Number of Ports] 2\n[Two-Port Data Order] 12_21\n\
               [Number of Frequencies] 1\n[Number of Noise Frequencies] 1\n[Reference] 100 50\n\
               [Network Data]\n2 0 0 0 0 1 0 0 0\n[Noise Data]\n1 3 0 0 10\n[End]\n";
    let own = read(new, 2).noise[0].1;
    assert!(own.reference == c(100.0, 0.0) && (own.resistance() - 10.0).abs() < 1e-13);
    assert!((own.best_admittance() - c(0.02, 0.0)).abs() < 1e-15);
}

#[test]
fn mistakes_name_their_line() {
    let two = "[Version] 2.0\n# Hz S RI\n[Number of Ports] 2\n";
    let cases: Vec<(String, usize, u32, &str)> = vec![
        ("! only text\n".into(), 1, 1, "no line with options"),
        ("# Hz S RI\n".into(), 1, 1, "no data"),
        ("1 2 3\n".into(), 1, 1, "before the options"),
        ("! a\n# Hz S RI X\n".into(), 1, 2, "`X` is not an option"),
        ("# Hz S RI R\n".into(), 1, 1, "missing"),
        ("# Hz S RI R -5\n".into(), 1, 1, "not possible"),
        ("# Hz kHz\n".into(), 1, 1, "second time"),
        ("# Hz S RI\n1 0 0\n2 0 x\n".into(), 1, 3, "`x` is not a number"),
        ("# Hz S RI\n1 0 0\n2 nan 0\n".into(), 1, 3, "`nan` is not a number"),
        ("# Hz S RI\n1 0 0\n2 inf 0\n".into(), 1, 3, "`inf` is not a number"),
        ("# Hz S RI\n1 0 0\n2 1e999 0\n".into(), 1, 3, "not a number"),
        ("# Hz S RI\n2 0 0\n\n1 0 0\n".into(), 1, 4, "do not rise"),
        ("# Hz S RI\n-2 0 0\n".into(), 1, 2, "not a frequency"),
        ("# Hz S RI\n1 0 0 0\n".into(), 1, 2, "2 numbers"),
        ("# Hz S RI\n1 0 0 0 0\n2 0 0 0 0\n".into(), 2, 2, "need 8"),
        ("# Hz H RI\n1 0 0\n".into(), 1, 2, "hybrid"),
        ("# Hz S RI\n2 0 0 1 0 0 0 0 0\n1 3 2 0 1\n".into(), 2, 3, "passive"),
        ("# Hz S RI\n2 0 0 1 0 0 0 0 0\n1 3 0 0 1\n1 3 0 0 1\n".into(), 2, 4, "do not rise"),
        // An impedance of -50 ohms has no waves for 50 ohms.
        ("# Hz Z RI\n1 1 0\n2 3 0\n3 -1 0\n4 1 0\n".into(), 1, 4, "at 3 Hz"),
        ("[Version] 3.0\n".into(), 1, 1, "version `3.0`"),
        ("# Hz\n[Version] 2.0\n".into(), 1, 2, "first line"),
        ("# Hz\n[Reference] 50\n".into(), 1, 2, "belongs to files of version 2.0"),
        ("[Version] 2.0\n[Number of Ports] 1\n".into(), 1, 2, "must come before"),
        ("[Version] 2.0\n# Hz\n[Number of Frequencies] 1\n".into(), 1, 3, "must come first"),
        (format!("{two}[Mixed-Mode Order] D2,3 D6,5\n"), 2, 4, "mixed mode"),
        (format!("{two}[Nonsense]\n"), 2, 4, "not a keyword"),
        (format!("{two}[Reference\n"), 2, 4, "no end"),
        (format!("{two}[Matrix Format] Half\n"), 2, 4, "form of the matrix"),
        (format!("{two}[Reference] 50 0\n"), 2, 4, "not possible"),
        (format!("{two}5 5\n"), 2, 4, "before `[Network Data]`"),
        (
            format!("{two}[Number of Frequencies] 1\n[Network Data]\n1 0 0 0 0 0 0 0 0\n[End]"),
            2,
            6,
            "`[Two-Port Data Order]` is missing",
        ),
        (
            format!(
                "{two}[Two-Port Data Order] 12_21\n[Number of Frequencies] 2\n[Network Data]\n\
                  1 0 0 0 0 0 0 0 0\n[End]"
            ),
            2,
            7,
            "were announced",
        ),
        (
            format!(
                "{two}[Two-Port Data Order] 12_21\n[Number of Frequencies] 1\n[Network Data]\n\
                  1 0 0 0 0 0 0 0 0\n[End]\n! more\n1"
            ),
            2,
            10,
            "text behind `[End]`",
        ),
        (
            format!(
                "{two}[Two-Port Data Order] 12_21\n[Number of Frequencies] 1\n[Reference] 50\n\
                  [Network Data]\n1 0 0 0 0 0 0 0 0\n[End]"
            ),
            2,
            6,
            "1 references",
        ),
    ];
    for (text, ports, line, words) in cases {
        let error = match Touchstone::parse("bad.snp", &text, Some(ports)) {
            Ok(own) => panic!("{own:?}\n{text}"),
            Err(error) => error.to_string(),
        };
        assert!(error.contains(words), "{error}\n{text}");
        assert!(error.contains(&format!("bad.snp:{line}")), "not line {line}: {error}\n{text}");
    }
}

#[test]
fn what_was_passed_over_is_said() {
    let own = read("# Hz S RI\n# GHz\n1 0 0\n", 1);
    assert_eq!(own.warnings.len(), 1);
    assert_eq!(own.network.frequencies(), [1.0]);
    // A name that says something else than a new file.
    let text = "[Version] 2.0\n# Hz S RI\n[Number of Ports] 1\n[Number of Frequencies] 1\n\
                [Network Data]\n1 0 0\n! Port Impedance 50 1\n";
    let own = read(text, 2);
    assert_eq!((own.network.ports(), own.warnings.len()), (1, 3));
}

#[test]
fn ports_are_recognised_where_that_is_possible() {
    let parse = |text: &str| Touchstone::parse("own", text, None);
    assert_eq!(parse("# Hz\n1 0 0\n").unwrap().network.ports(), 1);
    assert_eq!(parse("# Hz\n1 0 0 0 0 0 0 0 0\n").unwrap().network.ports(), 2);
    let error = parse("# Hz\n1 0 0 0 0 0 0\n0 0 0 0 0 0\n0 0 0 0 0 0\n").unwrap_err();
    assert!(error.to_string().contains("number of ports"), "{error}");
}

#[test]
fn any_text_gives_an_answer() {
    // Damaged copies of good files, from numbers that look random.
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut below = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % limit as u64) as usize
    };
    let mut own = Touchstone::new(sample(2, &[50.0, 50.0]));
    let one = NoiseParameters::new(1.3, c(0.2, 0.4), 9.0, c(50.0, 0.0)).unwrap();
    own.noise = vec![(1e6, one)];
    let mut good = Vec::new();
    for version in [Version::One, Version::Two] {
        for parameter in PARAMETERS {
            let options = WriteOptions { version, parameter, ..WriteOptions::default() };
            good.push(own.text(&options).unwrap());
        }
    }
    let pieces =
        ["[", "]", "#", "!", "\n", "\r", " ", "-", "1e308", "0", "nan", "é", "[End]", "R", "9"];
    let runs = std::env::var("RADIO_FUZZ").ok().and_then(|own| own.parse().ok()).unwrap_or(20_000);
    let mut read = 0;
    for _ in 0..runs {
        let mut letters: Vec<char> = good[below(good.len())].chars().collect();
        for _ in 0..=below(4) {
            let at = below(letters.len());
            let end = (at + below(12)).min(letters.len());
            letters.splice(at..end, pieces[below(pieces.len())].chars());
            if letters.is_empty() {
                letters.push('x');
            }
        }
        let text: String = letters.into_iter().collect();
        let ports = [None, Some(1), Some(2), Some(3)][below(4)];
        match Touchstone::parse("own.s2p", &text, ports) {
            Ok(own) => {
                read += 1;
                assert!(own.network.matrices().iter().all(Matrix::is_finite), "{text}");
            }
            Err(error) => {
                assert!(error.to_string().contains("own.s2p:"), "no line: {error}\n{text}");
            }
        }
    }
    assert!(read > runs / 100, "{read}");
}

/// Examples of the standard itself come without `[End]` in many copies.
#[test]
fn a_file_that_stops_after_all_its_data_is_read_with_a_warning() {
    let text = "[Version] 2.0\n# MHz Z RI\n[Number of Ports] 1\n[Number of Frequencies] 1\n\
                [Reference] 20\n[Network Data]\n100 40 0";
    let own = Touchstone::parse("a.ts", text, None).unwrap();
    assert_eq!(own.warnings.len(), 1);
    assert!(own.warnings[0].to_string().contains("`[End]` is missing"), "{}", own.warnings[0]);
    assert!(
        (own.network.at(1e8, rustscape_rf::Beyond::Refuse).unwrap().0[(0, 0)].re - 1.0 / 3.0).abs()
            < 1e-12
    );
}
