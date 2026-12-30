#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$repo_root"

if ! command -v cargo-deb >/dev/null 2>&1; then
    echo "error: cargo-deb is not installed. Run: cargo install cargo-deb --locked" >&2
    exit 1
fi

has_profile=false
for arg in "$@"; do
    case "$arg" in
        --profile|--profile=*)
            has_profile=true
            break
            ;;
    esac
done

if [[ "$has_profile" == true ]]; then
    cargo deb --locked "$@"
else
    cargo deb --locked --profile release "$@"
fi

deb_path="$(ls -t target/debian/pastepaw-rust_*.deb | head -n 1)"
echo "Built Debian package: $deb_path"
