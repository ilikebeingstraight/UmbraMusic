# Puts a release's files together in dist\, ready to be added to a release on GitHub:
#   Umbra-Setup-<version>.exe           the app, which installs itself when it has this name
#   umbra-music-portable-<version>.zip  the app without installing; updates come from it too
# Build first: cargo build --release. -Exe takes another build.
param([string]$Exe)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
if (-not $Exe) { $Exe = "$root\target\release\umbra-music.exe" }
$version = (Select-String -Path "$root\Cargo.toml" -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$dist = "$root\dist"
$pack = "$dist\portable"
New-Item -ItemType Directory -Force $pack | Out-Null
Copy-Item $Exe "$dist\Umbra-Setup-$version.exe" -Force
Copy-Item $Exe "$pack\umbra-music.exe" -Force
Copy-Item "$root\installer\portable.txt", "$root\README.md" $pack -Force
Copy-Item "$root\LICENSE" "$pack\LICENSE.txt" -Force
$zip = "$dist\umbra-music-portable-$version.zip"
if (Test-Path $zip) { Remove-Item $zip -Confirm:$false }
Compress-Archive -Path "$pack\*" -DestinationPath $zip -CompressionLevel Optimal
Remove-Item -Recurse $pack -Confirm:$false
Get-ChildItem $dist -File | ForEach-Object { '{0}  {1:N1} MB  {2}' -f $_.Name, ($_.Length / 1MB), (Get-FileHash $_.FullName).Hash.ToLower() }
