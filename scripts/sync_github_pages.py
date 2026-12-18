#!/usr/bin/env python3
"""Mirror website/ into the GitHub Pages site repository.

Usage:
  python3 scripts/sync_github_pages.py /path/to/bindles.github.io

The target must be a checkout of Bindles/bindles.github.io. The script:
  - copies website CSS, screenshots, and subpages into <site>/railui/
  - rewrites internal links and canonical/OG metadata for the /railui/ paths
  - writes <site>/railui.html from website/index.html with railui/ asset paths
  - copies root screenshots used by the launch note and portfolio card
  - updates the railui portfolio card and site README file list
  - applies the one-time post-1.0 launch-note update if the old markers exist

It is safe to run again after every website/ edit. Review and commit the
changes in the site repository, then push it.
"""

from __future__ import annotations

import os
import shutil
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
SRC = REPO / "website"
PRODUCTION_ORIGIN = "https://railui-z11tqg.freebuff.site"
PAGES_ORIGIN = "https://bindles.github.io"


def main() -> int:
    arg = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("RAILUI_SITE_REPO", "")
    if not arg:
        print("usage: python3 scripts/sync_github_pages.py <bindles.github.io checkout>", file=sys.stderr)
        return 2
    site = Path(arg).resolve()
    if not (site / "index.html").exists() or not (site / "railui-1-0.html").exists():
        print(f"{site} does not look like a bindles.github.io checkout", file=sys.stderr)
        return 2

    # 1. Copy shared assets and subpages into /railui/ for GitHub Pages.
    sub = site / "railui"
    if sub.exists():
        shutil.rmtree(sub)
    (sub / "img").mkdir(parents=True)
    shutil.copy2(SRC / "railui.css", sub / "railui.css")
    for f in sorted((SRC / "img").glob("*.png")):
        shutil.copy2(f, sub / "img" / f.name)
    for name in ("demo.html", "how-and-why.html", "blog.html"):
        text = (SRC / name).read_text()
        assert 'href="index.html"' in text, f"{name}: expected index.html links"
        text = text.replace('href="index.html"', 'href="../railui.html"')
        text = text.replace('href="./"', 'href="../"')
        slug = name[: -len(".html")]
        detail_url = f"{PAGES_ORIGIN}/railui/{name}"
        text = text.replace(f'href="{PRODUCTION_ORIGIN}/{slug}"', f'href="{detail_url}"')
        text = text.replace(f'content="{PRODUCTION_ORIGIN}/{slug}"', f'content="{detail_url}"')
        text = text.replace(
            f'content="{PRODUCTION_ORIGIN}/img/',
            f'content="{PAGES_ORIGIN}/railui/img/',
        )
        assert PRODUCTION_ORIGIN not in text, f"{name}: Freebuff production URL left in mirror"
        (sub / name).write_text(text)

    # Index redirect in /railui/ so /railui/ lands on the project page.
    (sub / "index.html").write_text(
        f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>railui — project page</title>
<meta http-equiv="refresh" content="0; url=../railui.html">
<link rel="canonical" href="{PAGES_ORIGIN}/railui.html">
<script>location.replace("../railui.html");</script>
</head>
<body><p>railui is at <a href="../railui.html">railui.html</a>.</p></body>
</html>
"""
    )

    # 2. Root railui.html: current project page with paths pointing into /railui/.
    root = (SRC / "index.html").read_text()
    root = root.replace(
        f'href="{PRODUCTION_ORIGIN}/"', f'href="{PAGES_ORIGIN}/railui.html"'
    )
    root = root.replace(
        f'content="{PRODUCTION_ORIGIN}/"', f'content="{PAGES_ORIGIN}/railui.html"'
    )
    root = root.replace(
        f'content="{PRODUCTION_ORIGIN}/img/', f'content="{PAGES_ORIGIN}/img/'
    )
    assert PRODUCTION_ORIGIN not in root, "railui.html: Freebuff production URL left in mirror"
    root = root.replace('href="railui.css"', 'href="railui/railui.css"')
    root = root.replace('src="img/', 'src="railui/img/')
    root = root.replace('href="demo.html"', 'href="railui/demo.html"')
    root = root.replace('src="demo.html"', 'src="railui/demo.html"')
    root = root.replace('href="how-and-why.html"', 'href="railui/how-and-why.html"')
    root = root.replace('href="blog.html"', 'href="railui/blog.html"')
    assert 'href="railui/railui.css"' in root and 'src="railui/demo.html"' in root
    (site / "railui.html").write_text(root)

    # Copy extra root screenshots referenced by the launch note / portfolio.
    root_shots = {
        "studio-selected-1400x900.png": "studio-selected-1400x900.png",
        "studio-rename-table-1400x900.png": "studio-rename-table-1400x900.png",
        "runtime-error-1240x800.png": "runtime-error-1240x800.png",
        "studio-new-resource-1400x900.png": "studio-new-resource-1400x900.png",
        "studio-add-field-1400x900.png": "studio-add-field-1400x900.png",
        "studio-new-screen-1400x900.png": "studio-new-screen-1400x900.png",
        "studio-conflict-1400x900.png": "studio-conflict-1400x900.png",
        "studio-close-prompt-1400x900.png": "studio-close-prompt-1400x900.png",
        "railui-runtime-list.png": "runtime-list-1240x800.png",
    }
    for dest, src in root_shots.items():
        shutil.copy2(REPO / "docs" / "screenshots" / src, site / "img" / dest)

    # 3. One-time post-1.0 launch-note update (idempotent on later runs).
    launch = site / "railui-1-0.html"
    s = launch.read_text()
    old_nav = '<nav class="topnav"><a class="back" href="railui.html">Project</a><a class="back" href="./">← All projects</a></nav>'
    new_nav = '<nav class="topnav"><a class="back" href="railui.html">Project</a><a class="back" href="railui/demo.html">Live demo</a><a class="back" href="railui/how-and-why.html">How &amp; why</a><a class="back" href="railui/blog.html">Field notes</a><a class="back" href="./">← All projects</a></nav>'
    if old_nav in s:
        s = s.replace(old_nav, new_nav)

    old_test = "That 1.0 surface shipped with 82 passing workspace tests (129 on the current checkout; see the post-1.0 update below)"
    new_test = "That 1.0 surface shipped with 82 passing workspace tests (170 on the current checkout; see the post-1.0 update below)"
    if old_test in s:
        s = s.replace(old_test, new_test)

    old_note = '<article class="note"><h3>It is part of 1.0\'s limits</h3><p>At 1.0: Linux only, Wayland tested, X11 untested; accessibility and IME unverified; idle memory misses the 100 MB target; no relations, auth, multi-user, or server. The post-1.0 update below covers X11 smoke, Studio shortcuts, and search ranking/CJK. See <a href="https://github.com/Bindles/railui/blob/main/docs/limitations.md">limitations</a>.</p></article>'
    new_note = '<article class="note"><h3>It is part of 1.0\'s limits</h3><p>At 1.0: Linux only, Wayland tested, X11 untested; accessibility and IME unverified; idle memory misses the 100 MB target; no relations, auth, multi-user, or server. The post-1.0 updates below add X11 smoke, Studio shortcuts and schema editing, search ranking/CJK, relations, soft delete/trash, and 170 tests. See <a href="https://github.com/Bindles/railui/blob/main/docs/limitations.md">limitations</a>.</p></article>'
    if old_note in s:
        s = s.replace(old_note, new_note)

    new_header = "Post-1.0 updates: relations, trash, Studio schema editing, and 170 tests"
    if new_header not in s:
        start = s.index("  <h2>Post-1.0 update: search, recovery, and verification</h2>")
        end_marker = "</blockquote>\n\n  <h2>Try it</h2>"
        end = s.index(end_marker, start) + len("</blockquote>")
        new_section = """  <h2>Post-1.0 updates: relations, trash, Studio schema editing, and 170 tests</h2>
  <p>The launch note above stays as the 1.0 record. By 2026-12-18 the post-1.0 waves completed 19 of 27 roadmap candidates (2 more partially done) and grew the workspace suite to 170 passing tests. The roadmap seed now has 36 tasks: 28 done and 8 planned. The <a href="railui.html">project page</a> and <a href="railui/blog.html">field notes blog</a> carry the current status; here is what changed after 1.0.</p>
  <ul>
    <li><strong>Search, actions, and field edits:</strong> searchable fields accept a positive <code>search_weight</code> (default <code>1.0</code>) in <code>schema.json</code>, or <code>:weight=&lt;n&gt;</code> in <code>railui generate resource</code>. With search active and no column sort, results order by weighted <code>bm25(...) ASC, id DESC</code>; a column sort still overrides relevance. New migrations create both a <code>unicode61</code> and a <code>trigram</code> FTS5 index; 3+ character CJK terms use trigrams, while 1–2 character terms and older databases use a bound-parameter substring scan. Custom actions can open the project repository and run async handlers on GPUI's background executor with stale results ignored. <code>--alter</code> generates additive field/unique/searchable/in-list/soft-delete migrations; dropping fields or changing type/required/default/table is refused with hand-written migration guidance.</li>
    <li><strong>Relations and joins (2026-12-18):</strong> an integer field accepts <code>:references=&lt;Resource&gt;</code> and optional <code>:display=&lt;field&gt;</code>. Generated migrations add SQLite <code>REFERENCES</code> constraints and indexes; writes reject missing targets (<code>MissingReference</code>); deletes refuse referenced rows (<code>ReferenceInUse</code>); list cells show the joined display value. Single-valued many-to-one only: no cascades, relation picker, or relation filter, and forms edit the numeric id as text.</li>
    <li><strong>Soft delete and trash (2026-12-18):</strong> opt-in <code>soft_delete: true</code> or <code>--soft-delete</code> adds nullable <code>deleted_at</code> and <code>restored_at</code> columns and rebuilds unique indexes as partial indexes. Active reads and search hide trashed rows; Trash, Restore, and a two-click permanent purge are wired into the runtime; restore checks active unique conflicts and references to trashed targets fail with <code>MissingReference</code>. No audit log, retention policy, or bulk empty-trash action; native trash chrome has automated tests and a browser demo but no native screenshot yet.</li>
    <li><strong>Studio screens and schema editing (2026-12-18):</strong> <strong>New</strong>, <strong>Rename</strong>, and <strong>Delete</strong> manage screens; <strong>+ Resource</strong>, <strong>+ Field</strong>, and <strong>Rename table</strong> call the same code generator as the CLI. <strong>Rename table</strong> moves screen ids and files to the new table name and writes a migration that drops old generated triggers/FTS/indexes, runs <code>ALTER TABLE</code>, and recreates them while keeping rows and search data. Schema edits need a clean screen and an unchanged <code>schema.json</code>, resync state after partial write failures, and never run migrations: run <code>railui migrate</code> and restart. Schema editing stays additive except table rename (no resource/field delete, type/required/default/relation/soft-delete/search-weight editing, or extra screen ids). Dialogs were captured and reviewed on 2026-12-18.</li>
    <li><strong>Reload, startup, and verification:</strong> the watcher fingerprints screens by content hash every 100 ms, settles two-step saves for 80 ms, retries broken files about every 500 ms, and shows a restart notice on live <code>schema.json</code> edits without running migrations. Valid reloads measured under 200 ms on the test host (worst 140.24 ms); cold start under 300 ms including evicted app/project files; search median about 4.1 ms over 100,000 rows on the normal Latin path. X11 passed as an isolated Xwayland client, and accessibility gaps are documented. Native Xorg, IME, clipboard, focus traversal, screen readers, other compositors, slower machines, CJK fallback latency, and trigram write cost remain unverified; idle memory is about 183 MiB RSS and still misses the 100 MB target.</li>
  </ul>
  <div class="shots">
    <figure class="shot">
      <div class="bar"><span class="dots"><i></i><i></i><i></i></span><span class="url">railui-studio · schema panel</span><span class="tag">STUDIO · 1400×900</span></div>
      <img src="img/studio-selected-1400x900.png" width="1400" height="900" alt="Studio with Screens New/Rename/Delete, a Schema panel showing Post (posts) with + Field and Rename table, selected Search node on the grid, and inspector.">
      <figcaption><b>Screens and schema in Studio.</b> New captures and the visual review are in <a href="https://github.com/Bindles/railui/blob/main/docs/visual-review.md">docs/visual-review.md</a>.</figcaption>
    </figure>
    <figure class="shot">
      <div class="bar"><span class="dots"><i></i><i></i><i></i></span><span class="url">railui-studio · Rename table</span><span class="tag">STUDIO · 1400×900</span></div>
      <img src="img/studio-rename-table-1400x900.png" width="1400" height="900" alt="Studio Rename table dialog explaining screen id/file moves and the migration that renames the SQLite table and recreates generated indexes, triggers, and FTS objects.">
      <figcaption><b>Rename table.</b> The default screens move to the new table name, and the migration keeps existing rows and search data.</figcaption>
    </figure>
  </div>
  <blockquote><p>Try the <a href="railui/demo.html">live interactive demo</a> for a browser simulation of the runtime and Studio, read <a href="railui/how-and-why.html">how and why</a> for the design, and read <a href="railui/blog.html">the field notes</a> for measurements and open limits. The performance numbers are capture-return upper bounds on one test host unless noted.</p></blockquote>"""
        s = s[:start] + new_section + s[end:]

    s = s.replace(
        '<span class="ok">129 tests · local SQLite · Apache-2.0 · no webview</span>',
        '<span class="ok">170 tests · local SQLite · Apache-2.0 · no webview</span>',
    )
    assert "129 tests" not in s and "16 of 27" not in s
    assert new_header in s

    old_links = """      <a class="btn" href="railui.html">Project page →</a>
      <a class="btn ghost" href="https://github.com/Bindles/railui">GitHub source</a>"""
    new_links = """      <a class="btn" href="railui.html">Project page →</a>
      <a class="btn ghost" href="railui/demo.html">Live demo</a>
      <a class="btn ghost" href="railui/how-and-why.html">How &amp; why</a>
      <a class="btn ghost" href="railui/blog.html">Field notes</a>
      <a class="btn ghost" href="https://github.com/Bindles/railui">GitHub source</a>"""
    if old_links in s:
        s = s.replace(old_links, new_links)

    old_foot = '<span><a href="railui.html">railui</a> · <a href="https://github.com/Bindles/railui">GitHub</a> · <a href="https://github.com/Bindles/railui/releases/tag/v1.0.0">Release</a> · <a href="./">Project map</a></span>'
    new_foot = '<span><a href="railui.html">railui</a> · <a href="railui/demo.html">Live demo</a> · <a href="railui/how-and-why.html">How &amp; why</a> · <a href="railui/blog.html">Blog</a> · <a href="https://github.com/Bindles/railui">GitHub</a> · <a href="https://github.com/Bindles/railui/releases/tag/v1.0.0">Release</a> · <a href="./">Project map</a></span>'
    if old_foot in s:
        s = s.replace(old_foot, new_foot)
    assert 'href="railui/demo.html"' in s and 'href="railui/blog.html"' in s
    launch.write_text(s)

    # 4. Portfolio project card.
    card = site / "index.html"
    c = card.read_text()
    old_card = """        name: 'railui',
        img: 'img/railui-runtime.png',
        desc: 'A Rails-like native desktop framework for internal CRUD apps: Rust and GPUI, local SQLite, weighted FTS5 search with CJK support, freeform Studio screens, Rust actions, and content-hash live screen reload.',"""
    new_card = """        name: 'railui',
        img: 'img/railui-runtime-list.png',
        desc: 'A Rails-like native desktop framework for internal CRUD apps: Rust and GPUI, local SQLite, relations, soft delete and trash, weighted CJK search, Studio screen/schema editing with real table rename, and content-hash live screen reload. 170 tests, live browser demo.',"""
    if old_card in c:
        c = c.replace(old_card, new_card)
    elif new_card not in c:
        raise SystemExit("railui portfolio card not found in site index.html")
    card.write_text(c)

    # 5. Site README file list.
    readme = site / "README.md"
    r = readme.read_text()
    old = "- `railui.html` — railui project page\n- `railui-1-0.html` — railui 1.0 launch note, hot-reload story, and post-1.0 search/ranking update\n"
    new = "- `railui.html` — railui project page: features, live demo embed, screenshots, status and docs\n- `railui-1-0.html` — railui 1.0 launch note, hot-reload story, and post-1.0 updates (relations, trash, Studio schema editing, 170 tests)\n- `railui/` — railui website pages mirrored from the railui repo's `website/`: `demo.html` (live browser simulation), `how-and-why.html`, `blog.html`, `railui.css`, and `img/` screenshots; `index.html` redirects to `../railui.html`\n"
    if old in r:
        r = r.replace(old, new)
    elif new not in r:
        raise SystemExit("railui README entry not found in site README.md")
    readme.write_text(r)
    print(f"synced {SRC} -> {site}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
