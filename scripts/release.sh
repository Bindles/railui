#!/usr/bin/env bash
# Build and package railui 1.0.0 for Linux x86_64.
#
# Output:
#   dist/railui-1.0.0-x86_64-linux.tar.gz
#   dist/railui-1.0.0-x86_64-linux.tar.gz.sha256
#
# Set SKIP_CHECKS=1 to skip fmt/test/checks during local staging experiments.
# This script does not publish, tag, or upload anything.

set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"

VERSION=1.0.0
ARCH=$(uname -m)
case "$ARCH" in
    x86_64|aarch64) ;;
    *) echo "release: unsupported architecture: $ARCH" >&2; exit 2 ;;
esac

NAME="railui-${VERSION}-${ARCH}-linux"
DIST="$ROOT/dist"
STAGE="$DIST/$NAME"
TARBALL="$DIST/$NAME.tar.gz"

if [[ "${SKIP_CHECKS:-0}" != "1" ]]; then
    echo "== format check =="
    cargo fmt --all --check
    echo "== workspace tests =="
    cargo test --workspace
    echo "== release build =="
    cargo build --release --workspace --bins --examples
fi

for bin in railui railui-studio shop; do
    if [[ ! -x "target/release/$bin" ]]; then
        echo "release: missing target/release/$bin (run without SKIP_CHECKS=1 first)" >&2
        exit 1
    fi
done

echo "== third-party notices =="
python3 scripts/gen_third_party_notices.py "$ROOT/THIRD_PARTY_NOTICES.md"

echo "== stage $STAGE =="
rm -rf "$STAGE"
mkdir -p "$STAGE/bin" "$STAGE/docs" "$STAGE/share/railui/crates" "$STAGE/share/railui/templates"

cp target/release/railui "$STAGE/bin/railui"
cp target/release/railui-studio "$STAGE/bin/railui-studio"
cp target/release/shop "$STAGE/bin/shop"
chmod 755 "$STAGE/bin/railui" "$STAGE/bin/railui-studio" "$STAGE/bin/shop"

# Framework source needed by generated projects' path dependency.
for crate in railui-core railui-data railui-ui railui-runtime; do
    cp -a "crates/$crate" "$STAGE/share/railui/crates/$crate"
done
find "$STAGE/share/railui/crates" -name '*.db' -o -name '*.db-wal' -o -name '*.db-shm' | while read -r f; do rm -f "$f"; done

# Complete example project that builds from the staged framework path.
cp -a examples/shop "$STAGE/share/railui/templates/shop"
rm -rf "$STAGE/share/railui/templates/shop/target" \
       "$STAGE/share/railui/templates/shop/.railui" \
       "$STAGE/share/railui/templates/shop/railui.db" \
       "$STAGE/share/railui/templates/shop/railui.db-wal" \
       "$STAGE/share/railui/templates/shop/railui.db-shm"

mkdir -p "$STAGE/share/railui/templates/shop/screens" "$STAGE/share/railui/templates/shop/migrations"
cat > "$STAGE/share/railui/README.md" <<'EOF'
# railui framework source for generated projects

Generated projects use a path dependency on `crates/railui-runtime`. Point
`railui new` at this directory:

    bin/railui new demo --framework-path "$EXTRACT/share/railui"

A complete buildable Posts project is in `templates/shop`:

    railui build --project "$EXTRACT/share/railui/templates/shop" --release

The `share/railui/templates/shop/Cargo.toml` path dependency resolves to
`share/railui/crates/railui-runtime` after extraction.
EOF

cp -a docs/. "$STAGE/docs/"
cp README.md LICENSE NOTICE THIRD_PARTY_NOTICES.md CHANGELOG.md "$STAGE/"

echo "== create tarball =="
(cd "$DIST" && tar -czf "$NAME.tar.gz" "$NAME")
(cd "$DIST" && sha256sum "$NAME.tar.gz" > "$NAME.tar.gz.sha256")
rm -rf "$STAGE"

echo "== release artifact =="
ls -lh "$TARBALL" "$TARBALL.sha256"
cat "$TARBALL.sha256"
