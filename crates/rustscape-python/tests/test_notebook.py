"""What notebooks show of the objects. No notebook is needed for this."""

from __future__ import annotations

import base64
import math
import re
import xml.etree.ElementTree as ElementTree
from html.parser import HTMLParser
from pathlib import Path
from typing import TYPE_CHECKING

import numpy as np
import pytest

from rustscape import CompiledModel, Error, Figure, Netlist, Project, Simulation, _notebook
from rustscape.build import Library

if TYPE_CHECKING:
    from numpy.typing import ArrayLike

SVG = "{http://www.w3.org/2000/svg}"
HOSTILE = [
    "<script>alert(1)</script>",
    "</script><script>alert(1)</script>",
    "</title></svg><img src=x onerror=alert(1)>",
    "\"' onload=alert(1) x='",
    "]]><script>alert(1)</script>",
    "<a href='javascript:alert(1)'>x</a>",
    "</iframe><script>alert(1)</script>",
    "&lt;script&gt;alert(1)&lt;/script&gt; {{data}}",
    "$\\href{javascript:alert(1)}{x}$ \\(y\\)",
    "a\x00b\x07c\u202ed\ufffe\n",
]

CIRCUIT = """component circuit
  components
    source = foundation.electrical.sources.dc_voltage(v0 = {12, 'V'});
    coil = foundation.electrical.elements.inductor(l = {10, 'mH'});
    load = foundation.electrical.elements.resistor(R = {1, 'Ohm'});
    ground = foundation.electrical.elements.reference;
  end
  connections
    connect(source.p, coil.p);
    connect(coil.n, load.p);
    connect(source.n, load.n, ground.V);
  end
end
"""

PENDULUM = """mechanism pendulum
  bodies
    bob = sphere({1, 'kg'}, {0.1, 'm'}, at = {[0.5 0 0], 'm'});
  end
  joints
    hinge = revolute(ground, bob, [0 -1 0]);
  end
end"""

NETLIST = """A filter
v1 in 0 ac 1 dc 12
r1 in out 1k
c1 out 0 1u
.op
.dc v1 5 0 -0.1
.ac dec 20 1 1meg
.end
"""


class Reader(HTMLParser):
    """The elements of a cell and its text, as a browser reads them."""

    def __init__(self, html: str) -> None:
        super().__init__()
        self.elements: list[tuple[str, dict[str, str | None]]] = []
        self.pieces: list[str] = []
        self.feed(html)
        self.close()

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        self.elements.append((tag, dict(attrs)))

    def handle_data(self, data: str) -> None:
        self.pieces.append(data)

    @property
    def text(self) -> str:
        return "".join(self.pieces)

    def only(self, tag: str) -> dict[str, str]:
        (found,) = [own for name, own in self.elements if name == tag]
        return {name: value or "" for name, value in found.items()}


def shown(own: object) -> str:
    """What a notebook gets from an object."""
    html = own._repr_html_()  # type: ignore[attr-defined]
    assert isinstance(html, str) and len(html) <= 2_000_000
    allowed = {"div", "img", "p", "span", "code", "iframe", "table", "thead", "tbody", "tr", "th", "td"}
    for tag, attributes in Reader(html).elements:
        assert tag in allowed
        assert not any(name.startswith("on") for name in attributes)
        assert not str(attributes.get("src", "data:")).startswith("javascript")
    return html


def picture(html: str) -> ElementTree.Element:
    """The image in a cell, which must be sound XML without anything active."""
    source = Reader(html).only("img")["src"]
    start = "data:image/svg+xml;base64,"
    assert source.startswith(start)
    root = ElementTree.fromstring(base64.b64decode(source[len(start) :]))
    allowed = {"svg", "title", "style", "rect", "path", "circle", "text", "g"}
    for element in root.iter():
        assert element.tag.removeprefix(SVG) in allowed
        assert not any(name.startswith("on") or "href" in name for name in element.attrib)
    return root


def texts(root: ElementTree.Element) -> list[str]:
    return [own.text or "" for own in root.iter(f"{SVG}text")]


def heights(root: ElementTree.Element) -> list[list[float]]:
    """How far down the points of each curve are."""
    curves = [own.attrib["d"] for own in root.iter(f"{SVG}path") if own.get("class") == "curve"]
    return [[float(pair.split()[1]) for pair in re.findall(r"[ML]([^ML]+)", d)] for d in curves]


def drawn(values: ArrayLike, times: ArrayLike | None = None, name: str = "x") -> Figure:
    own = np.asarray(values, dtype=np.float64)
    along = np.linspace(0, 1, len(own)) if times is None else np.asarray(times, dtype=np.float64)
    axis = _notebook._Axis(float(along[0]), float(along[-1]))
    curve = _notebook._Curve(name, "V", lambda: own)
    return _notebook._drawn("test", ("time in s", along, axis), [curve], [])


@pytest.fixture(scope="module")
def pendulum() -> Simulation:
    run = Project.from_text("pendulum.scape", PENDULUM).model().compile().simulate(stop=5)
    run.run()
    return run


def test_a_model_shows_its_diagram(tmp_path: Path) -> None:
    model = Project.from_text("circuit.scape", CIRCUIT).model()
    compiled = model.compile(adjustable=["load.R"])
    for own in (model, compiled):
        html = shown(own)
        names = texts(picture(html))
        assert {"source", "coil", "load", "ground", "resistor"} <= set(names)
        assert "load.R in Ohm" in html
    figure = model.diagram()
    assert repr(figure) == "<rustscape.Figure of circuit>"
    assert "prefers-color-scheme:dark" in figure.svg
    figure.save(tmp_path / "circuit.svg")
    assert (tmp_path / "circuit.svg").read_text(encoding="utf-8") == figure.svg
    assert len(compiled.diagram(levels=2).svg) >= len(figure.svg)
    # The text of a terminal is as before.
    assert repr(model) == "<rustscape.Model circuit>"


def test_a_model_without_parts_shows_what_is_in_it(lag: CompiledModel) -> None:
    text = Reader(shown(lag)).text
    assert "lag has no parts" in text
    assert "inputuV" in text and "adjustable parametertaus" in text and "variablexV" in text
    simulation = lag.simulate()
    assert "Nothing is recorded yet" in shown(simulation)
    assert "Nothing is recorded" in shown(simulation.results)


def test_results_show_curves_with_names_units_and_times(lag: CompiledModel) -> None:
    simulation = lag.simulate(stop=0.004)
    simulation.set("tau", 0.001)
    simulation.run()
    html = shown(simulation.results)
    assert shown(simulation) == html
    root = picture(html)
    found = texts(root)
    assert "lag" in found and "x in V" in found and "time in ms" in found and "4" in found
    # The input is constant, and the note says so.
    assert "u in V" not in found
    assert "1 of 2 variables are shown." in html and "results.plot" in html
    (curve,) = heights(root)
    assert len(curve) > 10 and curve == sorted(curve, reverse=True)

    both = simulation.results.plot(["*"], title="Both")
    assert {"Both", "x in V", "u in V"} <= set(texts(picture(shown(both))))
    with pytest.raises(Error, match="no variable matches"):
        simulation.results.plot(["nothing"])


def test_of_many_variables_a_few_are_chosen(chain: CompiledModel) -> None:
    simulation = chain.simulate(stop=1, memory_limit=1)
    simulation.run()
    html = shown(simulation.results)
    assert len(heights(picture(html))) == 6
    assert "6 of 40 variables are shown." in html
    assert len(heights(picture(shown(simulation.results.plot(["**"]))))) == 40


def test_too_many_variables_are_refused() -> None:
    names = " ".join(f"x{k} = {{0, 'm'}};" for k in range(41))
    rates = " ".join(f"der(x{k}) == {{1, 'm/s'}};" for k in range(41))
    text = f"component many\n variables\n {names}\n end\n equations\n {rates}\n end\nend"
    simulation = Project.from_text("many.scape", text).model().compile().simulate(stop=1)
    simulation.run()
    with pytest.raises(Error, match="41 variables match") as caught:
        simulation.results.plot(["**"])
    assert caught.value.code == "too-large"


def test_long_curves_keep_their_ends() -> None:
    values = np.sin(np.linspace(0, 1000, 1_000_000))
    values[123_456], values[654_321] = 7, -3
    figure = drawn(values)
    root = picture(shown(figure))
    assert len(figure.svg) < 40_000 and "−3 … 7" in texts(root)
    (curve,) = heights(root)
    exact = drawn([7, -3])
    (ends,) = heights(picture(shown(exact)))
    assert (min(curve), max(curve)) == (ends[0], ends[1])
    assert "smallest and the largest" in figure.notes[0]


def test_ten_million_values_fit_into_a_notebook(chain: CompiledModel) -> None:
    simulation = chain.simulate(stop=250, interval=1e-3)
    simulation.run()
    results = simulation.results
    assert len(results) * len(results.columns) >= 10_000_000
    html = shown(results)
    found = texts(picture(html))
    values = results["x0"]
    low, high = (f"{own:.5g}".replace("-", "−") for own in (values.min(), values.max()))
    assert f"{low} … {high}" in found
    shown(results.plot(["**"]))


@pytest.mark.parametrize("size", [1.7e308, 1e6, 1.0, 1e-7, 4e-322])
def test_numbers_of_any_size_can_be_drawn(size: float) -> None:
    (curve,) = heights(picture(shown(drawn(size * np.sin(np.linspace(0, 6.283, 101))))))
    assert max(curve) - min(curve) > 50 and all(map(math.isfinite, curve))


def test_curves_that_are_not_ordinary() -> None:
    for level in (0.0, 293.15, -1e300):
        (curve,) = heights(picture(shown(drawn([level] * 2000))))
        assert len(set(curve)) == 1
    alone = picture(shown(drawn([3.0])))
    assert len(list(alone.iter(f"{SVG}circle"))) == 1

    values = np.linspace(0, 1, 5000)
    values[1000:2000], values[3000:3100] = math.nan, math.inf
    figure = drawn(values)
    picture(shown(figure))
    assert "Gaps are where x is infinite" in figure.notes[1]
    assert re.findall(r'class="curve" d="([^"]*)"', figure.svg)[0].count("M") == 3
    assert "no number is finite" in texts(picture(shown(drawn([math.nan, math.inf]))))


def test_different_curves_are_not_called_repeated() -> None:
    first, second, alike = np.zeros((3, 10_000))
    first[1010:1060], second[5010:5060], alike[1010:1060] = 1, 1, 1 + 1e-9
    missing = np.full(10_000, math.nan)
    curves = [
        _notebook._Curve(name, "V", lambda own=own: own)  # type: ignore[misc]
        for name, own in [("a", first), ("b", second), ("c", alike), ("d", missing)]
    ]
    found, notes = _notebook._chosen(curves, "plot")
    assert [own.name for own in found] == ["a", "b"]
    assert notes[0].startswith("2 of 4 variables are shown.") and "never finite" in notes[0]


@pytest.mark.parametrize("count", [40, 301])
def test_sweeps_within_sweeps_say_what_is_missing(count: int) -> None:
    along = np.tile(np.linspace(0, 1, 1000), count)
    values = along * np.repeat(np.arange(count), 1000)
    values[123_456 % len(values)], values[7_500] = 1000, -1000
    axis = _notebook._Axis(0, 1)
    curves = [_notebook._Curve(f"x{k}", "V", lambda: values) for k in range(40)]
    figure = _notebook._drawn("test", ("v in V", along, axis), curves, [])
    root = picture(shown(figure))
    lines = heights(root)
    assert len(lines) == 40 * min(count, 50)
    (ends,) = heights(picture(shown(drawn([-1000, 1000]))))
    own = [y for line in lines[: min(count, 50)] for y in line]
    assert (max(own), min(own)) == (ends[0], ends[1])
    assert ("At most 50 of 301 sweeps" in figure.notes[0]) == (count == 301)


def test_long_pictures_can_be_scrolled_and_large_ones_saved() -> None:
    def chain(count: int) -> str:
        kind = "foundation.electrical.elements"
        parts = "".join(f"r{k} = {kind}.resistor;\n" for k in range(count))
        wires = "".join(f"connect(r{k}.n, r{k + 1}.p);\n" for k in range(count - 1))
        text = f"component c\ncomponents\n{parts} g = {kind}.reference;\nend\n"
        text += f"connections\n{wires} connect(r0.p, g.V);\nend\nend"
        return shown(Project.from_text("c.scape", text).model())

    image = Reader(chain(30)).only("img")
    width = int(image["width"])
    assert width > 3000 and f"min-width: {width * 7 // 10}px" in image["style"]
    large = Reader(chain(3000)).text
    assert "too much for a notebook" in large and "Figure" in large


def test_jumps_at_events_are_upright() -> None:
    figure = drawn([0, 0, 5, 5], [0, 1, 1, 2])
    points = re.findall(r"[ML]([\d.]+) ([\d.]+)", figure.svg.split('class="curve"')[1])
    assert points[1][0] == points[2][0] and points[1][1] != points[2][1]


@pytest.mark.parametrize("text", HOSTILE)
def test_texts_never_become_code(text: str, pendulum: Simulation) -> None:
    root = picture(shown(drawn([1, 2], name=text)))
    plain = re.sub("[\x00-\x1f\u202e\ufffe]", " ", text)
    assert any(own.startswith(plain[:20]) for own in texts(root))
    results = pendulum.results
    assert "alert" not in "".join(tag for tag, _ in Reader(shown(results)).elements)
    assert plain[:20] in texts(picture(shown(results.plot(title=text))))[0]

    library = Library()
    inner = library.component(text)
    x = inner.variable("x", "1")
    inner.equation(x, 1)
    outer = library.component(text)
    outer.child("a", inner.finish())
    model = library.model(outer.finish())
    shown(model)
    shown(model.compile())
    picture(shown(model.diagram()))

    # Notebooks look for formulas in each piece of a text.
    pieces = Reader(_notebook._paragraphs([text])).pieces
    assert not any(re.search(r"\$.|\\.", own) for own in pieces)

    motion = pendulum.view(title=text)
    frame = Reader(shown(motion)).only("iframe")
    assert frame["sandbox"] == "allow-scripts" and frame["srcdoc"] == motion.page
    inside = Reader(motion.page)
    assert [name for name, _ in inside.elements].count("script") == 2
    assert not {"img", "a", "iframe"} & {name for name, _ in inside.elements}


def test_names_of_bodies_never_become_code(tmp_path: Path) -> None:
    name = "&lt;/script&gt;&lt;script&gt;alert(1)&lt;/script&gt;"
    inertial = '<inertial><mass value="1"/><inertia ixx="1" iyy="1" izz="1"/></inertial>'
    (tmp_path / "brick.urdf").write_text(
        f"""<robot name="brick"><link name="base"/><link name="{name}">{inertial}<visual>
        <geometry><box size="1 1 1"/></geometry></visual></link>
        <joint name="hinge" type="continuous"><parent link="base"/><child link="{name}"/></joint>
        </robot>"""
    )
    project = Project.from_text("use.scape", "component use\n components\n  r = brick;\n end\nend")
    project.add_robot(tmp_path / "brick.urdf")
    model = project.model("use")
    shown(model)
    run = model.compile().simulate(stop=0.1)
    run.run()
    for own in (run, run.view(["**"])):
        page = Reader(shown(own)).only("iframe")["srcdoc"]
        assert page.count("</script>") == 2 and "<script>alert" not in page


def test_a_mechanism_shows_its_motion(pendulum: Simulation, tmp_path: Path) -> None:
    html = shown(pendulum)
    frame = Reader(html).only("iframe")
    assert frame["srcdoc"].startswith("<!DOCTYPE html>") and frame["height"] == "480"
    assert "Content-Security-Policy" in frame["srcdoc"]
    assert not re.search(r"https?://(?!www\.w3\.org/2000/svg)", frame["srcdoc"])
    assert "Its curves are in" in html

    whole = pendulum.view(["hinge.*"], "Swing", height=300)
    assert repr(whole) == "<rustscape.Motion of Swing>" and "hinge.w" in whole.page
    small = pendulum.view(limit=70_000, height=300)
    assert len(shown(small)) <= 70_000 < len(shown(whole))
    assert re.fullmatch(r"\d+ of \d+ recorded moments are shown\.", small.notes[0])
    assert small.notes[0] in shown(small)
    small.save(tmp_path / "swing.html")
    assert (tmp_path / "swing.html").read_text(encoding="utf-8") == small.page
    with pytest.raises(Error, match="bytes") as caught:
        pendulum.view(limit=10_000)
    assert caught.value.code == "too-large"


def test_an_error_names_a_limit_that_is_enough(pendulum: Simulation) -> None:
    for limit in (0, 10_000, 28_159, 33_000):
        with pytest.raises(Error, match="does not fit into") as caught:
            pendulum.view(limit=limit)
        assert caught.value.message.startswith(f"the motion does not fit into {limit} bytes")
        enough = int(re.findall(r"\d+", caught.value.message)[1])
        assert len(shown(pendulum.view(limit=enough))) <= enough


def test_names_do_not_make_a_motion_larger_than_its_limit(tmp_path: Path) -> None:
    # Each of these signs needs six in an attribute.
    name = "'" * 9000
    inertial = '<inertial><mass value="1"/><inertia ixx="1" iyy="1" izz="1"/></inertial>'
    (tmp_path / "brick.urdf").write_text(
        f"""<robot name="brick"><link name="base"/><link name="{name}">{inertial}<visual>
        <geometry><box size="1 1 1"/></geometry></visual></link>
        <joint name="hinge" type="continuous"><parent link="base"/><child link="{name}"/></joint>
        </robot>"""
    )
    project = Project.from_text("use.scape", "component use\n components\n  r = brick;\n end\nend")
    project.add_robot(tmp_path / "brick.urdf")
    run = project.model("use").compile().simulate(stop=10, interval=1e-3)
    run.run()
    own = run.view(limit=200_000)
    assert "recorded moments are shown" in own.notes[0]
    assert 150_000 < len(shown(own).encode()) <= 200_000


def test_a_motion_that_cannot_be_shown_leaves_the_curves() -> None:
    model = Project.from_text("pendulum.scape", PENDULUM).model().compile()
    run = model.simulate(stop=1, record=["hinge.w"])
    run.run()
    html = shown(run)
    assert "The motion is not shown: the view needs hinge.q" in Reader(html).text
    assert "hinge.w in rad/s" in texts(picture(html))


def test_netlists_show_tables_and_curves() -> None:
    netlist = Netlist.from_text("filter.cir", NETLIST)
    text = Reader(shown(netlist.run(0))).text
    assert "namevalueunit" in text and "out.v12V" in text
    sweep = picture(shown(netlist.run(1).plot(["out.v"])))
    assert "v1 in V" in texts(sweep)
    (curve,) = heights(sweep)
    # The sweep goes down, and the picture from the left to the right.
    assert min(curve) == curve[0] and max(curve) == curve[-1]
    response = picture(shown(netlist.run(2).plot(["out.v.*"])))
    assert {"|out.v| in V", "angle of out.v in deg", "frequency in Hz", "1e6"} <= set(
        texts(response)
    )
    shown(netlist.model(0))


def test_studies_of_faults_show_a_table() -> None:
    text = """component tank
      variables
        level = {value = {2, 'm'}, priority = priority.high};
      end
      equations
        law : der(level) == {-0.1, '1/s'}*level;
      end
      faults
        fault blocked
          equations
            law : der(level) == {0, 'm/s'};
          end
        end
      end
    end"""
    table = Project.from_text("tank.scape", text).fault_study(outputs=["level"], stop=10)
    found = Reader(shown(table)).text
    assert "level [m]" in found and "none" in found and "blocked" in found and "0.7357" in found


def test_wide_tables_of_faults_name_all_columns() -> None:
    names = [f"y{k}" for k in range(10)]
    text = f"""component wide
      variables
        level = {{value = {{2, 'm'}}, priority = priority.high}};
        {" ".join(f"{own} = {{1, 'm'}};" for own in names)}
      end
      equations
        law : der(level) == {{-0.1, '1/s'}}*level;
        {" ".join(f"{own} == level;" for own in names)}
      end
      faults
        fault blocked
          equations
            law : der(level) == {{0, 'm/s'}};
          end
        end
      end
    end"""
    study = Project.from_text("wide.scape", text).fault_study(outputs=names, stop=1)
    found = shown(study)
    heads = re.findall(r"<th>(.*?)</th>", found)
    assert heads == ["fault", "status", "reason", *(f"{own} [m]" for own in names[:9])]
    # Ten outputs, and five columns about the faults.
    assert "12 of 15 columns are shown." in found


def test_a_run_of_another_thread_shows_its_text(lag: CompiledModel) -> None:
    simulation = lag.simulate(stop=1)
    seen: list[object] = []

    def look(time: float) -> float:
        seen.append(simulation._repr_html_())
        return 1.0

    simulation.set_input_function("u", look, every=0.5)
    simulation.run()
    assert seen and all(own is None for own in seen)


def test_only_numpy_is_needed() -> None:
    source = Path(_notebook.__file__).read_text(encoding="utf-8")
    known = "__future__|csv|io|math|re|unicodedata|base64|dataclasses|html|itertools|pathlib|typing"
    imports = re.findall(r"^(?:from|import) ([\w.]+)", source, re.MULTILINE)
    assert all(re.fullmatch(rf"{known}|numpy|\._error", own) for own in imports)
