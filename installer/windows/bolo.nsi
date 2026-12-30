; Bolo's installer for Windows. Only for this user: no administrator.
Unicode true
!include "MUI2.nsh"
!include "x64.nsh"
!include "WinVer.nsh"
!include "LogicLib.nsh"

!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\Bolo"
!define ROOT "..\.."

Name "Bolo"
OutFile "${ROOT}\target\installer\Bolo-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Bolo"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ManifestDPIAware true
BrandingText "Bolo ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Bolo"
VIAddVersionKey "FileDescription" "Bolo installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "MIT License"

!define MUI_ICON "${ROOT}\assets\bolo.ico"
!define MUI_UNICON "${ROOT}\assets\bolo.ico"
!define MUI_WELCOMEPAGE_TITLE "Install Bolo"
!define MUI_WELCOMEPAGE_TEXT "Click a text field, hold Ctrl + Win and speak Bangla. It is written there while you speak.$\r$\n$\r$\nEverything happens on this computer: no internet and no account. Bolo is a small icon near the clock and starts with Windows; you can switch that off in its menu."
!define MUI_FINISHPAGE_RUN "$INSTDIR\bolo.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Start Bolo"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Ask a running Bolo to close, and wait for it.
!macro CloseBolo un
Function ${un}CloseBolo
  StrCpy $1 0
  ${Do}
    FindWindow $0 "BoloWindow"
    ${If} $0 = 0
      ${ExitDo}
    ${EndIf}
    SendMessage $0 ${WM_CLOSE} 0 0 /TIMEOUT=2000
    IntOp $1 $1 + 1
    ${If} $1 > 20
      MessageBox MB_OK|MB_ICONEXCLAMATION "Quit Bolo from its icon near the clock, then try again." /SD IDOK
      Abort
    ${EndIf}
    Sleep 250
  ${Loop}
  Sleep 500
FunctionEnd
!macroend
!insertmacro CloseBolo ""
!insertmacro CloseBolo "un."

Function .onInit
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_OK|MB_ICONSTOP "Bolo needs 64-bit Windows 10 or 11." /SD IDOK
    Abort
  ${EndIf}
FunctionEnd

Section "Bolo"
  Call CloseBolo
  SetOutPath "$INSTDIR"
  File "${ROOT}\target\x86_64-pc-windows-gnu\release\bolo.exe"
  File "${ROOT}\vendor\windows\onnxruntime.dll"
  File "${ROOT}\vendor\windows\sherpa-onnx-c-api.dll"
  File "${ROOT}\LICENSE"
  File "${ROOT}\THIRD-PARTY-NOTICES.md"
  SetOutPath "$INSTDIR\model"
  File "${ROOT}\vendor\model\encoder.onnx"
  File "${ROOT}\vendor\model\decoder.onnx"
  File "${ROOT}\vendor\model\joiner.onnx"
  File "${ROOT}\vendor\model\tokens.txt"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Bolo.lnk" "$INSTDIR\bolo.exe"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "Bolo"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\bolo.exe"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  Call un.CloseBolo
  Delete "$INSTDIR\bolo.exe"
  Delete "$INSTDIR\onnxruntime.dll"
  Delete "$INSTDIR\sherpa-onnx-c-api.dll"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD-PARTY-NOTICES.md"
  Delete "$INSTDIR\model\encoder.onnx"
  Delete "$INSTDIR\model\decoder.onnx"
  Delete "$INSTDIR\model\joiner.onnx"
  Delete "$INSTDIR\model\tokens.txt"
  RMDir "$INSTDIR\model"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Bolo.lnk"
  Delete "$APPDATA\Bolo\settings.txt"
  RMDir "$APPDATA\Bolo"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Bolo"
  DeleteRegKey HKCU "${UNINSTALL}"
SectionEnd
