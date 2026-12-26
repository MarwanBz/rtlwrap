#!/bin/sh
# Installs rtlwrap for the current user. Nothing is changed outside your home.
set -eu

main() {
    url=https://github.com/MarwanBz/rtlwrap/releases/latest/download
    if [ "$(uname -s)" != Darwin ]; then
        echo "rtlwrap works on macOS only for now." >&2
        exit 1
    fi
    # uname reports Intel inside Rosetta, so ask the hardware.
    if [ "$(sysctl -n hw.optional.arm64 2>/dev/null || echo 0)" != 1 ]; then
        echo "rtlwrap needs a Mac with Apple silicon for now." >&2
        exit 1
    fi
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    cd "$tmp"
    curl -fsSL -o rtlwrap "$url/rtlwrap"
    curl -fsSL -o rtlwrap.sha256 "$url/rtlwrap.sha256"
    shasum -a 256 -c rtlwrap.sha256 >/dev/null || {
        echo "The download is damaged. Please try again." >&2
        exit 1
    }
    chmod +x rtlwrap
    ./rtlwrap install
}

# Run only once the whole script has arrived.
main
