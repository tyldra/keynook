# Installs Keynook @VERSION@ on Windows, for you alone:
#
#   powershell -ExecutionPolicy Bypass -c "irm https://github.com/tyldra/keynook/releases/latest/download/install.ps1 | iex"
#
# It downloads this release's archive, checks it against the SHA-256 below, puts
# keynook.exe in %LOCALAPPDATA%\Programs\keynook, or in KEYNOOK_INSTALL_DIR, and
# adds that folder to your Path, unless KEYNOOK_NO_MODIFY_PATH is set. In
# Keynook's settings folder it leaves a receipt, script-install, with that
# program's path, so the program knows it may update itself. keynook uninstall
# removes all three.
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

  $work = Join-Path ([IO.Path]::GetTempPath()) "keynook-install-$([Guid]::NewGuid())"
  New-Item -ItemType Directory -Force -Path $work | Out-Null
  try {
    $name = "keynook-@VERSION@-$platform.zip"
    $archive = Join-Path $work $name
    Write-Host 'Downloading Keynook @VERSION@...'
    Invoke-WebRequest "@BASE@/$name" -OutFile $archive -UseBasicParsing
    # .NET, not Get-FileHash and Expand-Archive: Windows PowerShell doesn't find its own
    # modules when PowerShell 7 started the cmd.exe it runs in.
    $sha256 = [Security.Cryptography.SHA256]::Create()
    $stream = [IO.File]::OpenRead($archive)
    try { $actual = -join ($sha256.ComputeHash($stream) | ForEach-Object { $_.ToString('x2') }) }
    finally { $stream.Dispose(); $sha256.Dispose() }
    if ($actual -ne $expected) {
      throw "The download doesn't match its checksum, so nothing was installed."
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::ExtractToDirectory($archive, $work)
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
  # Last, so it never names a program that isn't there. Written without a byte-order mark.
  $settings = if ($env:KEYNOOK_CONFIG_DIR) { $env:KEYNOOK_CONFIG_DIR }
  elseif ($env:XDG_CONFIG_HOME -and [IO.Path]::IsPathRooted($env:XDG_CONFIG_HOME)) { Join-Path $env:XDG_CONFIG_HOME 'keynook' }
  else { Join-Path $env:APPDATA 'keynook' }
  try {
    New-Item -ItemType Directory -Force -Path $settings | Out-Null
    [IO.File]::WriteAllText((Join-Path $settings 'script-install'), (Get-Item -LiteralPath $program).FullName + "`n")
  } catch {
    Write-Host "Couldn't write $settings\script-install, so Keynook won't update itself."
  }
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
  Write-Host 'Add a key with keynook add NAME, then start programs with keynook run -- <command>.'
}
