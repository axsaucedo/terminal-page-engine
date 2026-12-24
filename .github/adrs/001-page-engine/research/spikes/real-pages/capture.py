"""Take boxes, lines, plain text and used CSS from every saved page in Chromium and Firefox.

Usage: python capture.py PAGESDIR OUTDIR [NAME ...]
One browser and one page at a time, JavaScript off, no network but our own server on 127.0.0.1.
"""
import functools, http.server, json, pathlib, sys, threading
from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).parent
pages, out = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
out.mkdir(parents=True, exist_ok=True)
todo = [(p.parent.name, p) for p in sorted(pages.glob("*/index.html"))] + [(p.stem, p) for p in sorted((HERE / "reports").glob("*.html"))]
todo = [t for t in todo if t[0] in sys.argv[3:] or not sys.argv[3:]]

BOXES = """() => {
  const all = [...document.querySelectorAll('*')], index = new Map(all.map((e, i) => [e, i]));
  const range = document.createRange();
  return all.map(e => {
    const c = getComputedStyle(e), b = e.getBoundingClientRect(), tops = new Set();
    if (e.getClientRects().length)
      for (const n of e.childNodes) if (n.nodeType == 3 && n.data.trim()) { range.selectNodeContents(n); for (const r of range.getClientRects()) if (r.width) tops.add(Math.round(r.top)) }
    return {tag: e.localName, id: e.id, cls: e.getAttribute('class') || '', parent: e.parentElement ? index.get(e.parentElement) : -1, drawn: e.getClientRects().length > 0,
      x: b.x + scrollX, y: b.y + scrollY, w: b.width, h: b.height, display: c.display, position: c.position, float: c.float, visible: c.visibility == 'visible', lines: tops.size, text: [...e.childNodes].some(n => n.nodeType == 3 && n.data.trim())}
  })}"""
# Only rules that match something on the page and whose conditions hold here.
CSS = """() => {
  const props = {}, values = {}, functions = {}, units = {}, selectors = {}, at = {};
  const add = (o, k) => o[k] = (o[k] || 0) + 1;
  const declarations = style => {
    for (const p of new Set([...style.cssText.matchAll(/(?:^|; ?)([-a-zA-Z]+):/g)].map(m => m[1]))) {
      const v = style.getPropertyValue(p);
      add(props, p.startsWith('--') ? '--*' : p);
      if (['display', 'position', 'float', 'overflow', 'white-space', 'box-sizing', 'vertical-align', 'text-align', 'list-style-type', 'visibility', 'clear'].includes(p)) add(values, p + ': ' + v);
      for (const m of v.matchAll(/([-a-z]+)[(]/g)) add(functions, m[1]);
      for (const m of v.matchAll(/(?:^|[^-#a-zA-Z0-9.])[-+]?[.0-9]+(px|rem|em|ex|ch|lh|vh|vw|dvh|svh|vmin|vmax|pt|cm|in|fr|deg|s|ms|%)(?![a-zA-Z])/g)) add(units, m[1]);
    }};
  const walk = rules => { for (const r of rules) {
    const kind = r.constructor.name.replace('CSS', '').replace('Rule', '');
    if (r.style && r.selectorText) {
      let hit = false;
      if (r.selectorText.includes('&')) hit = true;
      else for (const one of [r.selectorText.replace(/::?(before|after|marker|first-line|first-letter|placeholder|selection|backdrop|-webkit-[-a-z]+)/g, '')]) try { hit = !!document.querySelector(one.replace(/(^|[ ,>+~])(?=,|$)/g, '$1*')) } catch { }
      if (hit) {
        declarations(r.style);
        for (const m of r.selectorText.matchAll(/::?[-a-z]+[(]?|\\[|[>+~]/g)) add(selectors, m[0]);
      }
      if (r.cssRules && r.cssRules.length) { add(at, 'nested rules'); walk(r.cssRules) }
    } else {
      if (kind == 'Import') { try { walk(r.styleSheet.cssRules) } catch { } continue }
      if (kind == 'Media' && !matchMedia(r.conditionText).matches) continue;
      if (kind == 'Supports' && !CSS.supports(r.conditionText)) continue;
      add(at, kind);
      if (r.cssRules && kind != 'Keyframes') walk(r.cssRules);
    }}};
  for (const s of document.styleSheets) { if (s.media.length && !matchMedia(s.media.mediaText).matches) continue; try { walk(s.cssRules) } catch (e) { add(at, 'unreadable sheet') } }
  const attrs = [...document.querySelectorAll('[style]')]; attrs.forEach(e => declarations(e.style));
  const old = [...document.querySelectorAll('table[border],table[cellpadding],table[cellspacing],[bgcolor],[align],[valign],[width]:not(img):not(svg):not(svg *),font,center')].length;
  return {props, values, functions, units, selectors, at, style_attributes: attrs.length, old_attributes: old}}"""


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *a):
        pass


def serve(folder):
    s = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Quiet, directory=str(folder)))
    threading.Thread(target=s.serve_forever, daemon=True).start()
    return s


# (name, browser, Firefox preferences)
SETUPS = [("chromium", "chromium", {}), ("firefox", "firefox", {}),
          # The same monospace font as Chromium, to see how much of the difference is only that.
          ("firefox-courier", "firefox", {"font.name.monospace.x-western": "Courier"}),
          # The reference against itself.
          ("chromium-again", "chromium", {})]
with sync_playwright() as pw:
    for setup, kind, prefs in SETUPS:
        browser = getattr(pw, kind).launch(**({"firefox_user_prefs": prefs} if prefs else {}))
        for name, path in todo:
            if (out / (name + "." + setup + ".json")).exists():
                continue  # delete a file to take it again
            server = serve(path.parent)
            home = "http://127.0.0.1:%d/" % server.server_port
            context = browser.new_context(viewport={"width": 1000, "height": 800}, java_script_enabled=False, service_workers="block")
            blocked = []
            context.route("**/*", lambda r: r.continue_() if r.request.url.startswith((home, "data:")) else (blocked.append(r.request.url), r.abort()))
            page = context.new_page()
            page.set_default_timeout(180000)
            try:
                page.goto(home + path.name, wait_until="load", timeout=180000)
                page.wait_for_timeout(300)  # late font swaps
                got = {"boxes": page.evaluate(BOXES), "text": page.evaluate("document.body.innerText"), "blocked": blocked, "mode": page.evaluate("document.compatMode"),
                       "fonts": page.evaluate("[...document.fonts].filter(f => f.status == 'loaded').map(f => f.family + ' ' + f.weight + ' ' + f.style)"),
                       "css": page.evaluate(CSS) if setup == "chromium" else None}
                (out / (name + "." + setup + ".json")).write_text(json.dumps(got))
                if setup == kind:
                    page.screenshot(path=out / (name + "." + setup + ".png"))
                print(setup, name, len(got["boxes"]), "elements", sum(b["drawn"] for b in got["boxes"]), "boxes", len(got["text"]), "characters", len(blocked), "blocked", flush=True)
            except Exception as e:
                print("FAILED", setup, name, str(e)[:300], flush=True)
            context.close()
            server.shutdown()
        browser.close()
