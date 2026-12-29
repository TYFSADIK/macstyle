// Tab completion for the macstyle command (zsh, which the macstyle terminal runs, and bash).
use crate::paths;
use crate::sys::R;

pub const ZSH: &str = r#"#compdef macstyle
# macstyle: tab completion (written by macstyle install)
local -a cmds switches walls
cmds=(
  'install:set up the macOS look'
  'uninstall:put the desktop back as it was'
  'config:change the extras, wallpaper, icons, accent and dock'
  'dark:dark mode on, off, toggle, auto or manual'
  'doctor:check everything and repair with --fix'
  'update:look for a new macstyle now'
  'top:Activity Monitor in the terminal'
  'activity-monitor:open Activity Monitor'
  'shortcuts:list the Mac keyboard shortcuts'
  'wallpaper:list or pick the wallpaper'
  'version:print the version'
  'help:show the help'
)
switches=(shortcuts touchpad auto-dark night-shift inter-font quiet-sounds dynamic-wallpaper auto-update center-windows clock-weekday hot-corner icons wallpaper accent dock-size dock-position)
walls=(mountain sub-arctic coast waterfall orionids nuvole next)
if (( CURRENT == 2 )); then
  _describe 'macstyle command' cmds
  return
fi
case $words[2] in
  config)
    if (( CURRENT == 3 )); then compadd -a switches
    else
      case $words[3] in
        icons) compadd normal frosted ;;
        wallpaper) compadd -a walls ;;
        accent) compadd blue teal green yellow orange red pink purple slate default ;;
        dock-position) compadd bottom left right default ;;
        dock-size) compadd 32 40 48 56 64 default ;;
        *) compadd on off ;;
      esac
    fi ;;
  dark) compadd on off toggle auto manual ;;
  wallpaper) compadd -a walls ;;
  doctor) compadd -- --fix ;;
  update) compadd -- --check ;;
  install) compadd -- --yes --no-packages --no-apps --no-terminal --frosted-icons --normal-icons --wallpaper --no-shortcuts --no-touchpad --no-auto-dark --night-shift --no-inter --no-quiet --dynamic-wallpaper --no-auto-update --force ;;
  uninstall) compadd -- --yes ;;
esac
"#;

pub const BASH: &str = r#"# macstyle: tab completion for bash (macstyle completions bash > file, then source it)
_macstyle() {
  local cur=${COMP_WORDS[COMP_CWORD]}
  if (( COMP_CWORD == 1 )); then
    COMPREPLY=($(compgen -W "install uninstall config dark doctor update top activity-monitor shortcuts wallpaper version help" -- "$cur"))
  elif [[ ${COMP_WORDS[1]} == config && COMP_CWORD -eq 2 ]]; then
    COMPREPLY=($(compgen -W "shortcuts touchpad auto-dark night-shift inter-font quiet-sounds dynamic-wallpaper auto-update center-windows clock-weekday hot-corner icons wallpaper accent dock-size dock-position" -- "$cur"))
  elif [[ ${COMP_WORDS[1]} == dark ]]; then
    COMPREPLY=($(compgen -W "on off toggle auto manual" -- "$cur"))
  else
    COMPREPLY=($(compgen -W "on off" -- "$cur"))
  fi
}
complete -F _macstyle macstyle
"#;

/// The zsh completion file, where macstyle.zsh adds it to fpath.
pub fn install() -> R<()> {
    let p = paths::get().config_home.join("macstyle/zsh/completions/_macstyle");
    crate::files::write_file(&p, ZSH)
}

pub fn run(args: &[String]) -> R<()> {
    match args.first().map(String::as_str) {
        Some("bash") => print!("{BASH}"),
        Some("zsh") | None => print!("{ZSH}"),
        Some(o) => return Err(format!("no completion for {o} (zsh or bash)")),
    }
    Ok(())
}
