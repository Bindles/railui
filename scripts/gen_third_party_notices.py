#!/usr/bin/env python3
"""Generate THIRD_PARTY_NOTICES.md from the locked Cargo dependency graph.

Usage: python3 scripts/gen_third_party_notices.py [OUTPUT]

The table lists every non-workspace package resolved by `cargo metadata
--locked` with its version, license expression (or `not specified`), and source
URL when Cargo metadata provides one. It is a notice index, not a replacement
for shipping the license texts required by each dependency.
"""

from __future__ import annotations

import datetime
import json
import subprocess
import sys
from pathlib import Path


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    output = Path(sys.argv[1]) if len(sys.argv) > 1 else root / "THIRD_PARTY_NOTICES.md"
    metadata = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked"],
        cwd=root,
        check=True,
        capture_output=True,
        text=True,
    )
    data = json.loads(metadata.stdout)
    members = set(data["workspace_members"])
    packages = [p for p in data["packages"] if p["id"] not in members]
    packages.sort(key=lambda p: (p["name"].lower(), p["version"], p.get("id", "")))

    today = datetime.date.today().isoformat()
    lines = [
        "# Third-party notices",
        "",
        f"Generated from `Cargo.lock` via `cargo metadata --locked` on {today}",
        "for railui 1.0.0.",
        "",
        "This is the complete resolved dependency list for the workspace and",
        "release binaries. Direct dependencies and attribution highlights are in",
        "`NOTICE`; license details are in `docs/licensing.md`.",
        "",
        f"Package count: {len(packages)}",
        "",
        "| Package | Version | License | Source |",
        "|---|---|---|---|",
    ]
    for p in packages:
        license_text = (p.get("license") or "not specified").replace("|", "\\|")
        source = p.get("repository") or p.get("homepage") or ""
        if not source and p.get("source"):
            source = p["source"]
        source = str(source).replace("|", "\\|")
        lines.append(
            f"| {p['name']} | {p['version']} | {license_text} | {source} |"
        )
    lines.extend(
        [
            "",
            "Packages with `not specified` or a custom license expression should be",
            "checked against their bundled license files before redistribution. Most",
            "crates in this graph are MIT, Apache-2.0, or dual MIT/Apache-2.0.",
            "",
        ]
    )
    output.write_text("\n".join(lines), encoding="utf-8")
    print(f"wrote {output} ({len(packages)} packages)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
