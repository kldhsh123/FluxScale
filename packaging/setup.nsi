Unicode true
!include "MUI2.nsh"
!include "x64.nsh"
!include "WinVer.nsh"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\FluxScale"
Name "FluxScale"
OutFile "..\artifacts\FluxScale-${VERSION}-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\FluxScale"
InstallDirRegKey HKCU "${KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define MUI_ICON "..\ui\Assets\FluxScale.ico"
!define MUI_UNICON "..\ui\Assets\FluxScale.ico"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "..\vendor\flyhigh\models\WEIGHTS_LICENSE.md"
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

LangString DesktopLink ${LANG_ENGLISH} "Create a desktop shortcut"
LangString DesktopLink ${LANG_SIMPCHINESE} "创建桌面快捷方式"
LangString Conflict ${LANG_ENGLISH} "Choose an empty folder or the existing FluxScale installation."
LangString Conflict ${LANG_SIMPCHINESE} "请选择空文件夹或原有的 FluxScale 安装目录。"

LangString DeleteProfiles ${LANG_ENGLISH} "Delete my game profiles, hotkeys, theme and language settings"
LangString DeleteProfiles ${LANG_SIMPCHINESE} "同时删除我的游戏配置、快捷键、主题和语言设置"

Function .onInit
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_OK "FluxScale requires Windows 10/11 x64."
    Abort
  ${EndIf}
FunctionEnd

Section "FluxScale"
  SectionIn RO
  IfFileExists "$INSTDIR\app\FluxScale.exe" ready
  IfFileExists "$INSTDIR\Uninstall.exe" conflict
  IfFileExists "$INSTDIR\app\*.*" conflict ready
  conflict:
    MessageBox MB_OK|MB_ICONSTOP "$(Conflict)" /SD IDOK
    Abort
  ready:
  SetOutPath "$INSTDIR\app"
  File /r /x *.pdb "..\artifacts\FluxScale-win-x64\*"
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
  !include "..\artifacts\uninstall-files.nsh"
  RMDir "$INSTDIR\app"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd

Section /o "un.$(DeleteProfiles)"
  Delete "$LOCALAPPDATA\FluxScale\Profiles\default.json"
  Delete "$LOCALAPPDATA\FluxScale\Profiles\game-*.json"
  Delete "$LOCALAPPDATA\FluxScale\Profiles\theme.txt"
  Delete "$LOCALAPPDATA\FluxScale\Profiles\language.txt"
  RMDir "$LOCALAPPDATA\FluxScale\Profiles"
  RMDir "$LOCALAPPDATA\FluxScale"
SectionEnd
