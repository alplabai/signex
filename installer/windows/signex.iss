; Signex — Windows installer (InnoSetup)
;
; Invoked from CI via:
;   ISCC.exe installer\windows\signex.iss /DVersion=0.6.3 /DArch=x64
;
; /DVersion  — version string without the leading "v" (tag minus "v")
; /DArch     — "x64" or "arm64" — picks the right binary source path
; /DBinary   — absolute path to the compiled signex.exe; overrides the
;              target-default when testing locally.
; /DTextconv — absolute path to the compiled signex-textconv.exe, the footprint
;              diff program git runs; without it none is installed.
;
; Another product on signex-app sets these to install beside Signex
; (docs/BUILDING_ON_SIGNEX_APP.md, "Packages"); without them this is Signex:
; /DProductName     — name people see
; /DProductBin      — binary and file name, without ".exe"
; /DProductId       — its own AppId, a GUID with no braces
; /DProductProgId   — prefix of its file type ids, letters and digits
; /DProductIcon     — absolute path to its .ico
; /DProductUrl, /DProductSupportUrl, /DProductUpdatesUrl
; /DProductLicenses — folder of more licence files to install

#ifndef ProductName
  #define ProductName "Signex"
#endif
#ifndef ProductBin
  #define ProductBin "signex"
#endif
#ifndef ProductId
  #define ProductId "C4E84F2F-1D41-4FA9-9D8F-67D37CA0F7FC"
#endif
#ifndef ProductProgId
  #define ProductProgId "Signex"
#endif
#ifndef ProductIcon
  #define ProductIcon "signex.ico"
#endif
#ifndef ProductUrl
  #define ProductUrl "https://github.com/alplabai/signex"
#endif
#ifndef ProductSupportUrl
  #define ProductSupportUrl "https://github.com/alplabai/signex/issues"
#endif
#ifndef ProductUpdatesUrl
  #define ProductUpdatesUrl "https://github.com/alplabai/signex/releases"
#endif
; Two products with one AppId replace each other, and with one ProgId take
; each other's file types away.
#if ProductBin != "signex"
  #if ProductId == "C4E84F2F-1D41-4FA9-9D8F-67D37CA0F7FC" || ProductProgId == "Signex" || ProductName == "Signex"
    #error Set ProductName, ProductId and ProductProgId together with ProductBin
  #endif
#else
  #if ProductId != "C4E84F2F-1D41-4FA9-9D8F-67D37CA0F7FC" || ProductProgId != "Signex"
    #error Set ProductBin together with ProductId and ProductProgId
  #endif
#endif

#ifndef Version
  #define Version "0.0.0"
#endif

#ifndef Arch
  #define Arch "x64"
#endif

#if Arch == "x64"
  #define TargetTriple "x86_64-pc-windows-msvc"
  #define ArchSuffix "x86_64"
  #define ArchAllowed "x64compatible"
  #define ArchInstallIn64Bit "x64compatible"
#elif Arch == "arm64"
  #define TargetTriple "aarch64-pc-windows-msvc"
  #define ArchSuffix "aarch64"
  #define ArchAllowed "arm64"
  #define ArchInstallIn64Bit "arm64"
#endif

#ifndef Binary
  #define Binary "..\..\target\" + TargetTriple + "\release\" + ProductBin + ".exe"
#endif

[Setup]
AppId={{{#ProductId}}
AppName={#ProductName}
AppVersion={#Version}
AppVerName={#ProductName} {#Version}
AppPublisher=alpCaner
AppPublisherURL={#ProductUrl}
AppSupportURL={#ProductSupportUrl}
AppUpdatesURL={#ProductUpdatesUrl}
DefaultDirName={autopf}\{#ProductName}
DefaultGroupName={#ProductName}
AllowNoIcons=yes
LicenseFile=
OutputDir=.
OutputBaseFilename={#ProductBin}-setup-{#ArchSuffix}-{#Version}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
; The .ico is produced by installer/build-icons.sh and lives next to this script.
; Silently skipped if the file is absent (e.g. a first clone before running the script).
#if FileExists(ProductIcon)
  SetupIconFile={#ProductIcon}
#endif
#ifdef Sign
; Sign the installer AND the uninstaller stub. `signex` is defined on the
; ISCC command line (/Ssignex=...) by release.yml, only when a certificate
; exists; builds without one never define Sign.
SignTool=signex
SignedUninstaller=yes
#endif
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed={#ArchAllowed}
ArchitecturesInstallIn64BitMode={#ArchInstallIn64Bit}
UninstallDisplayIcon={app}\{#ProductBin}.exe
UninstallDisplayName={#ProductName} {#Version}
DisableProgramGroupPage=auto

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Binary}"; DestDir: "{app}"; Flags: ignoreversion
#ifdef Textconv
Source: "{#Textconv}"; DestDir: "{app}"; DestName: "signex-textconv.exe"; Flags: ignoreversion
#endif
; Licenses of the fonts compiled into the binary (#1179).
Source: "..\..\crates\signex-app\assets\fonts\OFL-*.md"; DestDir: "{app}\licenses\fonts"; Flags: ignoreversion
; The typst-assets fonts the Design Notebook embeds: OFL, GUST, Bitstream Vera (#3023).
Source: "..\..\crates\signex-notebook\fonts\*.md"; DestDir: "{app}\licenses\fonts"; Flags: ignoreversion
; Licence, NOTICE and third-party notices (Apache-2.0 §4(d), #2487).
Source: "..\..\LICENSE"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\..\LICENSES\Apache-2.0.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\..\NOTICE"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\..\THIRD_PARTY_NOTICES.md"; DestDir: "{app}\licenses"; Flags: ignoreversion
#ifdef ProductLicenses
Source: "{#ProductLicenses}\*"; DestDir: "{app}\licenses\{#ProductBin}"; Flags: ignoreversion recursesubdirs createallsubdirs
#endif
#if FileExists(ProductIcon)
Source: "{#ProductIcon}"; DestDir: "{app}"; DestName: "{#ProductBin}.ico"; Flags: ignoreversion
#endif
; Per-file-type .ico files for Signex's native .snx*** extensions.
; Produced by installer/build-file-icons.sh into installer/windows/files/.
; Each `#if FileExists` branch is guarded so a fresh clone still builds
; even before `build-file-icons.sh` has been run.
#if FileExists("files\snxprj.ico")
Source: "files\snxprj.ico"; DestDir: "{app}\files"; Flags: ignoreversion
#endif
#if FileExists("files\snxsch.ico")
Source: "files\snxsch.ico"; DestDir: "{app}\files"; Flags: ignoreversion
#endif
#if FileExists("files\snxpcb.ico")
Source: "files\snxpcb.ico"; DestDir: "{app}\files"; Flags: ignoreversion
#endif
#if FileExists("files\snxfpt.ico")
Source: "files\snxfpt.ico"; DestDir: "{app}\files"; Flags: ignoreversion
#endif
#if FileExists("files\snxsim.ico")
Source: "files\snxsim.ico"; DestDir: "{app}\files"; Flags: ignoreversion
#endif
#if FileExists("files\snxlib.ico")
Source: "files\snxlib.ico"; DestDir: "{app}\files"; Flags: ignoreversion
#endif
#if FileExists("files\snxsym.ico")
Source: "files\snxsym.ico"; DestDir: "{app}\files"; Flags: ignoreversion
#endif
#if FileExists("files\snxblk.ico")
Source: "files\snxblk.ico"; DestDir: "{app}\files"; Flags: ignoreversion
#endif
#if FileExists("files\snxpkg.ico")
Source: "files\snxpkg.ico"; DestDir: "{app}\files"; Flags: ignoreversion
#endif
#if FileExists("files\snxmat.ico")
Source: "files\snxmat.ico"; DestDir: "{app}\files"; Flags: ignoreversion
#endif
#if FileExists("files\snxcfg.ico")
Source: "files\snxcfg.ico"; DestDir: "{app}\files"; Flags: ignoreversion
#endif
#if FileExists("files\snxmod.ico")
Source: "files\snxmod.ico"; DestDir: "{app}\files"; Flags: ignoreversion
#endif

; Stock library (assets/stock-library/**) -> {app}\library\, so the app finds
; <exe dir>\library\Stock.snxlib. Guarded so a clone without the generated
; assets still builds. .git and .gitkeep are never shipped.
#if FileExists("..\..\assets\stock-library\Stock.snxlib")
Source: "..\..\assets\stock-library\*"; DestDir: "{app}\library"; Excludes: ".git,.gitkeep"; Flags: ignoreversion recursesubdirs createallsubdirs
#endif

[Icons]
#if FileExists(ProductIcon)
  #define IconOpt "; IconFilename: ""{app}\" + ProductBin + ".ico"""
#else
  #define IconOpt ""
#endif
Name: "{group}\{#ProductName}"; Filename: "{app}\{#ProductBin}.exe"{#IconOpt}
Name: "{group}\{cm:UninstallProgram,{#ProductName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#ProductName}"; Filename: "{app}\{#ProductBin}.exe"; Tasks: desktopicon{#IconOpt}

[Registry]
; File associations for Signex's native .snx*** extensions.
; Each extension: user-scope HKCU root (matches PrivilegesRequired=lowest),
; a ProgId keyed under `Signex.<ext>`, a DefaultIcon pointing at the
; per-type .ico shipped in {app}\files\, and an `open` verb that passes
; the clicked file path to signex.exe via "%1".
; Covers: snxprj, snxsch, snxpcb, snxfpt, snxsim, snxlib, snxsym, snxblk.
Root: HKCU; Subkey: "Software\Classes\.snxprj"; ValueType: string; ValueData: "{#ProductProgId}.snxprj"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxprj"; ValueType: string; ValueData: "Signex Project"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxprj\DefaultIcon"; ValueType: string; ValueData: "{app}\files\snxprj.ico"
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxprj\shell\open\command"; ValueType: string; ValueData: """{app}\{#ProductBin}.exe"" ""%1"""

Root: HKCU; Subkey: "Software\Classes\.snxsch"; ValueType: string; ValueData: "{#ProductProgId}.snxsch"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxsch"; ValueType: string; ValueData: "Signex Schematic"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxsch\DefaultIcon"; ValueType: string; ValueData: "{app}\files\snxsch.ico"
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxsch\shell\open\command"; ValueType: string; ValueData: """{app}\{#ProductBin}.exe"" ""%1"""

Root: HKCU; Subkey: "Software\Classes\.snxpcb"; ValueType: string; ValueData: "{#ProductProgId}.snxpcb"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxpcb"; ValueType: string; ValueData: "Signex PCB"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxpcb\DefaultIcon"; ValueType: string; ValueData: "{app}\files\snxpcb.ico"
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxpcb\shell\open\command"; ValueType: string; ValueData: """{app}\{#ProductBin}.exe"" ""%1"""

Root: HKCU; Subkey: "Software\Classes\.snxfpt"; ValueType: string; ValueData: "{#ProductProgId}.snxfpt"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxfpt"; ValueType: string; ValueData: "Signex Footprint"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxfpt\DefaultIcon"; ValueType: string; ValueData: "{app}\files\snxfpt.ico"
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxfpt\shell\open\command"; ValueType: string; ValueData: """{app}\{#ProductBin}.exe"" ""%1"""

Root: HKCU; Subkey: "Software\Classes\.snxsim"; ValueType: string; ValueData: "{#ProductProgId}.snxsim"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxsim"; ValueType: string; ValueData: "Signex Simulation"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxsim\DefaultIcon"; ValueType: string; ValueData: "{app}\files\snxsim.ico"
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxsim\shell\open\command"; ValueType: string; ValueData: """{app}\{#ProductBin}.exe"" ""%1"""

Root: HKCU; Subkey: "Software\Classes\.snxlib"; ValueType: string; ValueData: "{#ProductProgId}.snxlib"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxlib"; ValueType: string; ValueData: "Signex Library"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxlib\DefaultIcon"; ValueType: string; ValueData: "{app}\files\snxlib.ico"
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxlib\shell\open\command"; ValueType: string; ValueData: """{app}\{#ProductBin}.exe"" ""%1"""

Root: HKCU; Subkey: "Software\Classes\.snxsym"; ValueType: string; ValueData: "{#ProductProgId}.snxsym"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxsym"; ValueType: string; ValueData: "Signex Symbol"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxsym\DefaultIcon"; ValueType: string; ValueData: "{app}\files\snxsym.ico"
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxsym\shell\open\command"; ValueType: string; ValueData: """{app}\{#ProductBin}.exe"" ""%1"""

Root: HKCU; Subkey: "Software\Classes\.snxblk"; ValueType: string; ValueData: "{#ProductProgId}.snxblk"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxblk"; ValueType: string; ValueData: "Signex Block Diagram"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxblk\DefaultIcon"; ValueType: string; ValueData: "{app}\files\snxblk.ico"
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxblk\shell\open\command"; ValueType: string; ValueData: """{app}\{#ProductBin}.exe"" ""%1"""

Root: HKCU; Subkey: "Software\Classes\.snxpkg"; ValueType: string; ValueData: "{#ProductProgId}.snxpkg"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxpkg"; ValueType: string; ValueData: "Signex Package"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxpkg\DefaultIcon"; ValueType: string; ValueData: "{app}\files\snxpkg.ico"
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxpkg\shell\open\command"; ValueType: string; ValueData: """{app}\{#ProductBin}.exe"" ""%1"""

Root: HKCU; Subkey: "Software\Classes\.snxmat"; ValueType: string; ValueData: "{#ProductProgId}.snxmat"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxmat"; ValueType: string; ValueData: "Signex PCB Material"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxmat\DefaultIcon"; ValueType: string; ValueData: "{app}\files\snxmat.ico"
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxmat\shell\open\command"; ValueType: string; ValueData: """{app}\{#ProductBin}.exe"" ""%1"""

Root: HKCU; Subkey: "Software\Classes\.snxcfg"; ValueType: string; ValueData: "{#ProductProgId}.snxcfg"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxcfg"; ValueType: string; ValueData: "Signex Config"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxcfg\DefaultIcon"; ValueType: string; ValueData: "{app}\files\snxcfg.ico"
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxcfg\shell\open\command"; ValueType: string; ValueData: """{app}\{#ProductBin}.exe"" ""%1"""

Root: HKCU; Subkey: "Software\Classes\.snxmod"; ValueType: string; ValueData: "{#ProductProgId}.snxmod"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxmod"; ValueType: string; ValueData: "Signex SPICE Model"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxmod\DefaultIcon"; ValueType: string; ValueData: "{app}\files\snxmod.ico"
Root: HKCU; Subkey: "Software\Classes\{#ProductProgId}.snxmod\shell\open\command"; ValueType: string; ValueData: """{app}\{#ProductBin}.exe"" ""%1"""

[UninstallDelete]
; Leave no orphaned library\ directory behind.
Type: filesandordirs; Name: "{app}\library"

[Run]
Filename: "{app}\{#ProductBin}.exe"; Description: "{cm:LaunchProgram,{#ProductName}}"; Flags: nowait postinstall skipifsilent
