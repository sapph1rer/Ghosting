; Installs Ghosting for the current user only: no administrator rights, now or for updates.
; release.ps1 passes in Version and Out.
#ifndef Version
  #define Version "0.0.0"
#endif
#ifndef Out
  #define Out "..\target\dist"
#endif

[Setup]
AppId={{6E0B0C0B-6D0A-4C0E-9C5D-5B1F3C2A7E41}
AppName=Ghosting
AppVersion={#Version}
AppVerName=Ghosting {#Version}
AppPublisher=Ghosting
AppPublisherURL=https://ghostrelay.link/
AppSupportURL=https://ghostrelay.link/
AppUpdatesURL=https://ghostrelay.link/
VersionInfoVersion={#Version}
DefaultDirName={localappdata}\Programs\Ghosting
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
MinVersion=10.0.17763
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile=..\LICENSE
SetupIconFile=..\assets\logo\icon.ico
UninstallDisplayIcon={app}\ghosting.exe
UninstallDisplayName=Ghosting
OutputDir={#Out}
OutputBaseFilename=Ghosting-{#Version}-windows-x64-setup
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern dynamic
; The app may still be closing when an update starts, or be sitting by the clock.
CloseApplications=force
RestartApplications=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "th"; MessagesFile: "compiler:Languages\Thai.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[CustomMessages]
en.Erase=Also delete your messages, keys and account from this computer?%n%nThis can't be undone. Choose No to keep them for the next time you install Ghosting.
th.Erase=ลบข้อความ กุญแจ และบัญชีออกจากคอมเครื่องนี้ด้วยไหม%n%nลบแล้วกู้คืนไม่ได้ เลือก ไม่ ถ้าอยากเก็บไว้ใช้ตอนติดตั้ง Ghosting ครั้งหน้า
ru.Erase=Удалить с этого компьютера также сообщения, ключи и аккаунт?%n%nЭто нельзя отменить. Нажмите «Нет», чтобы сохранить их до следующей установки Ghosting.
es.Erase=¿Eliminar también tus mensajes, claves y cuenta de este equipo?%n%nNo se puede deshacer. Elige No para conservarlos para la próxima vez que instales Ghosting.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"

[Files]
Source: "..\target\release\ghosting.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "{#Out}\third-party.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Ghosting"; Filename: "{app}\ghosting.exe"; AppUserModelID: "Ghosting.Desktop"
Name: "{autodesktop}\Ghosting"; Filename: "{app}\ghosting.exe"; AppUserModelID: "Ghosting.Desktop"; Tasks: desktopicon

[Run]
; After an update: back to the same profile.
Filename: "{app}\ghosting.exe"; Parameters: """{param:PROFILE|{localappdata}\Ghosting\ghosting.db}"""; Flags: nowait skipifnotsilent
Filename: "{app}\ghosting.exe"; Description: "{cm:LaunchProgram,Ghosting}"; Flags: nowait postinstall skipifsilent

[Registry]
; Written by the app's own switch; only taken away here.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Ghosting"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\Ghosting.Desktop"; ValueType: none; Flags: uninsdeletekey dontcreatekey

[Code]
procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  if (Step = usPostUninstall) and DirExists(ExpandConstant('{localappdata}\Ghosting')) and not UninstallSilent then
    if MsgBox(CustomMessage('Erase'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      DelTree(ExpandConstant('{localappdata}\Ghosting'), True, True, True);
end;
