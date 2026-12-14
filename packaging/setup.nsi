Unicode true
!include "MUI2.nsh"
!include "x64.nsh"
!include "WinVer.nsh"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\FluxScale"
Name "FluxScale"
OutFile "..\artifacts\FluxScale-${VERSION}-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\FluxScale"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define MUI_ICON "..\ui\Assets\FluxScale.ico"
!define MUI_UNICON "..\ui\Assets\FluxScale.ico"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "..\vendor\flyhigh\models\WEIGHTS_LICENSE.md"
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\app\FluxScale.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"

Function .onInit
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_OK "FluxScale requires Windows 10/11 x64."
    Abort
  ${EndIf}
FunctionEnd

Section
  SetOutPath "$INSTDIR\app"
  File /r /x *.pdb "..\artifacts\FluxScale-win-x64\*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\FluxScale.lnk" "$INSTDIR\app\FluxScale.exe"
  WriteRegStr HKCU "${KEY}" "DisplayName" "FluxScale"
  WriteRegStr HKCU "${KEY}" "Publisher" "kldhsh123"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\app\FluxScale.exe"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\FluxScale.lnk"
  DeleteRegKey HKCU "${KEY}"
  RMDir /r "$INSTDIR\app"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
