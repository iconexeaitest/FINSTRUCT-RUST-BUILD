; The FinStruct installer for 64-bit Windows, for the signed-in user (no administrator needed).
; Build: makensis -DVER=0.3.0 -DEXE=<FinStruct.exe> -DOUT=<setup.exe> installer/finstruct.nsi
Unicode true
!include "x64.nsh"
!include "MUI2.nsh"
Name "FinStruct ${VER}"
OutFile "${OUT}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\FinStruct"
InstallDirRegKey HKCU "Software\FinStruct" "Program"
SetCompressor /SOLID lzma
VIProductVersion "${VER}.0"
VIAddVersionKey "ProductName" "FinStruct"
VIAddVersionKey "FileDescription" "FinStruct installer"
VIAddVersionKey "FileVersion" "${VER}"
VIAddVersionKey "LegalCopyright" " "
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\FinStruct"

!define MUI_ICON "..\crates\desktop\icons\icon.ico"
!define MUI_UNICON "..\crates\desktop\icons\icon.ico"
!define MUI_DIRECTORYPAGE_TEXT_TOP "The program goes into this folder. FinStruct asks where to keep your client data when you first open it."
!define MUI_FINISHPAGE_RUN "$INSTDIR\FinStruct.exe"
!define MUI_UNCONFIRMPAGE_TEXT_TOP "This removes the program. Your client data, its backups and its key stay on this computer."
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "FinStruct needs 64-bit Windows." /SD IDOK
    Abort
  ${EndIf}
FunctionEnd

; The data folder of a person can be the usual one, $LOCALAPPDATA\FinStruct. The program is never put there.
Function .onVerifyInstDir
  StrCmp $INSTDIR "$LOCALAPPDATA\FinStruct" 0 +2
    Abort
FunctionEnd

; Windows keeps a running program from being replaced or removed, so an open FinStruct is found first.
!macro NOT_RUNNING un
Function ${un}NotRunning
  again:
  IfFileExists "$INSTDIR\FinStruct.exe" 0 done
  ClearErrors
  FileOpen $0 "$INSTDIR\FinStruct.exe" a
  IfErrors 0 closed
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "FinStruct is open. Close it, then choose Retry." /SD IDCANCEL IDRETRY again
    Abort
  closed:
  FileClose $0
  done:
FunctionEnd
!macroend
!insertmacro NOT_RUNNING ""
!insertmacro NOT_RUNNING "un."

Section "FinStruct"
  Call NotRunning
  SetOutPath "$INSTDIR"
  File "/oname=FinStruct.exe" "${EXE}"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\FinStruct.lnk" "$INSTDIR\FinStruct.exe"
  CreateShortcut "$DESKTOP\FinStruct.lnk" "$INSTDIR\FinStruct.exe"
  WriteRegStr HKCU "Software\FinStruct" "Program" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "DisplayName" "FinStruct"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VER}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\FinStruct.exe"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  Call un.NotRunning
  Delete "$INSTDIR\FinStruct.exe"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\FinStruct.lnk"
  Delete "$DESKTOP\FinStruct.lnk"
  DeleteRegKey HKCU "${KEY}"
  DeleteRegKey HKCU "Software\FinStruct"
SectionEnd
