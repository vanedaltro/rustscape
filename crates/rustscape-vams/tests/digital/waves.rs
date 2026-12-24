//! Files with waveforms, read back with readers of their own: one for VCD
//! here, and the crate `fst-reader` for FST.

use std::collections::BTreeMap;
use std::io::{Cursor, Seek, SeekFrom, Write};
use std::sync::{Arc, Mutex};

use fst_reader::{FstFilter, FstHierarchyEntry, FstReader, FstSignalValue};
use rustscape_digital::wave::{Format, Writer};

use crate::common::engine;

/// A file in memory that the test keeps.
#[derive(Clone, Default)]
struct Shared(Arc<Mutex<Cursor<Vec<u8>>>>);

impl Write for Shared {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Seek for Shared {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.0.lock().unwrap().seek(to)
    }
}

/// Runs a program up to a time and returns the file.
fn file(text: &str, format: Format, end: u64) -> Vec<u8> {
    let mut engine = engine(text);
    let all: Vec<u32> = (0..).take(engine.program().items.len()).collect();
    engine.record(&all);
    let shared = Shared::default();
    let mut writer = Writer::new(shared.clone(), format, &engine).unwrap();
    while engine.next_time().is_some_and(|time| time <= end) {
        engine.step().unwrap();
        writer.write(&engine.take_moments()).unwrap();
    }
    writer.finish(end).unwrap();
    shared.0.lock().unwrap().get_ref().clone()
}

/// The changes of each waveform by its path without the range.
type Waves = BTreeMap<String, Vec<(u64, String)>>;

fn vcd(bytes: &[u8]) -> Waves {
    let text = std::str::from_utf8(bytes).unwrap();
    let (head, body) = text.split_once("$enddefinitions $end").unwrap();
    let (mut path, mut names) = (Vec::new(), BTreeMap::<&str, Vec<(String, usize)>>::new());
    for line in head.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words[..] {
            ["$scope", _, name, ..] => path.push(name),
            ["$upscope", ..] => {
                path.pop();
            }
            ["$var", _, width, sign, name, ..] => {
                let own = [&path[..], &[name]].concat().join(".");
                names.entry(sign).or_default().push((own, width.parse().unwrap()));
            }
            _ => {}
        }
    }
    let mut waves = Waves::new();
    let mut time = 0;
    for line in body.lines().filter(|line| !line.is_empty() && !line.starts_with('$')) {
        if let Some(next) = line.strip_prefix('#') {
            time = next.parse().unwrap();
            continue;
        }
        let (value, sign) = match line.split_once(' ') {
            Some((value, sign)) => (&value[1..], sign),
            None => line.split_at(1),
        };
        for (name, width) in &names[sign] {
            let value = if line.starts_with('r') {
                value.parse::<f64>().unwrap().to_string()
            } else {
                // Shortened values go on with the first letter, a one with 0.
                let fill = if value.starts_with('1') { "0" } else { &value[..1] };
                fill.repeat(width - value.len()) + value
            };
            waves.entry(name.clone()).or_default().push((time, value));
        }
    }
    waves
}

fn fst(bytes: Vec<u8>) -> (i8, u64, Waves) {
    let mut reader = FstReader::open(Cursor::new(bytes)).unwrap();
    let (mut path, mut names) = (Vec::new(), BTreeMap::<usize, Vec<String>>::new());
    reader
        .read_hierarchy(|entry| match entry {
            FstHierarchyEntry::Scope { name, .. } => path.push(name),
            FstHierarchyEntry::UpScope => {
                path.pop();
            }
            FstHierarchyEntry::Var { name, handle, .. } => {
                let name = name.split(' ').next().unwrap().to_owned();
                let own = [&path[..], &[name]].concat().join(".");
                names.entry(handle.get_index()).or_default().push(own);
            }
            _ => {}
        })
        .unwrap();
    let mut waves = Waves::new();
    let result: Result<(), _> = reader.read_signals(&FstFilter::all(), |time, handle, value| {
        let value = match value {
            FstSignalValue::String(letters) => String::from_utf8(letters.to_vec()).unwrap(),
            FstSignalValue::Real(value) => value.to_string(),
        };
        for name in &names[&handle.get_index()] {
            waves.entry(name.clone()).or_default().push((time, value.clone()));
        }
        Ok::<(), std::convert::Infallible>(())
    });
    assert!(result.is_ok());
    let header = reader.get_header();
    (header.timescale_exponent, header.end_time, waves)
}

const DESIGN: &str = "`timescale 1ns/100ps
module part(input clk, output [7:0] y);
  reg [7:0] n = 0;
  real r = 0.25;
  reg late;
  always @(posedge clk) begin n = n + 1; r = 2 * r; late <= #3 n[0]; end
  assign y = n[1] ? 8'bz : {4'bx, n[3:0]};
endmodule
module top;
  reg clk = 0;
  always #5 clk = ~clk;
  wire [7:0] y;
  part p(clk, y);
endmodule
";

/// What the design does, worked out by hand.
fn expected() -> Waves {
    let mut waves = Waves::new();
    let mut add = |name: &str, time: u64, value: String| {
        let own = waves.entry(name.to_owned()).or_default();
        if own.last().is_none_or(|(_, last)| *last != value) {
            own.push((time, value));
        }
    };
    for name in ["top.clk", "top.p.clk"] {
        for half in 0..=40 {
            add(name, half * 50, (half % 2).to_string());
        }
    }
    add("top.p.late", 0, "x".to_owned());
    // The edges are at 5 ns, 15 ns, and so on, in steps of 0.1 ns.
    for count in 0..=20_u32 {
        let time = if count == 0 { 0 } else { u64::from(count) * 100 - 50 };
        add("top.p.n", time, format!("{count:08b}"));
        add("top.p.r", time, (0.25 * f64::from(1 << count)).to_string());
        let own = if count & 2 == 2 { "z".repeat(8) } else { format!("xxxx{:04b}", count % 16) };
        add("top.y", time, own.clone());
        add("top.p.y", time, own);
        if count > 0 && time + 30 <= 2000 {
            add("top.p.late", time + 30, (count % 2).to_string());
        }
    }
    waves
}

#[test]
fn both_formats_have_every_change_at_its_time() {
    let expected = expected();
    let found = vcd(&file(DESIGN, Format::Vcd, 2000));
    assert_eq!(found, expected);
    let (exponent, end, found) = fst(file(DESIGN, Format::Fst, 2000));
    assert_eq!((exponent, end), (-10, 2000));
    assert_eq!(found, expected);
}

#[test]
fn the_same_run_gives_the_same_file() {
    for format in [Format::Vcd, Format::Fst] {
        let same = file(DESIGN, format, 500).eq(&file(DESIGN, format, 500));
        assert!(same, "{format:?}");
    }
}

#[test]
fn a_paused_recording_has_no_values() {
    // `$dumpall` has nothing to write until `$dumpon`.
    let text = "module t; reg a = 0; initial begin $dumpvars; #1 $dumpoff; $dumpall; #1 a = 1; \
        #1 $dumpall; #1 $dumpon; end endmodule";
    let mut engine = engine(text);
    // The program itself chooses, so nothing is recorded before it has begun.
    engine.step().unwrap();
    assert!(engine.is_recording());
    let shared = Shared::default();
    let mut writer = Writer::new(shared.clone(), Format::Vcd, &engine).unwrap();
    engine.advance(9).unwrap();
    writer.write(&engine.take_moments()).unwrap();
    writer.finish(9).unwrap();
    let text = String::from_utf8(shared.0.lock().unwrap().get_ref().clone()).unwrap();
    let values = text.split("$enddefinitions $end\n").nth(1).unwrap();
    let expected = "#0\n$dumpvars\n0!\n$end\n#1\n$dumpoff\nx!\n$end\n#4\n$dumpon\n1!\n$end\n#9\n";
    assert_eq!(values, expected);
}
