# Installs PaperZ on Windows from its GitHub release.
#
#   irm https://raw.githubusercontent.com/minh-1105/Paperz/main/install.ps1 | iex
#
# From cmd:
#
#   powershell -NoProfile -ExecutionPolicy Bypass -Command "irm https://raw.githubusercontent.com/minh-1105/Paperz/main/install.ps1 | iex"
#
# A given version, or only download and check the installer:
#
#   & ([scriptblock]::Create((irm https://raw.githubusercontent.com/minh-1105/Paperz/main/install.ps1))) -Version v0.1.0
#   & ([scriptblock]::Create((irm https://raw.githubusercontent.com/minh-1105/Paperz/main/install.ps1))) -DownloadOnly
#
# The installer is checked against the release's SHA256SUMS.txt before it runs. It installs
# for the current user (no administrator rights needed), silently.

param(
    # A release tag such as v0.1.0. Default: the newest release, previews included.
    [string]$Version = $env:PAPERZ_VERSION,
    # Download and check the installer, print its path, and do not run it.
    [switch]$DownloadOnly
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'  # Invoke-WebRequest is far slower with the progress bar.
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

$repo = 'minh-1105/Paperz'
$api = "https://api.github.com/repos/$repo/releases"
$headers = @{ 'User-Agent' = 'paperz-install'; 'Accept' = 'application/vnd.github+json' }

if (-not [Environment]::Is64BitOperatingSystem) {
    throw 'PaperZ needs 64-bit Windows.'
}

if ($Version) {
    try {
        $release = Invoke-RestMethod -Uri "$api/tags/$Version" -Headers $headers
    } catch {
        throw "No PaperZ release $Version. See https://github.com/$repo/releases"
    }
} else {
    # /releases/latest skips previews, so take the newest of the list instead.
    # Kept in a variable first: Windows PowerShell 5.1 passes the whole JSON array down a
    # pipeline as one object.
    $releases = Invoke-RestMethod -Uri "$($api)?per_page=10" -Headers $headers
    $release = $releases | Where-Object { -not $_.draft } | Select-Object -First 1
    if (-not $release) { throw "No PaperZ release found at https://github.com/$repo/releases" }
}

$installer = $release.assets | Where-Object { $_.name -like '*_x64-setup.exe' } | Select-Object -First 1
$sums = $release.assets | Where-Object { $_.name -eq 'SHA256SUMS.txt' } | Select-Object -First 1
if (-not $installer) { throw "Release $($release.tag_name) has no Windows installer." }
if (-not $sums) { throw "Release $($release.tag_name) has no SHA256SUMS.txt to check the installer against." }

$dir = Join-Path ([IO.Path]::GetTempPath()) ("paperz-install-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $dir | Out-Null
$exe = Join-Path $dir $installer.name

Write-Host "Downloading PaperZ $($release.tag_name) ($([math]::Round($installer.size / 1MB, 1)) MB)..."
Invoke-WebRequest -Uri $installer.browser_download_url -OutFile $exe -Headers $headers -UseBasicParsing
$sumText = (Invoke-WebRequest -Uri $sums.browser_download_url -Headers $headers -UseBasicParsing).Content
if ($sumText -is [byte[]]) { $sumText = [Text.Encoding]::UTF8.GetString($sumText) }

$expected = $null
foreach ($line in ($sumText -split "`r?`n")) {
    $parts = $line.Trim() -split '\s+\*?', 2
    if ($parts.Count -eq 2 -and $parts[1] -eq $installer.name) { $expected = $parts[0].ToLowerInvariant() }
}
if (-not $expected) { throw "SHA256SUMS.txt has no line for $($installer.name)." }
$actual = (Get-FileHash -Path $exe -Algorithm SHA256).Hash.ToLowerInvariant()
if ($actual -ne $expected) {
    Remove-Item -Recurse -Force $dir
    throw "Checksum mismatch for $($installer.name): expected $expected, got $actual. Nothing was installed."
}
Write-Host "Checksum OK ($actual)."

if ($DownloadOnly) {
    Write-Host "Installer saved to $exe"
    return
}

Write-Host 'Installing...'
$process = Start-Process -FilePath $exe -ArgumentList '/S' -Wait -PassThru
Remove-Item -Recurse -Force $dir
if ($process.ExitCode -ne 0) { throw "The installer exited with code $($process.ExitCode)." }
Write-Host "PaperZ $($release.tag_name) is installed. Open it from the Start menu."
