//! Fetches the measurements with which the propulsion pack is tested, and writes
//! the shortened copies in `packs/propulsion/data`. Runs only when called.
//!
//! All of them are published under CC BY 4.0, which allows copies and changes if the source
//! and the change are named. The heads of the copies do so.

mod parquet;
mod workbook;

use std::fmt::Write as _;
use std::path::Path;

use crate::battery::{fetch, object_id};

/// A published file with the Git object id of its contents.
struct Source {
    record: u32,
    name: &'static str,
    /// The name below the directory, because names repeat.
    local: &'static str,
    id: &'static str,
}

const CELL: Source = Source {
    record: 15_553_919,
    name: "sintef__melasta-slpba842124hv-2024-10-23-15077312__rate-testing.bdf.parquet",
    local: "cell.parquet",
    id: "4c226d3ef267f39f791d55e72cfdef3c0d961f97",
};
const WING: Source = Source {
    record: 13_939_685,
    name: "exp_results.xlsx",
    local: "wing.xlsx",
    id: "f8eb944751562fc5c4e7feb9a991068dde12c97b",
};
const TANDEM: Source = Source {
    record: 13_968_751,
    name: "exp_loads.xlsx",
    local: "tandem.xlsx",
    id: "1943d79f74b27c1f51cd729815c2c4a8d74bd45f",
};
const HOVER: [(u8, Source); 2] = [
    (
        4,
        Source {
            record: 24_371_147,
            name: "loads_4b.txt",
            local: "hover_4.txt",
            id: "59b10a15de1d04ab6d18eb5179d2d146f4815c95",
        },
    ),
    (
        5,
        Source {
            record: 24_371_147,
            name: "loads_5b.txt",
            local: "hover_5.txt",
            id: "3894212d2ed35243337eab8bb5410eadc3c7da43",
        },
    ),
];

const CELL_HEAD: &str = "\
# Discharges of one lithium polymer cell in a pouch, with a nominal charge of 6.5 A*hr and 121 g.
# Source: S. Clark, J. C. Guldahl and J. R. Tolchard, SINTEF (2025), version 1.1.2,
# https://doi.org/10.5281/zenodo.15553919.
# Licence of these data: CC BY 4.0, https://creativecommons.org/licenses/by/4.0/.
# Changed for rustscape: only the five discharges and the rest after the fourth one, only some
# rows and columns, times from the start of each discharge, and currents out of the cell as
# positive numbers. The first column is the nominal current. Written by `cargo xtask propulsion-data`.
run_A,time_s,current_A,voltage_V,near_tabs_degC,centre_degC,near_end_degC
";

const ADVANCE_HEAD: &str = "\
# One propeller with three blades, a diameter of 300 mm and a pitch angle of 20.5 degrees at 75 % of
# the radius, at 7050 rpm without other bodies in the flow, measured in two campaigns.
# Source of campaign 1: A. Zanotti, L. Menini, A. Savino, D. Grassi and L. Riccobene, Aerosp. Sci.
# Technol. 152, 109348 (2024); data at https://doi.org/10.5281/zenodo.13939685.
# Source of campaign 2: A. Zanotti, A. Velo, C. Pepe, A. Savino, D. Grassi and L. Riccobene, Aerosp.
# Sci. Technol. 147, 109017 (2024); data at https://doi.org/10.5281/zenodo.13968751.
# Licence of these data: CC BY 4.0, https://creativecommons.org/licenses/by/4.0/.
# Changed for rustscape: only the rows of this propeller alone and along the flow, rounded to six
# digits behind the point. sd is the standard deviation of four repetitions, which campaign 1
# does not state. Written by `cargo xtask propulsion-data`.
campaign,advance_ratio,C_T,C_P,efficiency,sd_C_T,sd_C_P,sd_efficiency
";

const HOVER_HEAD: &str = "\
# Thrust and torque of two propellers in still air, with four and with five blades.
# Source: A. P. C. Bresciani, A. Vardanyan, J. Christophe and C. Schram, von Karman Institute for
# Fluid Dynamics (2026), project eVTOLUTION, https://doi.org/10.5281/zenodo.24371147.
# Licence of these data: CC BY 4.0, https://creativecommons.org/licenses/by/4.0/.
# Changed for rustscape: two files were joined. Written by `cargo xtask propulsion-data`.
blades,speed_rpm,thrust_N,torque_Nm
";

/// Fetches the files into a directory, unless they are there, and writes the copies.
pub fn update(directory: &str) -> Result<(), String> {
    std::fs::create_dir_all(directory).map_err(|error| format!("{directory}: {error}"))?;
    let directory = Path::new(directory);
    let named = |source: &Source| {
        let name = source.local;
        move |error: String| format!("{name}: {error}")
    };
    let cell = discharges(&load(directory, &CELL)?).map_err(named(&CELL))?;
    write("polymer_cell.csv", CELL_HEAD, &cell)?;
    let mut advance = campaign_1(&load(directory, &WING)?).map_err(named(&WING))?;
    advance += &campaign_2(&load(directory, &TANDEM)?).map_err(named(&TANDEM))?;
    write("propeller_advance.csv", ADVANCE_HEAD, &advance)?;
    let mut hover = String::new();
    for (blades, source) in &HOVER {
        let bytes = load(directory, source)?;
        hover += &loads(*blades, &String::from_utf8_lossy(&bytes)).map_err(named(source))?;
    }
    write("propeller_hover.csv", HOVER_HEAD, &hover)
}

fn load(directory: &Path, source: &Source) -> Result<Vec<u8>, String> {
    let path = directory.join(source.local);
    if !path.exists() {
        let Source { record, name, .. } = source;
        fetch(&format!("https://zenodo.org/api/records/{record}/files/{name}/content"), &path)?;
    }
    let actual = object_id(&path)?;
    if actual != source.id {
        return Err(format!("{} is not the published file: {actual}", path.display()));
    }
    std::fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))
}

fn write(name: &str, head: &str, rows: &str) -> Result<(), String> {
    let path = Path::new("packs/propulsion/data").join(name);
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)
            .map_err(|error| format!("{}: {error}", folder.display()))?;
    }
    std::fs::write(&path, format!("{head}{rows}"))
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// Time in s, current into the cell in A, voltage in V and three temperatures in degC.
type Sample = [f64; 6];

fn discharges(file: &[u8]) -> Result<String, String> {
    let names = [
        "test_time_millisecond",
        "current_ampere",
        "voltage_volt",
        "surface_temperature_t1_celsius",
        "surface_temperature_t2_celsius",
        "surface_temperature_t3_celsius",
    ];
    let [times, rest @ ..] = parquet::columns(file, names)?;
    let samples: Vec<Sample> = times
        .iter()
        .enumerate()
        .map(|(row, time)| {
            let value =
                |column: usize| rest[column].get(row).map(|own: &[u8; 8]| f64::from_le_bytes(*own));
            let time = std::time::Duration::from_millis(u64::from_le_bytes(*time)).as_secs_f64();
            Some([time, value(0)?, value(1)?, value(2)?, value(3)?, value(4)?])
        })
        .collect::<Option<_>>()
        .ok_or("the columns have different lengths")?;
    shorten(&samples)
}

/// Keeps a row if the voltage, a temperature or the time changed enough since the last
/// one that was kept, and the last row of each part.
fn shorten(samples: &[Sample]) -> Result<String, String> {
    let sign = |own: &Sample| if own[1].abs() < 0.05 { 0.0 } else { own[1].signum() };
    let parts: Vec<&[Sample]> = samples.chunk_by(|a, b| sign(a) == sign(b)).collect();
    let places: Vec<usize> = (0..parts.len()).filter(|k| sign(&parts[*k][0]) < 0.0).collect();
    if places.len() != 5 {
        return Err(format!("{} discharges instead of five", places.len()));
    }
    let mut table = String::new();
    for (run, nominal) in places.iter().zip(["0.65", "6.5", "13", "32.5", "59"]) {
        let start = parts[*run][0][0];
        let after = if nominal == "32.5" { 2 } else { 1 };
        let mut kept: Option<Sample> = None;
        for part in &parts[*run..run + after] {
            for (place, now) in part.iter().enumerate() {
                let far = kept.is_none_or(|last| {
                    let change = |k: usize, most: f64| (now[k] - last[k]).abs() >= most;
                    change(2, 0.01) || change(0, 300.0) || (3..6).any(|k| change(k, 0.45))
                });
                // The clock of the source sometimes goes back by a part of a second.
                let later = kept.is_none_or(|last| now[0] > last[0]);
                if later && (far || place + 1 == part.len()) {
                    kept = Some(*now);
                    let [time, current, volts, tabs, centre, end] = now;
                    let current = if *current == 0.0 { 0.0 } else { -current };
                    let _ = writeln!(
                        table,
                        "{nominal},{:.2},{current:.3},{volts:.4},{tabs:.1},{centre:.1},{end:.1}",
                        time - start
                    );
                }
            }
        }
    }
    Ok(table)
}

/// The numbers in some columns of a row, rounded to six digits behind the point.
fn numbers<const N: usize>(row: &workbook::Row, columns: [&str; N]) -> Option<[f64; N]> {
    let mut out = [0.0; N];
    for (own, column) in out.iter_mut().zip(columns) {
        let (_, text) = row.iter().find(|(place, _)| place == column)?;
        *own = (text.parse::<f64>().ok()? * 1e6).round() / 1e6;
    }
    Some(out)
}

/// Columns: configuration, boom, J, pitch angle, angle of the flow, `C_T`, `C_P`, efficiency.
fn campaign_1(file: &[u8]) -> Result<String, String> {
    let mut table = String::new();
    for row in workbook::rows(file, 2)? {
        let alone = row.iter().any(|(column, text)| column == "A" && text == "Isolated");
        if let Some([j, pitch, flow, thrust, power, efficiency]) =
            numbers(&row, ["C", "D", "E", "F", "G", "H"])
            && alone
            && (pitch, flow) == (20.5, 0.0)
        {
            let _ = writeln!(table, "1,{j},{thrust},{power},{efficiency},,,");
        }
    }
    if table.lines().count() == 9 { Ok(table) } else { Err("not nine rows".to_owned()) }
}

/// Columns: angle of the flow, J, `C_T`, `C_P`, efficiency, and the deviations of the last three.
fn campaign_2(file: &[u8]) -> Result<String, String> {
    let mut table = String::new();
    for row in workbook::rows(file, 1)? {
        if let Some([flow, rest @ ..]) = numbers(&row, ["A", "B", "C", "D", "E", "F", "G", "H"])
            && flow == 0.0
        {
            let _ = writeln!(table, "2,{}", rest.map(|own| own.to_string()).join(","));
        }
    }
    if table.lines().count() == 4 { Ok(table) } else { Err("not four rows".to_owned()) }
}

fn loads(blades: u8, text: &str) -> Result<String, String> {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("RPM, Thrust (N), Torque (Nm)") {
        return Err("the columns are not those that were expected".to_owned());
    }
    let mut table = String::new();
    for line in lines.filter(|line| !line.trim().is_empty()) {
        let fields: Vec<&str> = line.split(',').map(str::trim).collect();
        if fields.len() != 3 || fields.iter().any(|own| own.parse::<f64>().is_err()) {
            return Err(format!("`{line}` are not three numbers"));
        }
        let _ = writeln!(table, "{blades},{}", fields.join(","));
    }
    Ok(table)
}

#[cfg(test)]
mod tests {
    use super::{loads, shorten};

    #[test]
    fn rows_that_say_nothing_new_are_left_out() {
        let mut samples = vec![[0.0, 0.0, 4.0, 25.0, 25.0, 25.0]];
        for run in 0..5 {
            let start = f64::from(run) * 100.0 + 10.0;
            let row = |time: f64, current: f64, volts: f64, warm: f64| {
                [start + time, current, volts, warm, 25.0, 25.0]
            };
            samples.extend([
                row(0.0, -1.0, 4.0, 25.0),
                row(-0.1, -1.0, 3.9, 25.0),
                row(1.0, -1.0, 3.998, 25.0),
                row(2.0, -1.0, 3.98, 25.0),
                row(3.0, -1.0, 3.979, 26.0),
                row(4.0, -1.0, 3.978, 26.0),
                row(5.0, 0.0, 3.99, 26.0),
            ]);
        }
        let table = shorten(&samples).unwrap();
        let rows: Vec<&str> = table.lines().filter(|line| line.starts_with("32.5,")).collect();
        assert_eq!(
            rows,
            [
                "32.5,0.00,1.000,4.0000,25.0,25.0,25.0",
                "32.5,2.00,1.000,3.9800,25.0,25.0,25.0",
                "32.5,3.00,1.000,3.9790,26.0,25.0,25.0",
                "32.5,4.00,1.000,3.9780,26.0,25.0,25.0",
                "32.5,5.00,0.000,3.9900,26.0,25.0,25.0",
            ]
        );
        assert_eq!(table.lines().count(), 21);
        assert!(shorten(&samples[..20]).is_err());
    }

    #[test]
    fn loads_need_three_numbers() {
        let head = "RPM, Thrust (N), Torque (Nm)\n";
        assert_eq!(loads(4, &format!("{head}4000, 8.4, 0.214\n")).unwrap(), "4,4000,8.4,0.214\n");
        assert!(loads(4, &format!("{head}4000, 8.4\n")).is_err());
        assert!(loads(4, "4000, 8.4, 0.214\n").is_err());
    }
}
