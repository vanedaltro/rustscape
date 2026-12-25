//! Fetches the urban drive cycle of the US EPA and writes it as a component of
//! the package `packs/vehicle`. Runs only when called.
//!
//! The Urban Dynamometer Driving Schedule is a work of the government of the
//! United States and part of its regulations (40 CFR part 86, appendix I), so
//! no copyright protects it there (17 U.S.C. 105).

use std::fmt::Write as _;
use std::path::Path;

use crate::battery::{fetch, object_id};

const ADDRESS: &str = "https://www.epa.gov/sites/default/files/2015-10/uddscol.txt";
const NAME: &str = "uddscol.txt";
/// The Git object id of the published file.
const ID: &str = "c1ffd40ee87948eac75ecab064e0bc15f155caf8";
const TARGET: &str = "packs/vehicle/models/vehicle/cycles/urban.scape";

/// Speeds in each line of the component.
const LINE: usize = 20;

const HEAD: &str = "\
component urban
    % Urban drive cycle of the US EPA
    % The Urban Dynamometer Driving Schedule, also known as UDDS or LA4: 1369 s in a
    % city, 11.99 km with a highest speed of 56.7 mph and 17 stops. It is the speed that a car
    % has to follow on a test bench.
    %
    % Assumptions: the speed changes in a straight line within each second.
    % Equations: v goes through the published speeds, one for each second. The cycle begins
    % at t_from, so that a run can show a part of it. After its end the car stands.
    % Source: uddscol.txt from the US Environmental Protection Agency, which has the
    % values of 40 CFR part 86, appendix I (a). It is a work of the government of the
    % United States and free of copyright there. Written by cargo xtask drive-cycle.

    parameters
        t_from = {0, 's'};  % Place in the cycle at the start of the run
    end

    parameters(Access = private)
        speeds = {[ ...
";

const TAIL: &str = "], 'mph'};
    end

    outputs
        v = {0, 'm/s'};  % Speed to follow, v:right
    end

    variables(Event = true, Access = private)
        second = floor(t_from / {1, 's'}) + 1;  % The next one of the cycle
    end

    events
        % A solver that takes long steps while the car stands must not miss a hill.
        when edge(second < numel(speeds) && time + t_from >= second * {1, 's'})
            second = second + 1;
        end
    end

    equations
        assert(t_from >= {0, 's'}, 't_from must be 0 s or more');
        v == tablelookup({0:numel(speeds) - 1, 's'}, speeds, time + t_from, extrapolation = nearest);
    end
end
";

/// Fetches the file into a directory, unless it is there, and writes the component.
pub fn update(directory: &str) -> Result<(), String> {
    std::fs::create_dir_all(directory).map_err(|error| format!("{directory}: {error}"))?;
    let path = Path::new(directory).join(NAME);
    if !path.exists() {
        fetch(ADDRESS, &path)?;
    }
    let actual = object_id(&path)?;
    if actual != ID {
        return Err(format!("{} is not the published file: {actual}", path.display()));
    }
    let bytes = std::fs::read(&path).map_err(|error| format!("{NAME}: {error}"))?;
    let text = String::from_utf8_lossy(&bytes);
    let speeds = speeds(&text)?;
    std::fs::write(TARGET, component(&speeds)).map_err(|error| format!("{TARGET}: {error}"))
}

/// The speeds, after two lines of text. There is one for each second.
fn speeds(text: &str) -> Result<Vec<&str>, String> {
    let mut speeds = Vec::new();
    for line in text.lines().skip(2).filter(|line| !line.trim().is_empty()) {
        let (time, speed) = line.trim().split_once('\t').ok_or("a line has no tab")?;
        if time.parse() != Ok(speeds.len()) {
            return Err(format!("second {} is missing before {time}", speeds.len()));
        }
        if !speed.parse().is_ok_and(|speed: f64| (0.0..100.0).contains(&speed)) {
            return Err(format!("`{speed}` is no speed"));
        }
        speeds.push(speed);
    }
    Ok(speeds)
}

fn component(speeds: &[&str]) -> String {
    let mut text = HEAD.to_owned();
    let lines: Vec<String> = speeds.chunks(LINE).map(|line| line.join(", ")).collect();
    let _ = write!(text, "            {}", lines.join(", ...\n            "));
    text + TAIL
}

#[cfg(test)]
mod tests {
    use super::{component, speeds};

    #[test]
    fn every_second_has_a_speed() {
        assert_eq!(speeds("a\nb\n0\t0\r\n1\t2.5\r\n").unwrap(), ["0", "2.5"]);
        assert!(speeds("a\nb\n0\t0\n2\t2.5\n").unwrap_err().contains("second 1"));
        assert!(speeds("a\nb\n0\tfast\n").unwrap_err().contains("fast"));
        assert!(speeds("a\nb\n0 0\n").is_err());
        assert!(component(&["0", "2.5"]).contains("            0, 2.5], 'mph'}"));
    }
}
