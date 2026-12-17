# shop

Posts example app built with railui 1.0.

## Run

From this folder (with the `railui` command on `PATH`):

```sh
railui dev --project .
railui studio --project .
railui build --release --project .
```

`railui dev` builds and opens the native desktop app. `railui studio` opens the
screen builder for `posts.list`, `posts.new`, and `posts.edit`.
`railui build --release` writes the binary to `target/release/shop`.

## Project files

- `schema.json` - the `Post` resource (`title`, `body`, `published`).
- `screens/*.json` - list, new, and edit screens.
- `migrations/*.sql` - SQLite migrations.
- `src/actions.rs` - custom Rust actions registered at startup.
- `src/generated/` - generated Rust models.
- `railui.db` - local SQLite database, created at runtime and ignored by git.

## Live screen reload

The running app watches `screens/*.json` by content hash and reloads valid
edits without a restart, including same-size rewrites. An invalid edit keeps
the last good screens; a short settling window avoids error flashes from
quick two-step saves, and a file that stays broken shows an error banner while
the runtime retries about every 500 ms until it is fixed.

`schema.json`, migrations, Rust code, and `Cargo.toml` changes need a restart.
Rust hot swap is a roadmap candidate, not part of railui 1.0.

## Framework

Built with railui 1.0 (Linux/Wayland, GPUI 0.3.0, local SQLite). The example is
part of the railui workspace, so its `Cargo.toml` uses a relative path
dependency on the framework source checkout.

- Framework and releases: https://github.com/Bindles/railui
- Quick start: https://github.com/Bindles/railui/blob/main/docs/quickstart.md
- Hot reload: https://github.com/Bindles/railui/blob/main/docs/hot-reload.md
