# Keynook for bash. Load it from ~/.bashrc with: eval "$(keynook init bash)"
_keynook_bin={executable}
_keynook_names=()
_keynook_project=
# Keynook rewrites this file when keys or profiles change anywhere, so this terminal
# loads them again before its next prompt.
_keynook_stamp_file="${KEYNOOK_CONFIG_DIR:-${XDG_CONFIG_HOME:-$HOME/.config}/keynook}/changed"
_keynook_stamp=
export KEYNOOK_SHELL=bash

_keynook_load() {
  _keynook_stamp=
  [[ -r $_keynook_stamp_file ]] && read -r _keynook_stamp < "$_keynook_stamp_file"
  local exports line
  exports="$("$_keynook_bin" env --format sh --project)"
  # Drop what the last load exported, so a key deleted or moved out of shells goes too.
  if (( ${#_keynook_names[@]} )); then unset -- "${_keynook_names[@]}"; fi
  _keynook_names=()
  while IFS= read -r line; do
    case $line in
      "export "*) line=${line#export }; _keynook_names+=("${line%%=*}") ;;
    esac
  done <<< "$exports"
  eval "$exports"
}

keynook() {
  "$_keynook_bin" "$@" || return
  local arg
  [[ ${1-} == profile ]] && _keynook_profile_here "${@:2}"
  case "${1-}" in
    remove|rm|delete|rename|scope)
      for arg in "${@:2}"; do
        [[ $arg =~ ^[A-Z_][A-Z0-9_]*$ ]] && unset -- "$arg"
      done
      ;;
  esac
  case "${1-}" in
    ''|ui|add|set|edit|scope|remove|rm|delete|rename|import|allow|deny|profile|project)
      _keynook_find
      _keynook_project=$REPLY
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

# Before each prompt: entering or leaving a project, or a change made anywhere, loads the
# keys again.
_keynook_prompt() {
  local stamp=
  [[ -r $_keynook_stamp_file ]] && read -r stamp < "$_keynook_stamp_file"
  _keynook_find
  [[ $REPLY == "$_keynook_project" && $stamp == "$_keynook_stamp" ]] && return 0
  _keynook_project=$REPLY
  _keynook_load
}

_keynook_find
_keynook_project=$REPLY
_keynook_load
case ";${PROMPT_COMMAND-};" in
  *";_keynook_prompt;"*) ;;
  *) PROMPT_COMMAND="_keynook_prompt${PROMPT_COMMAND:+;$PROMPT_COMMAND}" ;;
esac

