//! Radio circuits in the whole window, with the real engine.

use gpui::{Entity, Modifiers, TestAppContext, point, px};

use super::*;
use crate::desk::{Desk, open};
use crate::work::Work;

const MATCHING: &str = include_str!("../../../packs/rf/examples/matching_network.scape");
const MIXER: &str = include_str!("../../../packs/rf/examples/mixer_with_a_diode.scape");
/// A curve whose spectrum is known: `(a + b cos)^2`.
const SQUARE: &str = "component square
  inputs
    u = {0, 'V'};
  end
  outputs
    y = {0, 'V^2'};
  end
  equations
    y == u*u;
  end
end
";

impl Desk<'_> {
    fn radio(&mut self) -> Entity<RadioView> {
        let shell = self.shell.clone();
        self.cx.update(|_, cx| shell.read(cx).radio().clone())
    }

    fn at_radio<R>(
        &mut self,
        act: impl FnOnce(&mut RadioView, &mut Window, &mut Context<RadioView>) -> R,
    ) -> R {
        let view = self.radio();
        let done = self.cx.update(|window, cx| view.update(cx, |own, cx| act(own, window, cx)));
        self.cx.run_until_parked();
        done
    }

    /// Opens a model with a question, and shows the view.
    fn circuit(&mut self, text: &str, question: &Question) {
        let mut work = Work::one(text, "1 ns", &[]);
        work.settings.insert(KEY.to_owned(), question.text());
        let shell = self.shell.clone();
        self.cx.update(|window, cx| shell.update(cx, |own, cx| own.propose(work, window, cx)));
        self.settle();
        self.at_radio(|own, _, cx| own.show(true, cx));
    }

    /// Computes as the button does it, until there is an answer.
    fn compute(&mut self) {
        self.at_radio(|_, _, cx| cx.emit(Wish::Compute));
        let view = self.radio();
        self.until(|_, cx| {
            let own = view.read(cx);
            let page = own.chosen.page as usize;
            let read = page == 0 || own.spectrum.is_some();
            !own.is_busy() && (read || own.trouble[page].is_some())
        });
        self.drawn();
    }

    fn drawn(&mut self) {
        self.cx.update(|window, cx| window.draw(cx).clear(cx));
    }
}

fn sweep(from: &str, to: &str, points: &str) -> Question {
    Question {
        from: from.into(),
        to: to.into(),
        points: points.into(),
        decade: false,
        noise: true,
        ..Question::default()
    }
}

#[gpui::test]
fn a_marker_says_what_a_port_reflects(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.circuit(MATCHING, &sweep("80 MHz", "120 MHz", "5"));
    desk.compute();
    let said = |desk: &mut Desk<'_>, element: usize| {
        desk.at_radio(|own, _, _| {
            let answer = &own.network.as_ref().unwrap().answer;
            side::said(&answer.elements[element], answer, own.row)
        })
    };
    // It begins where the least comes back, at 100 MHz.
    assert_eq!(desk.at_radio(|own, _, _| own.row), 2);
    assert_eq!(said(&mut desk, 0)[1], "50 Ohm, VSWR 1.000");
    // At 80 MHz, 200 Ohm beside the capacitor and with the coil before them:
    // 1/(1/200 + 2 pi f C j) + 2 pi f L j.
    desk.at_radio(|own, _, cx| assert!(own.key("home", false, cx)));
    let own = said(&mut desk, 0);
    let turn = std::f64::consts::TAU * 80e6;
    let load = (1.0 / 200.0, turn * 13.783_222e-12);
    let below = load.0 * load.0 + load.1 * load.1;
    let whole = (load.0 / below, turn * 137.832_22e-9 - load.1 / below);
    assert_eq!(own[1].split(", VSWR").next().unwrap(), side::ohms(whole), "{own:?}");
    // The other port has its own reference, and sees 1/(2 pi f C j + 1/(50 + 2 pi f L j)).
    assert!(said(&mut desk, 3)[1].starts_with("128.1 + 47.92j Ohm,"), "{:?}", said(&mut desk, 3));
    assert_eq!(said(&mut desk, 1).len(), 1);

    // A press in a picture moves it to the nearest frequency, and keys go on from there.
    let charts = desk.at_radio(|own, _, _| own.places.charts.each_ref().map(|own| own.get()));
    assert!(charts.iter().all(|own| own.size.width > px(200.0)), "{charts:?}");
    let right = point(charts[0].right() - px(30.0), charts[0].center().y);
    desk.cx.simulate_click(right, Modifiers::default());
    assert_eq!(desk.at_radio(|own, _, _| own.row), 4);
    desk.cx.simulate_keystrokes("left left");
    assert_eq!(desk.at_radio(|own, _, _| own.row), 2);
    desk.cx.simulate_keystrokes("end right");
    assert_eq!(desk.at_radio(|own, _, _| own.row), 4);
    // What nothing comes back of is in the middle of the Smith chart.
    let middle = desk.at_radio(|own, _, _| own.places.smith.get().center());
    desk.cx.simulate_click(middle, Modifiers::default());
    assert_eq!(desk.at_radio(|own, _, _| own.row), 2);

    // A name that somebody looked for goes with the model that had it.
    desk.at_radio(|own, window, cx| {
        own.search.update(cx, |own, cx| own.set_value("coil", window, cx));
        let text = own.text(cx);
        own.take(&text, window, cx);
        assert_eq!(own.search.read(cx).value(), "");
    });

    // The question goes with the model.
    let shell = desk.shell.clone();
    let kept = desk.cx.update(|_, cx| shell.update(cx, |own, cx| own.work(cx)));
    let kept = Question::read(&kept.settings[KEY]);
    assert_eq!(kept, sweep("80 MHz", "120 MHz", "5"));
}

#[gpui::test]
fn a_spectrum_has_the_lines_of_its_formula(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let mut question = Question { page: Page::Spectrum, ..Question::default() };
    question.tones = ["1 kHz".into(), String::new()];
    desk.circuit(SQUARE, &question);
    // The first wave is for the input of the model, with the first tone.
    desk.at_radio(RadioView::add_wave);
    let view = desk.radio();
    desk.until(|_, cx| view.read(cx).fields.waves[0].input == "u");
    desk.at_radio(|own, window, cx| {
        let wave = &own.fields.waves[0];
        assert_eq!(wave.frequency.input.read(cx).value(), "1 kHz");
        wave.peak.input.clone().update(cx, |own, cx| own.set_value("2 V", window, cx));
        wave.mean.input.clone().update(cx, |own, cx| own.set_value("3", window, cx));
    });
    desk.compute();
    desk.at_radio(|own, _, cx| own.read("y", cx));
    desk.until(|_, cx| view.read(cx).spectrum.as_ref().is_some_and(|own| own.name == "y"));
    // 9 + 12 cos + 4 cos^2 is 11 + 12 cos + 2 cos of twice the angle.
    let lines = desk.at_radio(|own, _, _| own.spectrum.clone().unwrap());
    assert_eq!(lines.lines.len(), 3, "{lines:?}");
    for (own, wanted) in lines.lines.iter().zip([11.0, 12.0, 2.0]) {
        assert!((own.peak() - wanted).abs() < 1e-9, "{own:?}");
    }
    // The marker is at the largest one besides the mean, or stays at its product.
    assert_eq!(desk.at_radio(|own, _, _| own.line), 1);
    desk.drawn();
    let place = desk.at_radio(|own, _, _| own.places.lines.get());
    desk.cx.simulate_click(place.bottom_right() - point(px(30.0), px(60.0)), Modifiers::default());
    assert_eq!(desk.at_radio(|own, _, _| own.line), 2);

    // After somebody gave up, the engine is a new one, which this says.
    desk.at_radio(|own, _, cx| {
        own.compute(cx);
        own.end(cx);
        own.read("u", cx);
    });
    let said = desk.at_radio(|own, _, _| own.trouble[1].clone().unwrap());
    assert_eq!(said, "Compute it again to see another variable.");
    desk.compute();
    assert_eq!(desk.at_radio(|own, _, _| own.trouble[1].clone()), None);
}

#[gpui::test]
fn two_tones_have_products(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let mut question = Question { page: Page::Spectrum, ..Question::default() };
    question.tones = ["2.4 GHz".into(), "2.3 GHz".into()];
    (question.harmonics, question.order) = ("1,16".into(), "17".into());
    desk.circuit(MIXER, &question);
    desk.compute();
    let own = desk.at_radio(|own, _, _| own.spectrum.clone().unwrap());
    // The voltage at the last port is what somebody looks for, and there the difference.
    assert_eq!(own.name, "output.v");
    let line = own.lines[desk.at_radio(|own, _, _| own.line)];
    assert_eq!((line.0, line.1, line.product(2)), (1, -1, "1,-1".to_owned()));
    // As `rustscape periodic` has it.
    assert_eq!(format!("{:.6e}", line.peak()), "1.259592e-2");
    assert_eq!(format!("{:.2}", line.phase().unwrap()), "-21.07");
    desk.at_radio(|own, _, cx| {
        own.chosen.near = true;
        cx.notify();
    });
    desk.drawn();
}

#[gpui::test]
fn mistakes_are_said_here_and_among_the_messages(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.circuit(MATCHING, &sweep("1 GHz", "80 MHz", "5"));
    desk.compute();
    let said = "the highest frequency must be above the lowest one";
    assert_eq!(desk.at_radio(|own, _, _| own.trouble[0].clone().unwrap()), said);
    assert!(desk.said().contains(said), "{}", desk.said());
    // They go when it is right.
    desk.at_radio(|own, window, cx| {
        own.fields.from.input.clone().update(cx, |own, cx| own.set_value("1 MHz", window, cx));
    });
    desk.compute();
    assert!(!desk.said().contains(said), "{}", desk.said());

    // One in the model has its place there.
    let text = MATCHING.replace("connect(wave.y, input.e);\n", "");
    let text = text.replace("% at(2, 1)\n", "\n").replace("wave = ", "% wave = ");
    let text = text.replace("inductor(l =", "inductor(q =");
    desk.circuit(&text, &sweep("1 MHz", "80 MHz", "5"));
    desk.compute();
    assert!(desk.at_radio(|own, _, _| own.trouble[0].is_some()));
    let places = desk.read(|own, _| own.messages().iter().filter(|own| own.span.is_some()).count());
    assert!(places > 0, "{}", desk.said());

    let none = "component a\n variables\n  x = 1;\n end\n equations\n  x == 1;\n end\nend\n";
    desk.circuit(none, &sweep("1 MHz", "80 MHz", "5"));
    desk.compute();
    assert_eq!(
        desk.at_radio(|own, _, _| own.trouble[0].clone().unwrap()),
        "the model has no ports"
    );
}

#[gpui::test]
fn a_model_without_inputs_says_so(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let mut question = Question { page: Page::Spectrum, ..Question::default() };
    question.tones = ["1 kHz".into(), String::new()];
    let none = "component a\n variables\n  x = 1;\n end\n equations\n  x == 1;\n end\nend\n";
    desk.circuit(none, &question);
    desk.at_radio(RadioView::add_wave);
    let view = desk.radio();
    desk.until(|_, cx| view.read(cx).asked.is_some() && view.read(cx).asking.is_none());
    assert_eq!(desk.at_radio(|own, _, _| own.label("")), "No inputs in the model");
    desk.drawn();
    desk.circuit(SQUARE, &question);
    desk.at_radio(|own, window, cx| {
        own.add_wave(window, cx);
        assert_eq!(own.label(""), "Loading the inputs");
    });
    desk.until(|_, cx| view.read(cx).fields.waves[0].input == "u");
    assert_eq!(desk.at_radio(|own, _, _| own.label("")), "Choose an input");
}
