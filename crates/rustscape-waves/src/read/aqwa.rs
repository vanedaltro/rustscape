//! The file of Aqwa that ends in `.AH1`.
//!
//! Its angles say by how much a force comes later than the wave at the centre of
//! mass of the body, not at the origin.

use rustscape_ir::Diagnostic;

use super::text::{Lines, whole};
use super::{LARGEST, MOST_BODIES, too_large};
use crate::coefficients::{Body, Coefficients};
use crate::numbers::{Complex, Matrix};
use crate::wave_number;

/// Reads the coefficients from the file of Aqwa that ends in `.AH1`.
///
/// # Errors
/// Fails if the text is damaged or has something that is not supported.
pub fn read_aqwa(text: &str) -> Result<Coefficients, Diagnostic> {
    let mut lines = Lines::new("the file of Aqwa", text);
    let mut remarks = String::new();
    while let Some(line) = lines.peek().filter(|own| own.trim_start().starts_with('*')) {
        remarks.push_str(line);
        lines.at += 1;
    }
    let (count, directions, frequencies) = lists(&mut lines)?;
    let size = 6 * count;
    if (frequencies.len() * size * size).max(directions.len() * size * frequencies.len()) > LARGEST
    {
        return Err(too_large());
    }
    let row = vec![Complex::ZERO; frequencies.len()];
    let mut own = Coefficients {
        source: "Aqwa".to_owned(),
        density: 0.0,
        gravity: 0.0,
        depth: 0.0,
        bodies: (1..=count).map(|own| Body::new(format!("body{own}"))).collect(),
        added_mass: vec![Matrix::zeros(size, size); frequencies.len()],
        damping: vec![Matrix::zeros(size, size); frequencies.len()],
        added_mass_infinite: None,
        added_mass_zero: None,
        excitation: vec![vec![row; size]; directions.len()],
        directions: directions.iter().map(|own| own.to_radians()).collect(),
        frequencies,
        froude_krylov: None,
    };
    let mut seen = Vec::new();
    while let Some(line) = lines.next() {
        // Words of a section, and numbers of one that has no meaning here.
        let word = line.trim();
        if word.starts_with(|own: char| own.is_ascii_uppercase()) {
            section(&mut lines, &mut own, word)?;
            seen.push(word);
        }
    }
    let wanted = ["GENERAL", "COG", "ADDEDMASS", "DAMPING", "FORCERAO"];
    if let Some(missing) = wanted.iter().find(|own| !seen.contains(own)) {
        return Err(lines.wrong(format!("the section {missing} is missing")));
    }
    // Aqwa repeats the direction -180 degrees as 180 degrees.
    if let [first, .., last] = own.directions[..]
        && (last - first - 2.0 * std::f64::consts::PI).abs() < 1e-6
    {
        own.directions.pop();
        own.excitation.pop();
    }
    to_origin(&mut own);
    own.finish()
}

/// The number of bodies, the directions in degrees and the frequencies.
/// Each body has a list of its own, and all must be the same.
fn lists(lines: &mut Lines) -> Result<(usize, Vec<f64>, Vec<f64>), Diagnostic> {
    let mut found: Option<(Vec<f64>, Vec<f64>)> = None;
    let mut count = 0;
    while lines.peek().is_some_and(|own| !own.trim_start().starts_with(char::is_alphabetic)) {
        let line = lines.numbers(3)?;
        let headings = lines.count(line[1], 1000)?;
        let steps = lines.count(line[2], 100_000)?;
        let mut list = line[3..].to_vec();
        while list.len() < headings + steps {
            list.extend(lines.numbers(1)?);
        }
        let frequencies = list.split_off(headings);
        if line[0] != crate::numbers::real(count + 1) || frequencies.len() != steps {
            return Err(lines.wrong("the lists of directions and frequencies are not complete"));
        }
        if found.as_ref().is_some_and(|own| *own != (list.clone(), frequencies.clone())) {
            return Err(lines.wrong("bodies with different frequencies are not supported"));
        }
        found = Some((list, frequencies));
        count += 1;
        if count > MOST_BODIES {
            return Err(too_large());
        }
    }
    let (directions, frequencies) =
        found.ok_or_else(|| lines.wrong("the lists of frequencies are missing"))?;
    Ok((count, directions, frequencies))
}

fn section(lines: &mut Lines, own: &mut Coefficients, word: &str) -> Result<(), Diagnostic> {
    let count = own.bodies.len();
    let point = |line: &[f64]| [line[1], line[2], line[3]];
    match word {
        "GENERAL" => {
            for _ in 0..count {
                let line = lines.numbers(4)?;
                // The first number is that of the body, which old versions do not write.
                (own.depth, own.density, own.gravity) = (line[1], line[2], line[3]);
            }
        }
        "COG" => {
            for body in &mut own.bodies {
                body.centre_of_gravity = Some(point(&lines.numbers(4)?));
                body.reference = body.centre_of_gravity;
            }
        }
        "COB" => {
            for body in &mut own.bodies {
                body.centre_of_buoyancy = Some(point(&lines.numbers(4)?));
            }
        }
        "DISPLACEMENT" => {
            for body in &mut own.bodies {
                body.volume = Some(lines.numbers(2)?[1]);
            }
        }
        "HYDSTIFFNESS" => {
            for body in &mut own.bodies {
                body.stiffness = Some(block(lines, 1)?.1);
            }
        }
        "ADDEDMASS" | "DAMPING" => {
            let list = if word == "DAMPING" { &mut own.damping } else { &mut own.added_mass };
            blocks(lines, list, count)?;
        }
        "ADDEDMASS_LF" | "ADDEDMASS_HF" => {
            let mut list = [Matrix::zeros(6 * count, 6 * count)];
            blocks(lines, &mut list, count)?;
            let [whole] = list;
            if word == "ADDEDMASS_HF" {
                own.added_mass_infinite = Some(whole);
            } else {
                own.added_mass_zero = Some(whole);
            }
        }
        "FORCERAO" => {
            for _ in 0..count * own.directions.len() * own.frequencies.len() {
                waves(lines, own)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Reads six rows. The first one begins with whole numbers from one, which
/// come back counted from zero.
fn block(lines: &mut Lines, places: usize) -> Result<(Vec<usize>, Matrix), Diagnostic> {
    let mut own = Matrix::zeros(6, 6);
    let mut place = Vec::new();
    for row in 0..6 {
        let from = if row == 0 { places } else { 0 };
        let line = lines.numbers(from + 6)?;
        if row == 0 {
            place = index(lines, &line[..places])?;
        }
        for column in 0..6 {
            own[(row, column)] = line[from + column];
        }
    }
    Ok((place, own))
}

fn index(lines: &Lines, list: &[f64]) -> Result<Vec<usize>, Diagnostic> {
    let one = |own: &f64| whole(*own).and_then(|own| own.checked_sub(1));
    list.iter().map(one).collect::<Option<_>>().ok_or_else(|| lines.wrong("a number should count"))
}

/// Reads the blocks of a section into one matrix for each frequency. If the
/// bodies were computed without what they do to each other, the file has only
/// the blocks of each body with itself.
fn blocks(lines: &mut Lines, list: &mut [Matrix], count: usize) -> Result<(), Diagnostic> {
    let steps = list.len();
    // Sections with one matrix have no number for the frequency.
    let places = if steps == 1 && lines.peek().is_some_and(short) { 2 } else { 3 };
    let mut seen = vec![0; count * count];
    while lines.peek().is_some_and(|own| !own.trim_start().starts_with(char::is_alphabetic)) {
        let (place, values) = block(lines, places)?;
        let (force, motion) = (place[0], place[1]);
        let step = place.get(2).copied().unwrap_or(0);
        if force >= count || motion >= count || step >= steps {
            return Err(lines.wrong("there is no such body or frequency"));
        }
        for row in 0..6 {
            for column in 0..6 {
                list[step][(6 * force + row, 6 * motion + column)] = values[(row, column)];
            }
        }
        seen[force * count + motion] += 1;
    }
    let complete =
        |(pair, own): (usize, &usize)| *own == steps || (*own == 0 && pair / count != pair % count);
    if !seen.iter().enumerate().all(complete) {
        return Err(lines.wrong("the blocks of the bodies are not complete"));
    }
    Ok(())
}

/// Whether the first line of a block has the numbers of two bodies only.
fn short(line: &str) -> bool {
    line.split_whitespace().count() == 8
}

/// Reads two lines: sizes, and by how many degrees the forces come later.
fn waves(lines: &mut Lines, own: &mut Coefficients) -> Result<(), Diagnostic> {
    let sizes = lines.numbers(9)?;
    let [body, heading, step] = index(lines, &sizes[..3])?[..] else {
        return Err(lines.wrong("a body, a direction and a frequency should be here"));
    };
    let angles = lines.numbers(6)?;
    let list = own.excitation.get_mut(heading).ok_or_else(|| lines.wrong("no such direction"))?;
    for motion in 0..6 {
        let row = list.get_mut(6 * body + motion).and_then(|row| row.get_mut(step));
        *row.ok_or_else(|| lines.wrong("no such body or frequency"))? =
            Complex::polar(sizes[3 + motion], -angles[motion].to_radians());
    }
    Ok(())
}

/// Counts the time from the crest at the origin instead of at each body.
fn to_origin(own: &mut Coefficients) {
    for (heading, direction) in own.directions.iter().enumerate() {
        let (sine, cosine) = libm::sincos(*direction);
        for (place, row) in own.excitation[heading].iter_mut().enumerate() {
            let [x, y, _] = own.bodies[place / 6].reference.unwrap_or_default();
            for (value, frequency) in row.iter_mut().zip(&own.frequencies) {
                let number = wave_number(*frequency, own.depth, own.gravity);
                *value = *value * Complex::polar(1.0, -number * (x * cosine + y * sine));
            }
        }
    }
}
