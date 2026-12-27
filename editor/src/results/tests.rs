//! The panel without an engine.

use super::*;
use crate::engine::Column;
use gpui::TestAppContext;

fn results(names: &[&str], rows: usize) -> Results {
    let column = |name: &&str| Column { name: (*name).into(), unit: "V".into(), last: Some(1.0) };
    Results { rows, columns: names.iter().map(column).collect(), ..Results::default() }
}

/// The panel, and what it has asked for.
fn panel(cx: &mut TestAppContext) -> (Entity<ResultsView>, Rc<Cell<Vec<Asked>>>) {
    cx.update(gpui_component::init);
    let (view, cx) = cx.add_window_view(|window, cx| {
        ResultsView::new(vec!["b".to_owned(), "gone".to_owned()], window, cx)
    });
    let asked = Rc::new(Cell::new(Vec::new()));
    let heard = asked.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, asked: &Asked, _| {
            let mut all = heard.take();
            all.push(asked.clone());
            heard.set(all);
        })
        .detach();
    });
    (view, asked)
}

fn names(view: &ResultsView) -> Vec<String> {
    view.listed("").into_iter().map(|own| own.name).collect()
}

#[gpui::test]
fn a_run_with_faults_is_compared_with_the_healthy_one(cx: &mut TestAppContext) {
    let (view, asked) = panel(cx);
    view.update(cx, |own, cx| own.set(Which::Healthy, results(&["a", "b"], 2), cx));
    // Only what the last run had a curve of, and what this one knows.
    let columns = |which| vec![Asked::Column(which, 0), Asked::Column(which, 2)];
    assert_eq!(asked.take(), columns(Which::Healthy));
    view.update(cx, |own, cx| own.set(Which::Faulty, results(&["a", "b", "b.open"], 3), cx));
    assert_eq!(asked.take(), columns(Which::Faulty));
    // The healthy run may end later. The other one is still what the pages show.
    view.update(cx, |own, cx| own.set(Which::Healthy, results(&["a", "b"], 2), cx));
    assert_eq!(asked.take(), columns(Which::Healthy));
    view.update(cx, |own, cx| {
        assert_eq!((own.which, own.runs().count()), (Which::Faulty, 2));
        assert_eq!(names(own), ["a", "b", "b.open"]);
        own.arrived(Which::Healthy, 0, vec![0.0, 1.0], cx);
        own.arrived(Which::Faulty, 0, vec![0.0, 1.0, 3.0], cx);
        assert_eq!(own.whole(), Some((0.0, 3.0)));
        // A new curve is asked of both runs, as far as they have it.
        own.show("a", true, cx);
        own.show("b.open", true, cx);
        assert_eq!(own.saved(), Which::BOTH);
        own.release(Which::Healthy, cx);
        assert_eq!(own.saved(), [Which::Faulty]);
        own.forget_faulty(cx);
        assert_eq!((own.which, own.runs().count()), (Which::Healthy, 1));
    });
    let wanted = [(Which::Healthy, 1), (Which::Faulty, 1), (Which::Faulty, 3)];
    assert_eq!(asked.take(), wanted.map(|(which, number)| Asked::Column(which, number)));
}

#[gpui::test]
fn the_list_has_what_is_selected_in_the_diagram(cx: &mut TestAppContext) {
    let (view, _) = panel(cx);
    let columns = ["coil.i", "coil.p.v", "coil_2.i", "speed"];
    view.update(cx, |own, cx| {
        own.set(Which::Healthy, results(&columns, 1), cx);
        own.follow(vec!["coil".to_owned()], cx);
        assert_eq!(names(own), ["coil.i", "coil.p.v"]);
        assert_eq!(own.listed("p.v").len(), 1);
        own.follow(vec!["coil.p".to_owned(), "speed".to_owned()], cx);
        assert_eq!(names(own), ["coil.p.v", "speed"]);
        own.all = true;
        assert_eq!(names(own).len(), 4);
        // Another selection narrows the list again, and none shows everything.
        own.follow(vec!["coil_2".to_owned()], cx);
        assert_eq!(names(own), ["coil_2.i"]);
        own.follow(Vec::new(), cx);
        assert_eq!(names(own).len(), 4);
    });
}

#[gpui::test]
fn a_part_of_the_time_stays_only_if_the_next_run_has_it(cx: &mut TestAppContext) {
    let (view, _) = panel(cx);
    view.update(cx, |own, cx| {
        for (long, expected) in [(4.0, Some((1.0, 2.0))), (1.5, None)] {
            own.span = Some((1.0, 2.0));
            own.set(Which::Healthy, results(&["b"], 2), cx);
            own.arrived(Which::Healthy, 0, vec![0.0, long], cx);
            assert_eq!(own.span, expected);
        }
    });
}
