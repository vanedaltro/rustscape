//! Periodic steady states, with the feature `periodic`.

use super::{MixedModel, Options, Outcome, Simulation};
use crate::Diagnostic;
use crate::periodic::{Followed, PeriodicState, Request, periodic_state};

impl Simulation {
    /// Finds a state that repeats, by harmonic balance. The inputs, functions and
    /// parameters of the simulation count; how it starts and stops does not.
    ///
    /// ```
    /// use rustscape::periodic::Request;
    /// use rustscape::session::{Netlist, NetlistAnalysis, NetlistOptions, Options};
    ///
    /// let text = "clipper
    /// v1 in 0 sin(0 2 1k)
    /// r1 in out 1k
    /// d1 out 0 dio
    /// d2 0 out dio
    /// .model dio d(is=1e-14)
    /// .tran 1u 1m
    /// .end";
    /// let netlist = Netlist::from_text("clipper.cir", text, &NetlistOptions::default())?;
    /// let model = netlist.model(&netlist.analyses()[0])?.compile(&Default::default())?;
    /// let run = model.simulate(&Options::until(1e-3))?;
    /// let state = run.periodic_state(&Request::one_tone(1e3).with_harmonics(40))?;
    /// // A clipper with two equal diodes makes odd harmonics only.
    /// let part = |k| state.amplitude("out.v", [k, 0]).unwrap().abs();
    /// assert!(part(3) > 0.1 && part(2) < 1e-6);
    /// # Ok::<(), rustscape::session::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if the model has a part that the method cannot take, such as events that
    /// change its equations, delays, or sources that do not repeat with the tones of the
    /// request, and if no state was found, which does not mean that there is none.
    pub fn periodic_state(&self, request: &Request) -> Outcome<PeriodicState> {
        let experiment = self.experiment().map_err(|errors| self.explain(errors))?;
        periodic_state(&experiment, request).map_err(|errors| self.explain(errors))
    }

    /// Runs the model over time from a periodic state, and says how far it moves away
    /// within some periods. See [`PeriodicState::follow`].
    ///
    /// # Errors
    ///
    /// Fails if the state is one of another model, or if the run fails.
    pub fn follow_periodic(&self, state: &PeriodicState, periods: u32) -> Outcome<Followed> {
        let experiment = self.experiment().map_err(|errors| self.explain(errors))?;
        state.follow(&experiment, periods).map_err(|errors| self.explain(errors))
    }
}

impl MixedModel {
    /// Finds a state that repeats, if the model has no digital part and no pins of a
    /// program. Harmonic balance cannot take those: they decide at moments, and remember.
    ///
    /// # Errors
    ///
    /// Fails with the code `no-periodic-form` if there is a digital part, and names it.
    /// Otherwise it fails like [`Simulation::periodic_state`].
    pub fn periodic_state(&self, options: &Options, request: &Request) -> Outcome<PeriodicState> {
        let refused = |text: String| {
            let help = "use a run over time, or replace the digital part by sources";
            Diagnostic::error("no-periodic-form", text).help(help)
        };
        if let Some(converter) = self.converters().first() {
            let text = format!(
                "the net `{}` leads to the digital part at `{}` through `{}`, which harmonic \
                 balance cannot follow",
                converter.above,
                converter.below.join("`, `"),
                converter.module
            );
            return Err(refused(text).at(&converter.origin, "converted by this rule").into());
        }
        if let Some(digital) = self.digital() {
            let program = digital.program();
            let own = program.items.first().map(|item| format!(" with `{}`", program.path(item)));
            let own = own.unwrap_or_default();
            let text =
                format!("the model has a digital part{own}, which harmonic balance cannot follow");
            return Err(refused(text).into());
        }
        if let Some(pin) = self.pins().first() {
            let text = format!("a program drives or reads the pin `{pin}` of the model");
            return Err(refused(text).into());
        }
        self.analog().simulate(options)?.periodic_state(request)
    }
}
