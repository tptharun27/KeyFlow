# Requires PowerShell 7, JDK 17+, Android SDK platform 36 and build tools 36.0.0.
$ErrorActionPreference='Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
$root="$PWD\target\v3"
$sdk=$env:ANDROID_HOME
$tools="$sdk\build-tools\36.0.0"
$lib="$sdk\platforms\android-36\android.jar"
$dest="$PWD\dist\KeyFlow-3.0.0-Android.apk"
$stage=Join-Path $root ("apk-"+[Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path "$stage\classes","$stage\assets","$stage\dex","$PWD\dist" |Out-Null
$zxing="$root\zxing.jar"
if(!(Test-Path $zxing)){
    Invoke-WebRequest 'https://repo.maven.apache.org/maven2/com/google/zxing/core/3.5.3/core-3.5.3.jar' -OutFile $zxing -UseBasicParsing
}
if((Get-FileHash $zxing).Hash -ne '8D8064C1636FDAEF7189DD9055C7D59950A8940A12F2293956446EC3C109FD82'){throw 'Invalid QR library'}
function Invoke-BuildTool([string]$executablePath){
    & $executablePath @args
    if($LASTEXITCODE -ne 0){throw "Failed to run $executablePath"}
}
Copy-Item web/index.html,web/app.js,web/style.css,web/cipher.js,web/cipher-LICENSE.txt,android/NOTICE.txt,android/Apache-2.0.txt -Destination "$stage\assets"
Copy-Item assets/keyflow-v3.png -Destination "$stage\assets\mark.png"
$src=(Get-ChildItem android/src -Recurse -File -Filter '*.java').FullName
Invoke-BuildTool 'javac.exe' --release 8 -encoding UTF-8 -classpath "$lib;$zxing" -d "$stage\classes" @src
Invoke-BuildTool 'jar.exe' cf "$stage\app.jar" -C "$stage\classes" .
Invoke-BuildTool "$tools\aapt2.exe" compile --dir android/res -o "$stage\res.zip"
Invoke-BuildTool "$tools\aapt2.exe" link -o "$stage\app.apk" -I $lib --manifest android/AndroidManifest.xml -A "$stage\assets" "$stage\res.zip"
Invoke-BuildTool java.exe -cp "$tools\lib\d8.jar" com.android.tools.r8.D8 --release --lib $lib --min-api 28 --output "$stage\dex" "$stage\app.jar" $zxing
Invoke-BuildTool 'jar.exe' uf "$stage\app.apk" -C "$stage\dex" classes.dex
Invoke-BuildTool "$tools\zipalign.exe" -f -p 4 "$stage\app.apk" "$stage\aligned.apk"
$vault=Join-Path $env:LOCALAPPDATA 'KeyFlowPublisher'
$password=[Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes("$vault\android-password.dpapi"),$null,'CurrentUser')
$env:KEYFLOW_BUILD_SECRET=[Convert]::ToBase64String($password)
try{
    Invoke-BuildTool java.exe -jar "$tools\lib\apksigner.jar" sign --ks "$vault\keyflow.p12" --ks-key-alias keyflow --ks-pass env:KEYFLOW_BUILD_SECRET --v4-signing-enabled false --out $dest "$stage\aligned.apk"
} finally {Remove-Item Env:KEYFLOW_BUILD_SECRET}
Invoke-BuildTool java.exe -jar "$tools\lib\apksigner.jar" verify --verbose --print-certs $dest
"$((Get-FileHash $dest).Hash)  $(Split-Path $dest -Leaf)" | Set-Content "$dest.sha256" -Encoding ascii
Write-Output "Built $dest"
