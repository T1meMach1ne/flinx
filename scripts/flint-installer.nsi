Unicode True
!include "MUI2.nsh"

!ifndef PRODUCT_VERSION
  !define PRODUCT_VERSION "0.3.0"
!endif
!ifndef EXE_SOURCE
  !define EXE_SOURCE "..\target\release\flint.exe"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "..\target\release\bundle\nsis\Flint-v0.3.0-x64-setup.exe"
!endif

Name "Flint ${PRODUCT_VERSION}"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\Flint"
InstallDirRegKey HKCU "Software\Flint" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ABORTWARNING
!define MUI_ICON "..\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\src-tauri\icons\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\flint.exe"
!define MUI_FINISHPAGE_RUN_TEXT "立即启动 Flint"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"

Section "Flint 核心程序" SecMain
  SectionIn RO
  ; Gracefully terminate running Flint and wait for file handle release
  nsExec::ExecToStack 'taskkill /F /IM flint.exe'
  Sleep 500

  SetOutPath "$INSTDIR"
  File "${EXE_SOURCE}"
  File "..\README.md"
  File "..\CHANGELOG.md"

  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ; Start Menu & Desktop Shortcuts
  CreateDirectory "$SMPROGRAMS\Flint"
  CreateShortcut "$SMPROGRAMS\Flint\Flint.lnk" "$INSTDIR\flint.exe"
  CreateShortcut "$SMPROGRAMS\Flint\卸载 Flint.lnk" "$INSTDIR\Uninstall.exe"
  CreateShortcut "$DESKTOP\Flint.lnk" "$INSTDIR\flint.exe"

  ; Windows Add/Remove Programs Registration
  WriteRegStr HKCU "Software\Flint" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Flint" "DisplayName" "Flint"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Flint" "DisplayVersion" "${PRODUCT_VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Flint" "Publisher" "Flint Contributors"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Flint" "DisplayIcon" "$INSTDIR\flint.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Flint" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Flint" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Flint" "NoRepair" 1
SectionEnd

Section "Uninstall"
  nsExec::ExecToStack 'taskkill /F /IM flint.exe'
  Sleep 500

  Delete "$INSTDIR\flint.exe"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\CHANGELOG.md"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$DESKTOP\Flint.lnk"
  Delete "$SMPROGRAMS\Flint\Flint.lnk"
  Delete "$SMPROGRAMS\Flint\卸载 Flint.lnk"
  RMDir "$SMPROGRAMS\Flint"

  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Flint"
  DeleteRegKey HKCU "Software\Flint"
SectionEnd
