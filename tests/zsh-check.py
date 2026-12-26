"""CI: open zsh as the terminal app does, after install.sh. Nothing may print an error, and the parts
(prompt, Ctrl+R search, suggestions, coloured commands) must be on."""
import os
import subprocess
import sys

ASK = """print -r -- "prompt=$+functions[p10k]"
print -r -- "suggestions=$+functions[_zsh_autosuggest_start]"
print -r -- "highlighting=$+functions[_zsh_highlight]"
print -r -- "search=$(bindkey '^R')"
print -r -- "zoxide=$(( $+functions[z] || $+aliases[z] ))"
print -r -- "opts=$FZF_DEFAULT_OPTS"
"""
env = dict(os.environ, TERM="xterm-256color")
r = subprocess.run(["zsh", "-ic", ASK], capture_output=True, text=True, env=env, timeout=120, stdin=subprocess.DEVNULL)
got = dict(line.split("=", 1) for line in r.stdout.splitlines() if "=" in line)
failures = 0


def check(name, ok, detail=""):
    global failures
    print(f"{'PASS' if ok else 'FAIL'}  {name}" + (f": {detail}" if detail else ""))
    failures += 0 if ok else 1


# (without a terminal behind it, zsh itself says that it has no job control or line editor)
errors = [ln for ln in r.stderr.splitlines() if ln.strip() and "can't change option: zle" not in ln
          and "no job control" not in ln]
check("a new zsh prints no errors", not errors, " | ".join(errors[:5]))
for part in ("prompt", "suggestions", "highlighting", "zoxide"):
    check(f"zsh: {part}", got.get(part) == "1", got.get(part, "nothing"))
# (container images leave out /usr/share/doc, where fzf before 0.48 has its key bindings)
old = subprocess.run(["fzf", "--zsh"], capture_output=True).returncode != 0
files = any(os.path.exists(os.path.join(d, "key-bindings.zsh"))
            for d in ("/usr/share/doc/fzf/examples", "/usr/share/fzf/shell", "/usr/share/fzf"))
if old and not files:
    print("note  Ctrl+R not checked: this image has no fzf key bindings")
else:
    check("zsh: Ctrl+R searches the history", "fzf-history-widget" in got.get("search", ""), got.get("search", ""))
opts = subprocess.run(["fzf", "-f", "a"], input="a\n", capture_output=True, text=True,
                      env=dict(env, FZF_DEFAULT_OPTS=got.get("opts", "")))
check("fzf takes macstyle's options", opts.returncode == 0, opts.stderr.strip())
for tool in ("fastfetch", "lsd"):
    path = os.path.expanduser(f"~/.local/bin/{tool}")
    path = path if os.path.exists(path) else tool
    try:
        run = subprocess.run([path, "--version"], capture_output=True, text=True)
        check(f"{tool} runs", run.returncode == 0, (run.stdout or run.stderr).strip()[:60])
    except OSError as e:
        check(f"{tool} runs", False, str(e))
sys.exit(failures)
