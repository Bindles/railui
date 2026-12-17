# Licensing and attribution

railui is released under the Apache License, Version 2.0. The full license
text is in `LICENSE`. Copyright and third-party attribution notices are in
`NOTICE`.

## Why Apache-2.0

GPUI, the UI framework under railui, is Apache-2.0. Using the same license for
railui keeps redistribution simple and gives users the patent grant that
Apache-2.0 provides.

## Direct dependencies

| Component | Version | License | Source |
|---|---|---|---|
| GPUI | 0.3.0 (pinned) | Apache-2.0 | https://github.com/zed-industries/gpui |
| gpui_platform | 0.3.0 (pinned) | Apache-2.0 | https://github.com/zed-industries/gpui |
| gpui-component | 1.0.0 (pinned) | Apache-2.0 | https://github.com/longbridge/gpui-kit |
| rusqlite | 0.44.0 (pinned) | MIT | https://github.com/rusqlite/rusqlite |
| SQLite (bundled by rusqlite) | bundled | Public domain | https://sqlite.org |

Other crates are used under their own licenses, mostly MIT or Apache-2.0. The
exact set changes with the lockfile. `THIRD_PARTY_NOTICES.md` contains the
list generated from the locked dependency graph by
`scripts/gen_third_party_notices.py`; regenerate it with that script whenever
`Cargo.lock` changes. It is included in the release artifact.

The license fields in the local crate cache were checked for GPUI and
gpui-component (both Apache-2.0). `cargo info rusqlite` reports MIT for
rusqlite. The copyright lines in `NOTICE` come from the cached crate license
files.

## GPUI example code

railui does not copy `examples/input.rs` or other GPUI example files. It uses
GPUI and gpui-component through their public APIs. Text input comes from
`gpui-component`.

If a future change copies or adapts code from a GPUI example:

1. Confirm the source file is Apache-2.0.
2. Keep the upstream copyright and license notice.
3. Add an SPDX line such as `SPDX-License-Identifier: Apache-2.0`.
4. State that the file is derived and modified, with the source URL and
   version or commit.
5. Record the file in `docs/licensing.md` and update `NOTICE` if needed.

Cached GPUI and gpui-component packages include `LICENSE-APACHE`. No separate
upstream `NOTICE` file was present in those packages at the time of this check.

## Apache-2.0 duties for distributors

If you redistribute railui or a binary built from it:

- Include a copy of the Apache License, Version 2.0.
- Keep the copyright, attribution, and patent notices.
- Mark files you changed with a clear notice.
- Include the contents of `NOTICE` where the license requires it.
- Do not use the railui, Zed, Longbridge, or GPUI names to imply endorsement.
- Include the licenses of third-party dependencies in your distribution.

For source builds, `Cargo.lock` plus a generated dependency license report is
the practical way to meet the last point.
