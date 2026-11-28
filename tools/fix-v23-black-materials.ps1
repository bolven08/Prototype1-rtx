param([string]$GameDir='D:\Steam\steamapps\common\Prototype')
$ErrorActionPreference='Stop'
if(Get-Process prototypef,NvRemixBridge -ErrorAction SilentlyContinue){throw 'Close PROTOTYPE first.'}
$pattern='(?m)^[ \t]*rtx\.ignoreAllVertexColorBakedLighting[ \t]*=[^\r\n]*'
$line='rtx.ignoreAllVertexColorBakedLighting = True'
$changes=@()
foreach($name in @('rtx.conf','user.conf')) {
    $path=Join-Path $GameDir $name
    $bytes=[IO.File]::ReadAllBytes($path)
    $original=[IO.File]::ReadAllText($path)
    $matches=[regex]::Matches($original,$pattern)
    if($matches.Count -ne 1){throw ('Expected exactly one vertex-color option in '+$name)}
    $updated=[regex]::Replace($original,$pattern,$line)
    if($updated -cne $original){$changes += [pscustomobject]@{Path=$path;Bytes=$bytes;Updated=$updated}}
}
if(!$changes.Count){Write-Output 'Vertex-color regression fix already applied.';return}
$backup=Join-Path $GameDir ('prototype-v23-color-backup-'+(Get-Date -Format 'yyyyMMdd-HHmmss-fff'))
New-Item -ItemType Directory -Path $backup | Out-Null
foreach($change in $changes){Copy-Item -LiteralPath $change.Path -Destination $backup}
try {
    foreach($change in $changes){
        [IO.File]::WriteAllText($change.Path,$change.Updated,[Text.UTF8Encoding]::new($false))
        if([IO.File]::ReadAllText($change.Path) -cne $change.Updated){throw 'Config verification failed.'}
    }
} catch {
    foreach($change in $changes){[IO.File]::WriteAllBytes($change.Path,$change.Bytes)}
    throw
}
Write-Output ('Restored ignoreAllVertexColorBakedLighting=True. Backup: '+$backup)
