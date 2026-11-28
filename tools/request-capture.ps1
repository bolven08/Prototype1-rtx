param(
    [string]$GameDir='D:\Steam\steamapps\common\Prototype',
    [ValidateSet('normal-fire','thermal-fire','normal-transform','bus')]
    [string]$Scenario='normal-fire'
)
$ErrorActionPreference='Stop'
if(!(Test-Path -LiteralPath (Join-Path $GameDir 'prototype_rtx.asi') -PathType Leaf)){throw 'Plugin ASI is not installed in this folder.'}
$request=Join-Path $GameDir 'prototype_rtx_capture.request'
if(Test-Path -LiteralPath $request){throw 'A capture is already queued. Return to the game to let it start.'}
$temporary=Join-Path $GameDir ('prototype_rtx_capture.'+[Guid]::NewGuid().ToString('N')+'.tmp')
try {
    [IO.File]::WriteAllText($temporary,$Scenario,[Text.Encoding]::ASCII)
    # Atomic same-directory rename, no overwrite of a pending request.
    [IO.File]::Move($temporary,$request)
} finally {
    if(Test-Path -LiteralPath $temporary){Remove-Item -LiteralPath $temporary}
}
Write-Output "Queued: $Scenario. Return to the game. Capture starts after about 2-3 seconds in the world. No F8 needed."
Write-Output 'The label does not switch or detect vision mode. Set the intended mode yourself before queuing.'
