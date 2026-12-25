//! Fetches the measured discharges with which the battery pack is tested, and
//! writes the shortened copy in `packs/battery/data`. Runs only when called.
//!
//! The data are those of C.-H. Chen et al., J. Electrochem. Soc. 167, 080534
//! (2020), <https://doi.org/10.5281/zenodo.4032561>, under CC BY 4.0. That
//! licence allows copies and changes if both the source and the change are named.

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

const RECORD: &str = "https://zenodo.org/api/records/4032561/files";
const TARGET: &str = "packs/battery/data/lg_m50.csv";

/// The files, each with the Git object id of its contents.
const FILES: [(u8, &str, &str); 3] = [
    (2, "LGM50_cell02.csv", "2eb28aa8b8e54486570d9fcfec974ff16aee5000"),
    (3, "LGM50_cell03.csv", "9e449192a360cb5b5cb3d869910d9115b57cd467"),
    (4, "LGM50_cell04.csv", "56633161b79a7f8e86a7c7f5ed4e973975c28fe4"),
];

/// Steps of the test procedure: discharges with C/10, C/2, 1C and 1.5C, and the
/// rest after the discharge with 1C.
const STEPS: [(u8, &str); 5] = [(7, "0.5"), (12, "2.5"), (17, "5"), (18, "0"), (22, "7.5")];

const HEAD: &str = "\
# Discharges of three cells LG M50 at a chamber temperature of about 27 degC.
# Source: C.-H. Chen, F. Brosa Planella, K. O'Regan, D. Gastol, W. D. Widanage and E. Kendrick,
# J. Electrochem. Soc. 167, 080534 (2020); data at https://doi.org/10.5281/zenodo.4032561.
# Licence of these data: CC BY 4.0, https://creativecommons.org/licenses/by/4.0/.
# Changed for rustscape: only some steps, columns and rows were kept, and the currents
# are the nominal ones, with 0 for the rest after 5 A. Written by `cargo xtask battery-data`.
cell,current_A,time_s,charge_Ah,voltage_V,surface_degC,chamber_degC
";

/// Fetches the files into a directory, unless they are there, and writes the copy.
pub fn update(directory: &str) -> Result<(), String> {
    std::fs::create_dir_all(directory).map_err(|error| format!("{directory}: {error}"))?;
    let mut table = HEAD.to_owned();
    for (cell, name, id) in FILES {
        let path = Path::new(directory).join(name);
        if !path.exists() {
            fetch(&format!("{RECORD}/{name}/content"), &path)?;
        }
        let actual = object_id(&path)?;
        if actual != id {
            return Err(format!("{} is not the published file: {actual}", path.display()));
        }
        let bytes = std::fs::read(&path).map_err(|error| format!("{name}: {error}"))?;
        shorten(cell, &String::from_utf8_lossy(&bytes), &mut table)
            .map_err(|error| format!("{name}: {error}"))?;
    }
    std::fs::write(TARGET, table).map_err(|error| format!("{TARGET}: {error}"))
}

pub fn fetch(address: &str, path: &Path) -> Result<(), String> {
    let limits = ["--proto", "=https", "--max-filesize", "10000000", "--max-time", "120"];
    let status = Command::new("curl")
        .args(["--silent", "--show-error", "--fail", "--location"])
        .args(limits)
        .arg("--output")
        .arg(path)
        .arg(address)
        .status()
        .map_err(|error| format!("cannot run `curl`: {error}"))?;
    if status.success() { Ok(()) } else { Err(format!("cannot fetch {address}")) }
}

pub fn object_id(path: &Path) -> Result<String, String> {
    let output = Command::new("git")
        .args(["hash-object", "--no-filters", "--"])
        .arg(path)
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Keeps a row if the charge, the voltage or the time changed enough since the
/// last one that was kept, and the last row of each step.
fn shorten(cell: u8, text: &str, table: &mut String) -> Result<(), String> {
    let rows: Vec<Vec<&str>> = text
        .lines()
        .skip_while(|line| !line.starts_with("Rec,"))
        .skip(1)
        .map(|line| line.split(',').collect())
        .collect();
    for (step, current) in STEPS {
        let mut kept: Option<[f64; 3]> = None;
        let mut own = rows.iter().filter(|row| row.get(3) == Some(&&*step.to_string())).peekable();
        if own.peek().is_none() {
            return Err(format!("step {step} is missing"));
        }
        while let Some(row) = own.next() {
            let number = |column: usize| -> Result<f64, String> {
                let text = row.get(column).ok_or("a row is too short")?;
                text.parse().map_err(|_| format!("`{text}` is no number"))
            };
            let now = [number(5)?, number(6)?, number(9)?];
            let far = kept.is_none_or(|last| {
                let change = |k: usize, most: f64| (now[k] - last[k]).abs() >= most;
                change(0, 600.0) || change(1, 0.05) || change(2, 0.015)
            });
            if far || own.peek().is_none() {
                kept = Some(now);
                let (surface, chamber) = (number(13)?, number(14)?);
                let _ = writeln!(
                    table,
                    "{cell},{current},{},{:.4},{},{surface:.1},{chamber:.1}",
                    now[0], now[1], now[2]
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::shorten;

    #[test]
    fn rows_that_say_nothing_new_are_left_out() {
        let mut text = "Name,x\nRec,head\n".to_owned();
        for step in [7, 12, 17, 18, 22] {
            for (time, volts) in [(0, 4.0), (1, 4.001), (2, 3.98), (3, 3.979), (4, 3.978)] {
                let _ = writeln!(text, "1,0,1,{step},9,{time},0,0,5,{volts},D,0,date,25,24");
            }
        }
        let mut table = String::new();
        shorten(2, &text, &mut table).unwrap();
        let rows: Vec<&str> = table.lines().take(3).collect();
        let expected = ["0,0.0000,4", "2,0.0000,3.98", "4,0.0000,3.978"];
        assert_eq!(rows, expected.map(|row| format!("2,0.5,{row},25.0,24.0")));
        assert_eq!(table.lines().count(), 15);
        assert!(shorten(2, "Rec,\n1,0,1,7,9\n", &mut table).is_err());
    }
}
