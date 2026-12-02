# Installs Keynook @VERSION@ on Windows, for you alone:
#
#   powershell -ExecutionPolicy Bypass -c "irm https://github.com/tyldra/keynook/releases/latest/download/install.ps1 | iex"
#
# It downloads this release's archive, checks it against the SHA-256 below, puts
# keynook.exe in %LOCALAPPDATA%\Programs\keynook, or in KEYNOOK_INSTALL_DIR, and
# adds that folder to your Path, unless KEYNOOK_NO_MODIFY_PATH is set. keynook
# update updates that copy; keynook uninstall removes it and the Path entry.
#
# scripts/install-scripts.sh in tyldra/keynook fills in the version and the
# checksums; each release has its own copy.

# In a block of its own, so nothing it sets stays in the PowerShell it runs in.
& {
  $ErrorActionPreference = 'Stop'
  $ProgressPreference = 'SilentlyContinue'
  # Windows PowerShell may start without TLS 1.2, which GitHub needs.
  [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

  $machine = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
  switch ($machine) {
    'AMD64' { $platform = 'windows-x86_64'; $expected = '@SHA256_WINDOWS_X86_64@' }
    'ARM64' { $platform = 'windows-aarch64'; $expected = '@SHA256_WINDOWS_AARCH64@' }
    default { throw "There is no Keynook for $machine." }
  }

  $folder = if ($env:KEYNOOK_INSTALL_DIR) { $env:KEYNOOK_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'Programs\keynook' }
  $program = Join-Path $folder 'keynook.exe'
  $existing = Get-Command keynook.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
  if ($existing -and $existing.Source -ne $program) {
    throw "Keynook is already installed, at $($existing.Source). Update it with: keynook update"
  }

  $work = Join-Path ([IO.Path]::GetTempPath()) "keynook-install-$PID"
  New-Item -ItemType Directory -Force -Path $work | Out-Null
  try {
    $name = "keynook-@VERSION@-$platform.zip"
    $archive = Join-Path $work $name
    Write-Host 'Downloading Keynook @VERSION@...'
    Invoke-WebRequest "@BASE@/$name" -OutFile $archive -UseBasicParsing
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $archive).Hash -ne $expected) {
      throw "The download doesn't match its checksum, so nothing was installed."
    }
    Expand-Archive -LiteralPath $archive -DestinationPath $work -Force
    New-Item -ItemType Directory -Force -Path $folder | Out-Null
    if (Test-Path -LiteralPath $program) {
      # A running program can be renamed but not replaced.
      $aside = Join-Path $folder 'keynook.old'
      Remove-Item -LiteralPath $aside -Force -ErrorAction SilentlyContinue
      Move-Item -LiteralPath $program -Destination $aside -Force
    }
    Move-Item -LiteralPath (Join-Path $work 'keynook.exe') -Destination $program -Force
  } finally {
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
  }
  # Gone now, unless a keynook.exe still runs from it.
  Remove-Item -LiteralPath (Join-Path $folder 'keynook.old') -Force -ErrorAction SilentlyContinue
  Write-Host "Installed $program."

  if (-not $env:KEYNOOK_NO_MODIFY_PATH) {
    $key = Get-Item -LiteralPath 'HKCU:\Environment'
    $path = [string]$key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
    if (($path -split ';' | ForEach-Object { $_.TrimEnd('\') }) -notcontains $folder.TrimEnd('\')) {
      $kept = @($path -split ';' | Where-Object { $_ }) + $folder
      Set-ItemProperty -LiteralPath 'HKCU:\Environment' -Name Path -Value ($kept -join ';') -Type ExpandString
      # Setting a variable this way, even to nothing, tells open programs that Path changed.
      [Environment]::SetEnvironmentVariable('KEYNOOK_INSTALL_DONE', $null, 'User')
    }
    if (($env:Path -split ';') -notcontains $folder) { $env:Path = "$env:Path;$folder" }
  }
  Write-Host 'Run keynook to finish: it offers to connect your terminals.'
}
