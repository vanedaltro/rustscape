//! Reads Touchstone files.

use std::sync::Arc;

use rustscape_ir::{Diagnostic, Origin};
use rustscape_solve::Complex;

use super::{Format, FrequencyUnit, Parameter, Touchstone, Version, polar};
use crate::matrix::{Matrix, ZERO};
use crate::network::Network;
use crate::noise::NoiseParameters;

type Read<T> = Result<T, Diagnostic>;

/// The numbers of the network, with the line of each frequency.
#[derive(Default)]
struct Data {
    frequencies: Vec<f64>,
    matrices: Vec<Matrix>,
    lines: Vec<u32>,
}

/// The most ports. Even their first matrix would be a file of 40 MB.
const MOST_PORTS: usize = 1000;

/// A word with its place.
#[derive(Clone, Copy)]
struct Word<'a> {
    text: &'a str,
    line: u32,
    column: u32,
}

/// The option line.
#[derive(Clone, Copy)]
struct Options {
    unit: FrequencyUnit,
    parameter: Parameter,
    format: Format,
    resistance: f64,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            unit: FrequencyUnit::Gigahertz,
            parameter: Parameter::S,
            format: Format::MagnitudeAngle,
            resistance: 50.0,
        }
    }
}

impl Options {
    /// Takes one word, and tells which of the three kinds it is.
    fn take(&mut self, word: &str) -> Option<usize> {
        let word = word.to_ascii_lowercase();
        let unit = match word.as_str() {
            "hz" => Some(FrequencyUnit::Hertz),
            "khz" => Some(FrequencyUnit::Kilohertz),
            "mhz" => Some(FrequencyUnit::Megahertz),
            "ghz" => Some(FrequencyUnit::Gigahertz),
            _ => None,
        };
        if let Some(unit) = unit {
            self.unit = unit;
            return Some(0);
        }
        let parameter = match word.as_str() {
            "s" => Some(Parameter::S),
            "y" => Some(Parameter::Y),
            "z" => Some(Parameter::Z),
            "h" => Some(Parameter::H),
            "g" => Some(Parameter::G),
            _ => None,
        };
        if let Some(parameter) = parameter {
            self.parameter = parameter;
            return Some(1);
        }
        self.format = match word.as_str() {
            "db" => Format::DecibelAngle,
            "ma" => Format::MagnitudeAngle,
            "ri" => Format::RealImaginary,
            _ => return None,
        };
        Some(2)
    }
}

/// Which entries of a matrix a file has.
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Full,
    Lower,
    Upper,
}

/// Where the reader is in a file of version 2.
#[derive(Clone, Copy, PartialEq)]
enum Section {
    Head,
    References,
    Information,
    Network,
    Noise,
    End,
}

struct Reader<'a> {
    file: Arc<str>,
    /// The number of ports that the caller knows.
    known: Option<usize>,
    /// The number that a file of version 2 states.
    ports: Option<usize>,
    options: Option<Options>,
    version: Version,
    comments: Vec<String>,
    warnings: Vec<Diagnostic>,
    section: Section,
    /// Whether two-ports have their entry (1, 2) before (2, 1).
    across_first: Option<bool>,
    count: Option<(usize, u32)>,
    noise_count: Option<(usize, u32)>,
    references: Vec<(f64, u32)>,
    referenced: bool,
    shape: Shape,
    /// The lines with numbers of the network and of the noise.
    network: Vec<Vec<Word<'a>>>,
    noise: Vec<Vec<Word<'a>>>,
    last_line: u32,
}

pub(super) fn read(name: &str, text: &str, ports: Option<usize>) -> Read<Touchstone> {
    let mut own = Reader {
        file: name.into(),
        known: ports,
        ports: None,
        options: None,
        version: Version::One,
        comments: Vec::new(),
        warnings: Vec::new(),
        section: Section::Head,
        across_first: None,
        count: None,
        noise_count: None,
        references: Vec::new(),
        referenced: false,
        shape: Shape::Full,
        network: Vec::new(),
        noise: Vec::new(),
        last_line: 1,
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    // Old programs also end lines with a single return.
    let lines = text
        .split('\n')
        .flat_map(|line| line.strip_suffix('\r').unwrap_or(line).split('\r').collect::<Vec<_>>());
    for (number, line) in (1..=u32::MAX).zip(lines) {
        if own.section == Section::End {
            if !line.split('!').next().unwrap_or_default().trim().is_empty() {
                return Err(own.wrong_line(number, "there is text behind `[End]`", "from here"));
            }
            continue;
        }
        own.line(number, line)?;
    }
    own.finish()
}

fn words(line: &str, number: u32) -> Vec<Word<'_>> {
    let mut found = Vec::new();
    let mut start = None;
    for (at, letter) in line.char_indices().chain([(line.len(), ' ')]) {
        match (start, letter.is_whitespace()) {
            (None, false) => start = Some(at),
            (Some(from), true) => {
                let column = u32::try_from(line[..from].chars().count() + 1).unwrap_or(u32::MAX);
                found.push(Word { text: &line[from..at], line: number, column });
                start = None;
            }
            _ => {}
        }
    }
    found
}

impl<'a> Reader<'a> {
    fn place(&self, line: u32, column: u32) -> Origin {
        Origin::Source { file: Arc::clone(&self.file), line, column }
    }

    fn wrong(&self, word: Word<'_>, text: impl Into<String>, label: &str) -> Diagnostic {
        Diagnostic::error("invalid-touchstone", text).at(&self.place(word.line, word.column), label)
    }

    fn wrong_line(&self, line: u32, text: impl Into<String>, label: &str) -> Diagnostic {
        self.wrong(Word { text: "", line, column: 1 }, text, label)
    }

    fn number(&self, word: Word<'_>) -> Read<f64> {
        // Rust also reads names such as `inf`, and none of them is a number here.
        let digits = word.text.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c))
            && !word.text.to_ascii_lowercase().contains(['n', 'i']);
        let value = word.text.parse::<f64>().ok().filter(|own| digits && own.is_finite());
        value.ok_or_else(|| {
            let shown: String = word.text.chars().take(40).collect();
            self.wrong(word, format!("`{shown}` is not a number"), "expected a number")
        })
    }

    fn whole(&self, word: Word<'_>) -> Read<usize> {
        let value = word.text.parse::<usize>().ok().filter(|own| *own > 0);
        value.ok_or_else(|| {
            let shown: String = word.text.chars().take(40).collect();
            self.wrong(word, format!("`{shown}` is not a whole number above zero"), "here")
        })
    }

    fn line(&mut self, number: u32, line: &'a str) -> Read<()> {
        let (data, comment) = match line.split_once('!') {
            Some((data, comment)) => (data, Some(comment)),
            None => (line, None),
        };
        if let Some(comment) = comment.filter(|_| data.trim().is_empty()) {
            self.comments.push(comment.trim().to_owned());
        }
        let list = words(data, number);
        let Some(first) = list.first().copied() else { return Ok(()) };
        self.last_line = number;
        if first.text.starts_with('[') && self.section != Section::Information {
            return self.keyword(data, first);
        }
        if self.section == Section::Information {
            let own = data.trim().to_ascii_lowercase();
            if own.starts_with("[end information]") {
                self.section = Section::Head;
            }
            return Ok(());
        }
        if first.text.starts_with('#') {
            return self.option_line(data, number, first);
        }
        match (self.version, self.section) {
            (Version::One, _) => {
                if self.options.is_none() {
                    let label = "expected the line with the options, such as `# GHz S MA R 50`";
                    return Err(self.wrong(first, "numbers stand before the options", label));
                }
                self.network.push(list);
            }
            (_, Section::References) => {
                for word in list {
                    self.reference(word)?;
                }
            }
            (_, Section::Network) => self.network.push(list),
            (_, Section::Noise) => self.noise.push(list),
            _ => {
                let label = "expected a keyword such as `[Network Data]`";
                return Err(self.wrong(first, "numbers stand before `[Network Data]`", label));
            }
        }
        Ok(())
    }

    fn reference(&mut self, word: Word<'_>) -> Read<()> {
        let value = self.number(word)?;
        if value <= 0.0 {
            let text = format!("a reference of {value} ohms is not possible");
            return Err(self.wrong(word, text, "must be above zero"));
        }
        self.references.push((value, word.line));
        Ok(())
    }

    fn option_line(&mut self, data: &'a str, number: u32, first: Word<'a>) -> Read<()> {
        if self.options.is_some() {
            let place = self.place(number, first.column);
            let text = "only the first line with options counts";
            self.warnings
                .push(Diagnostic::warning("ignored-line", text).at(&place, "was passed over"));
            return Ok(());
        }
        // The mark may touch the first word.
        let blank = data.replacen('#', " ", 1);
        let list = words(&blank, number);
        let mut own = Options::default();
        let mut seen = [false; 4];
        let mut place = 0;
        while let Some(word) = list.get(place) {
            place += 1;
            let kind = if word.text.eq_ignore_ascii_case("r") {
                let Some(value) = list.get(place) else {
                    let text = "the reference resistance is missing";
                    return Err(self.wrong(*word, text, "expected a number behind `R`"));
                };
                place += 1;
                own.resistance = self.number(*value)?;
                if own.resistance <= 0.0 {
                    let text = format!("a reference of {} ohms is not possible", own.resistance);
                    return Err(self.wrong(*value, text, "must be above zero"));
                }
                3
            } else if let Some(kind) = own.take(word.text) {
                kind
            } else {
                let shown: String = word.text.chars().take(40).collect();
                let text = format!("`{shown}` is not an option");
                let label = "expected Hz, kHz, MHz, GHz, S, Y, Z, H, G, DB, MA, RI or R";
                return Err(self.wrong(*word, text, label));
            };
            if std::mem::replace(&mut seen[kind], true) {
                let text = format!("`{}` says something for the second time", word.text);
                return Err(self.wrong(*word, text, "remove one of both"));
            }
        }
        self.options = Some(own);
        Ok(())
    }

    fn keyword(&mut self, data: &'a str, first: Word<'a>) -> Read<()> {
        let Some((name, rest)) = data.trim_start()[1..].split_once(']') else {
            return Err(self.wrong(first, "a keyword has no end", "expected `]`"));
        };
        let start = data.chars().count() - rest.chars().count();
        let mut values = words(rest, first.line);
        for word in &mut values {
            word.column += u32::try_from(start).unwrap_or(0);
        }
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ").to_ascii_lowercase();
        if name == "version" {
            if self.options.is_some() || self.version == Version::Two {
                let text = "`[Version]` must be the first line";
                return Err(self.wrong(first, text, "stands too late"));
            }
            let value = values.first().map_or("", |own| own.text);
            if value != "2.0" {
                let text = format!("version `{value}` is not known");
                return Err(self
                    .wrong(values.first().copied().unwrap_or(first), text, "not `2.0`")
                    .help("files of version 1 have no such line"));
            }
            self.version = Version::Two;
            return self.nothing_more(&values[1..]);
        }
        if self.version == Version::One {
            let text = format!("`[{name}]` belongs to files of version 2.0");
            return Err(self.wrong(first, text, "such files begin with `[Version] 2.0`"));
        }
        if self.options.is_none() {
            let text = "the line with the options must come before other keywords";
            return Err(self.wrong(first, text, "expected a line that begins with `#`"));
        }
        let is_data = matches!(self.section, Section::Network | Section::Noise);
        if is_data && !matches!(name.as_str(), "noise data" | "end") {
            return Err(self.wrong(
                first,
                format!("`[{name}]` stands behind the data"),
                "too late",
            ));
        }
        if self.ports.is_none() && name != "number of ports" {
            let text = "`[Number of Ports]` must come first";
            return Err(self.wrong(first, text, "stands before it"));
        }
        self.section = if is_data { self.section } else { Section::Head };
        self.act(&name, first, &values)
    }

    /// Checks that a keyword has no further words.
    fn nothing_more(&self, rest: &[Word<'_>]) -> Read<()> {
        match rest.first() {
            Some(word) => {
                Err(self.wrong(*word, format!("`{}` has no meaning here", word.text), "remove it"))
            }
            None => Ok(()),
        }
    }

    /// The first word behind a keyword, which has no other.
    fn only(&self, name: &str, first: Word<'a>, values: &[Word<'a>]) -> Read<Word<'a>> {
        let Some(value) = values.first() else {
            return Err(self.wrong(first, format!("`[{name}]` has no value"), "expected one"));
        };
        self.nothing_more(&values[1..])?;
        Ok(*value)
    }

    fn twice(&self, first: Word<'_>, name: &str) -> Diagnostic {
        self.wrong(first, format!("`[{name}]` stands there twice"), "the second one")
    }

    fn act(&mut self, name: &str, first: Word<'a>, values: &[Word<'a>]) -> Read<()> {
        match name {
            "number of ports" => {
                let word = self.only(name, first, values)?;
                let ports = self.whole(word)?;
                if self.ports.is_some() {
                    return Err(self.twice(first, name));
                }
                if ports > MOST_PORTS {
                    let text = format!("{ports} ports are too many");
                    return Err(self.wrong(word, text, "1000 are possible"));
                }
                if let Some(known) = self.known.filter(|known| *known != ports) {
                    let text = format!("the file has {ports} ports, but its name says {known}");
                    let place = self.place(word.line, word.column);
                    self.warnings.push(
                        Diagnostic::warning("unlikely-ports", text).at(&place, "this one counts"),
                    );
                }
                self.ports = Some(ports);
            }
            "two-port data order" | "two-port order" => {
                let word = self.only(name, first, values)?;
                if self.ports != Some(2) {
                    let text = "only a file with two ports has an order of them";
                    return Err(self.wrong(first, text, "remove this line"));
                }
                if self.across_first.is_some() {
                    return Err(self.twice(first, name));
                }
                self.across_first = Some(match word.text {
                    "12_21" => true,
                    "21_12" => false,
                    _ => return Err(self.wrong(word, "the order is not known", "12_21 or 21_12")),
                });
            }
            "number of frequencies" | "number of noise frequencies" => {
                let word = self.only(name, first, values)?;
                let count = Some((self.whole(word)?, word.line));
                let noise = name.contains("noise");
                let own = if noise { &mut self.noise_count } else { &mut self.count };
                if own.is_some() {
                    return Err(self.twice(first, name));
                }
                *own = count;
            }
            "reference" => {
                if self.referenced {
                    return Err(self.twice(first, name));
                }
                self.referenced = true;
                self.section = Section::References;
                for word in values {
                    self.reference(*word)?;
                }
            }
            "matrix format" => {
                let word = self.only(name, first, values)?;
                self.shape = match word.text.to_ascii_lowercase().as_str() {
                    "full" => Shape::Full,
                    "lower" => Shape::Lower,
                    "upper" => Shape::Upper,
                    _ => {
                        let label = "expected Full, Lower or Upper";
                        return Err(self.wrong(word, "the form of the matrix is not known", label));
                    }
                };
            }
            "mixed-mode order" => {
                let text = "waves between pairs of ports (mixed mode) are not supported";
                return Err(Diagnostic::error("not-supported", text)
                    .at(&self.place(first.line, first.column), "asks for them")
                    .help("let the program that wrote the file save single-ended ports"));
            }
            "begin information" => self.section = Section::Information,
            "network data" => {
                self.nothing_more(values)?;
                if self.section == Section::Network {
                    return Err(self.twice(first, name));
                }
                self.section = Section::Network;
            }
            "noise data" => {
                self.nothing_more(values)?;
                if self.section != Section::Network {
                    let text = "`[Noise Data]` belongs behind the data of the network";
                    return Err(self.wrong(first, text, "is in another place"));
                }
                self.section = Section::Noise;
            }
            "end" => {
                self.nothing_more(values)?;
                self.section = Section::End;
            }
            _ => {
                let shown: String = name.chars().take(40).collect();
                return Err(self.wrong(first, format!("`[{shown}]` is not a keyword"), "unknown"));
            }
        }
        Ok(())
    }

    fn finish(mut self) -> Read<Touchstone> {
        let line = self.last_line;
        let Some(options) = self.options else {
            let text = "the file has no line with options, such as `# GHz S MA R 50`";
            return Err(self.wrong_line(line, text, "the file ends here"));
        };
        if self.network.is_empty() {
            return Err(self.wrong_line(line, "the file has no data", "ends here"));
        }
        let ports = match self.version {
            Version::Two => self.ports.unwrap_or(1),
            Version::One => self.ports_of_old_file()?,
        };
        if matches!(options.parameter, Parameter::H | Parameter::G) && ports != 2 {
            let text = format!("a network with {ports} ports has no hybrid parameters");
            return Err(self.wrong_line(self.network[0][0].line, text, "the data begin here"));
        }
        let mut references = vec![options.resistance; ports];
        if self.version == Version::Two {
            self.check_head(ports)?;
            if self.section != Section::End {
                // All announced numbers are there, or an error follows.
                let place = self.place(line, 1);
                self.warnings.push(
                    Diagnostic::warning("unfinished-file", "`[End]` is missing")
                        .at(&place, "the file ends here"),
                );
            }
            if self.referenced {
                references = self.references.iter().map(|own| own.0).collect();
            }
        }
        let network = std::mem::take(&mut self.network);
        let (data, rest) = match self.version {
            Version::One => self.old_data(network, ports, options)?,
            Version::Two => {
                (self.new_data(&network, ports, options)?, std::mem::take(&mut self.noise))
            }
        };
        let highest = *data.frequencies.last().unwrap_or(&0.0);
        let noise = self.noise_data(&rest, options, references[0], highest)?;
        if self.comments.iter().any(|own| own.to_ascii_lowercase().starts_with("port impedance")) {
            let text = "the file has port impedances in comments, which belong to no standard";
            self.warnings.push(Diagnostic::warning("impedances-in-comments", text).help(
                "its parameters are taken for the reference in its options; if the program that \
                 wrote it did not convert them, let it do that",
            ));
        }
        let references: Vec<Complex> = references.into_iter().map(Complex::from).collect();
        let network = self.network(options.parameter, &references, &data)?;
        Ok(Touchstone {
            network,
            noise,
            comments: self.comments,
            version: self.version,
            parameter: options.parameter,
            warnings: self.warnings,
        })
    }

    /// The network. Matrices that have no S-parameters name their line.
    fn network(&self, kind: Parameter, references: &[Complex], data: &Data) -> Read<Network> {
        let some = |range: std::ops::Range<usize>| {
            let frequencies = data.frequencies[range.clone()].to_vec();
            kind.network(frequencies, references.to_vec(), data.matrices[range].to_vec())
        };
        let count = data.lines.len();
        some(0..count).map_err(|error| {
            let line = (0..count).find(|k| some(*k..k + 1).is_err()).map_or(1, |k| data.lines[k]);
            error.at(&self.place(line, 1), "for the numbers that begin here")
        })
    }

    /// An older file says its number of ports only by its name and its lines.
    fn ports_of_old_file(&self) -> Read<usize> {
        let first = &self.network[0];
        if let Some(known) = self.known {
            if known > MOST_PORTS {
                let text = format!("{known} ports are too many; {MOST_PORTS} are possible");
                return Err(self.wrong_line(first[0].line, text, "the data begin here"));
            }
            return Ok(known);
        }
        match first.len() {
            3 => Ok(1),
            // Three ports begin with seven numbers, and four or more with nine too,
            // but then the next line has eight.
            9 if self.network.get(1).is_none_or(|next| matches!(next.len(), 9 | 5)) => Ok(2),
            _ => {
                let text = "the number of ports is not known";
                Err(self.wrong_line(first[0].line, text, "the data begin here").help(
                    "older files say it only by the ending of their name, such as `.s3p`; give it",
                ))
            }
        }
    }

    fn check_head(&self, ports: usize) -> Read<()> {
        let data = self.network[0][0].line;
        let missing = |name: &str| {
            self.wrong_line(data, format!("`[{name}]` is missing"), "the data begin here")
        };
        if ports == 2 && self.across_first.is_none() {
            return Err(missing("Two-Port Data Order"));
        }
        if self.count.is_none() {
            return Err(missing("Number of Frequencies"));
        }
        if self.referenced && self.references.len() != ports {
            let line = self.references.last().map_or(data, |own| own.1);
            let text = format!("{ports} ports have {} references", self.references.len());
            return Err(self.wrong_line(line, text, "the last reference"));
        }
        match (self.noise_count, self.noise.first()) {
            (Some(_), _) if ports != 2 => {
                let text = "only a network with two ports has noise parameters";
                Err(self.wrong_line(data, text, "the data begin here"))
            }
            (Some((_, line)), None) => {
                Err(self.wrong_line(line, "the file has no noise data", "says that there are some"))
            }
            (None, Some(first)) => Err(self.wrong_line(
                first[0].line,
                "`[Number of Noise Frequencies]` is missing",
                "the noise data begin here",
            )),
            _ => Ok(()),
        }
    }

    /// The frequency in Hz. The digits are those that the number would have with
    /// another power of ten, so units do not change them.
    fn frequency(&self, word: Word<'_>, unit: FrequencyUnit) -> Read<f64> {
        let value = self.number(word)?;
        if value < 0.0 {
            return Err(self.wrong(word, format!("{value} is not a frequency"), "below zero"));
        }
        let own = word.text.to_ascii_lowercase();
        let (digits, power) = own.split_once('e').unwrap_or((&own, "0"));
        let power: i32 = power.parse().unwrap_or(0);
        let moved = format!("{digits}e{}", power.saturating_add(unit.power()));
        let value = moved.parse::<f64>().ok().filter(|own| own.is_finite());
        value.ok_or_else(|| self.wrong(word, "the frequency is too high", "here"))
    }

    fn rises(&self, word: Word<'_>, last: Option<&f64>, now: f64) -> Read<()> {
        if last.is_some_and(|last| *last >= now) {
            let text = "the frequencies do not rise";
            return Err(self.wrong(word, text, "is not above the one before"));
        }
        Ok(())
    }

    /// The matrix from the numbers behind a frequency.
    fn matrix(
        &self,
        list: &[Word<'_>],
        ports: usize,
        options: Options,
        across_first: bool,
    ) -> Read<Matrix> {
        let mut own = Matrix::zeros(ports, ports);
        let mut pairs = list.as_chunks::<2>().0.iter();
        for i in 0..ports {
            let columns = match self.shape {
                Shape::Full => 0..ports,
                Shape::Lower => 0..i + 1,
                Shape::Upper => i..ports,
            };
            for j in columns {
                let Some(pair) = pairs.next() else { continue };
                let value = options.format.read(self.number(pair[0])?, self.number(pair[1])?);
                let turned = ports == 2 && self.shape == Shape::Full && !across_first;
                let (row, column) = if turned { (j, i) } else { (i, j) };
                let unit = match self.version {
                    Version::One => options.parameter.unit(row, column, options.resistance),
                    Version::Two => 1.0,
                };
                let value = value * unit;
                if !value.is_finite() {
                    return Err(self.wrong(pair[0], "the number is too large", "here"));
                }
                own[(row, column)] = value;
                if self.shape != Shape::Full {
                    own[(column, row)] = value;
                }
            }
        }
        Ok(own)
    }

    /// Reads the lines of version 1. What follows the network is noise.
    fn old_data(
        &self,
        mut lines: Vec<Vec<Word<'a>>>,
        ports: usize,
        options: Options,
    ) -> Read<(Data, Vec<Vec<Word<'a>>>)> {
        let wanted = 2 * ports * ports;
        let mut data = Data::default();
        let mut at = 0;
        while let Some(first) = lines.get(at) {
            let frequency = self.frequency(first[0], options.unit)?;
            // Noise begins where the frequency does not go on to rise.
            if ports == 2
                && first.len() == 5
                && data.frequencies.last().is_some_and(|last| frequency <= *last)
            {
                break;
            }
            self.rises(first[0], data.frequencies.last(), frequency)?;
            data.lines.push(first[0].line);
            let mut list: Vec<Word<'_>> = first[1..].to_vec();
            at += 1;
            // The lines of a matrix have an even count of numbers, and the line
            // with the next frequency an odd one.
            while list.len() < wanted {
                let Some(next) = lines.get(at).filter(|next| next.len() % 2 == 0) else {
                    let text = format!(
                        "{} numbers follow the frequency, but {ports} ports need {wanted}",
                        list.len()
                    );
                    let end = list.last().copied().unwrap_or(first[0]);
                    return Err(self.wrong(end, text, "the last of them"));
                };
                list.extend(next);
                at += 1;
            }
            if let Some(word) = list.get(wanted) {
                let text = format!("{ports} ports have {wanted} numbers for each frequency");
                return Err(self.wrong(*word, text, "is one too many"));
            }
            data.matrices.push(self.matrix(&list, ports, options, false)?);
            data.frequencies.push(frequency);
        }
        Ok((data, lines.split_off(at)))
    }

    /// Reads the numbers of version 2, where only their count matters.
    fn new_data(&self, lines: &[Vec<Word<'a>>], ports: usize, options: Options) -> Read<Data> {
        let each = match self.shape {
            Shape::Full => 2 * ports * ports + 1,
            _ => ports * (ports + 1) + 1,
        };
        let all: Vec<Word<'_>> = lines.iter().flatten().copied().collect();
        let count = self.count.map_or(0, |own| own.0);
        if count.checked_mul(each) != Some(all.len()) {
            let text = format!(
                "{count} frequencies with {each} numbers each were announced, and there are {} \
                 numbers",
                all.len()
            );
            let last = all[all.len() - 1];
            return Err(self.wrong(last, text, "the last number"));
        }
        let mut data = Data::default();
        for part in all.chunks_exact(each) {
            let frequency = self.frequency(part[0], options.unit)?;
            self.rises(part[0], data.frequencies.last(), frequency)?;
            data.lines.push(part[0].line);
            let across_first = self.across_first == Some(true);
            data.matrices.push(self.matrix(&part[1..], ports, options, across_first)?);
            data.frequencies.push(frequency);
        }
        Ok(data)
    }

    fn noise_data(
        &self,
        lines: &[Vec<Word<'a>>],
        options: Options,
        input: f64,
        highest: f64,
    ) -> Read<Vec<(f64, NoiseParameters)>> {
        let mut own: Vec<(f64, NoiseParameters)> = Vec::new();
        for line in lines {
            if line.len() != 5 {
                let text = format!("a line with noise has 5 numbers, and here are {}", line.len());
                return Err(self.wrong(line[0], text, "this line"));
            }
            let frequency = self.frequency(line[0], options.unit)?;
            self.rises(line[0], own.last().map(|own| &own.0), frequency)?;
            if own.is_empty() && frequency > highest {
                let text = "the noise begins above the highest frequency of the network";
                return Err(self.wrong(line[0], text, "is too high"));
            }
            let [figure, size, angle, resistance] = [1, 2, 3, 4].map(|k| self.number(line[k]));
            let (figure, size, angle, resistance) = (figure?, size?, angle?, resistance?);
            if figure < 0.0 {
                return Err(self.wrong(line[1], "a noise figure is not below 0 dB", "is below"));
            }
            if !(0.0..=1.0).contains(&size) {
                let text = "the best source must be a passive one";
                return Err(self.wrong(line[2], text, "must lie from 0 to 1"));
            }
            if resistance < 0.0 {
                return Err(self.wrong(
                    line[4],
                    "a noise resistance is not below zero",
                    "is below",
                ));
            }
            let unit = if self.version == Version::One { options.resistance } else { 1.0 };
            let minimum = libm::pow(10.0, figure / 10.0);
            if !(minimum.is_finite() && (resistance * unit).is_finite()) {
                return Err(self.wrong(line[1], "a number of the noise is too large", "this line"));
            }
            let best = if size == 0.0 { ZERO } else { polar(size, angle) };
            let reference = Complex::from(options.resistance);
            let parameters = NoiseParameters::new(minimum, best, resistance * unit, reference)
                .map_err(|error| error.at(&self.place(line[1].line, line[1].column), "here"))?;
            // The file knows no other reference than that of its options.
            own.push((frequency, parameters.renormalised(Complex::from(input))));
        }
        if let Some((count, line)) = self.noise_count
            && count != own.len()
        {
            let text = format!("{count} frequencies with noise were announced, not {}", own.len());
            return Err(self.wrong_line(line, text, "here"));
        }
        Ok(own)
    }
}
