# Builds target\dist\alpona-<version>-windows-<arch>.zip, a -setup.exe where Inno Setup 6 is installed, and an
# unsigned .msix for the Microsoft Store, which signs it.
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

# The Windows SDK tools of this machine's kind, newest first.
$sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\$arch\makeappx.exe" -ErrorAction SilentlyContinue |
    Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
if ($sdk) {
    $msix = "target\windows\msix"
    New-Item -ItemType Directory -Force "$msix\tiles" | Out-Null
    Copy-Item target\release\alpona.exe, LICENSE $msix
    Copy-Item packaging\store\tiles\*.png "$msix\tiles"
    (Get-Content packaging\store\AppxManifest.xml -Raw).Replace("VERSION.0", "$version.0").Replace('"ARCH"', "`"$arch`"") |
        Set-Content "$msix\AppxManifest.xml" -Encoding utf8
    # The index that lets Windows find the tile files by size.
    & "$($sdk.DirectoryName)\makepri.exe" createconfig /cf target\windows\pri.xml /dq en-US /o | Out-Null
    & "$($sdk.DirectoryName)\makepri.exe" new /pr $msix /cf target\windows\pri.xml /of "$msix\resources.pri" /o | Out-Null
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    & $sdk.FullName pack /o /d $msix /p "target\dist\alpona-$version-windows-$arch.msix" | Select-Object -Last 2
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
}
Get-ChildItem target\dist
