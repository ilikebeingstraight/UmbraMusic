# Puts a release's files together in dist\, ready to be added to a release on GitHub:
#   Umbra-Setup-<version>.exe           the app, which installs itself when it has this name
#   umbra-music-portable-<version>.zip  the app without installing; updates come from it too
# Build first: cargo build --release. -Exe takes another build.
param([string]$Exe)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
if (-not $Exe) { $Exe = "$root\target\release\umbra-music.exe" }
# Every file the app asks Windows for as it starts has to be part of Windows: this PC may have others.
$text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($Exe))
if ($text.Contains('WebView2Loader')) { throw 'The app needs WebView2Loader.dll, which most PCs lack.' }
$objdump = Get-Command objdump -ErrorAction SilentlyContinue
if ($objdump) {
    & $objdump.Source -p $Exe | Select-String 'DLL Name: (.+)$' | ForEach-Object { $_.Matches[0].Groups[1].Value.Trim() } | Sort-Object -Unique |
        Where-Object { $_ -notlike 'api-ms-win-*' -and -not (Test-Path "$env:SystemRoot\System32\$_") } |
        ForEach-Object { throw "The app needs $_, which isn't part of Windows." }
}
$version = (Select-String -Path "$root\Cargo.toml" -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$dist = "$root\dist"
$pack = "$dist\portable"
New-Item -ItemType Directory -Force $pack | Out-Null
Copy-Item $Exe "$dist\Umbra-Setup-$version.exe" -Force
Copy-Item $Exe "$pack\umbra-music.exe" -Force
Copy-Item "$root\installer\portable.txt", "$root\README.md", "$root\NOTICE.md" $pack -Force
Copy-Item "$root\LICENSE" "$pack\LICENSE.txt" -Force
$zip = "$dist\umbra-music-portable-$version.zip"
if (Test-Path $zip) { Remove-Item $zip -Confirm:$false }
Compress-Archive -Path "$pack\*" -DestinationPath $zip -CompressionLevel Optimal
Remove-Item -Recurse $pack -Confirm:$false
Get-ChildItem $dist -File | ForEach-Object { '{0}  {1:N1} MB  {2}' -f $_.Name, ($_.Length / 1MB), (Get-FileHash $_.FullName).Hash.ToLower() }
