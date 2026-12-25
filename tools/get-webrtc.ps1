# LiveKit's build of libwebrtc for the desktop app's calls, checked against the hash we know. Needed once.
# (Its own build script would fetch it too, but unchecked, and into a path longer than Windows allows.)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$zip = Join-Path ([IO.Path]::GetTempPath()) "webrtc-$([guid]::NewGuid()).zip"
Invoke-WebRequest -UseBasicParsing 'https://github.com/livekit/rust-sdks/releases/download/webrtc-a6e4448/webrtc-win-x64-release.zip' -OutFile $zip
if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne '464C2AFF2FF84F78E08C205A21CFF82EF093A2532CF0BD800BB34347A0F0360C') { Remove-Item $zip; throw 'This is not the libwebrtc we expect' }
& "$env:SystemRoot\System32\tar.exe" -xf $zip -C $PSScriptRoot
if ($LASTEXITCODE) { throw 'Could not unpack it' }
if (Test-Path "$PSScriptRoot\webrtc") { Remove-Item -Recurse "$PSScriptRoot\webrtc" }
Rename-Item "$PSScriptRoot\win-x64-release" webrtc
Remove-Item $zip
