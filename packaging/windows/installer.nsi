; Installer of the gitvmf desktop application and command line tool.
; It installs for the current user only, so no administrator rights are
; needed and updates can replace the programs.
;
; makensis /DVERSION=1.2.3 /DSOURCE=<folder with the programs> [/DOUTPUT=<setup.exe>] installer.nsi

Unicode true
!include "MUI2.nsh"

!ifndef VERSION
  !error "Pass the version with /DVERSION=x.y.z"
!endif
!ifndef SOURCE
  !error "Pass the folder with the programs with /DSOURCE=<folder>"
!endif
!ifndef OUTPUT
  !define OUTPUT "gitvmf-gui-setup.exe"
!endif

!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\gitvmf"

Name "gitvmf"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\gitvmf"
InstallDirRegKey HKCU "Software\gitvmf" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "gitvmf"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "gitvmf setup"

!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\gitvmf-gui.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "gitvmf"
  SetOutPath "$INSTDIR"
  File "${SOURCE}\gitvmf-gui.exe"
  File "${SOURCE}\gitvmf.exe"
  File "${SOURCE}\README.md"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\gitvmf.lnk" "$INSTDIR\gitvmf-gui.exe"
  WriteRegStr HKCU "Software\gitvmf" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "gitvmf"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\gitvmf-gui.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\gitvmf-gui.exe"
  Delete "$INSTDIR\gitvmf-gui.exe.old"
  Delete "$INSTDIR\gitvmf.exe"
  Delete "$INSTDIR\gitvmf.exe.old"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\gitvmf.lnk"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "Software\gitvmf"
SectionEnd
