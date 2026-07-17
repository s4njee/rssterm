# Design reference — read-only

These files are the original design handoff for rssterm. They are **reference
only**: nothing here is built, bundled, or imported by the app.

| File | What it is |
|---|---|
| `RSS Reader.dc.html` | The hi-fi design for every screen. Read the markup for exact structure, copy and style values. |
| `README.md` | The handoff notes: design tokens, screen specs, interactions, state model. |
| `support.js` | Prototype runtime for rendering the HTML in a browser. **Not part of the design — do not port.** |

The token table in `README.md` is the source of truth for colors, type and
spacing. Those values live in the app as CSS variables in `src/app.css`; change
them there, and only to match a design decision.

To view the original, open `RSS Reader.dc.html` in a browser.
