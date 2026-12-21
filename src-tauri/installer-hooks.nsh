; Up to 0.1.1 the PDF parser was one file; it is a folder now.
!macro NSIS_HOOK_POSTINSTALL
  Delete "$INSTDIR\pdf-parser.exe"
!macroend
