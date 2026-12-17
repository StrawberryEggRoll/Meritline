# Embedded updater. Fixed repository, no scripts or archives from releases executed.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$api = 'https://api.github.com/repos/iamdopamine/Meritline/releases/latest'
$limit = 64MB
$clock = [Diagnostics.Stopwatch]::StartNew()
function Version([string]$tag) {
    if ($tag -cnotmatch '^v?(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})$') { throw 'Unsupported stable version tag' }
    return [version]::new([int]$Matches[1],[int]$Matches[2],[int]$Matches[3])
}
function Transfer([uri]$uri,[string]$file,[long]$max,[bool]$json) {
    for ($i=0;$i -lt 6;$i++) {
        if ($uri.Scheme -cne 'https' -or !$uri.IsDefaultPort -or $uri.UserInfo -or
            $uri.Host -notin @('api.github.com','github.com','release-assets.githubusercontent.com','objects.githubusercontent.com')) {throw 'Untrusted download URL'}
        $req=[Net.HttpWebRequest]::Create($uri)
        $req.AllowAutoRedirect=$false
        $req.UserAgent='Meritline-Updater-R45'
        $req.Timeout=15000; $req.ReadWriteTimeout=15000
        $req.Accept=if($json){'application/vnd.github+json'}else{'application/octet-stream'}
        if($json){$req.Headers.Add('X-GitHub-Api-Version','2022-11-28')}
        try {$res=$req.GetResponse()} catch [Net.WebException] {
            if($_.Exception.Response){$status=[int]$_.Exception.Response.StatusCode;Audit "HTTP $status $($uri.AbsolutePath)"; $_.Exception.Data["MeritlineHttpStatus"]=$status; $_.Exception.Response.Dispose()}
            throw
        }
        try {
            $code=[int]$res.StatusCode
            Audit "HTTP $code $($uri.AbsolutePath)"
            if($code -in @(301,302,303,307,308)){
                $uri=[uri]::new($uri,$res.Headers['Location']);continue
            }
            if($code -ne 200 -or $res.ContentLength -gt $max){throw 'Invalid response size/status'}
            $stream=$res.GetResponseStream()
            $output=if($file){[IO.File]::Open($file,[IO.FileMode]::CreateNew)}else{[IO.MemoryStream]::new()}
            try {
                $buffer=New-Object byte[] 65536
                $total=0L
                while(($n=$stream.Read($buffer,0,$buffer.Length)) -gt 0){
                    $total+=$n
                    if($total -gt $max -or $clock.Elapsed.TotalSeconds -gt 180){throw 'Transfer limit exceeded'}
                    $output.Write($buffer,0,$n)
                }
                if(!$file){return [Text.Encoding]::UTF8.GetString($output.ToArray())}
            } finally {$output.Dispose();$stream.Dispose()}
            return
        } finally {$res.Dispose()}
    }
    throw 'Too many redirects'
}
function Hash([string]$p){return (Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash.ToLowerInvariant()}
function ValidateDll([string]$p,[string]$digest,[long]$size){
    if((Get-Item -LiteralPath $p).Length -ne $size -or (Hash $p) -cne $digest){throw 'Asset integrity mismatch'}
    $f=[IO.File]::OpenRead($p);$b=[IO.BinaryReader]::new($f)
    try {
        if($b.ReadUInt16() -ne 0x5a4d){throw 'Not a PE DLL'}
        $f.Position=60;$offset=$b.ReadInt32()
        if($offset -lt 64 -or $offset -gt ($f.Length-26)){throw 'Invalid PE header'}
        $f.Position=$offset
        if($b.ReadUInt32() -ne 0x4550 -or $b.ReadUInt16() -ne 0x8664){throw 'Not an AMD64 PE'}
        $f.Position=$offset+22
        if(($b.ReadUInt16() -band 0x2000) -eq 0 -or $b.ReadUInt16() -ne 0x20b){throw 'Not a PE32+ DLL'}
    } finally {$b.Dispose()}
}
function Audit([string]$message){
    try {
        $dir=Join-Path $env:LOCALAPPDATA 'victory\Achievements'
        [IO.Directory]::CreateDirectory($dir)|Out-Null
        if([IO.Directory]::Exists($dir)){[IO.File]::AppendAllText((Join-Path $dir 'updater-r45.log'),([DateTime]::UtcNow.ToString('o')+' '+$message+[Environment]::NewLine))}
    } catch {}
}
$stage=$null;$sibling=$null;$ready=$false;$backup=$null;$mutex=$null;$ownsMutex=$false
try {
    $current=Version $env:MERITLINE_R45_CURRENT
    Audit "CHECK mode=$env:MERITLINE_R45_MODE installed=$current"
    try {$release=Transfer $api '' 2097152 $true | ConvertFrom-Json} catch [Net.WebException] {
        if($_.Exception.Data["MeritlineHttpStatus"] -eq 404 -and $env:MERITLINE_R45_MODE -eq 'check'){
            $raw=Transfer 'https://api.github.com/repos/iamdopamine/Meritline/releases?per_page=100' '' 2097152 $true
            $stable=@(ConvertFrom-Json -InputObject $raw | Where-Object {$_ -and $_.draft -eq $false -and $_.prerelease -eq $false})
            if($stable.Count -eq 0){Audit 'NO_STABLE_RELEASE';Write-Output 'CURRENT';exit 0}
        }
        throw
    }
    if($release.draft -ne $false -or $release.prerelease -ne $false){throw 'Not a stable release'}
    $latest=Version $release.tag_name
    Audit "VERSION installed=$current latest=$latest"
    if($latest -le $current){if($env:MERITLINE_R45_MODE -eq 'check'){Write-Output 'CURRENT';exit 0};throw 'Release no longer newer'}
    $assets=@($release.assets | Where-Object {$_.name -ceq 'Achievements.dll' -and $_.state -ceq 'uploaded'})
    Audit "ASSETS matching=$($assets.Count)"
    if($assets.Count -ne 1){throw 'Stable release has no unique Achievements.dll'}
    $asset=$assets[0]
    if($asset.digest -cnotmatch '^sha256:([a-f0-9]{64})$'){throw 'Release asset has no SHA256 digest'}
    $digest=$Matches[1];$size=[long]$asset.size
    if($size -lt 512 -or $size -gt $limit){throw 'Invalid release asset size'}
    $version=$latest.ToString()
    $url='https://github.com/iamdopamine/Meritline/releases/download/'+$release.tag_name+'/Achievements.dll'
    if($asset.browser_download_url -cne $url){throw 'Unexpected release asset URL'}
    if($env:MERITLINE_R45_MODE -eq 'check'){Write-Output "AVAILABLE|$version|$digest|$size";exit 0}
    if($env:MERITLINE_R45_MODE -cne 'install' -or $env:MERITLINE_R45_EXPECTED -cne "$version|$digest|$size"){throw 'Release changed; check again'}
    $dir=$env:MERITLINE_R45_STAGE
    $target=[IO.Path]::GetFullPath($env:MERITLINE_R45_DLL)
    if([IO.Path]::GetFileName($target) -ine 'Achievements.dll'){throw 'Unexpected installed filename'}
    $hostProcess=Get-Process -Id ([int]$env:MERITLINE_R45_PID)
    $null=$hostProcess.Handle
    # Verify this is the actual loaded Meritline module of the still-running host.
    if(!(@($hostProcess.Modules | Where-Object {$_.FileName -ieq $target}).Count)){throw 'Installed module not found'}
    if((Get-Item -LiteralPath $target).Attributes -band [IO.FileAttributes]::ReparsePoint){throw 'DLL is a reparse point'}
    $old=Hash $target
    $stage=Join-Path $dir 'candidate.bin'
    Transfer $url $stage $size $false
    ValidateDll $stage $digest $size
    if($hostProcess.HasExited){throw 'Game exited before update was ready'}
    [IO.File]::WriteAllText((Join-Path $dir 'ready'),$version)
    $ready=$true
    Audit "READY $version; waiting for game exit"
    $hostProcess.WaitForExit()
    # No writes to the installed DLL until the original process has exited.
    $sha=[Security.Cryptography.SHA256]::Create()
    try{$key=[BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($target.ToUpperInvariant()))).Replace('-','')}finally{$sha.Dispose()}
    $mutex=[Threading.Mutex]::new($false,('Local\MeritlineR45-'+$key))
    try{$ownsMutex=$mutex.WaitOne(10000)}catch [Threading.AbandonedMutexException]{$ownsMutex=$true}
    if(!$ownsMutex){throw 'Another updater is installing'}
    if((Hash $target) -cne $old){throw 'Installed DLL changed; update cancelled'}
    $token=[Guid]::NewGuid().ToString('N')
    $sibling=$target+'.'+$token+'.pending'
    $backup=$target+'.'+$token+'.bak'
    [IO.File]::Copy($stage,$sibling,$false)
    ValidateDll $sibling $digest $size
    if((Hash $target) -cne $old){throw 'Installed DLL changed; update cancelled'}
    try {
        [IO.File]::Replace($sibling,$target,$backup)
        ValidateDll $target $digest $size
    } catch {
        if([IO.File]::Exists($backup) -and (Hash $backup) -ceq $old){
            if([IO.File]::Exists($target)){[IO.File]::Replace($backup,$target,($target+"."+$token+".failed"))}else{[IO.File]::Move($backup,$target)}
            Audit 'ROLLBACK restored previous DLL'
        }
        throw
    }
    Audit "INSTALLED $version; backup=$backup"
    exit 0
} catch {
    Audit ('FAILED '+$_.Exception.Message.Replace([Environment]::NewLine,' '))
    if(!$ready){Write-Output 'ERROR'}
    exit 1
} finally {
    if($ownsMutex){try{$mutex.ReleaseMutex()}catch{}}
    if($mutex){$mutex.Dispose()}
    if($stage -and [IO.File]::Exists($stage)){try{[IO.File]::Delete($stage)}catch{}}
    if($sibling -and [IO.File]::Exists($sibling)){try{[IO.File]::Delete($sibling)}catch{}}
    if($ready){try{[IO.File]::Delete((Join-Path $dir 'ready'));[IO.Directory]::Delete($dir)}catch{}}
}
