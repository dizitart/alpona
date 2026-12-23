# Builds target\windows\alpona-<version>-<arch>.zip. Needs the Visual Studio C++ tools with the Windows SDK.
$ErrorActionPreference = "Stop"
Set-Location "$PSScriptRoot\.."
cargo build --release --locked -p alpona
if ($LASTEXITCODE) { exit $LASTEXITCODE }
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$out = "target\windows\Alpona"
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item target\release\alpona.exe, LICENSE, README.md $out
$zip = "target\windows\alpona-$version-$($env:PROCESSOR_ARCHITECTURE.ToLower()).zip"
Compress-Archive -Force $out $zip
Get-Item $zip
