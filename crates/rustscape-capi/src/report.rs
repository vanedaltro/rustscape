//! Energy accounts and the summary of a run.

use std::ffi::CString;

use rustscape::results::{EnergyAccount, EnergyReport, Summary};

use crate::foreign::{Give, In, Out, OutText, RecordOut, Text};
use crate::list::entry;
use crate::object::Opaque;
use crate::status::{c_text, call, rustscape_status};

/// The energy accounts of all components with ports.
pub struct rustscape_energy {
    _private: [u8; 0],
}

/// Accounts with their texts for C.
#[derive(Debug)]
pub struct Accounts {
    report: EnergyReport,
    names: Vec<CString>,
    total: EnergyAccount,
    text: CString,
}

impl Accounts {
    pub fn new(report: &EnergyReport) -> Self {
        let names = report.accounts.iter().map(|own| c_text(&own.component)).collect();
        let text = c_text(&report.to_string());
        Self { names, total: report.total(), text, report: report.clone() }
    }
}

impl Opaque for rustscape_energy {
    type Value = Accounts;
    const NAME: &'static str = "list of energy accounts";
}

/// The energy that a component exchanged, in joules. Set `size` before asking
/// for it. `absorbed = stored + dissipated - supplied + unresolved` always
/// holds.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_energy_account {
    /// The size of this struct.
    pub size: usize,
    /// The name of the component, which belongs to the energy accounts.
    pub component: Text,
    /// 1 if it is known how much of the energy is stored, otherwise 0.
    pub resolved: i32,
    /// Energy received through the ports minus energy given away there.
    pub absorbed: f64,
    /// Energy that the component brought into the model, as a source does.
    pub supplied: f64,
    /// Increase of the energy stored in the component.
    pub stored: f64,
    /// Energy that was lost, usually as heat. What leaves through a thermal port
    /// is not lost.
    pub dissipated: f64,
    /// Energy received by a component for which it is not known how much of it
    /// is stored.
    pub unresolved: f64,
    /// The size of all energy that passed the ports in either direction.
    pub exchanged: f64,
    /// Energy that was lost, added up over the steps with a loss.
    pub lost: f64,
    /// Energy that came from nowhere, added up over the steps with a gain.
    pub gained: f64,
    /// The least value that `absorbed` had at any moment.
    pub lowest: f64,
    /// The difference to losses that the component declares, or NaN if it
    /// declares none.
    pub mismatch: f64,
    /// Energy that left as heat through thermal ports, minus what entered there.
    /// It is a part of `absorbed`, with the opposite sign, and not of
    /// `dissipated`.
    pub heat: f64,
}

fn account(name: Text, own: &EnergyAccount) -> rustscape_energy_account {
    rustscape_energy_account {
        size: 0,
        component: name,
        absorbed: own.absorbed,
        supplied: own.supplied,
        stored: own.stored,
        dissipated: own.dissipated,
        unresolved: own.unresolved,
        exchanged: own.exchanged,
        lost: own.lost,
        gained: own.gained,
        lowest: own.lowest,
        mismatch: own.mismatch.unwrap_or(f64::NAN),
        resolved: i32::from(own.resolved),
        heat: own.heat,
    }
}

/// Gives the number of accounts.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_energy_count(
    energy: In<rustscape_energy>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(energy.get()?.report.accounts.len(), "count"))
}

/// Gives the account of a component. They are sorted by name.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_energy_get(
    energy: In<rustscape_energy>,
    index: usize,
    account: RecordOut<rustscape_energy_account>,
) -> rustscape_status {
    call(|| {
        let own = energy.get()?;
        let name = Text::of(entry(&own.names, index, "account")?);
        let found = entry(&own.report.accounts, index, "account")?;
        account.put(&self::account(name, found), "account")
    })
}

/// Gives the sum of all accounts, whose name is `total`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_energy_total(
    energy: In<rustscape_energy>,
    account: RecordOut<rustscape_energy_account>,
) -> rustscape_status {
    call(|| account.put(&self::account(Text::of(c"total"), &energy.get()?.total), "account"))
}

/// Gives a table for people, which belongs to the energy accounts.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_energy_text(
    energy: In<rustscape_energy>,
    text: OutText,
) -> rustscape_status {
    call(|| text.put(&energy.get()?.text, "text"))
}

/// Releases energy accounts.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_energy_release(energy: Give<rustscape_energy>) -> rustscape_status {
    call(|| energy.release())
}

/// What a run needed so far.
pub struct rustscape_summary {
    _private: [u8; 0],
}

#[derive(Debug)]
struct Source {
    count: u64,
    component: CString,
    text: CString,
}

/// A summary with its texts for C.
#[derive(Debug)]
pub struct Work {
    summary: Summary,
    sources: Vec<Source>,
    text: CString,
}

impl Work {
    pub fn new(summary: &Summary) -> Self {
        let sources = summary.sources.iter().map(|own| Source {
            count: own.count,
            component: c_text(&own.component),
            text: c_text(&format!("{} ({})", own.description, own.origin)),
        });
        let sources = sources.collect();
        Self { sources, text: c_text(&summary.to_string()), summary: summary.clone() }
    }
}

impl Opaque for rustscape_summary {
    type Value = Work;
    const NAME: &'static str = "summary";
}

/// The numbers of a summary. Set `size` before asking for them.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_work {
    /// The size of this struct.
    pub size: usize,
    /// The time reached in seconds.
    pub time: f64,
    /// Accepted steps.
    pub steps: u64,
    /// Steps that were computed but thrown away.
    pub rejected_steps: u64,
    /// Iterations of Newton's method.
    pub newton_iterations: u64,
    /// Factorisations of the matrix of the equations.
    pub factorisations: u64,
    /// Moments at which an event interrupted the integration.
    pub events: u64,
    /// Seconds spent in the simulator.
    pub elapsed: f64,
}

/// Gives the numbers of a summary.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_summary_get(
    summary: In<rustscape_summary>,
    work: RecordOut<rustscape_work>,
) -> rustscape_status {
    call(|| {
        let own = &summary.get()?.summary;
        let parts = rustscape_work {
            size: 0,
            time: own.time,
            steps: own.work.steps,
            rejected_steps: own.work.rejected_steps,
            newton_iterations: own.work.newton_iterations,
            factorisations: own.work.factorisations,
            events: own.work.events,
            elapsed: own.work.elapsed.as_secs_f64(),
        };
        work.put(&parts, "work")
    })
}

/// A condition that caused events. Set `size` before asking for it. The texts
/// belong to the summary.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_event_source {
    /// The size of this struct.
    pub size: usize,
    /// How often it caused an event.
    pub count: u64,
    /// The component it belongs to.
    pub component: Text,
    /// What happened, and where it was written.
    pub text: Text,
}

/// Gives the number of conditions that caused events.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_summary_source_count(
    summary: In<rustscape_summary>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(summary.get()?.sources.len(), "count"))
}

/// Gives a condition that caused events. The most frequent has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_summary_source(
    summary: In<rustscape_summary>,
    index: usize,
    source: RecordOut<rustscape_event_source>,
) -> rustscape_status {
    call(|| {
        let own = summary.get()?;
        let own = entry(&own.sources, index, "cause of events")?;
        let (component, text) = (Text::of(&own.component), Text::of(&own.text));
        let parts = rustscape_event_source { size: 0, count: own.count, component, text };
        source.put(&parts, "source")
    })
}

/// Gives the summary as a text for people, which belongs to the summary.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_summary_text(
    summary: In<rustscape_summary>,
    text: OutText,
) -> rustscape_status {
    call(|| text.put(&summary.get()?.text, "text"))
}

/// Releases a summary.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_summary_release(summary: Give<rustscape_summary>) -> rustscape_status {
    call(|| summary.release())
}
