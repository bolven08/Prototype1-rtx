param([Parameter(Mandatory=$true)][string]$Package)
$ErrorActionPreference='Stop'
$root=Join-Path (Split-Path -Parent (Resolve-Path $Package).Path) ('installer-test-'+[guid]::NewGuid().ToString('N'))
$game=Join-Path $root 'game';$isolated=Join-Path $root 'package'
New-Item -ItemType Directory -Path $game,$isolated | Out-Null
foreach($name in @('prototype_rtx.asi','asi.sha256','install-v23.ps1')){Copy-Item (Join-Path $Package $name) $isolated}
$asi=Join-Path $game 'prototype_rtx.asi';[IO.File]::WriteAllText($asi,'previous ASI');$original=(Get-FileHash $asi).Hash
$rtx=Join-Path $game 'rtx.conf';$user=Join-Path $game 'user.conf'
[IO.File]::WriteAllText($rtx,"rtx.ignoreAllVertexColorBakedLighting = True`r`nrtx.fallbackLightRadiance = 1, 2, 3`r`nrtx.particles.enable = False`r`n")
[IO.File]::WriteAllText($user,"rtx.skyReprojectToMainCameraSpace = False`r`n")
$installer=Join-Path $isolated 'install-v23.ps1'
& $installer -GameDir $game -ValidateOnly
if((Get-FileHash $asi).Hash -ne $original){throw 'Validation modified ASI.'}
& $installer -GameDir $game
$expected=([IO.File]::ReadAllText((Join-Path $isolated 'asi.sha256'))).Trim()
if((Get-FileHash $asi).Hash -ne $expected){throw 'ASI mismatch.'}
foreach($file in @($rtx,$user)){if([IO.File]::ReadAllText($file) -notmatch 'ignoreAllVertexColorBakedLighting = True'){throw 'Profile missing.'}}
& $installer -GameDir $game
if(@(Get-ChildItem -LiteralPath $isolated -Directory -Filter 'backup-*').Count -ne 1){throw 'Repeat install changed backup.'}
Add-Content -LiteralPath $user -Value 'rtx.fallbackLightDirection = 1, 0, 0' -Encoding UTF8
& $installer -GameDir $game -Restore -ValidateOnly
if((Get-FileHash $asi).Hash -ne $expected){throw 'Validate restore modified ASI.'}
& $installer -GameDir $game -Restore
if((Get-FileHash $asi).Hash -ne $original){throw 'Restore mismatch.'}
if([IO.File]::ReadAllText($rtx) -notmatch 'ignoreAllVertexColorBakedLighting = True'){throw 'Original option not restored.'}
if([IO.File]::ReadAllText($user) -match 'ignoreAllVertexColorBakedLighting'){throw 'Previously missing option not removed.'}
if([IO.File]::ReadAllText($user) -notmatch 'fallbackLightDirection = 1, 0, 0'){throw 'Runtime sun/UI changes lost.'}
if([IO.File]::ReadAllText($rtx) -notmatch 'rtx.particles.enable = False'){throw 'Unrelated particle-system preference changed.'}
[IO.File]::WriteAllText((Join-Path $isolated 'prototype_rtx.asi'),'corrupt')
$rejected=$false;try {& $installer -GameDir $game} catch {$rejected=$true}
if(!$rejected -or (Get-FileHash $asi).Hash -ne $original){throw 'Corrupt package accepted.'}
Write-Output 'PASS: install, profile, repeat install, rollback, preservation of later sun/UI settings, corrupt package rejection.'
