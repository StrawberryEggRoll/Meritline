# Offline unit tests. No network, no game process, no game files.
$ErrorActionPreference='Stop'
$tokens=$null;$parseErrors=$null
$ast=[System.Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot '..\src\update_worker_r45.ps1'),[ref]$tokens,[ref]$parseErrors)
if($parseErrors.Count){throw ($parseErrors -join '; ')}
# Import only the three reviewed pure helper functions, not worker entrypoint.
foreach($name in @('Version','Hash','ValidateDll')){
    $fn=$ast.Find({param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq $name},$false)
    if(!$fn){throw "Missing helper: $name"}
    . ([scriptblock]::Create($fn.Extent.Text))
}
function ExpectFailure([scriptblock]$code){
    $failed=$false
    try {& $code} catch {$failed=$true}
    if(!$failed){throw 'Expected rejection'}
}
if((Version 'v1.10.0') -le (Version '1.9.9')){throw 'Version comparison failed'}
foreach($tag in @('1.2','1.2.3-beta','v01.2.3','1.2.3.4','1.2.3+build')){ExpectFailure {Version $tag}}
$dir=Join-Path ([IO.Path]::GetTempPath()) ('Meritline-R45-test-'+[Guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($dir)|Out-Null
try {
    $dll=Join-Path $dir 'candidate.bin'
    $bytes=New-Object byte[] 1024
    $bytes[0]=0x4d;$bytes[1]=0x5a;$bytes[60]=128
    $bytes[128]=0x50;$bytes[129]=0x45;$bytes[132]=0x64;$bytes[133]=0x86
    $bytes[151]=0x20;$bytes[152]=0x0b;$bytes[153]=0x02
    [IO.File]::WriteAllBytes($dll,$bytes)
    $digest=Hash $dll
    ValidateDll $dll $digest 1024
    ExpectFailure {ValidateDll $dll ('0'*64) 1024}
    ExpectFailure {ValidateDll $dll $digest 1023}
    $bytes[133]=0x01;[IO.File]::WriteAllBytes($dll,$bytes)
    ExpectFailure {ValidateDll $dll (Hash $dll) 1024}
    # Exercise Windows transaction and rollback primitives on disposable files.
    $old=Join-Path $dir 'old.bin';$new=Join-Path $dir 'new.bin';$bak=Join-Path $dir 'old.bak';$failed=Join-Path $dir 'failed.bin'
    [IO.File]::WriteAllText($old,'previous');[IO.File]::WriteAllText($new,'next')
    [IO.File]::Replace($new,$old,$bak)
    if([IO.File]::ReadAllText($old) -cne 'next' -or [IO.File]::ReadAllText($bak) -cne 'previous'){throw 'File.Replace failed'}
    [IO.File]::Replace($bak,$old,$failed)
    if([IO.File]::ReadAllText($old) -cne 'previous'){throw 'Rollback failed'}
} finally {Remove-Item -LiteralPath $dir -Force -Recurse}
Write-Host 'R45 OFFLINE TESTS PASS' -ForegroundColor Green
