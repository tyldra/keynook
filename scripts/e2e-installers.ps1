<#
Tests a Windows release archive the way people get it, on a GitHub Actions
runner: it serves the archive over HTTP, then
  - installs it with Scoop from a bucket holding scripts/scoop-manifest.sh's
    manifest, offers a newer version there, and runs keynook update and then
    keynook uninstall;
  - installs it with install.ps1 (scripts/install-scripts.sh), with the README's
    commands in Windows PowerShell and in cmd.exe, curl.exe's included, checks
    its receipt, offers it a newer release that isn't signed for updates,
    which it must refuse
    (crates/keynook/tests/update.rs has the updates that succeed), and runs
    keynook uninstall.
Both hand their work to a PowerShell that waits for keynook to end, so the test
waits for that to finish and checks that nothing is left: the program, Scoop's
shim, cached download and bucket, the program's folder and its Path entry.

  pwsh -File scripts/e2e-installers.ps1 -Archive <keynook-<version>-windows-<arch>.zip>

It runs only on GitHub Actions with KEYNOOK_E2E_REAL=1, like the real part of
scripts/e2e-test.sh: keynook uninstall deletes the keys of whoever runs it.
#>
param([Parameter(Mandatory)] [string] $Archive)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

if ($env:CI -ne 'true' -or $env:GITHUB_ACTIONS -ne 'true' -or $env:KEYNOOK_E2E_REAL -ne '1') {
  Write-Host 'e2e-installers: skipped: runs only on a GitHub Actions runner with KEYNOOK_E2E_REAL=1'
  exit 0
}
function Ok([string] $what) { Write-Host "e2e-installers: ok: $what" }
function Fail([string] $what) {
  Write-Host "::error::e2e-installers: $what"
  exit 1
}
function Wait-Until([scriptblock] $done, [string] $what, [int] $seconds = 180) {
  $deadline = (Get-Date).AddSeconds($seconds)
  while (-not (& $done)) {
    if ((Get-Date) -gt $deadline) {
      # What the PowerShell keynook left behind did, and whether it still runs.
      if (Test-Path $afterExitLog) { Get-Content $afterExitLog | ForEach-Object { Write-Host "after-exit: $_" } } else { Write-Host "after-exit: no log at $afterExitLog" }
      Get-CimInstance Win32_Process -Filter "Name = 'powershell.exe'" | ForEach-Object { Write-Host "running: $($_.ProcessId) $($_.CommandLine.Substring(0, [Math]::Min(120, $_.CommandLine.Length)))" }
      Fail "$what took over $seconds seconds"
    }
    Start-Sleep -Seconds 2
  }
}

# What keynook's after-exit PowerShell writes, ending with Done.
$afterExitLog = Join-Path $env:TEMP 'keynook-after-exit.log'
function Test-Finished {
  (Test-Path $afterExitLog) -and ((Get-Content -LiteralPath $afterExitLog -Raw) -match '(?m)^Done\.\s*$')
}
$root = Split-Path -Parent $PSScriptRoot
$bash = Join-Path $env:ProgramFiles 'Git\bin\bash.exe'
$archive = (Resolve-Path $Archive).Path
$name = Split-Path -Leaf $archive
if ($name -notmatch '^keynook-(\d+\.\d+\.\d+)-windows-(x86_64|aarch64)\.zip$') { Fail "not a Windows release archive: $name" }
$version = $Matches[1]
$sha = (Get-FileHash -Algorithm SHA256 -LiteralPath $archive).Hash.ToLowerInvariant()
function Unix([string] $path) { $path -replace '\\', '/' }

# keynook asks GitHub through curl which release is newest. Windows looks for
# curl.exe beside the program first, so a stand-in there answers.
$newer = '99.0.0'
function Add-StandInCurl([string] $folder) {
  $arch = if ($name -match 'aarch64') { 'aarch64' } else { 'x86_64' }
  @{
    tag_name = "v$newer"
    items = @()
    assets = @(@{ name = "keynook-$newer-windows-$arch.zip"; browser_download_url = 'https://github.com/a' })
  } | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $folder 'feed.json') -Encoding utf8NoBOM
  $source = 'class P { static int Main() { System.Console.Write(System.IO.File.ReadAllText(System.IO.Path.Combine(System.AppDomain.CurrentDomain.BaseDirectory, "feed.json"))); return 0; } }'
  $file = Join-Path $env:RUNNER_TEMP 'curl.cs'
  Set-Content -LiteralPath $file -Value $source
  # Windows PowerShell's Add-Type writes programs; PowerShell 7's doesn't.
  powershell.exe -NoProfile -Command "Add-Type -Path '$file' -OutputAssembly '$(Join-Path $folder 'curl.exe')' -OutputType ConsoleApplication"
}

# The archive over HTTP, as GitHub serves a release's. The manifest and the
# script name both architectures, so both names serve this one; each picks this
# machine's. The newer version is the same program under another name.
$serve = Join-Path $env:RUNNER_TEMP 'installers-serve'
New-Item -ItemType Directory -Force $serve | Out-Null
foreach ($arch in 'x86_64', 'aarch64') {
  foreach ($v in $version, $newer) { Copy-Item -LiteralPath $archive (Join-Path $serve "keynook-$v-windows-$arch.zip") }
}
$port = 8765
$base = "http://127.0.0.1:$port"
$server = Start-Process python -ArgumentList '-m', 'http.server', $port, '--bind', '127.0.0.1', '--directory', $serve -PassThru -WindowStyle Hidden
try {
  Wait-Until {
    try { (Invoke-WebRequest "$base/$name" -Method Head -UseBasicParsing).StatusCode -eq 200 } catch { $false }
  } 'starting the archive server' 30

  # --- Scoop ---------------------------------------------------------------
  $scoopRoot = Join-Path $env:USERPROFILE 'scoop'
  if (-not (Test-Path (Join-Path $scoopRoot 'shims\scoop.cmd'))) {
    $installer = Join-Path $env:RUNNER_TEMP 'install-scoop.ps1'
    # Scoop's site is sometimes too busy for a moment.
    Invoke-RestMethod https://get.scoop.sh -OutFile $installer -MaximumRetryCount 5 -RetryIntervalSec 10
    & $installer -RunAsAdmin | Out-Null
  }
  $env:Path = "$(Join-Path $scoopRoot 'shims');$env:Path"
  $bucket = Join-Path $env:RUNNER_TEMP 'tyldra-e2e-bucket'
  New-Item -ItemType Directory -Force (Join-Path $bucket 'bucket') | Out-Null
  function Publish-Manifest([string] $v) {
    $manifest = & $bash (Unix "$root/scripts/scoop-manifest.sh") $v $sha $sha $base
    Set-Content -LiteralPath (Join-Path $bucket 'bucket\keynook.json') -Value ($manifest -join "`n") -Encoding utf8NoBOM
    git -C $bucket add bucket
    git -C $bucket -c user.name=e2e -c user.email=e2e@example.invalid commit --quiet -m "Keynook $v"
  }
  git -C $bucket init --quiet
  Publish-Manifest $version
  # Scoop clones a bucket, and takes a folder only as a file:/// address.
  scoop bucket add tyldra-e2e "file:///$(Unix $bucket)" | Out-Null
  if (-not ((scoop bucket list).Name -contains 'tyldra-e2e')) { Fail "Scoop didn't add the test bucket" }
  scoop install tyldra-e2e/keynook | Out-Null
  if (-not (Test-Path (Join-Path $scoopRoot 'apps\keynook\current\keynook.exe'))) { Fail "Scoop didn't install keynook" }
  $shim = Join-Path $scoopRoot 'shims\keynook.exe'
  $installed = (& $shim --version).Trim()
  if ($installed -ne $version) { Fail "Scoop's keynook says $installed, not $version" }
  Ok "Scoop installs keynook $version"

  Publish-Manifest $newer
  $current = Join-Path $scoopRoot 'apps\keynook\current'
  Add-StandInCurl $current
  Remove-Item -LiteralPath $afterExitLog -ErrorAction SilentlyContinue
  & $shim update
  Wait-Until { Test-Finished } 'scoop update after keynook update'
  $updated = ((scoop export | Out-String | ConvertFrom-Json).apps | Where-Object Name -eq 'keynook').Version
  if ($updated -ne $newer) {
    Get-Content $afterExitLog | ForEach-Object { Write-Host "after-exit: $_" }
    Fail "keynook update left Scoop's keynook at $updated, not $newer"
  }
  Ok "keynook update takes Scoop's keynook from $version to $newer"

  Remove-Item -LiteralPath $afterExitLog -ErrorAction SilentlyContinue
  & $shim uninstall --yes
  # Done once the PowerShell keynook left behind has finished; asking Scoop before then
  # races its removal of the bucket.
  Wait-Until { Test-Finished } 'scoop uninstall after keynook uninstall'
  if (Test-Path (Join-Path $scoopRoot 'apps\keynook')) { Fail 'keynook uninstall left keynook in Scoop' }
  if (Test-Path (Join-Path $scoopRoot 'buckets\tyldra-e2e')) { Fail 'keynook uninstall left the bucket' }
  if (Test-Path $shim) { Fail "keynook uninstall left Scoop's shim" }
  if (Get-ChildItem (Join-Path $scoopRoot 'cache') -Filter 'keynook*' -ErrorAction SilentlyContinue) {
    Fail "keynook uninstall left Scoop's cached download"
  }
  Ok 'keynook uninstall removes keynook, its shim, its download and the bucket with Scoop'

  # --- install.ps1 ---------------------------------------------------------
  $wrong = '0' * 64
  foreach ($case in @{ sum = $sha; folder = 'script' }, @{ sum = $wrong; folder = 'script-wrong' }) {
    & $bash (Unix "$root/scripts/install-scripts.sh") $version $case.sum $case.sum $case.sum $case.sum $case.sum (Unix (Join-Path $serve $case.folder)) $base
  }
  $folder = Join-Path $env:LOCALAPPDATA 'Programs\keynook'
  $program = Join-Path $folder 'keynook.exe'
  function Get-UserPath { (Get-Item 'HKCU:\Environment').GetValue('Path', '', 'DoNotExpandEnvironmentNames') -split ';' }
  # The README's command, with this server's address.
  function Invoke-Script([string] $which, [switch] $fromCmd, [switch] $withCurl) {
    $PSNativeCommandUseErrorActionPreference = $false
    if ($withCurl) {
      # The README's curl command for the command prompt: Windows' own curl.exe saves the
      # script, which PowerShell then runs as a file. TEMP has a space in it, as under
      # C:\Users\Jane Doe, so an unquoted path would split there.
      $spaced = Join-Path $env:RUNNER_TEMP 'temp with space'
      New-Item -ItemType Directory -Force -Path $spaced | Out-Null
      $batch = Join-Path $env:RUNNER_TEMP 'install-curl.cmd'
      Set-Content -LiteralPath $batch -Value "@set `"TEMP=$spaced`"", "@curl -fsSLo `"%TEMP%\keynook-install.ps1`" $base/$which/install.ps1 && powershell -ExecutionPolicy Bypass -File `"%TEMP%\keynook-install.ps1`""
      cmd.exe /d /c $batch 2>&1 | Out-Host
    } elseif ($fromCmd) {
      # cmd.exe reads a batch file's line as it reads a typed one.
      $batch = Join-Path $env:RUNNER_TEMP 'install.cmd'
      Set-Content -LiteralPath $batch -Value "@powershell -ExecutionPolicy Bypass -c `"irm $base/$which/install.ps1 | iex`""
      cmd.exe /d /c $batch 2>&1 | Out-Host
    } else {
      # The README's first command, typed in a PowerShell that runs no script files, as
      # Windows starts it unless someone changed that.
      powershell.exe -ExecutionPolicy Restricted -c "irm $base/$which/install.ps1 | iex" 2>&1 | Out-Host
    }
    $script:scriptExit = $LASTEXITCODE
  }
  $receipt = Join-Path $env:APPDATA 'keynook\script-install'
  $pathBefore = (Get-UserPath) -join ';'
  Invoke-Script 'script-wrong'
  if ($scriptExit -eq 0 -or (Test-Path $folder) -or (Test-Path $receipt)) { Fail 'install.ps1 accepted a wrong checksum' }
  Ok "install.ps1 refuses a download that doesn't match its checksum"

  Invoke-Script 'script'
  if ($scriptExit -ne 0) { Fail 'install.ps1 failed' }
  $installed = (& $program --version).Trim()
  if ($installed -ne $version) { Fail "install.ps1's keynook says $installed, not $version" }
  if ((Get-UserPath) -notcontains $folder) { Fail "install.ps1 didn't add $folder to Path" }
  if ((Get-Content -LiteralPath $receipt -Raw) -ne "$program`n") { Fail "the receipt says $(Get-Content -LiteralPath $receipt -Raw)" }
  Invoke-Script 'script' -fromCmd
  if ($scriptExit -ne 0) { Fail 'install.ps1 failed when run again, from cmd.exe' }
  if (@((Get-UserPath) -eq $folder).Count -ne 1) { Fail "install.ps1 added $folder to Path twice" }
  if ((Get-ChildItem $folder -Force).Name -ne 'keynook.exe') { Fail "install.ps1 left $((Get-ChildItem $folder -Force).Name)" }
  Ok "install.ps1 installs keynook $version and its receipt, and again over itself from cmd.exe"
  Invoke-Script 'script' -withCurl
  if ($scriptExit -ne 0) { Fail "install.ps1 failed when cmd.exe's curl fetched it" }
  if ((& $program --version).Trim() -ne $version) { Fail "keynook isn't $version after the curl install" }
  if (@((Get-UserPath) -eq $folder).Count -ne 1) { Fail "the curl install added $folder to Path twice" }
  Ok 'install.ps1 installs again when curl.exe fetches it in cmd.exe'

  Add-StandInCurl $folder
  $before = (Get-FileHash -LiteralPath $program).Hash
  $PSNativeCommandUseErrorActionPreference = $false
  $said = (& $program update 2>&1 | Out-String) -replace '\s+', ' '
  $updateExit = $LASTEXITCODE
  $PSNativeCommandUseErrorActionPreference = $true
  if ($updateExit -eq 0 -or $said -notmatch "haven't signed it for updates yet") { Fail "an unsigned release says: $said" }
  if ((Get-FileHash -LiteralPath $program).Hash -ne $before) { Fail 'an unsigned release replaced keynook' }
  foreach ($file in 'curl.exe', 'feed.json') { Remove-Item -LiteralPath (Join-Path $folder $file) }
  if ((Get-ChildItem $folder -Force).Name -ne 'keynook.exe') { Fail "update left $((Get-ChildItem $folder -Force).Name)" }
  Ok "keynook update refuses a release that isn't signed for updates"

  Remove-Item -LiteralPath $afterExitLog -ErrorAction SilentlyContinue
  & $program uninstall --yes
  Wait-Until { Test-Finished } 'the end of keynook uninstall'
  if (Test-Path $folder) { Fail "keynook uninstall left $folder" }
  if (Test-Path $receipt) { Fail 'keynook uninstall left the receipt' }
  if (((Get-UserPath) -join ';').TrimEnd(';') -ne $pathBefore.TrimEnd(';')) { Fail "keynook uninstall left Path as $((Get-UserPath) -join ';')" }
  Ok 'keynook uninstall removes the program, its folder and its Path entry'
} finally {
  Stop-Process -Id $server.Id -ErrorAction SilentlyContinue
}
