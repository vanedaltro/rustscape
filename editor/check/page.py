"""Opens the model editor in browsers and uses it as a visitor does.

Needs `cargo xtask site editor` and Playwright with the browsers:
python editor/check/page.py [FOLDER [BROWSER ...]], where FOLDER gets pictures
and BROWSER is chromium, webgpu (Chromium with it), firefox or webkit.
"""

import functools
import http.server
import json
import sys
import tempfile
import threading
import time
from pathlib import Path

from playwright.sync_api import sync_playwright

SITE = Path(__file__).resolve().parents[2] / "target/editor-site"
SIZE = {"width": 1440, "height": 900}
# Where things are in a window of this size.
RUN, STOP, STOP_AFTER, THEME = (126, 22), (191, 22), (345, 22), (1416, 22)
TEXT, WINDING, EMPTY, WIRE = (300, 300), (1103, 150), (860, 440), (1165, 326)
COMPONENT, FIRST_COMPONENT = (808, 63), (900, 170)
CURVES, MESSAGES, FIRST_VARIABLE, FIRST_MESSAGE = (28, 600), (90, 600), (17, 629), (300, 645)
DIAGRAM = {"x": 772, "y": 85, "width": 660, "height": 470}
REPLACEMENT, REPLACE_ALL = (170, 90), (451, 90)
# In the menu for line 25, when that is the last one that can be seen.
SECOND_PROPOSAL = (460, 563)
# The first letter of the text, and the size of letters.
LETTERS, WIDE, HIGH = (36, 64), 7.8, 20

# Notes which graphics are used and what the page and its workers say to each other.
SPY = """
globalThis.seen = {graphics: [], said: [], heard: []};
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
        """Waits until every question about the text has its answer."""
        self.page.wait_for_timeout(450)
        self.until("seen.said.filter((own) => own.do === 'ask').length === seen.heard.filter((own) => own.kind === 'answer').length")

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
        for _ in range(line - 1):
            keys.press("ArrowDown")
        for _ in range(column - 1):
            keys.press("ArrowRight")
        for _ in range(letters):
            keys.press("Shift+ArrowRight")
        keys.type(text)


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
            for work in (lambda own: help_with_text(own, first), lambda own: check(own, first), without_graphics, with_failures):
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
