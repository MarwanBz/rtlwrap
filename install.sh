#!/bin/sh
# Installs term-rtl for the current user. Nothing is changed outside your home.
set -eu

main() {
    url=https://github.com/MarwanBz/term-rtl/releases/latest/download
    if [ "$(uname -s)" != Darwin ]; then
        echo "term-rtl works on macOS only for now." >&2
        exit 1
    fi
    # uname reports Intel inside Rosetta, so ask the hardware.
    if [ "$(sysctl -n hw.optional.arm64 2>/dev/null || echo 0)" != 1 ]; then
        echo "term-rtl needs a Mac with Apple silicon for now." >&2
        exit 1
    fi
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    cd "$tmp"
    curl -fsSL -o term-rtl "$url/term-rtl"
    curl -fsSL -o term-rtl.sha256 "$url/term-rtl.sha256"
    shasum -a 256 -c term-rtl.sha256 >/dev/null || {
        echo "The download is damaged. Please try again." >&2
        exit 1
    }
    chmod +x term-rtl
    ./term-rtl install
}

# Run only once the whole script has arrived.
main
