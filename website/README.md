# railui website source

Static source for the railui project site, live interactive demo, how-and-why
page, and field notes blog. Plain HTML, CSS, and JavaScript; no build step.

Files:

- `index.html` — project page (hero, features, demo embed, screenshots, status, docs)
- `demo.html` — browser simulation of the runtime (CRUD, relations, validation,
  trash/restore/purge, weighted search and CJK, categories/ReferenceInUse) and
  Studio (grid move/resize, inspector, save/discard/undo/redo, layers, schema
  and screen dialogs)
- `how-and-why.html` — design and architecture explainer
- `blog.html` — post-1.0 field notes, measurements, and open limits
- `railui.css` — shared site styles
- `img/` — native app and Studio screenshots (sources in `docs/screenshots/`)
- `worker.js` — Freebuff Sites static-asset worker

The demo is in-memory only. It resets on reload and writes no files.

## Freebuff Sites

Deploy the contents of this folder as static assets with `worker.js` as the
entry module (`env.ASSETS.fetch(request)`). The site manifest uses:

```json
{
  "entrypoint": "worker.js",
  "compatibilityDate": "2026-12-18",
  "modules": [{ "name": "worker.js", "type": "esm", "path": "worker.js" }],
  "assetsDirectory": ".",
  "spa": false
}
```

The published site ID and routes are recorded in `docs/website.md`. Stage a
non-hidden deploy folder in the workspace before calling Sites: copy
`worker.js`, copy the site files into `public/`, and put a `manifest.json` next
to them with relative paths (`"path": "worker.js"`, `"assetsDirectory":
"public"`). From the repo root:

```sh
mkdir -p site-deploy/public/img
cp website/worker.js site-deploy/worker.js
cp website/index.html website/demo.html website/how-and-why.html website/blog.html website/railui.css site-deploy/public/
cp website/img/*.png site-deploy/public/img/
cat > site-deploy/manifest.json <<'JSON'
{
  "entrypoint": "worker.js",
  "compatibilityDate": "2026-12-18",
  "modules": [{ "name": "worker.js", "type": "esm", "path": "worker.js" }],
  "assetsDirectory": "public",
  "spa": false
}
JSON
```

Deploy `preview`, test the routes, then deploy `production` and publish it.
Use a new request ID for each change. Delete the deploy folder afterwards; it
is not committed.

## Live site

<https://railui-z11tqg.freebuff.site/> (preview:
<https://railui-z11tqg-preview.freebuff.site/>)

## GitHub Pages

<https://bindles.github.io/railui.html> is the GitHub Pages copy. The site repo
stores this folder under `/railui/` plus the root `railui.html` project page;
the launch note stays at `/railui-1-0.html`.
