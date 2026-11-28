param(
    [string]$GameDir = 'D:\Steam\steamapps\common\Prototype',
    [switch]$ValidateOnly,
    [switch]$Restore
)
$ErrorActionPreference='Stop'
$binary=Join-Path $PSScriptRoot 'prototype_rtx.asi'
$checksum=Join-Path $PSScriptRoot 'asi.sha256'
$target=Join-Path $GameDir 'prototype_rtx.asi'
$record=Join-Path $PSScriptRoot 'installed-backup.json'
if(Get-Process prototypef,NvRemixBridge -ErrorAction SilentlyContinue) {throw 'Close PROTOTYPE before installing/restoring.'}
if(!(Test-Path -LiteralPath $target -PathType Leaf)) {throw 'Existing game ASI was not found. This package updates v22; it is not a first installation.'}
$expected=([IO.File]::ReadAllText($checksum)).Trim()
if($expected -notmatch '^[A-Fa-f0-9]{64}$' -or (Get-FileHash -LiteralPath $binary).Hash -ne $expected) {throw 'Package ASI checksum mismatch.'}
$current=(Get-FileHash -LiteralPath $target).Hash
if($Restore) {
    $saved=Get-Content -LiteralPath $record -Raw | ConvertFrom-Json
    if([IO.Path]::GetFullPath($target) -ine $saved.Target) {throw 'Backup belongs to another game folder.'}
    if($current -eq $saved.Hash) {Write-Output 'Previous ASI already restored.';return}
    if($current -ne $expected) {throw 'Another ASI version is installed. Automatic rollback refused.'}
    if((Get-FileHash -LiteralPath $saved.File).Hash -ne $saved.Hash) {throw 'Backup checksum mismatch.'}
    if($ValidateOnly) {Write-Output 'Rollback validated.';return}
    Copy-Item -LiteralPath $saved.File -Destination $target -Force
    if((Get-FileHash -LiteralPath $target).Hash -ne $saved.Hash) {throw 'Restored ASI checksum mismatch.'}
    Write-Output 'Previous ASI restored; all settings preserved.'
    return
}
if($current -eq $expected) {Write-Output 'v22.1 is already installed; all settings preserved.';return}
if($ValidateOnly) {Write-Output 'v22.1 update validated. Only prototype_rtx.asi will change.';return}
$backup=Join-Path $PSScriptRoot ('previous-asi-'+(Get-Date -Format 'yyyyMMdd-HHmmss-fff')+'.bak')
Copy-Item -LiteralPath $target -Destination $backup
if((Get-FileHash -LiteralPath $backup).Hash -ne $current) {throw 'Backup verification failed.'}
[pscustomobject]@{Target=[IO.Path]::GetFullPath($target);File=$backup;Hash=$current} |
    ConvertTo-Json | Set-Content -LiteralPath $record -Encoding UTF8
try {
    Copy-Item -LiteralPath $binary -Destination $target -Force
    if((Get-FileHash -LiteralPath $target).Hash -ne $expected) {throw 'Installed ASI checksum mismatch.'}
} catch {
    Copy-Item -LiteralPath $backup -Destination $target -Force
    throw
}
Write-Output 'v22.1 installed. INI, bridge.conf, Remix settings, sun and PBR assets preserved.'
