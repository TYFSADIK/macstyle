#!/bin/bash
# The Windows edition in Wine, on Linux: install, check, dark mode, uninstall, and the registry and
# the user's files compared with how they were before. Wine has no Task Scheduler, Start menu app
# list, winget or lock screen API: those steps warn and are checked on real Windows in CI.
#   tests/wine-windows.sh [path\to\macstyle.exe]
set -u
cd "$(dirname "$0")/.."
EXE=${1:-windows/target/x86_64-pc-windows-gnu/release/macstyle.exe}
if [ -z "${WINEPREFIX:-}" ]; then
    TMPPREFIX=$(mktemp -d)
    export WINEPREFIX=$TMPPREFIX/wine
    trap 'wineserver -k 2>/dev/null; rm -rf -- "$TMPPREFIX"' EXIT   # a Wine prefix is a few hundred MB
fi
export WINEDEBUG=-all MACSTYLE_ALLOW_ADMIN=1
fail=0
check() { if eval "$2"; then echo "PASS  $1"; else echo "FAIL  $1"; fail=$((fail+1)); fi; }
regval() { if [ "$2" = "(Default)" ]; then wine reg query "$1" /ve; else wine reg query "$1" /v "$2"; fi 2>/dev/null | tr -d '\r' | grep -E 'REG_[A-Z_]+' | sed -E 's/^.*REG_[A-Z_]+[[:space:]]+//'; }
startup_has() { find "$U/AppData/Roaming/Microsoft/Windows/Start Menu" -iname "$1" 2>/dev/null | grep -q .; }
snap() { wine regedit /E "$1.reg" HKEY_CURRENT_USER; wine regedit /E "$1.hklm.reg" 'HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer'
         touch "$1.txt"
         (cd "$U" && find . -path ./AppData/Local/Temp -prune -o -path ./AppData/Local/macstyle -prune -o -path './AppData/Local/macstyle-uninstalled-*' -prune -o -type f -printf '%p %s\n' | sort) > "$1.files"; }

mkdir -p "$(dirname "$WINEPREFIX")"
wineboot -i >/dev/null 2>&1
U=$(ls -d "$WINEPREFIX"/drive_c/users/*/ 2>/dev/null | grep -v Public | head -1)
U=${U%/}
[ -n "$U" ] || { echo "Wine did not start: no user folder in $WINEPREFIX"; exit 1; }
# Wine links Desktop, Documents, Music... to your own Linux folders: real folders inside the
# prefix instead, so the test never touches your files
for l in "$U"/*; do [ -L "$l" ] && rm "$l" && mkdir "$l"; done
if find "$U" -maxdepth 1 -type l | grep -q .; then echo "Wine user folders still link outside the prefix"; exit 1; fi
OUT=$(mktemp -d)
mkdir -p "$U/Desktop/ci-folder" && echo note > "$U/Desktop/ci-folder/note.txt"
mkdir -p "$U/Documents/WindowsPowerShell" && printf '# caf\xc3\xa9\r\n' > "$U/Documents/WindowsPowerShell/Microsoft.PowerShell_profile.ps1"
wine reg add 'HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' /v AppsUseLightTheme /t REG_DWORD /d 1 /f >/dev/null
wineserver -w
snap "$OUT/before"

wine "$EXE" install --yes > "$OUT/install.log" 2>&1; code=$?
check 'install finished' "[ $code = 0 ]"
grep -q '\[ok\] macOS cursor' "$OUT/install.log" || cat "$OUT/install.log"
S="$U/AppData/Local/macstyle"
check 'macOS cursor' "regval 'HKCU\\Control Panel\\Cursors' Arrow | grep -q 'macstyle.cursors.Pointer.cur' && [ -f '$S/cursors/Pointer.cur' ]"
check 'JetBrains Mono Nerd Font' "[ -f '$U/AppData/Local/Microsoft/Windows/Fonts/JetBrainsMonoNerdFont-Regular.ttf' ]"
check 'Inter font registered' "regval 'HKCU\\Software\\Microsoft\\Windows NT\\CurrentVersion\\Fonts' 'InterVariable (TrueType)' | grep -q ttf"
check 'wallpaper, day picture' "regval 'HKCU\\Control Panel\\Desktop' WallPaper | grep -q 'mountain-l.jpg'"
check 'dark-mode watcher at sign-in' "startup_has 'macstyle dark mode.lnk'"
check 'dark-mode watcher running' "wine tasklist | grep -qi macstyle-darkswitch"
check 'program and its background names' "[ -f '$S/bin/macstyle.exe' ] && [ -f '$S/bin/macstyle-agent.exe' ] && [ -f '$S/bin/macstyle-update.exe' ]"
check 'listed in Settings > Apps' "regval 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\macstyle' UninstallString | grep -q 'macstyle.exe\" uninstall'"
check 'This PC icon' "regval 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\CLSID\\{20D04FE0-3AEA-1069-A2D8-08002B30309D}\\DefaultIcon' '(Default)' | grep -q 'computer.ico,0'"
check 'Documents folder icon' "iconv -f utf-16 -t utf-8 '$U/Documents/desktop.ini' | grep -q 'folder-documents.ico'"
check 'a desktop folder with files gets the macOS folder' "iconv -f utf-16 -t utf-8 '$U/Desktop/ci-folder/desktop.ini' | grep -q 'folder.ico'"
check 'file extensions hidden' "regval 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced' HideFileExt | grep -q 0x1"
check 'accent colour' "regval 'HKCU\\Software\\Microsoft\\Windows\\DWM' AccentColor | grep -qi 0xffff840a"
check 'profile block, your line intact' "grep -q '>>> macstyle' '$U/Documents/WindowsPowerShell/Microsoft.PowerShell_profile.ps1' && grep -q 'café' '$U/Documents/WindowsPowerShell/Microsoft.PowerShell_profile.ps1'"
check 'PowerShell 7 profile block' "grep -q '>>> macstyle' '$U/Documents/PowerShell/Microsoft.PowerShell_profile.ps1'"
check 'starship config' "[ -f '$U/.config/macstyle/starship.toml' ]"
check 'Windows Terminal profile' "python3 -c \"import json,sys; j=json.load(open(sys.argv[1])); assert len(j['schemes'])==2 and j['profiles'][0]['font']['face']=='JetBrainsMono Nerd Font'\" '$U/AppData/Local/Microsoft/Windows Terminal/Fragments/macstyle/macstyle.json'"
check 'every folder icon (administrator step)' "wine reg query 'HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Icons' /v 3 | grep -qi 'ProgramData.macstyle.icons.folder.ico'"

# Dark mode: the night picture, by the watcher
wine reg add 'HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' /v AppsUseLightTheme /t REG_DWORD /d 0 /f >/dev/null
sleep 3
check 'dark mode switches the wallpaper' "regval 'HKCU\\Control Panel\\Desktop' WallPaper | grep -q 'mountain-d.jpg'"
wine reg add 'HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' /v AppsUseLightTheme /t REG_DWORD /d 1 /f >/dev/null
sleep 3
check 'and back to the day picture' "regval 'HKCU\\Control Panel\\Desktop' WallPaper | grep -q 'mountain-l.jpg'"

# A second install keeps everything (and runs while the background parts are running)
wine "$EXE" install --yes > "$OUT/install2.log" 2>&1; code=$?
check 'a second install finished' "[ $code = 0 ]"
printf '# added after the install\r\n' >> "$U/Documents/WindowsPowerShell/Microsoft.PowerShell_profile.ps1"

# Uninstall from the copy in Settings > Apps (it must move itself out of the way)
wine "$S/bin/macstyle.exe" uninstall --yes > "$OUT/uninstall.log" 2>&1; code=$?
check 'uninstall finished' "[ $code = 0 ]"
[ $code = 0 ] || cat "$OUT/uninstall.log"
wineserver -w
check 'watcher stopped' "! wine tasklist | grep -qi macstyle-"
check 'sign-in shortcuts removed' "! startup_has 'macstyle*.lnk' && ! startup_has '*(macstyle).lnk'"
check 'state folder moved aside' "[ ! -d '$S' ] && ls -d '$U'/AppData/Local/macstyle-uninstalled-* >/dev/null"
check 'machine icons removed' "[ ! -d '$WINEPREFIX/drive_c/ProgramData/macstyle' ] && ! wine reg query 'HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Icons' /v 3 >/dev/null 2>&1"
check 'your own profile lines stay, also those added after' "grep -q 'café' '$U/Documents/WindowsPowerShell/Microsoft.PowerShell_profile.ps1' && grep -q 'added after' '$U/Documents/WindowsPowerShell/Microsoft.PowerShell_profile.ps1' && ! grep -q 'macstyle' '$U/Documents/WindowsPowerShell/Microsoft.PowerShell_profile.ps1'"
printf '# caf\xc3\xa9\r\n' > "$U/Documents/WindowsPowerShell/Microsoft.PowerShell_profile.ps1"   # (as before, for the file comparison)
check 'desktop folder: no icon left' "[ ! -f '$U/Desktop/ci-folder/desktop.ini' ]"
snap "$OUT/after"
check 'registry back as before (your settings)' "python3 tests/regdiff.py $OUT/before.reg $OUT/after.reg > $OUT/reg.diff"
[ -s "$OUT/reg.diff" ] && head -40 "$OUT/reg.diff"
check 'registry back as before (the whole computer)' "python3 tests/regdiff.py $OUT/before.hklm.reg $OUT/after.hklm.reg > $OUT/reg-hklm.diff"
[ -s "$OUT/reg-hklm.diff" ] && head -20 "$OUT/reg-hklm.diff"
check 'your files back as before' "[ -s $OUT/before.files ] && diff $OUT/before.files $OUT/after.files > $OUT/files.diff"
[ -s "$OUT/files.diff" ] && head -40 "$OUT/files.diff"
echo; echo "$fail failed (logs in $OUT)"
exit $fail
