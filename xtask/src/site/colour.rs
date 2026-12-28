//! Colours for source text: comments, strings, words of the language and
//! numbers. The classes are those of the field for models in `run/editor.js`.

use std::fmt::Write as _;

use super::escaped;

/// What a language looks like, as far as colours need it.
#[derive(Clone, Copy, Default)]
struct Look {
    /// What begins a comment up to the end of the line.
    comments: &'static [&'static str],
    /// What begins and ends a longer comment.
    long: Option<(&'static str, &'static str)>,
    /// What begins and ends a string, the longest first.
    strings: &'static [&'static str],
    /// Whether `'` can also follow a value, and `''` stands for one in a string.
    primes: bool,
    words: &'static str,
    /// Words that count only at the beginning of a line, unless `=` or `.` follows.
    first: &'static str,
    /// Words that count only before a parenthesis.
    calls: &'static str,
    /// What makes the word behind it one of the language, as in `#include`.
    mark: Option<char>,
}

const SCAPE: Look = Look {
    comments: &["%", "..."],
    long: None,
    strings: &["'", "\""],
    primes: true,
    words: "if elseif else end for let in when elsewhen true false inf pi",
    first: "component mechanism domain function enumeration import edition parameters variables \
            nodes inputs outputs components branches connections equations intermediates faults fault changes events \
            modecharts modes mode transitions entry annotations definitions bodies joints \
            constraints contacts ports sensors",
    calls: "der time assert connect delay tablelookup integ value edge initialevent",
    mark: None,
};

const VERILOG: Look = Look {
    comments: &["//"],
    long: Some(("/*", "*/")),
    strings: &["\""],
    primes: false,
    words: "module endmodule macromodule input output inout wire reg logic integer real realtime \
            time parameter localparam assign always initial begin end if else case casex casez \
            endcase default for while repeat forever posedge negedge or and not function \
            endfunction task endtask generate endgenerate genvar analog electrical thermal \
            branch ground discipline enddiscipline nature endnature primitive endprimitive table \
            endtable wreal exclude from inf signed connectrules endconnectrules connectmodule",
    first: "",
    calls: "ddt idt V I Temp Pwr cross transition above timer limexp white_noise flicker_noise",
    mark: Some('`'),
};

const RUST: Look = Look {
    comments: &["//"],
    long: Some(("/*", "*/")),
    strings: &["\""],
    primes: false,
    words: "as break const continue else enum false fn for if impl in let loop match mod move mut \
            pub ref return self Self static struct trait true type unsafe use where while",
    first: "",
    calls: "",
    mark: None,
};

const PYTHON: Look = Look {
    comments: &["#"],
    long: None,
    strings: &["\"\"\"", "\"", "'"],
    primes: false,
    words: "and as assert break class continue def del elif else except False finally for from \
            global if import in is lambda None not or pass raise return True try while with yield",
    first: "",
    calls: "",
    mark: Some('@'),
};

const C: Look = Look {
    comments: &["//"],
    long: Some(("/*", "*/")),
    strings: &["\"", "'"],
    primes: false,
    words: "auto bool break case catch char class const constexpr continue default do double else \
            enum extern false float for if int long namespace new NULL nullptr private public \
            return short signed sizeof static struct switch template this throw true try typedef \
            typename union unsigned using virtual void volatile while",
    first: "",
    calls: "",
    mark: Some('#'),
};

const SHELL: Look = Look {
    comments: &["#"],
    long: None,
    strings: &["\"", "'"],
    primes: false,
    words: "if then else fi for do done while case esac in export set cd",
    first: "",
    calls: "",
    mark: None,
};

const LUA: Look = Look {
    comments: &["--"],
    long: Some(("--[[", "]]")),
    strings: &["\"", "'"],
    primes: false,
    words: "and break do else elseif end false for function goto if in local nil not or repeat \
            return then true until while",
    first: "",
    calls: "",
    mark: None,
};

const CMAKE: Look = Look {
    calls: "add_executable cmake_minimum_required find_package project target_link_libraries",
    words: "",
    ..SHELL
};
const TOML: Look = Look { words: "true false", ..SHELL };
const JSON: Look = Look {
    comments: &[],
    long: None,
    strings: &["\""],
    primes: false,
    words: "true false null",
    first: "",
    calls: "",
    mark: None,
};

/// The look of a language, or nothing if it has no colours.
fn look(language: &str) -> Option<Look> {
    Some(match language {
        // MATLAB is close enough for the few lines of it.
        "scape" | "ssc" | "matlab" => SCAPE,
        "verilog" => VERILOG,
        "rust" => RUST,
        "python" => PYTHON,
        "c" | "cpp" => C,
        "sh" | "console" => SHELL,
        "lua" => LUA,
        "cmake" => CMAKE,
        "toml" => TOML,
        "json" => JSON,
        _ => return None,
    })
}

/// Whether the names of a language are known here.
pub fn known(language: &str) -> bool {
    matches!(language, "" | "text" | "csv" | "spice" | "mermaid") || look(language).is_some()
}

/// A text as HTML with colours.
pub fn coloured(text: &str, language: &str) -> String {
    let Some(look) = look(language) else { return escaped(text) };
    if language != "console" {
        return Painter { look, text, at: 0, html: String::new() }.paint();
    }
    // Only what a person types has colours, and the rest is the answer.
    let mut html = String::new();
    let mut goes_on = false;
    for line in text.split_inclusive('\n') {
        match line.strip_prefix("$ ") {
            Some(typed) => {
                html.push_str("<span class=\"c\">$</span> ");
                html.push_str(&coloured(typed, "sh"));
            }
            None if goes_on => html.push_str(&coloured(line, "sh")),
            None => {
                html.push_str("<span class=\"o\">");
                html.push_str(&escaped(line));
                html.push_str("</span>");
            }
        }
        goes_on = (goes_on || line.starts_with("$ ")) && line.trim_end().ends_with('\\');
    }
    html
}

struct Painter<'t> {
    look: Look,
    text: &'t str,
    at: usize,
    html: String,
}

fn part_of_word(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

fn has(list: &str, word: &str) -> bool {
    list.split_whitespace().any(|own| own == word)
}

impl Painter<'_> {
    fn paint(mut self) -> String {
        while let Some(letter) = self.text[self.at..].chars().next() {
            let (kind, length) = self.next(letter);
            let own = escaped(&self.text[self.at..self.at + length]);
            if kind.is_empty() {
                self.html.push_str(&own);
            } else {
                let _ = write!(self.html, "<span class=\"{kind}\">{own}</span>");
            }
            self.at += length;
        }
        self.html
    }

    /// The kind and the length of the next part.
    fn next(&self, letter: char) -> (&'static str, usize) {
        let rest = &self.text[self.at..];
        let line = rest.find('\n').unwrap_or(rest.len());
        if let Some((open, close)) = self.look.long
            && rest.starts_with(open)
        {
            let end = rest[open.len()..].find(close);
            return ("c", end.map_or(rest.len(), |end| open.len() + end + close.len()));
        }
        if self.look.comments.iter().any(|own| rest.starts_with(own)) && !self.within_word(letter) {
            return ("c", line);
        }
        if let Some(length) = self.string(rest, line) {
            return ("s", length);
        }
        if letter.is_ascii_digit() && !self.after(part_of_word) {
            return ("n", number(rest));
        }
        if self.look.mark == Some(letter) {
            let word = rest[1..].find(|own| !part_of_word(own)).unwrap_or(rest.len() - 1);
            return (if word > 0 { "k" } else { "" }, 1 + word);
        }
        if part_of_word(letter) {
            let length = rest.find(|own| !part_of_word(own)).unwrap_or(rest.len());
            let kind = if self.counts(&rest[..length], &rest[length..]) { "k" } else { "" };
            return (kind, length);
        }
        ("", letter.len_utf8())
    }

    /// Whether `#` stands within a word of the shell, where it is no comment.
    fn within_word(&self, letter: char) -> bool {
        letter == '#' && self.after(|own| !own.is_whitespace())
    }

    fn after(&self, is: impl Fn(char) -> bool) -> bool {
        self.text[..self.at].chars().next_back().is_some_and(is)
    }

    fn string(&self, rest: &str, line: usize) -> Option<usize> {
        let mark = self.look.strings.iter().find(|own| rest.starts_with(**own))?;
        let value = |own| part_of_word(own) || matches!(own, ')' | ']' | '}' | '\'' | '.');
        if self.look.primes && *mark == "'" && self.after(value) {
            return None;
        }
        let long = mark.len() > 1;
        let mut place = mark.len();
        while let Some(letter) = rest[place..].chars().next() {
            if letter == '\n' && !long && !matches!(*mark, "\"") {
                return Some(line);
            }
            if letter == '\\' && !self.look.primes {
                let next = rest[place + 1..].chars().next().map_or(0, char::len_utf8);
                place += 1 + next;
            } else if rest[place..].starts_with(mark) {
                return Some(place + mark.len());
            } else {
                place += letter.len_utf8();
            }
        }
        Some(rest.len())
    }

    fn counts(&self, word: &str, behind: &str) -> bool {
        // Nor is a word of an option such as `--set`.
        if self.after(|own| own == '.') || self.text[..self.at].ends_with("--") {
            return false;
        }
        let next = behind.trim_start_matches(' ').chars().next();
        let before = self.text[..self.at].rsplit('\n').next().unwrap_or_default();
        has(self.look.words, word)
            || (has(self.look.calls, word) && next == Some('('))
            || (has(self.look.first, word)
                && before.trim().is_empty()
                && !matches!(next, Some('=' | '.')))
    }
}

/// The length of a number such as `1.5e-3` or `0x1f`.
fn number(text: &str) -> usize {
    let mut last = ' ';
    let end = text.char_indices().find(|(place, own)| {
        let sign = matches!(own, '+' | '-') && matches!(last, 'e' | 'E') && !text.starts_with("0x");
        // Two dots are a range, and a dot before a letter a field.
        let next = text[place + own.len_utf8()..].chars().next();
        let dot = *own == '.' && !next.is_some_and(|own| own == '.' || own.is_alphabetic());
        last = *own;
        !(sign || dot || part_of_word(*own))
    });
    end.map_or(text.len(), |(place, _)| place)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parts with a colour, as `k:component`.
    fn parts(text: &str, language: &str) -> Vec<String> {
        let html = coloured(text, language);
        let plain = html.split('<').map(|own| own.split_once('>').map_or(own, |(_, text)| text));
        let plain = plain.collect::<String>().replace("&lt;", "<").replace("&gt;", ">");
        assert_eq!(plain.replace("&quot;", "\"").replace("&amp;", "&"), text);
        let spans = html.split("<span class=\"").skip(1);
        spans.map(|own| own.split("</span>").next().unwrap().replacen("\">", ":", 1)).collect()
    }

    #[test]
    fn scape_has_the_colours_of_the_editor() {
        let text =
            "component a\n  parameters\n    R = {12.5, 'V'}; % It's R\n    mode = b';\n  end\nend";
        let found =
            ["k:component", "k:parameters", "n:12.5", "s:'V'", "c:% It's R", "k:end", "k:end"];
        assert_eq!(parts(text, "scape"), found);
        assert_eq!(parts("x.end == der(y) + der;", "scape"), ["k:der"]);
    }

    #[test]
    fn other_languages_have_their_comments_and_strings() {
        let c = "#include <a.h>\nint x = '\"'; /* a\nb */ // c";
        assert_eq!(parts(c, "c"), ["k:#include", "k:int", "s:'&quot;'", "c:/* a\nb */", "c:// c"]);
        let rust = "let x: &'a str = \"a\\\"b\"; 0..5";
        assert_eq!(parts(rust, "rust"), ["k:let", "s:&quot;a\\&quot;b&quot;", "n:0", "n:5"]);
        let python = "x = \"\"\"a\n'b\"\"\" # c\nreturn 1e-3";
        assert_eq!(
            parts(python, "python"),
            ["s:&quot;&quot;&quot;a\n'b&quot;&quot;&quot;", "c:# c", "k:return", "n:1e-3"]
        );
        assert_eq!(
            parts("`include \"a\"\nI(p) <+ I;", "verilog"),
            ["k:`include", "s:&quot;a&quot;", "k:I"]
        );
        assert_eq!(parts("--[[ a\n]] local x -- b", "lua"), ["c:--[[ a\n]]", "k:local", "c:-- b"]);
    }

    #[test]
    fn answers_of_programs_have_one_colour() {
        let text = "$ run a#b \\\n  \"x\" # c\nfor 1\n";
        let found = ["c:$", "s:&quot;x&quot;", "c:# c", "o:for 1\n"];
        assert_eq!(parts(text, "console"), found);
        assert_eq!(parts("run --set \"a=1\"", "sh"), ["s:&quot;a=1&quot;"]);
        assert_eq!(coloured("a < b", "text"), "a &lt; b");
        assert!(known("text") && !known("cobol"));
    }

    #[test]
    fn unfinished_texts_end() {
        for text in ["'", "\"", "\"\\", "/*", "%", "1e", "`", "é'", "1."] {
            for language in ["scape", "c", "python", "verilog", "lua", "console"] {
                parts(text, language);
            }
        }
    }
}
