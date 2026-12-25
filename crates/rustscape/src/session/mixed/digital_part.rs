//! The digital part of a run by names, as in a run that is only digital.

use std::path::Path;

use super::MixedSimulation;
use super::run::Recording;
use crate::Diagnostic;
use crate::digital::Value;
use crate::session::signals::{MOST_RECORDED, Recorded, View, chosen};
use crate::session::{DigitalSignal, Outcome, Trace};

impl MixedSimulation {
    fn view(&self) -> Outcome<View<'_>> {
        self.digital().map(View).ok_or_else(|| {
            Diagnostic::error("invalid-request", "the model has no digital part").into()
        })
    }

    /// Every net, variable and named event of the digital part, sorted by
    /// module.
    #[must_use]
    pub fn signals(&self) -> Vec<DigitalSignal> {
        self.digital().map_or_else(Vec::new, |engine| View(engine).all())
    }

    /// The present value of a digital net or variable or of an element of an
    /// array, as [`DigitalSimulation::value`](crate::session::DigitalSimulation::value)
    /// gives it.
    ///
    /// # Errors
    ///
    /// Fails if there is no such name, it has no value, or some bits are unknown
    /// (`unknown-value`).
    pub fn digital_value(&self, name: &str) -> Outcome<f64> {
        self.view()?.value(name)
    }

    /// The present bits of a digital net or variable, the highest one first, in
    /// the letters `0`, `1`, `x` and `z`.
    ///
    /// # Errors
    ///
    /// Fails if there is no such name, or it has no bits.
    pub fn digital_bits(&self, name: &str) -> Outcome<String> {
        self.view()?.bits(name)
    }

    /// Gives a digital net or variable a number from outside, like
    /// [`set_digital`](Self::set_digital).
    ///
    /// # Errors
    ///
    /// Fails if there is no such name, or it cannot have this value.
    pub fn set_digital_value(&mut self, name: &str, value: f64) -> Outcome<()> {
        let value = self.view()?.number_for(name, value)?;
        self.set_digital(name, &value)
    }

    /// The same with one letter for each bit, the highest one first: `0`, `1`,
    /// `x` or `z`. A `z` does not drive a net.
    ///
    /// # Errors
    ///
    /// Fails if there is no such name, or the letters or their number do not
    /// fit.
    pub fn set_digital_bits(&mut self, name: &str, bits: &str) -> Outcome<()> {
        let value = self.view()?.bits_for(name, bits)?;
        self.set_digital(name, &value)
    }

    /// Ends what [`set_digital_value`](Self::set_digital_value) drives a net
    /// with. A net at a pin gets the level of the pin again.
    ///
    /// # Errors
    ///
    /// Fails if there is no net with this name.
    pub fn undrive_digital(&mut self, name: &str) -> Outcome<()> {
        let nothing: Value = self.view()?.nothing_for(name)?;
        // A pin and values from outside share a driver, which the pin gets back.
        let item = self.digital().and_then(|engine| engine.find(name));
        let wire = self.model().coupling.driven.iter().find(|wire| Some(wire.item) == item);
        let level = wire.and_then(|wire| self.level(wire.pin));
        let value = match level {
            Some(level) => self.view()?.number_for(name, f64::from(u8::from(level)))?,
            None => nothing,
        };
        self.set_digital(name, &value)
    }

    // --- What was recorded

    /// Records the changes of digital nets and variables that match patterns,
    /// such as `top.**`, from the present time on, for [`trace`](Self::trace) and
    /// [`save_digital`](Self::save_digital). `without` names those to leave out.
    /// If both are empty, nothing is recorded any more.
    ///
    /// # Errors
    ///
    /// Fails if a pattern matches nothing, or there is no digital part.
    pub fn record_digital(&mut self, record: &[String], without: &[String]) -> Outcome<()> {
        let items = chosen(self.view()?.0, record, without)?.unwrap_or_default();
        self.recording = Some(Recording { items, recorded: Recorded::default() });
        self.restore_recording(None);
        Ok(())
    }

    /// What was recorded of a digital net, variable or event since
    /// [`record_digital`](Self::record_digital).
    ///
    /// # Errors
    ///
    /// Fails if there is no such name or it is not recorded.
    pub fn trace(&self, name: &str) -> Outcome<Trace> {
        self.view()?.trace(self.kept()?, name)
    }

    /// Writes what was recorded of the digital part to a file for viewers of
    /// waveforms, whose name ends in `.vcd` or `.fst`.
    ///
    /// # Errors
    ///
    /// Fails if nothing is recorded, or the file cannot be written.
    pub fn save_digital(&self, path: impl AsRef<Path>) -> Outcome<()> {
        let end = self.digital_time();
        self.view()?.save(self.kept()?, path.as_ref(), end)
    }

    fn kept(&self) -> Outcome<&Recorded> {
        self.recording.as_ref().map(|own| &own.recorded).ok_or_else(|| {
            Diagnostic::error("invalid-request", "this run records no digital values")
                .help("name nets and variables with `record_digital` before")
                .into()
        })
    }

    /// Goes on with what a snapshot has, if it recorded the same, or anew.
    pub(super) fn restore_recording(&mut self, from: Option<&Recording>) {
        let Some(engine) = &mut self.engine else { return };
        match (&mut self.recording, from) {
            (Some(own), Some(from)) if own.items == from.items => {
                own.recorded.clone_from(&from.recorded);
            }
            (Some(own), _) => {
                engine.record_anew(&own.items);
                own.recorded = Recorded::default();
                own.recorded.add(engine.take_moments());
            }
            // Nobody would take what the other run recorded.
            (None, Some(_)) => engine.record_anew(&[]),
            (None, None) => {}
        }
    }

    pub(super) fn check_recording(&self) -> Outcome<()> {
        if self.recording.as_ref().is_none_or(|own| own.recorded.size <= MOST_RECORDED) {
            return Ok(());
        }
        Err(Diagnostic::error("too-large", "the recorded digital values need more than 1 GiB")
            .help("choose fewer nets and variables with `record_digital`")
            .into())
    }
}
