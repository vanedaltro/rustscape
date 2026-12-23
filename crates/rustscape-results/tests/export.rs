//! Files made from results.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

mod common;

use common::{Kit, q, switched};
use rustscape_ir::{Expr, Shape};
use rustscape_results::{ExportUnits, Recording, Results, Selection};
use rustscape_solve::{Sampling, Settings};

/// A model with arrays, units with a factor and an offset, a mode chart and
/// awkward numbers, recorded partly in a temporary file.
fn recorded() -> Results {
    let mut kit = Kit::new();
    let odd = kit.add("Odd", |c| {
        let x = c.array_variable("x", "mm", Shape::vector(2))?;
        let two = Expr::array(vec![vec![Expr::time() * q(1.0, "m/s")], vec![q(0.1, "in")]]);
        c.equation(x, two)?;
        let t = c.variable("t", "degC")?;
        c.equation(t, q(20.0, "degC"))?;
        let zero = c.input("zero", "V", q(-0.0, "V"))?;
        let copy = c.variable("copy", "V")?;
        c.equation(copy, zero)
    });
    let circuit = switched(&mut kit);
    let id = kit.assemble("Both", &[("odd", odd), ("circuit", circuit)], &[]);
    let settings = Settings { fixed_step: Some(3e-5), ..Settings::default() };
    let mut run = kit.simulator_with(id, settings);
    let mut results = Recording::new(Selection::all())
        .sampling(Sampling::EveryAndEvents(7e-5))
        .memory_limit(0)
        .attach(&mut run)
        .unwrap();
    results.advance(&mut run, 2e-3).unwrap();
    assert!(results.spill_file().is_some());
    results
}

#[test]
fn csv_has_units_in_the_header_and_exact_numbers() {
    let results = recorded();
    for units in [ExportUnits::Declared, ExportUnits::Si] {
        let mut file = Vec::new();
        results.write_csv(&mut file, units).unwrap();
        let text = String::from_utf8(file).unwrap();
        let mut lines = text.lines();
        let header = lines.next().unwrap();
        let expected = match units {
            ExportUnits::Declared => {
                "time [s],\"odd.x[0, 0] [mm]\",\"odd.x[1, 0] [mm]\",odd.t [degC]"
            }
            ExportUnits::Si => "time [s],\"odd.x[0, 0] [m]\",\"odd.x[1, 0] [m]\",odd.t [K]",
        };
        assert!(header.starts_with(expected), "{header}");
        assert!(header.contains(",circuit.switch.state,"), "{header}");
        let rows: Vec<Vec<&str>> = lines.map(|line| line.split(',').collect()).collect();
        assert_eq!(rows.len(), results.rows());
        let place = results.columns().iter().position(|c| c.name == "circuit.switch.state");
        assert_eq!(rows[0][place.unwrap() + 1], "closed");
        assert_eq!(rows.last().unwrap()[place.unwrap() + 1], "open");
        let x = results.series("odd.x[0, 0]").unwrap();
        let expected = if units == ExportUnits::Si { x.si().to_vec() } else { x.values() };
        for (row, x) in rows.iter().zip(expected) {
            assert_eq!(row[1].parse::<f64>().unwrap().to_bits(), x.to_bits());
        }
    }
}

#[cfg(feature = "arrow")]
mod columnar {
    use super::*;
    use rustscape_results::{Frame, FrameValues};
    use std::fs::File;
    use std::io::Cursor;

    /// A file that is removed at the end of a test.
    struct Temporary(std::path::PathBuf);

    impl Temporary {
        fn new(name: &str) -> Self {
            let name = format!("rustscape-test-{}-{name}", std::process::id());
            Self(std::env::temp_dir().join(name))
        }
    }

    impl Drop for Temporary {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    /// Compares names, units and the bits of all values.
    fn check(results: &Results, frame: &Frame, units: ExportUnits) {
        assert_eq!(frame.model.as_deref(), Some("Both"));
        assert_eq!(frame.columns.len(), results.columns().len() + 1);
        let same = |values: &FrameValues, expected: &[f64]| {
            let FrameValues::Numbers(values) = values else { panic!("not numbers") };
            let bits = |list: &[f64]| list.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
            assert_eq!(bits(values), bits(expected));
        };
        assert_eq!(frame.columns[0].name, "time");
        assert_eq!(frame.columns[0].unit.as_deref(), Some("s"));
        same(&frame.columns[0].values, &results.times().unwrap());
        for (column, own) in frame.columns[1..].iter().zip(results.columns()) {
            assert_eq!(column.name, own.name);
            if own.modes.is_some() {
                assert_eq!(column.unit, None);
                let FrameValues::Text(names) = &column.values else { panic!("not text") };
                assert_eq!(*names, results.modes(&own.name).unwrap());
                continue;
            }
            let series = results.series(&own.name).unwrap();
            if units == ExportUnits::Si {
                same(&column.values, series.si());
            } else {
                assert_eq!(column.unit, Some(own.unit.to_string()));
                same(&column.values, &series.values());
            }
        }
    }

    #[test]
    fn parquet_and_arrow_preserve_everything() {
        let results = recorded();
        for units in [ExportUnits::Declared, ExportUnits::Si] {
            let path = Temporary::new("round.parquet");
            results.write_parquet(File::create(&path.0).unwrap(), units).unwrap();
            check(&results, &Frame::read_parquet(File::open(&path.0).unwrap()).unwrap(), units);
            let mut bytes = Vec::new();
            results.write_arrow(&mut bytes, units).unwrap();
            check(&results, &Frame::read_arrow(Cursor::new(bytes)).unwrap(), units);
        }
        let error = Frame::read_arrow(Cursor::new(b"nothing".to_vec())).unwrap_err();
        assert!(error.to_string().contains("cannot be read"), "{error}");
    }

    #[test]
    fn a_missing_column_gets_a_suggestion() {
        let mut bytes = Vec::new();
        recorded().write_arrow(&mut bytes, ExportUnits::Si).unwrap();
        let frame = Frame::read_arrow(Cursor::new(bytes)).unwrap();
        assert!(frame.column("odd.t").is_ok());
        let error = frame.column("odd.tt").unwrap_err().to_string();
        assert!(error.contains("did you mean `odd.t`?"), "{error}");
    }

    #[test]
    fn damaged_files_are_errors() {
        let results = recorded();
        let mut arrow = Vec::new();
        results.write_arrow(&mut arrow, ExportUnits::Si).unwrap();
        let mut parquet = Vec::new();
        results.write_parquet(&mut parquet, ExportUnits::Si).unwrap();
        let path = Temporary::new("damaged.parquet");
        let read_parquet = |bytes: &[u8]| {
            std::fs::write(&path.0, bytes).unwrap();
            Frame::read_parquet(File::open(&path.0).unwrap())
        };
        let read_arrow = |bytes: &[u8]| Frame::read_arrow(Cursor::new(bytes.to_vec()));
        for k in (0..arrow.len()).step_by(131) {
            assert!(read_arrow(&arrow[..k]).is_err());
        }
        for k in (0..parquet.len()).step_by(131) {
            assert!(read_parquet(&parquet[..k]).is_err());
        }
        // A changed byte may only change a value. There must be no panic, and
        // no attempt to reserve as much memory as a wrong length asks for.
        let changed = |bytes: &[u8], k: usize, mask: u8| {
            let mut bytes = bytes.to_vec();
            bytes[k] ^= mask;
            bytes
        };
        for mask in [0x01, 0x80, 0xff] {
            for k in (0..arrow.len()).rev().step_by(3).take(3000) {
                let _ = read_arrow(&changed(&arrow, k, mask));
            }
            for k in (0..parquet.len()).rev().step_by(7).take(800) {
                let _ = read_parquet(&changed(&parquet, k, mask));
            }
        }
    }
}

#[test]
fn a_variable_called_time_cannot_be_mixed_up_with_the_times() {
    let mut kit = Kit::new();
    let id = kit.add("Clock", |c| {
        let (time, y) = (c.variable("time", "1")?, c.variable("y", "1")?);
        c.equation(time, 3.0)?;
        c.equation(y, 4.0)
    });
    let mut run = kit.simulator_with(id, Settings::default());
    let mut results = Recording::default().attach(&mut run).unwrap();
    results.advance(&mut run, 1.0).unwrap();
    let error = results.write_csv(Vec::new(), ExportUnits::Si).unwrap_err().to_string();
    assert!(error.contains("the variable `time` has the same name"), "{error}");
    let others = Recording::new(Selection::all().without(&["time"]));
    let mut results = others.attach(&mut run).unwrap();
    results.advance(&mut run, 2.0).unwrap();
    results.write_csv(Vec::new(), ExportUnits::Si).unwrap();
}
