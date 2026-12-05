; Pixel Neon Switch Pro 2 installer (Inno Setup 6). Mel & Ada.
; Build: cargo build --release in app\, then from the repository root: ISCC.exe installer\PixelNeonSwitchPro2.iss
; Output: dist\PixelNeonSwitchPro2-Setup-<version>.exe

#define AppName "Pixel Neon Switch Pro 2"
#ifndef AppVersion
  #define AppVersion "1.0.0"
#endif
#define AppExe "pixel-neon-switch-pro-2.exe"
#define Build "..\app\target\release"

[Setup]
AppId={{CCA19E9B-A966-4D8C-9C6C-6C938DE9ECD9}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=Mel & Ada
AppPublisherURL=https://pixelneonlab.com
AppSupportURL=https://github.com/Pixel-Neon-Lab/pixel-neon-switch-pro-2
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
; Program Files demande l'administrateur ; l'app, elle, tourne ensuite sans
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\dist
OutputBaseFilename=PixelNeonSwitchPro2-Setup-{#AppVersion}
SetupIconFile=..\app\assets\icon\themes\neon.ico
UninstallDisplayIcon={app}\{#AppExe}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
; On ferme nous-memes l'app avec --quitter (reglages sauves, manette lachee proprement)
CloseApplications=no

[Languages]
Name: "french"; MessagesFile: "compiler:Languages\French.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
french.StartWithWindows=Lancer Pixel Neon Switch Pro 2 avec Windows (cachée près de l'horloge)
english.StartWithWindows=Start Pixel Neon Switch Pro 2 with Windows (hidden near the clock)
french.StartupGroup=Démarrage
english.StartupGroup=Startup

[Tasks]
Name: "autostart"; Description: "{cm:StartWithWindows}"; GroupDescription: "{cm:StartupGroup}"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Build}\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\THIRD-PARTY-NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{group}\{cm:UninstallProgram,{#AppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Run]
; Le demarrage avec Windows est celui de l'app (sa cle Run, avec --autostart), pose pour l'utilisateur et non pour l'administrateur
Filename: "{app}\{#AppExe}"; Parameters: "--autostart-on"; Flags: runhidden waituntilterminated runasoriginaluser; Tasks: autostart
Filename: "{app}\{#AppExe}"; Parameters: "--autostart-off"; Flags: runhidden waituntilterminated runasoriginaluser; Check: not WizardIsTaskSelected('autostart')
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent runasoriginaluser

[UninstallRun]
Filename: "{app}\{#AppExe}"; Parameters: "--quitter"; Flags: runhidden waituntilterminated; RunOnceId: "Quit"
Filename: "{app}\{#AppExe}"; Parameters: "--autostart-off"; Flags: runhidden waituntilterminated; RunOnceId: "NoAutostart"

; Les reglages et profils de l'utilisateur (%APPDATA%\Pixel Neon Switch Pro 2) restent

[Code]
// Une copie qui tourne (installee ou de developpement) : on la ferme proprement avant de copier
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Rc: Integer;
begin
  Result := '';
  ExtractTemporaryFile('{#AppExe}');
  Exec(ExpandConstant('{tmp}\{#AppExe}'), '--quitter', '', SW_HIDE, ewWaitUntilTerminated, Rc);
end;
