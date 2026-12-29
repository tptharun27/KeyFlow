# Windows x64 GNU toolchain. Requires cargo, MinGW, Python and PowerShell.
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
$fs = New-Object -ComObject Scripting.FileSystemObject
$bin = $fs.GetFolder((Split-Path (Get-Command x86_64-w64-mingw32-gcc).Source)).ShortPath
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = Join-Path $bin 'x86_64-w64-mingw32-gcc.exe'
$env:RUSTFLAGS = '-C link-arg=-no-canonical-prefixes'
$env:WINDRES = 'windres'
$env:AR = 'ar'
New-Item -ItemType Directory -Force -Path 'target\security','dist' | Out-Null
$tools = "$PWD\target\security"
$audit = "$tools\audit\cargo-audit-x86_64-pc-windows-msvc-v0.23.0\cargo-audit.exe"
if (-not (Test-Path -LiteralPath $audit)) {
    $asset = 'cargo-audit-x86_64-pc-windows-msvc-v0.23.0.zip'
    Invoke-WebRequest "https://github.com/rustsec/rustsec/releases/download/cargo-audit/v0.23.0/$asset" -OutFile "$tools\audit.zip" -UseBasicParsing
    if ((Get-FileHash "$tools\audit.zip").Hash -ne 'AAFEB61206730029601A72E669A12231F8674427E6248D02F6CB382CB36D56B4') { throw 'Audit package hash mismatch.' }
    Expand-Archive "$tools\audit.zip" -DestinationPath "$tools\audit" -Force
}
if ((Get-FileHash $audit).Hash -ne 'DA6176C4FF085A66C3C56053D373B9599F72DABAD90FC8E318F0F054929CBB5A') {throw 'Unexpected audit tool.'}
& $audit audit --json > "$tools\release-audit.json"
if ($LASTEXITCODE -ne 0) { throw 'Review RustSec audit results before packaging.' }
$report = Get-Content "$tools\release-audit.json" -Raw | ConvertFrom-Json
$tree = cargo tree --locked --target x86_64-pc-windows-gnu -e normal,build --prefix none --format '{p}'
if ($LASTEXITCODE -ne 0) { throw 'Cannot inspect Windows dependencies.' }
foreach ($category in $report.warnings.PSObject.Properties) {
    foreach ($entry in $category.Value) {
        if ($tree -like "$($entry.package.name) v$($entry.package.version)*") {
            throw "Review Windows dependency warning $($entry.advisory.id)."
        }
    }
}
cargo test --release --locked
if ($LASTEXITCODE -ne 0) {throw 'Tests failed.'}
cargo build --release --locked
if ($LASTEXITCODE -ne 0) {throw 'Release build failed.'}
$loader = Get-ChildItem 'target\release\build' -File -Recurse -Filter WebView2Loader.dll |
    Where-Object FullName -Match '\\x64\\' | Sort-Object LastWriteTime -Descending | Select-Object -First 1
Copy-Item -LiteralPath $loader.FullName -Destination 'dist\WebView2Loader.dll' -Force
Copy-Item -LiteralPath 'target\release\KeyFlow.exe' -Destination 'dist\KeyFlow.exe' -Force
& "$PSScriptRoot\build-package.ps1"
