//! One device of a model, with memory of its own.

#![allow(unsafe_code, reason = "calling the functions of a model")]
#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

use std::ffi::{CString, c_char, c_void};
use std::ptr::null_mut;

use super::callback::{self, Heard, Message};
use super::library::Model;
use super::memory::{Memory, Plain};
use super::raw;
use crate::description::{Item, Quantity, ValueKind};

/// What a library may report as wrong with its parameters.
const MOST_ERRORS: u32 = 1000;
const LONGEST_TEXT: usize = 1 << 16;

/// What a device is made of.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    /// Parameters by their position, with all elements of an array.
    pub parameters: Vec<(usize, Vec<Item>)>,
    /// In kelvin.
    pub temperature: f64,
    /// How many terminals are connected; the others are nodes inside.
    pub terminals: usize,
    /// What the simulator says about itself.
    pub simulator: Vec<(String, f64)>,
}

/// Why a device cannot be made.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Problems {
    /// Parameters with a value that the model does not accept.
    pub out_of_range: Vec<usize>,
    /// Anything else.
    pub others: Vec<String>,
}

impl Problems {
    fn is_empty(&self) -> bool {
        self.out_of_range.is_empty() && self.others.is_empty()
    }
}

/// The names and values of the simulator in the form of the interface, for as
/// long as the device exists.
#[derive(Debug)]
struct Simulator {
    _texts: Vec<CString>,
    names: Memory,
    values: Memory,
    /// An empty list.
    none: Memory,
}

impl Simulator {
    fn new(values: &[(String, f64)]) -> Self {
        // A model cannot ask for a name with a zero in it.
        let known = values.iter().filter_map(|(name, value)| {
            CString::new(name.as_str()).ok().map(|name| (name, *value))
        });
        let (texts, values): (Vec<CString>, Vec<f64>) = known.unzip();
        // One more, which stays null, ends the list.
        let names = Memory::new((values.len() + 1) * size_of::<*const c_char>());
        let numbers = Memory::numbers(values.len() + 1);
        for (index, (text, value)) in texts.iter().zip(&values).enumerate() {
            names.write(index * size_of::<*const c_char>(), text.as_ptr());
            numbers.set_number(index, *value);
        }
        let none = Memory::new(size_of::<*const c_char>());
        Self { _texts: texts, names, values: numbers, none }
    }

    fn raw(&self) -> raw::SimulatorValues {
        raw::SimulatorValues {
            names: self.names.address(),
            values: self.values.address(),
            text_names: self.none.address(),
            texts: self.none.address(),
        }
    }
}

/// The resistive or the reactive part of something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    Resistive,
    Reactive,
}

/// A device. After [`Instance::new`], the nodes must be connected before it can
/// be evaluated.
#[derive(Debug)]
pub struct Instance {
    own: Memory,
    shared: Memory,
    simulator: Simulator,
    /// Texts that parameters point to.
    texts: Vec<CString>,
    /// The unknowns by their numbers in the device. The first is the reference.
    unknowns: Memory,
    residuals: Memory,
    slopes: [Memory; 2],
    states: [Memory; 2],
    noise: Memory,
    /// This comes last, so that the library is unloaded after all else is gone.
    model: Model,
}

/// A device, and the parameters that it does not take as given.
type SetUp = (Instance, Vec<usize>);

/// The address that the library gets as the simulator's own. It must hand it
/// back to our functions, which ignore it.
fn handle() -> *mut c_void {
    static HANDLE: u8 = 0;
    (&raw const HANDLE).cast_mut().cast()
}

impl Instance {
    /// Makes a device. Returns also what the model said, and the parameters that
    /// it does not take as given although they are.
    ///
    /// # Errors
    ///
    /// Fails if the model does not accept a value.
    pub fn new(model: &Model, settings: &Settings) -> (Result<SetUp, Problems>, Vec<Message>) {
        let own = Self::empty(model, settings);
        let (result, heard) = callback::listen(|| own.set_up(settings));
        (result, heard.messages)
    }

    /// Sets up a device without any values given, whether the model accepts that
    /// or not, so that the defaults can be read.
    pub fn with_defaults(model: &Model, settings: &Settings) -> Self {
        let own = Self::empty(model, settings);
        let _ = callback::listen(|| {
            let mut problems = Problems::default();
            own.set_up_model(&mut problems);
            // A default outside of its range does not hide the other defaults.
            if problems.others.is_empty() {
                own.set_up_device(settings, &mut problems);
            }
        });
        own
    }

    fn empty(model: &Model, settings: &Settings) -> Self {
        Self {
            own: Memory::new(model.layout.instance),
            shared: Memory::new(model.layout.model),
            simulator: Simulator::new(&settings.simulator),
            texts: Vec::new(),
            unknowns: Memory::numbers(1),
            residuals: Memory::numbers(1),
            slopes: [(); 2].map(|()| Memory::numbers(model.description.slopes.len())),
            states: [(); 2].map(|()| Memory::numbers(model.description.states)),
            noise: Memory::numbers(model.description.noise.len()),
            model: model.clone(),
        }
    }

    fn set_up(mut self, settings: &Settings) -> Result<SetUp, Problems> {
        let mut problems = Problems::default();
        let mut unnoticed = Vec::new();
        for (index, items) in &settings.parameters {
            match self.set(*index, items) {
                Ok(true) => {}
                Ok(false) => unnoticed.push(*index),
                Err(problem) => problems.others.push(problem),
            }
        }
        if !problems.is_empty() {
            return Err(problems);
        }
        let problems = self.call_setup(settings);
        if problems.is_empty() { Ok((self, unnoticed)) } else { Err(problems) }
    }

    fn call_setup(&self, settings: &Settings) -> Problems {
        let mut problems = Problems::default();
        self.set_up_model(&mut problems);
        if problems.is_empty() {
            self.set_up_device(settings, &mut problems);
        }
        if !self.is_intact() {
            problems.others.push("it wrote to memory that is not its own".to_owned());
        }
        problems
    }

    fn set_up_model(&self, problems: &mut Problems) {
        let mut simulator = self.simulator.raw();
        let calls = self.model.calls;
        self.answer(problems, |answer| {
            // SAFETY: the memory of the model has the size that the library asks
            // for, the lists of the simulator end as the interface wants, and
            // both live as long as the device.
            unsafe {
                (calls.setup_model)(handle(), self.shared.address(), &raw mut simulator, answer);
            }
        });
    }

    fn set_up_device(&self, settings: &Settings, problems: &mut Problems) {
        let mut simulator = self.simulator.raw();
        let calls = self.model.calls;
        let terminals = u32::try_from(settings.terminals).unwrap_or(raw::NONE);
        self.answer(problems, |answer| {
            // SAFETY: as in `set_up_model`, and the same holds for the memory of the device.
            unsafe {
                (calls.setup_instance)(
                    handle(),
                    self.own.address(),
                    self.shared.address(),
                    settings.temperature,
                    terminals,
                    &raw mut simulator,
                    answer,
                );
            }
        });
    }

    /// Calls a part of the setup and reads what is wrong.
    fn answer(&self, problems: &mut Problems, call: impl FnOnce(*mut raw::SetupAnswer)) {
        let mut answer = raw::SetupAnswer { flags: 0, count: 0, errors: null_mut() };
        call(&raw mut answer);
        // The list was made by the allocator of the library, which nobody else
        // can use. It is short, and there is one only for a wrong value.
        if answer.count > 0 && !answer.errors.is_null() && answer.errors.is_aligned() {
            for index in 0..answer.count.min(MOST_ERRORS) as usize {
                // SAFETY: the library says that the list has more entries than
                // `index`, at an address that is neither null nor misaligned.
                let error = unsafe { answer.errors.add(index).read() };
                let parameter = error.parameter as usize;
                if error.code == raw::OUT_OF_RANGE
                    && parameter < self.model.description.parameters.len()
                {
                    problems.out_of_range.push(parameter);
                } else {
                    problems.others.push(format!("the setup reports the error {}", error.code));
                }
            }
        } else if answer.count > 0 {
            problems.others.push("the setup reports errors without a list".to_owned());
        }
        if answer.flags & raw::FATAL != 0 {
            problems.others.push("the setup ended with a fatal error".to_owned());
        }
    }

    /// Where a value is: the memory and the offset in it.
    fn place(&self, index: usize, quantity: &Quantity, access: u32) -> Option<(&Memory, usize)> {
        let access = access | if quantity.of_instance { raw::INSTANCE } else { 0 };
        let id = u32::try_from(index).ok()?;
        // SAFETY: both are the memory that the library asked for, and `id` is the
        // number of one of its parameters or results.
        let place = unsafe {
            (self.model.calls.access)(self.own.address(), self.shared.address(), id, access)
        };
        let count = quantity.length.unwrap_or(1);
        [&self.own, &self.shared].into_iter().find_map(|memory| {
            let offset = match quantity.kind {
                ValueKind::Number => memory.offset_of::<f64>(place.cast(), count),
                ValueKind::Whole => memory.offset_of::<i32>(place.cast(), count),
                ValueKind::Text => memory.offset_of::<*const c_char>(place.cast(), count),
            };
            offset.map(|offset| (memory, offset))
        })
    }

    /// Gives a parameter a value. Returns whether the model knows afterwards
    /// that it was given.
    fn set(&mut self, index: usize, items: &[Item]) -> Result<bool, String> {
        let description = std::sync::Arc::clone(&self.model.description);
        let quantity = &description.parameters[index];
        let name = &quantity.name;
        let mut texts = Vec::new();
        let (memory, offset) = self
            .place(index, quantity, raw::SET)
            .ok_or_else(|| format!("it gives no valid place for the parameter `{name}`"))?;
        if items.len() != quantity.length.unwrap_or(1) {
            return Err(format!("`{name}` has {} elements", quantity.length.unwrap_or(1)));
        }
        for (k, item) in items.iter().enumerate() {
            match (quantity.kind, item) {
                (ValueKind::Number, Item::Number(value)) => put(memory, offset, k, *value),
                (ValueKind::Whole, Item::Whole(value)) => put(memory, offset, k, *value),
                (ValueKind::Text, Item::Text(value)) => {
                    let text = CString::new(value.as_str())
                        .map_err(|_| format!("the text for `{name}` contains a zero"))?;
                    put(memory, offset, k, text.as_ptr());
                    texts.push(text);
                }
                _ => return Err(format!("the value for `{name}` has another type")),
            }
        }
        self.texts.extend(texts);
        let id = u32::try_from(index).unwrap_or(raw::NONE);
        let calls = &self.model.calls;
        // SAFETY: as in `place`.
        let given = unsafe {
            if quantity.of_instance {
                (calls.is_given_in_instance)(self.own.address(), id)
            } else {
                (calls.is_given_in_model)(self.shared.address(), id)
            }
        };
        Ok(given != 0)
    }

    /// The value of a parameter, or of a result by its position after them.
    pub fn read(&self, index: usize) -> Option<Vec<Item>> {
        let known = &self.model.description;
        let quantity = match index.checked_sub(known.parameters.len()) {
            None => &known.parameters[index],
            Some(result) => known.results.get(result)?,
        };
        let (memory, offset) = self.place(index, quantity, 0)?;
        let item = |k: usize| match quantity.kind {
            ValueKind::Number => Item::Number(memory.read(offset + k * size_of::<f64>())),
            ValueKind::Whole => Item::Whole(memory.read(offset + k * size_of::<i32>())),
            ValueKind::Text => {
                let text: *const c_char = memory.read(offset + k * size_of::<*const c_char>());
                // SAFETY: a text of a model is null or ends with a zero.
                let bytes = unsafe { callback::text(text, LONGEST_TEXT) }.unwrap_or_default();
                Item::Text(String::from_utf8_lossy(&bytes).into_owned())
            }
        };
        Some((0..quantity.length.unwrap_or(1)).map(item).collect())
    }

    /// Whether the library has written only where it may.
    pub fn is_intact(&self) -> bool {
        self.own.is_intact() && self.shared.is_intact()
    }

    /// Which pairs of nodes the setup has made one.
    pub fn collapsed(&self) -> Vec<bool> {
        let place = self.model.layout.collapsed;
        (0..self.model.description.collapsible.len())
            .map(|k| self.own.read::<u8>(place + k) != 0)
            .collect()
    }

    /// Says for each node which unknown it is, counted from zero, or that it is
    /// the reference.
    pub fn connect(&mut self, unknowns: &[Option<usize>]) {
        let count = unknowns.iter().flatten().max().map_or(0, |last| last + 1);
        self.unknowns = Memory::numbers(count + 1);
        self.residuals = Memory::numbers(count + 1);
        let layout = &self.model.layout;
        for (k, unknown) in unknowns.iter().enumerate().take(self.model.description.nodes.len()) {
            let number = unknown.map_or(0, |index| u32::try_from(index + 1).unwrap_or(0));
            self.own.write(layout.node_mapping + k * size_of::<u32>(), number);
        }
        for k in 0..self.model.description.states {
            self.own.write(layout.states + k * size_of::<u32>(), u32::try_from(k).unwrap_or(0));
        }
        for (k, reactive) in layout.reactive_pointers.iter().enumerate() {
            let slot = |part: usize| self.slopes[part].address::<f64>().wrapping_add(k);
            self.own.write(layout.slope_pointers + k * size_of::<*mut f64>(), slot(0));
            if let Some(place) = reactive {
                self.own.write(*place, slot(1));
            }
        }
    }

    /// Calculates for the values of the unknowns, one for each that
    /// [`Instance::connect`] has named. Returns the flags of the answer.
    pub fn evaluate(&self, flags: u32, time: f64, values: &[f64]) -> (u32, Heard) {
        for (k, value) in values.iter().enumerate() {
            self.unknowns.set_number(k + 1, *value);
        }
        self.states.iter().for_each(Memory::clear_numbers);
        let mut question = raw::Question {
            simulator: self.simulator.raw(),
            time,
            unknowns: self.unknowns.address(),
            states: self.states[0].address(),
            next_states: self.states[1].address(),
            flags,
        };
        callback::listen(|| {
            // SAFETY: the memory of both was set up by the library, and
            // `connect` has given each node the number of an unknown that exists.
            // The lists of unknowns and states are as long as these numbers need.
            unsafe {
                (self.model.calls.evaluate)(
                    handle(),
                    self.own.address(),
                    self.shared.address(),
                    &raw mut question,
                )
            }
        })
    }

    /// What must add up to zero at each unknown, after an evaluation.
    pub fn residuals(&self, part: Part) -> Vec<f64> {
        self.residuals.clear_numbers();
        // SAFETY: as in `evaluate`; there is a residual for each number.
        unsafe {
            self.model.calls.load_residuals[part as usize](
                self.own.address(),
                self.shared.address(),
                self.residuals.address(),
            );
        }
        (1..self.residuals.count()).map(|k| self.residuals.number(k)).collect()
    }

    /// The derivatives, in the order of the description.
    pub fn slopes(&self, part: Part) -> Vec<f64> {
        let list = &self.slopes[part as usize];
        list.clear_numbers();
        let (own, shared) = (self.own.address(), self.shared.address());
        // SAFETY: as in `evaluate`. The functions add to the numbers whose
        // addresses `connect` has written; these live as long as the device.
        unsafe {
            match part {
                Part::Resistive => (self.model.calls.load_resistive)(own, shared),
                Part::Reactive => (self.model.calls.load_reactive)(own, shared, 1.0),
            }
        }
        (0..self.model.description.slopes.len()).map(|k| list.number(k)).collect()
    }

    /// The power densities of all sources of noise at a frequency, after an
    /// evaluation for noise.
    pub fn noise(&self, frequency: f64) -> Vec<f64> {
        let Some(load) = self.model.calls.load_noise else { return Vec::new() };
        // SAFETY: as in `evaluate`; there is a number for each source.
        unsafe {
            load(self.own.address(), self.shared.address(), frequency, self.noise.address());
        }
        (0..self.model.description.noise.len()).map(|k| self.noise.number(k).abs()).collect()
    }

    /// The longest step that the model wants after an evaluation.
    pub fn step_bound(&self) -> Option<f64> {
        self.model.layout.step_bound.map(|place| self.own.read(place))
    }

    /// The time and the longest time of each delay after an evaluation.
    pub fn delays(&self) -> Vec<(f64, Option<f64>)> {
        let read = |place: usize| self.own.read(place);
        let delays = self.model.layout.delays.iter();
        delays.map(|(time, longest)| (read(*time), longest.map(read))).collect()
    }
}

/// Writes an element of an array.
fn put<T: Plain>(memory: &Memory, offset: usize, index: usize, value: T) {
    memory.write(offset + index * size_of::<T>(), value);
}
