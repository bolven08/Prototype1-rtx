; Prototype RTX Compatibility Mod (v60.7) - Inno Setup 6 Installer Script
; Clean compatibility core build: bundles ONLY prototype_rtx.asi, prototype_sky_reader.exe,
; base RTX Remix / bridge / Numos weather configs, and optional pre-configured saves
; directly from this repository. Contains NO PBR material packs, NO upscaled game textures,
; NO third-party game archives, and NO RTX Remix runtime binaries.
;
; Default clean public release build (requires PrototypeFix + RTX Remix Plus 2.0+):
;   ISCC.exe E:\prototype-rtx\installer\prototype_rtx_installer.iss
; Fast UI preview build:
;   ISCC.exe /DUI_PREVIEW E:\prototype-rtx\installer\prototype_rtx_installer.iss

#define MyAppName "Prototype RTX Compatibility Mod"
#define MyAppVersion "60.7"
#define MyAppPublisher "bolven08"
#define RepoRoot "E:\prototype-rtx"

[Setup]
AppId={{B7D5A8E2-6F1C-4C3B-9E8A-4D2F0A7C6010}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
#ifdef UI_PREVIEW
AppVerName={#MyAppName} (v{#MyAppVersion} - UI Preview)
#else
AppVerName={#MyAppName} (v{#MyAppVersion})
#endif
AppPublisher={#MyAppPublisher}
DefaultDirName={code:GetDefaultGameDir}
AppendDefaultDirName=no
DirExistsWarning=no
DisableWelcomePage=no
DisableDirPage=no
DisableProgramGroupPage=yes
PrivilegesRequired=admin
PrivilegesRequiredOverridesAllowed=commandline
UsedUserAreasWarning=no
ShowLanguageDialog=yes

WizardStyle=modern
WizardImageFile=assets\wizard_large.bmp
WizardImageStretch=yes
WizardSmallImageFile=assets\wizard_small.bmp
SetupIconFile=assets\setup.ico

OutputDir={#RepoRoot}\out\installer
#ifdef UI_PREVIEW
OutputBaseFilename=UI_Preview_Setup
Uninstallable=no
CreateUninstallRegKey=no
#else
OutputBaseFilename=Prototype_RTX_v{#MyAppVersion}_Setup
UninstallDisplayIcon={app}\prototypef.exe
UninstallDisplayName={#MyAppName} (v{#MyAppVersion})
UninstallFilesDir={app}\_rtx_mod_uninstall
#endif
Compression=lzma2/max
SolidCompression=yes
DiskSpanning=no

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Messages]
russian.WelcomeLabel1=Добро пожаловать в мастер установки [name]
russian.WelcomeLabel2=Перед запуском установщика сначала установите PrototypeFix (с Nexus Mods) и распакуйте RTX Remix Plus 2.0+ в папку с игрой Prototype (2009).%n%nЭто чистая сборка слоя совместимости v{#MyAppVersion} без PBR-паков. Установщик автоматически заменит стандартный .trex\bridge.conf (с резервной копией), установит prototype_rtx.asi, prototype_sky_reader.exe, настроенные rtx.conf / user.conf / prototype_rtx.ini, конфиги погоды rtx-remix\weather\ и сохранения (опционально).%n%nНажмите «Далее», чтобы продолжить.
russian.FinishedHeadingLabel=Установка [name] завершена
russian.FinishedLabelNoIcons=Мод совместимости v{#MyAppVersion} успешно установлен и готов к запуску через prototypef.exe.%n%nПримечание: если RTX Remix Plus 2.0+ ещё не установлен, распакуйте его в папку с игрой БЕЗ перезаписи .trex\bridge.conf, rtx.conf и user.conf.%n%nНажмите «Завершить», чтобы выйти из мастера установки.

english.WelcomeLabel1=Welcome to the [name] Setup Wizard
english.WelcomeLabel2=Before running Setup, please install PrototypeFix (from Nexus Mods) and extract RTX Remix Plus 2.0+ into your Prototype (2009) game folder first.%n%nThis is a clean v{#MyAppVersion} compatibility layer build with no bundled PBR material packs. Setup will automatically back up and replace .trex\bridge.conf, and install prototype_rtx.asi, prototype_sky_reader.exe, tuned rtx.conf / user.conf / prototype_rtx.ini, rtx-remix\weather\ presets, and optional saves.%n%nClick Next to continue.
english.FinishedHeadingLabel=Completing the [name] Setup Wizard
english.FinishedLabelNoIcons=Compatibility mod v{#MyAppVersion} is installed and ready to launch via prototypef.exe.%n%nNote: If RTX Remix Plus 2.0+ is not installed yet, extract it into your game folder WITHOUT overwriting .trex\bridge.conf, rtx.conf, and user.conf.%n%nClick Finish to exit Setup.

[CustomMessages]
; --- Russian ---
russian.TaskInstallSaves=Установить сохранения и настроенный профиль игры (в «Документы\Prototype»)
russian.ErrNoExe=Файл prototypef.exe не найден в выбранной папке:%n%1%n%nПожалуйста, укажите корневую папку установленной игры Prototype (2009).
russian.WarnNoPrototypeFix=В выбранной папке не найден PrototypeFix (prototype_fix.asi / binkw32Hooked.dll).%nОн необходим для загрузки prototype_rtx.asi и исправления вылетов игры. Скачайте PrototypeFix с Nexus Mods и установите его до или после этого установщика.%n%nВсё равно продолжить?
russian.WarnNoRemix=В выбранной папке не найден RTX Remix Plus 2.0+ (d3d9.dll / .trex).%nРекомендуется сначала установить его, чтобы установщик корректно заменил .trex\bridge.conf.%n%nВсё равно продолжить?
russian.ErrBackupFailed=Не удалось создать резервную копию файла «%1» в «%2».%nУстановка прервана, чтобы не повредить оригинальные файлы игры.
russian.ErrSavesBackupFailed=Не удалось создать резервную копию ваших сохранений из «%1» в «%2».%nУстановка прервана, чтобы не потерять существующие сохранения.

; --- English ---
english.TaskInstallSaves=Install game saves and pre-configured profile (to Documents\Prototype)
english.ErrNoExe=prototypef.exe was not found in the selected folder:%n%1%n%nPlease select the root installation directory of Prototype (2009).
english.WarnNoPrototypeFix=PrototypeFix (prototype_fix.asi / binkw32Hooked.dll) was not found in the selected folder.%nPrototypeFix is required for the ASI loader (which loads prototype_rtx.asi) and CPU crash fixes. Please install PrototypeFix from Nexus Mods first.%n%nContinue anyway?
english.WarnNoRemix=RTX Remix Plus 2.0+ (d3d9.dll / .trex) was not found in the selected folder.%nIt is recommended to install it first so Setup can properly replace .trex\bridge.conf.%n%nContinue anyway?
english.ErrBackupFailed=Failed to back up "%1" to "%2".%nInstallation aborted to protect your original game files.
english.ErrSavesBackupFailed=Failed to back up your existing saves from "%1" to "%2".%nInstallation aborted to prevent save data loss.

[Tasks]
Name: "installsaves"; Description: "{cm:TaskInstallSaves}"

[Files]
#ifndef UI_PREVIEW
; --- 1. Prototype RTX Compatibility Plugin v60.7 & helper ---
Source: "{#RepoRoot}\build-x86\prototype_rtx.asi"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\build-x64\prototype_sky_reader.exe"; DestDir: "{app}"; Flags: ignoreversion

; --- 2. Base plugin, Remix, bridge, and Numos weather configurations (NO PBR packs / NO rtx-remix\mods) ---
Source: "{#RepoRoot}\configs\prototype_rtx.ini"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\configs\rtx.conf"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\configs\user.conf"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\configs\bridge.conf"; DestDir: "{app}\.trex"; Flags: ignoreversion
Source: "{#RepoRoot}\configs\weather\Cloudy.conf"; DestDir: "{app}\rtx-remix\weather"; Flags: ignoreversion
Source: "{#RepoRoot}\configs\weather\Haze.conf"; DestDir: "{app}\rtx-remix\weather"; Flags: ignoreversion
Source: "{#RepoRoot}\configs\weather\Infected.conf"; DestDir: "{app}\rtx-remix\weather"; Flags: ignoreversion
Source: "{#RepoRoot}\configs\weather\Night.conf"; DestDir: "{app}\rtx-remix\weather"; Flags: ignoreversion

; --- 3. Optional pre-configured game profile & saves -> {userdocs}\Prototype (kept on uninstall) ---
Source: "{#RepoRoot}\installer\Prototype\*"; DestDir: "{userdocs}\Prototype"; Tasks: installsaves; Flags: ignoreversion recursesubdirs createallsubdirs uninsneveruninstall
#endif

[Code]
function TryFindPrototypeInSteamRoot(const SteamRoot: String; var FoundDir: String): Boolean;
var
  CleanRoot, Candidate, VdfPath, Line, LibPath: String;
  Lines: TArrayOfString;
  I, P1, P2, P3: Integer;
begin
  Result := False;
  CleanRoot := SteamRoot;
  StringChangeEx(CleanRoot, '/', '\', True);
  CleanRoot := RemoveBackslashUnlessRoot(CleanRoot);
  if CleanRoot = '' then Exit;

  Candidate := CleanRoot + '\steamapps\common\Prototype';
  if FileExists(Candidate + '\prototypef.exe') then
  begin
    FoundDir := Candidate;
    Result := True;
    Exit;
  end;

  VdfPath := CleanRoot + '\steamapps\libraryfolders.vdf';
  if FileExists(VdfPath) and LoadStringsFromFile(VdfPath, Lines) then
  begin
    for I := 0 to GetArrayLength(Lines) - 1 do
    begin
      Line := Trim(Lines[I]);
      P1 := Pos('"path"', LowerCase(Line));
      if P1 > 0 then
      begin
        Delete(Line, 1, P1 + 5);
        P2 := Pos('"', Line);
        if P2 > 0 then
        begin
          Delete(Line, 1, P2);
          P3 := Pos('"', Line);
          if P3 > 1 then
          begin
            LibPath := Copy(Line, 1, P3 - 1);
            StringChangeEx(LibPath, '\\', '\', True);
            StringChangeEx(LibPath, '/', '\', True);
            LibPath := RemoveBackslashUnlessRoot(LibPath);
            Candidate := LibPath + '\steamapps\common\Prototype';
            if FileExists(Candidate + '\prototypef.exe') then
            begin
              FoundDir := Candidate;
              Result := True;
              Exit;
            end;
          end;
        end;
      end;
    end;
  end;

  if DirExists(CleanRoot + '\steamapps\common') then
    FoundDir := CleanRoot + '\steamapps\common\Prototype';
end;

function GetDefaultGameDir(Param: String): String;
var
  SteamPath, Candidate: String;
begin
  Result := ExpandConstant('{autopf}\Steam\steamapps\common\Prototype');
  Candidate := '';

  if RegQueryStringValue(HKCU, 'Software\Valve\Steam', 'SteamPath', SteamPath) then
  begin
    if TryFindPrototypeInSteamRoot(SteamPath, Candidate) then
    begin
      Result := Candidate;
      Exit;
    end;
  end;

  if RegQueryStringValue(HKLM, 'SOFTWARE\WOW6432Node\Valve\Steam', 'InstallPath', SteamPath) or
     RegQueryStringValue(HKLM, 'SOFTWARE\Valve\Steam', 'InstallPath', SteamPath) then
  begin
    if TryFindPrototypeInSteamRoot(SteamPath, Candidate) then
    begin
      Result := Candidate;
      Exit;
    end;
  end;

  if Candidate <> '' then
    Result := Candidate;
end;

function NextButtonClick(CurPageID: Integer): Boolean;
var
  SelectedDir: String;
begin
  Result := True;
  if CurPageID = wpSelectDir then
  begin
    SelectedDir := RemoveBackslashUnlessRoot(WizardDirValue);

    if not FileExists(SelectedDir + '\prototypef.exe') then
    begin
      MsgBox(FmtMessage(CustomMessage('ErrNoExe'), [SelectedDir]), mbError, MB_OK);
      Result := False;
      Exit;
    end;

    if (not FileExists(SelectedDir + '\prototype_fix.asi')) or (not FileExists(SelectedDir + '\binkw32Hooked.dll')) then
    begin
      if MsgBox(CustomMessage('WarnNoPrototypeFix'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDNO then
      begin
        Result := False;
        Exit;
      end;
    end;

    if (not FileExists(SelectedDir + '\d3d9.dll')) or (not DirExists(SelectedDir + '\.trex')) then
    begin
      if MsgBox(CustomMessage('WarnNoRemix'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDNO then
      begin
        Result := False;
        Exit;
      end;
    end;
  end;
end;

function CopyDirRecursive(const SrcDir, DstDir: String): Boolean;
var
  FindRec: TFindRec;
  SrcPath, DstPath: String;
begin
  Result := True;
  if not ForceDirectories(DstDir) then
  begin
    Result := False;
    Exit;
  end;

  if FindFirst(AddBackslash(SrcDir) + '*', FindRec) then
  begin
    try
      repeat
        if (FindRec.Name <> '.') and (FindRec.Name <> '..') then
        begin
          SrcPath := AddBackslash(SrcDir) + FindRec.Name;
          DstPath := AddBackslash(DstDir) + FindRec.Name;
          if (FindRec.Attributes and FILE_ATTRIBUTE_DIRECTORY) <> 0 then
          begin
            if not CopyDirRecursive(SrcPath, DstPath) then
            begin
              Result := False;
              Exit;
            end;
          end
          else
          begin
            if not CopyFile(SrcPath, DstPath, False) then
            begin
              Result := False;
              Exit;
            end;
          end;
        end;
      until not FindNext(FindRec);
    finally
      FindClose(FindRec);
    end;
  end;
end;

procedure BackupOneOriginalFile(const SrcFile, DstFile: String);
var
  ErrMsg: String;
begin
  if FileExists(SrcFile) and (not FileExists(DstFile)) then
  begin
    if not CopyFile(SrcFile, DstFile, False) then
    begin
      ErrMsg := FmtMessage(CustomMessage('ErrBackupFailed'), [SrcFile, DstFile]);
      MsgBox(ErrMsg, mbCriticalError, MB_OK);
      RaiseException(ErrMsg);
    end;
    Log('Backed up original file: ' + SrcFile + ' -> ' + DstFile);
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  AppDir, BackupDir, DocsSaveDir, DocsBackupDir, ErrMsg: String;
begin
#ifdef UI_PREVIEW
  Exit;
#endif
  if CurStep = ssInstall then
  begin
    AppDir := AddBackslash(ExpandConstant('{app}'));
    BackupDir := AppDir + '_rtx_mod_backup\';

    if not ForceDirectories(BackupDir) then
    begin
      ErrMsg := FmtMessage(CustomMessage('ErrBackupFailed'), [AppDir, BackupDir]);
      MsgBox(ErrMsg, mbCriticalError, MB_OK);
      RaiseException(ErrMsg);
    end;
    BackupOneOriginalFile(AppDir + '.trex\bridge.conf', BackupDir + 'bridge.conf');

    if WizardIsTaskSelected('installsaves') then
    begin
      DocsSaveDir := ExpandConstant('{userdocs}\Prototype');
      DocsBackupDir := ExpandConstant('{userdocs}\Prototype_backup');
      if DirExists(DocsSaveDir) and (not DirExists(DocsBackupDir)) then
      begin
        if not CopyDirRecursive(DocsSaveDir, DocsBackupDir) then
        begin
          ErrMsg := FmtMessage(CustomMessage('ErrSavesBackupFailed'), [DocsSaveDir, DocsBackupDir]);
          MsgBox(ErrMsg, mbCriticalError, MB_OK);
          RaiseException(ErrMsg);
        end;
        Log('Backed up user saves: ' + DocsSaveDir + ' -> ' + DocsBackupDir);
      end;
    end;
  end;
end;

procedure RestoreOneOriginalFile(const BakFile, DstFile: String);
begin
  if FileExists(BakFile) then
  begin
    if CopyFile(BakFile, DstFile, False) then
    begin
      DeleteFile(BakFile);
      Log('Restored original file: ' + DstFile);
    end;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  AppDir, BackupDir: String;
begin
#ifdef UI_PREVIEW
  Exit;
#endif
  if CurUninstallStep = usPostUninstall then
  begin
    AppDir := AddBackslash(ExpandConstant('{app}'));
    BackupDir := AppDir + '_rtx_mod_backup\';

    if DirExists(BackupDir) then
    begin
      if FileExists(BackupDir + 'bridge.conf') and DirExists(AppDir + '.trex') then
        RestoreOneOriginalFile(BackupDir + 'bridge.conf', AppDir + '.trex\bridge.conf');
      RemoveDir(RemoveBackslashUnlessRoot(BackupDir));
    end;

    RemoveDir(AppDir + 'rtx-remix\weather');
    RemoveDir(AppDir + 'rtx-remix');
  end;
end;
