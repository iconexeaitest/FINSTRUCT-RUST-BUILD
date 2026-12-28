; The FinStruct installer for 64-bit Windows, for the signed-in user (no administrator needed).
; Version 4 stands beside version 3: its own folder, registry keys and shortcuts. Nothing of version 3 is written or removed.
; Build: makensis -DVER=4.1.0 -DEXE=<FinStruct.exe> -DOUT=<setup.exe> installer/finstruct.nsi
Unicode true
!include "x64.nsh"
!include "MUI2.nsh"
Name "FinStruct ${VER}"
OutFile "${OUT}"
RequestExecutionLevel user
!define APP "FinStruct 4.1"
!define OWN "Software\FinStruct 4"
InstallDir "$LOCALAPPDATA\Programs\FinStruct 4"
InstallDirRegKey HKCU "${OWN}" "Program"
SetCompressor /SOLID lzma
VIProductVersion "${VER}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "${APP} installer"
VIAddVersionKey "FileVersion" "${VER}"
VIAddVersionKey "LegalCopyright" " "
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\FinStruct 4"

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

; The program is never put into a data folder, nor over version 3, wherever version 3 was installed.
Function TakenFolder
  StrCpy $1 "yes"
  StrCmp $INSTDIR "$LOCALAPPDATA\FinStruct" done
  StrCmp $INSTDIR "$LOCALAPPDATA\FinStruct 4" done
  StrCmp $INSTDIR "$LOCALAPPDATA\Programs\FinStruct" done
  ReadRegStr $0 HKCU "Software\FinStruct" "Program"
  StrCmp $0 "" free
  StrCmp $INSTDIR $0 done
  free:
  StrCpy $1 ""
  done:
FunctionEnd

Function .onVerifyInstDir
  Call TakenFolder
  StrCmp $1 "" +2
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
  ; Without its pages (/S /D=folder) the installer has not looked at the folder yet.
  Call TakenFolder
  StrCmp $1 "" fine
    MessageBox MB_ICONSTOP "This folder belongs to version 3 or holds client data. Choose another one." /SD IDOK
    SetErrorLevel 2
    Abort
  fine:
  Call NotRunning
  SetOutPath "$INSTDIR"
  File "/oname=FinStruct.exe" "${EXE}"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  ; Version 4.1 goes over version 4.0, so its shortcuts are replaced. The data is in another folder and is not touched.
  Delete "$SMPROGRAMS\FinStruct 4.0.lnk"
  Delete "$DESKTOP\FinStruct 4.0.lnk"
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\FinStruct.exe"
  CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\FinStruct.exe"
  WriteRegStr HKCU "${OWN}" "Program" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "DisplayName" "${APP}"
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
  Delete "$SMPROGRAMS\${APP}.lnk"
  Delete "$DESKTOP\${APP}.lnk"
  DeleteRegKey HKCU "${KEY}"
  DeleteRegKey HKCU "${OWN}"
SectionEnd
