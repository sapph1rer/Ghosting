# Builds, signs and lays out a release: target\dist\ holds the installer, the APK, update.json and the checksums.
#   .\deploy\release.ps1        asks once for the password of your signing keys (both live in %USERPROFILE%\.ghosting)
# Nothing is published here; that is deploy\publish.ps1.
$root = Split-Path $PSScriptRoot
$keys = "$env:USERPROFILE\.ghosting"
$dist = "$root\target\dist"
if (-not $env:JAVA_HOME) { $env:JAVA_HOME = 'C:\Program Files\Android\Android Studio\jbr' }
$iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
foreach ($f in $iscc, "$keys\ghosting-release.jks") { if (-not (Test-Path $f)) { throw "Missing: $f" } }

$version = (Select-String -Path "$root\desktop\Cargo.toml" -Pattern '^version = "([\d.]+)"').Matches[0].Groups[1].Value
if (-not (Select-String -Path "$root\android\app\build.gradle.kts" -SimpleMatch "versionName = `"$version`"" -Quiet)) { throw "The phone app isn't at $version." }

# A debug build: a release build of the engine needs the public key that this tool makes.
cargo build --manifest-path "$root\Cargo.toml" -p engine --example sign
if ($LASTEXITCODE) { throw 'The signing tool failed to build.' }
$sign = "$root\target\debug\examples\sign.exe"

$b = [Runtime.InteropServices.Marshal]::SecureStringToBSTR((Read-Host 'Password of the signing keys' -AsSecureString))
try { $pass = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($b) } finally { [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($b) }

# Runs one thing with the password in reach, and nothing else.
function Invoke-WithPassword([scriptblock]$what) {
    $env:GHOSTING_KEY_PASSWORD = $pass
    try { & $what; if ($LASTEXITCODE) { throw 'That failed. See the message above.' } } finally { Remove-Item Env:GHOSTING_KEY_PASSWORD -ErrorAction SilentlyContinue }
}
Invoke-WithPassword { & "$env:JAVA_HOME\bin\keytool.exe" -list -keystore "$keys\ghosting-release.jks" -storepass:env GHOSTING_KEY_PASSWORD | Out-Null }
Invoke-WithPassword { & $sign key "$keys\update.key" "$root\engine\update.pub" }

# A new folder each time, so nothing old gets out by accident.
if (Test-Path $dist) { Rename-Item $dist "dist-old-$(Get-Date -Format yyyyMMdd-HHmmss)" }
New-Item -ItemType Directory $dist | Out-Null

# The names of this computer's folders don't belong in a public program.
$env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=home --remap-path-prefix=$root=ghosting"
$env:CFLAGS_x86_64_pc_windows_msvc = "/d1trimfile:$env:USERPROFILE\" # the same for the parts written in C
cargo build --release --manifest-path "$root\Cargo.toml" --target-dir "$root\target" -p ghosting
$failed = $LASTEXITCODE
Remove-Item Env:RUSTFLAGS, Env:CFLAGS_x86_64_pc_windows_msvc
if ($failed) { throw 'The Windows build failed.' }
python -X utf8 "$PSScriptRoot\licenses.py" "$dist\third-party.txt"
if ($LASTEXITCODE) { throw 'The list of licences failed.' }
& $iscc /Qp "/DVersion=$version" "/DOut=$dist" "$PSScriptRoot\installer.iss"
if ($LASTEXITCODE) { throw 'The installer failed.' }

Invoke-WithPassword { & "$root\android\release.ps1" }
Copy-Item "$root\android\app\build\outputs\apk\release\app-release.apk" "$dist\Ghosting-$version-android.apk"

foreach ($f in "$root\target\release\ghosting.exe", "$root\target\aarch64-linux-android\release\libghosting_ffi.so", "$root\target\x86_64-linux-android\release\libghosting_ffi.so") {
    # Latin-1 keeps every byte one letter, so a plain search will do.
    $text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($f))
    foreach ($slash in '\', '/') {
        if ($text.IndexOf("Users$slash$env:USERNAME", [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "$f names this computer's user." }
    }
}
Invoke-WithPassword { & $sign note "$keys\update.key" $version $dist "windows=Ghosting-$version-windows-x64-setup.exe" "android=Ghosting-$version-android.apk" }
$sums = Get-ChildItem $dist -Include *.exe, *.apk -Recurse | ForEach-Object { "$((Get-FileHash $_).Hash.ToLower())  $($_.Name)`n" }
[IO.File]::WriteAllText("$dist\SHA256SUMS.txt", -join $sums) # sha256sum wants plain line ends
Write-Host "`nReady: $dist"
Get-ChildItem $dist | Format-Table Name, Length
