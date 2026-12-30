# Run with PowerShell 7. The publisher's private keys never go into the repo.
param([switch]$Initialize, [string]$Installer)
$ErrorActionPreference='Stop'
$vault=Join-Path $env:LOCALAPPDATA 'KeyFlowPublisher'
$public=Join-Path $PSScriptRoot '..\assets\publisher.bin'
$secret=Join-Path $vault 'windows-key.dpapi'
$pass=Join-Path $vault 'android-password.dpapi'
$store=Join-Path $vault 'keyflow.p12'
function Protect-KeyFlowBytes([byte[]]$bytes,[string]$file){
    [IO.File]::WriteAllBytes($file,[Security.Cryptography.ProtectedData]::Protect($bytes,$null,'CurrentUser'))
}
function Read-KeyFlowBytes([string]$file){
    return ,([Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($file),$null,'CurrentUser'))
}
if($Initialize){
    New-Item -ItemType Directory -Force -Path $vault | Out-Null
    if(!(Test-Path $secret)){
        if(Test-Path $public){throw 'Restore the existing KeyFlow publisher keys before signing.'}
        $ec=[Security.Cryptography.ECDsa]::Create([Security.Cryptography.ECCurve+NamedCurves]::nistP256)
        Protect-KeyFlowBytes $ec.ExportPkcs8PrivateKey() $secret
        $pt=$ec.ExportParameters($false).Q
        [IO.File]::WriteAllBytes($public,([byte[]]@(4)+$pt.X+$pt.Y))
        $ec.Dispose()
    }
    if(!(Test-Path $store)){
        if(!(Test-Path $pass)){Protect-KeyFlowBytes ([Security.Cryptography.RandomNumberGenerator]::GetBytes(32)) $pass}
        $env:KEYFLOW_BUILD_SECRET=[Convert]::ToBase64String((Read-KeyFlowBytes $pass))
        try {
            & keytool.exe -genkeypair -alias keyflow -keystore $store -storetype PKCS12 -storepass:env KEYFLOW_BUILD_SECRET -keypass:env KEYFLOW_BUILD_SECRET -keyalg RSA -keysize 3072 -validity 12000 -dname 'CN=Tharun Pranav, OU=KeyFlow'
            if($LASTEXITCODE){throw 'Could not generate Android signing key.'}
        } finally { Remove-Item Env:KEYFLOW_BUILD_SECRET }
    }
}
if($Installer) {
    $ec=[Security.Cryptography.ECDsa]::Create()
    $size=0
    $ec.ImportPkcs8PrivateKey((Read-KeyFlowBytes $secret), [ref]$size)
    $pt=$ec.ExportParameters($false).Q
    if([Convert]::ToHexString([byte[]]@(4)+$pt.X+$pt.Y) -ne [Convert]::ToHexString([IO.File]::ReadAllBytes($public))){throw 'Publisher key mismatch.'}
    $file=(Resolve-Path -LiteralPath $Installer).Path
    $name=Split-Path $file -Leaf
    $data=[Text.Encoding]::UTF8.GetBytes($name) + [IO.File]::ReadAllBytes($file)
    [IO.File]::WriteAllBytes("$file.sig",$ec.SignData([byte[]]$data,[Security.Cryptography.HashAlgorithmName]::SHA256))
    $ec.Dispose()
}
