!macro NSIS_HOOK_POSTINSTALL
  ; Make mpv runtime DLLs available next to Nira.exe for the Windows loader.
  CopyFiles /SILENT "$INSTDIR\resources\*.dll" "$INSTDIR\"
!macroend
