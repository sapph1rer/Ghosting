# Puts what release.ps1 made on the website and on GitHub (installer, APK, build details and signed checksums).
# The source has to be on GitHub already: the release points at the commit it was built from.
#   .\deploy\publish.ps1 USER@SERVER [-Notes notes.md]      -SiteOnly: only the website's pages, the same version
param(
    [Parameter(Mandatory)][ValidatePattern('^[\w.-]+@[\w.:-]+$')][string]$Server,
    [ValidatePattern('^[a-z0-9.-]+$')][string]$Domain = 'ghostrelay.link',
    [ValidateRange(1, 65535)][int]$Port = 22,
    [string]$Repo = 'sapph1rer/Ghosting',
    [string]$Notes,
    [switch]$SiteOnly
)
$root = Split-Path $PSScriptRoot
$dist = "$root\target\dist"
if (-not (Test-Path "$dist\update.json")) { throw 'Run deploy\release.ps1 first.' }
$version = ((Get-Content "$dist\update.json" -Raw | ConvertFrom-Json).note | ConvertFrom-Json).version
$files = Get-ChildItem "$dist\Ghosting-$version-*", "$dist\SHA256SUMS.txt", "$dist\SHA256SUMS.txt.sig", "$dist\build.json" | ForEach-Object FullName
if (-not $SiteOnly) {
    $commit = (Get-Content "$dist\build.json" -Raw | ConvertFrom-Json).commit
    gh api "repos/$Repo/commits/$commit" --silent
    if ($LASTEXITCODE) { throw "Push the source first: GitHub doesn't have $commit." }
}

$site = "$root\target\site-$(Get-Date -Format yyyyMMdd-HHmmss)"
python -X utf8 "$root\web\build.py" $dist $site
if ($LASTEXITCODE) { throw 'The website failed to build.' }
& "$env:SystemRoot\System32\tar.exe" -cf "$site.tar" -C $site .
if ($LASTEXITCODE) { throw 'Packing the website failed.' }

# GitHub first: the website is what tells the apps about the new version.
if (-not $SiteOnly) {
    $say = if ($Notes) { '--notes-file', $Notes } else { '--notes', "https://$Domain/" }
    gh release create "v$version" @files --repo $Repo --target $commit --title "Ghosting $version" @say
    if ($LASTEXITCODE) { throw 'The GitHub release failed.' }
}
Push-Location $PSScriptRoot
try {
    scp -q -P $Port setup.sh Caddyfile ghosting-relay.service guard.nft ghosting-guard.service ntfy-server.yml "${Server}:ghosting-setup/"
    if (-not $LASTEXITCODE) { scp -q -P $Port "$site.tar" "${Server}:ghosting-setup/site.tar" }
    if ($LASTEXITCODE) { throw 'The upload failed. The relay has to be there first: deploy\push.ps1' }
} finally { Pop-Location }
$sudo = if ($Server -like 'root@*') { '' } else { 'sudo ' }
ssh -p $Port $Server "${sudo}bash ghosting-setup/setup.sh $Domain"
if ($LASTEXITCODE) { throw 'The setup stopped before the end. See the message above.' }
Write-Host "Ghosting $version is out: https://$Domain/"
