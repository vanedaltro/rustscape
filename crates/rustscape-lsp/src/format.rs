//! The layout of programs in Verilog-A.
//!
//! Only the white space at the beginning and end of lines changes, so that a
//! program keeps its meaning and its alignment. Directives and the inside of
//! comments and macros stay as they are.

use rustscape::verilog::syntax::SyntaxTree;
use rustscape::verilog::{self, FileId, Token, TokenKind};

/// Spaces for each level.
const INDENT: usize = 4;

/// Words after which the next lines are further inside.
const OPENING: [&str; 12] = [
    "module",
    "macromodule",
    "connectmodule",
    "nature",
    "discipline",
    "paramset",
    "function",
    "generate",
    "begin",
    "case",
    "casex",
    "casez",
];

const CLOSING: [&str; 9] = [
    "endmodule",
    "endnature",
    "enddiscipline",
    "endparamset",
    "endfunction",
    "endgenerate",
    "endcase",
    "end",
    "join",
];

/// What the layout of the next line depends on.
#[derive(Default)]
struct State {
    /// The blocks that are open, and whether each still has its head to come.
    depth: usize,
    /// Brackets that are open.
    brackets: usize,
    /// The statement goes on: nothing has ended it yet.
    goes_on: bool,
    /// Within the head of a case, whose bracket ends it.
    in_case: bool,
    /// Within a name after `begin :`.
    in_label: bool,
}

/// The text of a program in a uniform layout, or `None` if it has mistakes in
/// its grammar, so that its structure is not certain.
#[must_use]
pub fn format(text: &str) -> Option<String> {
    let program = verilog::Project::new().source("text", text).parse();
    let tree = program.syntax();
    let file = tree.sources().ids().find(|id| tree.sources().name(*id) == "text")?;
    // Files that are included are not known here, and matter little.
    let is_grave = |code: Option<&str>| {
        !matches!(code, Some("unknown-file" | "unknown-macro" | "unreadable-file"))
    };
    if program.syntax_messages().iter().any(|message| {
        message.severity == rustscape::Severity::Error && is_grave(message.code.as_deref())
    }) {
        return None;
    }
    let new = layout(tree, file);
    (words(text) == words(&new)).then_some(new)
}

/// Everything but white space.
fn words(text: &str) -> String {
    text.chars().filter(|sign| !sign.is_whitespace()).collect()
}

fn layout(tree: &SyntaxTree, file: FileId) -> String {
    let sources = tree.sources();
    let own = tree.tokens().iter().filter(|token| !token.replaced && token.span.file == file);
    let tokens: Vec<&Token> = own.collect();
    let mut state = State::default();
    let mut result = String::new();
    let mut at_start = true;
    let mut blank = String::new();
    for token in tokens {
        let text = sources.text(token.span);
        if token.kind == TokenKind::Space {
            for sign in text.chars() {
                if sign == '\n' {
                    // Without the white space at the end of the line.
                    result.push('\n');
                    blank.clear();
                    at_start = true;
                } else if sign != '\r' {
                    blank.push(sign);
                }
            }
            continue;
        }
        let keeps = matches!(token.kind, TokenKind::Directive | TokenKind::Skipped);
        if at_start && !keeps {
            result.push_str(&" ".repeat(INDENT * state.level(token.kind, text)));
        } else {
            result.push_str(&blank);
        }
        blank.clear();
        at_start = false;
        result.push_str(text);
        if text.ends_with('\n') {
            at_start = true;
        }
        if !matches!(token.kind, TokenKind::Comment) && !keeps {
            state.after(token.kind, text);
        }
    }
    result
}

impl State {
    /// How far inside a line is that begins with a token.
    fn level(&self, kind: TokenKind, text: &str) -> usize {
        let mut depth = self.depth;
        let mut goes_on = self.goes_on;
        if kind == TokenKind::Keyword && CLOSING.contains(&text) {
            depth = depth.saturating_sub(1);
            goes_on = false;
        }
        if text == "begin" {
            goes_on = false;
        }
        let brackets = match text {
            ")" | "]" | "}" => self.brackets.saturating_sub(1),
            _ => self.brackets,
        };
        depth + if brackets > 0 { 1 } else { usize::from(goes_on && self.brackets == 0) }
    }

    fn after(&mut self, kind: TokenKind, text: &str) {
        let was_label = std::mem::take(&mut self.in_label);
        match text {
            "(" | "[" | "{" | "'{" | "(*" => self.brackets += 1,
            ")" | "]" | "}" | "*)" => {
                self.brackets = self.brackets.saturating_sub(1);
                // Attributes stand before a declaration, and the head of a case
                // before its items.
                let ends = text == "*)" || std::mem::take(&mut self.in_case);
                self.goes_on = self.brackets > 0 || !ends;
            }
            ";" if self.brackets == 0 => self.goes_on = false,
            ":" if was_label => self.in_label = true,
            _ if kind == TokenKind::Keyword && CLOSING.contains(&text) => {
                self.depth = self.depth.saturating_sub(1);
                self.goes_on = false;
            }
            _ if kind == TokenKind::Keyword && OPENING.contains(&text) => {
                self.depth += 1;
                self.in_case = text.starts_with("case");
                self.in_label = text == "begin";
                self.goes_on = !matches!(text, "begin" | "generate");
                if self.goes_on {
                    // Its head can take several lines, which are inside anyway.
                    self.goes_on = false;
                }
            }
            // The name of a block after a colon.
            _ if was_label => {}
            _ => self.goes_on = true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UGLY: &str = "`include \"disciplines.vams\"   
module part(p,
n);
  inout p, n;
 electrical p, n;
(* desc = \"a\" *)
   parameter real r = 1;
real x;

      // the behaviour
analog begin : main
if (V(p, n) > 0)
x = 1;
      else begin
x = 2 *
r;
   end
case (x)
1: x = 3;
endcase
   I(p, n) <+ V(p, n)/r;
end
endmodule
";

    const NEAT: &str = "`include \"disciplines.vams\"
module part(p,
        n);
    inout p, n;
    electrical p, n;
    (* desc = \"a\" *)
    parameter real r = 1;
    real x;

    // the behaviour
    analog begin : main
        if (V(p, n) > 0)
            x = 1;
        else begin
            x = 2 *
                r;
        end
        case (x)
            1: x = 3;
        endcase
        I(p, n) <+ V(p, n)/r;
    end
endmodule
";

    #[test]
    fn changes_only_the_beginning_and_end_of_lines() {
        assert_eq!(format(UGLY).as_deref(), Some(NEAT));
        assert_eq!(format(NEAT).as_deref(), Some(NEAT));
    }

    #[test]
    fn keeps_directives_and_comments() {
        let text = "/* a\n b\n   c */\n  `define A(x) \\\n   (x + \\\n  1)\nmodule m;\nendmodule\n";
        assert_eq!(format(text).as_deref(), Some(text));
    }

    #[test]
    fn refuses_damaged_programs() {
        assert_eq!(format("module m;\n  real ;\n"), None);
    }
}
