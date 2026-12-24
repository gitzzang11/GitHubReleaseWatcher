; Keeps the AppId, file name and folder of versions 1.x, so it upgrades them in place and their
; automatic update accepts it.

#define AppExeName "GitHubReleaseWatcher.exe"
#ifndef AppExeSource
  #define AppExeSource "..\target\release\GitHubReleaseWatcher.exe"
#endif
#define AppVersion GetVersionNumbersString(AppExeSource)
#define AppPublisher "GitHub Release Watcher"

; /DTestName=... builds an installer that can run next to the installed program.
#ifdef TestName
  #define AppName TestName
  #define AppId TestName
#else
  #define AppName "GitHub Release Watcher"
  #define AppId "GitHubReleaseWatcher.A0D24D99-36D5-4D1A-82BE-018F67B92C3D"
#endif

[Setup]
AppId={#AppId}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL=https://github.com/gitzzang11/GitHubReleaseWatcher
AppSupportURL=https://github.com/gitzzang11/GitHubReleaseWatcher/issues
DefaultDirName={localappdata}\Programs\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
DisableWelcomePage=no
AllowNoIcons=yes
OutputDir=..\artifacts\installer
OutputBaseFilename=GitHubReleaseWatcher-Setup-{#AppVersion}
SetupIconFile=..\crates\app\assets\AppIcon.ico
UninstallDisplayIcon={app}\{#AppExeName}
UninstallDisplayName={#AppName}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19041
UsePreviousAppDir=yes
UsePreviousGroup=yes
UsePreviousTasks=yes
CloseApplications=yes
CloseApplicationsFilter={#AppExeName}
RestartApplications=no
SetupLogging=yes
VersionInfoVersion={#AppVersion}
VersionInfoCompany={#AppPublisher}
VersionInfoDescription={#AppName} 설치 프로그램
VersionInfoProductName={#AppName}
VersionInfoProductVersion={#AppVersion}
VersionInfoCopyright=Copyright (c) 2026 {#AppPublisher}

[Languages]
Name: "korean"; MessagesFile: "compiler:Languages\Korean.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "바탕 화면에 바로가기 만들기"; GroupDescription: "추가 바로가기:"; Flags: unchecked

[InstallDelete]
#include "legacy-files.iss"

[Files]
Source: "{#AppExeSource}"; DestDir: "{app}"; DestName: "{#AppExeName}"; Flags: ignoreversion

#ifndef TestName
[Registry]
; The program writes these itself; uninstalling removes them.
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\GitHubReleaseWatcher"; ValueType: none; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Classes\CLSID\{{6F1C2A7E-53D4-4B0E-9C86-2F7BE1A4D590}"; ValueType: none; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "GitHubReleaseWatcher"; Flags: uninsdeletevalue dontcreatekey
#endif

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExeName}"; WorkingDir: "{app}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExeName}"; Description: "{#AppName} 실행"; WorkingDir: "{app}"; Flags: nowait postinstall skipifsilent

[Code]
const
  UninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{#AppId}_is1';

var
  InstalledVersion: String;
  InstalledPacked: Int64;

function InitializeSetup: Boolean;
var
  NewPacked: Int64;
begin
  Result := True;
  if not RegQueryStringValue(HKCU, UninstallKey, 'DisplayVersion', InstalledVersion) or
     not StrToVersion(InstalledVersion, InstalledPacked) then
  begin
    InstalledVersion := '';
    Exit;
  end;
  if StrToVersion('{#AppVersion}', NewPacked) and
     (ComparePackedVersion(InstalledPacked, NewPacked) > 0) then
  begin
    SuppressibleMsgBox(
      '더 최신 버전(' + InstalledVersion + ')이 이미 설치되어 있습니다.' + #13#10 +
      '다운그레이드를 방지하기 위해 설치를 중단합니다.',
      mbError, MB_OK, IDOK);
    Result := False;
  end;
end;

function ReplacesVersion1: Boolean;
begin
  Result := (InstalledVersion <> '') and
    (ComparePackedVersion(InstalledPacked, PackVersionComponents(2, 0, 0, 0)) < 0);
end;

procedure InitializeWizard;
begin
  if InstalledVersion = '{#AppVersion}' then
  begin
    WizardForm.WelcomeLabel1.Caption := '{#AppName} 복구 설치';
    WizardForm.WelcomeLabel2.Caption :=
      '같은 버전(' + InstalledVersion + ')이 이미 설치되어 있습니다.' + #13#10 +
      '다음을 눌러 앱 파일을 복구하거나 다시 설치할 수 있습니다.';
  end
  else if InstalledVersion <> '' then
  begin
    WizardForm.WelcomeLabel1.Caption := '{#AppName} 업데이트';
    WizardForm.WelcomeLabel2.Caption :=
      '설치된 ' + InstalledVersion + ' 버전을 {#AppVersion} 버전으로 업데이트합니다.' + #13#10 +
      '설정과 등록한 저장소 목록은 그대로 유지됩니다.';
  end;
end;
