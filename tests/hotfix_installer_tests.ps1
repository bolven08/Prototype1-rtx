param([Parameter(Mandatory=$true)][string]$Package)
$ErrorActionPreference='Stop'
$packagePath=(Resolve-Path -LiteralPath $Package).Path
$fixture=Join-Path (Split-Path -Parent $packagePath) ('installer-test-'+[guid]::NewGuid().ToString('N'))
$game=Join-Path $fixture 'game'
$isolated=Join-Path $fixture 'package'
New-Item -ItemType Directory -Path $game,$isolated | Out-Null
foreach($name in @('prototype_rtx.asi','asi.sha256','install-v22.1.ps1')) {
    Copy-Item -LiteralPath (Join-Path $packagePath $name) -Destination $isolated
}
$asi=Join-Path $game 'prototype_rtx.asi'
[IO.File]::WriteAllText($asi,'fixture previous ASI')
$old=(Get-FileHash -LiteralPath $asi).Hash
New-Item -ItemType Directory -Path (Join-Path $game '.trex') | Out-Null
$settings=@('prototype_rtx.ini','rtx.conf','user.conf','.trex\bridge.conf')
foreach($name in $settings){[IO.File]::WriteAllText((Join-Path $game $name),'preserve '+$name)}
$installer=Join-Path $isolated 'install-v22.1.ps1'
& $installer -GameDir $game -ValidateOnly
if((Get-FileHash -LiteralPath $asi).Hash -ne $old -or (Test-Path (Join-Path $isolated 'installed-backup.json'))) {throw 'Validation mutated target.'}
& $installer -GameDir $game
$expected=([IO.File]::ReadAllText((Join-Path $isolated 'asi.sha256'))).Trim()
if((Get-FileHash -LiteralPath $asi).Hash -ne $expected) {throw 'Install mismatch.'}
& $installer -GameDir $game
if(@(Get-ChildItem -LiteralPath $isolated -Filter '*.bak').Count -ne 1) {throw 'Repeat install replaced original backup.'}
& $installer -GameDir $game -Restore -ValidateOnly
if((Get-FileHash -LiteralPath $asi).Hash -ne $expected) {throw 'Rollback validation mutated target.'}
& $installer -GameDir $game -Restore
if((Get-FileHash -LiteralPath $asi).Hash -ne $old) {throw 'Rollback mismatch.'}
& $installer -GameDir $game -Restore
foreach($name in $settings){if([IO.File]::ReadAllText((Join-Path $game $name)) -cne ('preserve '+$name)){throw 'Settings changed.'}}
[IO.File]::WriteAllText((Join-Path $isolated 'prototype_rtx.asi'),'damaged package')
$rejected=$false
try {& $installer -GameDir $game} catch {$rejected=$true}
if(!$rejected -or (Get-FileHash -LiteralPath $asi).Hash -ne $old){throw 'Corrupt package not rejected before mutation.'}
Write-Output 'PASS: validation, install, idempotence, rollback, settings preservation, corrupt package rejection.'
