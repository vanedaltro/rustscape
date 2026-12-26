"""Makes site/share.png, the picture that other sites show for a link.

It is the top of the front page. Needs `cargo xtask site` and Playwright with
Chromium: python site/check/share.py
"""

from playwright.sync_api import sync_playwright

from page import ROOT, serve

# What a picture does not need, because nobody can use it there.
STYLE = """
nav a:not(.name), .ctl, .note, .go { display: none !important }
.hero { height: 630px }
.hero nav { padding-bottom: 22px }
.hero .two { align-items: center }
"""

if __name__ == "__main__":
    with sync_playwright() as play:
        browser = play.chromium.launch()
        page = browser.new_page(viewport={"width": 1200, "height": 630}, reduced_motion="reduce")
        page.goto(serve())
        page.add_style_tag(content=STYLE)
        page.evaluate("document.fonts.ready.then(() => true)")
        page.wait_for_timeout(500)
        page.screenshot(path=ROOT / "site/share.png")
        browser.close()
