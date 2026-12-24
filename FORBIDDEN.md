# Forbidden dependencies

What this project may not borrow, so the run cannot import the hard part instead of building it. `make lint` enforces the list on `Cargo.lock` and on the source.

**Crates**, with any crate that depends on them: `taffy`, `stretch`, `yoga`, `morphorm`, `stylo`, `style`, `selectors`, `cssparser`, `lightningcss`, `html5ever`, `markup5ever`, `scraper`, `kuchiki`, `lol_html`, `tl`, `blitz`, `dioxus-native`, `parley`, `cosmic-text`, `litehtml`, `servo`, `wry`, `webview`, `headless_chrome`, `chromiumoxide`, `fantoccini`.

**System parts:** WebKit, `NSAttributedString` import of HTML, and Core Text line breaking and frames (`CTFramesetter`, `CTTypesetter`, `CTFrame`). Core Text is only for glyphs, widths and font metrics.

**Browsers:** the engine never starts one. Only the compare command and the scripts under `suite/` may.

**Copying:** no code from Servo, Stylo, Taffy, Blitz, Chromium, Gecko or WebKit. Workers read specifications and tests, not those sources. That includes the default style sheets of the browsers. Measuring what a running browser computes is allowed, because it is how every check here works.
