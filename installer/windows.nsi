; The Windows installer of the Rust version, for the current user only, so it needs no administrator rights. Made by
; build.mjs, which gives NAME, VERSION, NUMBERS, PROGID, APPMUTEX, UPDATEMUTEX, STAGE (the folder with the files),
; OUTFILE, ICON, and RELEASE for the real app. Without RELEASE it is a preview, which leaves an installed Infinigram
; alone: names of its own, and only an entry under "Open with".
; The app updates itself by running this with /S /UPDATE as it closes, /RELAUNCH to be opened again afterwards, and
; /D=<folder> last. Today's Electron version does the same, which is how it moves to this one.
Unicode true
SetCompressor /SOLID lzma
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"
!include "electron-files.nsh"
!define EXE "${NAME}.exe"
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${NAME}"

Name "${NAME}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\${NAME}"
RequestExecutionLevel user
ManifestDPIAware true
VIProductVersion "${NUMBERS}.0"
VIAddVersionKey ProductName "${NAME}"
VIAddVersionKey FileDescription "${NAME} setup"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey LegalCopyright ""
!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Sets $R0 to 1 while a window of the app runs: it holds a mutex from start to end.
!macro AppRunning
  System::Call 'kernel32::OpenMutexW(i 0x00100000, i 0, w "${APPMUTEX}") p .r3 ?e'
  Pop $4
  ${If} $3 <> 0
    System::Call 'kernel32::CloseHandle(p r3)'
    StrCpy $R0 1
  ${ElseIf} $4 = 5 ; it is there, but not ours to open
    StrCpy $R0 1
  ${Else}
    StrCpy $R0 0
  ${EndIf}
!macroend

; Sets $R0 to 1 while the old version cannot be replaced yet.
!macro InUse
  !insertmacro AppRunning
  !ifdef RELEASE
    ; Today's Electron version holds no mutex, but a running program cannot be deleted.
    ${If} $R0 = 0
    ${AndIf} ${FileExists} "$INSTDIR\resources\app.asar"
      ClearErrors
      Delete "$INSTDIR\${EXE}"
      ${If} ${Errors}
        StrCpy $R0 1
      ${EndIf}
    ${EndIf}
  !endif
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
    System::Call 'kernel32::CreateMutex(p 0, i 0, t "${UPDATEMUTEX}") p .r3 ?e'
    Pop $3
    ${If} $3 = 183
      Quit
    ${EndIf}
  ${EndIf}

  ; Unpacking takes a while, so it happens next to the old version. The app is only missing for the moment of the swap,
  ; and a full disk leaves the old version as it was.
  RMDir /r "$INSTDIR\next"
  SetOutPath "$INSTDIR\next"
  File /r "${STAGE}\*.*"
  SetOutPath "$INSTDIR"
  ${If} $2 == "yes"
    ; An update gives the app 30 seconds to close. If it is open again by then, the update stays for the next time it
    ; closes.
    StrCpy $1 0
    waiting:
    !insertmacro InUse
    ${If} $R0 = 1
      IntOp $1 $1 + 1
      ${If} $1 > 150
        RMDir /r "$INSTDIR\next"
        SetErrorLevel 3
        Quit
      ${EndIf}
      Sleep 200
      Goto waiting
    ${EndIf}
  ${Else}
    retry:
    !insertmacro InUse
    ${If} $R0 = 1
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Please close ${NAME} first." /SD IDCANCEL IDRETRY retry
      RMDir /r "$INSTDIR\next"
      Abort
    ${EndIf}
  ${EndIf}

  ; An AI app may still run the program as its MCP server, which it may do for days. A program that runs cannot be
  ; replaced or deleted, but it can be renamed. $6 is where the old one went.
  StrCpy $6 ""
  StrCpy $5 0
  ${If} ${FileExists} "$INSTDIR\${EXE}"
    ${DoWhile} ${FileExists} "$INSTDIR\${EXE}.old-$5"
      Delete "$INSTDIR\${EXE}.old-$5"
      ${IfNot} ${FileExists} "$INSTDIR\${EXE}.old-$5"
        ${ExitDo}
      ${EndIf}
      IntOp $5 $5 + 1
    ${Loop}
    StrCpy $6 "$INSTDIR\${EXE}.old-$5"
    StrCpy $5 0
    aside:
    ClearErrors
    Rename "$INSTDIR\${EXE}" "$6"
    ${If} ${Errors}
      ; A virus scanner may be holding the file, so try for a while.
      IntOp $5 $5 + 1
      ${If} $5 < 100
        Sleep 200
        Goto aside
      ${EndIf}
      RMDir /r "$INSTDIR\next"
      MessageBox MB_OK|MB_ICONSTOP "${NAME} could not be installed. Please run the setup again." /SD IDOK
      Abort
    ${EndIf}
  ${EndIf}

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
    ; Without the new program, the old one goes back.
    ${IfNot} ${FileExists} "$INSTDIR\${EXE}"
    ${AndIf} $6 != ""
      Rename "$6" "$INSTDIR\${EXE}"
    ${EndIf}
    MessageBox MB_OK|MB_ICONSTOP "${NAME} could not be installed completely. Please run the setup again." /SD IDOK
    Abort
  ${EndIf}
  ; Old versions go now, or, if one still runs, when the app next starts or is next installed.
  Delete "$INSTDIR\${EXE}.old-*"
  !ifdef RELEASE
    !insertmacro ElectronFiles
  !endif
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\${EXE}"

  WriteRegStr HKCU "Software\Classes\${PROGID}" "" "Infinigram diagram"
  WriteRegStr HKCU "Software\Classes\${PROGID}\DefaultIcon" "" "$INSTDIR\${EXE},0"
  WriteRegStr HKCU "Software\Classes\${PROGID}\shell\open\command" "" '"$INSTDIR\${EXE}" "%1"'
  !ifdef RELEASE
    WriteRegStr HKCU "Software\Classes\.izd" "" "${PROGID}"
  !else
    ; Only offered under "Open with": the file type stays with whoever has it.
    WriteRegStr HKCU "Software\Classes\.izd\OpenWithProgids" "${PROGID}" ""
  !endif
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
  retry:
  !insertmacro AppRunning
  ${If} $R0 = 1
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Please close ${NAME} first." /SD IDCANCEL IDRETRY retry
    Abort
  ${EndIf}

  ; AI apps may be running the program as their MCP server, and without administrator rights nothing can be left to be
  ; deleted at the next restart. So the program ends those itself: only processes of this very file, or of an old one
  ; renamed aside, that are MCP servers.
  StrCpy $1 0
  ending:
  ${If} ${FileExists} "$INSTDIR\${EXE}"
    ExecWait '"$INSTDIR\${EXE}" --stop-mcp'
  ${EndIf}
  Delete "$INSTDIR\${EXE}.old-*"
  ${IfNot} ${FileExists} "$INSTDIR\${EXE}.old-*"
    Delete "$INSTDIR\${EXE}"
  ${EndIf}
  ${If} ${FileExists} "$INSTDIR\${EXE}"
  ${OrIf} ${FileExists} "$INSTDIR\${EXE}.old-*"
    ; A process takes a moment to let go of its file.
    IntOp $1 $1 + 1
    ${If} $1 < 25
      Sleep 200
      Goto ending
    ${EndIf}
    MessageBox MB_OK|MB_ICONSTOP "Please close ${NAME} and the AI apps that use it, then remove it again." /SD IDOK
    Abort
  ${EndIf}

  ; Only what was installed, by name: the folder stays if a person keeps something else in it.
  Delete "$INSTDIR\LICENSES.txt"
  Delete "$INSTDIR\THIRD-PARTY-LICENSES.txt"
  RMDir /r "$INSTDIR\next"
  !ifdef RELEASE
    !insertmacro ElectronFiles
  !endif
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NAME}.lnk"

  DeleteRegKey HKCU "Software\Classes\${PROGID}"
  ; The .izd key may hold what others put there, such as the preview's entry under "Open with".
  !ifdef RELEASE
    ReadRegStr $0 HKCU "Software\Classes\.izd" ""
    ${If} $0 == "${PROGID}"
      DeleteRegValue HKCU "Software\Classes\.izd" ""
    ${EndIf}
  !endif
  DeleteRegValue HKCU "Software\Classes\.izd\OpenWithProgids" "${PROGID}"
  DeleteRegKey /ifempty HKCU "Software\Classes\.izd\OpenWithProgids"
  DeleteRegKey /ifempty HKCU "Software\Classes\.izd"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  DeleteRegKey HKCU "${UNKEY}"
SectionEnd
