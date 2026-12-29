Unicode true
!include "MUI2.nsh"
!include "x64.nsh"
!include "WinVer.nsh"
!ifndef ARCH
  !define ARCH "x64"
!endif
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\FluxScale"
Name "FluxScale"
!if "${ARCH}" == "arm64"
  OutFile "..\artifacts\FluxScale-${VERSION}-arm64-Setup.exe"
!else
  OutFile "..\artifacts\FluxScale-${VERSION}-Setup.exe"
!endif
InstallDir "$LOCALAPPDATA\Programs\FluxScale"
InstallDirRegKey HKCU "${KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define MUI_ICON "..\ui\Assets\FluxScale.ico"
!define MUI_UNICON "..\ui\Assets\FluxScale.ico"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE $(LicenseFile)
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\app\FluxScale.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_COMPONENTS
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"

LicenseLangString LicenseFile ${LANG_ENGLISH} "LICENSE-Installer-en.txt"
LicenseLangString LicenseFile ${LANG_SIMPCHINESE} "LICENSE-Installer-zh.txt"

LangString DesktopLink ${LANG_ENGLISH} "Create a desktop shortcut"
LangString DesktopLink ${LANG_SIMPCHINESE} "创建桌面快捷方式"
LangString Conflict ${LANG_ENGLISH} "Choose an empty folder or the existing FluxScale installation."
LangString Conflict ${LANG_SIMPCHINESE} "请选择空文件夹或原有的 FluxScale 安装目录。"
LangString AppRunning ${LANG_ENGLISH} "FluxScale is currently running. Please close FluxScale (including its system tray icon) and try again."
LangString AppRunning ${LANG_SIMPCHINESE} "检测到 FluxScale 正在运行。请先完全退出 FluxScale（包括系统托盘图标）后再重试。"
LangString CleanFailed ${LANG_ENGLISH} "Could not remove all files from the previous FluxScale installation. Close any applications using the installation folder and try again."
LangString CleanFailed ${LANG_SIMPCHINESE} "无法完全清理旧版 FluxScale 目录。请关闭占用安装目录的程序后再重试。"

LangString DeleteProfiles ${LANG_ENGLISH} "Delete my game profiles, hotkeys, theme and language settings"
LangString DeleteProfiles ${LANG_SIMPCHINESE} "同时删除我的游戏配置、快捷键、主题和语言设置"

Function .onInit
!if "${ARCH}" == "arm64"
  System::Call 'kernel32::IsWow64Process2(p -1, *i0r1, *i0r2)i.r0'
  ${If} $0 == 0
  ${OrIf} $2 != 43620
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_OK "FluxScale ARM64 requires Windows 10/11 ARM64."
    Abort
  ${EndIf}
!else
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_OK "FluxScale requires Windows 10/11 x64."
    Abort
  ${EndIf}
!endif
FunctionEnd

Section "FluxScale"
  SectionIn RO
  IfFileExists "$INSTDIR\app\FluxScale.exe" upgrade
  IfFileExists "$INSTDIR\Uninstall.exe" conflict
  IfFileExists "$INSTDIR\app\*.*" conflict ready

  conflict:
    MessageBox MB_OK|MB_ICONSTOP "$(Conflict)" /SD IDOK
    Abort

  upgrade:
    ClearErrors
    FileOpen $0 "$INSTDIR\app\FluxScale.exe" a
    IfErrors app_running
    FileClose $0
    IfFileExists "$INSTDIR\app\fluxscale-engine.exe" 0 clean_old
    ClearErrors
    FileOpen $0 "$INSTDIR\app\fluxscale-engine.exe" a
    IfErrors app_running
    FileClose $0
    Goto clean_old

  app_running:
    MessageBox MB_OK|MB_ICONSTOP "$(AppRunning)" /SD IDOK
    Abort

  clean_old:
    DetailPrint "Removing previous FluxScale installation..."
    RMDir /r "$INSTDIR\app"
    IfFileExists "$INSTDIR\app\*.*" clean_failed ready

  clean_failed:
    MessageBox MB_OK|MB_ICONSTOP "$(CleanFailed)" /SD IDOK
    Abort

  ready:
  SetOutPath "$INSTDIR\app"
  File /r /x *.pdb "..\artifacts\FluxScale-win-${ARCH}\*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\FluxScale.lnk" "$INSTDIR\app\FluxScale.exe"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "DisplayName" "FluxScale"
  WriteRegStr HKCU "${KEY}" "Publisher" "kldhsh123"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\app\FluxScale.exe"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
SectionEnd

Section "$(DesktopLink)"
  CreateShortcut "$DESKTOP\FluxScale.lnk" "$INSTDIR\app\FluxScale.exe"
  WriteRegDWORD HKCU "${KEY}" "DesktopShortcut" 1
SectionEnd

Section "un.FluxScale"
  SectionIn RO
  ReadRegStr $0 HKCU "${KEY}" "InstallLocation"
  StrCmp $0 "$INSTDIR" current
  StrCmp $0 "$INSTDIR\" current files
  current:
  ReadRegDWORD $1 HKCU "${KEY}" "DesktopShortcut"
  StrCmp $1 1 0 +2
  Delete "$DESKTOP\FluxScale.lnk"
  Delete "$SMPROGRAMS\FluxScale.lnk"
  DeleteRegKey HKCU "${KEY}"
  files:
  !include "..\artifacts\uninstall-files-${ARCH}.nsh"
  RMDir "$INSTDIR\app"
  RMDir /r "$INSTDIR\cache"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd

Section /o "un.$(DeleteProfiles)"
  Delete "$LOCALAPPDATA\FluxScale\Profiles\default.json"
  Delete "$LOCALAPPDATA\FluxScale\Profiles\game-*.json"
  Delete "$LOCALAPPDATA\FluxScale\Profiles\theme.txt"
  Delete "$LOCALAPPDATA\FluxScale\Profiles\language.txt"
  Delete "$LOCALAPPDATA\FluxScale\Profiles\behavior.json"
  RMDir "$LOCALAPPDATA\FluxScale\Profiles"
  RMDir "$LOCALAPPDATA\FluxScale"
SectionEnd
