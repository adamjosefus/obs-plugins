; The Windows setup wizard. Built by scripts/installer.ts, which passes Version, Files, Notes and Out.
#define Name "OBS Plugins by Adam Josefus"
#define Target "{commonappdata}\obs-studio\plugins"

[Setup]
; Never change the id: Windows uses it to recognize an older version.
AppId={{6B0E6E0C-52C3-4B7C-9C0E-3D1B7A0F5E21}
AppName={#Name}
AppVersion={#Version}
AppPublisher=Adam Josefus
AppPublisherURL=https://github.com/adamjosefus/obs-plugins
VersionInfoVersion={#Version}
; Holds only the uninstaller. The plugins must go where OBS looks for them.
DefaultDirName={autopf}\{#Name}
DisableDirPage=yes
; Follow Windows, and ask only when it speaks neither language.
ShowLanguageDialog=auto
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
OutputDir={#Out}
OutputBaseFilename=obs-plugins-windows-setup

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"; InfoAfterFile: "{#Notes}\en.txt"
Name: "cs"; MessagesFile: "compiler:Languages\Czech.isl"; InfoAfterFile: "{#Notes}\cs.txt"

[CustomMessages]
en.FastBlur=Fast Blur: blur for any source or scene
cs.FastBlur=Fast Blur: rozostření zdroje nebo scény
en.SoundDesk=Sound Desk: equalizer and compressor with a panel
cs.SoundDesk=Sound Desk: ekvalizér a kompresor s panelem
en.CloseObs=OBS is running. Close it and click Retry.
cs.CloseObs=OBS je spuštěné. Zavřete ho a klikněte na Opakovat.
en.PickOne=Select at least one plugin.
cs.PickOne=Vyberte alespoň jeden plugin.

[Types]
Name: "custom"; Description: "Custom"; Flags: iscustom

[Components]
Name: "fastblur"; Description: "{cm:FastBlur}"; Types: custom
Name: "sounddesk"; Description: "{cm:SoundDesk}"; Types: custom

[Files]
Source: "{#Files}\fast-blur\*"; DestDir: "{#Target}\fast-blur"; Components: fastblur; Flags: recursesubdirs ignoreversion
Source: "{#Files}\sound-desk\*"; DestDir: "{#Target}\sound-desk"; Components: sounddesk; Flags: recursesubdirs ignoreversion

[Code]
function ObsIsRunning: Boolean;
var
  Locator, Service, Processes: Variant;
begin
  try
    Locator := CreateOleObject('WbemScripting.SWbemLocator');
    Service := Locator.ConnectServer('.', 'root\cimv2');
    Processes := Service.ExecQuery('SELECT Name FROM Win32_Process WHERE Name = "obs64.exe"');
    Result := Processes.Count > 0;
  except
    // Not knowing must not block the setup.
    Log('Cannot tell whether OBS is running: ' + GetExceptionMessage);
    Result := False;
  end;
end;

{ Asks until OBS is closed. False when the user gives up. }
function ObsIsClosed: Boolean;
begin
  Result := True;
  while Result and ObsIsRunning do
    Result := MsgBox(CustomMessage('CloseObs'), mbError, MB_RETRYCANCEL) = IDRETRY;
end;

function NextButtonClick(Page: Integer): Boolean;
begin
  Result := True;
  if WizardSilent then
  begin
    // Nobody is there to answer. CI looks for this line.
    if (Page = wpReady) and ObsIsRunning then
      Log('OBS is running');
    Exit;
  end;
  if (Page = wpSelectComponents) and (WizardSelectedComponents(False) = '') then
  begin
    MsgBox(CustomMessage('PickOne'), mbError, MB_OK);
    Result := False;
  end
  else if Page = wpReady then
    Result := ObsIsClosed;
end;

function InitializeUninstall: Boolean;
begin
  Result := UninstallSilent or ObsIsClosed;
end;
