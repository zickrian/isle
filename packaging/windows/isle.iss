; SPDX-License-Identifier: GPL-3.0-or-later
; Copyright (C) 2026 zickrian
;
; Isle for Windows' setup (Inno Setup 6.6 or newer): for you alone, no administrator, in your own programs
; folder; a Start menu entry, Isle in Settings → Apps → Installed apps, and Isle in your sign-in's Run list if you
; want it. In a signed release, beside isle.exe goes Isle's identity package (Isle-identity.msix, signed with it, and
; the pictures its manifest names), which Isle registers as it starts so Windows lets it read notifications and
; calendars; the uninstaller takes it away (docs/platforms.md).
;
; Over an older Isle it updates in place: your settings stay where they are (%APPDATA%\Isle), a running Isle is
; closed as its own Quit closes it (wherever it runs from) and started again once the new one is in place. Isle's
; own Update runs it quietly (/VERYSILENT); `winget` does too.
;
; Built by the release workflow:
;   iscc /DVersion=<version> /DSource=<folder with isle.exe> isle.iss
; with /DIdentity=<Isle-identity.msix> when the release is signed (Windows registers no unsigned one);
; signed with /DSign and a sign tool named "isle" (/Sisle=<command> $f): the uninstaller and the setup both.

#ifndef Version
  #error Pass the version: iscc /DVersion=1.8.0 ...
#endif
#ifndef Source
  #define Source "..\..\target\x86_64-pc-windows-msvc\release"
#endif
; Windows' version fields take four numbers: a test version's 1.9.0-beta.1 is 1.9.0.0.
#if Pos("-", Version) > 0
  #define Numbers Copy(Version, 1, Pos("-", Version) - 1) + ".0"
#else
  #define Numbers Version + ".0"
#endif
; Isle's id in Windows' list of installed apps: never changes, so each setup finds the one before it.
#define Id "6E7C2A0B-1E5D-4F0C-9B4B-1D8A2F3C7E51"

[Setup]
AppId={{{#Id}}
AppName=Isle
AppVersion={#Version}
AppVerName=Isle {#Version}
AppPublisher=zickrian
AppPublisherURL=https://github.com/zickrian/isle
AppSupportURL=https://github.com/zickrian/isle/issues
AppUpdatesURL=https://github.com/zickrian/isle/releases
AppContact=https://github.com/zickrian/isle/issues
AppComments=The island at the top of the screen
AppCopyright=Copyright (C) 2026 zickrian
DefaultDirName={localappdata}\Programs\Isle
DisableDirPage=yes
DisableProgramGroupPage=yes
; Nothing to choose before installing but whether Isle starts with Windows: that page's Next installs.
DisableReadyPage=yes
PrivilegesRequired=lowest
; x64 only (Isle isn't built for Arm yet; Windows on Arm runs it as x64).
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Windows 10 from version 2004 (build 19041) and Windows 11; on older Windows, Setup says so ([Messages]) and stops.
MinVersion=10.0.19041
; One setup at a time.
SetupMutex=IsleSetup.zickrian
; Isle is closed in PrepareToInstall below, not with AppMutex: its message can't be answered in a quiet update and
; comes before Setup could close Isle itself. What still holds a file then (an AI's hook waiting on Isle)
; is closed by Windows' Restart Manager, ended if it doesn't close. Isle is started again by [Run].
CloseApplications=force
RestartApplications=no
OutputDir=.
OutputBaseFilename=isle-{#Version}-windows-x64-setup
Compression=lzma2/ultra64
LZMAUseSeparateProcess=yes
LZMADictionarySize=65536
SolidCompression=yes
; Windows 11's look, light or dark as Windows is.
WizardStyle=modern dynamic
; Isle's logo at each scale Windows draws the wizard at (icons.py draws them).
WizardSmallImageFile=wizard\small-58.png,wizard\small-77.png,wizard\small-97.png,wizard\small-116.png,wizard\small-124.png,wizard\small-143.png,wizard\small-159.png
WizardImageFile=wizard\large-202.png,wizard\large-269.png,wizard\large-336.png,wizard\large-403.png,wizard\large-430.png,wizard\large-498.png,wizard\large-534.png
SetupIconFile=isle.ico
; Settings → Apps → Installed apps: Isle, its icon, zickrian, the version; its size Setup works out itself.
UninstallDisplayName=Isle
UninstallDisplayIcon={app}\isle.exe
; The GPL asks no one to accept it to use Isle: shown, with no "I accept" to click.
InfoBeforeFile=..\..\LICENSE
; The setup's own Properties → Details.
VersionInfoVersion={#Numbers}
VersionInfoProductVersion={#Numbers}
VersionInfoTextVersion={#Version}
VersionInfoProductTextVersion={#Version}
VersionInfoCompany=zickrian
VersionInfoCopyright=Copyright (C) 2026 zickrian
VersionInfoDescription=Isle Setup
VersionInfoProductName=Isle
#ifdef Sign
; The release's signature (.github/workflows/release.yml): on the uninstaller as on the setup.
SignTool=isle
#endif

[Messages]
WinVersionTooLowError=Isle needs Windows 10 (version 2004 or newer) or Windows 11.
WizardInfoBefore=License
InfoBeforeLabel=Isle is free software: you may use, share and change it under the GNU General Public License, version 3 or later.
InfoBeforeClickLabel=There is nothing to accept. Click Next to go on.

[Tasks]
; On by default: Isle is part of the desktop (GNOME's starts with GNOME), and a Windows tray app is expected to be
; there after a restart. Asked on the first install only: later, Isle's own "Start with Windows" (its icon's menu,
; Settings) is yours, and an update never changes it.
Name: "startup"; Description: "Start Isle when you sign in to Windows"; Check: IsFirstInstall

[Files]
Source: "{#Source}\isle.exe"; DestDir: "{app}"; Flags: ignoreversion
#ifdef Identity
; A signed release's identity package, and its pictures: its files are Isle's folder's (Windows shows them in its
; privacy settings).
Source: "{#Identity}"; DestDir: "{app}"; DestName: "Isle-identity.msix"; Flags: ignoreversion
Source: "identity\Assets\*.png"; DestDir: "{app}\Assets"; Flags: ignoreversion
#endif
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
; The notices of what isle.exe carries of others': the icons (Hairline Icons, the calendar's and the sparkle's
; Lucide shapes) and the assistant's face (bloub's expressions, open-bot-avatar's objects).
Source: "..\..\gnome-extension\NOTICE-hairline-icons.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\gnome-extension\NOTICE-lucide.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\gnome-extension\NOTICE-bloub.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\gnome-extension\NOTICE-open-bot-avatar.txt"; DestDir: "{app}"; Flags: ignoreversion

[InstallDelete]
; From before Isle on Windows was set in Windows' own type: the licence of a font it no longer carries.
Type: files; Name: "{app}\Inter-LICENSE.txt"
; From when the assistant on Windows listened (to Isle 1.8.2): its speech to text and the model it downloaded.
Type: files; Name: "{app}\isle-whisper.exe"
Type: filesandordirs; Name: "{localappdata}\Isle\models"

[Icons]
Name: "{userprograms}\Isle"; Filename: "{app}\isle.exe"; Comment: "The island at the top of the screen"

[Registry]
; As Isle's own "Start with Windows" sets it.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Isle"; ValueData: """{app}\isle.exe"""; Tasks: startup; Flags: uninsdeletevalue
; Turned off in Task Manager's Startup apps by an earlier install: on again, as just asked.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"; ValueType: none; ValueName: "Isle"; Tasks: startup; Flags: deletevalue dontcreatekey

[Run]
; Installed by hand: offered, on. Installed quietly (Isle's own Update, winget): started again only if an Isle was
; running, as it was closed for the install.
Filename: "{app}\isle.exe"; Description: "Start Isle"; Flags: nowait postinstall skipifsilent runasoriginaluser
Filename: "{app}\isle.exe"; Flags: nowait runasoriginaluser; Check: StartsQuietly

[UninstallRun]
; Isle closed first (CurUninstallStepChanged). Its identity package taken away while its folder is still there.
Filename: "{app}\isle.exe"; Parameters: "--forget-identity"; Flags: runhidden waituntilterminated; RunOnceId: "ForgetIdentity"
; Its hooks taken out of Claude Code's and Codex's settings, so they never call an Isle that is gone.
Filename: "{app}\isle.exe"; Parameters: "--unhook-all"; Flags: runhidden waituntilterminated; RunOnceId: "Unhook"

[UninstallDelete]
; Setups Isle downloaded to update itself: nothing of yours.
Type: filesandordirs; Name: "{localappdata}\Isle\updates"
Type: dirifempty; Name: "{localappdata}\Isle"
Type: dirifempty; Name: "{app}"

[Code]
const
  { The running Isle holds this from its start to its end (win/mod.rs), and its island is a window of this class. }
  IsleMutex = 'Local\Isle.zickrian';
  IsleWindow = 'IsleIsland';
  WM_CLOSE = $0010;
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  ApprovedKey = 'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run';
  UninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{{#Id}}_is1';

var
  { Whether an Isle was running when Setup closed it, and whether the install went through. }
  IsleWasRunning: Boolean;
  Installed: Boolean;

function GetWindowThreadProcessId(Wnd: HWND; var ProcessId: DWORD): DWORD;
  external 'GetWindowThreadProcessId@user32.dll stdcall';

{ Whether Isle isn't installed yet (not an update, nor a reinstall). }
function IsFirstInstall(): Boolean;
begin
  Result := not RegKeyExists(HKEY_CURRENT_USER, UninstallKey);
end;

{ Whether to start Isle after a quiet install: only if one was running. }
function StartsQuietly(): Boolean;
begin
  Result := WizardSilent and IsleWasRunning;
end;

{ The next number of a version ("1.10.0"), taken off its front; 0 when there is none. }
function NextNumber(var Rest: String): Integer;
var
  Dot: Integer;
begin
  Dot := Pos('.', Rest);
  if Dot = 0 then
  begin
    Result := StrToIntDef(Rest, 0);
    Rest := '';
  end
  else
  begin
    Result := StrToIntDef(Copy(Rest, 1, Dot - 1), 0);
    Rest := Copy(Rest, Dot + 1, Length(Rest));
  end;
end;

{ 1 when version A is newer than B, -1 when older, 0 when the same, number by number (a test version's
  "-beta.1" left out). }
function CompareVersions(A, B: String): Integer;
var
  I, X, Y: Integer;
begin
  if Pos('-', A) > 0 then
    A := Copy(A, 1, Pos('-', A) - 1);
  if Pos('-', B) > 0 then
    B := Copy(B, 1, Pos('-', B) - 1);
  Result := 0;
  for I := 1 to 4 do
  begin
    X := NextNumber(A);
    Y := NextNumber(B);
    if X <> Y then
    begin
      if X > Y then
        Result := 1
      else
        Result := -1;
      Exit;
    end;
  end;
end;

{ An older setup run by hand over a newer Isle asks first. Run quietly (winget asked for that version), it goes on. }
function InitializeSetup(): Boolean;
var
  Current: String;
begin
  Result := True;
  if not WizardSilent and RegQueryStringValue(HKEY_CURRENT_USER, UninstallKey, 'DisplayVersion', Current) and
    (CompareVersions(Current, '{#Version}') > 0) then
    Result := SuppressibleMsgBox('Isle ' + Current + ' is installed, which is newer than this setup''s ' +
      '{#Version}. Put Isle {#Version} in its place?', mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES;
end;

{ Whether an Isle runs in this session: it holds its mutex from its start to its end. }
function IsleRuns(): Boolean;
begin
  Result := CheckForMutexes(IsleMutex);
end;

{ Waits up to Millis for Isle to be gone; whether it is. }
function IsleGone(Millis: Integer): Boolean;
var
  Waited: Integer;
begin
  Waited := 0;
  while IsleRuns() and (Waited < Millis) do
  begin
    Sleep(100);
    Waited := Waited + 100;
  end;
  Result := not IsleRuns();
end;

{ Closes a running Isle, from wherever it runs: as its own Quit does (its window closed, so it puts everything away
  and takes its icon out of the notification area), and ended as Task Manager ends it only if it doesn't answer in
  ten seconds. Whether it is gone. }
function CloseIsle(): Boolean;
var
  Wnd: HWND;
  Pid: DWORD;
  Code: Integer;
begin
  Result := True;
  if not IsleRuns() then
    Exit;
  Wnd := FindWindowByClassName(IsleWindow);
  if Wnd <> 0 then
  begin
    Log('Closing the running Isle.');
    PostMessage(Wnd, WM_CLOSE, 0, 0);
    if IsleGone(10000) then
      Exit;
    Wnd := FindWindowByClassName(IsleWindow);
    Pid := 0;
    if (Wnd <> 0) and (GetWindowThreadProcessId(Wnd, Pid) <> 0) and (Pid <> 0) then
    begin
      Log('Isle did not close: ending it.');
      Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /PID ' + IntToStr(Pid), '', SW_HIDE, ewWaitUntilTerminated, Code);
    end;
    { Its window gone, it is ending, and an ending process can't be ended sooner: Isle 1.8.2, once its assistant
      had been opened, took 7 to 28 s to end on a busy PC. Waited for, rather than the update given up. }
    Result := IsleGone(60000);
    Exit;
  end;
  { Starting (its window not made yet): a moment more. }
  Result := IsleGone(5000);
end;

{ Called once you click Install, before Windows is asked which programs hold Isle's files. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  IsleWasRunning := IsleRuns();
  if not CloseIsle() then
    Result := 'Isle is still running. Quit it from its icon in the notification area (Quit Isle), then run ' +
      'Setup again.';
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    Installed := True;
end;

{ An install that didn't go through after Isle was closed for it: the Isle in place started again, as it was. }
procedure DeinitializeSetup();
var
  Code: Integer;
begin
  // Nested: the app's folder is known only once Setup got as far as closing Isle.
  if IsleWasRunning and not Installed then
    if FileExists(ExpandConstant('{app}\isle.exe')) then
      ExecAsOriginalUser(ExpandConstant('{app}\isle.exe'), '', '', SW_SHOWNORMAL, ewNoWait, Code);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Code: Integer;
  Command: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    { Isle closed before its files go; one that can't be closed is ended, as the uninstall can't wait for it. }
    if not CloseIsle() then
      Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM isle.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  end
  else if CurUninstallStep = usPostUninstall then
  begin
    { Isle's own Run entry (its "Start with Windows"), when it starts this Isle, and Task Manager's record of it. }
    if RegQueryStringValue(HKEY_CURRENT_USER, RunKey, 'Isle', Command) and
      (Pos(Lowercase(ExpandConstant('{app}\isle.exe')), Lowercase(Command)) > 0) then
      RegDeleteValue(HKEY_CURRENT_USER, RunKey, 'Isle');
    if not RegValueExists(HKEY_CURRENT_USER, RunKey, 'Isle') then
      RegDeleteValue(HKEY_CURRENT_USER, ApprovedKey, 'Isle');
    { Kept unless you say otherwise (and always when uninstalled quietly): installed again, Isle is as it was. }
    if SuppressibleMsgBox('Remove your Isle settings, reminders and events, and what Isle keeps on this computer ' +
      '(clipboard history, lyrics) too?' + #13#10#13#10 + 'Choose No to find them as they were ' +
      'if you install Isle again.', mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
    begin
      DelTree(ExpandConstant('{userappdata}\Isle'), True, True, True);
      DelTree(ExpandConstant('{localappdata}\Isle'), True, True, True);
    end;
  end;
end;
