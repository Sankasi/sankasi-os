# Sankasi OS default zsh config (BL10085, design review 17 Dec): the macOS-style shell
# the owner confirmed. sankasi-core depends on zsh, zsh-autosuggestions and
# zsh-syntax-highlighting, and useradd -m copies this file from /etc/skel into
# every new account's home. Existing accounts keep their own ~/.zshrc.

# Completion: menu select, case-insensitive, partial-word and prefix matching.
autoload -Uz compinit
compinit
zstyle ':completion:*' menu select
zstyle ':completion:*' matcher-list 'm:{a-zA-Z}={A-Za-z}' 'r:|[._-]=* r:|=*' 'l:|=* r:|=*'

# History: shared between shells, and Up/Down search by the prefix typed so far.
HISTFILE=~/.zsh_history
HISTSIZE=10000
SAVEHIST=10000
setopt share_history hist_ignore_dups
autoload -Uz up-line-or-beginning-search down-line-or-beginning-search
zle -N up-line-or-beginning-search
zle -N down-line-or-beginning-search
bindkey '^[[A' up-line-or-beginning-search
bindkey '^[[B' down-line-or-beginning-search
bindkey "${terminfo[kcuu1]}" up-line-or-beginning-search
bindkey "${terminfo[kcud1]}" down-line-or-beginning-search

# Autosuggestions and syntax highlighting (the helper packages sankasi-core
# depends on; guarded so the rc stays usable if one is ever removed).
if [ -r /usr/share/zsh-autosuggestions/zsh-autosuggestions.zsh ]; then
  source /usr/share/zsh-autosuggestions/zsh-autosuggestions.zsh
fi
if [ -r /usr/share/zsh-syntax-highlighting/zsh-syntax-highlighting.zsh ]; then
  source /usr/share/zsh-syntax-highlighting/zsh-syntax-highlighting.zsh
fi

# The prompt: user@host cwd %#
PROMPT='%n@%m %1~ %# '