//! Loads a library and reads what it says about its models.

#![allow(unsafe_code, reason = "loading a library and reading its tables")]
#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

#[cfg(any(unix, windows))]
use libloading::Library;

#[cfg(not(any(unix, windows)))]
use super::absent::Library;
use std::ffi::{c_char, c_void};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use super::{callback, raw};
use crate::description::{
    Delay, Description, Node, Noise, NoiseLaw, Quantity, SUPPORTED, Slope, ValueKind, Version,
};

/// More than any compact model needs, but little enough to read quickly.
const MOST_MODELS: u32 = 1000;
const MOST_NODES: u32 = 4096;
const MOST_ITEMS: u32 = 1 << 20;
const MOST_LIMITERS: u32 = 1000;
const LONGEST_TEXT: usize = 1 << 16;
const LARGEST_MEMORY: u32 = 1 << 28;

/// Why a library cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// It has another version of the interface.
    Version(Version),
    /// Anything else.
    Other(String),
}

impl From<String> for Refusal {
    fn from(text: String) -> Self {
        Self::Other(text)
    }
}

type Read<T> = Result<T, String>;

/// A loaded library.
#[derive(Debug)]
pub struct Loaded {
    library: Library,
    pub version: Version,
    /// The file as the user has named it.
    pub path: PathBuf,
    /// Limiters that this simulator does not have.
    pub unknown_limiters: Vec<String>,
}

/// The functions of a model. They can be called while the library is loaded.
#[derive(Debug, Clone, Copy)]
pub(super) struct Calls {
    pub access: raw::Access,
    pub setup_model: raw::SetupModel,
    pub setup_instance: raw::SetupInstance,
    pub evaluate: raw::Evaluate,
    pub load_noise: Option<raw::LoadNoise>,
    pub load_residuals: [raw::LoadResidual; 2],
    pub load_resistive: raw::LoadSlopes,
    pub load_reactive: raw::LoadScaledSlopes,
    pub is_given_in_model: raw::IsGiven,
    pub is_given_in_instance: raw::IsGiven,
}

/// Where things are in the memory of an instance, in bytes. All were checked.
#[derive(Debug, Clone, Default)]
pub(super) struct Layout {
    pub instance: usize,
    pub model: usize,
    pub node_mapping: usize,
    pub slope_pointers: usize,
    /// For each slope, the pointer to its reactive part.
    pub reactive_pointers: Vec<Option<usize>>,
    pub collapsed: usize,
    pub states: usize,
    pub step_bound: Option<usize>,
    /// The time and the longest time of each delay.
    pub delays: Vec<(usize, Option<usize>)>,
}

/// A model in a library, which stays loaded while this exists.
#[derive(Debug, Clone)]
pub struct Model {
    pub description: Arc<Description>,
    pub(super) calls: Calls,
    pub(super) layout: Arc<Layout>,
    pub library: Arc<Loaded>,
}

/// Only one thread at a time prepares a library.
static PREPARING: Mutex<()> = Mutex::new(());

impl Loaded {
    /// The address of something that the library makes public.
    fn find<T>(&self, name: &str) -> Read<Option<*mut T>> {
        // SAFETY: the symbol is only used as an address here.
        let found = unsafe { self.library.get::<*mut T>(name.as_bytes()) };
        let Ok(address) = found.map(|symbol| *symbol) else { return Ok(None) };
        if address.is_null() || !address.is_aligned() {
            return Err(format!("`{name}` has no valid address"));
        }
        Ok(Some(address))
    }

    fn number(&self, name: &str) -> Read<Option<u32>> {
        let found = self.find::<u32>(name)?;
        // SAFETY: the interface declares a number of 32 bits under this name. The
        // address is valid while the library is loaded, and aligned.
        Ok(found.map(|address| unsafe { address.read() }))
    }

    fn version(&self) -> Read<Version> {
        let part = |name| {
            self.number(name)?.ok_or_else(|| {
                format!("it is no library of compiled models, since it has no `{name}`")
            })
        };
        Ok(Version(part("OSDI_VERSION_MAJOR")?, part("OSDI_VERSION_MINOR")?))
    }

    /// Gives the library our functions for messages and limits. This happens
    /// before its first function is called; later, everything has its value
    /// already and nothing is written.
    fn prepare(&mut self) -> Read<()> {
        let put = |place: *mut *const c_void, value: *const c_void| {
            // SAFETY: `place` is the address of a pointer that the interface
            // wants to be set by the simulator. It is aligned, and `PREPARING`
            // is locked, so that no other thread writes it.
            unsafe {
                if place.read() != value {
                    place.write(value);
                }
            }
        };
        if let Some(place) = self.find::<*const c_void>("osdi_log")? {
            put(place, callback::log as *const c_void);
        }
        let count = self.number("OSDI_LIM_TABLE_LEN")?.unwrap_or(0);
        let table = self.find::<raw::Limiter>("OSDI_LIM_TABLE")?;
        let Some(table) = table.filter(|_| count > 0) else { return Ok(()) };
        if count > MOST_LIMITERS {
            return Err(format!("it has {count} limiters, more than {MOST_LIMITERS}"));
        }
        for index in 0..count as usize {
            let entry = table.wrapping_add(index);
            // SAFETY: the library says that the table has more entries than
            // `index`, and the address of the table is aligned.
            let limiter = unsafe { entry.read() };
            let name = name(limiter.name, "a limiter")?;
            match callback::limiter(&name, limiter.count) {
                Some(function) => {
                    // SAFETY: as above. This only calculates an address.
                    put(unsafe { &raw mut (*entry).function }, function);
                }
                None => self.unknown_limiters.push(name),
            }
        }
        Ok(())
    }

    fn descriptors(&self) -> Read<Vec<raw::Descriptor>> {
        let count =
            self.number("OSDI_NUM_DESCRIPTORS")?.ok_or("it has no `OSDI_NUM_DESCRIPTORS`")?;
        if count == 0 || count > MOST_MODELS {
            return Err(format!("it has {count} models, not 1 to {MOST_MODELS}"));
        }
        let size =
            self.number("OSDI_DESCRIPTOR_SIZE")?.ok_or("it has no `OSDI_DESCRIPTOR_SIZE`")?;
        let size = size as usize;
        // What this version has at least.
        let least = if self.version == SUPPORTED[0] {
            std::mem::offset_of!(raw::Descriptor, flags)
        } else {
            std::mem::offset_of!(raw::Descriptor, slope_places)
        };
        if size < least || size > 16 * least || !size.is_multiple_of(align_of::<raw::Descriptor>())
        {
            return Err(format!(
                "its descriptions of models have {size} bytes, but version {} needs {least}",
                self.version
            ));
        }
        let first = self.find::<raw::Descriptor>("OSDI_DESCRIPTORS")?;
        let first = first.ok_or("it has no `OSDI_DESCRIPTORS`")?;
        let read = |index: usize| {
            let mut own = std::mem::MaybeUninit::<raw::Descriptor>::zeroed();
            let from = first.cast::<u8>().wrapping_add(index * size);
            // SAFETY: the library says that so many descriptions with this
            // size follow each other at this address. The copy is at most
            // as large as ours. All fields may be zero: they are numbers, raw
            // pointers and optional functions.
            unsafe {
                std::ptr::copy_nonoverlapping(from, own.as_mut_ptr().cast::<u8>(), least);
                own.assume_init()
            }
        };
        Ok((0..count as usize).map(read).collect())
    }
}

/// Loads a library and reads its models. Its code runs from now on. `shown` is
/// its name in messages.
pub fn load(path: &Path, shown: &Path) -> Result<Vec<Model>, Refusal> {
    // SAFETY: loading runs code of the library, whose behaviour nobody can
    // check. The user asked for this by naming the file.
    let library = unsafe { Library::new(path) };
    let library =
        library.map_err(|problem| format!("it cannot be loaded: {}", reason(&problem)))?;
    let _alone = PREPARING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut loaded = Loaded {
        library,
        version: Version(0, 0),
        path: shown.to_owned(),
        unknown_limiters: Vec::new(),
    };
    loaded.version = loaded.version()?;
    if !SUPPORTED.contains(&loaded.version) {
        return Err(Refusal::Version(loaded.version));
    }
    loaded.prepare()?;
    let descriptors = loaded.descriptors()?;
    let loaded = Arc::new(loaded);
    let mut models: Vec<Model> = Vec::new();
    for descriptor in &descriptors {
        let model = model(descriptor, &loaded)?;
        let name = &model.description.name;
        if models.iter().any(|other| other.description.name == *name) {
            return Err(Refusal::Other(format!("it has two models with the name `{name}`")));
        }
        models.push(model);
    }
    Ok(models)
}

/// What the system says about a library that it does not load.
fn reason(problem: &libloading::Error) -> String {
    let inner = std::error::Error::source(problem);
    inner.map_or_else(|| problem.to_string(), ToString::to_string)
}

/// Copies a table of the library.
fn list<T: Copy>(place: *const T, count: u32, most: u32, what: &str) -> Read<Vec<T>> {
    if count == 0 {
        return Ok(Vec::new());
    }
    if count > most {
        return Err(format!("it has {count} {what}, more than {most}"));
    }
    if place.is_null() || !place.is_aligned() {
        return Err(format!("its {what} have no valid address"));
    }
    let read = |index: usize| {
        // SAFETY: the library says that so many entries follow each other at
        // this address, which is neither null nor misaligned. The types that are
        // read have no invalid values.
        unsafe { place.add(index).read() }
    };
    Ok((0..count as usize).map(read).collect())
}

/// Reads a text; none is an empty one.
fn text(place: *const c_char, what: &str) -> Read<String> {
    // SAFETY: the interface makes all texts of a library end with a zero.
    let bytes = unsafe { callback::text(place, LONGEST_TEXT) }.unwrap_or_default();
    if bytes.len() == LONGEST_TEXT {
        return Err(format!("the text for {what} does not end"));
    }
    String::from_utf8(bytes).map_err(|_| format!("the text for {what} is not in UTF-8"))
}

fn name(place: *const c_char, what: &str) -> Read<String> {
    let name = text(place, what)?;
    if name.is_empty() || name.chars().any(char::is_control) {
        return Err(format!("the name of {what} is empty or has invalid characters"));
    }
    Ok(name)
}

fn model(descriptor: &raw::Descriptor, library: &Arc<Loaded>) -> Read<Model> {
    let own = name(descriptor.name, "a model")?;
    let within = |problem: String| format!("model `{own}`: {problem}");
    let description = describe(&own, descriptor, library.version).map_err(within)?;
    let layout = layout(descriptor, &description).map_err(within)?;
    let calls = calls(descriptor).map_err(within)?;
    if !description.noise.is_empty() && calls.load_noise.is_none() {
        return Err(within("it has no function `load_noise`".to_owned()));
    }
    Ok(Model {
        description: Arc::new(description),
        calls,
        layout: Arc::new(layout),
        library: Arc::clone(library),
    })
}

fn calls(own: &raw::Descriptor) -> Read<Calls> {
    fn need<T>(function: Option<T>, name: &str) -> Read<T> {
        function.ok_or_else(|| format!("it has no function `{name}`"))
    }
    Ok(Calls {
        access: need(own.access, "access")?,
        setup_model: need(own.setup_model, "setup_model")?,
        setup_instance: need(own.setup_instance, "setup_instance")?,
        evaluate: need(own.evaluate, "eval")?,
        load_noise: own.load_noise,
        load_residuals: [
            need(own.load_residual_resistive, "load_residual_resist")?,
            need(own.load_residual_reactive, "load_residual_react")?,
        ],
        load_resistive: need(own.load_slopes_resistive, "load_jacobian_resist")?,
        load_reactive: need(own.load_slopes_reactive, "load_jacobian_react")?,
        is_given_in_model: need(own.is_given_in_model, "given_flag_model")?,
        is_given_in_instance: need(own.is_given_in_instance, "given_flag_instance")?,
    })
}

/// The position of a node, or `None` for the reference.
fn node(number: u32, count: usize, what: &str) -> Read<Option<usize>> {
    if number == raw::NONE {
        return Ok(None);
    }
    let index = number as usize;
    if index < count {
        Ok(Some(index))
    } else {
        Err(format!("{what} names node {number} of {count}"))
    }
}

/// The unit of the flows that belong to a potential, or of the potential that
/// belongs to a flow.
fn other_unit(unit: &str) -> &'static str {
    let known = [
        ("V", "A"),
        ("A", "V"),
        ("K", "W"),
        ("W", "K"),
        ("m", "N"),
        ("m/s", "N"),
        ("rad", "N*m"),
        ("rad/s", "N*m"),
    ];
    known.iter().find(|(own, _)| *own == unit).map_or("", |(_, other)| other)
}

fn describe(name_: &str, own: &raw::Descriptor, version: Version) -> Read<Description> {
    let nodes = list(own.nodes, own.node_count, MOST_NODES, "nodes")?;
    let count = nodes.len();
    if own.terminal_count == 0 || own.terminal_count > own.node_count {
        return Err(format!("{} of its {count} nodes are terminals", own.terminal_count));
    }
    let nodes = nodes.into_iter().map(|node| {
        let unit = text(node.units, "the unit of a node")?;
        let residual_unit = text(node.residual_units, "the unit of a flow")?;
        let is_known = !residual_unit.is_empty();
        Ok(Node {
            name: name(node.name, "a node")?,
            // Some compilers do not write it.
            residual_unit: if is_known { residual_unit } else { other_unit(&unit).to_owned() },
            unit,
            is_flow: node.is_flow != 0,
        })
    });
    let slopes = list(own.slopes, own.slope_count, MOST_ITEMS, "derivatives")?;
    let slopes = slopes.into_iter().map(|slope| {
        let place = |number| {
            node(number, count, "a derivative")?.ok_or("a derivative belongs to no node".to_owned())
        };
        Ok(Slope {
            row: place(slope.nodes.first)?,
            column: place(slope.nodes.second)?,
            resistive: slope.flags & raw::RESISTIVE != 0,
            reactive: slope.flags & raw::REACTIVE != 0,
        })
    });
    let collapsible = list(own.collapsible, own.collapsible_count, MOST_ITEMS, "pairs of nodes")?;
    let collapsible = collapsible.into_iter().map(|pair| {
        let first = node(pair.first, count, "a pair")?;
        let second = node(pair.second, count, "a pair")?;
        match (first, second) {
            (Some(first), second) | (second @ None, Some(first)) => Ok((first, second)),
            (None, None) => Err("a pair of nodes has none".to_owned()),
        }
    });
    let (parameters, results) = quantities(own)?;
    let states = own.state_count;
    if states > MOST_ITEMS {
        return Err(format!("it has {states} states, more than {MOST_ITEMS}"));
    }
    let is_newer = version > SUPPORTED[0];
    if is_newer && own.flags & !raw::READS_TIME != 0 {
        return Err(format!("it needs something that is not known here (flags {:#x})", own.flags));
    }
    let delay_count = if is_newer { own.delay_count } else { 0 };
    let delays = list(own.delays, delay_count, MOST_ITEMS, "delays")?;
    let delays = delays.into_iter().map(|delay| {
        let place =
            |number| node(number, count, "a delay")?.ok_or("a delay has no node".to_owned());
        let (input, output) = (place(delay.input)?, place(delay.output)?);
        Ok(Delay { input, output, is_bounded: delay.longest != raw::NONE })
    });
    Ok(Description {
        name: name_.to_owned(),
        nodes: nodes.collect::<Read<_>>()?,
        terminals: own.terminal_count as usize,
        slopes: slopes.collect::<Read<_>>()?,
        collapsible: collapsible.collect::<Read<_>>()?,
        noise: noise(own, count)?,
        parameters,
        results,
        delays: delays.collect::<Read<_>>()?,
        states: states as usize,
        has_step_bound: own.step_bound != raw::NONE,
        reads_time: !is_newer || own.flags & raw::READS_TIME != 0,
    })
}

fn noise(own: &raw::Descriptor, nodes: usize) -> Read<Vec<Noise>> {
    let sources = list(own.noise, own.noise_count, MOST_ITEMS, "sources of noise")?;
    let kinds = list(own.noise_kinds, own.noise_count, MOST_ITEMS, "kinds of noise")?;
    let sources = sources.into_iter().zip(kinds).map(|(source, kind)| {
        Ok(Noise {
            name: name(source.name, "a source of noise")?,
            from: node(source.nodes.first, nodes, "a source of noise")?,
            to: node(source.nodes.second, nodes, "a source of noise")?,
            law: match kind {
                raw::WHITE => NoiseLaw::White,
                raw::FLICKER => NoiseLaw::Flicker,
                raw::TABLE => NoiseLaw::Table,
                other => return Err(format!("it has noise of the unknown kind {other}")),
            },
        })
    });
    sources.collect()
}

/// Parameters and results, which follow each other in one table.
fn quantities(own: &raw::Descriptor) -> Read<(Vec<Quantity>, Vec<Quantity>)> {
    let count = own.parameter_count.checked_add(own.result_count);
    let count = count.ok_or("it has too many parameters")?;
    if own.instance_parameter_count > own.parameter_count {
        return Err("more parameters belong to devices than there are".to_owned());
    }
    let values = list(own.values, count, MOST_ITEMS, "parameters and results")?;
    let mut found = Vec::with_capacity(values.len());
    for (index, value) in values.iter().enumerate() {
        let names = value.others.checked_add(1).ok_or("a parameter has too many names")?;
        let mut names = list(value.names, names, 1000, "names of a parameter")?.into_iter();
        let mut next = || names.next().map(|place| name(place, "a parameter"));
        let own_name = next().ok_or("a parameter has no name")??;
        let others = std::iter::from_fn(next).collect::<Read<Vec<_>>>()?;
        let index = u32::try_from(index).unwrap_or(raw::NONE);
        let owner = if index < own.instance_parameter_count {
            raw::OF_INSTANCE
        } else if index < own.parameter_count {
            raw::OF_MODEL
        } else {
            raw::RESULT
        };
        if value.flags & raw::OWNER != owner {
            return Err(format!("`{own_name}` is not where its kind belongs"));
        }
        let kind = match value.flags & raw::TYPE {
            raw::REAL => ValueKind::Number,
            raw::WHOLE => ValueKind::Whole,
            raw::TEXT => ValueKind::Text,
            _ => return Err(format!("`{own_name}` has an unknown type")),
        };
        if value.length > MOST_ITEMS {
            return Err(format!("`{own_name}` has {} elements", value.length));
        }
        found.push(Quantity {
            description: text(value.description, "a description")?,
            unit: text(value.units, "a unit")?,
            name: own_name,
            others,
            kind,
            length: (value.length > 0).then_some(value.length as usize),
            of_instance: owner == raw::OF_INSTANCE,
        });
    }
    let results = found.split_off(own.parameter_count as usize);
    // Each parameter has a place of its own.
    let needed: usize =
        found.iter().map(|own| own.length.unwrap_or(1).saturating_mul(size_of::<i32>())).sum();
    if needed > own.instance_size as usize + own.model_size as usize {
        return Err(
            "its parameters do not fit into the memory of a device and its model".to_owned()
        );
    }
    Ok((found, results))
}

/// Checks that everything of an instance lies within its memory.
fn layout(own: &raw::Descriptor, known: &Description) -> Read<Layout> {
    if own.instance_size.max(own.model_size) > LARGEST_MEMORY {
        return Err(format!(
            "a device needs {} bytes and its model {}, more than {LARGEST_MEMORY}",
            own.instance_size, own.model_size
        ));
    }
    let size = own.instance_size as usize;
    let place = |offset: u32, item: usize, count: usize, what: &str| {
        let offset = offset as usize;
        let end = item.checked_mul(count).and_then(|length| offset.checked_add(length));
        if count > 0 && (!offset.is_multiple_of(item) || end.is_none_or(|end| end > size)) {
            return Err(format!("{what} at byte {offset} are not within the {size} of a device"));
        }
        Ok(offset)
    };
    let slopes = list(own.slopes, own.slope_count, MOST_ITEMS, "derivatives")?;
    let reactive = slopes.iter().map(|slope| match slope.reactive_pointer {
        raw::NONE if slope.flags & raw::REACTIVE != 0 => {
            Err("a derivative has no place for its reactive part".to_owned())
        }
        raw::NONE => Ok(None),
        offset => place(offset, size_of::<*mut f64>(), 1, "derivatives").map(Some),
    });
    let delays =
        list(own.delays, known.delays.len().try_into().unwrap_or(0), MOST_ITEMS, "delays")?;
    let delays = delays.iter().map(|delay| {
        let longest = (delay.longest != raw::NONE)
            .then(|| place(delay.longest, size_of::<f64>(), 1, "delays"))
            .transpose()?;
        Ok((place(delay.time, size_of::<f64>(), 1, "delays")?, longest))
    });
    let bound = known.has_step_bound;
    let bound = bound.then(|| place(own.step_bound, size_of::<f64>(), 1, "steps")).transpose()?;
    Ok(Layout {
        instance: size,
        model: own.model_size as usize,
        node_mapping: place(own.node_mapping, 4, known.nodes.len(), "nodes")?,
        slope_pointers: place(
            own.slope_pointers,
            size_of::<*mut f64>(),
            known.slopes.len(),
            "derivatives",
        )?,
        reactive_pointers: reactive.collect::<Read<_>>()?,
        collapsed: place(own.collapsed, 1, known.collapsible.len(), "pairs of nodes")?,
        states: place(own.state_numbers, 4, known.states, "states")?,
        step_bound: bound,
        delays: delays.collect::<Read<_>>()?,
    })
}
