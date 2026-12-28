param([string]$RendererDir="$PSScriptRoot\private-assets\web",[string]$AudioDir="$PSScriptRoot\assets\audio",[string]$WebViewSdk="",[switch]$SkipInstall,[switch]$Community,[string[]]$InstallDir=@())
$ErrorActionPreference='Stop'
$Repo=$PSScriptRoot
$src=Join-Path $Repo 'src'
if($SkipInstall -and $InstallDir.Count){throw 'Use either -SkipInstall or -InstallDir, not both.'}
foreach($dir in $InstallDir){if(!(Test-Path -LiteralPath $dir -PathType Container)){throw "Missing explicit mods directory: $dir"}}
if($Community){Write-Host 'Community build: native notifications only (no private HTML or WebView2 helper).'}else{
foreach($name in @('playstation-renderer.html','xbox-renderer.html')){
 $file=Join-Path $RendererDir $name
 if(!(Test-Path -LiteralPath $file -PathType Leaf)){throw "Missing authorized renderer input: $file. See docs/BUILD.md."}
 if((Get-Item -LiteralPath $file).Length -lt 100){throw "Invalid renderer: $file"}
}
}
if(!(Get-Command cargo -ErrorAction SilentlyContinue)){throw 'Cargo not found.'}
$vswhere=Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
if(!(Test-Path -LiteralPath $vswhere)){throw 'Visual Studio Build Tools with C++ desktop workload required.'}
$vs=(& $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath | Select-Object -First 1)
if(!$vs){throw 'Visual Studio x64 C++ toolchain not found.'}
$dev=Join-Path $vs 'VC\Auxiliary\Build\vcvars64.bat'
$vendor=Join-Path $Repo 'vendor\minhook'
if(!(Test-Path -LiteralPath (Join-Path $vendor 'LICENSE.txt') -PathType Leaf)){throw 'Missing MinHook source and license.'}
$token = [Guid]::NewGuid().ToString('N').Substring(0,8)
$nativeBuild=Join-Path $Repo ('target\pause06-minhook-'+$token)
New-Item -ItemType Directory -Path $nativeBuild | Out-Null
$batch=Join-Path $nativeBuild 'build-minhook.cmd'
@"
@echo off
call "$dev" >nul
if errorlevel 1 exit /b 1
cd /d "$nativeBuild"
cl.exe /nologo /c /O2 /MD /W3 /DWIN32_LEAN_AND_MEAN "$vendor\src\buffer.c" "$vendor\src\hook.c" "$vendor\src\trampoline.c" "$vendor\src\hde\hde64.c"
if errorlevel 1 exit /b 1
if errorlevel 1 exit /b 1
lib.exe /nologo /OUT:meritline_pause_minhook.lib buffer.obj hook.obj trampoline.obj hde64.obj
if errorlevel 1 exit /b 1
"@ | Set-Content -LiteralPath $batch -Encoding ASCII
& cmd.exe /d /c "`"$batch`""
if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath (Join-Path $nativeBuild 'meritline_pause_minhook.lib') -PathType Leaf)) {
    throw 'Static MinHook build failed.'
}


if(!$Community){
$work=Join-Path $Repo 'target\renderer-host'
New-Item -ItemType Directory -Force -Path $work|Out-Null
if(!$WebViewSdk){
 $WebViewSdk=Join-Path $work 'sdk-1.0.2849.39'
 if(!(Test-Path -LiteralPath (Join-Path $WebViewSdk 'build\native\include\WebView2.h'))){
  $zip=Join-Path $work 'webview2-sdk.zip'
  Write-Host 'Downloading pinned Microsoft WebView2 SDK from NuGet (build only)...'
  [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12
  Invoke-WebRequest -UseBasicParsing -Uri 'https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/1.0.2849.39/microsoft.web.webview2.1.0.2849.39.nupkg' -OutFile $zip
  Expand-Archive -LiteralPath $zip -DestinationPath $WebViewSdk -Force
 }
}
$WebViewSdk=(Resolve-Path -LiteralPath $WebViewSdk).Path
$inc=Join-Path $WebViewSdk 'build\native\include';$sdkLib=Join-Path $WebViewSdk 'build\native\x64'
if(!(Test-Path -LiteralPath (Join-Path $inc 'WebView2.h')) -or !(Test-Path -LiteralPath (Join-Path $sdkLib 'WebView2LoaderStatic.lib'))){throw 'WebView2 SDK layout invalid.'}
Copy-Item -LiteralPath (Join-Path $Repo 'renderer\native\merit_host.cpp') -Destination $work -Force
Copy-Item -LiteralPath (Join-Path $Repo 'renderer\web\host.html') -Destination $work -Force
foreach($name in @('playstation-renderer.html','xbox-renderer.html')){Copy-Item -LiteralPath (Join-Path $RendererDir $name) -Destination $work -Force}
@'
101 RCDATA "host.html"
102 RCDATA "playstation-renderer.html"
103 RCDATA "xbox-renderer.html"
'@ | Set-Content -LiteralPath (Join-Path $work 'merit_host.rc') -Encoding ASCII
$batch=Join-Path $work 'compile-host.cmd';$hostExe=Join-Path $work 'MeritlineToastHost.exe'
Remove-Item -LiteralPath $hostExe -Force -ErrorAction SilentlyContinue
@"
@echo off
call "$dev" >nul
if errorlevel 1 exit /b 1
cd /d "$work"
rc.exe /nologo /fo merit_host.res merit_host.rc
if errorlevel 1 exit /b 1
cl.exe /nologo /std:c++17 /EHsc /MD /O2 /DUNICODE /D_UNICODE /D_WIN32_WINNT=0x0A00 /I"$inc" merit_host.cpp merit_host.res /Fe:MeritlineToastHost.exe /link /SUBSYSTEM:CONSOLE /LIBPATH:"$sdkLib"
if errorlevel 1 exit /b 1
"@ | Set-Content -LiteralPath $batch -Encoding ASCII
& cmd.exe /d /c "`"$batch`""
if($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $hostExe)){throw 'Separate host build failed.'}
}
function IsPcm16([string]$p){
 if(!(Test-Path -LiteralPath $p)){return $false};$b=[IO.File]::ReadAllBytes($p)
 if($b.Length -lt 44 -or $b.Length -gt 16777216){return $false}
 if([Text.Encoding]::ASCII.GetString($b,0,4) -ne 'RIFF' -or [Text.Encoding]::ASCII.GetString($b,8,4) -ne 'WAVE'){return $false}
 $end=8+[long][BitConverter]::ToUInt32($b,4);if($end -gt $b.Length){return $false};$i=12;$fmt=$false;$data=0;$align=0
 while($i+8 -le $end){$tag=[Text.Encoding]::ASCII.GetString($b,$i,4);$n=[long][BitConverter]::ToUInt32($b,$i+4);$q=$i+8;if($q+$n -gt $end){return $false}
  if($tag -eq 'fmt '){if($n -lt 16){return $false};$ch=[BitConverter]::ToUInt16($b,$q+2);$align=[BitConverter]::ToUInt16($b,$q+12);$rate=[BitConverter]::ToUInt32($b,$q+4);$fmt=([BitConverter]::ToUInt16($b,$q) -eq 1 -and [BitConverter]::ToUInt16($b,$q+14) -eq 16 -and $ch -in @(1,2) -and $align -eq 2*$ch -and $rate -ge 8000 -and $rate -le 96000)}
  if($tag -eq 'data'){$data=$n};$i=$q+$n+($n%2)
 };return ($fmt -and $data -gt 0 -and $align -gt 0 -and $data%$align -eq 0)
}

$assets=Join-Path $src 'isolated_assets'
New-Item -ItemType Directory -Force -Path $assets|Out-Null
if(!$Community){Copy-Item -LiteralPath $hostExe -Destination (Join-Path $assets 'MeritlineToastHost.exe') -Force}
foreach($name in @('xbox-normal.wav','xbox-rare.wav','xbox-mythic.wav','ps4.wav','ps5.wav','ps5-platinum.wav')){
 $from=Join-Path $AudioDir $name;$to=Join-Path $assets $name
 if(IsPcm16 $from){Copy-Item -LiteralPath $from -Destination $to -Force;Write-Host "AUDIO OK: $name"}
 else{throw "Missing or invalid notification audio: $from"}
}
$oldEncoded=$env:CARGO_ENCODED_RUSTFLAGS;$oldRust=$env:RUSTFLAGS;$oldTarget=$env:CARGO_TARGET_DIR
$buildDir=Join-Path $Repo $(if($Community){'target\community-build'}else{'target\release-build'})
$features=@()
if($Community){$features=@('--features','community-build')}
try{
 Remove-Item Env:CARGO_ENCODED_RUSTFLAGS,Env:RUSTFLAGS -ErrorAction SilentlyContinue

 $env:CARGO_ENCODED_RUSTFLAGS="-L"+[char]31+"native=$nativeBuild"
 $env:CARGO_TARGET_DIR=$buildDir
 & (Join-Path $Repo 'tests\Test-Updater.ps1')
 Push-Location $Repo
 try{
  $metadataJson = & cargo metadata --locked --no-deps --format-version 1
  if($LASTEXITCODE -ne 0){throw 'Cargo metadata failed.'}
  $metadata=($metadataJson -join [Environment]::NewLine) | ConvertFrom-Json
  $packages=@($metadata.packages | Where-Object {$_.name -ceq 'achievements'})
  if($packages.Count -ne 1){throw 'Meritline Cargo package not resolved.'}
  $version=[string]$packages[0].version
  if($version -cnotmatch '^(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})$'){throw 'Build requires stable version in Cargo.toml.'}
  Write-Host "Meritline version: $version"
  & cargo test --locked --target x86_64-pc-windows-msvc --lib @features
  if($LASTEXITCODE -ne 0){throw 'Cargo test failed.'}
  & cargo build --locked --release --target x86_64-pc-windows-msvc --lib @features
  if($LASTEXITCODE -ne 0){throw 'Cargo build failed.'}
 }finally{Pop-Location}
 $dll=Join-Path $buildDir 'x86_64-pc-windows-msvc\release\achievements.dll'
 if(!(Test-Path -LiteralPath $dll -PathType Leaf)){throw 'Expected DLL not found.'}
 $binary=[Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($dll))
 foreach($marker in @("MERITLINE $version ADAPTIVE CAPTURE",'STORAGE02 selected=','PAUSE06 UI HUB OPEN','PAUSE06 R45G FOCUS CLICK','PAUSE06 R45 UPDATE READY','PAUSE06 R38 TAB AUDIO PLAY','https://api.github.com/repos/iamdopamine/Meritline/releases/latest')){
  if(!$binary.Contains($marker)){throw "Missing build marker: $marker"}
 }
 $dist=Join-Path $Repo $(if($Community){'dist-community'}else{'dist'});New-Item -ItemType Directory -Force -Path $dist|Out-Null
 Copy-Item -LiteralPath $dll -Destination (Join-Path $dist 'Achievements.dll') -Force
 Write-Host "Build OK: $dist\Achievements.dll" -ForegroundColor Green
 $hash=(Get-FileHash -LiteralPath (Join-Path $dist 'Achievements.dll') -Algorithm SHA256).Hash.ToLowerInvariant()
 if((Get-FileHash -LiteralPath $dll -Algorithm SHA256).Hash.ToLowerInvariant() -cne $hash){throw 'DLL copy integrity mismatch.'}
 [IO.File]::WriteAllText((Join-Path $dist 'Achievements.dll.sha256'),($hash+"  Achievements.dll"+[Environment]::NewLine),[Text.Encoding]::ASCII)
 if(!$Community){[IO.File]::WriteAllText((Join-Path $dist 'release-tag.txt'),("v"+$version),[Text.Encoding]::ASCII)}
 else{[IO.File]::WriteAllText((Join-Path $dist 'COMMUNITY-BUILD.txt'),'Native-only development build. Not the official release artifact.',[Text.Encoding]::ASCII)}
 foreach($notice in @('OFL-Oswald.txt','OFL-Montserrat.txt','LICENSE-OpenSans.txt','NOTICE-OpenSans.txt')){
  Copy-Item -LiteralPath (Join-Path $src $notice) -Destination $dist -Force
 }
 Copy-Item -LiteralPath (Join-Path $vendor 'LICENSE.txt') -Destination (Join-Path $dist 'LICENSE-MinHook.txt') -Force
 Write-Host "SHA256: $hash"
 if(!$Community){Write-Host "Release tag: v$version"}
 if(!$SkipInstall){
  foreach($mods in $InstallDir){
   if(!(Test-Path -LiteralPath $mods -PathType Container)){throw "Missing mods: $mods"}
   $dest=Join-Path $mods 'Achievements.dll'
   Copy-Item -LiteralPath (Join-Path $dist 'Achievements.dll') -Destination $dest -Force
   if((Get-FileHash -LiteralPath $dest -Algorithm SHA256).Hash.ToLowerInvariant() -cne $hash){throw "Copy integrity failed: $dest"}
   Write-Host "Installed: $dest" -ForegroundColor Green
  }
 }
}finally{$env:CARGO_ENCODED_RUSTFLAGS=$oldEncoded;$env:RUSTFLAGS=$oldRust;$env:CARGO_TARGET_DIR=$oldTarget}
