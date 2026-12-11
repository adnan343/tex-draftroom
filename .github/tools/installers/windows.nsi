Unicode true
!include "MUI2.nsh"

Name "TeX Draftroom"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\TeX Draftroom"
InstallDirRegKey HKCU "Software\TeX Draftroom" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "TeX Draftroom"
VIAddVersionKey "FileDescription" "TeX Draftroom Setup"
VIAddVersionKey "FileVersion" "${VERSION}"

!define MUI_ABORTWARNING
!define MUI_ICON "${APP_ICON}"
!define MUI_UNICON "${APP_ICON}"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\TeX Draftroom"

Function .onVerifyInstDir
  IfFileExists "$INSTDIR\app\*.*" 0 allowed
  IfFileExists "$INSTDIR\app\.tex-draftroom-install" allowed
  Abort
allowed:
FunctionEnd

Section "TeX Draftroom"
  IfFileExists "$INSTDIR\app\*.*" 0 install_payload
  IfFileExists "$INSTDIR\app\.tex-draftroom-install" install_payload
  SetErrorLevel 1
  Abort
install_payload:
  SetOutPath "$INSTDIR\app"
  File /r "${APP_DIR}\*"
  FileOpen $0 "$INSTDIR\app\.tex-draftroom-install" w
  FileClose $0
  CreateDirectory "$SMPROGRAMS\TeX Draftroom"
  CreateShortcut "$SMPROGRAMS\TeX Draftroom\TeX Draftroom.lnk" "$INSTDIR\app\tex-draftroom.exe"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "Software\TeX Draftroom" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "TeX Draftroom"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\app\tex-draftroom.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\TeX Draftroom\TeX Draftroom.lnk"
  RMDir "$SMPROGRAMS\TeX Draftroom"
  IfFileExists "$INSTDIR\app\.tex-draftroom-install" 0 +2
  RMDir /r "$INSTDIR\app"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegValue HKCU "Software\TeX Draftroom" "InstallDir"
  DeleteRegKey /ifempty HKCU "Software\TeX Draftroom"
SectionEnd
