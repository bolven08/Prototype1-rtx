; Prototype RTX Compatibility Mod (v60.1) - Inno Setup 6 Installer Script
; Install order: User extracts RTX Remix Plus 2.0+ first, then runs this installer
; to install the mod and replace .trex\bridge.conf, rtx.conf, and user.conf.
;
; Fast UI preview build:
;   ISCC.exe /DUI_PREVIEW E:\prototype-rtx\installer\prototype_rtx_installer.iss
; Full PlayGround / GitHub release build (includes PrototypeFix):
;   ISCC.exe E:\prototype-rtx\installer\prototype_rtx_installer.iss
; Nexus Mods edition build (excludes PrototypeFix, art\, and cells.rcf; listed as Nexus requirements):
;   ISCC.exe /DNEXUS_EDITION E:\prototype-rtx\installer\prototype_rtx_installer.iss

#define MyAppName "Prototype RTX Compatibility Mod"
#define MyAppVersion "60.1"
#define MyAppPublisher "bolven08"
#define RepoRoot "E:\prototype-rtx"
#define GameRoot "E:\Prototype (2009)\Prototype"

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

; Standard native Inno Setup modern UI with vertical cover & Alex icon
WizardStyle=modern
WizardImageFile=assets\wizard_large.bmp
WizardImageStretch=yes
WizardSmallImageFile=assets\wizard_small.bmp
SetupIconFile=assets\setup.ico

#ifdef UI_PREVIEW
OutputDir={#RepoRoot}\out\installer
OutputBaseFilename=UI_Preview_Setup
Compression=lzma2/fast
SolidCompression=no
DiskSpanning=no
Uninstallable=no
CreateUninstallRegKey=no
#else
UninstallDisplayIcon={app}\prototypef.exe
UninstallDisplayName={#MyAppName} (v{#MyAppVersion})
UninstallFilesDir={app}\_rtx_mod_uninstall
#ifdef NEXUS_EDITION
OutputDir={#RepoRoot}\out\installer_nexus
OutputBaseFilename=Prototype_RTX_v60.1_Nexus_Setup
#else
OutputDir={#RepoRoot}\out\installer
OutputBaseFilename=Prototype_RTX_v60.1_Setup
#endif
Compression=lzma2/fast
SolidCompression=no
DiskSpanning=yes
DiskSliceSize=1800000000
SlicesPerDisk=1
#endif

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Messages]
; Native Welcome & Finished page texts (auto-measured by Inno Setup, zero clipping)
russian.WelcomeLabel1=Добро пожаловать в мастер установки [name]
#ifdef NEXUS_EDITION
russian.WelcomeLabel2=Перед запуском установщика сначала установите PrototypeFix (с Nexus Mods) и распакуйте RTX Remix Plus 2.0+ в папку с игрой Prototype (2009).%n%nУстановщик автоматически заменит стандартный .trex\bridge.conf (с резервной копией), установит плагин v60.1, настроенные rtx.conf / user.conf, пакеты модов RTX Remix и сохранения (опционально).%n%nНажмите «Далее», чтобы продолжить.
#else
russian.WelcomeLabel2=Перед запуском установщика сначала распакуйте RTX Remix Plus 2.0+ в папку с игрой Prototype (2009).%n%nУстановщик автоматически заменит стандартный .trex\bridge.conf, установит настроенные rtx.conf / user.conf, ассеты, моды Remix, сохранения (опционально) и PrototypeFix.%n%nНажмите «Далее», чтобы продолжить.
#endif
russian.FinishedHeadingLabel=Установка [name] завершена
russian.FinishedLabelNoIcons=Мод успешно установлен и готов к запуску через prototypef.exe.%n%nПримечание: если RTX Remix Plus 2.0+ ещё не установлен, распакуйте его в папку с игрой БЕЗ перезаписи .trex\bridge.conf, rtx.conf и user.conf.%n%nНажмите «Завершить», чтобы выйти из мастера установки.

english.WelcomeLabel1=Welcome to the [name] Setup Wizard
#ifdef NEXUS_EDITION
english.WelcomeLabel2=Before running Setup, please install PrototypeFix (from Nexus Mods) and extract RTX Remix Plus 2.0+ into your Prototype (2009) game folder first.%n%nSetup will automatically replace the default .trex\bridge.conf (with a backup) and install the v60.1 plugin, tuned rtx.conf / user.conf, RTX Remix mod packages, and optional saves.%n%nClick Next to continue.
#else
english.WelcomeLabel2=Before running Setup, please extract RTX Remix Plus 2.0+ into your Prototype (2009) game folder first.%n%nSetup will automatically replace the default .trex\bridge.conf and install tuned rtx.conf / user.conf, assets, Remix mods, optional saves, and PrototypeFix.%n%nClick Next to continue.
#endif
english.FinishedHeadingLabel=Completing the [name] Setup Wizard
english.FinishedLabelNoIcons=The mod is installed and ready to launch via prototypef.exe.%n%nNote: If RTX Remix Plus 2.0+ is not installed yet, extract it into your game folder WITHOUT overwriting .trex\bridge.conf, rtx.conf, and user.conf.%n%nClick Finish to exit Setup.

[CustomMessages]
; --- Russian ---
russian.TaskInstallSaves=Установить сохранения и настроенный профиль игры (в «Документы\Prototype»)
russian.ErrNoExe=Файл prototypef.exe не найден в выбранной папке:%n%1%n%nПожалуйста, укажите корневую папку установленной игры Prototype (2009).
russian.WarnNoPrototypeFix=В выбранной папке не найден PrototypeFix (prototype_fix.asi / binkw32Hooked.dll).%nОн необходим для загрузки prototype_rtx.asi и исправления вылетов игры. Скачайте PrototypeFix с Nexus Mods и установите его до или после этого установщика.%n%nВсё равно продолжить?
russian.WarnNoRemix=В выбранной папке не найден RTX Remix Plus 2.0+ (d3d9.dll / .trex).%nРекомендуется сначала установить его, чтобы установщик корректно заменил .trex\bridge.conf.%n%nВсё равно продолжить?
#ifndef NEXUS_EDITION
russian.ErrRenameFailed=Не удалось переименовать оригинальный архив «%1» в «%2».%nУбедитесь, что игра закрыта и файлы не открыты в других программах (и не имеют атрибута «Только чтение»).%nУстановка прервана.
#endif
russian.ErrBackupFailed=Не удалось создать резервную копию файла «%1» в «%2».%nУстановка прервана, чтобы не повредить оригинальные файлы игры.
russian.ErrSavesBackupFailed=Не удалось создать резервную копию ваших сохранений из «%1» в «%2».%nУстановка прервана, чтобы не потерять существующие сохранения.
#ifndef NEXUS_EDITION
russian.WarnPatchFailed=Не удалось применить патч prototypef.vcdiff к prototypef.exe (код выхода xdelta3: %1).%nОригинальный prototypef.exe сохранён без изменений. При необходимости вы можете запустить ApplyGameLaunchFix.bat вручную.
#endif

; --- English ---
english.TaskInstallSaves=Install game saves and pre-configured profile (to Documents\Prototype)
english.ErrNoExe=prototypef.exe was not found in the selected folder:%n%1%n%nPlease select the root installation directory of Prototype (2009).
english.WarnNoPrototypeFix=PrototypeFix (prototype_fix.asi / binkw32Hooked.dll) was not found in the selected folder.%nPrototypeFix is required for the ASI loader (which loads prototype_rtx.asi) and CPU crash fixes. Please install PrototypeFix from Nexus Mods first.%n%nContinue anyway?
english.WarnNoRemix=RTX Remix Plus 2.0+ (d3d9.dll / .trex) was not found in the selected folder.%nIt is recommended to install it first so Setup can properly replace .trex\bridge.conf.%n%nContinue anyway?
#ifndef NEXUS_EDITION
english.ErrRenameFailed=Failed to rename original archive "%1" to "%2".%nPlease make sure the game is closed and the file is not locked or read-only.%nInstallation aborted.
#endif
english.ErrBackupFailed=Failed to back up "%1" to "%2".%nInstallation aborted to protect your original game files.
english.ErrSavesBackupFailed=Failed to back up your existing saves from "%1" to "%2".%nInstallation aborted to prevent save data loss.
#ifndef NEXUS_EDITION
english.WarnPatchFailed=Could not apply prototypef.vcdiff patch to prototypef.exe (xdelta3 exit code: %1).%nYour original prototypef.exe was preserved unchanged. You can run ApplyGameLaunchFix.bat manually if needed.
#endif

[Tasks]
Name: "installsaves"; Description: "{cm:TaskInstallSaves}"

[Files]
#ifndef UI_PREVIEW
#ifndef NEXUS_EDITION
; --- 1. PrototypeFix (Crash Fix + Ultimate ASI Loader + xdelta3 Steam launch fix) ---
; Excluded in NEXUS_EDITION where PrototypeFix is listed as a Nexus requirement instead.
Source: "{#RepoRoot}\installer\PrototypeFix\binkw32.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\installer\PrototypeFix\binkw32Hooked.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\installer\PrototypeFix\prototype_fix.asi"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\installer\PrototypeFix\prototype_fix.ini"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\installer\PrototypeFix\prototypeenginef.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\installer\PrototypeFix\prototypef.vcdiff"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\installer\PrototypeFix\xdelta3-3.1.0-i686.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\installer\PrototypeFix\ApplyGameLaunchFix.bat"; DestDir: "{app}"; Flags: ignoreversion
#endif

; --- 2. Game saves & pre-configured profile -> {userdocs}\Prototype (kept on uninstall) ---
Source: "{#RepoRoot}\installer\Prototype\*"; DestDir: "{userdocs}\Prototype"; Tasks: installsaves; Flags: ignoreversion recursesubdirs createallsubdirs uninsneveruninstall

#ifndef NEXUS_EDITION
; --- 3. Unpacked/modified art\ assets (excluding logs, temp files, and manual backups) ---
Source: "{#GameRoot}\art\*"; DestDir: "{app}\art"; Excludes: "*.log,*.bak,*.pdb,*.nv-gpudmp,*.tmp,*.rz111,*.rz121,*.rz123,*.p3d12345,*--бекап,*---back,*---BACK"; Flags: ignoreversion recursesubdirs createallsubdirs

; --- 4. Modified cells.rcf ---
Source: "{#GameRoot}\cells.rcf"; DestDir: "{app}"; Flags: ignoreversion
#endif

; --- 5. Prototype RTX Compatibility Plugin v60.1 (root folder alongside prototype_fix.asi) ---
Source: "{#GameRoot}\prototype_rtx.asi"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#GameRoot}\prototype_rtx.ini"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#GameRoot}\prototype_sky_reader.exe"; DestDir: "{app}"; Flags: ignoreversion

; --- 6. Remix configs, ONLY .trex\bridge.conf, and rtx-remix\mods\ ---
; STRICTLY EXCLUDES d3d9.dll, all other .trex\*.dll/.exe/subdirs, d3d9.conf, dxvk.conf,
; NvRemixLauncher32.exe, captures, logs, crash dumps, PDBs, backups, and duplicate zips.
Source: "{#GameRoot}\rtx.conf"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#GameRoot}\user.conf"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#GameRoot}\.trex\bridge.conf"; DestDir: "{app}\.trex"; Flags: ignoreversion
#ifdef NEXUS_EDITION
Source: "{#GameRoot}\rtx-remix\mods\*"; DestDir: "{app}\rtx-remix\mods"; Excludes: "*.log,*.bak,*.pdb,*.nv-gpudmp,*.tmp,*.zip,*---back,*---BACK,*--бекап,deps"; Flags: ignoreversion recursesubdirs createallsubdirs
#else
Source: "{#GameRoot}\rtx-remix\mods\*"; DestDir: "{app}\rtx-remix\mods"; Excludes: "*.log,*.bak,*.pdb,*.nv-gpudmp,*.tmp,*.zip,*---back,*---BACK,*--бекап"; Flags: ignoreversion recursesubdirs createallsubdirs
#endif
#endif

[Code]
#ifndef NEXUS_EDITION
const
  STEAM_ORIG_EXE_SIZE = 2462200;
  STEAM_PATCHED_EXE_SIZE = 2275824;
#endif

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

  // Also inspect Steam libraryfolders.vdf for secondary Steam libraries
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

    // 1. Mandatory check: prototypef.exe must exist in the selected game folder
    if not FileExists(SelectedDir + '\prototypef.exe') then
    begin
      MsgBox(FmtMessage(CustomMessage('ErrNoExe'), [SelectedDir]), mbError, MB_OK);
      Result := False;
      Exit;
    end;

#ifdef NEXUS_EDITION
    // 1b. Non-blocking check in Nexus Edition: PrototypeFix provides the ASI loader for prototype_rtx.asi
    if (not FileExists(SelectedDir + '\prototype_fix.asi')) or (not FileExists(SelectedDir + '\binkw32Hooked.dll')) then
    begin
      if MsgBox(CustomMessage('WarnNoPrototypeFix'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDNO then
      begin
        Result := False;
        Exit;
      end;
    end;
#endif

    // 2. Non-blocking check: warn with Yes/No if RTX Remix Plus 2.0+ (d3d9.dll / .trex) is missing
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

#ifndef NEXUS_EDITION
procedure ApplyLaunchFixXdelta(const AppDir, BackupDir: String);
var
  TargetExe, PatchFile, XdeltaExe, TempPatched, ExeBak, Params: String;
  ExeSize, PatchedSize, ResultCode: Integer;
begin
  TargetExe := AppDir + 'prototypef.exe';
  PatchFile := AppDir + 'prototypef.vcdiff';
  XdeltaExe := AppDir + 'xdelta3-3.1.0-i686.exe';
  TempPatched := AppDir + 'prototypef.exe.patched';
  ExeBak := AppDir + 'prototypef.exe.bak';

  if (not FileExists(TargetExe)) or (not FileExists(PatchFile)) or (not FileExists(XdeltaExe)) then
  begin
    Log('Skipping xdelta3 patch: required files not found.');
    Exit;
  end;

  if FileSize(TargetExe, ExeSize) and (ExeSize = STEAM_PATCHED_EXE_SIZE) then
  begin
    Log('prototypef.exe is already patched (2275824 bytes); skipping xdelta3.');
    Exit;
  end;

  if FileExists(TempPatched) then
    DeleteFile(TempPatched);

  // Equivalent to ApplyGameLaunchFix.bat: xdelta3 -d -s <orig> prototypef.vcdiff <out>, hidden & non-interactive
  Params := '-f -d -s "' + TargetExe + '" "' + PatchFile + '" "' + TempPatched + '"';
  Log('Running hidden xdelta3 patch: ' + XdeltaExe + ' ' + Params);

  if Exec(XdeltaExe, Params, AppDir, SW_HIDE, ewWaitUntilTerminated, ResultCode) and
     (ResultCode = 0) and FileExists(TempPatched) and
     FileSize(TempPatched, PatchedSize) and (PatchedSize > 0) then
  begin
    if not FileExists(ExeBak) then
    begin
      if CopyFile(TargetExe, ExeBak, False) then
        SaveStringToFile(BackupDir + 'created_exe_bak.flag', '1', False);
    end;

    if DeleteFile(TargetExe) and RenameFile(TempPatched, TargetExe) then
    begin
      Log('Successfully patched prototypef.exe (' + IntToStr(PatchedSize) + ' bytes).');
    end
    else
    begin
      Log('Failed to swap patched prototypef.exe; restoring from backup.');
      if FileExists(TempPatched) then DeleteFile(TempPatched);
      if (not FileExists(TargetExe)) and FileExists(BackupDir + 'prototypef.exe') then
        CopyFile(BackupDir + 'prototypef.exe', TargetExe, False);
      MsgBox(FmtMessage(CustomMessage('WarnPatchFailed'), [IntToStr(ResultCode)]), mbInformation, MB_OK);
    end;
  end
  else
  begin
    if FileExists(TempPatched) then
      DeleteFile(TempPatched);
    Log('xdelta3 did not apply (exit code ' + IntToStr(ResultCode) + ', original exe size ' + IntToStr(ExeSize) + '); keeping existing prototypef.exe.');
    if ExeSize = STEAM_ORIG_EXE_SIZE then
      MsgBox(FmtMessage(CustomMessage('WarnPatchFailed'), [IntToStr(ResultCode)]), mbInformation, MB_OK);
  end;
end;
#endif

procedure CurStepChanged(CurStep: TSetupStep);
var
  AppDir, BackupDir, DocsSaveDir, DocsBackupDir, ErrMsg: String;
#ifndef NEXUS_EDITION
  RenamedArt: Boolean;
#endif
begin
#ifdef UI_PREVIEW
  Exit;
#endif
  AppDir := AddBackslash(ExpandConstant('{app}'));
  BackupDir := AppDir + '_rtx_mod_backup\';

  if CurStep = ssInstall then
  begin
#ifndef NEXUS_EDITION
    RenamedArt := False;

    // 1. Rename vanilla art.rcf -> art123.rcf123 (never overwrite existing backup)
    if FileExists(AppDir + 'art.rcf') and (not FileExists(AppDir + 'art123.rcf123')) then
    begin
      if not RenameFile(AppDir + 'art.rcf', AppDir + 'art123.rcf123') then
      begin
        ErrMsg := FmtMessage(CustomMessage('ErrRenameFailed'), ['art.rcf', 'art123.rcf123']);
        MsgBox(ErrMsg, mbCriticalError, MB_OK);
        RaiseException(ErrMsg);
      end;
      RenamedArt := True;
      Log('Renamed art.rcf -> art123.rcf123');
    end;

    // 2. Rename vanilla cells.rcf -> cells123.rcf123 (never overwrite existing backup)
    if FileExists(AppDir + 'cells.rcf') and (not FileExists(AppDir + 'cells123.rcf123')) then
    begin
      if not RenameFile(AppDir + 'cells.rcf', AppDir + 'cells123.rcf123') then
      begin
        if RenamedArt and FileExists(AppDir + 'art123.rcf123') and (not FileExists(AppDir + 'art.rcf')) then
          RenameFile(AppDir + 'art123.rcf123', AppDir + 'art.rcf');
        ErrMsg := FmtMessage(CustomMessage('ErrRenameFailed'), ['cells.rcf', 'cells123.rcf123']);
        MsgBox(ErrMsg, mbCriticalError, MB_OK);
        RaiseException(ErrMsg);
      end;
      Log('Renamed cells.rcf -> cells123.rcf123');
    end;
#endif

    // 3. One-time backup of original game binaries (non-Nexus) and Remix Plus .trex\bridge.conf
    if not ForceDirectories(BackupDir) then
    begin
      ErrMsg := FmtMessage(CustomMessage('ErrBackupFailed'), [AppDir, BackupDir]);
      MsgBox(ErrMsg, mbCriticalError, MB_OK);
      RaiseException(ErrMsg);
    end;
#ifndef NEXUS_EDITION
    BackupOneOriginalFile(AppDir + 'binkw32.dll', BackupDir + 'binkw32.dll');
    BackupOneOriginalFile(AppDir + 'prototypeenginef.dll', BackupDir + 'prototypeenginef.dll');
    BackupOneOriginalFile(AppDir + 'prototypef.exe', BackupDir + 'prototypef.exe');
#endif
    BackupOneOriginalFile(AppDir + '.trex\bridge.conf', BackupDir + 'bridge.conf');

    // 4. One-time backup of existing user saves in userdocs\Prototype -> userdocs\Prototype_backup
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
  end
  else if CurStep = ssPostInstall then
  begin
#ifndef NEXUS_EDITION
    // 5. Apply PrototypeFix xdelta3 launch patch silently after files are copied
    ApplyLaunchFixXdelta(AppDir, BackupDir);
#endif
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

#ifndef NEXUS_EDITION
    // 1. Restore original RCF archives
    if FileExists(AppDir + 'art123.rcf123') and (not FileExists(AppDir + 'art.rcf')) then
    begin
      if RenameFile(AppDir + 'art123.rcf123', AppDir + 'art.rcf') then
        Log('Restored art123.rcf123 -> art.rcf');
    end;

    if FileExists(AppDir + 'cells123.rcf123') and (not FileExists(AppDir + 'cells.rcf')) then
    begin
      if RenameFile(AppDir + 'cells123.rcf123', AppDir + 'cells.rcf') then
        Log('Restored cells123.rcf123 -> cells.rcf');
    end;
#endif

    // 2. Restore original game binaries (non-Nexus) and Remix Plus .trex\bridge.conf (leaving rest of Remix Plus untouched)
    if DirExists(BackupDir) then
    begin
#ifndef NEXUS_EDITION
      RestoreOneOriginalFile(BackupDir + 'binkw32.dll', AppDir + 'binkw32.dll');
      RestoreOneOriginalFile(BackupDir + 'prototypeenginef.dll', AppDir + 'prototypeenginef.dll');
      RestoreOneOriginalFile(BackupDir + 'prototypef.exe', AppDir + 'prototypef.exe');
#endif

      if FileExists(BackupDir + 'bridge.conf') and DirExists(AppDir + '.trex') then
        RestoreOneOriginalFile(BackupDir + 'bridge.conf', AppDir + '.trex\bridge.conf');

#ifndef NEXUS_EDITION
      if FileExists(BackupDir + 'created_exe_bak.flag') then
      begin
        if FileExists(AppDir + 'prototypef.exe.bak') then
          DeleteFile(AppDir + 'prototypef.exe.bak');
        DeleteFile(BackupDir + 'created_exe_bak.flag');
      end;
#endif

      RemoveDir(RemoveBackslashUnlessRoot(BackupDir));
    end;

    // Clean up empty mod directories only (NEVER touch .trex\, d3d9.dll, or userdocs\Prototype_backup)
    RemoveDir(AppDir + 'rtx-remix\mods');
    RemoveDir(AppDir + 'rtx-remix');
#ifndef NEXUS_EDITION
    RemoveDir(AppDir + 'art');
#endif
  end;
end;
