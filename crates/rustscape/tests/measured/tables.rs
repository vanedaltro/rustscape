//! Reading tables as programs and instruments write them. The files are made up; only
//! their form is that of usual programs.

use rustscape::session::{ColumnKind, MeasuredTable, TableReading};

pub fn read(text: impl AsRef<[u8]>, choices: &[(&str, &str)]) -> MeasuredTable {
    let mut reading = TableReading::default();
    for (name, value) in choices {
        reading.set(name, value).unwrap();
    }
    MeasuredTable::read("data.csv", text.as_ref(), &reading).unwrap_or_else(|own| panic!("{own}"))
}

/// Names with units, and values with gaps as `None`.
fn columns(table: &MeasuredTable) -> Vec<(String, Vec<Option<f64>>)> {
    let own = table.columns.iter().map(|own| {
        let mark = if own.unit_is_stated { "" } else { "?" };
        let unit = own.unit.as_ref().map_or(String::new(), |unit| format!(" [{unit}]{mark}"));
        let values = own.values.iter().map(|own| Some(*own).filter(|own| !own.is_nan()));
        (format!("{}{unit}", own.name), values.collect())
    });
    own.collect()
}

#[track_caller]
fn check(table: &MeasuredTable, expected: &[(&str, &[f64])]) {
    let own = columns(table);
    let shown: Vec<(String, Vec<Option<f64>>)> = expected
        .iter()
        .map(|(name, values)| {
            let values = values.iter().map(|own| Some(*own).filter(|own| !own.is_nan()));
            ((*name).to_owned(), values.collect())
        })
        .collect();
    assert_eq!(own, shown, "{table:#?}");
}

const GAP: f64 = f64::NAN;

#[test]
fn files_of_usual_programs_are_read() {
    // Our own results.
    let own = read("time [s],motor.i [A],x(2) [1]\n0,0.5,1\n0.1,1e-3,2\n", &[]);
    check(
        &own,
        &[("time [s]", &[0.0, 0.1]), ("motor.i [A]", &[0.5, 1e-3]), ("x(2) [1]", &[1.0, 2.0])],
    );
    assert!(own.questions.is_empty() && own.notes.is_empty());
    assert_eq!((own.names_line, own.units_line, own.lines), (Some(1), None, vec![2, 3]));

    // A spreadsheet in a country with decimal commas.
    let sheet = "sep=;\r\nZeit in s;Drehzahl (1/min);Bemerkung\r\n0,00;1.250,5;Start\r\n0,05;;\r\n\
                 0,10;1.310,0;ok\r\n";
    let sheet = read(sheet, &[]);
    check(
        &sheet,
        &[
            ("Zeit in s [s]?", &[0.0, 0.05, 0.1]),
            ("Drehzahl [1/min]", &[1250.5, GAP, 1310.0]),
            ("Bemerkung", &[]),
        ],
    );
    assert_eq!((sheet.separator, sheet.decimal, sheet.columns[1].missing), (';', ',', 1));
    assert_eq!(sheet.columns[2].kind, ColumnKind::Text);

    // An oscilloscope: settings, then names, then units, and spaces before numbers.
    let scope = "Model,SCOPE 1\nRecord Length,1000\nSample Interval,1e-6\n\nTIME,CH1,CH2\ns,V,mA\n\
                 -2.0E-06, 1.0E-01, 5\n-1.0E-06,-2.0E-01, 6\n";
    let scope = read(scope, &[]);
    check(
        &scope,
        &[("TIME [s]", &[-2e-6, -1e-6]), ("CH1 [V]", &[0.1, -0.2]), ("CH2 [mA]", &[5.0, 6.0])],
    );
    assert_eq!((scope.names_line, scope.units_line), (Some(5), Some(6)));

    // A data logger: names, units, and how values were taken, all in quotes.
    let logger = "\"TOA\",\"station\",\"7\"\n\"TIMESTAMP\",\"RECORD\",\"AirT\",\"Batt\"\n\
                  \"TS\",\"RN\",\"Deg\",\"Volts\"\n\"\",\"\",\"Avg\",\"Min\"\n\
                  \"2024-06-30 23:59:50\",0,21.35,12.9\n\"2024-07-01 00:00:00\",1,\"NAN\",12.8\n";
    let logger = read(logger, &[("names", "2")]);
    check(
        &logger,
        &[
            ("TIMESTAMP", &[0.0, 10.0]),
            ("RECORD", &[0.0, 1.0]),
            ("AirT", &[21.35, GAP]),
            ("Batt", &[12.9, 12.8]),
        ],
    );
    assert_eq!(logger.columns[0].kind, ColumnKind::Clock);

    // Columns of a program for numbers, with the names in a comment.
    let plain = "# made by a script\n# t[s] speed\n 0.0   1.0\n 0.5  -2.5e+00\n\n 1.0   3\n";
    let plain = read(plain, &[]);
    check(&plain, &[("t [s]", &[0.0, 0.5, 1.0]), ("speed", &[1.0, -2.5, 3.0])]);

    // Tabs, an old end of line, signs that are not in UTF-8, and no name for one column.
    let old = b"t (ms)\tT (\xb0C)\t\r1\t20.5\t7\r2\t21.0\t8\r";
    let old = read(old, &[]);
    check(&old, &[("t [ms]", &[1.0, 2.0]), ("T [degC]", &[20.5, 21.0]), ("column 3", &[7.0, 8.0])]);
    assert_eq!((old.encoding, old.separator), ("Windows-1252", '\t'));
    assert_eq!(old.questions, []);
    assert_eq!(old.notes[0].code.as_deref(), Some("table-reading"));

    // Numbers as names.
    let own = read("t;1;2\n0;5;6\n1;6;7\n", &[]);
    check(&own, &[("t", &[0.0, 1.0]), ("1", &[5.0, 6.0]), ("2", &[6.0, 7.0])]);

    // No names at all.
    let bare = read("0 1\n1 2\n", &[]);
    check(&bare, &[("column 1", &[0.0, 1.0]), ("column 2", &[1.0, 2.0])]);
    assert_eq!(bare.names_line, None);
}

#[test]
fn a_bracket_without_a_space_is_a_unit_too() {
    let own = read("t[s],u[V],u[2]\n0,1,2\n1,2,3\n", &[]);
    let units: Vec<_> = own.columns.iter().map(|own| own.unit.as_deref()).collect();
    assert_eq!(units, [Some("s"), Some("V"), None]);
}

#[test]
fn two_meanings_are_a_question() {
    let question = |text: &str| {
        let own = read(text, &[]);
        let own = own.questions.first().unwrap_or_else(|| panic!("no question about {text}"));
        assert_eq!(own.message.code.as_deref(), Some("ambiguous-table"));
        (own.choice, own.answers.join(" "), own.columns.clone(), own.message.message.clone())
    };
    let (choice, answers, columns, text) = question("t;x\n0;1,234\n1;5,678\n");
    assert_eq!((choice, &*answers, columns), ("decimal", ", .", vec![1]));
    assert!(text.contains("`1,234` in line 2 of `data.csv` can be 1.234 or 1234"), "{text}");
    // Other cells of the file answer it.
    for (text, value) in [
        ("t;x\n0;1,234\n1;5,67\n", 1.234),
        ("t;x\n0,5;1,234\n1;5,678\n", 1.234),
        ("t;x\n0.5;1,234\n1;5,678\n", 1234.0),
        ("t;x\n0;1,234.5\n1;5,678\n", 1234.5),
        ("t;x\n0;1.234\n1;0,5\n", 1234.0),
        ("t,x\n0,1.234\n1,5.678\n", 1.234),
    ] {
        let own = read(text, &[]);
        assert_eq!((own.questions.len(), own.columns[1].values[0]), (0, value), "{text}");
    }
    // So does the user.
    for (decimal, value) in [(",", 1.234), (".", 1234.0)] {
        let own = read("t;x\n0;1,234\n1;5,678\n", &[("decimal", decimal)]);
        assert_eq!((own.questions.len(), own.columns[1].values[0]), (0, value));
    }
    assert_eq!(question("t;x\n0;1.234\n1;5.678\n").1, ". ,");
    let (choice, _, columns, text) = question("t;x;y\n0;1,25;a\n1;5.5;b\n");
    assert_eq!((choice, columns), ("decimal", vec![0, 1]));
    assert!(text.contains("line 2") && text.contains("line 3"), "{text}");

    let (choice, answers, columns, _) = question("t;x\n01/02/2024 10:00;1\n02/02/2024 10:00;2\n");
    assert_eq!((choice, &*answers, columns), ("dates", "day first month first", vec![0]));
    let (choice, answers, ..) = question("t;x\n10:00;1\n10:01;2\n");
    assert_eq!((choice, &*answers), ("clock", "h:mm mm:ss"));
    let (choice, answers, ..) = question("1 000,2 000\n2 000,3 000\n");
    assert_eq!((choice, &*answers), ("separator", ", space"));
}

#[test]
fn times_of_the_clock_become_seconds() {
    let seconds = |cells: [&str; 3], choices: &[(&str, &str)]| {
        let text = format!("t;x\n{};1\n{};2\n{};3\n", cells[0], cells[1], cells[2]);
        let own = read(text, choices);
        assert!(own.questions.is_empty(), "{own:?}");
        assert_eq!(own.columns[0].kind, ColumnKind::Clock);
        own.columns[0].values.clone()
    };
    assert_eq!(seconds(["12:00:00", "12:00:00.5", "12:01:00"], &[]), [0.0, 0.5, 60.0]);
    // Past midnight.
    assert_eq!(seconds(["23:59:59", "00:00:01", "00:00:02"], &[]), [0.0, 2.0, 3.0]);
    let days = ["28.02.2024 12:00", "29.02.2024 12:00", "01.03.2024 12:00"];
    assert_eq!(seconds(days, &[]), [0.0, 86400.0, 172_800.0]);
    let days = ["12/30/2024 11:00 PM", "12/31/2024 11:00 PM", "01/01/2025 12:00 AM"];
    assert_eq!(seconds(days, &[]), [0.0, 86400.0, 90000.0]);
    // The same day in both orders.
    let day = ["01/02/2024 10:00:00", "01/02/2024 10:00:01", "01/02/2024 10:00:02"];
    assert_eq!(seconds(day, &[]), [0.0, 1.0, 2.0]);
    let days = ["01/02/2024", "02/02/2024", "03/02/2024"];
    assert_eq!(seconds(days, &[("dates", "day first")]), [0.0, 86400.0, 172_800.0]);
    let months = seconds(days, &[("dates", "month first")]);
    assert_eq!(months, [0.0, 31.0 * 86400.0, 60.0 * 86400.0]);
    // The end of summer time is no jump if there are zones.
    let zones = ["2024-10-27T02:59:59+02:00", "2024-10-27T02:00:00+01:00", "2024-10-27T01:00:01Z"];
    assert_eq!(seconds(zones, &[]), [0.0, 1.0, 2.0]);
    let short = ["10:00", "10:01", "11:00"];
    assert_eq!(seconds(short, &[("clock", "mm:ss")]), [0.0, 1.0, 60.0]);
    assert_eq!(seconds(short, &[("clock", "h:mm")]), [0.0, 60.0, 3600.0]);
}

/// Spaces divide such files too, but only one reading makes sense.
#[test]
fn tabs_are_no_question() {
    let own = read("t [s]\tx [V]\ty\n0\t\t1\n1\t3\t2\n2\t4\t\n", &[]);
    assert_eq!((own.separator, own.questions.len()), ('\t', 0));
    check(
        &own,
        &[("t [s]", &[0.0, 1.0, 2.0]), ("x [V]", &[GAP, 3.0, 4.0]), ("y", &[1.0, 2.0, GAP])],
    );
    let own = read("t\tx\n2026-01-01 12:00:00\t1\n2026-01-01 12:00:05\t2\n", &[]);
    assert_eq!(own.questions, []);
    check(&own, &[("t", &[0.0, 5.0]), ("x", &[1.0, 2.0])]);
    // Here both make sense.
    let own = read("1 000\t2\n2 000\t3\n", &[]);
    assert_eq!(own.questions[0].answers, ["tab", "space"]);
}

/// Nobody can say which value of a row is missing if only spaces divide them.
#[test]
fn gaps_between_spaces_do_not_move_values() {
    let own = read("t x y\n0 1 5\n1   6\n2 3 7\n3 4 8\n", &[]);
    check(&own, &[("t", &[0.0, 2.0, 3.0]), ("x", &[1.0, 3.0, 4.0]), ("y", &[5.0, 7.0, 8.0])]);
    assert!(own.notes[0].message.contains("line 3 was left out: it has 2 values"), "{own:?}");
}

#[test]
fn minutes_with_tenths_of_seconds_are_no_hours() {
    let own = read("t;x\n12:29.5;1\n12:30.0;2\n12:30.5;3\n12:31;4\n", &[]);
    assert_eq!(own.questions, []);
    assert_eq!(own.columns[0].values, [0.0, 0.5, 1.0, 1.5]);
}

#[test]
fn short_dates_can_begin_with_the_year() {
    let file = "t;x\n26-01-02;1\n26-01-03;2\n";
    let own = read(file, &[]);
    assert_eq!(own.questions[0].answers, ["day first", "year first"]);
    let day = 86400.0;
    assert_eq!(read(file, &[("dates", "year first")]).columns[0].values, [0.0, day]);
    assert_eq!(read(file, &[("dates", "day first")]).columns[0].values, [0.0, 365.0 * day]);
    let own = read("t;x\n26-01-31;1\n26-02-01;2\n32-02-01;2\n", &[]);
    assert_eq!((own.questions.len(), own.columns[0].values[1]), (0, day));
    // The day is first in one line and the month in another one.
    let own = read("t;x\n13/01/2026;1\n01/14/2026;2\n", &[]);
    assert!(own.questions[0].message.message.contains("`01/14/2026` in line 3"), "{own:?}");
}

#[test]
fn columns_are_found_by_name_and_number() {
    let own = read("t [s],x [m],x [m],v (left),v (right)\n0,1,2,3,4\n1,2,3,4,5\n", &[]);
    assert_eq!(own.column("t").unwrap(), 0);
    assert_eq!(own.column("t [s]").unwrap(), 0);
    assert_eq!(own.column("v (left)").unwrap(), 3);
    assert_eq!(own.column("column 3").unwrap(), 2);
    let error = own.column("x").unwrap_err();
    assert_eq!(error.code(), "ambiguous-name");
    assert!(error.help().unwrap().contains("`column 2`"));
    let error = own.column("y").unwrap_err();
    assert!(error.help().unwrap().contains("`v (left)`"), "{error}");
    assert!(own.column("column 6").is_err() && own.column("column 0").is_err());
}

#[test]
fn choices_have_names() {
    let mut own = TableReading::default();
    for (name, value) in [("separator", "ab"), ("decimal", ";"), ("names", "x"), ("dates", "year")]
    {
        assert_eq!(own.set(name, value).unwrap_err().code(), "invalid-setting");
    }
    assert!(own.set("colour", "red").unwrap_err().help().unwrap().contains("`separator`"));
    own.set("separator", "tab").unwrap();
    own.set("missing", "-999").unwrap();
    assert_eq!((own.separator, own.missing.len()), (Some('\t'), 1));
    let table = read("t,x\n0,-999\n1,5\n", &[("missing", "-999")]);
    assert!(table.columns[1].values[0].is_nan() && table.columns[1].missing == 1);
    let table = read("1,2\n3,4\n5,6\n", &[("names", "1")]);
    assert_eq!((&*table.columns[1].name, table.lines.len()), ("2", 2));
    let table = read("a,b\nc,d\n5,6\n", &[("names", "1")]);
    assert_eq!(&*table.columns[1].name, "b");
    let table = read("a,b\n5,6\n", &[("names", "0")]);
    assert_eq!(&*table.columns[1].name, "column 2");
}
