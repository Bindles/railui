# railui website and live demo

The public site, live interactive demo, how-and-why page, and field-notes blog
are static HTML/CSS/JS in [`website/`](../website/). No build step.

## Published site

- **Site name:** railui
- **Site ID:** `f14fdcd9-67fd-4c76-9b52-081080ddff8d`
- **Production URL:** <https://railui-z11tqg.freebuff.site/>
- **Preview URL:** <https://railui-z11tqg-preview.freebuff.site/>
- **Published:** 2026-12-18 (both environments deployed and published)
- **Hosting:** Freebuff Sites static assets behind a Worker that returns
  `env.ASSETS.fetch(request)` (`website/worker.js`). HTML paths redirect from
  `/demo.html` to `/demo` and so on.

Pages on the published site:

| Page | Production URL | GitHub Pages URL |
|---|---|---|
| Project page | <https://railui-z11tqg.freebuff.site/> | <https://bindles.github.io/railui.html> |
| Live interactive demo | <https://railui-z11tqg.freebuff.site/demo> | <https://bindles.github.io/railui/demo.html> |
| How and why | <https://railui-z11tqg.freebuff.site/how-and-why> | <https://bindles.github.io/railui/how-and-why.html> |
| Field notes blog | <https://railui-z11tqg.freebuff.site/blog> | <https://bindles.github.io/railui/blog.html> |
| Launch note (GitHub Pages only) | — | <https://bindles.github.io/railui-1-0.html> |

## Live demo

`website/demo.html` is a browser simulation of the native runtime and Studio,
built with plain HTML, CSS, and JavaScript. It writes no files and keeps all
state in memory. It covers:

- Runtime: Posts list, paging, weighted search (title ×4, body ×1) with CJK
  substring matching, column sorting, categories relation joins and
  `ReferenceInUse` delete refusal, new/edit forms with validation, async
  Duplicate action with stale-result guard, soft delete to Trash, Restore,
  two-click permanent purge, and a simulated screen reload notice.
- Studio: 24-column × 32 px grid drag and resize, selection handles, layers,
  inspector property edits, component palette, screens switching,
  save/discard/reload, undo/redo, Delete/Backspace, and dialogs for New screen,
  Rename screen, Delete screen, New resource, Add field (with required/unique
  default rules), and Rename table (moves screen ids/files in the simulation).

The demo is a simulation, not the native binary. Native screenshots are in
[`docs/screenshots/`](screenshots/) and reviewed in
[`docs/visual-review.md`](visual-review.md).

## Deploying again

Stage a non-hidden directory in the workspace with `worker.js` and a public
folder holding the static files, then write a manifest whose relative paths
are resolved from the manifest directory:

```json
{
  "entrypoint": "worker.js",
  "compatibilityDate": "2026-12-18",
  "modules": [{ "name": "worker.js", "type": "esm", "path": "worker.js" }],
  "assetsDirectory": "public",
  "spa": false
}
```

Deploy to `preview` first, test the URLs, then deploy `production` and call
`set_published` for `production`. Use a new request ID for each change.
