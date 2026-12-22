; Ajouts de LiveSetup a l'installateur de Tauri. Codes de sortie : voir `installer_call`
; (crates\livesetup-ui\src\space.rs).
;
; Deja gere par le modele : raccourci Bureau cree ou mis a jour (jamais en double), retire a la
; desinstallation s'il pointe bien vers ce LiveSetup, demarrage avec Windows retire.

Var DaemonWasOn

!macro LiveSetupCall FLAG
  ${If} ${FileExists} "$INSTDIR\LiveSetup.exe"
    ${Do}
      ClearErrors
      ExecWait '"$INSTDIR\LiveSetup.exe" ${FLAG}' $0
      ${If} ${Errors}
        StrCpy $0 1
      ${EndIf}
      ${If} $0 = 3
        StrCpy $DaemonWasOn 1
        StrCpy $0 0
      ${EndIf}
      ${If} $0 = 0
        ${ExitDo}
      ${ElseIf} $0 = 2
        StrCpy $1 "Le multistream de LiveSetup est en cours. Arrête-le dans LiveSetup, puis réessaie."
      ${ElseIf} $0 = 4
        StrCpy $1 "OBS est ouvert. Ferme-le pour effacer les données de LiveSetup, puis réessaie."
      ${Else}
        StrCpy $1 "LiveSetup n'a pas pu terminer. Ferme OBS et LiveSetup, puis réessaie."
      ${EndIf}
      ${If} ${Cmd} `MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$1" /SD IDCANCEL IDCANCEL`
        SetErrorLevel 2
        Abort "$1"
      ${EndIf}
    ${Loop}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  ; Dossier de données choisi à la main : « Réinitialiser LiveSetup » y effacerait le programme.
  ${If} $INSTDIR == "$LOCALAPPDATA\LiveSetup"
  ${OrIf} $INSTDIR == "$APPDATA\LiveSetup"
    StrCpy $INSTDIR "$LOCALAPPDATA\Programs\LiveSetup"
    SetOutPath $INSTDIR
  ${EndIf}
  !insertmacro LiveSetupCall "--fermer-arriere-plan"
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} $DaemonWasOn = 1
    nsis_tauri_utils::RunAsUser "$INSTDIR\livesetup-daemon.exe" ""
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
    !insertmacro LiveSetupCall "--effacer-donnees"
  ${Else}
    !insertmacro LiveSetupCall "--fermer-arriere-plan"
  ${EndIf}
!macroend