//! A trial of the desktop program that needs nobody at the screen.
//!
//! `rustscape-editor --trial MODEL COPY [TIME]` opens a model in the real
//! window, runs it, saves it as `COPY`, says what came out, and ends with
//! a code: 0 if all of it worked, 1 if not, and 2 if the command is wrong. The
//! workflow that builds the program uses it on each system.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui::{App, AsyncWindowContext, Entity, Window};

use crate::engine::Results;
use crate::save;
use crate::window::Shell;
use crate::work::{Opened, STOP, Work};

/// How long a trial may take. Drawing without graphics hardware is slow.
const LONGEST: Duration = Duration::from_secs(180);
/// How often the trial looks whether something has happened.
const PAUSE: Duration = Duration::from_millis(50);

/// What to try.
#[derive(Debug, PartialEq)]
struct Trial {
    model: PathBuf,
    copy: PathBuf,
    /// When the run ends, such as `20 ms`.
    stop: String,
}

impl Trial {
    /// Reads the arguments of the program. Without the option there is no trial.
    fn read(mut all: impl Iterator<Item = OsString>) -> Result<Option<Self>, &'static str> {
        const USE: &str = "usage: rustscape-editor --trial MODEL COPY [TIME]";
        if all.next().is_none_or(|own| own != "--trial") {
            return Ok(None);
        }
        let (Some(model), Some(copy)) = (all.next(), all.next()) else { return Err(USE) };
        let stop = all.next().map_or_else(|| Ok(STOP.to_owned()), OsString::into_string);
        let (Ok(stop), None) = (stop, all.next()) else { return Err(USE) };
        Ok(Some(Self { model: model.into(), copy: copy.into(), stop }))
    }
}

/// Tries the program if its arguments ask for that. It ends then.
pub fn begin(shell: &Entity<Shell>, window: &mut Window, cx: &mut App) {
    let trial = match Trial::read(std::env::args_os().skip(1)) {
        Ok(None) => return,
        Ok(Some(own)) => own,
        Err(usage) => {
            eprintln!("{usage}");
            std::process::exit(2);
        }
    };
    // Also ends a window that never draws, or an engine that gives no answer.
    std::thread::spawn(|| {
        std::thread::sleep(LONGEST);
        eprintln!("the trial did not end within {} s", LONGEST.as_secs());
        std::process::exit(1);
    });
    let (sender, drawn) = futures::channel::oneshot::channel();
    window.on_next_frame(|window, _| {
        window.on_next_frame(|_, _| {
            let _ = sender.send(());
        });
    });
    let shell = shell.clone();
    window
        .spawn(cx, async move |cx| {
            let done = match drawn.await {
                Ok(()) => trial.run(&shell, cx).await,
                Err(_) => Err("the window was closed".to_owned()),
            };
            match done {
                Ok(said) => println!("{said}"),
                Err(problem) => {
                    eprintln!("the trial failed: {problem}");
                    std::process::exit(1);
                }
            }
            std::process::exit(0);
        })
        .detach();
}

impl Trial {
    /// Does everything, and gives a report or the reason why something failed.
    async fn run(
        self,
        shell: &Entity<Shell>,
        cx: &mut AsyncWindowContext,
    ) -> Result<String, String> {
        let given = Work::given(save::read(std::slice::from_ref(&self.model))?)?;
        let Opened::Work(work) = given else {
            return Err(format!("{} is no model", self.model.display()));
        };
        let files = work.files.clone();
        let begin = Instant::now();
        cx.update(|_, cx| shell.update(cx, |own, cx| own.replace(work, cx))).map_err(said)?;
        // The engine has read the text, and its diagram is there or cannot be drawn.
        let undrawn = until(cx, |_, cx| {
            let document = shell.read(cx).document().read(cx);
            // Opening waits until nothing else is on its way.
            if document.files() != files {
                return None;
            }
            let undrawn = document.undrawn().cloned();
            let known = document.is_checked() && (document.is_current() || undrawn.is_some());
            known.then_some(undrawn)
        })
        .await?;
        if let Some(why) = undrawn {
            return Err(format!("there is no diagram: {why}"));
        }
        let stop = self.stop.clone();
        cx.update(|window, cx| shell.update(cx, |own, cx| own.run_until(stop, window, cx)))
            .map_err(said)?;
        // The report has the last value of each variable, to compare with the
        // command line.
        let mut report = until(cx, |window, cx| {
            let (said, results) = shell.read(cx).ended(cx)?;
            let mut lines = vec![said.to_string()];
            if !whole(results) {
                let messages = shell.read(cx).document().read(cx).messages();
                lines.extend(messages.into_iter().map(|own| own.text));
                return Some(Err(lines.join("\n")));
            }
            for own in &results.columns {
                let last = own.last.map_or_else(|| "none".to_owned(), |own| format!("{own:.6}"));
                lines.push(format!("{} = {last} {}", own.name, own.unit));
            }
            if let Some(own) = window.gpu_specs() {
                lines.push(format!("drawn with {} {}", own.device_name, own.driver_info));
            }
            Some(Ok(lines))
        })
        .await??;
        let (now, shapes) = cx
            .update(|_, cx| {
                let document = shell.read(cx).document().read(cx);
                (document.files(), document.shapes().clone())
            })
            .map_err(said)?;
        if now != files {
            return Err("the window has another model than the file".to_owned());
        }
        let (_, _, now) =
            Work::packed(&now, &shapes, ["", ""]).ok_or("the model is too large for a file")?;
        let place = |own: std::io::Error| format!("{}: {own}", self.copy.display());
        std::fs::write(&self.copy, now).map_err(place)?;
        report.push(format!("tried in {:.1} s", begin.elapsed().as_secs_f64()));
        Ok(report.join("\n"))
    }
}

/// Whether a run came to its end. One that ran out of memory has results too.
fn whole(results: &Results) -> bool {
    !results.failed && results.why.is_none() && results.rows > 0
}

fn said(problem: impl std::fmt::Display) -> String {
    problem.to_string()
}

/// Lets the window work until something is there.
async fn until<R>(
    cx: &mut AsyncWindowContext,
    look: impl Fn(&Window, &App) -> Option<R>,
) -> Result<R, String> {
    loop {
        if let Some(own) = cx.update(|window, cx| look(window, cx)).map_err(said)? {
            return Ok(own);
        }
        cx.background_executor().timer(PAUSE).await;
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::TestAppContext;

    use super::*;
    use crate::desk;
    use crate::work::FIRST;

    /// Tries a text in a window without a screen, and gives what came out and
    /// the copy, if there is one.
    fn tried(
        cx: &mut TestAppContext,
        name: &str,
        text: &str,
        stop: &str,
    ) -> (Result<String, String>, Option<String>) {
        // The folder of the build script is in `target`.
        let place = PathBuf::from(env!("OUT_DIR"));
        let (model, copy) =
            (place.join(format!("{name}.scape")), place.join(format!("{name}.copy")));
        let _ = std::fs::remove_file(&copy);
        std::fs::write(&model, text).unwrap();
        let trial = Trial { model, copy: copy.clone(), stop: stop.to_owned() };
        let mut desk = desk::open(cx);
        let shell = desk.shell.clone();
        let done = Rc::new(RefCell::new(None));
        let own = done.clone();
        desk.cx.update(|window, cx| {
            let run = async move |cx: &mut AsyncWindowContext| {
                *own.borrow_mut() = Some(trial.run(&shell, cx).await);
            };
            window.spawn(cx, run).detach();
        });
        desk.until(|_, _| done.borrow().is_some());
        let done = done.take().unwrap();
        (done, std::fs::read_to_string(copy).ok())
    }

    #[gpui::test]
    fn a_copy_has_the_same_text(cx: &mut TestAppContext) {
        let text = FIRST.replace('\n', "\r\n");
        let (done, copy) = tried(cx, "ends", &text, "0.5 s");
        assert!(done.unwrap().contains("\nrotor.w = 235.29"));
        // Files are saved with the ends of lines that the editor uses.
        assert_eq!(copy.as_deref(), Some(FIRST));
    }

    #[gpui::test]
    fn a_mistake_ends_the_trial_without_a_copy(cx: &mut TestAppContext) {
        let (done, copy) = tried(cx, "mistake", FIRST, "2 apples");
        assert!(done.is_err() && copy.is_none(), "{done:?}");
    }

    #[test]
    fn a_run_that_ended_early_is_no_success() {
        let own = Results { rows: 3, ..Results::default() };
        assert!(whole(&own));
        assert!(!whole(&Results { why: Some("memory".into()), ..own.clone() }));
        assert!(!whole(&Results { failed: true, ..own }));
        assert!(!whole(&Results::default()));
    }

    #[test]
    fn arguments_say_what_to_try() {
        let read = |own: &[&str]| Trial::read(own.iter().map(OsString::from));
        assert_eq!(read(&[]), Ok(None));
        assert_eq!(read(&["model.scape"]), Ok(None));
        let trial = |stop: &str| Trial { model: "a".into(), copy: "b".into(), stop: stop.into() };
        assert_eq!(read(&["--trial", "a", "b"]), Ok(Some(trial(STOP))));
        assert_eq!(read(&["--trial", "a", "b", "2 s"]), Ok(Some(trial("2 s"))));
        assert!(read(&["--trial", "a"]).is_err());
        assert!(read(&["--trial", "a", "b", "2", "s"]).is_err());
    }
}
