"""Opens the page that runs models in a browser and uses it as a visitor does.

Needs `cargo xtask site`, a debug build of the command line and Playwright with
Chromium: python site/check/page.py [FOLDER], where FOLDER gets pictures.
"""

import csv
import functools
import http.server
import io
import re
import subprocess
import sys
import tempfile
import threading
from pathlib import Path

from playwright.sync_api import TimeoutError, sync_playwright

ROOT = Path(__file__).resolve().parents[2]
SITE = ROOT / "target/site"
COMMAND = ROOT / "target/debug/rustscape"
RTOL, ATOL = 1e-6, 1e-9
# Examples of all fields that end quickly, also with the command line.
EXAMPLES = [
    "docs/examples/motor", "electrical/three_phase_loads", "electrical/examples/motor_drive",
    "translational/mass_on_a_spring", "driveline/examples/closing_clutch", "mechanisms/hoist",
    "mechanisms/lift", "thermal/heated_room", "thermal_liquid/cooling_loop",
    "isothermal_liquid/hydraulic_press", "battery/examples/half_discharged",
    "energy/examples/small_wind_turbine", "signal/position_control",
]
ENDLESS = """component endless
  variables
    x = {value = 1, priority = priority.high};
    y = {value = 0, priority = priority.high};
  end
  equations
    der(x) == {1e4, '1/s'}*y;
    der(y) == -{1e4, '1/s'}*x;
  end
end
"""
WRONG = "component wrong\n  variables\n    x = {1, 'm'};\n  end\n  equations\n    x == {2, 's'};\n  end\nend\n"


class Server(http.server.ThreadingHTTPServer):
    def handle_error(self, request, client_address):
        """Visitors may leave before a file has arrived."""


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass


def serve():
    server = Server(("127.0.0.1", 0), functools.partial(Quiet, directory=str(SITE)))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return f"http://127.0.0.1:{server.server_port}/"


def table(text):
    names, *rows = csv.reader(io.StringIO(text))
    return names, rows


def distance(ours, theirs):
    """The largest difference, in parts of what the tolerance allows."""
    if ours[0] != theirs[0] or len(ours[1]) != len(theirs[1]):
        return float("inf")
    worst = 0.0
    for a, b in zip(zip(*ours[1]), zip(*theirs[1])):
        try:
            a, b = [float(x) for x in a], [float(x) for x in b]
        except ValueError:
            # The modes of a chart have names.
            if a != b:
                return float("inf")
            continue
        size = max(map(abs, b))
        worst = max(worst, max(abs(x - y) for x, y in zip(a, b)) / (RTOL * size + ATOL))
    return worst


class Page:
    def __init__(self, browser, address, **options):
        self.context = browser.new_context(accept_downloads=True, **options)
        self.page = self.context.new_page()
        self.problems, self.asked, self.address = [], [], address
        self.page.on("pageerror", lambda own: self.problems.append(str(own)))
        self.page.on("console", lambda own: own.type == "error" and self.problems.append(own.text))
        # Also what the worker asks for.
        self.context.on("request", lambda own: self.asked.append(own.url))

    def open(self, place="run/"):
        self.page.goto(self.address + place)
        self.page.wait_for_selector("#examples option", state="attached")
        self.page.evaluate("document.querySelector('details').open = true")
        self.page.wait_for_timeout(200)
        return self

    def run(self, limit=70):
        self.page.click("#run")
        self.page.wait_for_selector("#run:enabled", timeout=limit * 1000)
        return self.page.inner_text("#state")

    def write(self, text, stop):
        self.page.fill("#text", text)
        self.page.fill("#stop", stop)


def check(good, text):
    print(("ok     " if good else "WRONG  ") + text, flush=True)
    check.failed += not good


check.failed = 0


def examples(page):
    texts = page.evaluate("fetch('examples.json').then((own) => own.json())")
    known = [own for group in texts["groups"] for own in group["examples"] if "files" not in own]
    for name in EXAMPLES:
        k = next(k for k, own in enumerate(known) if name in own["path"])
        page.select_option("#examples", str(k))
        yield known[k]["path"], page.input_value("#stop")


def results(own):
    page = own.page
    for path, stop in examples(page):
        # Both record at the same moments, since the steps of the solver may differ.
        every = f"{seconds(stop) / 50!r} s"
        page.fill("#every", every)
        state = own.run()
        if not state.startswith("Done"):
            check(False, f"{path}: {state}")
            continue
        with page.expect_download() as file:
            page.click("#csv")
        ours = table(Path(file.value.path()).read_text())
        with tempfile.TemporaryDirectory() as folder:
            target = Path(folder) / "run.csv"
            command = [COMMAND, "run", path, "--stop", stop, "--interval", every, "--energy", "-o", target]
            subprocess.run(command, cwd=ROOT, check=True, capture_output=True)
            worst = distance(ours, table(target.read_text()))
        size = f"{len(ours[1])} rows of {len(ours[0])}"
        check(worst <= 1, f"{path}: {size}, {worst:.1e} of the tolerance")


def seconds(text):
    number, _, unit = text.partition(" ")
    return float(number) * {"": 1, "s": 1, "ms": 1e-3, "us": 1e-6, "min": 60, "hr": 3600}[unit]


def limits(own):
    page = own.page
    drawn = page.evaluate("['shown', 'text'].map((id) => getComputedStyle(document.getElementById(id)).fontVariantLigatures)")
    check(drawn == ["none", "none"], f"signs such as == are not joined: {drawn}")
    own.write(WRONG, "1 s")
    page.wait_for_selector("#found li")
    text = page.inner_text("#found")
    check("line 6" in text, f"a mistake is shown while writing: {text!r}")
    check(page.inner_text("#lines b") == "6", "its line is marked")
    page.click("#found button")
    at = page.evaluate("document.getElementById('text').selectionStart")
    check(WRONG[:at].count("\n") == 5, "its message leads to the line")
    check("mistakes" in own.run(), "it does not run")

    own.write(ENDLESS, "1e6 s")
    page.click("#run")
    page.wait_for_timeout(3000)
    page.click("#halt")
    page.wait_for_selector("#run:enabled", timeout=5000)
    state = page.inner_text("#state")
    check("You stopped" in state and "moments" in state, f"Stop works: {state}")
    page.check("#variables input >> nth=1")
    check(page.locator(".chart .curve").count() > 0, "with the curves up to then")

    state = own.run(90)
    check("512 MB" in state and "moments" in state, f"the limit of the memory works: {state}")
    page.fill("#every", "1e5 s")
    state = own.run(90)
    check("after 60 seconds" in state, f"the limit of the time works: {state}")
    page.select_option("#examples", "0")
    state = own.run()
    check(state.startswith("Done"), f"the page can be used afterwards: {state}")

    # Many states with many steps, so that the memory is used up first.
    page.fill("#every", "")
    states = "\n".join(f"    x{k} = {{value = {k}, priority = priority.high}};" for k in range(300))
    rules = "\n".join(f"    der(x{k}) == {{1e4, '1/s'}}*cos({{1e4, '1/s'}}*time)*{k};" for k in range(300))
    own.write(f"component large\n  variables\n{states}\n  end\n  equations\n{rules}\n  end\nend\n", "1e6 s")
    state = own.run(90)
    check("512 MB" in state or "60 seconds" in state, f"a large model: {state}")
    page.select_option("#examples", "0")
    state = own.run()
    check(state.startswith("Done"), f"the page can be used afterwards: {state}")


def link(own, browser):
    page = own.page
    page.select_option("#examples", "0")
    page.fill("#text", page.input_value("#text").replace("{12, 'V'}", "{24, 'V'}"))
    page.click("#link")
    page.wait_for_url("**#m=*")
    other = Page(browser, own.address).open("run/" + page.url.split("/run/")[1])
    check("{24, 'V'}" in other.page.input_value("#text"), "a link holds the changed model")
    check(not any("24" in url and "#" in url or "m=" in url for url in own.asked + other.asked),
          "and no request has it")
    check(other.run().startswith("Done"), "which runs")
    other.open("run/#m=AAAA")
    check("no complete model" in other.page.inner_text("#state"), "a broken link is refused")


def keyboard(own):
    page = own.page
    own.open()
    page.keyboard.press("Tab")
    check(page.evaluate("document.activeElement.closest('nav') !== null"), "Tab begins at the top of the page")
    page.select_option("#examples", "0")
    page.focus("#text")
    page.keyboard.press("Tab")
    check(page.evaluate("document.activeElement.id") != "text", "Tab leaves the editor")
    page.keyboard.press("ControlOrMeta+Enter")
    page.wait_for_selector("#results:visible")
    page.wait_for_selector(".chart .curve")
    page.focus("#charts")
    page.keyboard.press("Home")
    page.keyboard.press("Shift+ArrowRight")
    said = page.get_attribute("#charts", "aria-valuetext")
    # From J*L*w'' + (J*R + L*D)*w' + (R*D + K^2)*w = K*V, the speed after 50 ms.
    speed = float(re.search(r"rotor.w: ([\d.]+)", said)[1])
    check(said.startswith("50 ms") and abs(speed - 170.36) < 0.1, f"arrows move the cursor: {said}")
    chart = page.locator(".chart > svg").first
    # The pointer reaches only what the window shows.
    chart.scroll_into_view_if_needed()
    box = chart.bounding_box()
    page.mouse.move(box["x"] + box["width"] / 2, box["y"] + box["height"] / 2)
    moment = page.inner_text("#moment")
    check(re.fullmatch(r"At 2\d\d(\.\d+)? ms", moment) is not None, f"so does the pointer: {moment}")
    page.focus("#tab-curves")
    for name in ("accounts", "diagram"):
        page.keyboard.press("ArrowRight")
        check(page.locator(f"#{name}").is_visible(), f"arrows open {name}")
    page.wait_for_selector(".picture img")
    check(page.evaluate("document.querySelector('.picture img').decode().then(() => true)"), "the diagram is a picture")


def visitor(own, browser):
    """What a first visitor may do that nobody planned."""
    page = own.page
    page.select_option("#examples", "0")
    page.fill("#stop", "soon")
    state = own.run()
    check("mistakes" not in state and "soon" in page.inner_text("#found"), f"a wrong time is no mistake of the model: {state}")

    own.write(ENDLESS, "1e6 s")
    page.click("#run")
    page.wait_for_timeout(1500)
    page.fill("#text", "broken")
    page.wait_for_timeout(1000)
    page.click("#halt")
    page.wait_for_selector("#run:enabled", timeout=5000)
    page.wait_for_timeout(1500)
    check("line 1" in page.inner_text("#found"), "a text that was changed during a run is checked after it")

    text = "<img src=x onerror=alert(1)><script>alert(1)</script>"
    said = []
    page.on("dialog", lambda own: (said.append(own.message), own.dismiss()))
    own.write(f"component a % {text}\n  variables\n    x = {{value = 1, priority = priority.high}};\n  end\n  equations\n"
              f"    der(x) == {{1, '1/s'}};\n    assert(x < 1.5, '{text}');\n  end\nend\n", "1 s")
    own.run()
    check(text in page.inner_text("#found") and not said and not page.locator(".work img, .work script").count(),
          "HTML in a model stays text")

    lines = "\n".join("% a line of a long model" for _ in range(4000))
    link = page.evaluate("text => import('./link.js').then((own) => own.pack({text, stop: '1 s', show: ['x']}))", lines)
    other = Page(browser, own.address).open()
    # The page is open already, so the long text replaces another one.
    other.page.evaluate("link => { setTimeout(() => { location.hash = link; }); }", "m=" + link)
    try:
        other.page.wait_for_function("() => document.getElementById('state').textContent.includes('came with')", timeout=10_000)
        check(True, "a long model opens at once")
    except TimeoutError:
        check(False, "a long model opens at once")
        return
    other.page.click("#link")
    other.page.wait_for_timeout(500)
    kept = other.page.evaluate("import('./link.js').then((own) => own.unpack(location.hash.slice(3))).then((own) => own.show)")
    check(kept == ["x"], f"a link that is copied before a run keeps its curves: {kept}")

    other = Page(browser, own.address).open()
    other.context.set_offline(True)
    state = other.run()
    check("could not be loaded" in state and "ended" not in state, f"without a connection: {state}")
    other.context.set_offline(False)
    check(other.run().startswith("Done"), "and it works when it is back")


def motion(own):
    page = own.page
    number = page.evaluate("fetch('examples.json').then((own) => own.json()).then((own) => own.groups.flatMap((group) => group.examples).filter((own) => !own.files).findIndex((own) => own.path.endsWith('mechanisms/arm.scape')))")
    page.select_option("#examples", str(number))
    own.run()
    page.click("#tab-motion")
    frame = page.frame_locator("iframe")
    frame.locator("#play").wait_for()
    check(not frame.locator("#problem").is_visible(), "a mechanism is shown in motion")


def place(page, ending):
    """Where an example is in the list."""
    known = page.evaluate("fetch('examples.json').then((own) => own.json())")
    known = [own["path"] for group in known["groups"] for own in group["examples"] if "files" not in own]
    return next(str(k) for k, own in enumerate(known) if own.endswith(ending))


def download(page):
    """The results as a file."""
    with page.expect_download() as file:
        page.click("#csv")
    return Path(file.value.path()).read_text()


# A tetrahedron in the format of STL, and a model that needs it, a package and water.
SOLID = "solid s\n" + "".join(
    "facet normal 0 0 0\nouter loop\n" + "".join(f"vertex {x} {y} {z}\n" for x, y, z in side) + "endloop\nendfacet\n"
    for side in (((0, 0, 0), (0, 1, 0), (1, 0, 0)), ((0, 0, 0), (1, 0, 0), (0, 0, 1)),
                 ((0, 0, 0), (0, 0, 1), (0, 1, 0)), ((1, 0, 0), (0, 1, 0), (0, 0, 1)))) + "endsolid s\n"
FLOAT = """mechanism float
  bodies
    ball = mesh('float.stl', {1, 'm'}, density = {1000, 'kg/m^3'});
  end
  joints
    heave = prismatic(ground, ball, [0 0 1]);
  end
  contacts
    water = added_mass(ball, mass = {[0 0 0; 0 0 0; 0 0 100], 'kg'});
  end
end
"""
USES = """component uses
  components
    body = float;
    pack = battery.packs.module(series = 2, parallel = 1);
    ground = foundation.electrical.elements.reference;
  end
  connections
    connect(pack.n, ground.V);
  end
end
"""
# Asks a worker as the model editor does, and gives its last answer.
ASK = """async ({ text, files, solid }) => {
  const own = new Worker(new URL('worker.js', location), { type: 'module' }), heard = [];
  own.postMessage({ do: 'file', path: 'float.stl', bytes: new TextEncoder().encode(solid) });
  own.postMessage({ do: 'run', plan: { text, files, stop: '1 s' }, memory: 2 ** 28 });
  return new Promise((done) => { own.onmessage = ({ data }) => {
    heard.push(data.kind);
    if (!['results', 'failed', 'broken'].includes(data.kind)) return;
    own.terminate();
    done({ heard, text: data.text, messages: data.messages, columns: data.columns?.map((one) => [one.name, one.last]) });
  }; });
}"""


def water(browser, address):
    """A model with a body in water loads the larger engine by itself."""
    own = Page(browser, address).open()
    page = own.page
    larger = lambda: any("analyses.wasm" in url for url in own.asked)
    check(own.run().startswith("Done") and not larger(), "a model without water needs only the usual engine")
    page.evaluate("""() => { window.states = []; const own = document.getElementById('state');
      new MutationObserver(() => states.push(own.textContent)).observe(own, { childList: true, characterData: true, subtree: true }); }""")
    own.context.route("**/analyses.wasm", lambda route: route.fulfill(status=404))
    page.select_option("#examples", place(page, "mechanisms/buoy.scape"))
    state = own.run()
    check("need a larger engine" in state and "could not be loaded" in state, f"a larger engine that is not there: {state}")
    page.select_option("#examples", place(page, "mechanisms/arm.scape"))
    state = own.run()
    check(state.startswith("Done"), f"after that, a model without water still runs: {state}")
    page.select_option("#examples", place(page, "mechanisms/buoy.scape"))
    own.context.unroute("**/analyses.wasm")
    state = own.run()
    check(state.startswith("Done") and larger(), f"a body in water runs with it: {state}")
    said = page.evaluate("states")
    check(any(one.startswith("Loading a larger engine") for one in said), "and the page says so while it loads")
    page.click("#link")
    page.wait_for_url("**#m=*")
    other = Page(browser, address).open("run/" + page.url.split("/run/")[1])
    state = other.run()
    check(state.startswith("Done") and not other.problems, f"a link to it runs too: {state}")

    answer = page.evaluate(ASK, {"text": USES, "files": {"float.scape": FLOAT}, "solid": SOLID})
    # It falls with its own mass and that of the water: 1/6 of a tonne, and 100 kg.
    fell = dict(answer.get("columns") or []).get("body.heave.v")
    right = fell is not None and abs(fell + 9.80665 * (1000 / 6) / (1000 / 6 + 100)) < 1e-5
    check("larger" in answer["heard"] and right, f"the larger engine gets files and packages too: {answer['heard']} {answer.get('messages')} {fell}")

    # The text is changed below the results of a run, which stay.
    page.select_option("#examples", place(page, "mechanisms/buoy.scape"))
    text = page.input_value("#text")
    last = Page(browser, address).open()
    page = last.page
    last.run()
    before = download(page)
    with page.expect_response("**/analyses.wasm"):
        page.fill("#text", text)
    check(download(page) == before and before.startswith("time"), "results stay when the text needs a larger engine")
    page.locator("#variables input:not(:checked)").first.check()
    page.click("#tab-diagram")
    page.wait_for_selector("#diagram img, #diagram p:not(:text('One moment'))")
    check(page.locator("#diagram img").count() == 1 and not last.problems, f"also their diagram {last.problems}")
    check(last.run().startswith("Done"), "and the new text runs")


def widths(browser, address, folder):
    for name, width, scheme in (("wide", 1280, "light"), ("wide-dark", 1280, "dark"), ("phone", 390, "light"),
                                ("phone-dark", 390, "dark"), ("narrow", 360, "light")):
        own = Page(browser, address, viewport={"width": width, "height": 850}, color_scheme=scheme).open()
        own.run()
        for part in ("curves", "accounts", "diagram"):
            own.page.click(f"#tab-{part}")
            own.page.wait_for_timeout(300)
            wide = own.page.evaluate("document.documentElement.scrollWidth")
            check(wide <= width, f"{part} fits {width} pixels, {scheme}")
            if folder:
                own.page.screenshot(path=Path(folder) / f"{name}-{part}.png", full_page=True)
        check(not own.problems, f"no problems {own.problems}")


def main():
    folder = sys.argv[1] if len(sys.argv) > 1 else None
    address = serve()
    with sync_playwright() as play:
        browser = play.chromium.launch()
        own = Page(browser, address).open()
        check(not any("engine.wasm" in url for url in own.asked), "the engine is loaded only for a run")
        results(own)
        keyboard(own)
        motion(own)
        water(browser, address)
        link(own, browser)
        visitor(own, browser)
        limits(own)
        widths(browser, address, folder)
        check(not own.problems, f"no problems {own.problems}")
        # The page for the motion lies in the page itself.
        others = [url for url in own.asked if not url.startswith((address, "blob:", "data:", "about:"))]
        check(any("engine.wasm" in url for url in own.asked), "requests of the worker were recorded")
        check(not others, f"{len(own.asked)} requests, none to another host {others}")
        browser.close()
    sys.exit(1 if check.failed else 0)


if __name__ == "__main__":
    main()
