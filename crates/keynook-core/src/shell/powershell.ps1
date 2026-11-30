# Keynook for PowerShell. Load it from $PROFILE with: keynook init powershell | Out-String | Invoke-Expression
$global:_keynook_bin = {executable}
$global:_keynook_names = @()
$global:_keynook_project = ''
$global:_keynook_stamp = $null
$env:KEYNOOK_SHELL = 'powershell'
# Keynook rewrites this file when keys or profiles change anywhere, so this terminal
# loads them again before its next prompt.
$global:_keynook_stamp_file = Join-Path $(
  if ($env:KEYNOOK_CONFIG_DIR) { $env:KEYNOOK_CONFIG_DIR }
  elseif ($env:XDG_CONFIG_HOME -and [IO.Path]::IsPathRooted($env:XDG_CONFIG_HOME)) { Join-Path $env:XDG_CONFIG_HOME 'keynook' }
  elseif ($env:OS -eq 'Windows_NT') { Join-Path $env:APPDATA 'keynook' }
  else { Join-Path (Join-Path $HOME '.config') 'keynook' }
) 'changed'

function global:_keynook_read_stamp {
  if (Test-Path -LiteralPath $global:_keynook_stamp_file) {
    return [string](Get-Content -LiteralPath $global:_keynook_stamp_file -TotalCount 1)
  }
  return ''
}

function global:_keynook_load {
  $global:_keynook_stamp = _keynook_read_stamp
  $exports = @(& $global:_keynook_bin env --format powershell --project)
  # Drop what the last load set, so a key deleted or moved out of shells goes too.
  foreach ($name in $global:_keynook_names) {
    Remove-Item -LiteralPath "Env:$name" -ErrorAction SilentlyContinue
  }
  $global:_keynook_names = @()
  foreach ($line in $exports) {
    if ($line -match '^\$env:([A-Z_][A-Z0-9_]*) = ') { $global:_keynook_names += $Matches[1] }
  }
  # Each line is $env:NAME = '…' with the value single-quoted, so it runs nothing else.
  if ($exports.Count) { Invoke-Expression ($exports -join [Environment]::NewLine) }
}

# The project file that applies here: .keynook in this folder or the nearest one above.
function global:_keynook_find {
  $dir = (Get-Location -PSProvider FileSystem).ProviderPath
  while ($dir) {
    $candidate = Join-Path $dir '.keynook'
    if (Test-Path -LiteralPath $candidate -PathType Leaf) { return $candidate }
    $parent = Split-Path -Parent $dir
    if ($parent -eq $dir) { break }
    $dir = $parent
  }
  return ''
}

# keynook profile NAME --here gives this terminal its own profile; --here --reset hands it
# back to the folder's. keynook has checked the name by now.
function global:_keynook_profile_here {
  $here = $false; $reset = $false; $name = ''
  foreach ($arg in $args) {
    switch -Regex ($arg) {
      '^--here$' { $here = $true }
      '^--reset$' { $reset = $true }
      '^-' { }
      default { if (-not $name) { $name = $arg } }
    }
  }
  if (-not $here) { return }
  if ($reset) { Remove-Item Env:KEYNOOK_PROFILE -ErrorAction SilentlyContinue }
  elseif ($name) { $env:KEYNOOK_PROFILE = $name }
}

function global:keynook {
  & $global:_keynook_bin @args
  if ($LASTEXITCODE -ne 0) { return }
  $command = if ($args.Count) { [string]$args[0] } else { '' }
  $rest = if ($args.Count -gt 1) { $args[1..($args.Count - 1)] } else { @() }
  if ($command -eq 'profile') { _keynook_profile_here @rest }
  if ($command -in 'remove', 'rm', 'delete', 'rename', 'scope') {
    foreach ($arg in $rest) {
      if ($arg -cmatch '^[A-Z_][A-Z0-9_]*$') { Remove-Item -LiteralPath "Env:$arg" -ErrorAction SilentlyContinue }
    }
  }
  if ($command -in '', 'ui', 'add', 'set', 'edit', 'scope', 'remove', 'rm', 'delete', 'rename', 'import', 'allow', 'deny', 'profile', 'project') {
    $global:_keynook_project = _keynook_find
    _keynook_load
  }
}

# Before each prompt: entering or leaving a project, or a change made anywhere, loads the
# keys again.
if (-not $global:_keynook_prompt_wrapped) {
  $global:_keynook_prompt_wrapped = $true
  $global:_keynook_previous_prompt = $function:prompt
  function global:prompt {
    $stamp = _keynook_read_stamp
    $project = _keynook_find
    if ($project -ne $global:_keynook_project -or $stamp -ne $global:_keynook_stamp) {
      $global:_keynook_project = $project
      _keynook_load
    }
    & $global:_keynook_previous_prompt
  }
}

$global:_keynook_project = _keynook_find
_keynook_load
