; The Windows installer. For the current user only, so it needs no administrator rights.
; Built with "npm run dist:win", on any system that has NSIS 3. VERSION can be 1.2.3-dev.456, and NUMBERS is then 1.2.3.
; The app updates itself by running this with /S /UPDATE as it closes, and /RELAUNCH to be opened again afterwards.
Unicode true
SetCompressor /SOLID lzma
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"
!define NAME "Infinigram"
!define EXE "${NAME}.exe"
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Infinigram"
!define PROGID "Infinigram.izd"

Name "${NAME}"
OutFile "..\release\Infinigram-Setup-${VERSION}.exe"
InstallDir "$LOCALAPPDATA\Programs\${NAME}"
RequestExecutionLevel user
ManifestDPIAware true
VIProductVersion "${NUMBERS}.0"
VIAddVersionKey ProductName "${NAME}"
VIAddVersionKey FileDescription "${NAME} setup"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey LegalCopyright ""
!define MUI_ICON "icon.ico"
!define MUI_UNICON "icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

!macro WaitUntilClosed
  ; A running program cannot be deleted, so this also tells us whether it is open.
  retry:
  ClearErrors
  Delete "$INSTDIR\${EXE}"
  IfErrors 0 closed
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Please close ${NAME} first." /SD IDCANCEL IDRETRY retry
  Abort
  closed:
!macroend

; An update gives the app 30 seconds to close. If it is open again by then, the update stays for the next time it closes.
!macro WaitForUpdate
  StrCpy $1 0
  waiting:
  ClearErrors
  Delete "$INSTDIR\${EXE}"
  ${If} ${Errors}
    IntOp $1 $1 + 1
    ${If} $1 > 150
      RMDir /r "$INSTDIR\next"
      SetErrorLevel 3
      Quit
    ${EndIf}
    Sleep 200
    Goto waiting
  ${EndIf}
!macroend

Section
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/UPDATE" $2
  ${If} ${Errors}
    StrCpy $2 "no"
  ${Else}
    StrCpy $2 "yes"
    ; Only one at a time. Windows forgets the name when the installer ends.
    System::Call 'kernel32::CreateMutex(p 0, i 0, t "InfinigramUpdate") p .r3 ?e'
    Pop $3
    ${If} $3 = 183
      Quit
    ${EndIf}
  ${EndIf}

  ; Unpacking takes a while, so it happens next to the old version. The app is only missing for the moment of the swap,
  ; and a full disk leaves the old version as it was.
  RMDir /r "$INSTDIR\next"
  SetOutPath "$INSTDIR\next"
  File /r "..\release\win-unpacked\*.*"
  SetOutPath "$INSTDIR"
  ${If} $2 == "yes"
    !insertmacro WaitForUpdate
  ${Else}
    !insertmacro WaitUntilClosed
  ${EndIf}
  RMDir /r "$INSTDIR\resources"
  RMDir /r "$INSTDIR\locales"
  StrCpy $5 0
  swap:
  FindFirst $3 $4 "$INSTDIR\next\*.*"
  ${DoWhile} $4 != ""
    ${If} $4 != "."
    ${AndIf} $4 != ".."
      Delete "$INSTDIR\$4"
      Rename "$INSTDIR\next\$4" "$INSTDIR\$4"
    ${EndIf}
    FindNext $3 $4
  ${Loop}
  FindClose $3
  ClearErrors
  RMDir "$INSTDIR\next"
  ${If} ${Errors}
    ; Something is left. A virus scanner may be holding a file, so try for a while.
    IntOp $5 $5 + 1
    Sleep 200
    IntCmp $5 100 0 swap 0
    MessageBox MB_OK|MB_ICONSTOP "${NAME} could not be installed completely. Please run the setup again." /SD IDOK
    Abort
  ${EndIf}
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\${EXE}"

  WriteRegStr HKCU "Software\Classes\.izd" "" "${PROGID}"
  WriteRegStr HKCU "Software\Classes\${PROGID}" "" "Infinigram diagram"
  WriteRegStr HKCU "Software\Classes\${PROGID}\DefaultIcon" "" "$INSTDIR\${EXE},0"
  WriteRegStr HKCU "Software\Classes\${PROGID}\shell\open\command" "" '"$INSTDIR\${EXE}" "%1"'
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'

  WriteRegStr HKCU "${UNKEY}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\${EXE}"
  WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1

  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/RELAUNCH" $1
  ${IfNot} ${Errors}
    Exec '"$INSTDIR\${EXE}"'
  ${EndIf}
SectionEnd

Section "Uninstall"
  !insertmacro WaitUntilClosed
  RMDir /r "$INSTDIR\resources"
  RMDir /r "$INSTDIR\locales"
  RMDir /r "$INSTDIR\next"
  Delete "$INSTDIR\*.*"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  DeleteRegKey HKCU "Software\Classes\${PROGID}"
  DeleteRegKey HKCU "Software\Classes\.izd"
  DeleteRegKey HKCU "${UNKEY}"
SectionEnd
