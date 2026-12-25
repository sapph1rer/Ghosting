# Builds the real, signed app. The first run makes your signing key; keep that file and its password safe:
# without them the installed app can never be updated again, only removed and installed anew.
param([string]$Keystore = "$env:USERPROFILE\.ghosting\ghosting-release.jks")
if (-not $env:JAVA_HOME) { $env:JAVA_HOME = 'C:\Program Files\Android\Android Studio\jbr' }

function Read-Password($text) {
    $p = [Runtime.InteropServices.Marshal]::SecureStringToBSTR((Read-Host $text -AsSecureString))
    try { [Runtime.InteropServices.Marshal]::PtrToStringBSTR($p) } finally { [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($p) }
}

$new = -not (Test-Path $Keystore)
try {
    # The caller may have set it already; then nothing is asked.
    $pass = $env:GHOSTING_KEY_PASSWORD
    if (-not $pass) {
        $pass = Read-Password $(if ($new) { 'New password for the signing key (12+ characters)' } else { 'Password of the signing key' })
        if ($new -and $pass.Length -lt 12) { throw 'Too short: use at least 12 characters.' }
        if ($new -and $pass -cne (Read-Password 'The same password again')) { throw "Passwords don't match." }
    }
    $env:GHOSTING_KEY_PASSWORD = $pass
    $env:GHOSTING_KEYSTORE = $Keystore
    if ($new) {
        New-Item -ItemType Directory -Force (Split-Path $Keystore) | Out-Null
        & "$env:JAVA_HOME\bin\keytool.exe" -genkeypair -keystore $Keystore -storetype PKCS12 -storepass:env GHOSTING_KEY_PASSWORD -alias ghosting -keyalg RSA -keysize 4096 -validity 18250 -dname 'CN=Ghosting'
        if ($LASTEXITCODE) { throw 'keytool failed.' }
    }
    # Nothing that doesn't sign gets to see the password.
    Remove-Item Env:GHOSTING_KEY_PASSWORD
    & "$PSScriptRoot\build-rust.ps1"
    if ($LASTEXITCODE) { throw 'The Rust build failed.' }
    $env:GHOSTING_KEY_PASSWORD = $pass
    # No daemon: it would keep the password in memory.
    & "$PSScriptRoot\gradlew.bat" -p $PSScriptRoot --no-daemon assembleRelease
    if ($LASTEXITCODE) { throw 'The Android build failed.' }
} finally {
    Remove-Item Env:GHOSTING_KEY_PASSWORD, Env:GHOSTING_KEYSTORE -ErrorAction SilentlyContinue
}
Write-Host "`nDone: $PSScriptRoot\app\build\outputs\apk\release\app-release.apk"
if ($new) { Write-Host "Your signing key: $Keystore`nCopy it to a second safe place now." }
