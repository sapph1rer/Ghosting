# Google's protoc from crates.io, checked by cargo against the registry's checksum. Needed once, to build libsignal.
$ErrorActionPreference = 'Stop'
$dir = Join-Path ([IO.Path]::GetTempPath()) "protoc-$([guid]::NewGuid())"
New-Item -ItemType Directory "$dir\src" | Out-Null
"[package]`nname='x'`nversion='0.1.0'`nedition='2021'`n[dependencies]`nprotoc-bin-vendored-win32='=3.3.0'`n[workspace]" | Set-Content "$dir\Cargo.toml" -Encoding ascii
'fn main() {}' | Set-Content "$dir\src\main.rs" -Encoding ascii
cargo fetch --manifest-path "$dir\Cargo.toml"
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
Copy-Item (Get-Item "$cargo\registry\src\*\protoc-bin-vendored-win32-3.3.0\bin\protoc.exe" | Select-Object -First 1) "$PSScriptRoot\protoc.exe"
Remove-Item -Recurse $dir
