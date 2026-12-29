#!/bin/sh
# macstyle for Linux is one program, written in Rust (linux/). This starts it from a clone of the
# repository:
#
#   git clone https://github.com/TYFSADIK/macstyle
#   cd macstyle
#   ./install.sh            (the same as: macstyle install; ./install.sh --help lists the options)
#
# It uses the program built in linux/ (cargo build --release), or builds it when Rust is
# installed, or downloads the release made for this processor (checked against its SHA-256).
exec "$(dirname -- "$0")/linux/macstyle.sh" install "$@"
