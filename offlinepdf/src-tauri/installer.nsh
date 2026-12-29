; Offers OfflinePDF under "Open with" for PDF files. The program that opens PDF files by default stays as it is.
!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr SHCTX "Software\Classes\OfflinePDF.Document" "" "PDF document"
  WriteRegStr SHCTX "Software\Classes\OfflinePDF.Document\DefaultIcon" "" "$INSTDIR\offlinepdf.exe,0"
  WriteRegStr SHCTX "Software\Classes\OfflinePDF.Document\shell\open\command" "" '"$INSTDIR\offlinepdf.exe" "%1"'
  WriteRegStr SHCTX "Software\Classes\.pdf\OpenWithProgids" "OfflinePDF.Document" ""
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, i 0, i 0)'
!macroend
!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegKey SHCTX "Software\Classes\OfflinePDF.Document"
  DeleteRegValue SHCTX "Software\Classes\.pdf\OpenWithProgids" "OfflinePDF.Document"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, i 0, i 0)'
!macroend
