//! The output file of WAMIT, version 6 or 7, that ends in `.out`.
//!
//! Its numbers have no units: added mass is divided by the density, damping by
//! density and frequency, and forces by density and gravity.

use std::f64::consts::PI;

use rustscape_ir::Diagnostic;

use super::text::{Lines, number, whole};
use super::{LARGEST, ReadOptions, too_large};
use crate::coefficients::{Body, Coefficients, damaged};
use crate::numbers::{Complex, Matrix};
use crate::unusable;

/// Reads the coefficients from the output file of WAMIT.
///
/// The file has no density, so the options must have it.
///
/// # Errors
/// Fails if the text is damaged or has something that is not supported.
pub fn read_wamit(text: &str, options: &ReadOptions) -> Result<Coefficients, Diagnostic> {
    let density = options.density.ok_or_else(|| {
        unusable("the output of WAMIT does not say how dense the water is")
            .help("give the density, such as 1025 kg/m^3 for sea water")
    })?;
    let mut lines = Lines::new("the output of WAMIT", text);
    let mut own = head(&mut lines, density)?;
    let size = 6 * own.bodies.len();
    while let Some(line) = lines.next() {
        if !line.contains("Wave period") {
            continue;
        }
        // `Wave period = zero   Wavenumber = infinite`: the first word counts.
        let limit = match line.split('=').nth(1).and_then(|own| own.split_whitespace().next()) {
            Some("infinite") => Some(false),
            Some("zero") => Some(true),
            _ => None,
        };
        if own.frequencies.len() * size * size > LARGEST {
            return Err(too_large());
        }
        let frequency = if limit.is_some() {
            1.0
        } else {
            let period = line.split('=').nth(1).unwrap_or_default();
            2.0 * PI / lines.numbers_of(period, 1)?[0]
        };
        lines.find("I     J")?;
        let [added, damping] = matrices(&mut lines, size, limit.is_some())?;
        let scaled = |mut matrix: Matrix, factor: f64| {
            matrix.values_mut().iter_mut().for_each(|own| *own *= factor);
            matrix
        };
        let added = scaled(added, density);
        match limit {
            Some(true) => own.added_mass_infinite = Some(added),
            Some(false) => own.added_mass_zero = Some(added),
            None => {
                own.added_mass.push(added);
                own.damping.push(scaled(damping, density * frequency));
                own.frequencies.push(frequency);
                forces(&mut lines, &mut own)?;
            }
        }
    }
    own.finish()
}

/// Reads what comes before the first period.
fn head(lines: &mut Lines, density: f64) -> Result<Coefficients, Diagnostic> {
    let line = lines.find("Gravity:")?;
    let mut after = line.split(':').skip(1).map(|own| own.split_whitespace().next());
    let mut value = || after.next().flatten().and_then(number);
    let gravity = value().ok_or_else(|| lines.wrong("gravity should be here"))?;
    if value() != Some(1.0) {
        return Err(lines.wrong("only a length scale of 1 is supported"));
    }
    let line = lines.find("Water depth:")?;
    let depth = line.split(':').nth(1).unwrap_or_default().trim();
    let depth =
        if depth.starts_with("infinite") { f64::INFINITY } else { lines.numbers_of(depth, 1)?[0] };
    let mut bodies = Vec::new();
    while let Some(line) = lines.peek() {
        if line.contains("Wave period") {
            break;
        }
        lines.at += 1;
        if line.contains("XBODY") {
            if bodies.len() == super::MOST_BODIES {
                return Err(too_large());
            }
            bodies.push(body(lines, line, bodies.len(), density * gravity)?);
        }
    }
    if bodies.is_empty() {
        return Err(damaged("the output of WAMIT has no body (`XBODY`)"));
    }
    Ok(Coefficients {
        source: "WAMIT".to_owned(),
        density,
        gravity,
        depth,
        bodies,
        frequencies: Vec::new(),
        directions: Vec::new(),
        added_mass: Vec::new(),
        damping: Vec::new(),
        added_mass_infinite: None,
        added_mass_zero: None,
        excitation: Vec::new(),
        froude_krylov: None,
    })
}

/// Reads the block of a body from the line with its place on.
fn body(lines: &mut Lines, line: &str, index: usize, weight: f64) -> Result<Body, Diagnostic> {
    // `XBODY =    0.0000 YBODY =    0.0000 ZBODY =   -0.7200 PHIBODY =   0.0`
    let mut place = [0.0; 4];
    for (own, text) in place.iter_mut().zip(line.split('=').skip(1).chain([""; 4])) {
        *own = lines.numbers_of(text, 1)?[0];
    }
    if place[3] != 0.0 {
        return Err(lines.wrong("a body that is turned (`PHIBODY`) is not supported"));
    }
    let reference = [place[0], place[1], place[2]];
    let mut own = Body::new(format!("body{}", index + 1));
    own.reference = Some(reference);
    let tail = |line: &str| line.split_once(':').map_or_default(|(_, own)| own.to_owned());
    let from = |own: Vec<f64>| std::array::from_fn(|axis| own[axis] + reference[axis]);
    while let Some(line) = lines.peek() {
        if line.contains("XBODY") || line.contains("Wave period") {
            break;
        }
        lines.at += 1;
        if line.contains("Volumes (VOLX") {
            let mut volumes = lines.numbers_of(&tail(line), 3)?;
            volumes.truncate(3);
            volumes.sort_by(f64::total_cmp);
            own.volume = Some(volumes[1]);
        } else if line.contains("Center of Buoyancy") {
            own.centre_of_buoyancy = Some(from(lines.numbers_of(&tail(line), 3)?));
        } else if line.contains("Center of Gravity") {
            own.centre_of_gravity = Some(from(lines.numbers_of(&tail(line), 3)?));
        } else if line.contains("Hydrostatic and gravitational") {
            let mut stiffness = Matrix::zeros(6, 6);
            for (row, from, count) in [(2, 2, 3), (3, 3, 3), (4, 4, 2)] {
                let line = lines.line()?;
                let list = lines.numbers_of(&tail(line), count)?;
                for (column, value) in (from..6).zip(list) {
                    stiffness[(row, column)] = value * weight;
                    // Forces along `z` and moments about `x` and `y` share these.
                    if column < 5 {
                        stiffness[(column, row)] = value * weight;
                    }
                }
            }
            own.stiffness = Some(stiffness);
        }
    }
    Ok(own)
}

/// Reads lines with a row, a column and one or two values.
fn matrices(lines: &mut Lines, size: usize, single: bool) -> Result<[Matrix; 2], Diagnostic> {
    let mut own = [Matrix::zeros(size, size), Matrix::zeros(size, size)];
    let count = if single { 3 } else { 4 };
    while let Some(line) = lines.peek() {
        let list = lines.numbers_of(line, 0)?;
        if list.is_empty() {
            if line.trim().is_empty() && own[0].largest() == 0.0 {
                lines.at += 1;
                continue;
            }
            break;
        }
        lines.at += 1;
        let place = |own: f64| whole(own).and_then(|own| own.checked_sub(1)).filter(|k| *k < size);
        let (Some(row), Some(column), true) =
            (place(list[0]), list.get(1).copied().and_then(place), list.len() >= count)
        else {
            return Err(lines.wrong("a row, a column and values should be here"));
        };
        own[0][(row, column)] = list[2];
        own[1][(row, column)] = if single { 0.0 } else { list[3] };
    }
    Ok(own)
}

/// Reads the wave forces of a frequency, which follow its matrices. Those from
/// the diffraction are preferred to those after Haskind.
fn forces(lines: &mut Lines, own: &mut Coefficients) -> Result<(), Diagnostic> {
    let size = 6 * own.bodies.len();
    let weight = own.density * own.gravity;
    let mut found: Option<(bool, Vec<f64>, Vec<Vec<Complex>>)> = None;
    while let Some(line) = lines.peek() {
        if line.contains("Wave period") {
            break;
        }
        lines.at += 1;
        if !line.contains("EXCITING FORCES AND MOMENTS") {
            continue;
        }
        let diffraction = line.contains("DIFFRACTION");
        let (mut headings, mut list) = (Vec::new(), Vec::new());
        while let Some(line) = lines.peek() {
            let heading = line.contains("Wave Heading");
            if !heading && !line.trim().is_empty() {
                break;
            }
            lines.at += 1;
            if heading {
                let text = line.split(':').nth(1).unwrap_or_default();
                // Counted with all frequencies before it.
                if (list.len() + 1) * size * own.frequencies.len() > LARGEST {
                    return Err(too_large());
                }
                headings.push(lines.numbers_of(text, 1)?[0].to_radians());
                list.push(polar(lines, size, weight)?);
            }
        }
        if diffraction || found.is_none() {
            found = Some((diffraction, headings, list));
        }
    }
    let Some((_, headings, list)) = found else {
        return Err(lines.wrong("a frequency has no exciting forces"));
    };
    if own.frequencies.len() == 1 {
        own.excitation = vec![vec![Vec::new(); size]; headings.len()];
        own.directions = headings;
    } else if own.directions != headings {
        return Err(lines.wrong("the directions differ from those of the first frequency"));
    }
    for (all, list) in own.excitation.iter_mut().zip(list) {
        for (row, value) in all.iter_mut().zip(list) {
            row.push(value);
        }
    }
    Ok(())
}

/// Reads lines with a row, a size and an angle in degrees.
fn polar(lines: &mut Lines, size: usize, weight: f64) -> Result<Vec<Complex>, Diagnostic> {
    lines.find("Mod[")?;
    let mut own = vec![Complex::ZERO; size];
    let mut begun = false;
    while let Some(line) = lines.peek() {
        let list = lines.numbers_of(line, 0)?;
        if list.is_empty() && (begun || !line.trim().is_empty()) {
            break;
        }
        lines.at += 1;
        if list.is_empty() {
            continue;
        }
        begun = true;
        // The sign of the row says which symmetry was used.
        let place = whole(list[0].abs()).and_then(|own| own.checked_sub(1));
        let (Some(place), true) = (place.filter(|own| *own < size), list.len() >= 3) else {
            return Err(lines.wrong("a row, a size and an angle should be here"));
        };
        own[place] = Complex::polar(list[1] * weight, list[2].to_radians());
    }
    Ok(own)
}
