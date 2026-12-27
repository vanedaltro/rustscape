//! Looking at a run while it goes on, and repeating what changed in it.
//!
//! One thread advances the simulation and others look. A program with one
//! thread advances it in parts with `rustscape_simulation_advance_for` and looks
//! in between. The run never waits for who looks.

use std::ffi::CString;
use std::sync::{Arc, Mutex, TryLockError};

use rustscape::session::{
    InputChange, Outcome, Picture, RunState, Watch, WatchOptions, read_changes, write_changes,
};

use crate::foreign::{
    Give, In, Made, Numbers, Out, OutNumbers, OutText, RecordIn, RecordOut, Text, Texts, Use,
};
use crate::list::{channels, entry, rustscape_channels, rustscape_names, texts};
use crate::object::{Opaque, broken};
use crate::options::chosen;
use crate::simulation::{ending, rustscape_simulation, with_simulation};
use crate::status::{c_text, call, invalid, rustscape_status};

/// What to see of a run, and how fast it goes.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_watch_options {
    /// The size of this struct.
    pub size: usize,
    /// Patterns of variables whose values are in each picture. They need not be
    /// recorded.
    pub variables: Texts,
    /// How many there are.
    pub variable_count: usize,
    /// The most pictures in a second of the clock.
    pub rate: f64,
    /// Seconds of the model in a second of the clock, or 0 for a run that is as
    /// fast as it can be, the default.
    pub pace: f64,
    /// 1 if the run waits at its start until `rustscape_watch_resume`.
    pub paused: i32,
    /// Has no meaning yet. Set it to 0.
    pub reserved: i32,
}

/// Sets the defaults. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_watch_options_init(
    options: RecordOut<rustscape_watch_options>,
    size: usize,
) -> rustscape_status {
    let own = WatchOptions::default();
    let defaults = rustscape_watch_options {
        size,
        variables: Texts::NONE,
        variable_count: 0,
        rate: own.rate,
        pace: 0.0,
        paused: 0,
        reserved: 0,
    };
    call(|| options.begin(&defaults, size, "options"))
}

fn watch_options(given: RecordIn<rustscape_watch_options>) -> Outcome<WatchOptions> {
    let Some(own) = given.optional("options")? else { return Ok(WatchOptions::default()) };
    let variables = own.variables.get(own.variable_count, "variables")?;
    Ok(WatchOptions {
        rate: own.rate,
        pace: chosen(own.pace),
        paused: own.paused != 0,
        ..WatchOptions::of(&variables)
    })
}

/// Looks at a run while it goes on. Unlike a simulation, any thread can use it
/// at any time.
pub struct rustscape_watch {
    _private: [u8; 0],
}

/// Who looks, and who has taken pictures already.
#[derive(Debug)]
pub struct Looking {
    own: Watch,
    taker: Mutex<Watch>,
}

impl Opaque for rustscape_watch {
    type Value = Looking;
    const NAME: &'static str = "watch";
}

/// Lets somebody look at a run. An earlier watch of this simulation gets no more
/// pictures. `options` may be null.
///
/// Watching never changes the results, and only a pace or a pause makes the run
/// slower. The watch does not keep the simulation alive.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_watch(
    simulation: Use<rustscape_simulation>,
    options: RecordIn<rustscape_watch_options>,
    watch: Made<rustscape_watch>,
) -> rustscape_status {
    call(|| {
        watch.clear("watch")?;
        let options = watch_options(options)?;
        let own = with_simulation(simulation, |run| run.watch(&options))?;
        watch.put(Looking { taker: Mutex::new(own.clone()), own });
        Ok(())
    })
}

/// Gives the names of the bodies, with the path of their mechanism.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_watch_bodies(
    watch: In<rustscape_watch>,
    names: Made<rustscape_names>,
) -> rustscape_status {
    call(|| {
        names.clear("names")?;
        names.put(texts(watch.get()?.own.bodies()));
        Ok(())
    })
}

/// Gives the variables whose values are in each picture.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_watch_variables(
    watch: In<rustscape_watch>,
    variables: Made<rustscape_channels>,
) -> rustscape_status {
    call(|| {
        variables.clear("variables")?;
        variables.put(channels(watch.get()?.own.variables()));
        Ok(())
    })
}

/// A run at one moment. It never changes.
pub struct rustscape_picture {
    _private: [u8; 0],
}

/// A picture with its places as numbers.
#[derive(Debug)]
pub struct Shown {
    own: Arc<Picture>,
    places: Vec<f64>,
}

impl Opaque for rustscape_picture {
    type Value = Shown;
    const NAME: &'static str = "picture";
}

fn take(
    watch: In<rustscape_watch>,
    picture: &Made<rustscape_picture>,
    act: impl FnOnce(&mut Watch) -> Option<Arc<Picture>>,
) -> Outcome<()> {
    picture.clear("picture")?;
    let looking = watch.get()?;
    let mut taker = looking.taker.try_lock().map_err(|problem| match problem {
        TryLockError::Poisoned(_) => broken(rustscape_watch::NAME),
        TryLockError::WouldBlock => invalid("another thread is taking a picture of this watch"),
    })?;
    if let Some(own) = act(&mut taker) {
        let numbers = |own: &rustscape::Pose| own.position.into_iter().chain(own.turn);
        picture.put(Shown { places: own.places.iter().flat_map(numbers).collect(), own });
    }
    Ok(())
}

/// Gives the newest picture, or null if there is none since the last one that
/// was taken. This never waits.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_watch_latest(
    watch: In<rustscape_watch>,
    picture: Made<rustscape_picture>,
) -> rustscape_status {
    call(|| take(watch, &picture, Watch::latest))
}

/// Gives the newest picture, and waits for it at most this many seconds. It is
/// null if none has come, or if there will be no more, which
/// `rustscape_watch_is_over` tells. The run must go on in another thread
/// meanwhile.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_watch_wait(
    watch: In<rustscape_watch>,
    seconds: f64,
    picture: Made<rustscape_picture>,
) -> rustscape_status {
    call(|| take(watch, &picture, |own| own.wait(seconds)))
}

/// Gives 1 if there will be no more pictures, since the simulation was released
/// or has another watch and its last picture was taken, otherwise 0. While
/// another thread takes a picture, this is 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_watch_is_over(
    watch: In<rustscape_watch>,
    over: Out<i32>,
) -> rustscape_status {
    call(|| {
        let is_over = match watch.get()?.taker.try_lock() {
            Ok(own) => own.is_over(),
            Err(TryLockError::WouldBlock) => false,
            Err(TryLockError::Poisoned(_)) => return Err(broken(rustscape_watch::NAME)),
        };
        over.put(i32::from(is_over), "over")
    })
}

/// Lets the run wait after its present step. The clock of its pace waits too.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_watch_pause(watch: Use<rustscape_watch>) -> rustscape_status {
    call(|| {
        watch.get()?.own.pause();
        Ok(())
    })
}

/// Lets the run go on.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_watch_resume(watch: Use<rustscape_watch>) -> rustscape_status {
    call(|| {
        watch.get()?.own.resume();
        Ok(())
    })
}

/// Gives 1 if the run is paused, or will be after its present step, otherwise 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_watch_is_paused(
    watch: In<rustscape_watch>,
    paused: Out<i32>,
) -> rustscape_status {
    call(|| paused.put(i32::from(watch.get()?.own.is_paused()), "paused"))
}

/// Chooses how many seconds of the model go by in a second of the clock. With 0,
/// the run is as fast as it can be.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_watch_set_pace(
    watch: Use<rustscape_watch>,
    pace: f64,
) -> rustscape_status {
    call(|| watch.get()?.own.set_pace(chosen(pace)))
}

/// Gives the pace, or 0 if there is none.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_watch_pace(
    watch: In<rustscape_watch>,
    pace: Out<f64>,
) -> rustscape_status {
    call(|| pace.put(watch.get()?.own.pace().unwrap_or(0.0), "pace"))
}

/// Changes an input or an adjustable parameter from the moment on that the run
/// shows. `unit` may be null for the SI unit. The run notes the change; see
/// `rustscape_simulation_changes`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_watch_set(
    watch: Use<rustscape_watch>,
    name: Text,
    value: f64,
    unit: Text,
) -> rustscape_status {
    call(|| watch.get()?.own.set(name.get("name")?, value, unit.optional("unit")?))
}

/// Releases a watch. The run goes on without it, also if it was paused.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_watch_release(watch: Give<rustscape_watch>) -> rustscape_status {
    call(|| watch.release())
}

/// What a run was doing when a picture was made.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum rustscape_run_state {
    /// It goes on.
    Running = 0,
    /// Somebody who looks has paused it.
    Paused = 1,
    /// It is not being advanced: it has reached a time, ended or failed.
    Resting = 2,
}

/// The numbers of a picture that belong to the whole run. Set `size` before
/// asking for it.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_moment {
    /// The size of this struct.
    pub size: usize,
    /// The time in the model, in seconds.
    pub time: f64,
    /// How many seconds of the clock the run is behind its pace. 0 if it keeps
    /// it or has none.
    pub behind: f64,
    /// Counts the pictures of the run from one. Some are missing for whoever is
    /// too slow for them.
    pub number: u64,
    /// One of `rustscape_run_state`.
    pub state: i32,
    /// Has no meaning yet, and is 0.
    pub reserved: i32,
}

/// Gives the time of a picture and what the run was doing.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_picture_moment(
    picture: In<rustscape_picture>,
    moment: RecordOut<rustscape_moment>,
) -> rustscape_status {
    call(|| {
        let shown = picture.get()?;
        let state = match shown.own.state {
            RunState::Paused => rustscape_run_state::Paused,
            RunState::Resting => rustscape_run_state::Resting,
            _ => rustscape_run_state::Running,
        };
        let parts = rustscape_moment {
            size: 0,
            time: shown.own.time,
            behind: shown.own.behind,
            number: shown.own.number,
            state: state as i32,
            reserved: 0,
        };
        moment.put(&parts, "moment")
    })
}

/// Gives where the bodies are, in the order of `rustscape_watch_bodies`: seven
/// numbers for each. The first three are the place of its origin in m, with z
/// upwards; the others a unit quaternion that turns it, with the real part
/// first. `count` is that of all numbers. They belong to the picture.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_picture_places(
    picture: In<rustscape_picture>,
    values: OutNumbers,
    count: Out<usize>,
) -> rustscape_status {
    call(|| values.put(&picture.get()?.places, &count, "values"))
}

/// Gives the values in SI units, in the order of `rustscape_watch_variables`.
/// They belong to the picture.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_picture_values(
    picture: In<rustscape_picture>,
    values: OutNumbers,
    count: Out<usize>,
) -> rustscape_status {
    call(|| values.put(&picture.get()?.own.values, &count, "values"))
}

/// Releases a picture.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_picture_release(picture: Give<rustscape_picture>) -> rustscape_status {
    call(|| picture.release())
}

/// Advances to a time in seconds, but returns after about `seconds` of the
/// clock, for a program that has something else to do in between.
///
/// `done` gets 1 if the advance has ended, and `progress`, which can be null,
/// one of `rustscape_progress`. Otherwise `done` is 0: call it again with the
/// same time. The results do not depend on how often it returns.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_advance_for(
    simulation: Use<rustscape_simulation>,
    time: f64,
    seconds: f64,
    done: Out<i32>,
    progress: Out<i32>,
) -> rustscape_status {
    call(|| {
        done.check("done")?;
        let ended = with_simulation(simulation, |run| run.advance_for(time, seconds))?;
        if let Some(own) = ended {
            progress.offer(ending(own));
        }
        done.put(i32::from(ended.is_some()), "done")
    })
}

/// Changes of inputs and adjustable parameters during a run.
pub struct rustscape_input_changes {
    _private: [u8; 0],
}

/// Changes with their texts for C.
#[derive(Debug)]
pub struct Noted {
    names: Vec<CString>,
    list: Vec<InputChange>,
    text: CString,
}

impl Opaque for rustscape_input_changes {
    type Value = Noted;
    const NAME: &'static str = "list of changes of inputs";
}

impl Noted {
    fn new(list: Vec<InputChange>) -> Self {
        let text = c_text(&write_changes(&list));
        Self { names: texts(list.iter().map(|own| &own.name)), list, text }
    }
}

/// A change of an input or an adjustable parameter. Set `size` before asking for
/// it. The name belongs to the list.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_input_change {
    /// The size of this struct.
    pub size: usize,
    /// The input or parameter.
    pub name: Text,
    /// When it took place, in seconds.
    pub time: f64,
    /// Its new value in SI units.
    pub value: f64,
}

/// Gives the changes since the start of a run, as far as they took place while
/// somebody watched or came from `rustscape_simulation_repeat`. Together with
/// the inputs at the start they repeat the run.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_changes(
    simulation: In<rustscape_simulation>,
    changes: Made<rustscape_input_changes>,
) -> rustscape_status {
    call(|| {
        changes.clear("changes")?;
        changes.put(Noted::new(with_simulation(simulation, |run| Ok(run.changes().to_vec()))?));
        Ok(())
    })
}

/// Makes a list of changes from `count` times in seconds, names, and values in
/// SI units.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_input_changes_new(
    times: Numbers,
    names: Texts,
    values: Numbers,
    count: usize,
    changes: Made<rustscape_input_changes>,
) -> rustscape_status {
    call(|| {
        changes.clear("changes")?;
        let (times, values) = (times.get(count, "times")?, values.get(count, "values")?);
        let all = names.get(count, "names")?.into_iter().zip(times.iter().zip(values));
        let list = all.map(|(name, (time, value))| InputChange::new(*time, name, *value));
        changes.put(Noted::new(list.collect()));
        Ok(())
    })
}

/// Reads a list of changes from the text of a file, as the command line and
/// `rustscape_input_changes_text` write it.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_input_changes_read(
    text: Text,
    changes: Made<rustscape_input_changes>,
) -> rustscape_status {
    call(|| {
        changes.clear("changes")?;
        changes.put(Noted::new(read_changes(text.get("text")?)?));
        Ok(())
    })
}

/// Gives the text of a file with the changes, which loses nothing. It belongs to
/// the list.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_input_changes_text(
    changes: In<rustscape_input_changes>,
    text: OutText,
) -> rustscape_status {
    call(|| text.put(&changes.get()?.text, "text"))
}

/// Gives the number of changes.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_input_changes_count(
    changes: In<rustscape_input_changes>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(changes.get()?.list.len(), "count"))
}

/// Gives a change. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_input_changes_get(
    changes: In<rustscape_input_changes>,
    index: usize,
    change: RecordOut<rustscape_input_change>,
) -> rustscape_status {
    call(|| {
        let noted = changes.get()?;
        let own = entry(&noted.list, index, "change")?;
        let name = Text::of(entry(&noted.names, index, "change")?);
        let parts = rustscape_input_change { size: 0, name, time: own.time, value: own.value };
        change.put(&parts, "change")
    })
}

/// Releases a list of changes.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_input_changes_release(
    changes: Give<rustscape_input_changes>,
) -> rustscape_status {
    call(|| changes.release())
}

/// Lets changes happen that another run has noted. If that is a run of the same
/// compiled model with the same options, inputs and advances, all results are
/// the same to the last bit, whether somebody watches or not. Changes that were
/// planned before and did not happen yet are forgotten.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_repeat(
    simulation: Use<rustscape_simulation>,
    changes: In<rustscape_input_changes>,
) -> rustscape_status {
    call(|| {
        let noted = changes.get()?;
        with_simulation(simulation, |run| run.repeat(&noted.list))
    })
}
