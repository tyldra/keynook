# Keynook for zsh. Load it from ~/.zshrc with: eval "$(keynook init zsh)"
typeset -g _keynook_bin={executable}
typeset -gi _keynook_loaded=0
typeset -ga _keynook_names
typeset -g _keynook_project=
# Keynook rewrites this file when keys or profiles change anywhere, so this terminal
# loads them again at its next command.
typeset -g _keynook_stamp_file="${KEYNOOK_CONFIG_DIR:-${XDG_CONFIG_HOME:-$HOME/.config}/keynook}/changed"
typeset -g _keynook_stamp=
export KEYNOOK_SHELL=zsh

_keynook_load() {
  local stamp=
  [[ -r $_keynook_stamp_file ]] && read -r stamp < "$_keynook_stamp_file"
  [[ $stamp == "$_keynook_stamp" ]] || _keynook_loaded=0
  (( _keynook_loaded )) && return
  _keynook_loaded=1
  _keynook_stamp=$stamp
  local exports line
  exports="$("$_keynook_bin" env --format sh --project)"
  # Drop what the last load exported, so a key deleted or moved out of shells goes too.
  (( ${#_keynook_names} )) && unset -- "${_keynook_names[@]}"
  _keynook_names=()
  for line in "${(@f)exports}"; do
    [[ $line == 'export '* ]] && line=${line#export } && _keynook_names+=("${line%%=*}")
  done
  eval "$exports"
}

keynook() {
  "$_keynook_bin" "$@" || return
  local arg
  [[ ${1-} == profile ]] && _keynook_profile_here "${@:2}"
  case "${1-}" in
    (remove|rm|delete|rename|scope)
      for arg in "${@:2}"; do
        [[ "$arg" =~ '^[A-Z_][A-Z0-9_]*$' ]] && unset -- "$arg"
      done
      ;;
  esac
  case "${1-}" in
    (''|ui|add|set|edit|scope|remove|rm|delete|rename|import|allow|deny|profile|project)
      _keynook_find
      _keynook_project=$REPLY
      _keynook_loaded=0
      _keynook_load
      ;;
  esac
  return 0
}

# keynook profile NAME --here gives this terminal its own profile; --here --reset hands it
# back to the folder's. keynook has checked the name by now.
_keynook_profile_here() {
  local arg here=0 reset=0 name=
  for arg in "$@"; do
    case $arg in
      --here) here=1 ;;
      --reset) reset=1 ;;
      -*) ;;
      *) [[ -z $name ]] && name=$arg ;;
    esac
  done
  (( here )) || return 0
  if (( reset )); then
    unset KEYNOOK_PROFILE
  elif [[ -n $name ]]; then
    export KEYNOOK_PROFILE=$name
  fi
  return 0
}

# The project file that applies here: .keynook in this folder or the nearest one above.
_keynook_find() {
  local dir=$PWD
  REPLY=
  while :; do
    [[ -f $dir/.keynook ]] && { REPLY=$dir/.keynook; return 0; }
    [[ -z $dir || $dir == / ]] && return 0
    dir=${dir%/*}
  done
}

# Entering or leaving a project loads the keys again: now, when this shell has them
# already, or before the next command when it doesn't yet.
_keynook_chpwd() {
  _keynook_find
  [[ $REPLY == "$_keynook_project" ]] && return 0
  _keynook_project=$REPLY
  (( _keynook_loaded )) || return 0
  _keynook_loaded=0
  _keynook_load
}

_keynook_find
_keynook_project=$REPLY
autoload -Uz add-zsh-hook
add-zsh-hook preexec _keynook_load
add-zsh-hook chpwd _keynook_chpwd

