<#
Tests a Windows release archive the way Scoop and winget users get it, on a
GitHub Actions runner: it serves the archive over HTTP, installs it with Scoop
from a bucket holding scripts/scoop-manifest.sh's manifest, and with winget
from scripts/winget-manifest.sh's manifests, and runs keynook uninstall from
each. That uninstall hands the removal to a PowerShell that waits for keynook
to end, so the test waits for the package manager to finish and checks that
nothing is left: the program, Scoop's shim, cached download and bucket, and
winget's package folder and command link.

  pwsh -File scripts/e2e-installers.ps1 -Archive <keynook-<version>-windows-<arch>.zip>

It runs only with CI=true and KEYNOOK_E2E_REAL=1, like the real part of
scripts/e2e-test.sh: keynook uninstall deletes the keys of whoever runs it.
#>
param([Parameter(Mandatory)] [string] $Archive)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

if ($env:CI -ne 'true' -or $env:KEYNOOK_E2E_REAL -ne '1') {
  Write-Host 'e2e-installers: skipped: runs only on a CI runner with KEYNOOK_E2E_REAL=1'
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
  (Test-Path $afterExitLog) -and ((Get-Content -LiteralPath $afterExitLog -Raw) -match '(?m)^Done\.\s*
$bash = Join-Path $env:ProgramFiles 'Git\bin\bash.exe'
$archive = (Resolve-Path $Archive).Path
$name = Split-Path -Leaf $archive
if ($name -notmatch '^keynook-(\d+\.\d+\.\d+)-windows-(x86_64|aarch64)\.zip$') { Fail "not a Windows release archive: $name" }
$version = $Matches[1]
$sha = (Get-FileHash -Algorithm SHA256 -LiteralPath $archive).Hash.ToLowerInvariant()
function Unix([string] $path) { $path -replace '\\', '/' }

# The archive over HTTP, as GitHub serves a release's. The manifests name both
# architectures, so both names serve this one; each package manager picks this
# machine's.
$serve = Join-Path $env:RUNNER_TEMP 'installers-serve'
New-Item -ItemType Directory -Force $serve | Out-Null
foreach ($arch in 'x86_64', 'aarch64') {
  Copy-Item -LiteralPath $archive (Join-Path $serve "keynook-$version-windows-$arch.zip")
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
    Invoke-RestMethod https://get.scoop.sh -OutFile $installer
    & $installer -RunAsAdmin | Out-Null
  }
  $env:Path = "$(Join-Path $scoopRoot 'shims');$env:Path"
  $bucket = Join-Path $env:RUNNER_TEMP 'tyldra-e2e-bucket'
  New-Item -ItemType Directory -Force (Join-Path $bucket 'bucket') | Out-Null
  $manifest = & $bash (Unix "$root/scripts/scoop-manifest.sh") $version $sha $sha $base
  Set-Content -LiteralPath (Join-Path $bucket 'bucket\keynook.json') -Value ($manifest -join "`n") -Encoding utf8NoBOM
  git -C $bucket init --quiet
  git -C $bucket add bucket
  git -C $bucket -c user.name=e2e -c user.email=e2e@example.invalid commit --quiet -m 'Keynook'
  # Scoop clones a bucket, and takes a folder only as a file:/// address.
  scoop bucket add tyldra-e2e "file:///$(Unix $bucket)" | Out-Null
  if (-not ((scoop bucket list).Name -contains 'tyldra-e2e')) { Fail "Scoop didn't add the test bucket" }
  scoop install tyldra-e2e/keynook | Out-Null
  if (-not (Test-Path (Join-Path $scoopRoot 'apps\keynook\current\keynook.exe'))) { Fail "Scoop didn't install keynook" }
  $shim = Join-Path $scoopRoot 'shims\keynook.exe'
  $installed = (& $shim --version).Trim()
  if ($installed -ne $version) { Fail "Scoop's keynook says $installed, not $version" }
  Ok "Scoop installs keynook $version"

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

  # --- winget --------------------------------------------------------------
  if (-not (Get-Command winget -ErrorAction SilentlyContinue)) {
    # Some runner images have no winget; Microsoft's module installs it.
    Install-PSResource -Name Microsoft.WinGet.Client -Repository PSGallery -TrustRepository -Scope CurrentUser -Quiet
    Import-Module Microsoft.WinGet.Client
    Repair-WinGetPackageManager -AllUsers -Latest
    $env:Path = "$env:Path;$(Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps')"
  }
  winget settings --enable LocalManifestFiles | Out-Null
  $manifests = Join-Path $env:RUNNER_TEMP 'winget-manifests'
  & $bash (Unix "$root/scripts/winget-manifest.sh") $version $sha $sha (Unix $manifests) $base
  winget install --manifest $manifests --silent --disable-interactivity --accept-source-agreements --accept-package-agreements | Out-Null
  $link = Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Links\keynook.exe'
  $packages = Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Packages'
  $installed = (& $link --version).Trim()
  if ($installed -ne $version) { Fail "winget's keynook says $installed, not $version" }
  Ok "winget installs keynook $version"

  Remove-Item -LiteralPath $afterExitLog -ErrorAction SilentlyContinue
  & $link uninstall --yes
  Wait-Until { Test-Finished } 'winget uninstall after keynook uninstall'
  if (Test-Path $link) { Fail "keynook uninstall left winget's command link" }
  if (Get-ChildItem $packages -Filter 'Tyldra.Keynook_*' -ErrorAction SilentlyContinue) { Fail "keynook uninstall left winget's package folder" }
  Ok "keynook uninstall removes keynook, its command and its package folder with winget"
} finally {
  Stop-Process -Id $server.Id -ErrorAction SilentlyContinue
}
)
}
$root = Split-Path -Parent $PSScriptRoot
$bash = Join-Path $env:ProgramFiles 'Git\bin\bash.exe'
$archive = (Resolve-Path $Archive).Path
$name = Split-Path -Leaf $archive
if ($name -notmatch '^keynook-(\d+\.\d+\.\d+)-windows-(x86_64|aarch64)\.zip$') { Fail "not a Windows release archive: $name" }
$version = $Matches[1]
$sha = (Get-FileHash -Algorithm SHA256 -LiteralPath $archive).Hash.ToLowerInvariant()
function Unix([string] $path) { $path -replace '\\', '/' }

# The archive over HTTP, as GitHub serves a release's. The manifests name both
# architectures, so both names serve this one; each package manager picks this
# machine's.
$serve = Join-Path $env:RUNNER_TEMP 'installers-serve'
New-Item -ItemType Directory -Force $serve | Out-Null
foreach ($arch in 'x86_64', 'aarch64') {
  Copy-Item -LiteralPath $archive (Join-Path $serve "keynook-$version-windows-$arch.zip")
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
    Invoke-RestMethod https://get.scoop.sh -OutFile $installer
    & $installer -RunAsAdmin | Out-Null
  }
  $env:Path = "$(Join-Path $scoopRoot 'shims');$env:Path"
  $bucket = Join-Path $env:RUNNER_TEMP 'tyldra-e2e-bucket'
  New-Item -ItemType Directory -Force (Join-Path $bucket 'bucket') | Out-Null
  $manifest = & $bash (Unix "$root/scripts/scoop-manifest.sh") $version $sha $sha $base
  Set-Content -LiteralPath (Join-Path $bucket 'bucket\keynook.json') -Value ($manifest -join "`n") -Encoding utf8NoBOM
  git -C $bucket init --quiet
  git -C $bucket add bucket
  git -C $bucket -c user.name=e2e -c user.email=e2e@example.invalid commit --quiet -m 'Keynook'
  # Scoop clones a bucket, and takes a folder only as a file:/// address.
  scoop bucket add tyldra-e2e "file:///$(Unix $bucket)" | Out-Null
  if (-not ((scoop bucket list).Name -contains 'tyldra-e2e')) { Fail "Scoop didn't add the test bucket" }
  scoop install tyldra-e2e/keynook | Out-Null
  if (-not (Test-Path (Join-Path $scoopRoot 'apps\keynook\current\keynook.exe'))) { Fail "Scoop didn't install keynook" }
  $shim = Join-Path $scoopRoot 'shims\keynook.exe'
  $installed = (& $shim --version).Trim()
  if ($installed -ne $version) { Fail "Scoop's keynook says $installed, not $version" }
  Ok "Scoop installs keynook $version"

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

  # --- winget --------------------------------------------------------------
  if (-not (Get-Command winget -ErrorAction SilentlyContinue)) {
    # Some runner images have no winget; Microsoft's module installs it.
    Install-PSResource -Name Microsoft.WinGet.Client -Repository PSGallery -TrustRepository -Scope CurrentUser -Quiet
    Import-Module Microsoft.WinGet.Client
    Repair-WinGetPackageManager -AllUsers -Latest
    $env:Path = "$env:Path;$(Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps')"
  }
  winget settings --enable LocalManifestFiles | Out-Null
  $manifests = Join-Path $env:RUNNER_TEMP 'winget-manifests'
  & $bash (Unix "$root/scripts/winget-manifest.sh") $version $sha $sha (Unix $manifests) $base
  winget install --manifest $manifests --silent --disable-interactivity --accept-source-agreements --accept-package-agreements | Out-Null
  $link = Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Links\keynook.exe'
  $packages = Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Packages'
  $installed = (& $link --version).Trim()
  if ($installed -ne $version) { Fail "winget's keynook says $installed, not $version" }
  Ok "winget installs keynook $version"

  Remove-Item -LiteralPath $afterExitLog -ErrorAction SilentlyContinue
  & $link uninstall --yes
  Wait-Until { Test-Finished } 'winget uninstall after keynook uninstall'
  if (Test-Path $link) { Fail "keynook uninstall left winget's command link" }
  if (Get-ChildItem $packages -Filter 'Tyldra.Keynook_*' -ErrorAction SilentlyContinue) { Fail "keynook uninstall left winget's package folder" }
  Ok "keynook uninstall removes keynook, its command and its package folder with winget"
} finally {
  Stop-Process -Id $server.Id -ErrorAction SilentlyContinue
}
