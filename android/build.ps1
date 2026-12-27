# Builds Umbra for Android on this PC and signs it with the debug key.
#   android\build.ps1            the APK, in android\out\
#   android\build.ps1 -Check     only whether the Rust side compiles
#   android\build.ps1 -Java      only the Java side, with the library built last time
#   android\build.ps1 -Dev       debuggable, installed separately as music.umbra.app.dev
#   android\build.ps1 -Bundle -LastUploadedCode 0   also build an AAB, with the same signing as the APK
# Use the highest uploaded code after the first bundle. -VersionCode can supply a larger CI build number.
param([switch]$Check, [switch]$Java, [switch]$Dev, [int]$Jobs = 3, [switch]$Bundle,
      [ValidateRange(1,2100000000)][int]$VersionCode, [ValidateRange(0,2100000000)][int]$LastUploadedCode)
$ErrorActionPreference = 'Stop'
if ($Bundle -and ($Dev -or !$PSBoundParameters.ContainsKey('LastUploadedCode'))) {
    throw '-Bundle needs -LastUploadedCode and a release build'
}
$root = Split-Path $PSScriptRoot -Parent
$sdk = 'C:\Android\Sdk'
$ndk = "$sdk\ndk\27.2.12479018"
$bin = "$ndk\toolchains\llvm\prebuilt\windows-x86_64\bin"
$env:JAVA_HOME = 'C:\Android\jdk-17'   # the java on PATH is version 8
$env:ANDROID_HOME = $sdk
$env:ANDROID_NDK_HOME = $ndk

function Invoke-Step([string]$what, [scriptblock]$do) {
    Write-Host "== $what"
    & $do
    if ($LASTEXITCODE -ne 0) { throw "$what failed ($LASTEXITCODE)" }
}

function Assert-UmbraLibrary([string]$path, [string]$prefix = '') {
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead($path)
    try {
        $library = $zip.GetEntry("${prefix}lib/arm64-v8a/libumbra_music.so")
        if (!$library -or !$library.Length) { throw "Missing ARM64 libumbra_music.so in $path" }
    } finally { $zip.Dispose() }
}

# clang.exe itself, not the .cmd: no quoting trouble and no 8 KB limit on the command line.
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = "$bin\clang.exe"
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS = @(
    '-Clink-arg=--target=aarch64-linux-android26'
    '-Clink-arg=-Wl,-z,max-page-size=16384'      # phones with 16 KB pages
    '-Clink-arg=-Wl,-z,common-page-size=16384'
    '-Clink-arg=-Wl,-z,defs'                     # a missing symbol fails here, not on the phone
    '-Clink-arg=-Wl,--build-id'
    '-Clink-arg=-lc++abi'                        # c++_static alone leaves __cxa_* out
) -join ' '
$env:CC_aarch64_linux_android = "$bin\aarch64-linux-android26-clang.cmd"
$env:CXX_aarch64_linux_android = "$bin\aarch64-linux-android26-clang++.cmd"
$env:AR_aarch64_linux_android = "$bin\llvm-ar.exe"
$env:RANLIB_aarch64_linux_android = "$bin\llvm-ranlib.exe"
$env:CXXSTDLIB_aarch64_linux_android = 'c++_static'

Push-Location $root
try {
    if ($Check) {
        Invoke-Step 'check' { cargo check --lib --target aarch64-linux-android --profile quick -j $Jobs --message-format short }
        return
    }
    if (-not $Java) {
        # One heavy build at a time: this profile has a lock of its own, beside the PC's.
        $until = (Get-Date).AddMinutes(8)
        while (Get-Process rustc -ErrorAction SilentlyContinue) {
            if ((Get-Date) -gt $until) { Write-Host 'Another build has been running for 8 minutes. Call this again when it is done.'; exit 75 }
            Start-Sleep 5
        }
        Invoke-Step 'library' { cargo rustc --lib --crate-type cdylib --target aarch64-linux-android --profile android -j $Jobs }
    }
    $built = "$root\target\aarch64-linux-android\android\libumbra_music.so"
    $jni = "$PSScriptRoot\app\src\main\jniLibs\arm64-v8a"
    New-Item -ItemType Directory -Force $jni | Out-Null
    $so = "$jni\libumbra_music.so"
    Invoke-Step 'strip' { & "$bin\llvm-strip.exe" --strip-unneeded -o $so $built }

    # What would only show on a phone.
    $load = & "$bin\llvm-readelf.exe" -lW $so | Select-String '^\s+LOAD'
    if ($load | Where-Object { $_ -notmatch '0x4000\s*$' }) { throw 'a segment is not aligned to 16 KB' }
    $needs = & "$bin\llvm-readelf.exe" -dW $so | Select-String 'NEEDED' | ForEach-Object { $_ -replace '.*\[(.*)\].*', '$1' }
    $known = 'libandroid.so','libaaudio.so','libc.so','libdl.so','libEGL.so','libGLESv2.so','libGLESv3.so','liblog.so','libm.so','libmediandk.so','libOpenSLES.so','libz.so','libnativewindow.so'
    $odd = $needs | Where-Object { $_ -notin $known }
    if ($odd) { throw "the library wants $($odd -join ', '), which phones don't have" }
    $gives = & "$bin\llvm-nm.exe" -D --defined-only $so
    foreach ($name in 'ANativeActivity_onCreate', 'JNI_OnLoad') {
        if (-not ($gives | Select-String " T $name$")) { throw "$name is missing: Android couldn't start it" }
    }

    # The usual debug key. Keep it: a phone only takes an update signed with the same one.
    $key = if ($env:UMBRA_KEYSTORE) { $env:UMBRA_KEYSTORE } else { "$env:USERPROFILE\.android\debug.keystore" }
    if (-not (Test-Path $key)) {
        New-Item -ItemType Directory -Force (Split-Path $key) | Out-Null
        Invoke-Step 'debug key' { & "$env:JAVA_HOME\bin\keytool.exe" -genkeypair -keystore $key -storepass android -keypass android -alias androiddebugkey -dname 'CN=Android Debug,O=Android,C=US' -keyalg RSA -keysize 2048 -validity 10000 }
    }
    $env:UMBRA_KEYSTORE = $key
    $version = (Select-String -Path "$root\Cargo.toml" -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
    $variant = if ($Dev) { 'debug' } else { 'release' }
    $tasks = if ($Dev) { @(':app:assembleDebug') } else { @(':app:assembleRelease') }
    $arguments = @($tasks) + @('--offline', '--no-daemon', '--console=plain', "-PumbraVersion=$version")
    if ($Bundle) { $arguments += ':app:bundleRelease' }
    if ($PSBoundParameters.ContainsKey('VersionCode')) { $arguments += "-PumbraCode=$VersionCode" }
    if ($PSBoundParameters.ContainsKey('LastUploadedCode')) { $arguments += "-PumbraLastCode=$LastUploadedCode" }
    Invoke-Step 'apk' { & 'C:\Android\gradle-8.10.2\bin\gradle.bat' -p $PSScriptRoot @arguments }

    $out = "$PSScriptRoot\out"; New-Item -ItemType Directory -Force $out | Out-Null
    $outputs = "$PSScriptRoot\app\build\outputs"
    $apk = if ($Dev) { "$out\umbra-$version-arm64-dev.apk" } else { "$out\umbra-$version-arm64.apk" }
    $builtApk = "$outputs\apk\$variant\app-$variant.apk"
    Assert-UmbraLibrary $builtApk
    Copy-Item -LiteralPath $builtApk -Destination $apk -Force
    Invoke-Step 'aligned' { & "$sdk\build-tools\35.0.0\zipalign.exe" -c -P 16 4 $apk }
    Invoke-Step 'signed' { & "$sdk\build-tools\35.0.0\apksigner.bat" verify $apk }
    if ($Bundle) {
        $aab = "$outputs\bundle\release\app-release.aab"
        Assert-UmbraLibrary $aab 'base/'
        Copy-Item -LiteralPath $aab -Destination "$out\umbra-$version-arm64.aab" -Force
    }
    '{0}  APK {1:N1} MB, library {2:N1} MB' -f $apk, ((Get-Item $apk).Length / 1MB), ((Get-Item $so).Length / 1MB)
} finally { Pop-Location }
