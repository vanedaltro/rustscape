//! Random source text from a seed, for the property tests and for fuzzing.

/// Pieces of source text, chosen so that random sequences reach every rule.
pub const PIECES: [&str; 91] = [
    "component",
    "domain",
    "function",
    "enumeration",
    "classdef",
    "import",
    "edition",
    "setup",
    "definitions",
    "parameters",
    "variables",
    "inputs",
    "outputs",
    "nodes",
    "components",
    "intermediates",
    "branches",
    "connections",
    "equations",
    "events",
    "modecharts",
    "modechart",
    "modes",
    "mode",
    "transitions",
    "initial",
    "entry",
    "annotations",
    "methods",
    "end",
    "end",
    "end",
    "if",
    "elseif",
    "else",
    "for",
    "let",
    "in",
    "when",
    "elsewhen",
    "while",
    ".if",
    ".elseif",
    ".else",
    ".end",
    "connect",
    "assert",
    "a",
    "b.c",
    "x1",
    "2026",
    "1.5",
    "1.",
    ".5e3",
    "2x",
    "'text'",
    "\"text\"",
    "'",
    "\"",
    "(",
    ")",
    "[",
    "]",
    "{",
    "}",
    ",",
    ";",
    ":",
    ".",
    "=",
    "==",
    "~",
    "~=",
    "<",
    "->",
    "+",
    "-",
    "*",
    ".*",
    "^",
    ".^",
    "&&",
    "|",
    "@",
    "!",
    "% note\n",
    "\n%{\n",
    "\n%}\n",
    "...\n",
    "\n",
    " ",
];

/// A small random number generator (`SplitMix64`).
pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    /// A number below a limit, which must not be zero.
    pub fn below(&mut self, limit: usize) -> usize {
        usize::try_from(self.next() % limit as u64).unwrap()
    }

    pub fn pick<'t>(&mut self, choices: &[&'t str]) -> &'t str {
        choices[self.below(choices.len())]
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

/// Changes, removes and moves parts of a text.
pub fn mutate(random: &mut Random, text: &str, other: &str) -> String {
    let mut text = text.to_owned();
    for _ in 0..=random.below(6) {
        let start = text.floor_char_boundary(random.below(text.len() + 1));
        let limit = if random.chance(10) { 400 } else { 12 };
        let length = random.below(limit);
        let end = text.floor_char_boundary((start + length).min(text.len())).max(start);
        let inserted = match random.below(4) {
            0 => String::new(),
            1 => {
                let from = other.floor_char_boundary(random.below(other.len() + 1));
                let to = other.floor_char_boundary((from + random.below(200)).min(other.len()));
                other[from..to.max(from)].to_owned()
            }
            2 => char::from_u32(u32::try_from(random.below(0x3000)).unwrap())
                .map_or_else(String::new, String::from),
            _ => random.pick(&PIECES).to_owned(),
        };
        text.replace_range(start..end, &inserted);
    }
    text
}

/// Where an expression is written, which decides what white space means.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Statement,
    Parentheses,
    Array,
}

/// White space that means the same as a single space.
fn gap(random: &mut Random, place: Place) -> &'static str {
    match (random.below(24), place) {
        (0, _) => " ... % text\n  ",
        (1, _) => "\t",
        (2, Place::Parentheses) => "\n",
        (3, Place::Parentheses) => " % note, 'open\n\n ",
        (4..12, _) => "  ",
        _ => " ",
    }
}

/// White space that may also be left out.
fn maybe_gap(random: &mut Random, place: Place) -> &'static str {
    if random.chance(50) { "" } else { gap(random, place) }
}

fn separator(random: &mut Random) -> &'static str {
    random.pick(&[";", ",", "\n", " ; ", ";\n", " % note\n", "\n\n\n  "])
}

fn list(random: &mut Random, depth: usize) -> String {
    let count = 1 + random.below(3);
    let items: Vec<_> = (0..count).map(|_| expression(random, depth, Place::Statement)).collect();
    items.join(separator(random))
}

fn array(random: &mut Random, depth: usize) -> String {
    let mut text = random.pick(&["[", "[ ", "[\n"]).to_owned();
    for _ in 0..random.below(5) {
        text += &expression(random, depth, Place::Array);
        text += random.pick(&[" ", ", ", ",", "; ", ";\n", "\n", " % note\n", " ...\n"]);
    }
    text + "]"
}

fn arguments(random: &mut Random, depth: usize) -> String {
    let items: Vec<_> = (0..random.below(4))
        .map(|_| match random.below(6) {
            0 => ":".to_owned(),
            1 => format!("a.b{}= {}", gap(random, Place::Parentheses), {
                expression(random, depth, Place::Parentheses)
            }),
            2 => "end-1".to_owned(),
            _ => expression(random, depth, Place::Parentheses),
        })
        .collect();
    format!("({})", items.join(","))
}

fn conditional(random: &mut Random, depth: usize) -> String {
    let dot = if random.chance(30) { "." } else { "" };
    let mut parts = Vec::new();
    for word in ["if", "elseif"].into_iter().take(1 + random.below(2)) {
        let condition = expression(random, depth, Place::Statement);
        let before = separator(random);
        parts.push(format!("{dot}{word} {condition}{before}{}", list(random, depth)));
        parts.push(separator(random).to_owned());
    }
    parts.push(format!("{dot}else {}", list(random, depth)));
    parts.concat() + separator(random) + dot + "end"
}

/// A valid expression.
fn expression(random: &mut Random, depth: usize, place: Place) -> String {
    if depth == 0 {
        let leaves = ["a", "b1", "c_d", "7", "0.5", ".25", "1e3", "2.", "'t''x'", "\"q\"", "pi"];
        return random.pick(&leaves).to_owned();
    }
    let depth = depth - 1;
    match random.below(12) {
        0..=3 => {
            let operators = [
                "+", "-", "*", "/", "\\", "^", ".*", "./", ".\\", ".^", "==", "~=", "<", "<=", ">",
                ">=", "&", "&&", "|", "||", ":",
            ];
            let operator = random.pick(&operators);
            let left = expression(random, depth, place);
            let right = expression(random, depth, place);
            // `2.` directly before an operator with a dot reads otherwise.
            let space = if left.ends_with('.') { " " } else { maybe_gap(random, place) };
            format!("{left}{space}{operator}{}{right}", maybe_gap(random, place))
        }
        4 => format!("{}{}", random.pick(&["-", "+", "~", "- ", "~~", "-+"]), {
            expression(random, depth, place)
        }),
        5 => format!(
            "({}{})",
            maybe_gap(random, Place::Parentheses),
            expression(random, depth, Place::Parentheses)
        ),
        6 => array(random, depth),
        7 => {
            let names = [
                "f",
                "f",
                "edge",
                "delay",
                "integ",
                "tablelookup",
                "scatteredlookup",
                "repmat",
                "size",
                "max",
                "der",
                "nozc",
            ];
            format!("{}{}", random.pick(&names), arguments(random, depth))
        }
        8 => format!("a.b{}.c", arguments(random, depth)),
        9 => conditional(random, depth),
        10 => format!("(a{}){}", arguments(random, depth), random.pick(&["'", ".'", "'^2", "''"])),
        _ => format!("{{{}, 'm'}}", expression(random, depth, Place::Array)),
    }
}

/// A valid file whose white space is irregular.
pub fn valid_file(random: &mut Random) -> String {
    let mut text = random.pick(&["", "% note\n", "\n\n", "import a.b.*;\n"]).to_owned();
    text += random.pick(&["component x\n", "component(Hidden=true)x<y( z=1 )% note\n"]);
    for _ in 0..random.below(5) {
        let depth = 1 + random.below(4);
        let space = random.pick(&["", " ", "\t", "        "]);
        let value = expression(random, depth, Place::Statement);
        text += space;
        let section = match random.below(9) {
            0 => format!("parameters (Access=private)\n{space}p={value}; % P\n{space}q(i)=1\nend"),
            1 => format!("equations\n{space}x==({value});assert(a, 'b' );\n\n\nend % note"),
            2 => format!(
                "equations;if {value}\nx == 1;else let k={value}\nin x==[{space}k];end\n{space}end end"
            ),
            3 => format!("events\nwhen edge(a)\nx={value}\nelsewhen b,x=2;end\nend"),
            6 => format!(
                "variables (Event=true)\nx={value}; q=2\nend\nequations\nassert({value})\nend"
            ),
            7 => format!(
                "modecharts\nc=modechart\nmodes\nmode A\nequations\nx==({value})\nend\nend\nmode B\n\
                 entry\nx=({value})\nend\nend\nend\ntransitions\nA->B:({value})\nend\nend\nend"
            ),
            8 => {
                format!(
                    "nodes\nn=repmat(a.b,2,1)\nend\nconnections\nconnect([n.p,({value})],*)\nend"
                )
            }
            4 => "branches\ni:p.i->*;\n%{\n any thing\n%}\nend".to_owned(),
            _ => format!("annotations\n{space}[a,b]:Side=left;Icon='x'\nend"),
        };
        text += &section;
        text += random.pick(&["\n", ";\n", "\n\n\n", "\n% note\n"]);
    }
    text + "end" + random.pick(&["", "\n", " % note", "\n\n"])
}

/// Text of any kind, valid or not.
pub fn any_text(random: &mut Random, corpus: &[String]) -> String {
    match random.below(10) {
        0 => {
            let bytes: Vec<u8> =
                (0..random.below(300)).map(|_| random.next().to_le_bytes()[0]).collect();
            String::from_utf8_lossy(&bytes).into_owned()
        }
        1..=3 => (0..random.below(120))
            .flat_map(|_| [random.pick(&PIECES), random.pick(&["", " ", " ", "\n"])])
            .collect(),
        4 => {
            let text = valid_file(random);
            let other = &corpus[random.below(corpus.len())];
            mutate(random, &text, other)
        }
        _ => {
            let text = &corpus[random.below(corpus.len())];
            let other = &corpus[random.below(corpus.len())];
            mutate(random, text, other)
        }
    }
}
