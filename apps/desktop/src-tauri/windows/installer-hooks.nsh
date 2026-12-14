; ByteCraft NSIS hooks. The installer downloads the pinned PDF, audio and
; video engines from their publishers and verifies each archive's SHA-256
; checksum before use, so new users need no separate setup step.

!macro NSIS_HOOK_POSTINSTALL
  Push $0
  Push $1
  ; Prefer 64-bit PowerShell when the installer itself runs as a 32-bit process.
  StrCpy $1 "$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe"
  ${IfNot} ${FileExists} "$1"
    StrCpy $1 "$SYSDIR\WindowsPowerShell\v1.0\powershell.exe"
  ${EndIf}
  DetailPrint "Downloading the PDF, audio and video engines. This can take a few minutes."
  nsExec::ExecToLog '"$1" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$INSTDIR\setup-windows-engines.ps1"'
  Pop $0
  ${If} $0 != 0
    DetailPrint "Engine setup did not complete ($0)."
    ${IfNot} ${Silent}
      MessageBox MB_ICONEXCLAMATION|MB_OK "ByteCraft is installed, but some PDF, audio and video engines could not be downloaded.$\r$\n$\r$\nConnect to the internet and run this installer again to finish setup. Tools that are already set up keep working."
    ${EndIf}
  ${EndIf}
  Pop $1
  Pop $0
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Remove downloaded engines only when the user asked to delete app data,
  ; and never during an update.
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    RmDir /r "$LOCALAPPDATA\ByteCraft\beta-engines"
    Delete "$LOCALAPPDATA\ByteCraft\engine-setup.log"
    RmDir "$LOCALAPPDATA\ByteCraft"
  ${EndIf}
!macroend
