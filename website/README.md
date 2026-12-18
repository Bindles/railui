# railui website source

Static source for the railui project site, live interactive demo, how-and-why
page, and field notes blog. Plain HTML, CSS, and JavaScript; no build step.

Files:

- `index.html` — project page (hero, features, demo embed, screenshots, status, docs)
- `demo.html` — browser simulation of the runtime (CRUD, relations, validation,
  trash/restore/purge, AND/quoted-phrase weighted search and CJK, categories /
  `ReferenceInUse`) and Studio (grid move/resize, inspector, save/discard/undo/
  redo, layers, schema and screen dialogs)
- `how-and-why.html` — design and architecture explainer
- `blog.html` — post-1.0 field notes, measurements, and open limits
- `railui.css` — shared site styles
- `img/` — native app and Studio screenshots (sources in `docs/screenshots/`)
- `worker.js` — Freebuff Sites static-asset worker

The demo is in-memory only. It resets on reload and writes no files. Its search
follows the native parser: unquoted words are AND-joined, Latin words match
token prefixes, CJK words match substrings, and fully double-quoted input is a
phrase. Demo footer links use `target="_top"` so they leave the embedded iframe
on the project page.

## Freebuff Sites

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

Deploy `preview` first, test the routes, then deploy `production`. Confirm
`published` is true after the deploy; call `set_published` if this is a first
publish. Use a new request ID for each change. Delete the deploy folder
afterwards; it is not committed.

## Live site

<https://railui-z11tqg.freebuff.site/> (preview:
<https://railui-z11tqg-preview.freebuff.site/>)

Canonical, `og:url`, and `og:image` tags in this folder use the Freebuff
production URLs.

## GitHub Pages mirror

<https://bindles.github.io/railui.html> is the GitHub Pages copy. The site repo
stores this folder under `/railui/` plus the root `railui.html` project page;
the launch note stays at `/railui-1-0.html`.

Refresh the mirror from the railui repo root:

```sh
python3 scripts/sync_github_pages.py /path/to/bindles.github.io
```

The script copies the pages, CSS, and screenshots into `/railui/`, rewrites
internal links and canonical/OG URLs to the GitHub Pages paths, writes root
`railui.html`, copies root screenshots, and updates the portfolio card, site
README file list, and one-time post-1.0 launch-note changes. Review, commit,
and push the site repository afterwards.
