; Claude Desktop or Claude Code may be running mcp-server.exe, and Windows does not overwrite
; a running program. It does let it be renamed, so the old one is moved aside: it runs on
; until Claude restarts, and the next install removes it.
!macro NSIS_HOOK_PREINSTALL
  Delete "$INSTDIR\mcp-server.*.old"
  Rename "$INSTDIR\mcp-server.exe" "$INSTDIR\mcp-server.${VERSION}.old"
  ClearErrors
!macroend

; Up to 0.1.1 the PDF parser was one file; it is a folder now.
!macro NSIS_HOOK_POSTINSTALL
  Delete "$INSTDIR\pdf-parser.exe"
  Delete "$INSTDIR\mcp-server.*.old"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  Delete "$INSTDIR\mcp-server.*.old"
!macroend
