//! Things outside of the equations that move along with a run.
//!
//! Host functions must give the same results for the same arguments. A
//! simulation unit of another tool has a state of its own, which moves with
//! time. A [`Companion`] stands between the two: it turns such a thing into
//! functions, and the solver tells it what cannot be seen from their arguments:
//! which steps count, and when a run goes back.

use std::any::Any;
use std::fmt;
use std::sync::Arc;

use rustscape_ir::{Diagnostic, HostError, Stop};

use crate::point::ModelMessage;
use crate::simulator::{Outcome, Simulator};

/// Where a companion was at some moment. Only the companion knows what it is.
pub type Place = Arc<dyn Any + Send + Sync>;

/// Gives the present value of a variable by its name, or not a number if there
/// is none.
pub type Read<'a> = &'a dyn Fn(&str) -> f64;

/// Something outside of the equations that moves along with one run.
///
/// Its functions are called as host functions; see [`Simulator::set_companion`].
/// Every simulator needs a companion of its own.
pub trait Companion: Send + Sync {
    /// A run begins. What was known about an earlier one is not needed any more.
    fn begin(&self);

    /// The present place, to which the run may return. This is called before
    /// every step and must be cheap.
    fn mark(&self) -> Place;

    /// Returns to a place, which may be one of another companion for the same
    /// model.
    ///
    /// # Errors
    ///
    /// Fails if that is not possible.
    fn rewind(&self, place: &Place) -> Result<(), Diagnostic>;

    /// The time, after the present one, that no step may pass.
    ///
    /// # Errors
    ///
    /// Fails if the run cannot go on.
    fn horizon(&self, time: f64, read: Read<'_>) -> Result<f64, Diagnostic>;

    /// A step was completed and `read` gives the values at its end. Returns
    /// whether conditions must be looked at again, because something happens
    /// at this time that nothing else shows.
    ///
    /// # Errors
    ///
    /// Fails if the run cannot go on.
    fn accept(&self, time: f64, read: Read<'_>) -> Result<bool, Diagnostic>;

    /// The start was found, and `read` gives its values.
    ///
    /// # Errors
    ///
    /// Fails if the run cannot go on.
    fn started(&self, time: f64, read: Read<'_>) -> Result<(), Diagnostic> {
        let _ = (time, read);
        Ok(())
    }

    /// What is new since the last call. The solver asks after
    /// [`Companion::started`] and [`Companion::accept`].
    fn said(&self) -> Said {
        Said::default()
    }

    /// Whether [`Companion::said`] can ever end or pause the run. If nothing can,
    /// a run whose steps become so short that nobody can wait for its end fails
    /// and says why. A companion that cannot stop it should therefore say so.
    fn can_stop(&self) -> bool {
        true
    }
}

/// What a companion tells the user and the solver.
#[derive(Debug, Clone, Default)]
pub struct Said {
    /// Messages for the user, which [`Simulator::take_messages`] returns.
    pub messages: Vec<ModelMessage>,
    /// Whether the run ends or pauses now.
    pub stop: Option<Stop>,
}

/// Two companions of one run.
struct Both([Arc<dyn Companion>; 2]);

impl Companion for Both {
    fn begin(&self) {
        self.0.iter().for_each(|own| own.begin());
    }

    fn mark(&self) -> Place {
        Arc::new(self.0.each_ref().map(|own| own.mark()))
    }

    fn rewind(&self, place: &Place) -> Result<(), Diagnostic> {
        let Some(places) = place.downcast_ref::<[Place; 2]>() else {
            let text = "this snapshot was made without some parts of the model";
            return Err(Diagnostic::error("wrong-snapshot", text));
        };
        self.0.iter().zip(places).try_for_each(|(own, place)| own.rewind(place))
    }

    fn horizon(&self, time: f64, read: Read<'_>) -> Result<f64, Diagnostic> {
        let [first, second] = &self.0;
        Ok(first.horizon(time, read)?.min(second.horizon(time, read)?))
    }

    fn accept(&self, time: f64, read: Read<'_>) -> Result<bool, Diagnostic> {
        let [first, second] = &self.0;
        let asked = first.accept(time, read)?;
        Ok(second.accept(time, read)? || asked)
    }

    fn started(&self, time: f64, read: Read<'_>) -> Result<(), Diagnostic> {
        self.0.iter().try_for_each(|own| own.started(time, read))
    }

    fn said(&self) -> Said {
        let [mut said, other] = self.0.each_ref().map(|own| own.said());
        said.messages.extend(other.messages);
        if said.stop != Some(Stop::Finish) {
            said.stop = other.stop.or(said.stop);
        }
        said
    }

    fn can_stop(&self) -> bool {
        self.0.iter().any(|own| own.can_stop())
    }
}

/// A complete message from a host function. The solver reports it as it is,
/// instead of naming the function.
#[derive(Debug, Clone)]
pub struct Failure(pub Diagnostic);

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for Failure {}

impl Failure {
    /// The message inside of an error of a host function, if there is one.
    pub(crate) fn within(error: &HostError) -> Option<Diagnostic> {
        error.value::<Self>().map(|own| own.0.clone())
    }
}

impl Simulator {
    /// Lets something move along with the run. The host functions that belong
    /// to it are set with [`Simulator::set_host_functions`].
    ///
    /// Snapshots contain its place. Going back to one can fail if the companion
    /// cannot go back.
    pub fn set_companion(&mut self, companion: Arc<dyn Companion>) {
        self.companion = Some(companion);
        self.state.disturbed |= self.state.started;
    }

    /// Lets one more thing move along with the run, beside the one that does
    /// already.
    pub fn add_companion(&mut self, companion: Arc<dyn Companion>) {
        let companion = match self.companion.take() {
            Some(first) => Arc::new(Both([first, companion])),
            None => companion,
        };
        self.set_companion(companion);
    }

    /// Calls the companion with a function that reads variables.
    fn with_companion<T>(
        &self,
        otherwise: T,
        ask: impl FnOnce(&dyn Companion, Read<'_>) -> Result<T, Diagnostic>,
    ) -> Outcome<T> {
        let Some(companion) = &self.companion else { return Ok(otherwise) };
        let read = |name: &str| self.value(name).unwrap_or(f64::NAN);
        ask(&**companion, &read).map_err(|error| vec![error])
    }

    pub(crate) fn companion_place(&self) -> Option<Place> {
        self.companion.as_ref().map(|companion| companion.mark())
    }

    pub(crate) fn companion_returns(&self, place: Option<&Place>) -> Outcome<()> {
        match (&self.companion, place) {
            (Some(companion), Some(place)) => companion.rewind(place).map_err(|error| vec![error]),
            _ => Ok(()),
        }
    }

    pub(crate) fn companion_horizon(&self) -> Outcome<f64> {
        let now = self.state.time;
        self.with_companion(f64::INFINITY, |companion, read| companion.horizon(now, read))
    }

    pub(crate) fn companion_accepts(&mut self) -> Outcome<bool> {
        let now = self.state.time;
        let asked = self.with_companion(false, |companion, read| companion.accept(now, read))?;
        self.companion_says();
        Ok(asked)
    }

    pub(crate) fn companion_starts(&mut self) -> Outcome<()> {
        let now = self.state.time;
        self.with_companion((), |companion, read| companion.started(now, read))?;
        self.companion_says();
        Ok(())
    }

    fn companion_says(&mut self) {
        let Some(said) = self.companion.as_ref().map(|companion| companion.said()) else { return };
        self.written.extend(said.messages);
        if let Some(stop) = said.stop {
            self.ask_to_stop(stop);
        }
    }
}
