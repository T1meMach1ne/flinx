Unicode True
!include "MUI2.nsh"

!ifndef PRODUCT_VERSION
  !define PRODUCT_VERSION "0.4.0"
!endif
!ifndef EXE_SOURCE
  !define EXE_SOURCE "..\target\release\flinx.exe"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "..\target\release\bundle\nsis\Flinx-v0.4.0-x64-setup.exe"
!endif

Name "Flinx ${PRODUCT_VERSION}"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\Flinx"
InstallDirRegKey HKCU "Software\Flinx" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ABORTWARNING
!define MUI_ICON "..\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\src-tauri\icons\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\flinx.exe"
!define MUI_FINISHPAGE_RUN_TEXT "立即启动 Flinx"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"

Section "Flinx 核心程序" SecMain
  SectionIn RO
  ; Gracefully terminate running Flinx and wait for file handle release
  nsExec::ExecToStack 'taskkill /F /IM flinx.exe'
  Sleep 500

  SetOutPath "$INSTDIR"
  File "${EXE_SOURCE}"
  File "..\README.md"
  File "..\CHANGELOG.md"

  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ; Start Menu & Desktop Shortcuts
  CreateDirectory "$SMPROGRAMS\Flinx"
  CreateShortcut "$SMPROGRAMS\Flinx\Flinx.lnk" "$INSTDIR\flinx.exe"
  CreateShortcut "$SMPROGRAMS\Flinx\卸载 Flinx.lnk" "$INSTDIR\Uninstall.exe"
  CreateShortcut "$DESKTOP\Flinx.lnk" "$INSTDIR\flinx.exe"

  ; Windows Add/Remove Programs Registration
  WriteRegStr HKCU "Software\Flinx" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Flinx" "DisplayName" "Flinx"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Flinx" "DisplayVersion" "${PRODUCT_VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Flinx" "Publisher" "Flinx Contributors"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Flinx" "DisplayIcon" "$INSTDIR\flinx.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Flinx" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Flinx" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Flinx" "NoRepair" 1
SectionEnd

Section "Uninstall"
  nsExec::ExecToStack 'taskkill /F /IM flinx.exe'
  Sleep 500

  Delete "$INSTDIR\flinx.exe"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\CHANGELOG.md"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$DESKTOP\Flinx.lnk"
  Delete "$SMPROGRAMS\Flinx\Flinx.lnk"
  Delete "$SMPROGRAMS\Flinx\卸载 Flinx.lnk"
  RMDir "$SMPROGRAMS\Flinx"

  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Flinx"
  DeleteRegKey HKCU "Software\Flinx"
SectionEnd
