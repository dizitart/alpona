# Builds target\dist\alpona-<version>-windows-<arch>.zip, and a -setup.exe where Inno Setup 6 is installed.
# Needs the Visual Studio C++ tools with the Windows SDK.
$ErrorActionPreference = "Stop"
Set-Location "$PSScriptRoot\.."
cargo build --release --locked -p alpona
if ($LASTEXITCODE) { exit $LASTEXITCODE }
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$arch = if ((rustc -vV) -match '^host: aarch64') { "arm64" } else { "x64" }
$out = "target\windows\Alpona"
New-Item -ItemType Directory -Force $out, target\dist | Out-Null
Copy-Item target\release\alpona.exe, LICENSE, README.md $out
Compress-Archive -Force $out "target\dist\alpona-$version-windows-$arch.zip"
$iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe" |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if ($iscc) {
    & $iscc /Qp "/DVersion=$version" "/DArch=$arch" packaging\windows.iss
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
}
Get-ChildItem target\dist
