# macstyle: the terminal look for zsh. ~/.zshrc sources this file at its end (install.sh adds
# that line). It works on a bare zsh and on top of Oh My Zsh or an existing Powerlevel10k setup.
# Each part is skipped when its package is missing.

# Tab completion for the macstyle command
fpath=(${XDG_CONFIG_HOME:-$HOME/.config}/macstyle/zsh/completions $fpath)

# A comfortable zsh, only when no framework (Oh My Zsh) has set one up already.
if (( ! $+functions[omz] )); then
  HISTFILE=${HISTFILE:-$HOME/.zsh_history}
  HISTSIZE=50000
  SAVEHIST=10000
  setopt extended_history hist_expire_dups_first hist_ignore_dups hist_ignore_space hist_verify
  setopt share_history auto_cd auto_pushd pushd_ignore_dups interactive_comments
  autoload -Uz compinit
  [[ -d ${XDG_CACHE_HOME:-$HOME/.cache} ]] || mkdir -p ${XDG_CACHE_HOME:-$HOME/.cache}
  compinit -i -d "${XDG_CACHE_HOME:-$HOME/.cache}/zcompdump-$ZSH_VERSION"
  zstyle ':completion:*' menu select
  zstyle ':completion:*' matcher-list 'm:{a-zA-Z}={A-Za-z}' 'r:|=*' 'l:|=* r:|=*'
  bindkey -e
  bindkey '^[[H' beginning-of-line
  bindkey '^[OH' beginning-of-line
  bindkey '^[[F' end-of-line
  bindkey '^[OF' end-of-line
  bindkey '^[[3~' delete-char
  bindkey '^[[1;5C' forward-word
  bindkey '^[[1;5D' backward-word
  autoload -Uz up-line-or-beginning-search down-line-or-beginning-search
  zle -N up-line-or-beginning-search
  zle -N down-line-or-beginning-search
  bindkey '^[[A' up-line-or-beginning-search
  bindkey '^[OA' up-line-or-beginning-search
  bindkey '^[[B' down-line-or-beginning-search
  bindkey '^[OB' down-line-or-beginning-search
fi

# The prompt: Powerlevel10k as round pills. The copy install.sh downloads is loaded here, unless
# the lines above this file have loaded Powerlevel10k already.
typeset -g _macstyle_p10k_dir=${XDG_DATA_HOME:-$HOME/.local/share}/macstyle/powerlevel10k
if (( ! $+functions[p10k] )) && [[ -r $_macstyle_p10k_dir/powerlevel10k.zsh-theme ]]; then
  source $_macstyle_p10k_dir/powerlevel10k.zsh-theme
  [[ -r ~/.p10k.zsh ]] && source ~/.p10k.zsh
fi
if (( $+functions[p10k] )); then
  # No settings of its own: macstyle's base settings (p10k-base.zsh, next to this file).
  if (( ! $+parameters[POWERLEVEL9K_LEFT_PROMPT_ELEMENTS] )); then
    source ${${(%):-%x}:A:h}/p10k-base.zsh
  fi
  typeset -g POWERLEVEL9K_DISABLE_CONFIGURATION_WIZARD=true
  source ${${(%):-%x}:A:h}/p10k-macstyle.zsh
fi
unset _macstyle_p10k_dir

# A grey suggestion from your history as you type; → or End accepts it.
# (Plugins: Fedora, Debian and Ubuntu keep them in /usr/share, Arch in /usr/share/zsh/plugins; the
# last folder is for the ones install.sh downloads.)
typeset -ga _macstyle_plugins=(/usr/share /usr/share/zsh/plugins /usr/share/zsh/site-functions
  ${XDG_DATA_HOME:-$HOME/.local/share}/macstyle/zsh-plugins)
for _macstyle_d in $_macstyle_plugins; do
  if [[ -r $_macstyle_d/zsh-autosuggestions/zsh-autosuggestions.zsh ]]; then
    ZSH_AUTOSUGGEST_STRATEGY=(history completion)
    source $_macstyle_d/zsh-autosuggestions/zsh-autosuggestions.zsh
    break
  fi
done

# Ctrl+R searches your history as you type; Ctrl+T picks a file; Alt+C goes into a folder.
if (( $+commands[fzf] )); then
  if _macstyle_fzf="$(fzf --zsh 2>/dev/null)" && [[ -n $_macstyle_fzf ]]; then
    export FZF_DEFAULT_OPTS='--color=16 --height=45% --layout=reverse --border=rounded --info=inline-right'
    eval "$_macstyle_fzf"
  else
    # fzf before 0.48 (Debian 12, Ubuntu 24.04) has no --zsh, and may not know inline-right: the
    # key bindings come as files with the package
    export FZF_DEFAULT_OPTS='--color=16 --height=45% --layout=reverse --border=rounded --info=inline'
    for _macstyle_d in /usr/share/doc/fzf/examples /usr/share/fzf/shell /usr/share/fzf; do
      if [[ -r $_macstyle_d/key-bindings.zsh ]]; then
        source $_macstyle_d/key-bindings.zsh
        [[ -r $_macstyle_d/completion.zsh ]] && source $_macstyle_d/completion.zsh
        break
      fi
    done
  fi
  unset _macstyle_fzf
fi

# z NAME jumps to a folder you used before; zi picks one from a list.
if (( $+commands[zoxide] )); then
  eval "$(zoxide init zsh)"
fi

# ls with icons and colours, folders first (~/.config/lsd).
if (( $+commands[lsd] )); then
  alias ls='lsd' ll='lsd -l' la='lsd -A' lla='lsd -lA' lt='lsd --tree --depth=2'
fi

# Commands turn green when they exist and red when they don't. Must come last.
for _macstyle_d in $_macstyle_plugins; do
  if [[ -r $_macstyle_d/zsh-syntax-highlighting/zsh-syntax-highlighting.zsh ]]; then
    source $_macstyle_d/zsh-syntax-highlighting/zsh-syntax-highlighting.zsh
    break
  fi
done
unset _macstyle_d _macstyle_plugins
