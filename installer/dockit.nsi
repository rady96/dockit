; Built by installer/build.ps1. Installs for the current user, so it needs no administrator rights.
Unicode true
!include MUI2.nsh
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Dockit"

!define WEBVIEW "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

Name "Dockit"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\Dockit"
InstallDirRegKey HKCU "${KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ManifestDPIAware true
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Dockit"
VIAddVersionKey "FileDescription" "Dockit setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" ""

!define MUI_ICON "dockit.ico"
!define MUI_UNICON "dockit.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\dockit.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open Dockit"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Windows does not let a running program be replaced, so removing it shows whether it runs.
!macro ClearOld
  retry:
  ClearErrors
  Delete "$INSTDIR\dockit.exe"
  IfErrors 0 closed
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Dockit is still open. Close it, then try again." /SD IDCANCEL IDRETRY retry
    SetErrorLevel 2
    Quit
  closed:
  ClearErrors
  Delete "$INSTDIR\adb.exe"
  IfErrors 0 adb_gone
    ; adb keeps a helper running in the background. Other tools start their own again when needed.
    nsExec::Exec '"$INSTDIR\adb.exe" kill-server'
    Pop $0
    Sleep 1000
    Delete "$INSTDIR\adb.exe"
  adb_gone:
  Delete "$INSTDIR\AdbWinApi.dll"
  Delete "$INSTDIR\AdbWinUsbApi.dll"
!macroend

Section
  !insertmacro ClearOld
  SetOutPath "$INSTDIR"
  ClearErrors
  File "${EXE}"
  File "${ADB}\adb.exe"
  File "${ADB}\AdbWinApi.dll"
  File "${ADB}\AdbWinUsbApi.dll"
  File "/oname=adb-NOTICE.txt" "${ADB}\NOTICE.txt"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  IfErrors 0 +4
    MessageBox MB_OK|MB_ICONSTOP "Dockit could not be copied to $INSTDIR" /SD IDOK
    SetErrorLevel 2
    Quit
  CreateShortcut "$SMPROGRAMS\Dockit.lnk" "$INSTDIR\dockit.exe"
  WriteRegStr HKCU "${KEY}" "DisplayName" "Dockit"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\dockit.exe"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
  SectionGetSize 0 $0
  WriteRegDWORD HKCU "${KEY}" "EstimatedSize" $0

  ; Windows 11 and updated Windows 10 have WebView2. Without it the window cannot open.
  ReadRegStr $0 HKLM "${WEBVIEW}" "pv"
  ReadRegStr $1 HKCU "${WEBVIEW}" "pv"
  StrCmp "$0$1" "" 0 has_webview
    MessageBox MB_YESNO|MB_ICONEXCLAMATION "Dockit needs Microsoft Edge WebView2, which this PC does not have. Open Microsoft's download page?" /SD IDNO IDNO has_webview
    ExecShell "open" "https://developer.microsoft.com/microsoft-edge/webview2/"
  has_webview:
SectionEnd

; Names every file, so nothing else in the folder is lost. Backups are never touched.
Section "Uninstall"
  !insertmacro ClearOld
  Delete "$INSTDIR\adb-NOTICE.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Dockit.lnk"
  Delete "$APPDATA\Dockit\backup-folder.txt"
  RMDir "$APPDATA\Dockit"
  ; Only the window's own browser cache is in here.
  RMDir /r "$LOCALAPPDATA\app.dockit.desktop"
  DeleteRegKey HKCU "${KEY}"
SectionEnd
