# Builds the Rust core for Android (arm64 + x86_64 emulator) and regenerates the Kotlin bindings.
# Needs: Android NDK (SDK Manager > NDK), rustup targets aarch64-linux-android and x86_64-linux-android.
# No $ErrorActionPreference='Stop': Windows PowerShell treats cargo's progress on stderr as an error.
$root = Split-Path $PSScriptRoot
$sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { "$env:LOCALAPPDATA\Android\Sdk" }
$ndk = Get-ChildItem "$sdk\ndk" -ErrorAction SilentlyContinue | Sort-Object Name -Descending | Select-Object -First 1
if (-not $ndk) { throw "Android NDK not found under $sdk\ndk" }
$bin = "$($ndk.FullName)\toolchains\llvm\prebuilt\windows-x86_64\bin"
$api = 26
$abis = @{ 'aarch64-linux-android' = 'arm64-v8a'; 'x86_64-linux-android' = 'x86_64' }

foreach ($t in $abis.Keys) {
    $clang = "$bin\$t$api-clang.cmd"
    $u = $t.ToUpper().Replace('-', '_')
    $l = $t.Replace('-', '_')
    Set-Item "env:CARGO_TARGET_${u}_LINKER" $clang
    # 16 KB page alignment, required by Google Play for Android 15+ devices.
    # And the names of this computer's folders don't belong in a public program.
    Set-Item "env:CARGO_TARGET_${u}_RUSTFLAGS" "-C link-arg=-Wl,-z,max-page-size=16384 --remap-path-prefix=$env:USERPROFILE=home"
    Set-Item "env:CC_$l" $clang
    Set-Item "env:AR_$l" "$bin\llvm-ar.exe"
}
# Both in one go, so they are compiled side by side.
$targets = $abis.Keys | ForEach-Object { '--target'; $_ }
cargo build -p ghosting-ffi --release @targets --manifest-path "$root\Cargo.toml"
if ($LASTEXITCODE) { throw "cargo build failed" }
foreach ($t in $abis.Keys) {
    $out = "$PSScriptRoot\app\src\main\jniLibs\$($abis[$t])"
    New-Item -ItemType Directory -Force $out | Out-Null
    Copy-Item "$root\target\$t\release\libghosting_ffi.so" $out -Force
}

# Bindings come from the host debug build (unstripped, so UniFFI can read its metadata).
cargo build -p ghosting-ffi --manifest-path "$root\Cargo.toml"
cargo run -p ghosting-ffi --bin uniffi-bindgen --manifest-path "$root\Cargo.toml" -- generate --library "$root\target\debug\ghosting_ffi.dll" --language kotlin --out-dir "$PSScriptRoot\app\src\main\java"
if ($LASTEXITCODE) { throw "uniffi-bindgen failed" }
