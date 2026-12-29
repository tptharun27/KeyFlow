$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
$setup = (Resolve-Path 'dist\KeyFlow-Free-2.1.0-Windows-x64-Setup.exe').Path
$root = Join-Path $PWD ('target\packaging\validation-' + [Guid]::NewGuid().ToString('N'))
$dest = Join-Path $root 'KeyFlow Free'
$registration = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{420891E5-4B07-4B25-8EBE-61DCF945B99E}_is1'
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'KeyFlow Free.lnk'
$isolated = (Test-Path -LiteralPath $registration) -or (Test-Path -LiteralPath $shortcut)
if (-not (Test-Path 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}')) {
    throw 'This test requires WebView2 to be present.'
}
New-Item -ItemType Directory -Path $root | Out-Null
Write-Output "Test directory $root"
if ($isolated) {
    # Never repair, replace or uninstall the user's installed app during a test.
    $testId = [Guid]::NewGuid().ToString().ToUpperInvariant()
    $name = 'KeyFlow QA ' + $testId.Substring(0,8)
    $registration = $registration.Replace('420891E5-4B07-4B25-8EBE-61DCF945B99E', $testId)
    $shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) ($name + '.lnk')
    if ((Test-Path -LiteralPath $registration) -or (Test-Path -LiteralPath $shortcut)) {throw 'Test identity already exists.'}
    $source = [IO.File]::ReadAllText("$PSScriptRoot\KeyFlow.iss")
    $source = $source.Replace('420891E5-4B07-4B25-8EBE-61DCF945B99E',$testId).Replace('#define Product "KeyFlow Free"',('#define Product "'+$name+'"'))
    $source = $source.Replace('[Setup]', ("[Setup]" + [Environment]::NewLine + "SourceDir=$PSScriptRoot"))
    if (-not $source.Contains(('AppId={{'+$testId+'}')) -or -not $source.Contains(('#define Product "'+$name+'"'))) {throw 'Invalid test identity.'}
    [IO.File]::WriteAllText("$root\test.iss",$source)
    & "$PWD\target\packaging\Inno\ISCC.exe" /Q "/O$root" '/Ftest-setup' "$root\test.iss"
    if ($LASTEXITCODE -ne 0) {throw 'Test package compilation failed.'}
    $setup = "$root\test-setup.exe"
    Write-Output "Using temporary installer identity $name."
}
function Invoke-PackageCheck([string]$Path, [string]$Log, [string[]]$Extra) {
    $params = @('/VERYSILENT','/NORESTART','/SUPPRESSMSGBOXES',('/LOG="' + $root + '\' + $Log + '.log"')) + $Extra
    $run = Start-Process -FilePath $Path -ArgumentList $params -WindowStyle Hidden -Wait -PassThru
    if ($run.ExitCode -ne 0) { throw "$Log returned code $($run.ExitCode)" }
}
try {
    foreach ($stage in @('install','repair')) {
        Invoke-PackageCheck $setup $stage @('/SP-',('/DIR="' + $dest + '"'),'/TASKS=""')
        if (-not (Select-String -LiteralPath "$root\$stage.log" -SimpleMatch 'No download required' -Quiet)) {
            throw 'Runtime detection failed'
        }
        foreach ($src in @('dist\KeyFlow.exe','dist\WebView2Loader.dll','installer\Getting started.txt','installer\Third-party notices.txt')) {
            $copy = Join-Path $dest (Split-Path $src -Leaf)
            if ((Get-FileHash -LiteralPath $src).Hash -ne (Get-FileHash -LiteralPath $copy).Hash) {
                throw "Mismatch for $src"
            }
        }
        $entry = Get-ItemProperty -LiteralPath $registration
        if ($entry.DisplayVersion -ne '2.1.0' -or $entry.InstallLocation.TrimEnd('\') -ne $dest) {
            throw 'Unexpected uninstaller registration'
        }
        if (-not (Test-Path -LiteralPath $shortcut)) {throw 'Missing Start menu shortcut'}
        $link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
        if ($link.TargetPath -ne "$dest\KeyFlow.exe") { throw 'Invalid shortcut' }
        Write-Output "Verified $stage, file hashes, runtime detection, Start menu and uninstall entry."
    }
} finally {
    $uninstaller = Join-Path $dest 'unins000.exe'
    if (Test-Path -LiteralPath $uninstaller) {
        Invoke-PackageCheck $uninstaller 'uninstall' @()
        Start-Sleep -Seconds 2
    }
}
foreach ($path in @($registration, $shortcut, $dest)) {
    if (Test-Path -LiteralPath $path) { throw "Uninstall did not remove $path" }
}
Write-Output 'Verified uninstall.'
