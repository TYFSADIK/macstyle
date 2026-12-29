#!/bin/sh
# Find or get the macstyle program, then run it with these arguments.
#   1. $MACSTYLE_BIN, if set
#   2. the one built here (linux/target/...)
#   3. the installed one, for the uninstall (~/.local/bin/macstyle)
#   4. a build with cargo, if Rust is installed
#   5. the newest release for this processor, checked against its SHA-256 checksum
set -eu
here=$(cd -- "$(dirname -- "$0")" && pwd)
pick() {
    if [ -n "${MACSTYLE_BIN:-}" ] && [ -x "$MACSTYLE_BIN" ]; then echo "$MACSTYLE_BIN"; return; fi
    for b in "$here"/target/*-linux-musl/release/macstyle "$here/target/release/macstyle"; do
        [ -x "$b" ] && { echo "$b"; return; }
    done
    if [ "${1:-}" = uninstall ] && [ -x "$HOME/.local/bin/macstyle" ]; then echo "$HOME/.local/bin/macstyle"; return; fi
    if command -v cargo >/dev/null 2>&1; then
        echo "building macstyle with cargo (a minute or two, once)..." >&2
        (cd "$here" && cargo build --release --locked >&2) && { echo "$here/target/release/macstyle"; return; }
    fi
    case "$(uname -m)" in
        x86_64) asset=macstyle-linux-x86_64 ;;
        aarch64|arm64) asset=macstyle-linux-aarch64 ;;
        *) echo "no macstyle program for this processor ($(uname -m)); install Rust (https://rustup.rs) and run this again" >&2; exit 1 ;;
    esac
    dir="${XDG_CACHE_HOME:-$HOME/.cache}/macstyle"
    mkdir -p "$dir"
    url="https://github.com/TYFSADIK/macstyle/releases/latest/download/$asset"
    echo "downloading the macstyle program ($asset)..." >&2
    if ! curl -fsSL --retry 3 "$url" -o "$dir/$asset.new" || ! curl -fsSL --retry 3 "$url.sha256" -o "$dir/$asset.sha256"; then
        echo "could not download $url. Check the internet connection, or install Rust and run this again." >&2
        exit 1
    fi
    want=$(cut -d' ' -f1 < "$dir/$asset.sha256")
    got=$(sha256sum "$dir/$asset.new" | cut -d' ' -f1)
    [ "$want" = "$got" ] || { echo "the download does not match its checksum; nothing was changed" >&2; rm -f "$dir/$asset.new"; exit 1; }
    chmod 755 "$dir/$asset.new" && mv "$dir/$asset.new" "$dir/macstyle"
    echo "$dir/macstyle"
}
bin=$(pick "${1:-}")
exec "$bin" "$@"
