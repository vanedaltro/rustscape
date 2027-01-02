"""Opens the model editor in browsers and uses it as a visitor does.

Needs `cargo xtask site editor` and Playwright with the browsers:
python editor/check/page.py [FOLDER [BROWSER ...]], where FOLDER gets pictures
and BROWSER is chromium, webgpu (Chromium with it), firefox or webkit. With
SITE=target/site it uses the editor of the whole site, and with
RUSTSCAPE_COMMAND=target/release/rustscape it compares a search, fits, radio
circuits and explanations with that program.
CHECKS="motion water" does only the checks with these names.
"""

import base64
import functools
import http.server
import io
import json
import math
import os
import random
import struct
import subprocess
import sys
import tempfile
import threading
import time
import zipfile
from pathlib import Path

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[2]
SITE = ROOT / os.environ.get("SITE", "target/editor-site")
SIZE = {"width": 1440, "height": 900}
# Where things are in a window of this size.
FILE, EXAMPLES, RUN, STOP, STOP_AFTER, THEME = (132, 22), (228, 22), (316, 22), (382, 22), (565, 22), (1416, 22)
# In the menus.
NEW, OPEN, SAVE, LINK, EARLIER = (122, 53), (138, 79), (147, 105), (184, 131), (184, 188)
# The buttons of the question about a model with changes.
KEEP, LEAVE = (822, 203), (895, 203)
SMALLER, REMOVE, UNDO = (1137, 63), (1106, 63), (974, 63)
TEXT, EMPTY, WIRE = (300, 300), (740, 440), (990, 326)
COMPONENT, FIRST_COMPONENT = (680, 63), (760, 170)
CURVES, MESSAGES, FIRST_VARIABLE, FIRST_MESSAGE = (28, 600), (90, 600), (17, 660), (300, 645)
SETTINGS, ENERGY, MOTION, CSV = (759, 22), (152, 600), (205, 600), (1410, 602)
# Speeds in the menu, and the first input of a run that goes on. The line with inputs moves what is below it.
PAUSE, SPEED, FULL, QUARTER, INPUT, LINE = (431, 22), (664, 22), (664, 53), (664, 157), (160, 62), 36
# In the line of settings.
FIXED_STEP = (890, 59)
# The part "winding" of the first model with its first fault, and its beginning.
WINDING, FIRST_FAULT, BEGINS = (920, 135), (1218, 313), (1364, 376)
# The motor of the drive that loses a phase. That fault is this far down the panel.
DRIVE, LOST_PHASE, FAR = (1044, 335), (1218, 470), 700
# The curves, the stage, and the buttons to play and to hide the water.
CURVE, STAGE, PLAY = (700, 780), {"x": 10, "y": 620, "width": 700, "height": 240}, (22, 885)
SEA = (538, 885)
LIST = {"x": 425, "y": 90, "width": 215, "height": 490}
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
# Takes the graphics away, as a browser can do, and says whether that is possible.
LOSE = "Boolean(document.querySelector('canvas').getContext('webgl2')?.getExtension('WEBGL_lose_context')?.loseContext() ?? document.querySelector('canvas').getContext('webgl2'))"
NOTHING = """
HTMLCanvasElement.prototype.getContext = () => null;
Object.defineProperty(navigator, 'gpu', { value: undefined });
"""


# A model with a part in a file of its own, and a composite part of a package.
ROOM = """component room
    components
        supply = foundation.electrical.sources.dc_voltage(v0 = {10, 'V'}); % at(0, 0)
        inside = chamber; % at(1, 0)
        ground = foundation.electrical.elements.reference; % at(1, 1)
        pack = battery.packs.module(series = 2, parallel = 1); % at(0, 1)
    end
    connections
        connect(supply.p, inside.p);
        connect(supply.n, inside.n, ground.V, pack.n);
    end
end
"""
CHAMBER = """component chamber
    nodes
        p = foundation.electrical.electrical; % p:left
        n = foundation.electrical.electrical; % n:right
    end
    components
        lamp = foundation.electrical.elements.resistor(R = {5, 'Ohm'}); % at(0, 0)
    end
    connections
        connect(p, lamp.p);
        connect(lamp.n, n);
    end
end
"""
# Where its parts are, and the way back above the diagram of a part.
LAMP, FIRST_VALUE = (727, 296), (1270, 181)
INSIDE, PACK, BACK, COPY = (1023, 231), (816, 387), (680, 101), (1130, 101)


# A mechanism with an input, in two files.
DRIVEN = """component driven
  inputs
    torque = {0, 'N*m'};
  end
  components
    robot = arm;
    source = foundation.mechanical.sources.torque;
    frame = foundation.mechanical.rotational.reference;
  end
  connections
    connect(torque, source.S);
    connect(source.R, robot.motor);
    connect(source.C, frame.W);
  end
end
"""
SWING = """mechanism arm
  nodes
    motor = foundation.mechanical.rotational.rotational;
  end
  bodies
    rod = block({1, 'kg'}, {[0.5 0.05 0.05], 'm'}, at = {[0.25 0 0], 'm'});
  end
  joints
    hinge = revolute(ground, rod, [0 -1 0], damping = {0.1, 'N*m*s/rad'});
  end
  ports
    motor = joint(hinge);
  end
end
"""


def example(path):
    """Where an example is in its menu: rows of 23 pixels, and 8 more between two fields."""
    y = 28 - 8
    for line in (ROOT / "site/run/examples.txt").read_text().splitlines():
        if line.startswith("#") or not line.strip():
            continue
        y += 23 if ".scape" in line else 31
        if line.split("|")[0].strip() == path:
            assert y < 540, f"{path} is below the part of the menu that can be seen"
            return 271, y
    raise AssertionError(f"{path} is no example")


class Quiet(http.server.SimpleHTTPRequestHandler):
    # What browsers really ask for, which is more than what they say about it.
    asked = []

    def log_message(self, *_):
        pass

    def parse_request(self):
        good = super().parse_request()
        self.asked.append((self.command, self.path, self.headers.get("Content-Length"), self.headers.get("Referer")))
        return good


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
        # Playwright begins to catch choosers of files with the first listener, and does not wait for it.
        # On a busy computer the click would come first, and the chooser would be lost.
        self.page.on("filechooser", lambda own: None)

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
          const open = seen.said.map((own, at) => [own, at]).filter(([own]) => own.do === 'ask' && !done.has(own.id)
            // One about a radio circuit or a run says nothing about the text, and has no answer if somebody gave up.
            && !['radio', 'why', 'fit', 'tests'].includes(JSON.parse(own.request).do));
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
        # A page that has just begun may not have asked anything yet.
        end = time.perf_counter() + 60
        while not (all_ := self.answers("messages")):
            assert time.perf_counter() < end, "nothing was asked about the text"
            self.settle()
        return all_[-1][0]["text"]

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


    def pull(self, menu):
        """Opens a menu and waits until it is there, which takes longer on a busy computer."""
        below = {"x": menu[0] - 20, "y": 46, "width": 60, "height": 30}
        # A page that has just begun still colours its text there, which is no menu.
        before, end = self.shot(clip=below), time.perf_counter() + 20
        while True:
            self.page.wait_for_timeout(150)
            now = self.shot(clip=below)
            if now == before:
                break
            assert time.perf_counter() < end, f"what is below the menu at {menu} does not come to rest"
            before = now
        self.page.mouse.click(*menu)
        end = time.perf_counter() + 10
        while self.shot(clip=below) == before:
            assert time.perf_counter() < end, f"the menu at {menu} does not open"
        self.page.wait_for_timeout(200)

    def menu(self, menu, entry):
        """Chooses an entry of a menu."""
        self.pull(menu)
        self.page.mouse.click(*entry)
        self.page.wait_for_timeout(300)

    def new(self):
        """Begins an empty model, although the present one has changes or not."""
        changed = self.text() != (ROOT / "docs/examples/motor.scape").read_text()
        self.menu(FILE, NEW)
        if changed:
            self.leave()
        self.reads("component model\nend\n".__eq__)

    def give(self, files):
        """Opens files as somebody does who chooses them."""
        self.pull(FILE)
        with self.page.expect_file_chooser() as wait:
            self.page.mouse.click(*OPEN)
        kind = "application/octet-stream"
        wait.value.set_files([{"name": name, "mimeType": kind, "buffer": own} for name, own in files.items()])
        self.page.wait_for_timeout(400)

    def lose(self):
        """Takes the graphics away, if that is possible."""
        if self.name == "webgpu":
            self.page.context.browser.new_browser_cdp_session().send("Browser.crashGpuProcess")
            return True
        return self.page.evaluate(LOSE)

    def leave(self):
        """Lets go of a model with changes. The question glides into its place, where a click before that misses it."""
        self.shot()
        self.page.wait_for_timeout(1200)
        self.page.mouse.click(*LEAVE)

    def saved(self):
        """The file that the editor saves: its name and contents."""
        self.page.mouse.click(*FILE)
        self.page.wait_for_timeout(300)
        with self.page.expect_download() as wait:
            self.page.mouse.click(*SAVE)
        self.page.wait_for_timeout(300)
        return wait.value.suggested_filename, Path(wait.value.path()).read_bytes()

    def drawn(self):
        """Waits until the program is there."""
        self.page.wait_for_selector("#cover", state="hidden", timeout=60_000)
        self.settle()


class Palette:
    """The list of parts, whose lines follow from what the engine says about the library."""

    TOP, HIGH, MIDDLE = 82, 34, 540
    # The last line that can be seen as a whole.
    BOTTOM = 560

    def __init__(self, visit):
        self.visit, self.open = visit, None
        file = json.loads((SITE / "editor/catalogue.json").read_text())
        self.parts = {own["name"]: own for own in file["components"]}
        assert len(self.parts) == file["total"] > 300
        visit.until("performance.getEntriesByType('resource').some((own) => own.name.endsWith('catalogue.json') && own.responseEnd)")
        # The list shows them.
        visit.page.wait_for_timeout(300)
        assert not visit.answers("catalogue"), "the engine is asked although the file is there"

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
    palette = Palette(visit)
    return palette


def loading(visit):
    """How long a visitor waits for the list of parts, and whether that is what the engine says."""
    page = visit.page
    page.add_init_script(SPY)
    begin = time.perf_counter()
    page.goto(visit.address + "editor/")
    page.wait_for_selector("#cover", state="hidden", timeout=60_000)
    drawn = time.perf_counter()
    seen = []
    while time.perf_counter() < drawn + 6:
        picture = visit.shot(clip=LIST)
        seen.append((time.perf_counter(), picture))
    # The first of the pictures that are as the last one.
    ready = next(at for number, (at, _) in enumerate(seen) if all(own == seen[-1][1] for _, own in seen[number:]))
    assert len(set(seen[-1][1])) > 50, "the list is empty"
    print(f"  drawn after {drawn - begin:.2f} s, and the parts at most {ready - drawn:.2f} s later")
    visit.picture("l1-parts")
    palette = Palette(visit)
    answer = page.evaluate("""() => new Promise((go) => {
      const worker = new Worker(new URL('../run/worker.js', location.href), { type: 'module' });
      worker.onmessage = ({ data }) => { worker.terminate(); go(data.text); };
      worker.postMessage({ do: 'ask', id: 1, request: '{"do":"catalogue"}', packages: true });
    })""")
    said = {own["name"]: own for own in json.loads(answer)["components"]}
    assert said == palette.parts, "the file has what this engine says"
    print(f"  the file with {len(said)} parts is what the engine says")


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
    visit.new()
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
    # With nothing selected, the list has all variables.
    mouse.click(*canvas.spot(-2, 20))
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
            visit.new()
            mouse.click(*SMALLER)
        if place == 3 and number % 12 == 3:
            mouse.click(*THEME)
        # Only those of the first cells do not move when others get larger.
        drag(visit, palette.part(name), canvas.cell(place % 2, place // 2))
        text = visit.reads(lambda own, name=name: name in own)
        # Up to 32 letters are in a line, and the name of the part goes first.
        block = visit.answers("change")[-1][1]["names"][0]
        lines = 1 if len(f"{block} = {name}") <= 32 else 1 + -(-len(name) // 32)
        mouse.click(1270, 181 + 18 * (lines - 3))
        new = f"{value * (2 if value.is_integer() else 1.01):.6g}"
        keys.type(new)
        keys.press("Enter")
        # The last change was the new part, until the page has passed on the value.
        end = time.perf_counter() + 30
        while visit.answers("change")[-1][0]["action"].get("parameter") != parameter and time.perf_counter() < end:
            page.wait_for_timeout(20)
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
    # The library puts the word into the text a moment later, and what is typed before that stands behind it.
    visit.line(24, "other = foundation.electrical.elements.resistor")
    keys.type(";")
    visit.line(24, "other = foundation.electrical.elements.resistor;")
    keys.press("Enter")
    keys.type("third = foundation.electrical.elements.re", delay=20)
    visit.settle()
    page.mouse.move(*SECOND_PROPOSAL)
    visit.picture("t4-mouse")
    page.mouse.click(*SECOND_PROPOSAL)
    visit.line(25, "third = foundation.electrical.elements.resistor")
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

    progress = "seen.heard.at(-1).kind === 'progress'"
    ended = "seen.heard.filter((own) => own.kind === 'results').length"

    def meanwhile():
        # The text has its help while the model runs.
        going = f"{progress} || {ended} > {before}"
        visit.until(going)
        page.mouse.click(*TEXT)
        keys = page.keyboard
        keys.press("ControlOrMeta+Home" if sys.platform != "darwin" else "Meta+ArrowUp")
        keys.type("% now\n")
        visit.reads(lambda own: own.startswith("% now\ncomponent"))
        visit.until(going)
        page.mouse.click(*STOP)

    # On a busy computer the memory can be used up before the click. That run says nothing about it, so another one does.
    for _ in range(5):
        page.mouse.click(*TEXT)
        page.keyboard.press("ControlOrMeta+a")
        page.keyboard.type(ENDLESS)
        page.mouse.dblclick(*STOP_AFTER)
        page.keyboard.press("ControlOrMeta+a")
        page.keyboard.type("1e7 s")
        before = page.evaluate(ended)
        results = visit.run("results", meanwhile)
        text = page.evaluate("seen.said.filter((own) => own.do === 'run').at(-1).plan.text")
        assert text.split() == ENDLESS.split(), text
        if results["why"] != "memory":
            break
        print("  the memory was used up before the click on Stop")
    assert results["why"] == "asked", results["why"]
    visit.picture("12-stopped")

    begin = time.perf_counter()
    results = visit.run("results", lambda: (visit.until(progress), visit.picture("11-long")), seconds=300)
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


def runs(visit):
    """Settings, a span of time, energy, a file, and a fault beside the healthy run."""
    page, mouse, keys = visit.page, visit.page.mouse, visit.page.keyboard
    page.add_init_script(SPY)
    page.goto(visit.address + "editor/")
    page.wait_for_selector("#cover", state="hidden", timeout=60_000)
    plans = lambda: page.evaluate("seen.said.filter((own) => own.do === 'run').map((own) => own.plan)")
    mouse.click(*SETTINGS)
    page.wait_for_timeout(200)
    mouse.click(*FIXED_STEP)
    keys.type("0.5 ms")
    assert visit.run("results")["rows"] == 1001, "the start and 1000 steps"
    visit.picture("r1-settings")
    keys.press("ControlOrMeta+a")
    keys.press("Backspace")
    mouse.click(*SETTINGS)
    visit.run("results")
    assert not plans()[-1].get("fixed_step"), plans()[-1]

    area = {"x": 340, "y": 640, "width": 1080, "height": 230}
    mouse.move(*CURVE)
    page.wait_for_timeout(300)
    whole = visit.shot(clip=area)
    mouse.wheel(0, -300)
    visit.picture("r2-zoomed")
    near = visit.shot(clip=area)
    assert near != whole, "a part of the time is shown"
    mouse.dblclick(*CURVE)
    page.wait_for_timeout(300)
    mouse.down()
    mouse.move(CURVE[0] + 300, CURVE[1], steps=5)
    visit.picture("r3-span")
    mouse.up()
    visit.picture("r4-span")
    mouse.dblclick(*CURVE)
    page.wait_for_timeout(300)
    assert visit.shot(clip=area) == whole, "all of the time is back"
    mouse.click(*ENERGY)
    visit.picture("r5-energy")
    with page.expect_download() as wait:
        mouse.click(*CSV)
    lines = Path(wait.value.path()).read_text().splitlines()
    rows = visit.last("results")[0]["rows"]
    assert wait.value.suggested_filename == "motor.csv", wait.value.suggested_filename
    assert lines[0].startswith("time [s],") and len(lines) == rows + 1, (lines[0], len(lines))
    mouse.click(*CURVES)

    text = visit.text()
    mouse.click(*WINDING)
    visit.until("seen.said.some((own) => own.request?.includes('\"faults\"'))")
    visit.settle()
    # The panel says more about the part when the library is here, which moves the faults.
    Palette(visit)
    visit.picture("r6-part")
    mouse.click(*FIRST_FAULT)
    page.wait_for_timeout(200)
    mouse.click(*BEGINS)
    keys.type("0.2 s")
    before = len(plans())
    visit.run("results")
    page.wait_for_timeout(500)
    faults = [own.get("faults") for own in plans()[before:]]
    assert faults == [["winding.open(from = 0.2 s)"]], ("only the faulty run is new", faults)
    changes = visit.last("results")[0]["changes"]
    assert [(own["fault"], own["began"]) for own in changes] == [("winding.open", True)], changes
    assert abs(changes[0]["time"] - 0.2) < 1e-9, changes
    assert visit.text() == text, "a fault does not change the text"
    mouse.move(1000, CURVE[1])
    visit.picture("r7-fault")
    mouse.click(*THEME)
    visit.picture("r8-fault-dark")
    mouse.click(*ENERGY)
    visit.picture("r9-energy-dark")


def model(visit, path):
    """Puts the text of a file into the editor."""
    text = (ROOT / path).read_text()
    visit.page.mouse.click(*TEXT)
    visit.page.keyboard.press("ControlOrMeta+a")
    visit.page.keyboard.insert_text(text)
    visit.reads(text.__eq__)


def stop_after(visit, time):
    visit.page.mouse.dblclick(*STOP_AFTER)
    visit.page.keyboard.press("ControlOrMeta+a")
    visit.page.keyboard.type(time)


def replaced(visit):
    """The whole text gives its place to another one that begins with the same word, and comes back."""
    page, keys = visit.page, visit.page.keyboard
    enter(visit)
    first = visit.text()
    if visit.name in ("chromium", "webgpu"):
        page.context.grant_permissions(["clipboard-read", "clipboard-write"])
    texts = [f"mechanism {name}\nend\n" for name in ("arm", "buoy", "arch", "mechanism")]
    page.mouse.click(*TEXT)

    def all_():
        keys.press("ControlOrMeta+a")
        # A browser writes text without keys into a field that knows the selection a moment later.
        page.wait_for_timeout(250)

    for text in texts * 2:
        # As dictation and the keyboards of telephones do it.
        all_()
        keys.insert_text(text)
        visit.reads(text.__eq__)
    for text in texts:
        all_()
        keys.type(text.rstrip())
        visit.reads(text.rstrip().__eq__)
        all_()
        keys.press("ControlOrMeta+c")
        keys.type("mechanism other")
        visit.reads("mechanism other".__eq__)
        all_()
        keys.press("ControlOrMeta+v")
        visit.reads(text.rstrip().__eq__)
    # At the beginning of the history, undo changes nothing any more.
    end = time.perf_counter() + 60
    while visit.text() != first:
        assert time.perf_counter() < end, f"undo does not lead back:\n{visit.text()}"
        for _ in range(5):
            keys.press("ControlOrMeta+z")
    for _ in range(5):
        keys.press("ControlOrMeta+z")
        page.wait_for_timeout(50)
    assert visit.text() == first, f"undo changed the first text:\n{visit.text()}"
    print("  a text takes the place of another one as a whole, and undo leads back")


def motion(visit):
    """An arm that moves, seen from several sides, and a drive that loses a phase."""
    page, mouse = visit.page, visit.page.mouse
    enter(visit)
    model(visit, "docs/examples/mechanisms/arm.scape")
    # Slow browsers must not come to the end while the bodies move.
    stop_after(visit, "20 s")
    visit.run("results")
    page.wait_for_timeout(300)
    mouse.click(*MOTION)
    visit.until("seen.heard.some((own) => own.kind === 'scene')")
    visit.picture("m1-arm")
    seen = [visit.shot(clip=STAGE)]

    def is_new(what):
        page.wait_for_timeout(300)
        seen.append(visit.shot(clip=STAGE))
        assert seen[-1] not in seen[:-1], what

    # A click on the curves shows the bodies at that time.
    mouse.click(1000, CURVE[1])
    is_new("the bodies are at another place")
    visit.picture("m2-later")
    drag(visit, (300, 700), (420, 730))
    is_new("the view is turned")
    mouse.move(360, 740)
    mouse.wheel(0, -300)
    is_new("the view is nearer")
    mouse.click(*THEME)
    is_new("the colours are others")
    visit.picture("m3-near-dark")
    mouse.click(*PLAY)
    is_new("the bodies move")
    is_new("the bodies move on")
    visit.picture("m4-moves")
    mouse.click(*PLAY)
    page.wait_for_timeout(200)
    rest = visit.shot(clip=STAGE)
    page.wait_for_timeout(400)
    assert visit.shot(clip=STAGE) == rest, "the bodies stand still"

    model(visit, "packs/electronics/examples/drive_loses_a_phase.scape")
    stop_after(visit, "2 s")
    mouse.click(*DRIVE)
    visit.until("seen.said.some((own) => own.request?.includes('\"faults\"'))")
    visit.settle()
    mouse.move(1320, 300)
    mouse.wheel(0, FAR)
    visit.picture("m5-drive")
    mouse.click(*LOST_PHASE)
    page.wait_for_timeout(200)
    mouse.click(LOST_PHASE[0] + 146, LOST_PHASE[1] + 81)
    page.keyboard.type("1 s")
    page.wait_for_timeout(100)
    count = visit.last("results")[1]
    mouse.click(*RUN)
    visit.until("(count) => seen.heard.filter((own) => own.kind === 'results').length === count + 2", count, 240)
    both = page.evaluate("seen.heard.filter((own) => own.kind === 'results').slice(-2)")
    speed = lambda own: next(one["last"] for one in own["columns"] if one["name"] == "speed")
    faulty, healthy = sorted(both, key=lambda own: not own["changes"])
    assert faulty["changes"][0]["fault"] == "motor.lost_phase" and not healthy["changes"], faulty["changes"]
    assert speed(faulty) < 0.8 * speed(healthy), (speed(faulty), speed(healthy))
    print(f"  the drive turns at {speed(healthy):.1f} rad/s, and at {speed(faulty):.1f} rad/s without a phase")
    mouse.click(*CURVES)
    visit.picture("m6-lost-phase")


def water(visit):
    """A buoy, for which each engine of the window gives its place to the larger one."""
    page = visit.page
    larger = lambda: any(own.endswith("/run/analyses.wasm") for own in visit.requests)
    enter(visit)
    visit.run("results")
    visit.settle()
    assert not larger(), "a model without water needs no larger engine"
    model(visit, "docs/examples/mechanisms/buoy.scape")
    stop_after(visit, "20 s")
    results = visit.run("results")
    assert not results["failed"] and results["moves"] and larger(), results["messages"]
    assert visit.last("larger")[0]["text"].startswith("Loading a larger engine")
    assert any(own["name"] == "wake.power" for own in results["columns"]), results["columns"]
    visit.settle()
    assert not visit.answers("messages")[-1][1]["messages"], "the text has no mistakes"
    visit.picture("w1-buoy")

    # The page keeps the model, and now the larger engine is not there.
    page.context.route("**/run/analyses.wasm", lambda route: route.fulfill(status=404))
    page.reload()
    page.wait_for_selector("#cover", state="hidden", timeout=60_000)
    broken = visit.run("broken")
    assert "need a larger engine" in broken["text"] and not broken["ended"], broken
    visit.picture("w2-not-loaded")
    dry_text = (ROOT / "docs/examples/mechanisms/arm.scape").read_text()
    replace = lambda text: (page.mouse.click(*TEXT), page.keyboard.press("ControlOrMeta+a"), page.keyboard.insert_text(text))
    # Both engines of the window still work for a model without water.
    replace(dry_text)
    visit.until("""(text) => {
      const asked = seen.said.filter((own) => own.do === 'ask' && JSON.parse(own.request).text === text);
      return asked.some(({ id }) => seen.heard.some((own) => own.kind === 'answer' && own.id === id));
    }""", dry_text)
    dry = visit.run("results")
    assert not dry["failed"] and any(own["name"] == "elbow.q" for own in dry["columns"]), dry
    # A browser says itself that the file is not there.
    visit.trouble[:] = [own for own in visit.trouble if "404" not in own]
    page.context.unroute("**/run/analyses.wasm")
    replace((ROOT / "docs/examples/mechanisms/buoy.scape").read_text())
    assert any(own["name"] == "wake.power" for own in visit.run("results")["columns"]), "the next run finds it"
    print(f"  the buoy ran in {results['took']:.2f} s, and again after a failure to load")


# A buoy at a chain in two waves, which is computed quickly.
FLOAT = """mechanism float
  bodies
    buoy = sphere({10, 't'}, {2, 'm'});
  end
  joints
    heave = prismatic(ground, buoy, [0 0 1], start = {0.3, 'm'});
  end
  contacts
    sea = waves(frequencies = {[0.8 1.3], 'rad/s'}, amplitudes = {[0.6 0.3], 'm'}, ...
      phases = {[1 2], 'rad'}, directions = {[0.5 -1], 'rad'}, depth = {30, 'm'}, ...
      soft_start = {2, 's'});
    water = pressure(buoy, {1025, 'kg/m^3'});
    line = mooring_line(ground, buoy, {75, 'm'}, {20, 'kg/m'}, {50, 'mm'}, {5e7, 'N'}, ...
      on_first = {[60 5 -30], 'm'}, on_second = {[1.5 0 -1], 'm'});
  end
end
"""


def numbers(text, kind):
    """Numbers from base 64: `d` with 64 bits, `f` with 32."""
    return [own for own, in struct.iter_unpack("<" + kind, base64.b64decode(text))]


def height(sea, time, x, y):
    """How high the water is, by the waves that the engine gave."""
    waves, soft = numbers(sea["waves"], "d"), sea["soft_start"]
    grown = 1 if time >= soft else (1 - math.cos(math.pi * time / soft)) / 2
    each = zip(*[iter(waves)] * 5)
    return grown * sum(a * math.cos(w * time - kx * x - ky * y + phase) for w, a, phase, kx, ky in each)


def sea(visit):
    """The surface of the water and a chain, during a run and after it."""
    page, mouse = visit.page, visit.page.mouse
    enter(visit)
    visit.give({"float.scape": FLOAT.encode()})
    visit.reads(FLOAT.__eq__)
    stop_after(visit, "4 s")
    results = visit.run("results", seconds=240)
    assert not results["failed"], results["messages"]
    page.wait_for_timeout(300)
    mouse.click(*MOTION)
    visit.until("seen.heard.some((own) => own.kind === 'scene')")
    scene = json.loads(visit.last("scene")[0]["motion"])
    surface = next(own["last"] for own in results["columns"] if own["name"] == "sea.surface")
    found = height(scene["sea"], numbers(scene["times"], "d")[-1], 0, 0)
    assert abs(found - surface) < 1e-9 and abs(surface) > 0.05, (found, surface)
    assert len(scene["strands"]) == 1 and numbers(scene["bends"], "f"), "the chain is there"

    def shot(name):
        visit.picture(name)
        return visit.shot(clip=STAGE)

    def bluer(picture):
        """How much of the lower half of the picture has the colour of water."""
        half = STAGE["height"] // 2
        dots = page.evaluate(*pixels(picture, {"x": 0, "y": half, "width": STAGE["width"], "height": half}))
        colours = {tuple(map(int, own.split(","))): count for own, count in dots.items()}
        return sum(count for own, count in colours.items() if own[2] > own[0] + 25) / sum(colours.values())

    # A click on the curves shows the water at that time.
    seen = []
    for k, at in enumerate((900, 1100, 1300)):
        mouse.click(at, CURVE[1])
        seen.append(shot(f"s{k + 1}-sea"))
    assert len(set(seen)) == 3 and all(bluer(own) > 0.8 for own in seen), [bluer(own) for own in seen]
    mouse.click(*SEA)
    # The pointer must not stay on the button, which looks different then.
    mouse.move(1000, 300)
    dry = shot("s4-off")
    assert bluer(dry) < 0.2, bluer(dry)
    mouse.click(*SEA)
    mouse.move(1000, 300)
    assert shot("s5-on") == seen[-1], "the same water comes back"
    mouse.click(*THEME)
    dark = shot("s6-dark")
    assert bluer(dark) > 0.8, bluer(dark)
    drag(visit, (300, 800), (380, 700))
    below = shot("s7-below-dark")
    assert below != dark

    # The water goes with a run that is slow enough to be seen.
    visit.menu(SPEED, QUARTER)
    count = visit.last("begun")[1]
    mouse.click(*RUN)
    visit.until("(count) => seen.heard.filter((own) => own.kind === 'begun').length > count", count, 120)
    pictures = "seen.heard.slice(seen.heard.findLastIndex((own) => own.kind === 'begun')).filter((own) => own.kind === 'picture' && own.picture).map((own) => JSON.parse(own.picture))"
    visit.until(f"{pictures}.at(-1)?.time > 0.5", seconds=120)
    first = shot("s8-goes-on")
    visit.until(f"{pictures}.at(-1).time > 1", seconds=120)
    # Seen from below, the lower half of the picture is mostly under the surface.
    assert shot("s9-goes-on") != first and bluer(first) > 0.2, bluer(first)
    assert numbers(page.evaluate(f"{pictures}.at(-1).bends"), "f"), "the chain goes with the run"
    visit.menu(SPEED, FULL)
    visit.until("(count) => seen.heard.filter((own) => own.kind === 'results').length > count", 1, 240)
    print(f"  the water is {surface:.3f} m high at the origin at the end, as the run says")


# The corners of the surface that the page has drawn, in m. The sea is drawn last, so they are still bound.
CORNERS = """() => {
  const gl = document.getElementById('scene').getContext('webgl2');
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.getVertexAttrib(0, gl.VERTEX_ATTRIB_ARRAY_BUFFER_BINDING));
  const all = new Float32Array(gl.getBufferParameter(gl.ARRAY_BUFFER, gl.BUFFER_SIZE) / 4);
  gl.getBufferSubData(gl.ARRAY_BUFFER, 0, all);
  return Array.from(all);
}"""


def sea_page(visit):
    """The page of the site with a buoy in waves, whose surface is compared with the heights that the engine wrote."""
    file = SITE / "mechanisms/moored-buoy/motion.html"
    if not file.exists():
        print("  left out: only the whole site has this page")
        return
    page = visit.page
    page.goto(visit.address + "mechanisms/moored-buoy/motion.html")
    data = json.loads(page.evaluate("document.getElementById('data').textContent"))
    plot = next(own for own in data["plots"] if own["name"] == "sea.surface")
    known = list(zip(numbers(plot["times"], "d"), numbers(plot["values"], "d")))
    drawn = "() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => done())))"
    go = lambda time: page.evaluate("(time) => { const own = document.getElementById('time'); own.step = 'any'; own.value = time; own.dispatchEvent(new Event('input')); }", time)
    seen, most, wrong = set(), 0, 0
    for time_, surface in known[:: len(known) // 9]:
        go(time_)
        page.evaluate(drawn)
        seen.add(visit.shot())
        corners = page.evaluate(CORNERS)
        corners = list(zip(*[iter(corners)] * 3))
        assert len(corners) == 65 * 65, len(corners)
        # One corner is at the origin, where the run itself says the height.
        middle = min(corners, key=lambda own: math.hypot(own[0], own[1]))
        assert math.hypot(*middle[:2]) < 1e-4, middle
        wrong = max(wrong, abs(middle[2] - surface), *(abs(z - height(data["sea"], time_, x, y)) for x, y, z in corners))
        most = max(most, abs(surface))
    assert wrong < 1e-4 and most > 0.5 and len(seen) > 8, (wrong, most, len(seen))
    page.click("#sea")
    page.evaluate(drawn)
    dry = visit.shot()
    page.click("#sea")
    page.evaluate(drawn)
    assert dry not in seen and visit.shot() != dry, "the sea can be switched off"
    for scheme in ("light", "dark"):
        page.emulate_media(color_scheme=scheme)
        for name, size in (("wide", SIZE), ("phone", {"width": 390, "height": 800})):
            page.set_viewport_size(size)
            page.evaluate(drawn)
            assert page.evaluate("document.documentElement.scrollWidth") <= size["width"], "it fits"
            visit.picture(f"t-{name}-{scheme}")
    # Firefox asks for an icon when a page is opened alone, and this one allows no request.
    visit.trouble[:] = [own for own in visit.trouble if "favicon.ico" not in own]
    print(f"  {len(seen)} surfaces of the page are right within {wrong:.1e} m, with waves of {most:.2f} m at the origin")


def live(visit):
    """A run that is seen while it goes on, waits, gets another input, and is the same as before without all that."""
    page, mouse, keys = visit.page, visit.page.mouse, visit.page.keyboard
    enter(visit)
    visit.give({"driven.scape": DRIVEN.encode(), "arm.scape": SWING.encode()})
    visit.settle()
    stop_after(visit, "3 s")
    visit.run("results")
    alone = visit.last("results")[0]
    page.wait_for_timeout(300)
    mouse.click(*MOTION)
    visit.until("seen.heard.some((own) => own.kind === 'scene')")
    visit.menu(SPEED, QUARTER)
    # Those of the last run only.
    pictures = "seen.heard.slice(seen.heard.findLastIndex((own) => own.kind === 'begun')).filter((own) => own.kind === 'picture' && own.picture).map((own) => JSON.parse(own.picture))"
    begun = "seen.heard.filter((own) => own.kind === 'begun').length === "
    mouse.click(*RUN)
    visit.until(begun + "2")
    visit.until(f"{pictures}.at(-1)?.time > 0.15")
    stage = {**STAGE, "y": STAGE["y"] + LINE, "height": STAGE["height"] - LINE}
    first = visit.shot(clip=stage)
    visit.picture("l1-goes-on")
    assert visit.shot(clip=stage) != first, "the bodies move"

    mouse.click(*PAUSE)
    visit.until(f"{pictures}.at(-1).state === 'paused'")
    page.wait_for_timeout(300)
    rest, time_ = visit.shot(clip=stage), page.evaluate(f"{pictures}.at(-1).time")
    page.wait_for_timeout(400)
    assert visit.shot(clip=stage) == rest and page.evaluate(f"{pictures}.at(-1).time") == time_, "the run waits"
    mouse.click(*INPUT)
    keys.press("ControlOrMeta+a")
    keys.type("-2")
    keys.press("Enter")
    visit.until("seen.said.some((own) => own.wish?.input?.[1] === -2)")
    visit.picture("l2-waits")
    mouse.click(*THEME)
    mouse.click(*PAUSE)
    visit.until(f"{pictures}.at(-1).time > {time_ + 0.1}")
    visit.picture("l3-goes-on-dark")
    # Nothing waits for the window: each picture that it gets is newer, and it says when it has one.
    times, taken = page.evaluate(f"[{pictures}.map((own) => own.time), seen.said.slice(seen.said.findLastIndex((own) => own.do === 'run')).filter((own) => own.wish?.seen).length]")
    assert times == sorted(times) and len(times) > 10 and len(times) - taken in (0, 1), (times, taken)
    assert all(own["behind"] < 0.5 for own in page.evaluate(pictures)), "the run keeps its pace"
    visit.menu(SPEED, FULL)
    visit.until("seen.heard.filter((own) => own.kind === 'results').length === 2")
    steered = visit.last("results")[0]["steered"].splitlines()
    assert len(steered) == 2 and steered[1].endswith(",-2.0,torque"), steered
    visit.picture("l4-ended-dark")
    mouse.click(*CURVES)

    # The same run without an input that changes, slowly and then fast, gives what the first one gave.
    visit.menu(SPEED, QUARTER)
    mouse.click(*RUN)
    visit.until(begun + "3")
    # The run ends after 12 s, and a busy computer draws only some pictures in this time.
    visit.until(f"{pictures}.length > 5")
    visit.picture("l5-curves-dark")
    visit.menu(SPEED, FULL)
    visit.until("seen.heard.filter((own) => own.kind === 'results').length === 3")
    again = visit.last("results")[0]
    assert again["steered"] is None and (again["rows"], again["columns"]) == (alone["rows"], alone["columns"])

    # A run that waits can be stopped.
    visit.menu(SPEED, QUARTER)
    mouse.click(*RUN)
    visit.until(begun + "4")
    visit.until(f"{pictures}.length > 5")
    mouse.click(*PAUSE)
    page.wait_for_timeout(300)
    mouse.click(*STOP)
    visit.until("seen.heard.filter((own) => own.kind === 'results').length === 4", seconds=3)
    assert visit.last("results")[0]["why"] == "asked"


def open_part(visit, place, is_open):
    """Opens a part with a double click.

    gpui compares the times at which it hears of the clicks. On a busy computer more than its 0.4 s can be between
    them, and they only select the part. Then somebody clicks again, and so does this.
    """
    for _ in range(5):
        visit.settle()
        visit.page.mouse.dblclick(*place)
        end = time.perf_counter() + 10
        while time.perf_counter() < end:
            if is_open():
                return
            visit.page.wait_for_timeout(50)
        print("  a double click only selected the part")
    raise AssertionError("no double click opened the part")


def parts(visit):
    """A part is opened and changed, one of a package becomes an own one, and all of it is one history."""
    page, mouse, keys = visit.page, visit.page.mouse, visit.page.keyboard
    enter(visit)
    visit.give({"chamber.scape": CHAMBER.encode(), "room.scape": ROOM.encode()})
    visit.reads(ROOM.__eq__)
    stop_after(visit, "1 s")
    current = lambda results: next(own["last"] for own in results["columns"] if own["name"] == "inside.lamp.i")
    assert abs(current(visit.run("results")) - 2) < 1e-9
    open_part(visit, INSIDE, lambda: visit.text() == CHAMBER)
    visit.settle()
    visit.picture("p1-inside")
    lamp = next(own for own in visit.answers("sheet")[-1][1]["sheet"]["blocks"] if own["name"] == "lamp")
    assert lamp["fixed"] is None, lamp
    mouse.click(*LAMP)
    page.wait_for_timeout(200)
    mouse.click(*FIRST_VALUE)
    keys.press("ControlOrMeta+a")
    keys.type("2")
    # The run has the value although nobody has left its field, and this file is not the model.
    assert abs(current(visit.run("results")) - 5) < 1e-9
    plan = page.evaluate("seen.said.filter((own) => own.do === 'run').at(-1).plan")
    assert plan["text"] == ROOM and "{2, 'Ohm'}" in plan["files"]["chamber.scape"], plan
    visit.picture("p2-changed")
    changed = visit.text()
    mouse.click(*BACK)
    visit.reads(ROOM.__eq__)
    keys.press("ControlOrMeta+z")
    visit.reads(changed.__eq__)
    keys.press("ControlOrMeta+z")
    visit.reads(CHAMBER.__eq__)
    mouse.click(*BACK)
    visit.reads(ROOM.__eq__)

    asked = "seen.said.some((own) => own.request?.includes('\"component\":\"battery.packs.module\"'))"
    open_part(visit, PACK, lambda: page.evaluate(asked))
    visit.settle()
    visit.picture("p3-library")
    mouse.click(*COPY)
    own = visit.reads(lambda own: own.splitlines()[0].startswith("component my_module") or "component my_module" in own)
    visit.picture("p4-own")
    mouse.click(*THEME)
    visit.picture("p5-own-dark")
    mouse.click(*BACK)
    used = visit.reads(lambda own: "pack = my_module(series = 2, parallel = 1)" in own)
    name, file = visit.saved()
    assert name == "room.zip", name
    with zipfile.ZipFile(io.BytesIO(file)) as packed:
        assert packed.testzip() is None
        files = {one: packed.read(one).decode() for one in packed.namelist()}
    assert files == {"room.scape": used, "chamber.scape": CHAMBER, "my_module.scape": own}, files.keys()
    assert visit.run("results")["why"] is None
    print("  parts inside of parts are changed, copied and saved")

    model(visit, "docs/examples/mechanisms/arm.scape")
    visit.picture("p6-mechanism")


def robot(visit):
    """The example that has a CAD file and other models with it."""
    page, mouse = visit.page, visit.page.mouse
    enter(visit)
    mouse.click(*EXAMPLES)
    page.wait_for_timeout(300)
    mouse.click(*example("docs/examples/robot/moving_robot.scape"))
    folder = ROOT / "docs/examples/robot"
    visit.reads((folder / "moving_robot.scape").read_text().__eq__)
    visit.settle()
    visit.picture("b1-robot")
    results = visit.run("results")
    assert results["why"] is None and results["time"] == 8, results
    page.wait_for_timeout(300)
    visit.picture("b2-curves")
    mouse.click(*MOTION)
    visit.until("seen.heard.some((own) => own.kind === 'scene')")
    page.wait_for_timeout(300)
    seen = []
    for at in (850, 1000, 1150):
        mouse.click(at, CURVE[1])
        page.wait_for_timeout(300)
        seen.append(visit.shot(clip=STAGE))
        visit.picture(f"b3-motion-{at}")
    assert len(set(seen)) == 3, "the robot moves"
    name, file = visit.saved()
    assert name == "moving_robot.zip", name
    with zipfile.ZipFile(io.BytesIO(file)) as packed:
        assert set(packed.namelist()) == {own.name for own in folder.iterdir() if own.suffix in (".scape", ".step")}
        assert packed.read("robot_arm.step") == (folder / "robot_arm.step").read_bytes()
    print("  the robot with its CAD file runs, moves and is saved")


def files(visit):
    """Examples, a question before changes are left, dropped files, and the work after an end of the program."""
    page, mouse, keys = visit.page, visit.page.mouse, visit.page.keyboard
    enter(visit)
    first = visit.text()
    mouse.click(*EXAMPLES)
    visit.picture("w1-examples")
    mouse.click(*example("packs/driveline/examples/closing_clutch.scape"))
    clutch = (ROOT / "packs/driveline/examples/closing_clutch.scape").read_text()
    visit.reads(clutch.__eq__)
    visit.run("results")
    assert page.evaluate("seen.said.filter((own) => own.do === 'run').at(-1).plan.stop") == "0.5 s"
    visit.picture("w2-example")
    visit.write_at(1, 1, 0, "% mine\n")
    mine = visit.reads(("% mine\n" + clutch).__eq__)
    visit.menu(FILE, NEW)
    visit.picture("w3-question")
    mouse.click(*KEEP)
    visit.page.wait_for_timeout(300)
    assert visit.text() == mine

    # The work is there again after a reload, and after the browser took the graphics away.
    page.reload()
    visit.drawn()
    assert visit.text() == mine
    visit.picture("w4-again")
    visit.write_at(1, 1, 0, "% and more\n")
    mine = visit.reads(("% and more\n" + mine).__eq__)
    if visit.lose():
        page.wait_for_selector("#cover", timeout=5000)
        visit.picture("w5-lost")
        with page.expect_download() as wait:
            page.click("text=Save it as a file")
        assert Path(wait.value.path()).read_text() == mine
        # What browsers and the library for graphics say about that is right.
        visit.trouble = [own for own in visit.trouble if "wgpu" not in own]
        page.click("text=Start again")
        visit.drawn()
        assert visit.text() == mine

    # Another tab has work of its own.
    other = page.context.new_page()
    other.add_init_script(SPY)
    other.goto(visit.address + "editor/")
    here, visit.page = visit.page, other
    visit.drawn()
    assert visit.text() == first, "the second tab does not change the work of the first one"
    other.close()
    visit.page = here
    page.bring_to_front()
    visit.settle()

    # Files that are dropped. What was there is found below earlier work.
    page.evaluate("""([text]) => {
      const data = new DataTransfer();
      data.items.add(new File([text], 'chamber.scape'));
      document.querySelector('canvas').dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: data }));
    }""", [CHAMBER])
    visit.leave()
    visit.reads(CHAMBER.__eq__)
    visit.give({"notes.doc": b"no model"})
    visit.picture("w6-no-model")
    assert visit.text() == CHAMBER
    mouse.click(*FILE)
    visit.picture("w7-earlier")
    mouse.click(*EARLIER)
    visit.reads(mine.__eq__)
    print("  the work was there after a reload, lost graphics and another model")


def link(visit):
    """A link carries the model where no server sees it."""
    page, mouse = visit.page, visit.page.mouse
    enter(visit)
    visit.give({"chamber.scape": CHAMBER.encode(), "room.scape": ROOM.encode()})
    visit.reads(ROOM.__eq__)
    stop_after(visit, "3 s")
    visit.menu(FILE, LINK)
    visit.until("location.hash.startsWith('#m=')", seconds=10)
    address = page.url
    visit.picture("k1-link")
    other = page.context.browser.new_context(viewport=SIZE)
    visitor = Visit(page.context.browser, visit.address, visit.folder, visit.name)
    other.close()
    visitor.page.add_init_script(SPY)
    visitor.page.goto(address)
    visitor.drawn()
    visitor.reads(ROOM.__eq__)
    assert "#" not in visitor.page.url, "the model that somebody changes is another one than that of the link"
    visitor.run("results")
    plan = visitor.page.evaluate("seen.said.filter((own) => own.do === 'run').at(-1).plan")
    assert plan["files"] == {"chamber.scape": CHAMBER} and plan["stop"] == "3 s", plan
    visitor.picture("k2-opened")
    # The page that runs models takes the same link.
    visitor.page.goto(address.replace("/editor/", "/run/"))
    visitor.until("document.querySelector('#state').textContent.includes('leaves out its other files')", seconds=10)
    visitor.until("document.body.innerText.includes('room') || [...document.querySelectorAll('textarea')].some((own) => own.value.includes('room'))")
    visit.trouble += visitor.trouble
    visit.requests += visitor.requests
    visitor.page.context.close()

    # Letters that cannot be packed much make a model that no link can carry.
    numbers = random.Random(1)
    many = "".join(f"% {numbers.randbytes(30).hex()}\n" for _ in range(1500))
    visit.give({"large.scape": (many + CHAMBER).encode()})
    visit.leave()
    visit.reads((many + CHAMBER).__eq__)
    visit.menu(FILE, LINK)
    visit.picture("k3-too-large")
    assert "#" not in page.url, page.url[:200]
    print(f"  a link with two files has {len(address)} letters")


def storage(visit):
    """What the browser keeps has little room. Changes that are in no file go last, and never for nothing."""
    page = visit.page
    enter(visit)
    page.evaluate("""() => {
      globalThis.work = (text, saved) => JSON.stringify({ files: [{ path: 'a.scape', text }], settings: {}, show: [], saved });
      globalThis.keep = (title, ...own) => { editorPage.fresh(); return editorPage.keep(title, work(...own)); };
      globalThis.titles = () => JSON.parse(editorPage.earlier()).map((own) => own.title);
    }""")
    # A busy browser gives locks late, and here in the other order. That must not lead back to an earlier name.
    assert page.evaluate("""async () => {
      const own = navigator.locks.request.bind(navigator.locks);
      let late = 200;
      navigator.locks.request = (...all) => new Promise((go) => setTimeout(go, late -= 100)).then(() => own(...all));
      keep('one', '1', false);
      keep('two', '2', false);
      await new Promise((go) => setTimeout(go, 400));
      delete navigator.locks.request;
      editorPage.keep('two', work('changed', false));
      return titles().includes('one') && !titles().includes('two');
    }""")
    assert page.evaluate("keep('mine', 'my text', false)")
    page.wait_for_timeout(5)
    # As if somebody looked at many examples, and opened the same work again and again.
    assert page.evaluate("Array.from({ length: 25 }, (_, k) => keep(`example ${k}`, `text ${k}`, true)).every(Boolean)")
    assert page.evaluate("Array.from({ length: 25 }, () => keep('again', 'the same', false)).every(Boolean)")
    kept = page.evaluate("titles()")
    assert "mine" in kept and len(kept) == 20, kept
    assert page.evaluate("editorPage.safe")
    assert not page.evaluate("keep('large', 'x'.repeat(2e7), false)"), "no browser has so much room"
    assert not page.evaluate("editorPage.safe"), "the page does not promise what is not kept"
    assert set(kept) <= set(page.evaluate("titles()")), "nothing had to go for it"


# The view of parts: its fields and buttons, in the order in which they are used, and places of the clock.
DENSITY, MAKE, FILE_OF_PARTS, CLOSE_PARTS = (1315, 155), (1270, 97), (847, 22), (1394, 68)
ALL_CLEAR, FIRST_JOINT, FRONT_OF_BOB = (1270, 401), (1200, 430), (900, 420)
COMPARE, TAKE_NEW = (1270, 97), (1184, 287)
CLOCK, NEW_CLOCK = (ROOT / "editor/check/files" / name for name in ("clock.step", "clock_new.step"))


def pixels(picture, box):
    """The colours of a part of a picture, and how many of its points have them."""
    script = """async ([own, box]) => {
      const image = await createImageBitmap(new Blob([Uint8Array.from(atob(own), (one) => one.charCodeAt(0))]));
      const canvas = new OffscreenCanvas(box.width, box.height), pen = canvas.getContext('2d');
      pen.drawImage(image, -box.x, -box.y);
      const all = pen.getImageData(0, 0, box.width, box.height).data, found = {};
      for (let k = 0; k < all.length; k += 4) { const name = all.slice(k, k + 3).join(); found[name] = (found[name] ?? 0) + 1; }
      return found;
    }"""
    return script, [base64.b64encode(picture).decode(), box]


def cad(visit):
    """From a STEP file to a motion: parts, masses, frames, joints, a newer file, and where the file is kept."""
    page, mouse = visit.page, visit.page.mouse
    enter(visit)
    first = visit.text()
    step = lambda name: [(own, answer) for own, answer in visit.answers("cad") if own["action"]["step"] == name]

    def weighed(mass):
        """The parts as soon as the first one has this mass in kg. The view asks a while after the last key."""
        end = time.perf_counter() + 20
        while True:
            visit.settle()
            parts = step("parts")[-1][1].get("parts") or [{}]
            own = (parts[0].get("mass") or {}).get("mass", 0)
            if abs(own - mass) < 1e-9:
                return parts
            assert time.perf_counter() < end, f"{own} is not {mass}"

    # What is no CAD file, or too much of one, leaves the model alone.
    visit.give({"half.step": CLOCK.read_bytes()[:20000]})
    visit.settle()
    assert not step("parts")[-1][1]["ok"]
    visit.picture("c0-damaged")
    page.evaluate("""() => {
      const data = new DataTransfer();
      data.items.add(new File([new Uint8Array(50 << 20)], 'huge.step'));
      document.querySelector('canvas').dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: data }));
    }""")
    visit.picture("c1-huge")
    assert visit.text() == first and len(step("parts")) == 1

    visit.give({"clock.step": CLOCK.read_bytes()})
    visit.settle()
    mouse.click(*DENSITY)
    page.keyboard.type("2700 kg/m^3")
    # By hand from the sizes in the drawing, in mm^3 and g.
    pins = 4.9**2 * 10 + 64 * 3 + 3.9**2 * 12 + 36 * 3
    volumes = [80 * 60 * 10 - math.pi * 250, 126 * 12 * 4 + math.pi * pins, 40 * 40 * 12 - math.pi * 192]
    parts = weighed(2.7e-6 * volumes[0])
    assert [own["name"] for own in parts] == ["wall", "bar", "bob"]
    for own, volume in zip(parts, volumes):
        assert abs(own["mass"]["mass"] - 2.7e-6 * volume) < 1e-9, own
    visit.picture("c2-parts")
    mouse.click(*MAKE)
    made = visit.reads(lambda own: own.startswith("mechanism clock") and "'clock.step#bob'" in own)
    visit.settle()

    # A joint and a place on the stage. Both are only looked at.
    mouse.click(*FIRST_JOINT)
    mouse.click(*FRONT_OF_BOB)
    visit.settle()
    spots = step("spots")[-1][1]["spots"]
    front = next(own for own in spots if own["feature"] == "face")
    assert abs(front["axes"][2][1] + 1) < 1e-9 and abs(front["position"][1] + 0.012) < 1e-9, front
    visit.picture("c3-frame")
    assert visit.text() == made
    # Beside the bodies there is nothing, and the list has its room again.
    mouse.click(640, 100)
    page.wait_for_timeout(200)
    mouse.click(*FIRST_JOINT)
    mouse.click(*ALL_CLEAR)
    whole = visit.reads(lambda own: own.count("= revolute(") == 2)
    visit.settle()
    assert step("open")[-1][1]["joints"] == []
    visit.picture("c4-joined")

    stop_after(visit, "1 s")
    results = visit.run("results")
    assert results["moves"] and not results["failed"], results["messages"]
    mouse.click(*MOTION)
    visit.until("seen.heard.some((own) => own.kind === 'scene')")
    scene = json.loads(visit.last("scene")[0]["motion"])
    assert [own["name"] for own in scene["bodies"]] == ["ground", "wall", "bar", "bob"]
    # At a third of the second it hangs on the other side.
    mouse.click(160, 885)
    picture = visit.picture("c5-motion")
    stage = page.evaluate(*pixels(picture, STAGE))
    assert len(stage) > 50, "the bodies cannot be seen"

    # A newer file shows what it changes before it does.
    visit.give({"clock_new.step": NEW_CLOCK.read_bytes()})
    visit.settle()
    mouse.click(*COMPARE)
    visit.settle()
    changes = step("update")[-1][1]["changes"]
    assert [(own["kind"], own["bodies"]) for own in changes] == [("reshaped", ["bob"]), ("added", ["hook"])], changes
    visit.picture("c6-changes")
    assert visit.text() == whole
    mouse.click(*THEME)
    visit.picture("c7-dark")
    mouse.click(*TAKE_NEW)
    new = visit.reads(lambda own: "'clock.step#hook'" in own)
    name, bytes_ = visit.saved()
    with zipfile.ZipFile(io.BytesIO(bytes_)) as own:
        assert name == "clock.zip" and own.read("clock.step") == NEW_CLOCK.read_bytes() and own.read("clock.scape").decode() == new
    visit.menu(FILE, LINK)
    visit.picture("c8-no-link")
    assert "#" not in page.url

    # The browser has the file after a reload, and undo is gone with the page.
    visit.until("editorPage.safe && editorPage.whole")
    page.reload()
    visit.drawn()
    assert visit.reads(new.__eq__)
    assert not [own for own in visit.answers("messages")[-1][1]["messages"] if own["severity"] == "error"]
    results = visit.run("results")
    assert results["moves"] and not results["failed"]
    visit.menu(FILE_OF_PARTS, (867, 53))
    visit.settle()
    assert len(step("parts")[-1][1]["parts"]) == 4
    visit.picture("c9-again")
    mouse.click(*CLOSE_PARTS)

    # A browser that loses the file says which one. The text stays, and the file can be given again.
    page.evaluate("""async () => {
      const all = await new Promise((go) => { indexedDB.open('rustscape-shapes').onsuccess = ({ target }) => go(target.result); });
      await new Promise((go) => { const work = all.transaction('shapes', 'readwrite'); work.objectStore('shapes').clear(); work.oncomplete = go; });
      all.close();
    }""")
    page.reload()
    visit.drawn()
    assert visit.text() == new
    wrong = visit.answers("messages")[-1]
    assert any("no file `clock.step`" in own["text"] for own in wrong[1]["messages"]), wrong[1]
    visit.picture("c10-lost")
    visit.give({"clock.step": NEW_CLOCK.read_bytes()})
    # A busy computer may still read the file when nothing is asked, so this waits for the answer that has it.
    end = time.perf_counter() + 20
    while wrong := [own for own in visit.answers("messages")[-1][1]["messages"] if own["severity"] == "error"]:
        assert time.perf_counter() < end, wrong
        visit.page.wait_for_timeout(50)
    visit.settle()

    # One without room for it says so at once.
    page.evaluate("() => { IDBObjectStore.prototype.put = () => { throw new DOMException('full', 'QuotaExceededError'); }; }")
    visit.give({"it's a #1.obj": b"v 0 0 0\nv 60 0 0\nv 0 60 0\nv 0 0 60\nf 1 3 2\nf 1 2 4\nf 2 3 4\nf 1 4 3\n"})
    visit.settle()
    mouse.click(*DENSITY)
    page.keyboard.press("ControlOrMeta+A")
    page.keyboard.type("7850 kg/m^3")
    weighed(7850 * 0.06**3 / 6)
    visit.picture("c11-triangles")
    mouse.click(*MAKE)
    visit.leave()
    visit.reads(lambda own: "mesh('it_s a _1.obj'" in own)
    visit.settle()
    visit.picture("c12-no-room")
    assert page.evaluate("editorPage.safe && !editorPage.whole")
    print(f"  a file of {len(CLOCK.read_bytes())} bytes became a pendulum of {sum(volumes) * 2.7e-3:.1f} g")


# The search for the best design: the button for it, its own buttons, and the first fields.
DESIGN, SEARCH, SAVE_QUESTION = (847, 22), (744, 68), (1294, 68)
MORE_CHOICES, LOWEST, HIGHEST = (1380, 128), (750, 156), (1000, 156)
SHOW_CURVES, TAKE_DESIGN = (1088, 351), (1211, 351)
POSITIONER = """component positioner
  parameters
    damping = {2, 'N*s/m'};
    load = {1, 'kg'};
  end
  inputs
    push = {0, 'N'};
  end
  variables
    x = {value = {0, 'm'}, priority = priority.high};
    v = {value = {0, 'm/s'}, priority = priority.high};
  end
  equations
    der(x) == v;
    load*der(v) == {100, 'N/m'}*({1, 'm'} - x) - damping*v + push;
  end
end
"""
QUESTION = {
    "vary": ["damping = 1 .. 40 N*s/m"],
    "goals": ["smallest reaches(x, 0.9 m)"],
    "limits": ["max(x) <= 1.05 m"],
}
COMPROMISES = {
    "vary": ["damping = 4 .. 40 N*s/m"],
    "goals": ["smallest reaches(x, 0.9 m) in light", "smallest max(x) in light"],
    "limits": ["max(x) <= 1.2 m in heavy"],
    "cases": ["light: load = 1 kg", "heavy: load = 2 kg, push = 1 N"],
}


def design(visit):
    """Looks for the best damping, whose value is known, takes it into the text and back, and compares two goals."""
    page, mouse, keys = visit.page, visit.page.mouse, visit.page.keyboard
    enter(visit)
    visit.give({"positioner.scape": POSITIONER.encode()})
    visit.reads(POSITIONER.__eq__)
    stop_after(visit, "3 s")
    larger = lambda: any(own.endswith("/run/analyses.wasm") for own in visit.requests)
    assert not larger(), "nobody needs the engine for searches yet"
    mouse.click(*DESIGN)
    acts = lambda act: [own for own in visit.answers("design") if own[0]["action"]["act"] == act]

    def wait(right, seconds=60):
        end = time.perf_counter() + seconds
        while not right():
            assert time.perf_counter() < end, "the engine for searches gave no answer"
            page.wait_for_timeout(100)

    def search(name=None):
        done = lambda: [own[1] for own in acts("advance") if own[1].get("done")]
        before = len(done())
        mouse.click(*SEARCH)
        if name:
            wait(lambda: acts("advance"))
            visit.picture(name)
        wait(lambda: len(done()) > before, 240)
        return json.loads(done()[-1]["answer"])

    wait(lambda: acts("names"))
    # The first line is written with the keyboard, which chooses its name from what the model has.
    mouse.click(*MORE_CHOICES)
    page.wait_for_timeout(300)
    keys.type("da")
    page.wait_for_timeout(400)
    visit.picture("o1-names")
    keys.press("Enter")
    page.wait_for_timeout(300)
    mouse.click(*LOWEST)
    keys.type("1")
    mouse.click(*HIGHEST)
    keys.type("40")
    wait(lambda: acts("check") and acts("check")[-1][0]["action"]["problem"].get("vary") == QUESTION["vary"])
    assert acts("check")[-1][1]["vary"] == [None], acts("check")[-1]
    visit.give({"question.json": json.dumps(QUESTION).encode()})
    # The line that was written is in no file, so the editor asks before it goes.
    page.wait_for_timeout(1200)
    visit.picture("o1-replace")
    assert "goals" not in acts("check")[-1][0]["action"]["problem"]
    visit.leave()
    wait(lambda: acts("check")[-1][0]["action"]["problem"].get("goals") == QUESTION["goals"])
    answer = search()
    # An overshoot of 5 % belongs to this part of the critical damping, which is 20 N*s/m.
    best = -math.log(0.05) / math.hypot(math.pi, math.log(0.05)) * 20
    found = answer["designs"][0]["parameters"][0]["value"]
    assert abs(found - best) < 0.02 and answer["designs"][0]["limits"][0]["decides"], (found, best)
    visit.picture("o2-design")
    mouse.click(*SHOW_CURVES)
    visit.until("seen.heard.some((own) => own.kind === 'results')")
    plan = page.evaluate("seen.said.filter((own) => own.do === 'run').at(-1).plan")
    assert float(plan["parameters"][0][1].split()[0]) == found, plan
    visit.picture("o3-curves")
    assert visit.text() == POSITIONER
    mouse.click(*THEME)
    mouse.click(*TAKE_DESIGN)
    visit.reads(POSITIONER.replace("{2, 'N*s/m'}", f"{{{found!r}, 'N*s/m'}}").__eq__)
    visit.picture("o4-taken-dark")
    mouse.click(*TEXT)
    keys.press("ControlOrMeta+z")
    visit.reads(POSITIONER.__eq__)

    # The saved question is that of the command line, and gives the same bits there.
    with page.expect_download() as wait_for:
        mouse.click(*SAVE_QUESTION)
    assert wait_for.value.suggested_filename == "positioner.json"
    saved = Path(wait_for.value.path()).read_text()
    assert json.loads(saved) == QUESTION, saved
    said = acts("advance")[-1][1]["answer"]
    compared = compare(saved, said)
    # Both are in one file, and the page keeps them together too.
    name, both = visit.saved()
    with zipfile.ZipFile(io.BytesIO(both)) as packed:
        assert name == "positioner.zip" and packed.read("positioner.json").decode() == saved
        assert packed.read("positioner.scape").decode() == POSITIONER
    # The page notes that it was saved a moment after the file is there. Before that, it would ask later.
    visit.until("Object.values(localStorage).some((own) => /saved[^a-z]*true/.test(own))")
    page.reload()
    visit.drawn()
    mouse.click(*DESIGN)
    wait(lambda: acts("check"))
    assert {own: acts("check")[-1][0]["action"]["problem"].get(own) for own in QUESTION} == QUESTION

    # Two goals. After a reload the window is light again.
    visit.give({"question.json": json.dumps(COMPROMISES).encode()})
    wait(lambda: acts("check")[-1][0]["action"]["problem"].get("goals") == COMPROMISES["goals"])
    count = len(search("o5-search")["designs"])
    assert count > 5, count
    visit.picture("o6-compromises")
    mouse.click(*THEME)
    visit.picture("o7-compromises-dark")
    page.set_viewport_size({"width": 1000, "height": 640})
    visit.picture("o8-small-dark")
    page.set_viewport_size(SIZE)
    print(f"  the best damping {found:.4f} went into the text and back{compared}; {count} designs for two goals")


def compare(question, said):
    """Asks the command line the same, if RUSTSCAPE_COMMAND names it."""
    command = os.environ.get("RUSTSCAPE_COMMAND")
    if not command:
        return ""
    with tempfile.TemporaryDirectory() as folder:
        Path(folder, "positioner.scape").write_text(POSITIONER)
        Path(folder, "positioner.json").write_text(question)
        more = ["--stop", "3 s", "--problem", "positioner.json", "--format", "json"]
        done = subprocess.run([ROOT / command, "optimise", "positioner.scape", *more], cwd=folder, capture_output=True, text=True)
    assert done.stdout.strip() == said.strip(), (done.stderr, done.stdout, said)
    return ", and is the same with the command line"


# The view of fits: its button, and what is always at the same place in it.
FIT, PASTE, BEGIN_FIT, COMPARE_FIT, END_FIT, SAVE_FIT = (966, 22), (906, 68), (961, 68), (1018, 68), (1107, 68), (1293, 68)
# In a view with one table and no answer: what its columns are, and the button for a parameter.
FIRST_COLUMN, SECOND_COLUMN, THIRD_COLUMN, THIRD_UNIT, ADD_UNKNOWN = (900, 202), (900, 256), (900, 310), (1365, 310), (1380, 346)
# The lowest value of the first parameter then, and the button below a pasted table.
LOWEST_VALUE, READ_IT = (720, 398), (660, 208)
# With an answer of one parameter and one warning, and the answer to what `1,234` is.
TAKE_FIT, COMMA = (1122, 211), (676, 206)
LOADS_FIT = "/run/fit.wasm"
# Its temperature never comes to rest, so what is left of the measurement has a pattern.
WRONG = """component cooling
  parameters
    rate = {0.01, 'K/s'};
  end
  variables
    surface = {value = {43.6, 'degC'}, priority = priority.high};
  end
  equations
    der(surface) == -rate;
  end
end
"""
# It needs so many steps that somebody can end its fit.
SLOW = """component slow
  parameters
    rate = {1e4, '1/s'};
  end
  variables
    x = {value = 1, priority = priority.high};
    y = {value = 0, priority = priority.high};
  end
  equations
    der(x) == rate*y;
    der(y) == -rate*x;
  end
end
"""


class Fit:
    """Questions about measurements, as somebody opens them and presses the buttons."""

    def __init__(self, visit):
        self.visit, self.page, self.compared = visit, visit.page, 0

    def acts(self, act):
        return [own for own in self.visit.answers("fit") if own[0]["action"]["act"] == act]

    def wait(self, right, why, seconds=120):
        end = time.perf_counter() + seconds
        while not right():
            assert time.perf_counter() < end, why
            self.page.wait_for_timeout(100)

    def ends(self):
        """The answers of fits that came to their end, and the reasons of those that have none."""
        steps = [own for own in self.visit.answers("fit") if own[0]["action"]["act"] in ("begin", "advance", "finish")]
        return [own[1] for own in steps if own[1].get("done") or not own[1]["ok"]]

    def question(self):
        """The question as it was checked last."""
        asked = self.acts("check")
        return json.loads(asked[-1][0]["action"]["question"]) if asked else {}

    def open(self, files, wanted):
        """Opens files, and waits until the question is checked."""
        self.visit.give({name: own if isinstance(own, bytes) else own.encode() for name, own in files.items()})
        self.page.wait_for_timeout(1200)
        texts = [own for name, own in files.items() if name.endswith(".scape")]
        if any(name.endswith((".scape", ".json")) for name in files) and self.asks():
            self.visit.leave()
        if texts:
            self.visit.reads(texts[0].__eq__)
        self.wait(lambda: self.question().get("trials") == wanted["trials"], "the question is not checked")

    def asks(self):
        """Whether the editor asks if changes may go: the window is darker then."""
        script, given = pixels(self.visit.shot(), {"x": 1300, "y": 700, "width": 1, "height": 1})
        return max(map(int, next(iter(self.page.evaluate(script, given))).split(","))) < 245

    def begin(self, name=None):
        """Fits, and gives the answer."""
        count, steps = len(self.ends()), len(self.acts("begin"))
        self.page.mouse.click(*BEGIN_FIT)
        self.wait(lambda: len(self.acts("begin")) > steps, "no fit began")
        self.wait(lambda: len(self.ends()) > count, "a fit has no end")
        if name:
            self.visit.picture(name)
        return self.ends()[-1]

    def same(self, name, model, tables, answer):
        """Compares an answer with the command line, whose numbers have the same bits."""
        command = os.environ.get("RUSTSCAPE_COMMAND")
        if not command:
            return
        with tempfile.TemporaryDirectory() as folder:
            Path(folder, f"{name}.scape").write_text(model)
            Path(folder, "question.json").write_text(self.acts("begin")[-1][0]["action"]["question"])
            for file, own in tables.items():
                Path(folder, file).write_bytes(own if isinstance(own, bytes) else own.encode())
            both = []
            for form in ("json", "text"):
                more = ["--problem", "question.json", "--format", form]
                done = subprocess.run([ROOT / command, "fit", f"{name}.scape", *more], cwd=folder, capture_output=True, text=True)
                both.append(done.stdout.strip())
        assert both == [answer["answer"].strip(), answer["text"].strip()], (done.stderr, both, answer)
        warnings = [own["message"] for own in json.loads(both[0])["notes"]]
        assert warnings == [own["text"] for own in answer["messages"]], (warnings, answer["messages"])
        self.compared += 1


def fit(visit):
    """Fits models to measurements: a table read by hand, four answers as the command has them, and what can go wrong."""
    page, own = visit.page, Fit(visit)
    mouse, keys = page.mouse, page.keyboard
    tutorial = ROOT / "docs/tutorial/measurement"
    cooling, rest = ((tutorial / name).read_text() for name in ("cooling.scape", "rest.json"))
    cells = {f"cell-{k}.csv": (tutorial / f"cell-{k}.csv").read_bytes() for k in (2, 3, 4)}
    guide = (ROOT / "docs/command-line.md").read_text().split("## Parameters from measurements")[1]
    table = guide.split("```csv\n")[1].split("```")[0]
    tea = guide.split("```scape\n")[1].split("```")[0]
    loaded = lambda: any(one.endswith(LOADS_FIT) for one in visit.requests)

    # A table with decimal commas, a gap and a measured input. Somebody says with the keys what its columns are.
    enter(visit)
    visit.give({"tea.scape": tea.encode()})
    visit.reads(tea.__eq__)
    assert not loaded(), "nobody needs the engine for fits yet"
    visit.give({"measured.csv": table.encode()})
    own.wait(lambda: own.acts("tables"), "the table was not read")
    found = own.acts("tables")[-1][1]["tables"][0]
    assert (found["separator"], found["decimal"], found["rows"], found["columns"][1]["missing"]) == (";", ",", 11, 1), found
    page.wait_for_timeout(500)
    visit.picture("m1-table")
    for place, name in ((FIRST_COLUMN, "time"), (SECOND_COLUMN, "T"), (THIRD_COLUMN, "room")):
        mouse.click(*place)
        keys.type(name)
        page.wait_for_timeout(200)
    keys.press("Tab")
    keys.type("degC")
    own.wait(lambda: own.acts("check") and own.acts("check")[-1][1]["trials"] == [{"columns": [None] * 3, "rest": None}], "the columns have mistakes")
    page.wait_for_timeout(300)
    mouse.click(*ADD_UNKNOWN)
    page.wait_for_timeout(200)
    keys.type("ta")
    page.wait_for_timeout(300)
    visit.picture("m2-names")
    keys.press("Enter")
    page.wait_for_timeout(300)
    mouse.click(*LOWEST_VALUE)
    keys.type("1")
    keys.press("Tab")
    keys.type("60")
    trial = {"file": "measured.csv", "columns": ["time = Zeit", "T = Tee", "room = Raum in degC"]}
    wanted = {"vary": ["tau = 1 .. 60 min"], "trials": [trial]}
    own.wait(lambda: own.question() == wanted, f"another question: {own.question()}", 20)
    assert own.acts("check")[-1][1]["trials"] == [{"columns": [None] * 3, "rest": None}], own.acts("check")[-1]
    # First only the curves of the model as it is, which nobody fits.
    mouse.click(*COMPARE_FIT)
    own.wait(lambda: own.acts("drop"), "nothing was compared")
    begun = own.acts("begin")[-1][1]
    assert begun["series"][0]["before"][0] == 90 and begun["failed"] is None and not own.acts("advance"), begun
    visit.picture("m3-compared")
    answer = own.begin("m3-tea")
    own.same("tea", tea, {"measured.csv": table}, answer)
    assert "1 missing" in answer["text"], answer["text"]

    # The question of the tutorial with its public measurement. Values go into the text and back.
    question = json.loads(rest)
    wanted = {**question, "trials": [{k: v for k, v in one.items() if v != "fit"} for one in question["trials"]]}
    own.open({"cooling.scape": cooling, "rest.json": rest, **cells}, wanted)
    answer = own.begin("m4-cells")
    own.same("cooling", cooling, cells, answer)
    assert answer["patterns"] == [True, False, False] and answer["text"].strip() in (ROOT / "docs/tutorial/measurement.md").read_text(), answer["text"]
    mouse.click(*THEME)
    visit.picture("m5-cells-dark")
    page.set_viewport_size({"width": 1000, "height": 640})
    visit.picture("m6-small-dark")
    page.set_viewport_size({"width": 390, "height": 800})
    visit.picture("m6-telephone-dark")
    page.set_viewport_size(SIZE)
    page.wait_for_timeout(300)
    mouse.click(*THEME)
    mouse.click(*TAKE_FIT)
    value = answer["values"][0]["value"]
    taken = cooling.replace("{5, 'K/W'}", f"{{{value!r}, 'K/W'}}")
    visit.reads(taken.__eq__)
    visit.picture("m7-taken")
    mouse.click(*TEXT)
    keys.press("ControlOrMeta+z")
    visit.reads(cooling.__eq__)

    # The question can be saved. The tables are in no file and not in what the page keeps.
    with page.expect_download() as wait_for:
        mouse.click(*SAVE_FIT)
    assert json.loads(Path(wait_for.value.path()).read_text()) == wanted
    name, both = visit.saved()
    with zipfile.ZipFile(io.BytesIO(both)) as packed:
        assert name == "cooling.zip" and sorted(packed.namelist()) == ["cooling-fit.json", "cooling.scape"], packed.namelist()
    kept = "Object.values(localStorage).join()"
    visit.until(f"/saved[^a-z]*true/.test({kept})")
    assert "Seegrid" not in page.evaluate(kept) and "0.16998" not in page.evaluate(kept), "measurements are kept"
    page.reload()
    visit.drawn()
    mouse.click(*FIT)
    page.wait_for_timeout(1000)
    visit.picture("m8-not-open")
    visit.give(cells)
    own.wait(lambda: own.question() == wanted, "the question is gone")
    assert own.begin()["answer"] == answer["answer"], "the same question has the same answer"

    # Two parameters of which only the product is known, and a model that is wrong.
    trial = wanted["trials"][0]
    hidden = {"vary": ["R = 1 .. 100 K/W", "C = 10 .. 500 J/K", "start = 30 .. 50 degC"], "trials": [{k: trial[k] for k in ("file", "columns")}]}
    own.open({"cooling.scape": cooling, "hidden.json": json.dumps(hidden), "cell-2.csv": cells["cell-2.csv"]}, hidden)
    answer = own.begin("m9-hidden")
    own.same("cooling", cooling, cells, answer)
    assert "R and C hide each other" in answer["text"], answer["text"]
    wrong = {"vary": ["rate"], "trials": [{"file": "cell-2.csv", "columns": trial["columns"][:2]}]}
    own.open({"cooling.scape": WRONG, "wrong.json": json.dumps(wrong), "cell-2.csv": cells["cell-2.csv"]}, wrong)
    answer = own.begin("m10-wrong")
    own.same("cooling", WRONG, cells, answer)
    assert answer["patterns"] == [True], answer

    # What has two meanings is asked, and damaged files have a reason.
    page.reload()
    visit.drawn()
    visit.give({"empty.scape": b"component empty\nend\n"})
    if own.asks():
        visit.leave()
    visit.reads("component empty\nend\n".__eq__)
    count = len(own.acts("tables"))
    visit.give({"two.csv": b"t [s];x\n0;1,234\n1;2,345\n"})
    own.wait(lambda: len(own.acts("tables")) > count, "the table was not read")
    assert own.acts("tables")[-1][1]["tables"][0]["questions"][0]["choice"] == "decimal"
    page.wait_for_timeout(500)
    visit.picture("m11-asked")
    mouse.click(*COMMA)
    own.wait(lambda: json.loads(own.acts("tables")[-1][0]["action"]["question"])["trials"][0].get("reading") == {"decimal": ","}, "no answer was taken")
    assert not own.acts("tables")[-1][1]["tables"][0]["questions"]
    dice = random.Random(5)
    damaged = {"nothing.csv": b"", "noise.csv": dice.randbytes(3000), "half.csv": cells["cell-2.csv"][:-9] + b'"', "wide.csv": b"1," * 3000, "zeros.csv": bytes(500)}
    visit.give(damaged)
    own.wait(lambda: len(own.acts("tables")[-1][1].get("tables", [])) == 6, "damaged tables were not read")
    page.wait_for_timeout(500)
    visit.picture("m12-damaged")

    # Cells of a spreadsheet that somebody pastes. Then a fit that takes long: its end, and giving up.
    page.reload()
    visit.drawn()
    visit.give({"slow.scape": SLOW.encode()})
    page.wait_for_timeout(1200)
    if own.asks():
        visit.leave()
    visit.reads(SLOW.__eq__)
    # A click before the view is drawn meets nothing, and the first engine for fits takes its time.
    mouse.click(*FIT)
    own.wait(lambda: own.acts("names"), "nobody knows the names of the model")
    page.wait_for_timeout(500)
    field = {"x": 640, "y": 100, "width": 600, "height": 80}
    before = visit.shot(clip=field)
    mouse.click(*PASTE)
    own.wait(lambda: visit.shot(clip=field) != before, "there is no field for a table")
    keys.insert_text("time [s]\tx\n0\t1\n1\t0.5\n2\t0.4\n3\t0.2\n")
    visit.picture("m13-pasted")
    mouse.click(*READ_IT)
    own.wait(lambda: own.acts("tables"), "the pasted table was not read")
    slow = {"vary": ["rate = 1e3 .. 1e5 1/s"], "trials": [{"file": "pasted.csv", "columns": ["time = time", "x = x"]}]}
    own.open({"slow.json": json.dumps(slow)}, slow)
    begun = len(own.acts("begin"))
    mouse.click(*BEGIN_FIT)
    own.wait(lambda: len(own.acts("begin")) > begun, "no fit began", 240)
    page.wait_for_timeout(300)
    visit.picture("m14-goes-on")
    mouse.click(*END_FIT)
    own.wait(lambda: own.ends() or own.acts("finish"), "a fit cannot be ended", 240)
    visit.picture("m15-ended")
    count = len(own.ends())
    mouse.click(*BEGIN_FIT)
    page.wait_for_timeout(500)
    mouse.click(*END_FIT)
    mouse.click(*END_FIT)
    page.wait_for_timeout(1500)
    assert len(own.ends()) == count, "the fit was given up"
    visit.picture("m16-given-up")
    said = f", {own.compared} answers as the command line has them" if own.compared else ""
    print(f"  measurements have their parameters{said}")


# The view of radio circuits: its button, its two pages, and what is at the same places in both.
RADIO, NETWORK, SPECTRUM, COMPUTE, GIVE_UP = (920, 22), (758, 68), (848, 68), (925, 68), (1007, 68)
# The range, and the first tone.
FROM, NOISE, TONE, ADD_WAVE = (707, 94), (1118, 94), (750, 94), (1267, 94)
FIRST_PEAK, VARIABLES = (780, 120), (1285, 125)
# The marker with its table, the Smith chart and the first chart.
MARKER, SMITH = {"x": 628, "y": 115, "width": 300, "height": 165}, {"x": 630, "y": 285, "width": 315, "height": 295}
DECIBELS = (1100, 210)
LOADS_RADIO = "/run/radio.wasm"


def guide():
    """The files of docs/radio-design.md: the matching network from there, and the others as a page can read them."""
    network = (ROOT / "docs/radio-design.md").read_text().split("```scape\n")[1].split("```")[0]
    others = ROOT / "crates/rustscape-web/tests/radio"
    return {"matching": network} | {own.stem: own.read_text() for own in others.glob("*.scape")}


def command(kind, files, *more):
    """What the command line says about the first of these files, or nothing if RUSTSCAPE_COMMAND names no program."""
    program = os.environ.get("RUSTSCAPE_COMMAND")
    if not program:
        return None
    with tempfile.TemporaryDirectory() as folder:
        for name, text in files.items():
            Path(folder, f"{name}.scape").write_text(text)
        libraries = ["--library", str(ROOT / "packs/rf/models"), "--library", folder]
        first = [f"{next(iter(files))}.scape", *libraries, "--format", "json"]
        done = subprocess.run([ROOT / program, kind, *first, *more], cwd=folder, capture_output=True, text=True)
    assert done.returncode == 0, done.stderr
    return json.loads(done.stdout)


def close(own, other, room):
    """Numbers in lists that are the same but for rounding. The page and this computer may multiply and add in other orders."""
    if isinstance(own, list):
        assert len(own) == len(other), (len(own), len(other))
        for one, two in zip(own, other):
            close(one, two, room)
    elif own is None or other is None:
        assert own is other, (own, other)
    else:
        assert abs(own - other) <= room, (own, other)


class Radio:
    """The view of radio circuits, as somebody uses it."""

    def __init__(self, visit):
        self.visit, self.page = visit, visit.page
        self.mouse, self.keys = visit.page.mouse, visit.page.keyboard

    def loaded(self):
        return any(own.endswith(LOADS_RADIO) for own in self.visit.requests)

    def said(self, act):
        return [own for own in self.visit.answers("radio") if own[0]["action"]["act"] == act]

    def wait(self, act, count, seconds=120):
        """Waits for so many answers. The last one is given."""
        end = time.perf_counter() + seconds
        while len(self.said(act)) < count:
            assert time.perf_counter() < end, f"no answer to {act}"
            self.page.wait_for_timeout(50)
        return self.said(act)[count - 1]

    def click(self, place):
        self.mouse.click(*place)
        # The next picture has what the click changed.
        self.page.wait_for_timeout(250)

    def write(self, place, *texts):
        """Writes into fields, from this one on with the key Tab."""
        self.click(place)
        for number, text in enumerate(texts):
            if number:
                self.keys.press("Tab")
            self.keys.press("ControlOrMeta+a")
            self.keys.type(text) if text else self.keys.press("Backspace")
        self.page.wait_for_timeout(100)

    def compute(self, act, start=None):
        """Computes, with a click if nothing else begins it. Gives the question and the answer."""
        count = len(self.said(act)) + 1
        (start or (lambda: self.click(COMPUTE)))()
        return self.wait(act, count)

    def open(self, *places):
        """Opens the view of radio circuits or one of its pages. A busy computer draws late, and a click before that is lost."""
        # The button that gives up is there with the view, and the first field is another one on each page.
        seen = {RADIO: {"x": 970, "y": 58, "width": 74, "height": 20}, SPECTRUM: {"x": 628, "y": 84, "width": 130, "height": 20}}
        for place in places:
            self.changes(lambda: self.click(place), seen[place])

    def changes(self, act, clip):
        """Whether a picture is another one after this. It waits as long as it is the same."""
        before, end = self.visit.shot(clip=clip), time.perf_counter() + 60
        act()
        while (after := self.visit.shot(clip=clip)) == before:
            assert time.perf_counter() < end, "the picture stays as it is"
        return before, after


def same_network(files, answer, *more):
    """Compares S-parameters with the command line, and says how many numbers there were."""
    other = command("radio", files, *more)
    if not other:
        return 0
    assert answer["ports"] == other["ports"] and answer["references"] == other["references"], (answer["ports"], other["ports"])
    # Equal factors come from the powers of this computer, whose last bit can be another one.
    for one, two in zip(answer["frequencies"], other["frequencies"], strict=True):
        close(one, two, 1e-14 * two)
    for own in answer["elements"]:
        name = f"S{own['to']}{own['from']}"
        close([list(both) for both in zip(*own["values"])], other["elements"][name], 1e-11)
    if own := answer["stability"]:
        # Beside a large K, or where nothing comes back, what is left of a difference has fewer digits.
        for name, key in (("k", "k"), ("mu", "mu"), ("available", "available_gain_db"), ("stable", "stable_gain_db")):
            for one, two in zip(own[name], other[key], strict=True):
                # MAG begins where K is 1, which is a matter of the last bit for a network without losses.
                if one is not None and two is not None:
                    close(one, two, 1e-6 * max(1, abs(two)))
                else:
                    assert one is two or name == "available", (name, one, two)
    if own := answer["noise"]:
        close(own["figure"], other["noise"]["noise_figure_db"], 1e-7)
        close(own["least"], other["noise"]["least_noise_figure_db"], 1e-7)
    return sum(2 * len(own["values"][0]) for own in answer["elements"])


def radio(visit):
    """S-parameters on a Smith chart: the numbers of the command line, a marker, mistakes, and nothing loaded before."""
    page, own = visit.page, Radio(visit)
    enter(visit)
    visit.run("results")
    visit.settle()
    own.open(RADIO)
    visit.picture("r0-empty")
    assert not own.loaded() and not own.said("names"), "neither a run nor the view needs the engine for radio circuits"
    compared = 0
    files = guide()

    # The network of the guide, with the numbers that it prints.
    visit.give({"matching.scape": files["matching"].encode()})
    visit.reads(files["matching"].__eq__)
    own.write(FROM, "80MHz", "120MHz", "5")
    page.wait_for_timeout(100)
    own.keys.press("Tab")
    page.wait_for_timeout(200)
    own.keys.press("Enter")
    page.wait_for_timeout(400)
    visit.picture("r1-steps")
    own.keys.press("ArrowDown")
    own.keys.press("Enter")
    page.wait_for_timeout(300)
    own.click(NOISE)
    question, answer = own.compute("sweep")
    assert own.loaded(), "now the engine is there"
    asked = question["action"]
    assert (asked["from"], asked["to"], asked["points"], asked["decade"], asked["noise"]) == ("80MHz", "120MHz", "5", False, True), asked
    first = next(own for own in answer["elements"] if (own["to"], own["from"]) == (1, 1))
    sizes = [f"{20 * math.log10(math.hypot(*both)):.3f}" for both in zip(*first["values"])]
    assert sizes == ["-10.448", "-13.813", "-18.331", "-16.236", "-11.149"], sizes
    assert [f"{one:.3f}" for one in answer["noise"]["figure"]] == ["0.211", "0.215", "0.220", "0.227", "0.235"]
    more = ("--from", "80MHz", "--to", "120MHz", "--points", "5", "--noise")
    compared += same_network({"matching": files["matching"]}, answer, *more)
    visit.picture("r2-guide")

    # The marker follows the mouse in a chart and the keys, and is in the Smith chart too.
    own.changes(lambda: own.mouse.click(*DECIBELS), MARKER)
    here = own.changes(lambda: own.keys.press("End"), MARKER)[1]
    there = own.changes(lambda: own.keys.press("ArrowLeft"), SMITH)[1]
    own.changes(lambda: own.keys.press("ArrowRight"), SMITH)
    assert visit.shot(clip=MARKER) == here and visit.shot(clip=SMITH) != there, "one step back and forth is the same frequency"

    # A mistake in the question, and one in the text with its place.
    before = visit.last("answer")[1]
    own.write(FROM, "fast")
    answer = own.compute("sweep", lambda: own.keys.press("Enter"))[1]
    assert "must be a number such as `2.4 GHz`, not `fast`" in answer["messages"][0]["text"], (before, answer)
    visit.picture("r3-mistake")
    own.write(FROM, "1 MHz")
    wrong = files["matching"].replace("(c = C,", "(q = C,")
    line = 1 + wrong[: wrong.index("(q = C")].count("\n")
    page.mouse.click(*TEXT)
    page.keyboard.press("ControlOrMeta+a")
    page.keyboard.insert_text(wrong)
    visit.reads(wrong.__eq__)
    answer = own.compute("sweep")[1]
    assert not answer["ok"] and answer["messages"][0]["places"][0]["line"] == line, answer
    own.click(MESSAGES)
    visit.picture("r4-messages")
    own.click(FIRST_MESSAGE)
    page.keyboard.press("End")
    page.keyboard.insert_text(" % here")
    visit.reads(lambda text: text.splitlines()[line - 1].endswith("% here"))
    own.click(CURVES)

    # After a reload the question is there, and the engine only when it is asked. Without it, the page says so.
    page.context.route(f"**{LOADS_RADIO}", lambda route: route.fulfill(status=404))
    visit.settle()
    page.wait_for_timeout(1500)
    visit.requests.clear()
    page.reload()
    visit.drawn()
    own.open(RADIO)
    page.wait_for_timeout(500)
    assert not own.loaded(), "a question that was kept needs no engine yet"
    visit.picture("r5-kept")
    own.click(COMPUTE)
    visit.until("seen.heard.some((own) => own.kind === 'broken')")
    visit.picture("r5-not-loaded")
    visit.trouble[:] = [one for one in visit.trouble if "404" not in one]
    page.context.unroute(f"**{LOADS_RADIO}")

    # The examples of the package, over a range with steps of equal factors, and the transistor of the guide.
    folder = ROOT / "packs/rf/examples"
    models = {one.stem: {one.stem: one.read_text()} for one in sorted(folder.glob("*.scape"))}
    models["amplifier"] = {name: files[name] for name in ("amplifier", "fet")}
    more = ("--from", "1 MHz", "--to", "120MHz", "--per-decade", "5")
    own.write(FROM, "1 MHz")
    for _ in range(3):
        page.keyboard.press("Tab")
    page.keyboard.press("Enter")
    page.wait_for_timeout(400)
    page.keyboard.press("ArrowUp")
    page.keyboard.press("Enter")
    page.wait_for_timeout(300)
    for name, parts in models.items():
        text = parts[name]
        if name == "amplifier":
            # A file brings its own question, which is the usual one.
            visit.give({f"{one}.scape": own_text.encode() for one, own_text in parts.items()})
            visit.leave()
            visit.reads(text.__eq__)
            own.write(FROM, "1 GHz", "30 GHz", "20")
            more = ("--from", "1 GHz", "--to", "30 GHz", "--per-decade", "20")
        else:
            page.mouse.click(*TEXT)
            page.keyboard.press("ControlOrMeta+a")
            page.keyboard.insert_text(text)
            visit.reads(text.__eq__)
        question, answer = own.compute("sweep")
        assert question["action"]["decade"] and question["action"]["text"] == text, question
        assert answer["ok"], (name, answer)
        noise = ("--noise",) if question["action"]["noise"] else ()
        compared += same_network(parts, answer, *more, *noise)
        visit.picture(f"r6-{name}")
    # The same over a wide range, on both backgrounds and in small windows.
    model(visit, "packs/rf/examples/matching_network.scape")
    own.write(FROM, "1 MHz", "10 GHz", "50")
    own.compute("sweep")
    visit.picture("r7-light")
    own.click(THEME)
    visit.picture("r8-dark")
    page.set_viewport_size({"width": 1000, "height": 640})
    visit.picture("r9-small-dark")
    page.set_viewport_size({"width": 390, "height": 800})
    visit.picture("r9-telephone")
    page.set_viewport_size(SIZE)
    page.wait_for_timeout(300)
    # The diagram comes back.
    assert len(set(visit.shot(clip=DIAGRAM))) > 50
    own.changes(lambda: own.click(RADIO), LIST)
    said = f", {compared} numbers as the command line has them" if compared else ""
    print(f"  the engine for radio circuits was loaded when it was asked{said}")


def same_spectrum(files, name, answer, found, *more):
    """Compares a spectrum with the command line, and says how many lines there were."""
    other = command("periodic", files, "--show", name, *more)
    if not other:
        return 0
    wanted = other["spectra"][name]
    assert answer["unit"] == wanted["unit"] and found["tones"] == other["tones"] and found["kept"] == len(other["products"])
    lines = {tuple(own["product"]): own for own in wanted["lines"]}
    largest = max(math.hypot(*own["amplitude"]) for own in wanted["lines"])
    assert len(lines) == len(answer["lines"])
    for a, b, frequency, *amplitude in answer["lines"]:
        assert frequency == lines[a, b]["frequency"], (frequency, lines[a, b])
        close(amplitude, lines[a, b]["amplitude"], 1e-7 * largest)
    return len(lines)


def spectrum(visit):
    """Spectra of states that repeat, with one and two tones, written with the keyboard."""
    page, own = visit.page, Radio(visit)
    enter(visit)
    model(visit, "packs/rf/examples/mixer_with_a_diode.scape")
    mixer = {"mixer_with_a_diode": (ROOT / "packs/rf/examples/mixer_with_a_diode.scape").read_text()}
    own.open(RADIO, SPECTRUM)
    visit.picture("s1-empty")
    assert not own.loaded(), "the page of spectra needs nothing before it is asked"
    own.write(TONE, "2.4 GHz", "2.3 GHz", "1,16", "17")
    count = len(own.said("spectrum")) + 1
    found = own.compute("find", lambda: own.keys.press("Enter"))[1]
    asked, answer = own.wait("spectrum", count)
    assert own.loaded() and asked["action"]["name"] == "output.v", asked
    line = next(own for own in answer["lines"] if own[:2] == [1, -1])
    size = f"{math.hypot(*line[3:]):.6e} {math.degrees(math.atan2(line[4], line[3])):.2f}"
    assert (line[2], size) == (1e8, "1.259592e-02 -21.07"), (line, size)
    more = ("--tone", "2.4GHz", "--tone", "2.3GHz", "--harmonics", "1,16", "--order", "17")
    compared = same_spectrum(mixer, "output.v", answer, found, *more)
    visit.picture("s2-mixer")
    # Another variable, found by its name.
    count += 1
    own.write(VARIABLES, "diode.i")
    own.mouse.click(VARIABLES[0], VARIABLES[1] + 31)
    asked, answer = own.wait("spectrum", count)
    assert asked["action"]["name"] == "diode.i", asked
    compared += same_spectrum(mixer, "diode.i", answer, found, *more)
    # The marker goes through the lines with keys.
    own.click((880, 260))
    own.changes(lambda: own.keys.press("ArrowRight"), {"x": 628, "y": 115, "width": 420, "height": 460})
    visit.picture("s3-current")

    # Somebody who does not want to wait gives up, and the next answer comes from a new engine.
    own.write(TONE, "2.4 GHz", "2.3 GHz", "11,22", "33")
    computed = len(own.said("find"))
    # The button can be used as soon as it is drawn so.
    own.changes(lambda: own.mouse.click(*COMPUTE), {"x": 970, "y": 58, "width": 74, "height": 20})
    own.mouse.click(*GIVE_UP)
    visit.picture("s4-given-up")
    assert len(own.said("find")) == computed, "it was computed before somebody could give up"
    own.write(TONE, "2.4 GHz", "2.3 GHz", "", "")
    # The question that was given up has no answer, so the next one counts as the second.
    asked, found = own.compute("find")
    assert asked["action"]["harmonics"] == "" and len(own.said("find")) == computed + 1, asked
    assert found["kept"] == 57 and any("harmonics" in one["text"] for one in found["messages"]), found
    own.click(MESSAGES)
    visit.picture("s5-warning")
    own.click(CURVES)

    # The amplifier and the mixer of the guide have waves at their inputs.
    files = guide()
    visit.give({f"{one}.scape": files[one].encode() for one in ("amplifier", "fet")})
    visit.leave()
    visit.reads(files["amplifier"].__eq__)
    own.open(SPECTRUM)
    count = len(own.said("names")) + 1
    own.write(TONE, "2.4 GHz", "", "8", "")
    own.click(ADD_WAVE)
    assert any(own["name"] == "signal" for own in own.wait("names", count)[1]["inputs"])
    page.wait_for_timeout(500)
    visit.picture("s6-waves")
    own.write(FIRST_PEAK, "500 mV")
    count = len(own.said("spectrum")) + 1
    asked, found = own.compute("find", lambda: own.keys.press("Enter"))
    assert asked["action"]["drives"][0]["input"] == "signal", asked
    answer = own.wait("spectrum", count)[1]
    line = answer["lines"][1]
    size = f"{math.hypot(*line[3:]) / 0.5:.6f} {math.degrees(math.atan2(line[4], line[3])):.2f}"
    assert size == "1.828025 145.65", (line, size)
    more = ("--tone", "2.4GHz", "--harmonics", "8", "--drive", "signal = 0.5 at 2.4GHz")
    compared += same_spectrum({one: files[one] for one in ("amplifier", "fet")}, "output.v", answer, found, *more)
    visit.picture("s7-amplifier")

    visit.give({f"{one}.scape": files[one].encode() for one in ("mixer", "schottky")})
    visit.leave()
    visit.reads(files["mixer"].__eq__)
    own.open(SPECTRUM)
    count = len(own.said("names")) + 1
    own.write(TONE, "2.4 GHz", "2.3 GHz", "1,16", "17")
    own.click(ADD_WAVE)
    own.wait("names", count)
    page.wait_for_timeout(500)
    own.click(ADD_WAVE)
    own.write(FIRST_PEAK, "0.01", "2.4 GHz")
    own.write((FIRST_PEAK[0], FIRST_PEAK[1] + 26), "1", "2.3 GHz")
    count = len(own.said("spectrum")) + 1
    found = own.compute("find")[1]
    answer = own.wait("spectrum", count)[1]
    line = next(own for own in answer["lines"] if own[:2] == [1, -1])
    size = f"{math.hypot(*line[3:]) / 0.01:.6f} {math.degrees(math.atan2(line[4], line[3])):.2f}"
    assert size == "0.247298 -21.13", (line, size)
    more = ("--tone", "2.4GHz", "--tone", "2.3GHz", "--harmonics", "1,16", "--order", "17", "--drive", "waves = 0.01 at 2.4GHz", "--drive", "waves = 1 at 2.3GHz")
    compared += same_spectrum({one: files[one] for one in ("mixer", "schottky")}, "output.v", answer, found, *more)
    visit.picture("s8-guide")
    own.click(THEME)
    visit.picture("s9-dark")
    page.set_viewport_size({"width": 390, "height": 800})
    visit.picture("s9-telephone")
    page.set_viewport_size(SIZE)
    said = f"; {compared} lines as the command line has them" if compared else ""
    print(f"  the diode mixes 2.4 GHz and 2.3 GHz to 100 MHz{said}")


# The button with the questions, its first entry, and how far to the left they are beside an answer.
WHY, FIRST_WHY, BESIDE = (1387, 629), (1300, 659), 360
# So many of the first variables have a curve if nobody chose one.
SHOWN = 2
LOADS_WHY = "/run/why.wasm"
# It has nothing that repeats, and is long enough to be stopped.
LONG = ENDLESS.replace("1e4", "2e3")
# Many states with short steps, whose values soon need much memory.
CROWD = """component crowd
variables
x = {value = ones(100, 1), priority = priority.high};
y = {value = zeros(100, 1), priority = priority.high};
end
equations
der(x) == {2e3, '1/s'}*y;
der(y) == -{2e3, '1/s'}*x;
end
end"""
# A heater that switches itself on and off.
SWITCHED = """component heater
  inputs
    power = {100, 'W'};
  end
  variables
    T = {value = {20, 'degC'}, priority = priority.high};
  end
  variables (Event = true)
    on = 1;
  end
  events
    when edge(T > {23, 'degC'})
      on = 0;
    elsewhen edge(T < {21, 'degC'})
      on = 1;
    end
  end
  equations
    {100, 'J/K'}*der(T) == on*power - {5, 'W/K'}*(T - {290, 'K'});
  end
end
"""


class Why:
    """Questions about curves, as somebody asks them with the keys and the mouse."""

    def __init__(self, visit):
        self.visit, self.page, self.compared = visit, visit.page, 0
        self.mouse, self.keys = visit.page.mouse, visit.page.keyboard

    def loaded(self):
        return any(own.endswith(LOADS_WHY) for own in self.visit.requests)

    def ends(self):
        """The questions that have an answer, each with the answer."""
        asked, found = None, []
        for question, answer in self.visit.answers("why"):
            if question["action"]["act"] == "ask":
                asked = question["action"]
            if answer.get("done") or not answer["ok"]:
                found.append((asked, answer))
        return found

    def model(self, name, text, stop, variable):
        """Runs a model with one curve."""
        self.visit.give({f"{name}.scape": text.encode()})
        if self.visit.text() != text:
            self.visit.leave()
        self.visit.reads(text.__eq__)
        stop_after(self.visit, stop)
        # A busy computer needs more than two minutes for the longest of them.
        self.visit.run("results", seconds=360)
        self.visit.settle()
        self.show(variable)

    def show(self, variable):
        """Chooses one curve in place of the first variables, which a new model shows."""
        names = [own["name"] for own in self.visit.last("results")[0]["columns"]]
        for place, name in enumerate(names[:SHOWN]):
            if name != variable:
                self.mouse.click(FIRST_VARIABLE[0], FIRST_VARIABLE[1] + 26 * place)
        if variable not in names[:SHOWN]:
            self.mouse.click(FIRST_VARIABLE[0], FIRST_VARIABLE[1] + 26 * names.index(variable))
        self.page.wait_for_timeout(300)

    def ask(self, keys, act=None, seconds=120):
        """Asks with the keys on the curves, or in another way, and waits for the answer."""
        count = len(self.ends())
        if act:
            act()
        else:
            # The end of the time is a moment that everybody can hit.
            self.mouse.click(*CURVE)
            for own in keys:
                self.keys.press(own)
        end = time.perf_counter() + seconds
        while len(self.ends()) <= count:
            assert time.perf_counter() < end, "a question has no answer"
            self.page.wait_for_timeout(50)
        self.page.wait_for_timeout(300)
        return self.ends()[-1]

    def same(self, name, text, stop, asked, answer):
        """Compares an answer with the command line: the kinds, the order, the numbers and their bits."""
        when = ["--at", repr(asked["to"])] if asked["from"] == asked["to"] else ["--from", repr(asked["from"]), "--to", repr(asked["to"])]
        of = ["--of", asked["name"]] if asked["name"] else []
        assert answer["ok"], answer
        other = command("why", {name: text}, *of, *when, "--stop", stop)
        if not other:
            return
        for kind in {own["kind"] for own in other["reasons"]} - {"work", "variable"}:
            mine = [own for own in answer["lines"] if own["kind"] == kind]
            wanted = [own for own in other["reasons"] if own["kind"] == kind]
            assert len(mine) == len(wanted), (kind, answer, other)
            for one, two in zip(mine, wanted):
                assert one.get("value") in (None, two["value"]), (one, two)
                assert one.get("component", "") == two["component"] or kind == "condition", (one, two)
                self.compared += 1
        # Each number stands in the text of the command line, in the same order.
        rest = other["text"]
        for amount in [own["amount"] for own in answer["lines"] if own["amount"]]:
            assert amount in rest, (amount, other["text"])
            rest = rest[rest.index(amount):]


def why(visit):
    """Why a run did what it did: the mistakes of the guide, a switched model, and answers that go with their run."""
    page, own = visit.page, Why(visit)
    enter(visit)
    models = [one.split("```")[0] for one in (ROOT / "docs/why.md").read_text().split("```scape\n")[1:]]
    room, lamp, drive, tank = models
    page.mouse.click(*CURVE)
    assert not own.loaded(), "nobody asked yet"

    # A state, then the variable behind its rate, and back.
    own.model("room", room, "7200", "T")
    before = visit.shot(clip=DIAGRAM)
    asked, answer = own.ask(["End", "Enter"])
    assert own.loaded() and (asked["name"], asked["from"], asked["to"]) == ("T", 7200, 7200), asked
    own.same("room", room, "7200", asked, answer)
    visit.picture("w1-room")

    # The parts of the answer are marked. The menu of the mouse asks the same as the keys.
    own.model("lamp", lamp, "1", "supply.i")
    before = visit.shot(clip=DIAGRAM)
    asked, answer = own.ask(["End", "Enter"])
    own.same("lamp", lamp, "1", asked, answer)
    page.mouse.move(*TEXT)
    visit.picture("w2-lamp")
    assert visit.shot(clip=DIAGRAM) != before, "the parts of the answer are marked"
    page.mouse.click(*THEME)
    visit.picture("w2-lamp-dark")
    page.mouse.click(*THEME)
    page.mouse.click(*CURVE)
    page.keyboard.press("End")
    page.mouse.click(WHY[0] - BESIDE, WHY[1])
    page.wait_for_timeout(300)
    visit.picture("w3-menu")
    again = own.ask([], lambda: page.mouse.click(1060, FIRST_WHY[1]))
    assert again[1] == answer, again
    # Another model of the same text has no answers, and no marks.
    page.mouse.click(*TEXT)
    page.keyboard.press("ControlOrMeta+End" if sys.platform != "darwin" else "Meta+ArrowDown")
    page.keyboard.type("% new")
    visit.settle()
    page.wait_for_timeout(500)
    visit.picture("w4-changed")
    # A caret and a selection are not in this part.
    assert visit.shot(clip=DIAGRAM) == before, "the marks go with the answer"

    # A stretch, on both backgrounds and in a small window.
    own.model("drive", drive, "1", "w")
    asked, answer = own.ask(["Home", *["PageDown"] * 4, "Shift+End", "Enter"])
    assert (asked["from"], asked["to"]) == (0.4, 1), asked
    own.same("drive", drive, "1", asked, answer)
    visit.picture("w5-drive")
    asked, answer = own.ask(["End", "Enter"])
    own.same("drive", drive, "1", asked, answer)
    page.mouse.click(*THEME)
    visit.picture("w6-drive-dark")
    page.set_viewport_size({"width": 1000, "height": 640})
    visit.picture("w7-small-dark")
    page.set_viewport_size({"width": 390, "height": 800})
    visit.picture("w7-telephone-dark")
    page.set_viewport_size(SIZE)
    page.wait_for_timeout(300)
    page.mouse.click(*THEME)

    # What events do again and again, and what takes the steps.
    own.model("heater", SWITCHED, "200", "T")
    asked, answer = own.ask(["Home", *["PageDown"] * 2, "Shift+End", "Enter"])
    own.same("heater", SWITCHED, "200", asked, answer)
    assert any(line["kind"] == "event" for line in answer["lines"]), answer
    visit.picture("w8-heater")
    own.model("tank", tank, "2", "p")
    page.mouse.click(*CURVE)
    for key in ("Home", *["PageDown"] * 3, "Shift+End"):
        page.keyboard.press(key)
    page.mouse.click(*WHY)
    page.wait_for_timeout(300)
    asked, answer = own.ask([], lambda: page.mouse.click(FIRST_WHY[0], FIRST_WHY[1] + 26))
    assert asked["name"] is None and asked["from"] == 0.6, asked
    own.same("tank", tank, "2", asked, answer)
    visit.picture("w9-tank")

    # A run that takes long can be given up, and the next question gets an answer.
    own.model("endless", LONG, "20", "x")
    count = len(own.ends())
    page.mouse.click(*CURVE)
    page.keyboard.press("End")
    page.keyboard.press("Enter")
    parts = "seen.heard.filter((own) => own.kind === 'answer' && own.text.includes('\"done\":false')).length"
    before = page.evaluate(parts)
    visit.until(f"{parts} > {before + 3}", seconds=120)
    visit.picture("w10-works")
    page.mouse.click(1130, 658)
    page.wait_for_timeout(300)
    before = page.evaluate(parts)
    page.wait_for_timeout(1500)
    assert len(own.ends()) == count and page.evaluate(parts) == before, "the question was given up"
    visit.picture("w11-given-up")
    # It makes the whole run again, which takes a busy computer more than two minutes.
    own.ask(["Home", "ArrowRight", "Enter"], seconds=360)
    # A change over too many steps is refused before the memory of the engine is used up.
    own.model("crowd", CROWD, "2", "x(1)")
    _, answer = own.ask(["Home", "Shift+End", "Enter"], seconds=240)
    assert not answer["ok"] and answer["messages"][0]["code"] == "too-large", answer
    visit.picture("w12-too-large")
    said = f", {own.compared} reasons as the command line has them" if own.compared else ""
    print(f"  curves say why{said}")


# The view of tests: its button, those above the list, the first line of that, and the button of a project without tests.
TESTS, RUN_TESTS, FIRST_TEST, ROW = (1015, 22), (722, 68), (800, 118), 26
ADD_TEST = (690, 170)
# Ways to change the stored curves, and the answer to the question about it.
STORE, REPLACE, PUT_BACK = (672, 346), (696, 310), (680, 256)
REPLACE_THEM = (877, 287)
HEATER = """component heater
  parameters
    load = 1;
    tau = {10, 's'};
  end
  variables
    T = {value = {20, 'degC'}, priority = priority.high};
  end
  equations
    tau*der(T) == {load*80, 'K'} - (T - {20, 'degC'});
  end
end
"""
# One of two cases fails, a name is misspelt, an error comes and another one does not.
HEATED = """stop = "30 s"

[[test]]
name = "stays cool"
cases = ["light: load = 0.5", "heavy: load = 1"]
limits = [
  "max(T) <= 80 degC",
  "reaches(T, 40 degC) <= 8 s",
]

[[test]]
name = "a name"
limits = ["max(t) <= 80 degC"]

[[test]]
name = "an error comes"
set = ["moment = 1 V"]
error = "unknown-name"

[[test]]
name = "no error comes"
error = "singular"
"""
STORED = """stop = "30 s"
component = "heater"

[[test]]
name = "as before"
curves = ["T within 0.1 K and 1 ms"]
"""


class Tests:
    """The view of tests with its answers."""

    def __init__(self, visit):
        self.visit, self.page, self.compared = visit, visit.page, 0

    def acts(self, act):
        return [own for own in self.visit.answers("tests") if own[0]["action"]["act"] == act]

    def wait(self, right, why, seconds=180):
        end = time.perf_counter() + seconds
        while not right():
            assert time.perf_counter() < end, why
            self.page.wait_for_timeout(100)

    def open(self, files, count):
        """Opens a project as a zip file, and waits for the list of its tests."""
        packed = io.BytesIO()
        with zipfile.ZipFile(packed, "w") as out:
            for name, own in files.items():
                out.writestr(name, own)
        before = len(self.acts("open"))
        self.visit.give({"project.zip": packed.getvalue()})
        self.page.wait_for_timeout(1200)
        if Fit(self.visit).asks():
            self.visit.leave()
        self.wait(lambda: len(self.acts("open")) > before, "the tests were not read")
        found = self.acts("open")[-1][1]
        assert found["ok"] and sum(max(1, len(test["cases"])) for own in found["files"] for test in own["tests"]) == count, found
        self.page.wait_for_timeout(300)
        return found

    def run(self, count, press=lambda own: own.page.mouse.click(*RUN_TESTS)):
        """Runs tests, and gives their answers."""
        before = len(self.acts("run"))
        press(self)
        self.wait(lambda: len(self.acts("run")) >= before + count, "not all tests ran")
        self.page.wait_for_timeout(300)
        return [own[1] for own in self.acts("run")[before:]]

    def same(self, files, listed, runs):
        """Compares the answers with the command line, whose numbers have the same bits."""
        command = os.environ.get("RUSTSCAPE_COMMAND")
        if not command:
            return
        with tempfile.TemporaryDirectory() as folder:
            for name, own in files.items():
                Path(folder, name).parent.mkdir(parents=True, exist_ok=True)
                Path(folder, name).write_text(own)
            names = sorted(own for own in files if own.endswith(".test.toml"))
            both = [subprocess.run([ROOT / command, "test", *names, "--format", form], cwd=folder, capture_output=True, text=True).stdout for form in ("text", "json")]
        left, own = iter(runs), ""
        for file in listed["files"]:
            count = sum(max(1, len(test["cases"])) for test in file["tests"])
            own += "".join(next(left)["text"] for _ in range(count)) + file["text"]
        assert both[0].startswith(own + "\n"), (both[0], own)
        numbers = lambda all_: [[check.get(name) for name in ("value", "time", "lower", "upper")] for run in all_ for check in run["checks"]]
        wanted = [run for file in json.loads(both[1])["files"] for run in file["tests"]]
        assert numbers(runs) == numbers(wanted), (numbers(runs), numbers(wanted))
        self.compared += len(runs)

    def press_row(self, number):
        self.page.mouse.click(FIRST_TEST[0], FIRST_TEST[1] + ROW * number)
        self.page.wait_for_timeout(300)


def model_tests(visit):
    """Shows and runs the tests of projects, with what the command says about the same files."""
    page, own = visit.page, Tests(visit)
    mouse, keys = page.mouse, page.keyboard
    loaded = lambda: any(one.endswith(LOADS_WHY) for one in visit.requests)

    # A model without tests gets a first one, which it passes.
    enter(visit)
    visit.settle()
    mouse.click(*TESTS)
    page.wait_for_timeout(500)
    visit.picture("tests1-empty")
    assert not loaded(), "nobody needs the engine for tests yet"
    answer = own.run(1, lambda _: mouse.click(*ADD_TEST))
    assert answer[0]["status"] == "passed" and "max(rotor.w)" in own.acts("first")[-1][1]["text"], (answer, own.acts("first"))
    visit.picture("tests2-first")

    # All kinds of tests, a model with water, and a damaged file.
    buoy = (ROOT / "docs/examples/mechanisms/buoy.scape").read_text()
    floats = 'stop = "2 s"\n[[test]]\nname = "gives power"\nlimits = ["max(wake.power) <= 200 kW"]\n'
    files = {"heater.scape": HEATER, "buoy.scape": buoy, "heater.test.toml": HEATED, "buoy.test.toml": floats, "damaged.test.toml": "stop = = 1\n"}
    listed = own.open(files, 6)
    visit.picture("tests3-listed")
    runs = own.run(6)
    assert [one["status"] for one in runs] == ["passed", "passed", "failed", "broken", "passed", "failed"], runs
    own.same(files, listed, runs)
    visit.picture("tests4-report")
    own.press_row(5)
    own.wait(lambda: own.acts("curve"), "a failed test shows no curve")
    page.wait_for_timeout(300)
    visit.picture("tests5-failed")
    own.press_row(6)
    visit.picture("tests6-name")
    own.press_row(2)
    visit.picture("tests7-damaged")

    # The keys choose a test and run it.
    own.press_row(4)
    keys.press("ArrowDown")
    page.wait_for_timeout(300)
    answer = own.run(1, lambda _: keys.press("Enter"))
    assert answer[0]["status"] == "failed", answer
    mouse.click(*THEME)
    visit.picture("tests8-dark")
    page.set_viewport_size({"width": 1000, "height": 640})
    visit.picture("tests9-small-dark")
    page.set_viewport_size({"width": 390, "height": 800})
    visit.picture("tests9-telephone-dark")
    page.set_viewport_size(SIZE)
    page.wait_for_timeout(300)
    mouse.click(*THEME)

    # A curve is stored, passes with other steps, and leaves its tolerance with another model.
    files = {"heater.scape": HEATER, "heater.test.toml": STORED}
    stored = "heater.test/as-before.csv"
    listed = own.open(files, 1)
    assert own.run(1)[0]["status"] == "broken", "there is no curve yet"
    own.press_row(1)
    visit.picture("tests10-no-curve")
    answer = own.run(1, lambda _: mouse.click(*STORE))
    assert answer[0]["status"] == "passed", answer
    first = own.acts("update")[-1][1]
    assert first["path"] == stored, first
    files[stored] = first["content"]
    files["heater.test.toml"] = STORED.replace('stop = "30 s"', 'stop = "30 s"\nmax-step = "70 ms"')
    listed = own.open(files, 1)
    answer = own.run(1)
    assert answer[0]["status"] == "passed", answer
    own.same(files, listed, answer)
    files["heater.scape"] = HEATER.replace("load*80", "load*81")
    listed = own.open(files, 1)
    answer = own.run(1)
    assert answer[0]["status"] == "failed", answer
    own.same(files, listed, answer)
    count = len(own.acts("curve"))
    own.press_row(1)
    own.wait(lambda: len(own.acts("curve")) > count, "a stored curve is not shown")
    curve = own.acts("curve")[-1][1]
    assert curve["stored"] and curve["first"][0] < curve["largest"][0] and curve["near"][0] == 0.1, curve
    page.wait_for_timeout(300)
    visit.picture("tests11-left")

    # It changes only after a question, and one press brings the old one back.
    count = len(own.acts("update"))
    mouse.click(*REPLACE)
    page.wait_for_timeout(500)
    visit.picture("tests12-asks")
    assert len(own.acts("update")) == count, "nothing changes without an answer"
    answer = own.run(1, lambda _: mouse.click(*REPLACE_THEM))
    assert answer[0]["status"] == "passed" and own.acts("update")[-1][1]["content"] != first["content"], answer
    visit.picture("tests13-replaced")
    answer = own.run(1, lambda _: mouse.click(*PUT_BACK))
    assert answer[0]["status"] == "failed", answer
    visit.picture("tests14-back")

    # The project keeps its tests in a file and in the browser. A link says that it does not.
    name, packed = visit.saved()
    with zipfile.ZipFile(io.BytesIO(packed)) as both:
        assert {one: both.read(one).decode() for one in both.namelist()} == files, both.namelist()
    visit.until("editorPage.safe")
    page.reload()
    visit.drawn()
    mouse.click(*TESTS)
    own.wait(lambda: own.acts("open"), "the tests are gone after a reload")
    page.wait_for_timeout(300)
    answer = own.run(1)
    assert answer[0]["status"] == "failed", answer
    visit.menu(FILE, LINK)
    visit.picture("tests15-link")
    plan = page.evaluate("location.hash")
    assert plan.startswith("#m="), plan

    # Many tests: the page draws while they run, and the list has all of them.
    one = '[[test]]\nname = "number {0}"\nset = ["load = 0.{0:03}"]\nlimits = ["max(T) <= 30 degC"]\n'
    files = {"heater.scape": HEATER, "heater.test.toml": 'stop = "30 s"\n' + "".join(one.format(k) for k in range(200))}
    listed = own.open(files, 200)
    page.evaluate("() => { seen.gaps = []; let old = performance.now(); const next = () => { const now = performance.now(); seen.gaps.push(now - old); old = now; requestAnimationFrame(next); }; requestAnimationFrame(next); }")
    # The page counts by itself, since long answers to this program would hold it up.
    ended = "seen.heard.filter((own) => own.kind === 'answer' && own.text.includes('\"checks\"')).length"
    before, count = page.evaluate(ended), len(own.acts("run"))
    page.evaluate("seen.gaps = []")
    mouse.click(*RUN_TESTS)
    visit.until(f"{ended} >= {before + 200}", seconds=300)
    answer = [one[1] for one in own.acts("run")[count:]]
    longest = max(page.evaluate("seen.gaps"))
    own.same(files, listed, answer)
    visit.picture("tests16-many")
    assert longest < 3000, f"the page stood still for {longest:.0f} ms"

    # A test that takes long can be ended, and the next one runs.
    long = 'stop = "1e6 s"\n[[test]]\nname = "long"\nlimits = ["max(x) <= 2"]\n'
    own.open({"endless.scape": ENDLESS, "endless.test.toml": long}, 1)
    asked = "seen.said.filter((own) => own.do === 'ask' && own.request.includes('\"act\":\"run\"')).length"
    before, count = page.evaluate(asked), len(own.acts("run"))
    mouse.click(*RUN_TESTS)
    visit.until(f"{asked} > {before}")
    page.wait_for_timeout(700)
    visit.picture("tests17-goes-on")
    mouse.click(*RUN_TESTS)
    page.wait_for_timeout(700)
    visit.picture("tests18-ended")
    assert len(own.acts("run")) == count, "the run was ended"
    own.open({"heater.scape": HEATER, "heater.test.toml": HEATED}, 5)
    assert len(own.run(5)) == 5

    said = f", {own.compared} results as the command line has them" if own.compared else ""
    print(f"  tests of models run{said}, and the longest pause of the page was {longest:.0f} ms")


def why_touched(visit):
    """The same with a finger, in a page that has no mouse."""
    page = visit.page.context.browser.new_context(viewport=SIZE, has_touch=True).new_page()
    visit.page.context.close()
    visit.page = page
    page.context.on("request", lambda own: visit.requests.append(own.url))
    page.on("console", visit.hear)
    page.on("pageerror", lambda own: visit.trouble.append(f"error: {own}"))
    own = Why(visit)
    enter(visit)
    page.touchscreen.tap(*RUN)
    visit.until("seen.heard.some((own) => own.kind === 'results')")
    visit.settle()
    page.touchscreen.tap(*CURVE)
    page.wait_for_timeout(300)
    visit.picture("t1-chosen")
    page.touchscreen.tap(*WHY)
    page.wait_for_timeout(400)
    visit.picture("t2-menu")
    asked, answer = own.ask([], lambda: page.touchscreen.tap(*FIRST_WHY))
    assert answer["ok"] and asked["from"] == asked["to"], (asked, answer)
    visit.picture("t3-answer")
    print("  a finger asks why")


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
    page.click("#actions button")
    visit.until("document.querySelector('#title').textContent === 'The editor did not load'")
    page.unroute("**/editor_bg.wasm")
    page.click("#actions button")
    page.wait_for_selector("#cover", state="hidden", timeout=60_000)
    if visit.lose():
        page.wait_for_selector("#cover", timeout=5000)
        visit.picture("lost")
    visit.trouble.clear()


def main():
    folder = Path(sys.argv[1] if len(sys.argv) > 1 else tempfile.mkdtemp())
    folder.mkdir(parents=True, exist_ok=True)
    first = (ROOT / "docs/examples/motor.scape").read_text()
    address, wrong = serve(), 0
    with sync_playwright() as playwright:
        for name in sys.argv[2:] or ["chromium", "webgpu", "firefox", "webkit"]:
            browser = launch(playwright, name)
            print(f"{name} {browser.version}")
            works = (loading, replaced, parts, files, storage, link, cad, robot, design, fit, radio, spectrum, why, why_touched, model_tests, runs, motion, water, sea, sea_page, live, build, fields, lambda own: help_with_text(own, first), lambda own: check(own, first), without_graphics, with_failures)
            wanted = os.environ.get("CHECKS", "").split()
            for work in works:
                if wanted and work.__name__ not in wanted:
                    continue
                visit = Visit(browser, address, folder, name)
                try:
                    work(visit)
                except Exception as problem:  # noqa: BLE001 - the other browsers are checked too
                    visit.picture("failed")
                    print(f"  FAILED: {type(problem).__name__}: {problem}")
                    wrong += 1
                # The server sees names of files and nothing else.
                known = lambda way: (SITE / way.lstrip("/")).exists() or way in ("/favicon.ico", "/editor/editor_bg.wasm")
                for own in [own for own in Quiet.asked if own[0] != "GET" or own[2] or not known(own[1]) or "#" in (own[3] or "")]:
                    print(f"  this request says something: {own}")
                    wrong += 1
                Quiet.asked.clear()
                foreign = [own for own in visit.requests if not own.startswith((address, "data:", "blob:"))]
                if work not in (radio, spectrum) and any(own.endswith(LOADS_RADIO) for own in visit.requests):
                    print("  the engine for radio circuits was loaded, and nobody asked about one")
                    wrong += 1
                if work not in (why, why_touched, model_tests) and any(own.endswith(LOADS_WHY) for own in visit.requests):
                    print("  the engine for explanations was loaded, and nobody asked for one")
                    wrong += 1
                if work is not fit and any(own.endswith(LOADS_FIT) for own in visit.requests):
                    print("  the engine for fits was loaded, and nobody asked for one")
                    wrong += 1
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
