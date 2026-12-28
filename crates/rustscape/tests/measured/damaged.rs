//! Tables that are damaged, and bytes that are no tables.

use std::fmt::Write;

use rustscape::session::{MeasuredTable, TableReading};

use crate::tables::read;

fn refusal(bytes: &[u8]) -> String {
    let error = MeasuredTable::read("data.csv", bytes, &TableReading::default()).unwrap_err();
    assert_eq!(error.code(), "unreadable-table");
    format!("{} {}", error.message(), error.help().unwrap_or_default())
}

#[test]
fn what_is_no_table_is_refused_with_a_reason() {
    for (bytes, part) in [
        (&b""[..], "`data.csv`: the file is empty"),
        (b"\n \n", "is empty"),
        (b"PK\x03\x04", "spreadsheet"),
        (b"t,x\n0,\x001\n", "line 2 has a zero byte"),
        (b"\xff\xfe1", "damaged"),
        (b"hello\nworld\n", "two columns of numbers"),
        (b"1\n2\n3\n", "two columns of numbers"),
        (b"t,x\n", "two columns of numbers"),
        (b"a,b\nc,d\n", "two columns of numbers"),
        (b"12:00:01,12:00:02\n12:00:03,12:00:04\n", "two columns of numbers"),
    ] {
        let text = refusal(bytes);
        assert!(text.contains(part), "{text}");
    }
    let wide = ",".repeat(20_000);
    assert!(refusal(wide.as_bytes()).contains("more than 10000 columns"));
}

#[test]
fn damaged_lines_are_named_and_left_out() {
    let text = "t,x,y\n0,1,1\n1,oops,2\n2,3,3,4\n3,4\nt,x,y\n5,6,5\n6,,6\n7,8,7\n8,9";
    let own = read(text, &[]);
    let messages: Vec<&str> = own.notes.iter().map(|own| &*own.message).collect();
    let expected = [
        "line 4 was left out: it has 4 values instead of 3",
        "line 6 was left out: it has no numbers where the others have them",
        "line 10 was left out: the file ends within it",
        "line 5 has 2 values instead of 3",
        "`oops` in line 3 is not a number, so column `x` has no value there",
    ];
    assert_eq!(messages, expected);
    assert_eq!(own.lines, [2, 3, 5, 7, 8, 9]);
    let x = &own.columns[1];
    assert_eq!((x.missing, x.unreadable), (1, 1));
    let (origin, _) = &own.notes[4].labels[0];
    assert_eq!(origin.to_string(), "data.csv:3:3");

    // A quote that is never closed takes the rest with it.
    let own = read("t,x\n0,1\n1,2\n2,\"3\n3,4\n", &[]);
    assert_eq!(own.lines, [2, 3]);
    assert!(own.notes[0].message.contains("a quote does not end"), "{:?}", own.notes);

    // Many mistakes are counted.
    let mut text = "t,x\n".to_owned();
    for k in 0..100 {
        writeln!(text, "{k},{}", if k % 3 == 0 { "?!" } else { "1" }).unwrap();
    }
    let own = read(&text, &[]);
    assert_eq!((own.columns[1].unreadable, own.notes.len()), (34, 6));
    assert_eq!(own.notes[5].message, "29 more cells cannot be read");
}

#[test]
fn names_that_do_not_fit_are_no_names() {
    // Commas for decimals and between columns.
    let own = read("t,x\n0,5,1,5\n1,5,2,5\n", &[]);
    assert_eq!((own.columns.len(), own.names_line), (4, None));
    let note = &own.notes[0];
    assert!(note.message.contains("line 1 has 2 parts, but the rows have 4 columns"), "{note}");
    assert!(note.help.as_ref().unwrap().contains("decimal commas"));
}

/// Numbers that depend only on the last ones.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(sides).unwrap()).unwrap()
    }
}

const SEEDS: [&[u8]; 9] = [
    b"time [s],x [m]\n0,0.5\n1,1.5\n2,2.5\n",
    b"sep=;\r\nt (s);x (\xb0C);n\r\n0,5;1.234,5;a\r\n1,5;-2,5;b\r\n",
    b"\xef\xbb\xbft\tx\n12:00:01\t5\n12:00:02,5\t6\n",
    b"# t x\n0 1\n1 2\n 2  3\n",
    b"\"a, \"\"b\"\"\",\"c\nd\"\n1,\"2\"\n3,4\n",
    b"01/02/2024 10:00 PM;1\n2024-02-29T23:59:60Z;2\n1-Jan-24;3\n",
    b"\xff\xfet\0;\0x\0\n\x001\0;\x002\0\n\x003\0;\x004\0\n\0",
    b"M,1\nA,2\n\nT,C\ns,V\n-1E-3,5\n0,6,7\n1\n",
    b"1 000,2 000\n2 000,3 000\n",
];

const BITS: [&[u8]; 24] = [
    b",",
    b";",
    b"\t",
    b" ",
    b"|",
    b"\"",
    b"\n",
    b"\r",
    b"\r\n",
    b".",
    b"-",
    b":",
    b"/",
    b"e",
    b"[",
    b"]",
    b"#",
    b"\0",
    b"\xff",
    b"\xe2\x88\x92",
    b"9999999999999999999",
    b"NaN",
    b"\xc2\xa0",
    b"%",
];

/// Changes files at random. `MEASURED_FUZZ` is the number of files, for longer searches.
#[test]
fn no_bytes_stop_the_reader() {
    let count = std::env::var("MEASURED_FUZZ").ok().and_then(|own| own.parse().ok());
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    let mut tables = 0;
    for _ in 0..count.unwrap_or(20_000) {
        let mut bytes = SEEDS[dice.roll(SEEDS.len())].to_vec();
        for _ in 0..=dice.roll(6) {
            let at = dice.roll(bytes.len() + 1);
            match dice.roll(6) {
                0 => bytes.truncate(at),
                1 => bytes.extend_from_within(at / 2..at),
                2 => {
                    let end = (at + dice.roll(8)).min(bytes.len());
                    bytes.drain(at..end);
                }
                3 => {
                    if let Some(own) = bytes.get_mut(at) {
                        *own = u8::try_from(dice.roll(256)).unwrap();
                    }
                }
                _ => {
                    bytes.splice(at..at, BITS[dice.roll(BITS.len())].iter().copied());
                }
            }
        }
        let mut reading = TableReading::default();
        for (name, value) in [
            ("separator", ";"),
            ("separator", "space"),
            ("decimal", ","),
            ("names", "2"),
            ("dates", "month first"),
            ("clock", "mm:ss"),
            ("missing", "5"),
        ] {
            if dice.roll(12) == 0 {
                reading.set(name, value).unwrap();
            }
        }
        let own = match MeasuredTable::read("data.csv", &bytes, &reading) {
            Ok(own) => own,
            Err(error) => {
                assert_ne!(error.message(), "");
                continue;
            }
        };
        tables += 1;
        let rows = own.lines.len();
        assert!(own.lines.is_sorted_by(|a, b| a < b), "{bytes:?}");
        for column in &own.columns {
            assert!(column.values.is_empty() || column.values.len() == rows, "{bytes:?}");
            assert!(column.values.iter().all(|own| !own.is_infinite()), "{bytes:?}");
            let gaps = column.values.iter().filter(|own| own.is_nan()).count();
            if !column.values.is_empty() {
                assert_eq!(gaps, column.missing + column.unreadable, "{bytes:?}");
            }
        }
        // The answers to questions are possible, and each of them ends its question.
        for question in &own.questions {
            for answer in &question.answers {
                let mut reading = reading.clone();
                reading.set(question.choice, answer).unwrap();
                if let Ok(own) = MeasuredTable::read("data.csv", &bytes, &reading) {
                    let again = own.questions.iter().any(|own| own.choice == question.choice);
                    assert!(!again, "{bytes:?}");
                }
            }
        }
        // Reading again what was understood gives the same.
        assert_eq!(
            format!("{own:?}"),
            format!("{:?}", { MeasuredTable::read("data.csv", &bytes, &reading).unwrap() })
        );
    }
    assert!(tables > 0);
}
