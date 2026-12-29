#!/bin/sh
# Put the desktop back as it was before the first install (the same as: macstyle uninstall).
#   ./uninstall.sh        (asks first)
#   ./uninstall.sh --yes  (does not ask)
exec "$(dirname -- "$0")/linux/macstyle.sh" uninstall "$@"
