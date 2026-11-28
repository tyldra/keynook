/// The shells `keynook init` supports.
public enum Shell: String, CaseIterable, Sendable {
  case zsh
  case bash

  /// The script `eval "$(keynook init <shell>)"` runs. It exports the keys whose scope reaches
  /// shells, in zsh just before the first command so a new terminal opens as fast as before,
  /// and again after a `keynook` command that changes keys, because a separate process
  /// can't change the shell that started it.
  public func integration(executable: String) -> String {
    switch self {
    case .zsh: Self.zsh(executable: shellQuoted(executable))
    case .bash: Self.bash(executable: shellQuoted(executable))
    }
  }

  private static func zsh(executable: String) -> String {
    """
    # Keynook for zsh. Load it from ~/.zshrc with: eval "$(keynook init zsh)"
    typeset -g _keynook_bin=\(executable)
    typeset -gi _keynook_loaded=0
    typeset -ga _keynook_names
    export KEYNOOK_SHELL=zsh

    _keynook_load() {
      (( _keynook_loaded )) && return
      _keynook_loaded=1
      local exports line
      exports="$("$_keynook_bin" env --format sh)"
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
      case "${1-}" in
        (remove|rm|delete|rename|scope)
          for arg in "${@:2}"; do
            [[ "$arg" =~ '^[A-Z_][A-Z0-9_]*$' ]] && unset -- "$arg"
          done
          ;;
      esac
      case "${1-}" in
        (''|ui|add|set|edit|scope|remove|rm|delete|rename|import)
          _keynook_loaded=0
          _keynook_load
          ;;
      esac
      return 0
    }

    autoload -Uz add-zsh-hook
    add-zsh-hook preexec _keynook_load

    """
  }

  private static func bash(executable: String) -> String {
    """
    # Keynook for bash. Load it from ~/.bashrc with: eval "$(keynook init bash)"
    _keynook_bin=\(executable)
    _keynook_names=()
    export KEYNOOK_SHELL=bash

    _keynook_load() {
      local exports line
      exports="$("$_keynook_bin" env --format sh)"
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
      case "${1-}" in
        remove|rm|delete|rename|scope)
          for arg in "${@:2}"; do
            [[ $arg =~ ^[A-Z_][A-Z0-9_]*$ ]] && unset -- "$arg"
          done
          ;;
      esac
      case "${1-}" in
        ''|ui|add|set|edit|scope|remove|rm|delete|rename|import) _keynook_load ;;
      esac
      return 0
    }

    _keynook_load

    """
  }
}
