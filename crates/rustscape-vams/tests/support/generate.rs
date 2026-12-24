//! Random programs from a seed, for the property tests and for fuzzing.

/// Pieces of source text that reach the rules of the grammar.
const PIECES: &str = "module|endmodule|macromodule|paramset|endparamset|nature|endnature|discipline\
    |enddiscipline|primitive|connectrules|config|parameter|localparam|aliasparam|specparam|real\
    |integer|string|genvar|event|reg|wire|time|input|output|inout|electrical|ground|branch|analog\
    |analog initial|analog function|endfunction|function|task|initial|always|assign|begin|end\
    |begin : b|if|else|case|endcase|default|for|while|repeat|generate|endgenerate|defparam|from\
    |exclude|inf|disable|return|break|continue|wait|fork|join|forever|a|b.c|x[1]|$root.a|\\e! |V|I\
    |V(a)|I(a, b)|I(<a>)|ddt|idt(|transition(|laplace_nd(|ddx(|cross(|timer(|initial_step|or\
    |posedge|$display|$limit(|$table_model(|$mfactor|$nothing|1|2.5|3k|1e|'h|8'hFx|'sd3|1.|.5\
    |\"text\"|\"|(|)|[|]|{|}|'{|(*|*)|,|;|:|.|#|#(|@|@(|=|==|===|<=|<+|<|->|+|+:|-|*|**|/|%|&&|&\
    |!|~|~&|^|^~|?|>>|>>>|`define M(x) x|`M(|`M|`ifdef M|`ifndef M|`else|`elsif M|`endif|`undef M\
    |`include \"disciplines.vams\"|`include \"constants.vams\"|`resetall|`line 3 \"f\" 1\
    |`default_discipline electrical|`timescale 1n/1p|`M_PI|``|`\"|\\\n|\n|// c\n|/*|*/| ";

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

    fn piece(&mut self) -> &'static str {
        let count = PIECES.split('|').count();
        PIECES.split('|').nth(self.below(count)).unwrap()
    }
}

/// Whether the grammar permits a program.
fn is_grammatical(text: &str) -> bool {
    let program = rustscape_vams::Project::new().source("input.va", text).parse();
    program.syntax_messages().iter().all(|m| m.severity != rustscape_ir::Severity::Error)
}

/// Changes, removes and moves parts of a text without regard to its words.
fn mutate(random: &mut Random, text: &mut String, other: &str) {
    let start = text.floor_char_boundary(random.below(text.len() + 1));
    let limit = if random.below(10) == 0 { 400 } else { 12 };
    let end = text.floor_char_boundary((start + random.below(limit)).min(text.len())).max(start);
    let inserted = match random.below(4) {
        0 => String::new(),
        1 => {
            let from = other.floor_char_boundary(random.below(other.len() + 1));
            let to = other.floor_char_boundary((from + random.below(200)).min(other.len()));
            other[from..to.max(from)].to_owned()
        }
        2 => char::from_u32(u32::try_from(random.below(0x3000)).unwrap())
            .map_or_else(String::new, String::from),
        _ => random.piece().to_owned(),
    };
    text.replace_range(start..end, &inserted);
}

/// The words, numbers and signs of a text, with their places.
fn words(text: &str) -> Vec<(usize, &str)> {
    let kind = |c: char| if c.is_alphanumeric() || "_$`".contains(c) { ' ' } else { c };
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

/// Puts a word of one text in the place of a word of the same kind in another.
fn exchange(random: &mut Random, text: &mut String, other: &str) {
    let (old, new) = (words(text), words(other));
    if old.is_empty() || new.is_empty() {
        return;
    }
    let (at, word) = old[random.below(old.len())];
    let kind = |word: &str| {
        let first = word.chars().next().unwrap_or(' ');
        (first.is_ascii_digit(), first.is_alphabetic())
    };
    let fitting: Vec<_> = new.iter().filter(|(_, new)| kind(new) == kind(word)).collect();
    if !fitting.is_empty() {
        let range = at..at + word.len();
        let new = fitting[random.below(fitting.len())].1.to_owned();
        text.replace_range(range, &new);
    }
}

/// Repeats, removes or moves whole lines, which often leaves a valid program.
fn shuffle(random: &mut Random, text: &mut String, other: &str) {
    let mut lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return;
    }
    let (at, from) = (random.below(lines.len()), random.below(lines.len()));
    match random.below(4) {
        0 => drop(lines.remove(at)),
        1 => lines.insert(at, lines[from]),
        2 => lines.swap(at, from),
        _ => {
            let new: Vec<&str> = other.lines().collect();
            if !new.is_empty() {
                lines.insert(at, new[random.below(new.len())]);
            }
        }
    }
    *text = lines.join("\n");
}

/// A changed program of the corpus, or random pieces. Most changes that break
/// the grammar are taken back, since the program would get no further.
pub fn any_text(random: &mut Random, corpus: &[String]) -> String {
    if random.below(8) == 0 {
        let count = random.below(120);
        let start =
            if random.below(2) == 0 { "`include \"disciplines.vams\"\nmodule a;" } else { "" };
        return (0..count).fold(start.to_owned(), |text, _| text + " " + random.piece());
    }
    let mut text = corpus[random.below(corpus.len())].clone();
    let way = random.below(4);
    let strict = random.below(4) != 0;
    for _ in 0..=random.below(12) {
        let other = &corpus[random.below(corpus.len())];
        let mut changed = text.clone();
        match if way == 3 { random.below(3) } else { way } {
            0 => mutate(random, &mut changed, other),
            1 => exchange(random, &mut changed, other),
            _ => shuffle(random, &mut changed, other),
        }
        if !strict || is_grammatical(&changed) {
            text = changed;
        }
    }
    text
}
