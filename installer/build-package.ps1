$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
$cache = Join-Path $PWD 'target\packaging'
New-Item -ItemType Directory -Force -Path $cache | Out-Null
function Get-PackageInput([string]$Name, [string]$Url, [string]$Publisher = '') {
    $path = Join-Path $cache $Name
    if (-not (Test-Path -LiteralPath $path)) {
        Invoke-WebRequest -Uri $Url -OutFile $path -UseBasicParsing
    }
    if ($Publisher) {
        $signature = Get-AuthenticodeSignature -LiteralPath $path
        if ($signature.Status -ne 'Valid' -or -not $signature.SignerCertificate.Subject.StartsWith("CN=$Publisher,")) {
            throw "Unexpected Authenticode signature on $Name"
        }
    }
}
Get-PackageInput 'innosetup.exe' 'https://github.com/jrsoftware/issrc/releases/download/is-6_7_4/innosetup-6.7.4.exe' 'Pyrsys B.V.'
Get-PackageInput 'MicrosoftEdgeWebview2Setup.exe' 'https://go.microsoft.com/fwlink/p/?LinkId=2124703' 'Microsoft Corporation'
Get-PackageInput 'webview2.zip' 'https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/1.0.3650.58/microsoft.web.webview2.1.0.3650.58.nupkg'
Get-PackageInput 'webview2-rs-LICENSE.txt' 'https://raw.githubusercontent.com/wravery/webview2-rs/main/LICENSE'
$compiler = "$cache\Inno\ISCC.exe"
if ((Get-FileHash "$cache\innosetup.exe").Hash -ne 'A549929319F9120716677C685535CA4671E4B937B5FDC87E2585F32D8EB30E8C') {
    throw 'Unexpected Inno Setup distribution.'
}
if (-not (Test-Path -LiteralPath $compiler)) {
    $argsInno = @('/VERYSILENT','/SP-','/SUPPRESSMSGBOXES','/NORESTART','/PORTABLE=1','/CURRENTUSER',('/DIR="' + $cache + '\Inno"'))
    $process = Start-Process -FilePath "$cache\innosetup.exe" -ArgumentList $argsInno -WindowStyle Hidden -Wait -PassThru
    if ($process.ExitCode -ne 0) {throw 'Portable Inno Setup extraction failed.'}
}
$pins = @{
    'Inno\ISCC.exe' = 'F02FA0E5F237B47D7ED1EDAE9B991866EC94FE02AF61EB6A73E94F92FE8E0604'
    'Inno\ISCmplr.dll' = '236555054CA65194C69544B4EF1D49EA345259745F5C4A2005ACA7B5674E7CFF'
    'webview2.zip' = '911A472128C82AC8BAA0C486C23342CC9DD6E7DC50D754E676726642CA065C60'
    'webview2-rs-LICENSE.txt' = '0DCF41516E608BBCB6CDC5229FEB7B86FE4A643B85E7DF251133C93408FDAC73'
}
foreach ($item in $pins.GetEnumerator()) {
    if ((Get-FileHash -LiteralPath (Join-Path $cache $item.Key)).Hash -ne $item.Value) {
        throw "Unexpected build input. Review the new version of $($item.Key) before packaging."
    }
}
$version = (Get-Item dist\KeyFlow.exe).VersionInfo.ProductVersion
if ($version -ne '3.0.0') {throw 'Update the installer version and notices before packaging another release.'}
if ((Get-FileHash 'dist\KeyFlow.exe').Hash -ne (Get-FileHash 'target\release\KeyFlow.exe').Hash) {
    throw 'The staged executable does not match the local release build.'
}
if ((Get-AuthenticodeSignature -LiteralPath 'dist\WebView2Loader.dll').Status -ne 'Valid') {
    throw 'WebView2Loader signature is invalid.'
}
python installer/notices.py
if ($LASTEXITCODE -ne 0) {throw 'Failed to assemble third-party notices.'}
& $compiler /Q installer/KeyFlow.iss
if ($LASTEXITCODE -ne 0) {throw 'Installer compilation failed.'}
$setup = Get-Item "dist\KeyFlow-$version-Windows-x64-Setup.exe"
& "$PSScriptRoot\sign-release.ps1" -Installer $setup.FullName
$digest = (Get-FileHash -LiteralPath $setup.FullName -Algorithm SHA256).Hash
"$digest  $($setup.Name)" | Set-Content -Encoding ascii -LiteralPath "$($setup.FullName).sha256"
Write-Output "Share $($setup.FullName)"
