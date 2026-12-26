# Builds the relay for Linux on this PC (WSL, Ubuntu 24.04) and installs or updates it on the VPS (Ubuntu 24.04, x86_64).
#   .\deploy\push.ps1 root@203.0.113.5
param(
    [Parameter(Mandatory)][ValidatePattern('^[\w.-]+@[\w.:-]+$')][string]$Server,
    [ValidatePattern('^[a-z0-9.-]+$')][string]$Domain = 'ghostrelay.link',
    [ValidateRange(1, 65535)][int]$Port = 22,
    [switch]$Ntfy
)
$env:WSL_UTF8 = '1'
$root = Split-Path $PSScriptRoot
wsl.exe -d Ubuntu-24.04 -u root --cd $root -- bash deploy/build.sh
if ($LASTEXITCODE) { throw 'The Linux build failed.' }

$files = 'relay', 'setup.sh', 'Caddyfile', 'ghosting-relay.service', 'guard.nft', 'dashboard.sh', 'turnserver.conf', 'coturn.conf', 'ghosting-guard.service', 'ntfy-server.yml' | ForEach-Object {
    if ($_ -eq 'relay') { "$root\target\linux\relay" } else { "$PSScriptRoot\$_" }
}
ssh -p $Port $Server 'mkdir -p -m 700 ghosting-setup'
if ($LASTEXITCODE) { throw "Couldn't reach $Server." }
scp -q -P $Port $files "${Server}:ghosting-setup/"
if ($LASTEXITCODE) { throw 'The upload failed.' }
$sudo = if ($Server -like 'root@*') { '' } else { 'sudo ' }
ssh -t -p $Port $Server "${sudo}bash ghosting-setup/setup.sh $Domain $(if ($Ntfy) { '--ntfy' })"
if ($LASTEXITCODE) { throw 'The setup stopped before the end. See the message above.' }
