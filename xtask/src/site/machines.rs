//! The gallery and the mechanisms. Every number and picture comes from a run
//! while the site is built, so nothing here can be older than the engine.

#![allow(clippy::cast_precision_loss)]

use std::fmt::Write as _;
use std::path::Path;

use serde::Deserialize;

use super::drawing::{self, Axis, Curve, Label, Plot, number};
use super::engine::{Command, Results};
use super::pages::{REPOSITORY, file, stated, way};
use super::{Frame, at, colour, escaped, quoted, read, scene, write};

const PLAN: &str = "site/plan/machines.toml";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    machine: Vec<Machine>,
}

/// A machine as the plan describes it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Machine {
    /// The name in the address of its page.
    name: String,
    field: String,
    title: String,
    /// What one can see in the picture, without numbers that a run could change.
    about: Vec<String>,
    /// The file or directory, and the component if it does not say it.
    model: String,
    component: Option<String>,
    /// The file whose text the page shows, if `model` is a directory.
    text: Option<String>,
    /// Options of the run, which also stand in the command.
    options: Vec<String>,
    /// How it runs in the browser, or why it does not.
    browser: Browser,
    picture: Picture,
    fact: Vec<Fact>,
    /// Variables beside the motion, for a mechanism.
    motion: Option<Vec<String>>,
    /// Whether the gallery shows it, although it is a mechanism.
    #[serde(default)]
    gallery: bool,
    /// Whether the first page of the site shows it.
    #[serde(default)]
    front: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Browser {
    /// Where nothing is said, the time of the model or of the options.
    stop: Option<String>,
    every: Option<String>,
    show: Option<Vec<String>>,
    /// What is different there.
    note: Option<String>,
    /// Why there is no link.
    not: Option<String>,
}

/// A number of the results that the page names.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fact {
    text: String,
    how: How,
    of: String,
    /// The value is divided by the last value of this variable.
    by: Option<String>,
    #[serde(default = "one")]
    times: f64,
    #[serde(default)]
    plus: f64,
    unit: String,
    digits: usize,
    /// The text of the page is true only for such values.
    within: [f64; 2],
}

fn one() -> f64 {
    1.0
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum How {
    Last,
    Most,
    Least,
    /// The most in either direction, for what turns or pushes both ways.
    Largest,
    /// The most without the least.
    Span,
    Mean,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Picture {
    /// Curves over the time.
    Curves { time: Time, panel: Vec<Panel>, alt: String },
    /// Outlines of the bodies at several moments, seen from a direction.
    Motion { from: [f64; 3], moments: usize, until: f64, way: Option<[String; 3]>, alt: String },
    /// A process of a fluid over its enthalpy and pressure, with the border
    /// between liquid and vapour from the tables of the fluid.
    Cycle { corner: Vec<Corner>, tables: String, alt: String },
    /// Nodes of a network with their values.
    Network {
        place: Vec<[f64; 2]>,
        line: Vec<[usize; 2]>,
        value: String,
        angle: String,
        alt: String,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Time {
    unit: String,
    times: f64,
    from: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Panel {
    unit: String,
    #[serde(default = "one")]
    times: f64,
    #[serde(default)]
    plus: f64,
    curve: Vec<Line>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    of: String,
    name: String,
    colour: usize,
    #[serde(default)]
    area: bool,
}

/// A state of the fluid: its pressure in Pa, its flow of energy and its flow.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Corner {
    pressure: String,
    energy: String,
    flow: String,
    /// What happens on the way to the next state, and where the text stands.
    name: String,
    side: String,
}

impl Fact {
    /// The number as text, or what is wrong with it.
    fn value(&self, results: &Results) -> Result<String, String> {
        let own = results.column(&self.of)?;
        let most = own.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let lowest = own.iter().copied().fold(f64::INFINITY, f64::min);
        let last = |own: &[f64]| own.last().copied().unwrap_or(f64::NAN);
        let value = match self.how {
            How::Last => last(own),
            How::Most => most,
            How::Least => lowest,
            How::Largest => most.max(-lowest),
            How::Span => most - lowest,
            How::Mean => mean(results.column("time")?, own),
        };
        let by = self.by.as_ref().map_or(Ok(1.0), |by| results.column(by).map(last))?;
        let value = value / by * self.times + self.plus;
        let [low, high] = self.within;
        if !(low..=high).contains(&value) {
            return Err(format!(
                "`{}` is now {value} {}, and the text is about {low} to {high}",
                self.text, self.unit
            ));
        }
        // All digits, also zeros, say how exact it is.
        let text = format!("{value:.*}", self.digits).replacen('-', "\u{2212}", 1);
        Ok(format!("{text} {}", self.unit).trim_end().to_owned())
    }
}

/// The mean over the time, with straight lines between the moments.
fn mean(times: &[f64], values: &[f64]) -> f64 {
    let steps = times.windows(2).zip(values.windows(2));
    let area: f64 = steps.map(|(t, x)| (t[1] - t[0]) * f64::midpoint(x[0], x[1])).sum();
    area / (times.last().unwrap_or(&0.0) - times.first().unwrap_or(&0.0))
}

impl Picture {
    fn html(&self, results: &Results, view: Option<&str>) -> Result<String, String> {
        let (inner, alt) = match self {
            Self::Curves { time, panel, alt } => (curves(time, panel, results)?, alt),
            Self::Motion { from, moments, until, way, alt } => {
                let view = view.ok_or("a picture of the motion needs `motion`")?;
                let scene = scene::Scene::read(view)?;
                let bodies = scene.outlines(*from, *moments, *until)?;
                let way = way.as_ref().map(|own| way_of(own, *from, results)).transpose()?;
                (drawing::motion(&bodies, &way.unwrap_or_default(), 1.6), alt)
            }
            Self::Cycle { corner, tables, alt } => (cycle(corner, tables, results)?, alt),
            Self::Network { place, line, value, angle, alt } => {
                (network(place, line, [value, angle], results)?, alt)
            }
        };
        Ok(format!(
            "<div class=\"made\" role=\"img\" aria-label=\"{}\">{inner}</div>",
            escaped(alt)
        ))
    }
}

fn way_of(
    names: &[String; 3],
    from: [f64; 3],
    results: &Results,
) -> Result<Vec<(f64, f64)>, String> {
    let [x, y, z] = [&names[0], &names[1], &names[2]].map(|own| results.column(own));
    let (x, y, z) = (x?, y?, z?);
    let look = scene::Look::from(from);
    Ok((0..x.len()).map(|k| look.seen([x[k], y[k], z[k]])).collect())
}

fn curves(time: &Time, panels: &[Panel], results: &Results) -> Result<String, String> {
    let times: Vec<f64> = results.column("time")?.iter().map(|own| own * time.times).collect();
    let low = time.from.unwrap_or(times[0]);
    let x = Axis { low, high: times[times.len() - 1], ratios: false };
    let mut html = String::new();
    for (k, panel) in panels.iter().enumerate() {
        let (mut curves, mut names, mut all) = (Vec::new(), Vec::new(), Vec::new());
        for own in &panel.curve {
            let values = results.column(&own.of)?.iter().map(|own| own * panel.times + panel.plus);
            let points: Vec<(f64, f64)> = times.iter().copied().zip(values).collect();
            all.extend(points.iter().filter(|(x, _)| *x >= low).map(|(_, y)| *y));
            all.extend(own.area.then_some(0.0));
            curves.push(Curve { points, colour: own.colour, area: own.area });
            names.push((own.colour, own.name.clone()));
        }
        html.push_str(&drawing::legend(&names));
        let units = (time.unit.clone(), panel.unit.clone());
        let y = Axis::around(all);
        let below = k + 1 == panels.len();
        html.push_str(&Plot { x, y, curves, labels: Vec::new(), units, below }.html());
    }
    Ok(html)
}

/// The numbers of a table in a file of the library, as in `name = {[1, 2], 'V'}`.
fn table(text: &str, name: &str) -> Result<Vec<f64>, String> {
    let start = format!("    {name} = {{[");
    let own = text.split_once(&start).and_then(|(_, rest)| rest.split_once(']'));
    let (own, _) = own.ok_or_else(|| format!("there is no table `{name}`"))?;
    let own = own.replace("...", " ");
    let numbers = own.split([',', ';']).map(|own| own.trim().parse::<f64>());
    numbers
        .collect::<Result<_, _>>()
        .map_err(|_| format!("`{name}` has something else than numbers"))
}

/// The border between liquid and vapour, as enthalpies in kJ/kg and pressures
/// in bar.
fn border(text: &str) -> Result<Vec<(f64, f64)>, String> {
    let [log_p, liquid, vapour] = ["log_p", "u_liquid", "u_vapour"].map(|own| table(text, own));
    let (log_p, liquid, vapour) = (log_p?, liquid?, vapour?);
    // The volume of the liquid has more pressures, the lowest of which are left out.
    let (log_v, v) = (table(text, "log_p_curve")?, table(text, "v_curve")?);
    // The first column of the products of pressure and volume belongs to the border.
    let products = text.split_once("    pv_vapour = {[").and_then(|(_, own)| own.split_once(']'));
    let (products, _) = products.ok_or("there is no table `pv_vapour`")?;
    let first = |row: &str| row.replace("...", " ").split(',').next()?.trim().parse::<f64>().ok();
    let products: Option<Vec<f64>> = products.split(';').map(first).collect();
    let products = products.filter(|own| own.len() == log_p.len());
    let products = products.ok_or("`pv_vapour` does not have a row for each pressure")?;
    let skipped = log_v.len().checked_sub(log_p.len()).ok_or("the tables do not fit together")?;
    if log_v[skipped..].iter().zip(&log_p).any(|(a, b)| (a - b).abs() > 1e-6) {
        return Err("the tables of the liquid have other pressures".to_owned());
    }
    let left = (0..log_p.len()).map(|k| {
        let p = log_p[k].exp();
        ((liquid[k] + p * v[k + skipped]) / 1e3, p / 1e5)
    });
    let right = (0..log_p.len()).rev();
    let right = right.map(|k| ((vapour[k] + products[k]) / 1e3, log_p[k].exp() / 1e5));
    Ok(left.chain(right).collect())
}

fn cycle(corners: &[Corner], tables: &str, results: &Results) -> Result<String, String> {
    let last = |name: &str| results.column(name).map(|own| own[own.len() - 1]);
    let (mut points, mut labels) = (Vec::new(), Vec::new());
    for own in corners {
        let enthalpy = last(&own.energy)? / last(&own.flow)? / 1e3;
        let at = (enthalpy, last(&own.pressure)? / 1e5);
        points.push(at);
    }
    points.extend(points.first().copied());
    for (own, way) in corners.iter().zip(points.windows(2)) {
        // The middle of a scale of ratios.
        let at = (f64::midpoint(way[0].0, way[1].0), (way[0].1 * way[1].1).sqrt());
        labels.push(Label { at, text: own.name.clone(), side: own.side.clone() });
    }
    let border = border(&read(Path::new(tables))?).map_err(|own| format!("{tables}: {own}"))?;
    // The tables end below the critical point, so the two sides do not meet.
    let (liquid, vapour) = border.split_at(border.len() / 2);
    let side = |own: &[(f64, f64)]| {
        let points = own.iter().copied().filter(|(_, p)| (1.0..=35.0).contains(p)).collect();
        Curve { points, colour: 1, area: false }
    };
    let html = drawing::legend(&[
        (2, "The refrigerant in the machine".to_owned()),
        (1, "Between the lines it is liquid and vapour".to_owned()),
    ]);
    let plot = Plot {
        x: Axis { low: 150.0, high: 530.0, ratios: false },
        y: Axis { low: 1.0, high: 35.0, ratios: true },
        curves: vec![side(liquid), side(vapour), Curve { points, colour: 2, area: false }],
        labels,
        units: ("kJ/kg".to_owned(), "bar".to_owned()),
        below: true,
    };
    Ok(html + &plot.html())
}

fn network(
    places: &[[f64; 2]],
    lines: &[[usize; 2]],
    [value, angle]: [&str; 2],
    results: &Results,
) -> Result<String, String> {
    let last = |name: String| results.column(&name).map(|own| own[own.len() - 1]);
    let count = 1..=places.len();
    let values =
        count.clone().map(|k| last(format!("{value}({k})"))).collect::<Result<Vec<_>, _>>()?;
    let angles = count.map(|k| last(format!("{angle}({k})"))).collect::<Result<Vec<_>, _>>()?;
    let most = angles.iter().fold(1e-9_f64, |most, own| most.max(own.abs()));
    let mut drawn = String::new();
    for [from, to] in lines {
        let place = |k: &usize| k.checked_sub(1).and_then(|k| places.get(k));
        let (Some([a, b]), Some([c, d])) = (place(from), place(to)) else {
            return Err(format!("no line can go from {from} to {to}"));
        };
        let _ = write!(drawn, "<path d=\"M{} {}L{} {}\"/>", a * 10.0, b * 10.0, c * 10.0, d * 10.0);
    }
    let mut nodes = String::new();
    for (k, [x, y]) in places.iter().enumerate() {
        let share = 100.0 * angles[k].abs() / most;
        let _ = write!(
            nodes,
            "<span class=\"bus\" style=\"left:{x}%;top:{y}%;--behind:{share:.0}%\"><b>{}</b>{}</span>",
            k + 1,
            format_args!("{:.3}", values[k])
        );
    }
    let key = format!(
        "<p class=\"key\"><span>Voltage of each bus, relative to the nominal one</span>\
         <span><i></i>Angle behind bus 1, up to {}°</span></p>",
        number(most, 1)
    );
    Ok(format!(
        "{key}<div class=\"network\"><svg viewBox=\"0 0 1000 1000\" preserveAspectRatio=\"none\" \
         aria-hidden=\"true\">{drawn}</svg>{nodes}</div>"
    ))
}

/// A machine after its run.
struct Shown {
    machine: Machine,
    picture: String,
    facts: Vec<(String, String)>,
    /// The address of its page.
    address: String,
}

impl Machine {
    /// The part of the site with its page, by its address and its name.
    fn part(&self) -> (&'static str, &'static str) {
        if self.gallery || self.motion.is_none() {
            ("gallery", "Gallery")
        } else {
            ("mechanisms", "Mechanisms")
        }
    }

    /// The option with this name.
    fn option(&self, name: &str) -> Option<&str> {
        let place = self.options.iter().position(|own| own == name)?;
        self.options.get(place + 1).map(String::as_str)
    }

    /// The command as somebody types it at the root of the repository.
    fn command(&self) -> String {
        let word = |own: &String| {
            let plain = |own: char| own.is_alphanumeric() || "-_./=,:".contains(own);
            if own.chars().all(plain) { own.clone() } else { format!("\"{own}\"") }
        };
        let mut lines = vec![format!("rustscape run {}", self.model)];
        lines[0].extend(self.component.iter().flat_map(|own| [" ", own]));
        for own in &self.options {
            let word = word(own);
            if own.starts_with("--") {
                lines.push(word);
            } else if let Some(line) = lines.last_mut() {
                let _ = write!(line, " {word}");
            }
        }
        // Short options share a line.
        let mut command = String::new();
        let mut length = 0;
        for (k, line) in lines.iter().enumerate() {
            if k > 0 && length + line.len() > 76 {
                command.push_str(" \\\n ");
                length = 1;
            }
            command.push_str(if k > 0 { " " } else { "" });
            command.push_str(line);
            length += line.len() + 1;
        }
        command
    }

    fn show(self, command: &Command, place: &Path) -> Result<Shown, String> {
        let address = format!("{}/{}/", self.part().0, self.name);
        let page = file(place, &address);
        let mut arguments = vec![self.model.clone()];
        arguments.extend(self.component.clone());
        arguments.extend(self.options.iter().cloned());
        let view = self.motion.as_ref().map(|_| page.with_file_name("motion.html"));
        for own in self.motion.iter().flatten() {
            arguments.extend(["--plot".to_owned(), own.clone()]);
        }
        // The directory of the page has to be there for the command.
        write(&page, b"")?;
        let results = command.results(&arguments, view.as_deref())?;
        let view = view.map(|own| read(&own)).transpose()?;
        let picture = self.picture.html(&results, view.as_deref())?;
        let facts = self.fact.iter().map(|own| Ok((own.text.clone(), own.value(&results)?)));
        let facts = facts.collect::<Result<_, String>>()?;
        Ok(Shown { machine: self, picture, facts, address })
    }

    fn source(&self) -> &str {
        self.text.as_ref().unwrap_or(&self.model)
    }

    /// The link to the page that runs models, or why there is none.
    fn link(&self, text: &str) -> String {
        let own = &self.browser;
        if let Some(why) = &own.not {
            return format!("<p>{}</p>", escaped(why));
        }
        let stop = own.stop.as_deref().or(self.option("--stop")).or(stated(text)).unwrap_or("10 s");
        let every = own.every.as_deref().or(self.option("--interval")).unwrap_or_default();
        let show = own.show.as_ref().map_or_default(|own| own.join("\n"));
        let note = own.note.as_ref().map(|own| format!("<p>{}</p>", escaped(own)));
        format!(
            "<p><a class=\"go\" href=\"../../run/\" data-model=\"site-model\" data-stop=\"{}\" \
             data-every=\"{}\" data-show=\"{}\">Run it in the browser</a></p>{}",
            escaped(stop),
            escaped(every),
            escaped(&show),
            note.unwrap_or_default()
        )
    }
}

impl Shown {
    fn page(&self, near: [Option<&Self>; 2], frame: &Frame) -> Result<String, String> {
        let own = &self.machine;
        let text = read(Path::new(own.source()))?;
        let (list, above) = own.part();
        let head = format!(
            "<div class=\"head\"><div><p><a href=\"../\">{above}</a>, {}</p><h1>{}</h1></div></div>",
            escaped(&own.field),
            escaped(&own.title)
        );
        let picture = if own.motion.is_some() {
            format!(
                "<iframe src=\"motion.html\" title=\"Motion: {}\" sandbox=\"allow-scripts\"></iframe>\
                 <p class=\"hint\">Drag to turn, use the wheel or two fingers to come closer, and move \
                 the slider to choose the time. <a href=\"motion.html\">Open it alone</a></p>",
                escaped(&own.title)
            )
        } else {
            self.picture.clone()
        };
        let mut about = String::new();
        for text in &own.about {
            let _ = write!(about, "<p>{}</p>", escaped(text));
        }
        let packages = own.model.strip_prefix("packs/").and_then(|own| own.split('/').next());
        let packages =
            packages.filter(|own| Path::new("packs").join(own).join("rustscape.lock").exists());
        let mut command = own.command();
        if let Some(package) = packages {
            command = format!("rustscape package install --project packs/{package}\n{command}");
        }
        let main = format!(
            "<main class=\"machine\" id=\"content\" tabindex=\"-1\"><div class=\"show\">{picture}</div>\
             <div class=\"tell\"><div>{about}{}</div>{}</div>\
             <h2>Repeat it</h2><p>In a copy of the repository, this command gives the same results. The \
             pages were made with it.</p><pre>{}</pre>\
             <h2>The model</h2><p><a href=\"{REPOSITORY}/blob/main/{source}\">{source}</a></p>\
             <pre id=\"site-model\">{}</pre>{}</main>",
            own.link(&text),
            self.facts(),
            colour::coloured(&command, "sh"),
            colour::coloured(&text, "scape"),
            steps(near, &self.address),
            source = own.source()
        );
        let source = "The picture and the numbers were computed when this site was built.";
        let about = own.about.first().map_or("", String::as_str);
        Ok(frame.fill(&self.address, &own.title, about, [&head, &main, source], list))
    }

    fn facts(&self) -> String {
        let line = |(name, value): &(String, String)| {
            format!("<div><dt>{}</dt><dd>{}</dd></div>", escaped(name), escaped(value))
        };
        format!("<dl class=\"facts\">{}</dl>", self.facts.iter().map(line).collect::<String>())
    }

    /// What the search finds, as for a page of the documentation.
    fn entry(&self) -> String {
        let own = &self.machine;
        let above = own.part().1;
        let text = format!("{}. {}", own.field, own.about.join(" "));
        let (title, address) = (quoted(&own.title), quoted(&self.address));
        format!("[{title},{address},{},[[\"\",{title},{}]]]", quoted(above), quoted(&text))
    }

    /// The machine in a list, on a page with this address.
    fn card(&self, from: &str) -> String {
        let own = &self.machine;
        let first = self.facts.first().map(|(name, value)| {
            format!("<p class=\"fact\">{}: <b>{}</b></p>", escaped(name), escaped(value))
        });
        format!(
            "<article class=\"card\"><h3><a href=\"{}\">{}</a></h3><p class=\"field\">{}</p>{}{}</article>",
            way(from, &self.address),
            escaped(&own.title),
            escaped(&own.field),
            self.picture,
            first.unwrap_or_default()
        )
    }
}

fn steps([before, next]: [Option<&Shown>; 2], from: &str) -> String {
    let link = |own: &Shown, text: &str, class: &str| {
        let (way, title) = (way(from, &own.address), escaped(&own.machine.title));
        format!("<a class=\"{class}\" href=\"{way}\"><small>{text}</small>{title}</a>")
    };
    let before = before.map_or_default(|own| link(own, "Before", "before"));
    let next = next.map_or_default(|own| link(own, "Next", "next"));
    format!("<div class=\"near\">{before}{next}</div>")
}

/// Runs all machines and writes their pages. The result is what the first page
/// of the site shows of them, and what the search finds.
pub fn build(place: &Path, command: &Command, frame: &Frame) -> Result<(String, String), String> {
    let plan: Plan =
        toml::from_str(&read(Path::new(PLAN))?).map_err(|problem| at(Path::new(PLAN), &problem))?;
    let (mut shown, mut problems) = (Vec::new(), Vec::new());
    for own in plan.machine {
        let name = own.name.clone();
        match own.show(command, place) {
            Ok(own) => shown.push(own),
            Err(problem) => problems.push(format!("{name}: {}", problem.trim_end())),
        }
    }
    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }
    let some = |wanted: &dyn Fn(&Machine) -> bool| {
        shown.iter().filter(|own| wanted(&own.machine)).collect::<Vec<_>>()
    };
    for (part, title, about, list) in [
        (
            "gallery",
            "Machines and their results",
            "Each picture was computed by rustscape when this site was built. Every machine has its \
             model, its main numbers and the command that repeats them.",
            some(&|own| own.part().0 == "gallery"),
        ),
        (
            "mechanisms",
            "Mechanisms to turn and play",
            "These bodies move as rustscape computed it. Open one to turn it, to play it and to compare \
             the motion with its curves.",
            some(&|own| own.motion.is_some()),
        ),
    ] {
        let address = format!("{part}/");
        let own: Vec<_> = list.iter().filter(|own| own.machine.part().0 == part).collect();
        for (k, shown) in own.iter().enumerate() {
            let near = [k.checked_sub(1).map(|k| *own[k]), own.get(k + 1).map(|own| **own)];
            write(&file(place, &shown.address), shown.page(near, frame)?.as_bytes())?;
        }
        let cards: String = list.iter().map(|own| own.card(&address)).collect();
        let head = format!("<div class=\"head\"><div><h1>{title}</h1><p>{about}</p></div></div>");
        let main = format!("<main class=\"cards\" id=\"content\" tabindex=\"-1\">{cards}</main>");
        let source = "The pictures and the numbers were computed when this site was built.";
        let html = frame.fill(&address, title, about, [&head, &main, source], part);
        write(&file(place, &address), html.as_bytes())?;
    }
    eprintln!("{} machines were run", shown.len());
    let front = some(&|own| own.front).into_iter().map(|own| own.card("")).collect();
    let index = shown.iter().map(Shown::entry).collect::<Vec<_>>().join(",\n");
    Ok((front, index))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fact(how: How, within: [f64; 2]) -> Fact {
        let (text, of) = ("Speed".to_owned(), "w".to_owned());
        let unit = "rad/s".to_owned();
        Fact { text, how, of, by: None, times: 1.0, plus: 0.0, unit, digits: 1, within }
    }

    #[test]
    fn the_largest_value_can_be_negative() {
        let results = Results::read("time [s],w [rad/s]\n0,1.4\n1,-2.1\n2,0.5\n").unwrap();
        let value = |how| fact(how, [-9.0, 9.0]).value(&results).unwrap();
        assert_eq!(value(How::Largest), "2.1 rad/s");
        assert_eq!(value(How::Most), "1.4 rad/s");
        assert_eq!(value(How::Least), "\u{2212}2.1 rad/s");
        assert_eq!(value(How::Span), "3.5 rad/s");
        // (1.4 - 2.1)/2 + (0.5 - 2.1)/2, over two seconds.
        assert_eq!(fact(How::Mean, [-0.576, -0.574]).value(&results).unwrap(), "\u{2212}0.6 rad/s");
    }

    #[test]
    fn a_result_outside_its_range_is_named() {
        let results = Results::read("time [s],w [rad/s]\n0,1.4\n1,-2.1\n").unwrap();
        let problem = fact(How::Largest, [1.0, 2.0]).value(&results).unwrap_err();
        assert!(problem.contains("Speed") && problem.contains("2.1 rad/s"), "{problem}");
        assert!(problem.contains("1 to 2"), "{problem}");
    }
}
