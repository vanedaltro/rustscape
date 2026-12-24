//! Designs: which values a study tries.
//!
//! The names are those of adjustable parameters and inputs, and all values are
//! in SI units.

use rustscape::analysis::{Design, Distribution};
use rustscape::session::Outcome;

use crate::foreign::{Buffer, Give, In, Items, Made, Numbers, Out, Texts};
use crate::object::Opaque;
use crate::status::{call, invalid, rustscape_status};

/// The samples of a study.
pub struct rustscape_design {
    _private: [u8; 0],
}

impl Opaque for rustscape_design {
    type Value = Design;
    const NAME: &'static str = "design";
}

/// Makes a design with every combination of some values. The last name changes
/// fastest.
///
/// `values` has a list for each name, and `value_counts` says how long each is.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_design_grid(
    names: Texts,
    values: Items<Numbers>,
    value_counts: Items<usize>,
    name_count: usize,
    design: Made<rustscape_design>,
) -> rustscape_status {
    call(|| {
        design.clear("design")?;
        let names = names.get(name_count, "names")?;
        let lists = values.get(name_count, "values")?;
        let counts = value_counts.get(name_count, "value_counts")?;
        let axes = names.into_iter().zip(lists.iter().zip(counts));
        let axes = axes.map(|(name, (list, count))| Ok((name, list.get(*count, "values")?)));
        design.put(Design::grid(&axes.collect::<Outcome<Vec<_>>>()?));
        Ok(())
    })
}

/// Makes a design from a table with a row for each sample and a column for each
/// name, row after row.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_design_list(
    names: Texts,
    name_count: usize,
    rows: Numbers,
    row_count: usize,
    design: Made<rustscape_design>,
) -> rustscape_status {
    call(|| {
        design.clear("design")?;
        let names = names.get(name_count, "names")?;
        if names.is_empty() {
            return Err(invalid("a list of samples needs at least one name"));
        }
        let count = name_count.checked_mul(row_count);
        let count = count.ok_or_else(|| invalid("the table is larger than the memory"))?;
        let rows = rows.get(count, "rows")?.chunks(name_count).map(<[f64]>::to_vec);
        design.put(Design::list(&names, rows.collect()));
        Ok(())
    })
}

/// Shapes of distributions.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum rustscape_distribution_kind {
    /// Every value between both bounds is equally likely. `centre` and
    /// `deviation` are not used.
    Uniform = 0,
    /// The normal distribution with a mean and a standard deviation.
    Normal = 1,
    /// Positive values whose natural logarithm is normal. `centre` is the
    /// median, and `deviation` the standard deviation of the logarithm.
    LogNormal = 2,
}

/// How a random value is distributed. This struct will never change.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_distribution {
    /// One of `rustscape_distribution_kind`.
    pub kind: i32,
    /// The mean or median.
    pub centre: f64,
    /// The standard deviation.
    pub deviation: f64,
    /// The lowest value; `-INFINITY` if there is none.
    pub lower: f64,
    /// The highest value; `INFINITY` if there is none.
    pub upper: f64,
}

fn distribution(own: &rustscape_distribution) -> Outcome<Distribution> {
    const UNIFORM: i32 = rustscape_distribution_kind::Uniform as i32;
    const NORMAL: i32 = rustscape_distribution_kind::Normal as i32;
    const LOG_NORMAL: i32 = rustscape_distribution_kind::LogNormal as i32;
    let shape = match own.kind {
        UNIFORM => return Ok(Distribution::uniform(own.lower, own.upper)),
        NORMAL => Distribution::normal(own.centre, own.deviation),
        LOG_NORMAL => Distribution::log_normal(own.centre, own.deviation),
        kind => return Err(invalid(format!("{kind} is no `rustscape_distribution_kind`"))),
    };
    Ok(shape.within(own.lower, own.upper))
}

/// Makes a design with independent random values. The same seed always gives
/// the same samples.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_design_random(
    seed: u64,
    sample_count: usize,
    names: Texts,
    distributions: Items<rustscape_distribution>,
    name_count: usize,
    design: Made<rustscape_design>,
) -> rustscape_status {
    call(|| {
        design.clear("design")?;
        let names = names.get(name_count, "names")?;
        let shapes = distributions.get(name_count, "distributions")?.iter().map(distribution);
        let shapes = shapes.collect::<Outcome<Vec<_>>>()?;
        let pairs: Vec<_> = names.into_iter().zip(shapes).collect();
        design.put(Design::random(seed, sample_count, &pairs));
        Ok(())
    })
}

/// Gives the number of samples.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_design_count(
    design: In<rustscape_design>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(design.get()?.len(), "count"))
}

/// Copies the values of a sample in the order of the names. `values` has room
/// for `capacity` numbers, and `count` gets the number of values. If `values` is
/// null, only `count` is written.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_design_sample(
    design: In<rustscape_design>,
    index: usize,
    values: Buffer,
    capacity: usize,
    count: Out<usize>,
) -> rustscape_status {
    call(|| {
        let sample = design.get()?.sample(index);
        let sample = sample.ok_or_else(|| invalid(format!("there is no sample {index}")))?;
        values.fill(capacity, &count, &sample)
    })
}

/// Releases a design.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_design_release(design: Give<rustscape_design>) -> rustscape_status {
    call(|| design.release())
}
