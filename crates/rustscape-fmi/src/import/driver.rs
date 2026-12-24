//! Makes the calls of the standard in the right order.
//!
//! One request does all that belongs together, so that a unit in another
//! process needs few messages.

use std::sync::Arc;

use super::Kind;
use super::document::Version;
use super::native::{Loaded, Native, Outcome, Setup, Slot, Trouble, instantiate};
use super::wire::{Pack, Reader, Writer, structure};

/// How often a unit may ask for another update of its discrete variables at one
/// moment.
const MOST_UPDATES: usize = 1000;

/// A moment of Model Exchange. The inputs are those that change continuously.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Point {
    pub time: f64,
    pub states: Vec<f64>,
    pub inputs: Vec<f64>,
}

structure!(Point { time, states, inputs });

/// Values for inputs and parameters. Parameters are set only if their value
/// changed, because units may refuse them otherwise.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Values {
    pub inputs: Vec<f64>,
    pub parameters: Vec<f64>,
    /// The slots of parameters that changed.
    pub changed: Vec<usize>,
}

structure!(Values { inputs, parameters, changed });

#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    /// Makes a new instance and finds the values that it starts with.
    Start {
        time: f64,
        stop: Option<f64>,
        tolerance: f64,
        values: Values,
    },
    /// Computes derivatives, indicators and outputs.
    Evaluate(Point),
    /// A step of the solver was completed.
    Complete(Point),
    /// Handles an event of Model Exchange.
    Event(Point, Values),
    /// Makes a step of Co-Simulation.
    Step {
        time: f64,
        step: f64,
    },
    /// Sets inputs of Co-Simulation and computes the outputs.
    Latch(Values),
    Save,
    Load(u64),
    Free(Vec<u64>),
}

/// What a request results in. Most fields are empty for most requests.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reply {
    pub states: Vec<f64>,
    pub derivatives: Vec<f64>,
    pub indicators: Vec<f64>,
    pub outputs: Vec<f64>,
    pub held: Vec<f64>,
    /// The time of the next event that the unit knows beforehand.
    pub next: Option<f64>,
    /// Whether an event follows from a completed step.
    pub event: bool,
    pub terminate: bool,
    pub saved: u64,
}

structure!(Reply { states, derivatives, indicators, outputs, held, next, event, terminate, saved });

/// Something that answers requests to one instance.
pub trait Worker: Send {
    fn ask(&mut self, request: &Request) -> Outcome<Reply>;
}

/// An instance in this process.
pub struct Driver {
    setup: Arc<Setup>,
    library: Arc<Loaded>,
    native: Option<Box<dyn Native>>,
}

fn get(native: &mut dyn Native, slots: &[Slot]) -> Outcome<Vec<f64>> {
    let mut values = vec![0.0; slots.iter().map(|slot| slot.count).sum()];
    native.get(slots, &mut values)?;
    Ok(values)
}

impl Driver {
    pub fn new(setup: Arc<Setup>, library: Arc<Loaded>) -> Self {
        Self { setup, library, native: None }
    }

    fn start(&mut self, request: &Request) -> Outcome<Reply> {
        let Request::Start { time, stop, tolerance, values } = request else {
            return Ok(Reply::default());
        };
        // The old one goes first, because there may be only one.
        self.native = None;
        let mut native = instantiate(&self.setup, &self.library)?;
        self.set_parameters(&mut *native, values)?;
        native.enter_initialization(*time, *stop, *tolerance)?;
        native.set(&self.setup.inputs, &values.inputs)?;
        native.exit_initialization()?;
        let mut reply = match self.setup.kind {
            Kind::ModelExchange => {
                // FMI 2.0 and 3.0 both continue with an event.
                self.update(&mut *native)?
            }
            Kind::CoSimulation => Reply::default(),
        };
        reply.held = get(&mut *native, &self.setup.held)?;
        self.native = Some(native);
        Ok(reply)
    }

    fn set_parameters(&self, native: &mut dyn Native, values: &Values) -> Outcome<()> {
        let mut place = 0;
        for (k, slot) in self.setup.parameters.iter().enumerate() {
            let end = place + slot.count;
            if values.changed.contains(&k) {
                let own = values.parameters.get(place..end).ok_or_else(wrong)?;
                native.set(std::slice::from_ref(slot), own)?;
            }
            place = end;
        }
        Ok(())
    }

    /// Updates discrete variables until nothing changes any more, and goes on
    /// in continuous time.
    fn update(&self, native: &mut dyn Native) -> Outcome<Reply> {
        let mut reply = Reply::default();
        for _ in 0..MOST_UPDATES {
            let update = native.update_discrete()?;
            reply.terminate |= update.terminate;
            reply.next = update.next;
            if update.again && !reply.terminate {
                continue;
            }
            native.enter_continuous_mode()?;
            reply.states = vec![0.0; self.setup.states];
            if self.setup.states > 0 {
                native.states(&mut reply.states)?;
            }
            return Ok(reply);
        }
        let text = format!("its discrete variables never settle after {MOST_UPDATES} updates");
        Err(Trouble::Broken(text))
    }

    /// Moves the instance to a point.
    fn go(&self, native: &mut dyn Native, point: &Point) -> Outcome<()> {
        native.set_time(point.time)?;
        if self.setup.states > 0 {
            native.set_states(&point.states)?;
        }
        native.set(&self.setup.inputs[..self.setup.continuous_inputs], &point.inputs)
    }

    fn work(&self, native: &mut dyn Native, request: &Request) -> Outcome<Reply> {
        let setup = &self.setup;
        let mut reply = Reply::default();
        match request {
            Request::Evaluate(point) => {
                self.go(native, point)?;
                reply.derivatives = vec![0.0; setup.states];
                if setup.states > 0 {
                    native.derivatives(&mut reply.derivatives)?;
                }
                reply.indicators = vec![0.0; setup.indicators];
                if setup.indicators > 0 {
                    native.indicators(&mut reply.indicators)?;
                }
                reply.outputs = get(native, &setup.outputs)?;
            }
            Request::Complete(point) => {
                self.go(native, point)?;
                (reply.event, reply.terminate) = native.completed_step()?;
            }
            Request::Event(point, values) => {
                self.go(native, point)?;
                native.enter_event_mode()?;
                native.set(&setup.inputs, &values.inputs)?;
                self.set_parameters(native, values)?;
                reply = self.update(native)?;
                reply.held = get(native, &setup.held)?;
            }
            Request::Step { time, step } => {
                reply.terminate = native.do_step(*time, *step)?;
                reply.held = get(native, &setup.held)?;
            }
            Request::Latch(values) => {
                native.set(&setup.inputs, &values.inputs)?;
                self.set_parameters(native, values)?;
                reply.held = get(native, &setup.held)?;
            }
            Request::Save => reply.saved = native.save()?,
            Request::Load(saved) => native.load(*saved)?,
            Request::Free(list) => list.iter().for_each(|saved| native.free(*saved)),
            Request::Start { .. } => {}
        }
        Ok(reply)
    }
}

fn wrong() -> Trouble {
    Trouble::Broken("the request does not fit the unit".to_owned())
}

/// Whether the lists in a request have the lengths that the unit expects.
fn fits(setup: &Setup, request: &Request) -> bool {
    let count = |slots: &[Slot]| slots.iter().map(|slot| slot.count).sum::<usize>();
    let point = |own: &Point| {
        own.states.len() == setup.states
            && setup.inputs.get(..setup.continuous_inputs).map(count) == Some(own.inputs.len())
    };
    let values = |own: &Values| {
        own.inputs.len() == count(&setup.inputs) && own.parameters.len() == count(&setup.parameters)
    };
    match request {
        Request::Start { values: own, .. } | Request::Latch(own) => values(own),
        Request::Evaluate(own) | Request::Complete(own) => point(own),
        Request::Event(own, others) => point(own) && values(others),
        _ => true,
    }
}

impl Worker for Driver {
    fn ask(&mut self, request: &Request) -> Outcome<Reply> {
        if !fits(&self.setup, request) {
            return Err(wrong());
        }
        if matches!(request, Request::Start { .. }) {
            return self.start(request);
        }
        let Some(mut native) = self.native.take() else {
            return Err(Trouble::Broken("the unit failed before".to_owned()));
        };
        let result = self.work(&mut *native, request);
        if !matches!(result, Err(Trouble::Broken(_))) {
            self.native = Some(native);
        }
        result
    }
}

impl Pack for Request {
    fn pack(&self, to: &mut Writer) {
        match self {
            Self::Start { time, stop, tolerance, values } => {
                to.put(&0_u8);
                to.put(time);
                to.put(stop);
                to.put(tolerance);
                to.put(values);
            }
            Self::Evaluate(point) => {
                to.put(&1_u8);
                to.put(point);
            }
            Self::Complete(point) => {
                to.put(&2_u8);
                to.put(point);
            }
            Self::Event(point, values) => {
                to.put(&3_u8);
                to.put(point);
                to.put(values);
            }
            Self::Step { time, step } => {
                to.put(&4_u8);
                to.put(time);
                to.put(step);
            }
            Self::Latch(values) => {
                to.put(&5_u8);
                to.put(values);
            }
            Self::Save => to.put(&6_u8),
            Self::Load(saved) => {
                to.put(&7_u8);
                to.put(saved);
            }
            Self::Free(list) => {
                to.put(&8_u8);
                to.put(list);
            }
        }
    }

    fn unpack(from: &mut Reader<'_>) -> Option<Self> {
        Some(match from.get::<u8>()? {
            0 => Self::Start {
                time: from.get()?,
                stop: from.get()?,
                tolerance: from.get()?,
                values: from.get()?,
            },
            1 => Self::Evaluate(from.get()?),
            2 => Self::Complete(from.get()?),
            3 => Self::Event(from.get()?, from.get()?),
            4 => Self::Step { time: from.get()?, step: from.get()? },
            5 => Self::Latch(from.get()?),
            6 => Self::Save,
            7 => Self::Load(from.get()?),
            8 => Self::Free(from.get()?),
            _ => return None,
        })
    }
}

impl Pack for Trouble {
    fn pack(&self, to: &mut Writer) {
        let (Self::Discard(text) | Self::Broken(text)) = self;
        to.put(&matches!(self, Self::Discard(_)));
        to.put(text);
    }

    fn unpack(from: &mut Reader<'_>) -> Option<Self> {
        let discard: bool = from.get()?;
        let text = from.get()?;
        Some(if discard { Self::Discard(text) } else { Self::Broken(text) })
    }
}

impl Pack for Setup {
    fn pack(&self, to: &mut Writer) {
        to.put(&(self.version == Version::Three));
        to.put(&(self.kind == Kind::ModelExchange));
        to.put(&self.library);
        to.put(&self.resources);
        for text in [&self.token, &self.name] {
            to.put(text);
        }
        to.put(&self.categories);
        to.put(&self.once_per_process);
        to.put(&self.states);
        to.put(&self.indicators);
        to.put(&self.inputs);
        to.put(&self.continuous_inputs);
        for slots in [&self.parameters, &self.outputs, &self.held] {
            to.put(slots);
        }
    }

    fn unpack(from: &mut Reader<'_>) -> Option<Self> {
        Some(Self {
            version: if from.get()? { Version::Three } else { Version::Two },
            kind: if from.get()? { Kind::ModelExchange } else { Kind::CoSimulation },
            library: from.get()?,
            resources: from.get()?,
            token: from.get()?,
            name: from.get()?,
            categories: from.get()?,
            once_per_process: from.get()?,
            states: from.get()?,
            indicators: from.get()?,
            inputs: from.get()?,
            continuous_inputs: from.get()?,
            parameters: from.get()?,
            outputs: from.get()?,
            held: from.get()?,
        })
    }
}
