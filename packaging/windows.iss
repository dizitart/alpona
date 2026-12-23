; Installer for Windows. Called by windows.ps1 with /DVersion and /DArch (x64 or arm64).
#if Arch == "arm64"
  #define Cpu "arm64"
#else
  #define Cpu "x64compatible"
#endif
[Setup]
AppId={{B0C2B7B5-6B0B-4F0E-9A53-2E6B7C1D8A41}
AppName=Alpona
AppVersion={#Version}
AppPublisher=Dizitart
AppPublisherURL=https://alpona.dizitart.com
AppSupportURL=https://github.com/dizitart/alpona/issues
DefaultDirName={autopf}\Alpona
DisableProgramGroupPage=yes
LicenseFile=..\LICENSE
SetupIconFile=icon.ico
UninstallDisplayName=Alpona
UninstallDisplayIcon={app}\alpona.exe
OutputDir=..\target\dist
OutputBaseFilename=alpona-{#Version}-windows-{#Arch}-setup
ArchitecturesAllowed={#Cpu}
ArchitecturesInstallIn64BitMode={#Cpu}
; For this user only; no administrator needed.
PrivilegesRequired=lowest
WizardStyle=modern
SolidCompression=yes

[Files]
Source: "..\target\windows\Alpona\*"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Alpona"; Filename: "{app}\alpona.exe"

[Run]
Filename: "{app}\alpona.exe"; Description: "Open Alpona"; Flags: nowait postinstall skipifsilent
; An update started from Alpona opens it again.
Filename: "{app}\alpona.exe"; Flags: nowait; Check: Updating

[Code]
function Updating: Boolean;
begin
  Result := ExpandConstant('{param:UPDATE|0}') = '1';
end;
