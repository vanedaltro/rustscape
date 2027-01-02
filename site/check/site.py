"""Opens all pages of the site in a browser and uses them as a visitor does.

Needs `cargo xtask site` and Playwright with Chromium:
python site/check/site.py [--all] [FOLDER], where FOLDER gets pictures. With
`--all`, every example of the documentation runs, not only some, and the model
editor has to be there. editor/check/page.py uses that one more closely.
"""

import re
import sys
import time
from pathlib import Path

from playwright.sync_api import TimeoutError, sync_playwright

from page import SITE, Page, check, serve

# What the narrowest telephones show.
NARROW = {"width": 360, "height": 740}
# Pages of each kind, for the pictures and the closer look.
KINDS = ["", "docs/", "docs/tutorial/", "docs/architecture.html", "docs/language/reference.html",
         "docs/library/electrical.html", "docs/packs/battery/", "gallery/", "gallery/refrigerator/",
         "gallery/network/", "mechanisms/", "mechanisms/arm/", "tour/", "run/", "pt-br/", "es/tour/", "pt-br/run/", "docs/model-editor.html"]
# Files that only the model editor needs.
EDITOR = ("/editor/editor.js", "/editor/editor_bg.wasm")
# Notes what the workers of a page say.
HEAR = """
globalThis.heard = [];
globalThis.Worker = class extends Worker {
  constructor(...all) {
    super(...all);
    this.addEventListener('message', ({ data }) => heard.push({ ...data, values: undefined }));
  }
};
"""
# The folders of other languages than English.
LANGUAGES = {"pt-br": "pt-BR", "es": "es"}
# A run here should take no longer than visitors wait.
LONGEST = 30


def addresses():
    """All pages, without those that others show in a frame."""
    for file in sorted(SITE.rglob("*.html")):
        if file.name != "motion.html":
            yield file.relative_to(SITE).as_posix().removesuffix("index.html")


def every_page(own):
    page, wide, silent = own.page, [], []
    pages = list(addresses())
    for place in pages:
        before = len(own.problems)
        page.goto(own.address + place)
        page.wait_for_load_state("networkidle")
        # Pictures and links below the window load when they come near.
        page.evaluate("scrollTo(0, document.body.scrollHeight)")
        if page.evaluate("document.documentElement.scrollWidth") > NARROW["width"]:
            wide.append(place)
        # A page has a language, a title, one main heading and one main part, and
        # each picture has a text.
        good = page.evaluate("""(lang) => document.documentElement.lang === lang && document.title &&
            document.querySelectorAll('h1').length === 1 && document.querySelectorAll('main').length === 1 &&
            ![...document.images].some((own) => !own.alt || (own.complete && !own.naturalWidth)) &&
            ![...document.querySelectorAll('a, button')].some((own) => !own.textContent.trim() && !own.ariaLabel)""",
            LANGUAGES.get(place.split("/")[0], "en"))
        if not good:
            silent.append(place)
        if own.problems[before:]:
            check(False, f"{place}: {own.problems[before:]}")
    check(len(pages) > 100, f"{len(pages)} pages were opened")
    check(not wide, f"all fit {NARROW['width']} pixels {wide}")
    check(not silent, f"all have a title, a heading and texts for pictures {silent}")


def search(own):
    page = own.page
    page.goto(own.address + "docs/language/verilog-a.html")
    check(not any("index.json" in url for url in own.asked), "the index is loaded only for a search")
    page.keyboard.press("/")
    page.keyboard.type("foundation.thermal conduction")
    page.wait_for_selector("#site-found a")
    first = page.locator("#site-found a").first
    check("docs/library/thermal.html#" in first.get_attribute("href"), f"a search finds a part: {first.inner_text()[:60]!r}")
    page.keyboard.press("ArrowDown")
    page.keyboard.press("Enter")
    page.wait_for_url("**/thermal.html#*")
    check(page.evaluate("document.querySelector(location.hash.replace(/[.]/g, '\\\\.')) !== null"),
          f"and the keyboard opens it: {page.url.rsplit('/', 1)[1]}")
    for word, place in (("resistor", "docs/library/electrical.html"), ("netlist", "docs/spice.html"), ("--interval", "docs/tutorial/"),
                        ("capacitors", "docs/library/electrical.html#elementscapacitor"), ("how do I install", "docs/")):
        page.fill("#site-find", word)
        page.wait_for_function("word => document.querySelector('#site-found mark')?.textContent.toLowerCase().includes(word)",
                               arg=word.split()[-1].removesuffix("s"))
        links = page.locator("#site-found a").evaluate_all("own => own.map((one) => one.getAttribute('href'))")
        check(any(place in link for link in links[:5]), f"{word} is found in {links[0].split('/', 3)[3]}")
    page.fill("#site-find", "<img src=x onerror=alert(1)>")
    page.wait_for_function("() => document.querySelector('#site-found p')?.textContent.startsWith('Nothing')")
    check(page.locator("#site-found img").count() == 0, "a search for HTML finds nothing and makes nothing")
    page.keyboard.press("Escape")
    check(page.locator("#site-found").is_hidden(), "Escape closes the results")


def keyboard(own):
    page = own.page
    page.goto(own.address + "docs/library/thermal.html")
    page.keyboard.press("Tab")
    check(page.evaluate("document.activeElement.className") == "skip", "the first Tab offers to skip the navigation")
    page.keyboard.press("Enter")
    check(page.evaluate("document.activeElement.id") == "content", "which goes to the text")
    seen = page.evaluate("""() => [...document.querySelectorAll('.wide, pre')].filter((own) =>
        own.scrollWidth > own.clientWidth + 1).every((own) => own.tabIndex === 0)""")
    check(seen, "what scrolls by itself can be reached with Tab")


def run(own, place, selector, k):
    """Follows a link to the page that runs models, and runs what came with it."""
    page = own.page
    page.goto(own.address + place)
    link = page.locator(selector).nth(k)
    link.scroll_into_view_if_needed()
    page.wait_for_function("own => own.hash.startsWith('#m=')", arg=link.element_handle())
    page.goto(link.evaluate("own => own.href"))
    page.wait_for_function("() => document.getElementById('state').textContent.includes('came with')")
    start = time.monotonic()
    state = own.run()
    took = time.monotonic() - start
    charts = page.locator(".chart")
    try:
        # They follow after the last word of the engine.
        charts.first.wait_for(timeout=5000)
    except TimeoutError:
        state += " No chart."
    good = state.startswith("Done") and took < LONGEST and charts.count() > 0
    return good, f"{place} {k}: {state} ({took:.1f} s)"


def runs(own, everything):
    for place in addresses():
        parts = place.count("/")
        if place.startswith(("gallery/", "mechanisms/")) and parts == 2:
            own.page.goto(own.address + place)
            if own.page.locator("a.go[data-model]").count():
                check(*run(own, place, "a.go[data-model]", 0))
    models = []
    for place in addresses():
        count = len(re.findall(r'class="try"', (SITE / place / "index.html" if place.endswith("/") or not place
                                                else SITE / place).read_text("utf-8")))
        models += [(place, k) for k in range(count)]
    some = models if everything else models[::max(1, len(models) // 12)]
    wrong = [text for good, text in (run(own, place, "a.try", k) for place, k in some) if not good]
    check(not wrong, f"{len(some)} of {len(models)} examples of the documentation run")
    for text in wrong:
        print(f"       {text}")


def mechanisms(own):
    page = own.page
    for place in addresses():
        # It would begin to load, and complain when it is left. It has its own check.
        if place == "editor/":
            continue
        page.goto(own.address + place)
        if not page.locator("iframe").count():
            continue
        frame = page.frame_locator("iframe")
        frame.locator("#play").wait_for()
        frame.locator("#play").click()
        page.wait_for_timeout(300)
        check(not frame.locator("#problem").is_visible(), f"{place} moves")


def tour(browser, address):
    """The tour follows its results, stops when told, and has its text without a stage too."""
    own = Page(browser, address, viewport={"width": 1280, "height": 800})
    page = own.page
    page.goto(address + "tour/")
    page.locator("body[data-ready]").wait_for()
    scenes = page.evaluate("[...document.querySelectorAll('main section')].map((own) => own.dataset.scene)")
    for scene in scenes:
        page.evaluate("""(name) => { const own = document.querySelector(`[data-scene=${name}]`);
            scrollTo({ top: own.offsetTop + (own.offsetHeight - innerHeight) / 2, behavior: 'instant' }); }""", scene)
        page.wait_for_timeout(300)
    page.locator("[data-scene=house]").evaluate("(own) => scrollTo({ top: own.offsetTop, behavior: 'instant' })")
    hour = page.locator("#house-t")
    first = hour.text_content()
    check(until(page, f"document.querySelector('#house-t').textContent !== '{first}'"), "the tour moves")
    page.locator("#still").click()
    page.wait_for_timeout(1000)
    first = hour.text_content()
    page.wait_for_timeout(1000)
    check(hour.text_content() == first, f"the tour with {len(scenes)} scenes stops when told")
    check(not own.problems, f"no problems in the tour {own.problems}")
    # Without a graphics card its pictures take the time of all other checks.
    own.context.close()
    plain = Page(browser, address, viewport=NARROW)
    plain.page.add_init_script("HTMLCanvasElement.prototype.getContext = () => null")
    plain.page.goto(address + "tour/")
    plain.page.locator("body.no-stage").wait_for()
    check(plain.page.locator("#drone").is_visible(), "the tour has its text without a stage")
    plain.context.close()


def languages(own):
    """One can change the language of a page, and its script speaks it too."""
    page = own.page
    page.goto(own.address + "tour/")
    page.get_by_role("link", name="Español").click()
    check(page.url.endswith("/es/tour/"), f"the tour in Spanish is {page.url}")
    page.locator("body[data-ready]").wait_for()
    check(page.locator("#still").text_content() == "Detener el movimiento", "its button is in Spanish")
    page.goto(own.address + "pt-br/")
    page.locator("#plot text").first.wait_for()
    check("Velocidade" in page.locator("#plot").text_content(), "the curves of the first page are in Portuguese")
    page.goto(own.address + "pt-br/run/")
    page.wait_for_selector("#examples option", state="attached")
    page.click("#run")
    page.wait_for_selector("#run:enabled", timeout=LONGEST * 1000)
    state = page.inner_text("#state")
    check(state.startswith("Pronto:") and "calculados em" in state, f"a run in Portuguese: {state}")
    page.fill("#text", "component a\nend end")
    until(page, "document.querySelector('#found li')")
    said = page.inner_text("#found")
    check("na linha" in said, f"a mistake in Portuguese: {said[:80]}")


def until(page, wanted, seconds=60):
    """Waits. The function of Playwright for this is code from a text, which the editor forbids."""
    end = time.monotonic() + seconds
    while not page.evaluate(wanted):
        if time.monotonic() > end:
            return False
        page.wait_for_timeout(50)
    return True


def model_editor(browser, address, folder, needed):
    """Follows the links to the model editor and back, and runs its first model there."""
    if not (SITE / "editor/start.js").exists():
        if needed:
            check(False, "the model editor is in the site")
        else:
            print("left out: the site was built without the model editor")
        return
    # The first one lies on its side, where it is wide enough but not high enough.
    for size in ({"width": 844, "height": 390}, NARROW):
        phone = Page(browser, address, viewport=size)
        phone.page.goto(address + "editor/")
        phone.page.wait_for_load_state("networkidle")
        check("more room" in phone.page.inner_text("h1") and not any(url.endswith(EDITOR) for url in phone.asked),
              f"on a telephone with {size['width']} pixels, the model editor loads nothing large and says why")
        if folder:
            phone.page.screenshot(path=Path(folder) / f"editor-phone-{size['width']}.png")
        if size != NARROW:
            phone.context.close()
    phone.page.click("text=page with the text editor")
    phone.page.wait_for_url("**/run/")
    phone.context.close()

    for scheme in ("light", "dark"):
        own = Page(browser, address, viewport={"width": 1440, "height": 900}, color_scheme=scheme)
        page = own.page
        page.add_init_script(HEAR)
        page.goto(address + "run/")
        page.wait_for_load_state("networkidle")
        check(not any(url.endswith(EDITOR) for url in own.asked), "the page that runs models loads nothing of the editor")
        page.click("nav >> text=Model editor")
        page.wait_for_url("**/editor/")
        page.wait_for_selector("#cover", state="hidden", timeout=60_000)
        # The keys do the same as the button, whose place may change.
        page.wait_for_timeout(500)
        page.mouse.click(300, 400)
        page.keyboard.press("ControlOrMeta+Enter")
        ended = until(page, "heard.some((own) => own.kind === 'results' || own.kind === 'failed')")
        result = page.evaluate("heard.find((own) => own.kind === 'results')") if ended else None
        speed = next((one["last"] for one in (result or {}).get("columns", []) if one["name"] == "rotor.w"), 0)
        # What the motor of the front page reaches in theory.
        check(abs(speed - 235.294) < 0.01, f"the model editor runs its first model: {speed:.3f} rad/s, {scheme}")
        page.wait_for_timeout(700)
        # Playwright adds a style for pictures, which the page may refuse.
        before = len(own.problems)
        picture = page.screenshot(caret="initial")
        del own.problems[before:]
        # An empty window needs only a few thousand bytes.
        check(len(picture) > 60_000, f"and draws something, a picture of {len(picture)} bytes")
        if folder:
            (Path(folder) / f"editor-{scheme}.png").write_bytes(picture)
        # What the workers ask for has to be among them, or the next check proves little.
        check(any(url.endswith("/run/engine.wasm") for url in own.asked), "the engine of its workers is loaded")
        others = {url for url in own.asked if not url.startswith((address, "blob:", "data:"))}
        check(not others and not own.problems, f"with {len(own.asked)} requests, none to another host {others} {own.problems}")
        own.context.close()


def pictures(browser, address, folder):
    for name, width, scheme in (("wide", 1280, "light"), ("wide-dark", 1280, "dark"),
                                ("phone", 390, "light"), ("phone-dark", 390, "dark")):
        own = Page(browser, address, viewport={"width": width, "height": 850}, color_scheme=scheme,
                   reduced_motion="reduce")
        for place in KINDS:
            own.page.goto(address + place)
            own.page.wait_for_load_state("networkidle")
            fits = own.page.evaluate("document.documentElement.scrollWidth") <= width
            if not fits:
                check(False, f"{place} fits {width} pixels")
            if folder:
                file = re.sub(r"\W+", "-", place.removesuffix(".html")).strip("-") or "front"
                own.page.screenshot(path=Path(folder) / f"{file}-{name}.png", full_page=True)
        check(not own.problems, f"no problems {name} {own.problems}")


def main():
    options = sys.argv[1:]
    folders = [own for own in options if own != "--all"]
    address = serve()
    with sync_playwright() as play:
        browser = play.chromium.launch()
        own = Page(browser, address, viewport=NARROW, reduced_motion="reduce")
        every_page(own)
        large = Page(browser, address)
        search(large)
        keyboard(large)
        mechanisms(large)
        tour(browser, address)
        languages(large)
        runs(large, "--all" in options)
        folder = folders[0] if folders else None
        if folder:
            Path(folder).mkdir(parents=True, exist_ok=True)
        pictures(browser, address, folder)
        model_editor(browser, address, folder, "--all" in options)
        for one in (own, large):
            check(not one.problems, f"no problems {one.problems}")
            others = {url for url in one.asked if not url.startswith((address, "blob:", "data:", "about:"))}
            check(not others, f"{len(one.asked)} requests, none to another host {others}")
            check(not any(url.endswith(EDITOR) for url in one.asked), "no other page loads the model editor")
        browser.close()
    sys.exit(1 if check.failed else 0)


if __name__ == "__main__":
    main()
