; DeluxePaint's Windows installer, for Inno Setup 6. The release workflow
; builds it; to build it by hand, from the repository's folder:
;
;   cargo build --release
;   cargo run --release -p deluxepaint --example make_icons -- target\icons
;   iscc /DVersion=0.1.0 packaging\windows\DeluxePaint.iss
;
; It installs for everyone (asking for an administrator) or, if chosen in
; its first page, for this user only. It adds DeluxePaint to the Start menu
; and opens IFF pictures and animations with it; for PNG, GIF and the other
; common formats it is offered under Open With.

#ifndef Version
  #define Version "0.0.0"
#endif
; The repository, from this file's folder (Inno Setup reads paths from there).
#define Root "..\.."

[Setup]
AppId={{1520E818-F3BB-4ECD-AC80-FA459DF7C76B}
AppName=DeluxePaint
AppVersion={#Version}
AppVerName=DeluxePaint {#Version}
AppPublisher=jwindberg
VersionInfoVersion={#Version}
DefaultDirName={autopf}\DeluxePaint
DefaultGroupName=DeluxePaint
DisableProgramGroupPage=yes
PrivilegesRequired=admin
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
ChangesAssociations=yes
SetupIconFile={#Root}\target\icons\icon.ico
UninstallDisplayIcon={app}\DeluxePaint.exe
UninstallDisplayName=DeluxePaint
OutputDir={#Root}\target\installer
OutputBaseFilename=DeluxePaint-{#Version}-windows-x64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "iff"; Description: "Open IFF pictures and animations (.iff, .ilbm, .lbm, .anim) with DeluxePaint"; GroupDescription: "File types:"

[Files]
Source: "{#Root}\target\release\DeluxePaint.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\DeluxePaint"; Filename: "{app}\DeluxePaint.exe"
Name: "{autodesktop}\DeluxePaint"; Filename: "{app}\DeluxePaint.exe"; Tasks: desktopicon

[Registry]
; The program, for Open With and the Default Apps settings.
Root: HKA; Subkey: "Software\Classes\Applications\DeluxePaint.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "DeluxePaint"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\DeluxePaint.exe\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\DeluxePaint.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\Applications\DeluxePaint.exe\SupportedTypes"; ValueType: string; ValueName: ".iff"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\DeluxePaint.exe\SupportedTypes"; ValueType: string; ValueName: ".ilbm"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\DeluxePaint.exe\SupportedTypes"; ValueType: string; ValueName: ".lbm"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\DeluxePaint.exe\SupportedTypes"; ValueType: string; ValueName: ".anim"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\DeluxePaint.exe\SupportedTypes"; ValueType: string; ValueName: ".png"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\DeluxePaint.exe\SupportedTypes"; ValueType: string; ValueName: ".gif"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\DeluxePaint.exe\SupportedTypes"; ValueType: string; ValueName: ".jpg"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\DeluxePaint.exe\SupportedTypes"; ValueType: string; ValueName: ".jpeg"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\DeluxePaint.exe\SupportedTypes"; ValueType: string; ValueName: ".bmp"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\DeluxePaint.exe\SupportedTypes"; ValueType: string; ValueName: ".webp"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\DeluxePaint.exe\SupportedTypes"; ValueType: string; ValueName: ".tif"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\DeluxePaint.exe\SupportedTypes"; ValueType: string; ValueName: ".tiff"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\DeluxePaint.exe\SupportedTypes"; ValueType: string; ValueName: ".pcx"; ValueData: ""

; The IFF types' own kinds of file.
Root: HKA; Subkey: "Software\Classes\DeluxePaint.Picture"; ValueType: string; ValueName: ""; ValueData: "IFF Picture"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\DeluxePaint.Picture\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\DeluxePaint.exe,0"
Root: HKA; Subkey: "Software\Classes\DeluxePaint.Picture\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\DeluxePaint.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\DeluxePaint.Animation"; ValueType: string; ValueName: ""; ValueData: "IFF Animation"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\DeluxePaint.Animation\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\DeluxePaint.exe,0"
Root: HKA; Subkey: "Software\Classes\DeluxePaint.Animation\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\DeluxePaint.exe"" ""%1"""

; The IFF extensions, opened with DeluxePaint (the task above).
Root: HKA; Subkey: "Software\Classes\.iff"; ValueType: string; ValueName: ""; ValueData: "DeluxePaint.Picture"; Flags: uninsdeletevalue; Tasks: iff
Root: HKA; Subkey: "Software\Classes\.ilbm"; ValueType: string; ValueName: ""; ValueData: "DeluxePaint.Picture"; Flags: uninsdeletevalue; Tasks: iff
Root: HKA; Subkey: "Software\Classes\.lbm"; ValueType: string; ValueName: ""; ValueData: "DeluxePaint.Picture"; Flags: uninsdeletevalue; Tasks: iff
Root: HKA; Subkey: "Software\Classes\.anim"; ValueType: string; ValueName: ""; ValueData: "DeluxePaint.Animation"; Flags: uninsdeletevalue; Tasks: iff

; The common formats: offered under Open With, never taken over.
Root: HKA; Subkey: "Software\Classes\.png\OpenWithProgids"; ValueType: string; ValueName: "DeluxePaint.Picture"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.gif\OpenWithProgids"; ValueType: string; ValueName: "DeluxePaint.Picture"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.jpg\OpenWithProgids"; ValueType: string; ValueName: "DeluxePaint.Picture"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.jpeg\OpenWithProgids"; ValueType: string; ValueName: "DeluxePaint.Picture"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.bmp\OpenWithProgids"; ValueType: string; ValueName: "DeluxePaint.Picture"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.webp\OpenWithProgids"; ValueType: string; ValueName: "DeluxePaint.Picture"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.tif\OpenWithProgids"; ValueType: string; ValueName: "DeluxePaint.Picture"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.tiff\OpenWithProgids"; ValueType: string; ValueName: "DeluxePaint.Picture"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.pcx\OpenWithProgids"; ValueType: string; ValueName: "DeluxePaint.Picture"; ValueData: ""; Flags: uninsdeletevalue

[Run]
Filename: "{app}\DeluxePaint.exe"; Description: "{cm:LaunchProgram,DeluxePaint}"; Flags: nowait postinstall skipifsilent
