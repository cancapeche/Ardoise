; Installateur Ardoise (NSIS 3)
; Compilation : makensis installer/ardoise.nsi   (depuis la racine du projet, après cargo build)

Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"

!define APPNAME "Ardoise"
!define APPVERSION "0.17.4"
!define EXE "ardoise.exe"
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Ardoise"
!ifndef SRC_EXE
  !define SRC_EXE "..\target\x86_64-pc-windows-gnu\release\ardoise.exe"
!endif

Name "${APPNAME}"
OutFile "..\dist\Ardoise-Setup-${APPVERSION}.exe"
; Installation pour l'utilisateur courant : pas besoin de droits administrateur.
InstallDir "$LOCALAPPDATA\Programs\${APPNAME}"
InstallDirRegKey HKCU "Software\${APPNAME}" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
BrandingText "${APPNAME} ${APPVERSION} — deck tracker local"

VIProductVersion "0.17.4.0"
VIAddVersionKey /LANG=1036 "ProductName" "${APPNAME}"
VIAddVersionKey /LANG=1036 "FileDescription" "Installation d'Ardoise"
VIAddVersionKey /LANG=1036 "FileVersion" "${APPVERSION}"
VIAddVersionKey /LANG=1036 "LegalCopyright" "Projet personnel"

!define MUI_ICON "..\assets\ardoise.ico"
!define MUI_UNICON "..\assets\ardoise.ico"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "Installation d'Ardoise"
!define MUI_WELCOMEPAGE_TEXT "Ardoise est un deck tracker Hearthstone 100 % local : il lit uniquement les journaux écrits par le jeu, sans compte ni connexion Internet.$\r$\n$\r$\nL'installation ne demande pas de droits administrateur.$\r$\n$\r$\nCliquez sur Suivant pour continuer."
!define MUI_COMPONENTSPAGE_SMALLDESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Lancer Ardoise"
!define MUI_FINISHPAGE_TEXT "Ardoise est installé.$\r$\n$\r$\nSi Hearthstone était ouvert, relancez-le une fois pour activer ses journaux."

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "French"

Section "Ardoise (requis)" SecMain
  SectionIn RO
  ; Fermer une instance en cours pour pouvoir remplacer l'exécutable
  nsExec::Exec 'taskkill /IM ${EXE} /F'
  SetOutPath "$INSTDIR"
  File "/oname=${EXE}" "${SRC_EXE}"
  File "/oname=ardoise.ico" "..\assets\ardoise.ico"
  File "/oname=LISEZMOI.md" "..\README.md"

  ; Active les journaux de Hearthstone (log.config)
  nsExec::Exec '"$INSTDIR\${EXE}" setup'

  WriteUninstaller "$INSTDIR\Desinstaller.exe"
  WriteRegStr HKCU "Software\${APPNAME}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayName" "${APPNAME}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayVersion" "${APPVERSION}"
  WriteRegStr HKCU "${UNINSTKEY}" "Publisher" "Ardoise"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayIcon" "$INSTDIR\${EXE}"
  WriteRegStr HKCU "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "UninstallString" '"$INSTDIR\Desinstaller.exe"'
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${UNINSTKEY}" "EstimatedSize" $0
SectionEnd

Section "Raccourci sur le Bureau" SecDesktop
  ; Mise à jour silencieuse (/S, lancée par Ardoise) : ne pas recréer un raccourci supprimé.
  IfSilent 0 desktop_ok
  IfFileExists "$DESKTOP\${APPNAME}.lnk" desktop_ok 0
  Return
  desktop_ok:
  CreateShortcut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\${EXE}" 0
SectionEnd

Section "Raccourci dans le menu Démarrer" SecStartMenu
  CreateDirectory "$SMPROGRAMS\${APPNAME}"
  CreateShortcut "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\${EXE}" 0
  CreateShortcut "$SMPROGRAMS\${APPNAME}\Desinstaller ${APPNAME}.lnk" "$INSTDIR\Desinstaller.exe"
SectionEnd

Section /o "Lancer Ardoise au démarrage de Windows" SecAutostart
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${APPNAME}" '"$INSTDIR\${EXE}"'
SectionEnd

; Mise à jour silencieuse : relancer Ardoise une fois l'installation terminée.
Function .onInstSuccess
  IfSilent 0 +2
  Exec '"$INSTDIR\${EXE}"'
FunctionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecMain} "Le programme Ardoise et la configuration des journaux du jeu."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "Ajoute une icône Ardoise sur le Bureau."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecStartMenu} "Ajoute Ardoise au menu Démarrer."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecAutostart} "Démarre Ardoise automatiquement à l'ouverture de la session."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  nsExec::Exec 'taskkill /IM ${EXE} /F'
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\ardoise.ico"
  Delete "$INSTDIR\LISEZMOI.md"
  Delete "$INSTDIR\Desinstaller.exe"
  RMDir "$INSTDIR"
  Delete "$DESKTOP\${APPNAME}.lnk"
  Delete "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk"
  Delete "$SMPROGRAMS\${APPNAME}\Desinstaller ${APPNAME}.lnk"
  RMDir "$SMPROGRAMS\${APPNAME}"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${APPNAME}"
  DeleteRegKey HKCU "${UNINSTKEY}"
  DeleteRegKey HKCU "Software\${APPNAME}"
  ; Les decks et l'historique (%APPDATA%\Ardoise) sont conservés.
SectionEnd
