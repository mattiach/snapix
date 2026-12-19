; Snapix installer. Inno Setup 6: `iscc dist\win\snapix.iss` after
; `cargo build --release -p snapix`; the setup lands in `target\installer`. scripts\release.ps1 sets
; the version and runs it.
;
; Per-user by default (no administrator rights, {autopf} = %LOCALAPPDATA%\Programs); the dialog
; offers "all users" too. Settings go to %APPDATA%\Snapix (the app sees its uninstaller next to the
; exe) and are kept on uninstall. A running Snapix is asked to quit (`--quit`) before installing and
; uninstalling. The uninstaller also removes what the app created for the user: the "Start with
; Windows" value and the Start menu link of the "when Snapix is closed" shortcut.
;
; Code signing (not done here: it needs your certificate): define a sign tool in the Inno Setup
; IDE or on the command line, e.g.
;   iscc "/Ssigntool=signtool.exe sign /fd sha256 /tr http://timestamp.digicert.com /td sha256 /a $f" dist\win\snapix.iss
; and uncomment SignTool/SignedUninstaller below. Sign target\release\snapix.exe the same way first.

#define AppName "Snapix"
#define AppVersion "1.3.77"
#define AppExe "snapix.exe"
; the icon (made from assets\icon\snapix.png by the build): setup and shortcuts use it
#define IconSrc AddBackslash(SourcePath) + "..\..\target\release\snapix.ico"
#ifexist IconSrc
  #define AppIcon "{app}\snapix.ico"
#else
  #define AppIcon "{app}\" + AppExe + ",0"
#endif

[Setup]
AppId={{9B4E2D17-5C3A-4F86-A1D0-7E6B2C8F4A35}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=mattiach
UninstallDisplayName={#AppName}
AppPublisherURL=https://github.com/mattiach/snapix
AppSupportURL=https://github.com/mattiach/snapix
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir=..\..\target\installer
OutputBaseFilename=snapix-{#AppVersion}-setup-x64
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
UninstallDisplayIcon={#AppIcon}
LicenseFile=..\..\LICENSE.md
; the Run value and the launch link are per user by nature, also in an all-users install
UsedUserAreasWarning=no
#ifexist IconSrc
SetupIconFile={#IconSrc}
#endif
;SignTool=signtool
;SignedUninstaller=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "italian"; MessagesFile: "compiler:Languages\Italian.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\..\target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\fonts\OFL.txt"; DestDir: "{app}\licenses"; DestName: "Lato-OFL.txt"; Flags: ignoreversion
Source: "..\..\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion
#ifexist IconSrc
Source: "{#IconSrc}"; DestDir: "{app}"; Flags: ignoreversion
#endif

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"; IconFilename: "{#AppIcon}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; IconFilename: "{#AppIcon}"; Tasks: desktopicon

[Registry]
; "Start with Windows" is written by the app when turned on; removed with the app
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Snapix"; Flags: uninsdeletevalue dontcreatekey

[UninstallDelete]
Type: files; Name: "{userprograms}\Snapix capture.lnk"
Type: files; Name: "{userstartup}\Snapix.lnk"

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{app}\{#AppExe}"; Parameters: "--quit"; Flags: runhidden waituntilterminated; RunOnceId: "QuitSnapix"

[Code]
// a tray app keeps its exe in use: ask a running Snapix to quit before its files are replaced
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  if FileExists(ExpandConstant('{app}\{#AppExe}')) then
  begin
    Exec(ExpandConstant('{app}\{#AppExe}'), '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
    // --quit only forwards the command: give the running instance a moment to exit
    Sleep(1000);
  end;
  Result := '';
end;
