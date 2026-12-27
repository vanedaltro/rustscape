"""Opens the model editor in browsers and uses it as a visitor does.

Needs `cargo xtask site editor` and Playwright with the browsers:
python editor/check/page.py [FOLDER [BROWSER ...]], where FOLDER gets pictures
and BROWSER is chromium, webgpu (Chromium with it), firefox or webkit. With
SITE=target/site it uses the editor of the whole site.
"""

import functools
import http.server
import json
import math
import os
import sys
import tempfile
import threading
import time
from pathlib import Path

from playwright.sync_api import sync_playwright

SITE = Path(__file__).resolve().parents[2] / os.environ.get("SITE", "target/editor-site")
SIZE = {"width": 1440, "height": 900}
# Where things are in a window of this size.
NEW, RUN, STOP, STOP_AFTER, THEME = (127, 22), (191, 22), (256, 22), (410, 22), (1416, 22)
SMALLER, REMOVE, UNDO = (1137, 63), (1106, 63), (974, 63)
TEXT, EMPTY, WIRE = (300, 300), (740, 440), (990, 326)
COMPONENT, FIRST_COMPONENT = (680, 63), (760, 170)
CURVES, MESSAGES, FIRST_VARIABLE, FIRST_MESSAGE = (28, 600), (90, 600), (17, 629), (300, 645)
DIAGRAM = {"x": 645, "y": 85, "width": 550, "height": 440}
REPLACEMENT, REPLACE_ALL = (100, 90), (325, 90)
# In the menu for line 25, when that is the last one that can be seen.
SECOND_PROPOSAL = (460, 563)
# The first letter of the text, and the size of letters.
LETTERS, WIDE, HIGH = (36, 64), 7.8, 20

# Notes which graphics are used and what the page and its workers say to each other.
SPY = """
globalThis.seen = {graphics: [], said: [], heard: [], short: {}};
const own = HTMLCanvasElement.prototype.getContext;
HTMLCanvasElement.prototype.getContext = function (kind, ...more) {
  const found = own.call(this, kind, ...more);
  if (this.isConnected && found) seen.graphics.push(kind);
  return found;
};
globalThis.Worker = class extends Worker {
  constructor(...all) {
    super(...all);
    this.addEventListener('message', ({ data }) => {
      if (data.values?.length < 10000) seen.short[data.index] = Array.from(data.values);
      seen.heard.push({ ...data, values: data.values && [data.values.length, data.values.at(-1)] });
    });
  }
  postMessage(data, ...more) { seen.said.push(data); super.postMessage(data, ...more); }
};
"""
# It oscillates and has no end within the patience of a visitor. The keyboard
# writes it, so it also goes through closing brackets and quotes of the editor.
ENDLESS = """component endless
variables
x = {value = 1, priority = priority.high};
y = {value = 0, priority = priority.high};
end
equations
der(x) == {1e4, '1/s'}*y;
der(y) == -{1e4, '1/s'}*x;
end
end"""
NOTHING = """
HTMLCanvasElement.prototype.getContext = () => null;
Object.defineProperty(navigator, 'gpu', { value: undefined });
"""


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


def serve():
    handler = functools.partial(Quiet, directory=str(SITE))
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return f"http://127.0.0.1:{server.server_port}/"


def launch(playwright, name):
    if name == "webgpu":
        return playwright.chromium.launch(channel="chromium", args=["--enable-unsafe-webgpu", "--use-angle=metal"])
    return getattr(playwright, name).launch()


class Visit:
    def __init__(self, browser, address, folder, name):
        self.page = browser.new_context(viewport=SIZE).new_page()
        self.address, self.folder, self.name = address, folder, name
        self.taking = False
        self.requests, self.trouble, self.warnings = [], [], []
        self.page.context.on("request", lambda own: self.requests.append(own.url))
        self.page.on("pageerror", lambda own: self.trouble.append(f"error: {own}"))
        self.page.on("console", self.hear)

    def hear(self, own):
        """Errors count. Warnings of the graphics are only shown, each once."""
        if self.taking and own.text.startswith("Refused to apply a stylesheet"):
            return
        if own.type == "error":
            self.trouble.append(f"console: {own.text}")
        elif own.type == "warning" and own.text not in self.warnings:
            self.warnings.append(own.text)

    def until(self, wanted, arg=None, seconds=60):
        """Waits. The function of Playwright for this is code from a text, which the page forbids."""
        end = time.perf_counter() + seconds
        while not self.page.evaluate(wanted, arg):
            assert time.perf_counter() < end, f"this did not happen: {wanted}"
            self.page.wait_for_timeout(5)

    def picture(self, name):
        self.page.wait_for_timeout(350)
        return self.shot(path=self.folder / f"{self.name}-{name}.png")

    def shot(self, **more):
        """Playwright adds a style for a picture in WebKit, which the page forbids. That is no fault of the page."""
        self.taking = True
        picture = self.page.screenshot(caret="initial", **more)
        self.page.wait_for_timeout(20)
        self.taking = False
        return picture

    def last(self, kind):
        """The last message of the worker of this kind, and how many there were."""
        found = self.page.evaluate("(kind) => seen.heard.filter((own) => own.kind === kind)", kind)
        return (found[-1] if found else None), len(found)

    def run(self, kind, act=None, seconds=60):
        """Runs the model, and waits for a message of this kind."""
        count = self.last(kind)[1]
        self.page.mouse.click(*RUN)
        if act:
            act()
        self.until("([kind, count]) => seen.heard.filter((own) => own.kind === kind).length > count", [kind, count], seconds)
        return self.last(kind)[0]

    def settle(self):
        """Waits until every question about the text has its answer.

        One question is on its way at a time, and one about the library only if there is no other. So nothing waits
        when everything is answered, or when the library was asked about after the pause of typing.
        """
        self.page.wait_for_timeout(450)
        self.until("""(before) => {
          const done = new Set(seen.heard.filter((own) => own.kind === 'answer').map((own) => own.id));
          const open = seen.said.map((own, at) => [own, at]).filter(([own]) => own.do === 'ask' && !done.has(own.id));
          return open.every(([own, at]) => at >= before && own.request.includes('"catalogue"'));
        }""", self.page.evaluate("seen.said.length"), 120)

    def answers(self, about):
        """All questions of a kind with their answers, in the order of the answers."""
        # First what was heard, since each answer has its question.
        heard = self.page.evaluate("seen.heard.filter((own) => own.kind === 'answer')")
        said = self.page.evaluate("seen.said.filter((own) => own.do === 'ask')")
        questions = {own["id"]: json.loads(own["request"]) for own in said}
        both = [(questions[own["id"]], json.loads(own["text"])) for own in heard]
        return [own for own in both if own[0]["do"] == about]

    def text(self):
        """The text of the editor, as the last check of it had it."""
        self.settle()
        return self.answers("messages")[-1][0]["text"]

    def reads(self, right, seconds=20):
        """Waits for a text that is right: a busy computer draws, and so asks, late."""
        end = time.perf_counter() + seconds
        while not right(text := self.text()):
            assert time.perf_counter() < end, f"the text is another one:\n{text}"
        return text

    def line(self, number, wanted):
        """Waits until a line of the text has these words."""
        self.reads(lambda own: own.splitlines()[number - 1].strip() == wanted)

    def place(self, line, column):
        return LETTERS[0] + (column - 1) * WIDE, LETTERS[1] + (line - 1) * HIGH

    def write_at(self, line, column, letters, text):
        """Replaces letters in the text with the keyboard. Lines and columns begin with 1."""
        keys = self.page.keyboard
        self.page.mouse.click(*TEXT)
        keys.press("ControlOrMeta+Home" if sys.platform != "darwin" else "Meta+ArrowUp")
        self.page.wait_for_timeout(50)
        # The library stays at the right if the first line was not seen before.
        keys.press("Home")
        self.page.wait_for_timeout(50)
        for _ in range(line - 1):
            keys.press("ArrowDown")
        for _ in range(column - 1):
            keys.press("ArrowRight")
        for _ in range(letters):
            keys.press("Shift+ArrowRight")
        keys.type(text)


class Palette:
    """The list of parts, whose lines follow from what the engine says about the library."""

    TOP, HIGH, MIDDLE = 82, 34, 540
    # The last line that can be seen as a whole.
    BOTTOM = 560

    def __init__(self, visit):
        self.visit, self.open = visit, None
        self.parts, total, end = {}, None, time.perf_counter() + 120
        while len(self.parts) != total:
            assert time.perf_counter() < end, f"{len(self.parts)} of {total} parts are loaded"
            visit.page.wait_for_timeout(300)
            for _, answer in visit.answers("catalogue"):
                total = answer["total"]
                self.parts |= {own["name"]: own for own in answer["components"]}
        # The list shows the last ones.
        visit.page.wait_for_timeout(300)

    @staticmethod
    def folders(area):
        first, _, rest = area.removeprefix("foundation.").partition(".")
        return first, rest

    def rows(self):
        """The name of a folder or a component in each line, or nothing."""
        for library in (True, False):
            own = [one for one in self.parts.values() if one["name"].startswith("foundation.") == library]
            yield None
            for first in sorted({self.folders(one["area"])[0] for one in own}):
                yield first
                if first != self.open:
                    continue
                inside = [one for one in own if self.folders(one["area"])[0] == first]
                for rest in sorted({self.folders(one["area"])[1] for one in inside}):
                    if rest:
                        yield None
                    these = [one for one in inside if self.folders(one["area"])[1] == rest]
                    yield from (one["name"] for one in sorted(these, key=lambda one: one["title"]))

    def find(self, name):
        """Brings a line to where it can be seen, with the wheel, and says where that is."""
        mouse = self.visit.page.mouse
        middle = self.HIGH * (list(self.rows()).index(name) + 0.5)
        mouse.move(self.MIDDLE, 300)
        mouse.wheel(0, -100_000)
        self.visit.page.wait_for_timeout(60)
        down = max(0, middle + self.TOP - 300)
        most = max(0, self.HIGH * len(list(self.rows())) - (588 - self.TOP))
        mouse.wheel(0, min(down, most))
        self.visit.page.wait_for_timeout(100)
        return self.MIDDLE, self.TOP + middle - min(down, most)

    def part(self, name):
        first = self.folders(self.parts[name]["area"])[0]
        if self.open != first:
            if self.open:
                self.visit.page.mouse.click(*self.find(self.open))
            self.open = None
            self.visit.page.mouse.click(*self.find(first))
            self.open = first
        return self.find(name)


class Canvas:
    """The diagram of an empty model, made smaller once."""

    LEFT, TOP, WIDE, HIGH, ZOOM = 641, 82, 559, 506, 13 * 0.8

    def spot(self, x, y):
        """Where a place is that is given in steps of the diagram."""
        by = lambda own, whole: whole / 2 + (own * 13 + 40 - whole / 2) * 0.8
        return self.LEFT + by(x, self.WIDE), self.TOP + by(y, self.HIGH)

    def cell(self, column, row, x=0, y=0):
        """The middle of a cell, or a place beside it."""
        return self.spot(4 + 16 * column + x, 2 + 10 * row + y)


def enter(visit):
    """Opens the page and waits for the whole library."""
    visit.page.add_init_script(SPY)
    visit.page.goto(visit.address + "editor/")
    visit.page.wait_for_selector("#cover", state="hidden", timeout=60_000)
    begin = time.perf_counter()
    palette = Palette(visit)
    print(f"  {len(palette.parts)} parts {time.perf_counter() - begin:.1f} s after the first picture")
    return palette


def drag(visit, start, end, name=None):
    """Moves something with the mouse, with a picture before it is let go."""
    mouse = visit.page.mouse
    mouse.move(*start)
    mouse.down()
    mouse.move((start[0] + end[0]) / 2, (start[1] + end[1]) / 2, steps=4)
    mouse.move(*end, steps=4)
    if name:
        visit.picture(name)
    mouse.up()
    visit.settle()


def build(visit):
    """A circuit from an empty model, with nothing but the mouse, and its curve."""
    page, mouse, canvas = visit.page, visit.page.mouse, Canvas()
    palette = enter(visit)
    mouse.click(*NEW)
    visit.settle()
    mouse.click(*SMALLER)
    electrical = "foundation.electrical."
    drag(visit, palette.part(electrical + "sources.dc_voltage"), canvas.cell(0, 1), "b1-from-palette")
    drag(visit, palette.part(electrical + "elements.resistor"), canvas.cell(1, 0))
    drag(visit, palette.part(electrical + "elements.inductor"), canvas.cell(2, 1))
    drag(visit, palette.part(electrical + "elements.reference"), canvas.cell(1, 2))
    sheet = lambda: visit.answers("change")[-1][1]["sheet"]

    def port(name, wanted, right=0, up=0):
        """A port that is alone at its side of a block that lies. Wires turn blocks that have no direction yet."""
        block = next(own for own in sheet()["blocks"] if own["name"] == name)
        side = next(own["side"] for own in block["ports"] if own["name"] == wanted)
        way = (-1 if side == "left" else 1) * (1 if block["cell"]["turn"] == 0 else -1)
        half = 2 if name == "reference" else 4
        return canvas.cell(block["cell"]["column"], block["cell"]["row"], way * half + right, -up)

    drag(visit, port("dc_voltage", "p"), port("resistor", "p"), "b2-to-port")
    drag(visit, port("resistor", "n"), port("inductor", "p"))
    drag(visit, port("inductor", "n"), port("dc_voltage", "n"))
    # To the piece of the wire that goes up beside the source.
    drag(visit, port("reference", "V"), port("dc_voltage", "n", 2, 1.6), "b3-to-wire")
    circuit = visit.text()
    wires = [len(own["ends"]) for own in sheet()["wires"]]
    assert sorted(wires) == [2, 2, 3], (circuit, wires)
    assert visit.answers("messages")[-1][1]["messages"] == [], circuit
    visit.picture("b4-circuit")

    # The current follows from 1 V at 1 Ohm and 1 mH, the defaults of the library.
    results = visit.run("results")
    names = [own["name"] for own in results["columns"]]
    number = names.index("inductor.i")
    page.wait_for_timeout(300)
    mouse.click(FIRST_VARIABLE[0], FIRST_VARIABLE[1] + 26 * number)
    # The first column is the time.
    visit.until("(number) => seen.short[number]", number + 1)
    times, current = page.evaluate("(number) => [seen.short[0], seen.short[number]]", number + 1)
    assert len(times) == len(current) > 50 and times[-1] == 0.5, (len(times), times[-1])
    wrong = max(abs(i - (1 - math.exp(-1000 * t))) for t, i in zip(times, current))
    assert wrong < 1e-3, f"the current is another one, by {wrong} A"
    print(f"  the circuit built with the mouse is right to {wrong:.1e} A in {len(times)} rows")
    visit.picture("b5-curve")

    # What cannot be is said where it was tried.
    drag(visit, palette.part("foundation.mechanical.rotational.inertia"), canvas.cell(0, 0))
    before = visit.text()
    drag(visit, canvas.cell(0, 0, 4), port("resistor", "p"))
    refused = visit.answers("change")[-1][1]
    assert not refused["ok"] and "rotational" in refused["messages"][0]["text"], refused
    assert visit.text() == before
    visit.picture("b7-refused")
    mouse.click(*THEME)
    visit.picture("b8-refused-dark")

    # Pieces with keys: selecting, turning, copying, and a new name.
    keys = page.keyboard
    mouse.click(*canvas.cell(1, 0))
    keys.press("r")
    visit.reads(lambda own: "% at(1, 0, 90)" in own or "turn" in own)
    keys.press("F2")
    keys.type("load")
    keys.press("Enter")
    visit.reads(lambda own: "\n        load = foundation.electrical.elements.resistor;" in own)
    keys.press("ControlOrMeta+c")
    keys.press("ControlOrMeta+v")
    visit.reads(lambda own: own.count("foundation.electrical.elements.resistor;") == 2)
    visit.picture("b9-copied")
    text = visit.text()
    for _ in range(4):
        keys.press("ControlOrMeta+z")
        text = visit.reads(lambda own, before=text: own != before)
    assert text == circuit, text

    # A frame selects all. Everything goes with a button, and comes back with another one.
    drag(visit, canvas.spot(-2.5, -2.5), canvas.cell(2, 2, 5.5, 3), "b6-frame")
    mouse.click(*REMOVE)
    visit.reads("component model\nend\n".__eq__)
    mouse.click(*UNDO)
    visit.reads(circuit.__eq__)
    visit.picture("b10-again")

    # A run has the value whose field nobody has left yet.
    mouse.click(*canvas.cell(1, 0))
    page.wait_for_timeout(100)
    mouse.click(1270, 181)
    keys.type("2")
    visit.run("results")
    ran = page.evaluate("seen.said.filter((own) => own.do === 'run').at(-1).plan.text")
    assert "{2, 'Ohm'}" in ran, ran
    visit.picture("b11-value")


def fields(visit):
    """Two parts of each field, with a value in the panel for each."""
    page, mouse, keys, canvas = visit.page, visit.page.mouse, visit.page.keyboard, Canvas()
    palette = enter(visit)
    chosen = {}
    for name, own in sorted(palette.parts.items()):
        parameter = next(iter(own["parameters"]), None)
        try:
            value = float(parameter["value"]) if parameter else 0.0
        except ValueError:
            continue
        # The place of the first field follows from the lines above it.
        short = len(own["title"]) < 25 and parameter and len(parameter["text"]) < 30
        if short and value not in (0.0, math.inf) and not parameter["choices"]:
            field = palette.folders(own["area"])[0], name.startswith("foundation.")
            chosen.setdefault(field, []).append((name, parameter["name"], value))
    assert len(chosen) > 15, chosen.keys()
    count = 0
    # The last ones of a field are of other kinds than the first ones.
    parts = [one for field in chosen.values() for one in {field[0], field[-1]}]
    for number, (name, parameter, value) in enumerate(sorted(parts)):
        place = number % 6
        if place == 0:
            mouse.click(*NEW)
            visit.settle()
            mouse.click(*SMALLER)
        if place == 3 and number % 12 == 3:
            mouse.click(*THEME)
        # Only those of the first cells do not move when others get larger.
        drag(visit, palette.part(name), canvas.cell(place % 2, place // 2))
        text = visit.text()
        assert name in text, (name, text)
        # Up to 32 letters are in a line, and the name of the part goes first.
        block = visit.answers("change")[-1][1]["names"][0]
        lines = 1 if len(f"{block} = {name}") <= 32 else 1 + -(-len(name) // 32)
        mouse.click(1270, 181 + 18 * (lines - 3))
        new = f"{value * (2 if value.is_integer() else 1.01):.6g}"
        keys.type(new)
        keys.press("Enter")
        visit.settle()
        answer = visit.answers("change")[-1]
        assert answer[0]["action"].get("parameter") == parameter, (name, parameter, answer[0]["action"])
        assert answer[1]["ok"], (name, parameter, answer[1])
        assert new in visit.text(), (name, new)
        count += 1
        if place == 5 or number == len(parts) - 1:
            visit.picture(f"f{number // 6 + 1}-fields")
    print(f"  {count} parts of {len(chosen)} fields were placed and changed")


def help_with_text(visit, first):
    """Diagram, messages, proposals, documentation, and search while somebody writes."""
    page, keys = visit.page, visit.page.keyboard
    page.add_init_script(SPY)
    page.goto(visit.address + "editor/")
    page.wait_for_selector("#cover", state="hidden", timeout=60_000)
    begin = time.perf_counter()
    visit.reads(first.__eq__)
    print(f"  first answers {time.perf_counter() - begin:.2f} s after the first picture")
    before = visit.shot(clip=DIAGRAM)

    # A new part appears in the diagram.
    visit.write_at(22, 1, 0, "")
    keys.press("End")
    keys.press("Enter")
    keys.type("spare = resistor(R = R);", delay=20)
    good = visit.reads(lambda own: "\n        spare = resistor(R = R);\n    end\n" in own)
    sheet = visit.answers("sheet")[-1][1]["sheet"]
    assert [own["name"] for own in sheet["blocks"]][-1] == "spare", sheet
    visit.picture("t1-new-part")
    assert visit.shot(clip=DIAGRAM) != before, "the diagram has the new part"

    # Mistakes behind letters of two and four bytes. The list leads to their places.
    visit.write_at(8, 9, 0, "s = \"\u00fc\U0001f50b\"; t = nowhere; ")
    text = visit.reads(lambda own: "\n        s = \"\u00fc\U0001f50b\"; t = nowhere; supply" in own)
    found = visit.answers("messages")[-1][1]["messages"]
    start, end = next(own["span"] for own in found if "nowhere" in own["text"])
    assert text.encode()[start:end] == b"nowhere", found
    page.mouse.click(*MESSAGES)
    visit.picture("t2-mistakes")
    page.mouse.click(*FIRST_MESSAGE)
    page.wait_for_timeout(100)
    keys.type("Q")
    first_place = found[0]["span"][0]
    raw = text.encode()
    visit.reads(lambda own: own.encode() == raw[:first_place] + b"Q" + raw[first_place:])
    # Everything that was typed is undone, and the diagram is back.
    text = visit.text()
    while text != good:
        keys.press("ControlOrMeta+z")
        text = visit.reads(lambda own, before=text: own != before)

    # Proposals with the keyboard and with the mouse.
    visit.write_at(23, 1, 0, "")
    keys.press("End")
    keys.press("Enter")
    keys.type("other = foundation.electrical.elements.re", delay=20)
    visit.settle()
    visit.picture("t3-proposals")
    keys.press("ArrowDown")
    keys.press("Enter")
    # The library puts the word into the text a moment later.
    page.wait_for_timeout(100)
    keys.type(";")
    visit.line(24, "other = foundation.electrical.elements.resistor;")
    keys.press("Enter")
    keys.type("third = foundation.electrical.elements.re", delay=20)
    visit.settle()
    page.mouse.move(*SECOND_PROPOSAL)
    visit.picture("t4-mouse")
    page.mouse.click(*SECOND_PROPOSAL)
    page.wait_for_timeout(100)
    keys.type(";")
    visit.line(25, "third = foundation.electrical.elements.resistor;")

    visit.write_at(1, 1, 0, "")
    page.wait_for_timeout(100)
    page.mouse.move(*visit.place(16, len("        winding = resi")))
    visit.until("seen.said.some((own) => own.request?.includes('describe'))")
    visit.settle()
    about = visit.answers("describe")[-1][1]
    assert "esistor" in about["text"], about
    visit.picture("t5-documentation")
    page.mouse.move(*EMPTY)

    # Search and replace.
    page.mouse.click(*TEXT)
    keys.press("Meta+Shift+f" if sys.platform == "darwin" else "Control+h")
    page.wait_for_timeout(200)
    keys.type("winding")
    page.mouse.click(*REPLACEMENT)
    keys.type("wire")
    visit.picture("t6-search")
    before = visit.text()
    page.mouse.click(*REPLACE_ALL)
    visit.reads(before.replace("winding", "wire").__eq__)
    keys.press("Escape")
    page.wait_for_timeout(100)

    # The diagram of a component that the model uses.
    before = visit.shot(clip=DIAGRAM)
    page.mouse.click(*COMPONENT)
    visit.picture("t7-components")
    page.mouse.click(*FIRST_COMPONENT)
    visit.until("seen.said.some((own) => own.request?.includes('\"component\"'))")
    visit.settle()
    asked, sheet = visit.answers("sheet")[-1]
    assert sheet["sheet"]["name"] == asked["component"], (asked["component"], sheet)
    visit.picture("t8-component")
    assert visit.shot(clip=DIAGRAM) != before, "the diagram is another one"


def check(visit, first):
    page = visit.page
    page.add_init_script(SPY)
    begin = time.perf_counter()
    page.goto(visit.address + "editor/")
    page.wait_for_selector("#cover", state="hidden", timeout=60_000)
    print(f"  drawn after {time.perf_counter() - begin:.2f} s, with {page.evaluate('seen.graphics')}")
    visit.picture("1-start")
    lines = first.splitlines()
    line = next(number for number, own in enumerate(lines, 1) if "supply = {12" in own)
    column = lines[line - 1].index("12") + 1

    begin = time.perf_counter()
    results = visit.run("results")
    print(f"  first run after {time.perf_counter() - begin:.2f} s: {results['rows']} rows")
    slow = visit.last("results")[0]["columns"]
    visit.picture("2-run")

    visit.write_at(line, column, 2, "24")
    results = visit.run("results")
    text = page.evaluate("seen.said.filter((own) => own.do === 'run').at(-1).plan.text")
    assert text == first.replace("{12,", "{24,"), text
    speed = lambda own: next(one["last"] for one in own if one["name"] == "rotor.w")
    assert abs(speed(results["columns"]) / speed(slow) - 2) < 1e-3, "twice the voltage gives twice the speed"
    visit.picture("3-text")

    page.mouse.click(*EMPTY)
    visit.picture("6-nothing")
    before = visit.shot(clip=DIAGRAM)
    page.mouse.click(*WIRE)
    page.mouse.move(*EMPTY)
    visit.picture("6-wire")
    after = visit.shot(clip=DIAGRAM)
    assert after != before, "the wire is selected"
    page.keyboard.down("Control")
    page.mouse.wheel(0, 240)
    page.keyboard.up("Control")
    visit.picture("7-zoomed")
    before = visit.shot(clip=DIAGRAM)
    assert before != after, "the diagram is smaller"

    page.mouse.click(*THEME)
    visit.picture("8-other-colours")
    assert visit.shot(clip=DIAGRAM) != before, "the colours are others"
    page.mouse.move(700, 760)
    visit.picture("9-moment")
    visit.write_at(line, column, 2, "24 +")
    failed = visit.run("failed")
    assert failed["messages"][0]["places"][0]["line"] == line, failed
    visit.picture("10-mistake")
    # The engine has the last results no longer, so it cannot be asked for more.
    asked = "seen.said.filter((own) => own.do === 'column').length"
    before = page.evaluate(asked)
    page.mouse.click(*CURVES)
    page.wait_for_timeout(200)
    page.mouse.click(*FIRST_VARIABLE)
    visit.picture("10-old-curves")
    assert page.evaluate(asked) == before, "a variable was asked for that is not there"

    page.mouse.click(*TEXT)
    page.keyboard.press("ControlOrMeta+a")
    page.keyboard.type(ENDLESS)
    page.mouse.dblclick(*STOP_AFTER)
    page.keyboard.press("ControlOrMeta+a")
    page.keyboard.type("1e7 s")
    progress = "seen.heard.at(-1).kind === 'progress'"


    def meanwhile():
        # The text has its help while the model runs.
        visit.until(progress)
        page.mouse.click(*TEXT)
        keys = page.keyboard
        keys.press("ControlOrMeta+Home" if sys.platform != "darwin" else "Meta+ArrowUp")
        keys.type("% now\n")
        visit.reads(lambda own: own.startswith("% now\ncomponent"))
        visit.until(progress)
        visit.picture("11-long")
        page.mouse.click(*STOP)

    results = visit.run("results", meanwhile)
    text = page.evaluate("seen.said.filter((own) => own.do === 'run').at(-1).plan.text")
    assert text.split() == ENDLESS.split(), text
    assert results["why"] == "asked", results["why"]
    visit.picture("12-stopped")

    begin = time.perf_counter()
    results = visit.run("results", seconds=300)
    print(f"  the memory was used up after {time.perf_counter() - begin:.0f} s, with {results['rows']} rows")
    assert results["why"] == "memory", results["why"]
    visit.picture("12-memory")
    page.mouse.dblclick(*STOP_AFTER)
    page.keyboard.press("ControlOrMeta+a")
    page.keyboard.type("1 ms")
    results = visit.run("results")
    assert results["why"] is None, "a run after a large one has its memory again"

    page.set_viewport_size({"width": 1000, "height": 640})
    visit.picture("13-small")


def without_graphics(visit):
    page = visit.page
    page.add_init_script(NOTHING)
    page.goto(visit.address + "editor/")
    visit.until("document.querySelector('#title').textContent.includes('cannot run')")
    assert not any(own.endswith(".wasm") for own in visit.requests), "nothing large is loaded"
    visit.picture("none")
    page.click("text=page with the text editor")
    page.wait_for_url("**/run/")


def with_failures(visit):
    """The page says why there is no editor. Its own errors are expected here."""
    page = visit.page
    trap = "export default async () => { throw new WebAssembly.RuntimeError('unreachable'); }"
    page.route("**/editor.js", lambda route: route.fulfill(body=trap, content_type="text/javascript"))
    page.goto(visit.address + "editor/")
    visit.until("document.querySelector('#title').textContent === 'The editor has ended'")
    page.unroute("**/editor.js")
    page.route("**/editor_bg.wasm", lambda route: route.fulfill(status=404))
    page.click("#again")
    visit.until("document.querySelector('#title').textContent === 'The editor did not load'")
    page.unroute("**/editor_bg.wasm")
    page.click("#again")
    page.wait_for_selector("#cover", state="hidden", timeout=60_000)
    lost = "Boolean(document.querySelector('canvas').getContext('webgl2')?.getExtension('WEBGL_lose_context')?.loseContext() ?? document.querySelector('canvas').getContext('webgl2'))"
    if page.evaluate(lost):
        page.wait_for_selector("#cover", timeout=5000)
        visit.picture("lost")
    visit.trouble.clear()


def main():
    folder = Path(sys.argv[1] if len(sys.argv) > 1 else tempfile.mkdtemp())
    folder.mkdir(parents=True, exist_ok=True)
    first = (Path(__file__).resolve().parents[2] / "docs/examples/motor.scape").read_text()
    address, wrong = serve(), 0
    with sync_playwright() as playwright:
        for name in sys.argv[2:] or ["chromium", "webgpu", "firefox", "webkit"]:
            browser = launch(playwright, name)
            print(f"{name} {browser.version}")
            for work in (build, fields, lambda own: help_with_text(own, first), lambda own: check(own, first), without_graphics, with_failures):
                visit = Visit(browser, address, folder, name)
                try:
                    work(visit)
                except Exception as problem:  # noqa: BLE001 - the other browsers are checked too
                    visit.picture("failed")
                    print(f"  FAILED: {type(problem).__name__}: {problem}")
                    wrong += 1
                foreign = [own for own in visit.requests if not own.startswith((address, "data:", "blob:"))]
                for own in (*visit.trouble, *(f"request: {own}" for own in foreign)):
                    print(f"  {own}")
                    wrong += 1
                for own in visit.warnings:
                    print(f"  warning: {own.splitlines()[0]}")
                visit.page.context.close()
            browser.close()
    print(json.dumps({"pictures": str(folder), "wrong": wrong}))
    return min(wrong, 1)


if __name__ == "__main__":
    sys.exit(main())
