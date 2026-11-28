param([string]$GameDir='D:\Steam\steamapps\common\Prototype',[switch]$ValidateOnly,[switch]$Restore)
$ErrorActionPreference='Stop'
$binary=Join-Path $PSScriptRoot 'prototype_rtx.asi'
$expected=([IO.File]::ReadAllText((Join-Path $PSScriptRoot 'asi.sha256'))).Trim()
$record=Join-Path $PSScriptRoot 'installed-backup.json'
$target=Join-Path $GameDir 'prototype_rtx.asi'
$key='rtx.ignoreAllVertexColorBakedLighting'
$pattern='(?m)^'+[regex]::Escape($key)+'[ \t]*=[^\r\n]*'
function Put-Option([string]$text,[string]$line) {
    if([regex]::IsMatch($text,$pattern)){return [regex]::Replace($text,$pattern,$line)}
    return $text.TrimEnd()+"`r`n"+$line+"`r`n"
}
if(Get-Process prototypef,NvRemixBridge -ErrorAction SilentlyContinue){throw 'Close PROTOTYPE first.'}
if($expected -notmatch '^[A-Fa-f0-9]{64}$' -or (Get-FileHash -LiteralPath $binary).Hash -ne $expected){throw 'Package checksum mismatch.'}
foreach($name in @('prototype_rtx.asi','rtx.conf','user.conf')) {
    if(!(Test-Path -LiteralPath (Join-Path $GameDir $name) -PathType Leaf)){throw ('Existing v22/v22.1 installation required: '+$name)}
}
if($Restore) {
    $saved=Get-Content -LiteralPath $record -Raw | ConvertFrom-Json
    if([IO.Path]::GetFullPath($target) -ine $saved.Target){throw 'Backup belongs to a different game folder.'}
    $current=(Get-FileHash -LiteralPath $target).Hash
    if($current -ne $expected -and $current -ne $saved.AsiHash){throw 'Another ASI version is installed; refusing automatic rollback.'}
    if((Get-FileHash -LiteralPath $saved.AsiFile).Hash -ne $saved.AsiHash){throw 'Backup checksum mismatch.'}
    $restoreText=@()
    foreach($setting in $saved.Settings) {
        $text=[IO.File]::ReadAllText((Join-Path $GameDir $setting.Name))
        $matches=[regex]::Matches($text,$pattern)
        # Restore only our option. Keep sunlight/UI changes saved during play.
        if($matches.Count -gt 1){throw 'Duplicate vertex-color setting; resolve manually.'}
        if($matches.Count -eq 1 -and $matches[0].Value -match '=\s*(?:True|False)\s*$') {
            $text=if($setting.OriginalLine){Put-Option $text $setting.OriginalLine}else{[regex]::Replace($text,$pattern,'')}
        }
        $restoreText += [pscustomobject]@{Path=(Join-Path $GameDir $setting.Name);Text=$text}
    }
    if($ValidateOnly){Write-Output 'v23 rollback validated.';return}
    Copy-Item -LiteralPath $saved.AsiFile -Destination $target -Force
    foreach($item in $restoreText){[IO.File]::WriteAllText($item.Path,$item.Text,[Text.UTF8Encoding]::new($false))}
    if((Get-FileHash -LiteralPath $target).Hash -ne $saved.AsiHash){throw 'Rollback ASI mismatch.'}
    Write-Output 'Previous ASI and vertex-color option restored. Other settings preserved.'
    return
}
$changes=@();$settings=@()
foreach($name in @('rtx.conf','user.conf')) {
    $path=Join-Path $GameDir $name
    $original=[IO.File]::ReadAllText($path)
    $matches=[regex]::Matches($original,$pattern)
    if($matches.Count -gt 1){throw ('Duplicate vertex-color setting in '+$name)}
    $oldLine=if($matches.Count){$matches[0].Value}else{''}
    $settings += [pscustomobject]@{Name=$name;OriginalLine=$oldLine}
    $changes += [pscustomobject]@{Path=$path;Original=$original;Updated=(Put-Option $original ($key+' = True'))}
}
$current=(Get-FileHash -LiteralPath $target).Hash
if($ValidateOnly){Write-Output 'v23 validated: ASI plus ignoreAllVertexColorBakedLighting=True in rtx.conf and user.conf.';return}
if($current -eq $expected -and @($changes | Where-Object {$_.Original -cne $_.Updated}).Count -eq 0){Write-Output 'v23 already installed.';return}
if($current -eq $expected){throw 'v23 ASI already installed but profile changed. Restore the previous installation before reapplying to preserve its backup.'}
$backup=Join-Path $PSScriptRoot ('backup-before-v23-'+(Get-Date -Format 'yyyyMMdd-HHmmss-fff'))
New-Item -ItemType Directory -Path $backup | Out-Null
$oldAsi=Join-Path $backup 'prototype_rtx.asi'
Copy-Item -LiteralPath $target -Destination $oldAsi
if((Get-FileHash -LiteralPath $oldAsi).Hash -ne $current){throw 'ASI backup verification failed.'}
foreach($change in $changes){Copy-Item -LiteralPath $change.Path -Destination $backup}
[pscustomobject]@{Target=[IO.Path]::GetFullPath($target);AsiFile=$oldAsi;AsiHash=$current;Settings=$settings} |
    ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $record -Encoding UTF8
try {
    Copy-Item -LiteralPath $binary -Destination $target -Force
    foreach($change in $changes){[IO.File]::WriteAllText($change.Path,$change.Updated,[Text.UTF8Encoding]::new($false))}
    if((Get-FileHash -LiteralPath $target).Hash -ne $expected){throw 'Installed ASI checksum mismatch.'}
    foreach($change in $changes){if([IO.File]::ReadAllText($change.Path) -cne $change.Updated){throw 'Config verification failed.'}}
} catch {
    Copy-Item -LiteralPath $oldAsi -Destination $target -Force
    foreach($change in $changes){[IO.File]::WriteAllText($change.Path,$change.Original,[Text.UTF8Encoding]::new($false))}
    throw
}
Write-Output 'v23 installed: vehicle glass material; global vertex colors remain disabled. Backup saved alongside installer.'
