//! The reserved words of the editions of the language.

use std::collections::HashMap;
use std::sync::OnceLock;

/// An edition whose reserved words can be selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Edition {
    Verilog1995,
    /// Edition 2001 without the words for configurations.
    Verilog2001WithoutConfigurations,
    Verilog2001,
    Verilog2005,
    Ams23,
    Ams2023,
}

/// The names of the editions in a directive.
pub(super) const EDITIONS: [(&str, Edition); 6] = [
    ("1364-1995", Edition::Verilog1995),
    ("1364-2001-noconfig", Edition::Verilog2001WithoutConfigurations),
    ("1364-2001", Edition::Verilog2001),
    ("1364-2005", Edition::Verilog2005),
    ("VAMS-2.3", Edition::Ams23),
    ("VAMS-2023", Edition::Ams2023),
];

const VERILOG_1995: &str = "always and assign begin buf bufif0 bufif1 case casex casez cmos \
    deassign default defparam disable edge else end endcase endfunction endmodule endprimitive \
    endspecify endtable endtask event for force forever fork function highz0 highz1 if ifnone \
    initial inout input integer join large macromodule medium module nand negedge nmos nor not \
    notif0 notif1 or output parameter pmos posedge primitive pull0 pull1 pulldown pullup rcmos \
    real realtime reg release repeat rnmos rpmos rtran rtranif0 rtranif1 scalared small specify \
    specparam strong0 strong1 supply0 supply1 table task time tran tranif0 tranif1 tri tri0 tri1 \
    triand trior trireg vectored wait wand weak0 weak1 while wire wor xnor xor";

const CONFIGURATIONS: &str =
    " cell config design endconfig incdir include instance liblist library use";

const VERILOG_2001: &str = "automatic endgenerate generate genvar localparam noshowcancelled \
    pulsestyle_ondetect pulsestyle_onevent showcancelled signed unsigned";

const VERILOG_2005: &str = "uwire";

const AMS_23: &str = "above abs absdelay abstol access acos acosh ac_stim aliasparam analog \
    analysis asin asinh atan atan2 atanh branch ceil connect connectmodule connectrules \
    continuous cos cosh cross ddt ddt_nature ddx discipline discrete domain driver_update \
    endconnectrules enddiscipline endnature endparamset exclude exp final_step flicker_noise \
    floor flow from ground hypot idt idtmod idt_nature inf initial_step laplace_nd laplace_np \
    laplace_zd laplace_zp last_crossing limexp ln log max merged min nature noise_table paramset \
    potential pow resolveto sin sinh slew split sqrt string tan tanh timer transition units \
    white_noise wreal zi_nd zi_np zi_zd zi_zp";

const AMS_2023: &str = "absdelta break continue expm1 ln1p noise_table_log return";

/// Whether an edition reserves a word.
pub(crate) fn is_keyword(word: &str, edition: Edition) -> bool {
    static WORDS: OnceLock<HashMap<&str, Edition>> = OnceLock::new();
    let words = WORDS.get_or_init(|| {
        let lists = [
            (VERILOG_1995, Edition::Verilog1995),
            (VERILOG_2001, Edition::Verilog2001WithoutConfigurations),
            (CONFIGURATIONS, Edition::Verilog2001),
            (VERILOG_2005, Edition::Verilog2005),
            (AMS_23, Edition::Ams23),
            (AMS_2023, Edition::Ams2023),
        ];
        let entries = lists
            .into_iter()
            .flat_map(|(list, first)| list.split_whitespace().map(move |word| (word, first)));
        entries.collect()
    });
    words.get(word).is_some_and(|first| edition >= *first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editions_reserve_more_and_more() {
        for (word, first) in [
            ("module", 0),
            ("signed", 1),
            ("config", 2),
            ("uwire", 3),
            ("sin", 4),
            ("abstol", 4),
            ("break", 5),
            ("units", 4),
        ] {
            for (index, (_, edition)) in EDITIONS.iter().enumerate() {
                assert_eq!(is_keyword(word, *edition), index >= first, "{word} in {edition:?}");
            }
        }
        for word in ["", "mod", "odule", "logic", "resistor", "cmo s"] {
            assert!(!is_keyword(word, Edition::Ams2023), "{word}");
        }
    }
}
