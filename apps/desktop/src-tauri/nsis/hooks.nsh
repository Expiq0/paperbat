!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr SHCTX "Software\Classes\Paperbat.PDF" "" "Paperbat PDF Document"
  WriteRegStr SHCTX "Software\Classes\Paperbat.PDF" "FriendlyTypeName" "Paperbat PDF Document"
  WriteRegStr SHCTX "Software\Classes\Paperbat.PDF\DefaultIcon" "" "$INSTDIR\paperbat-desktop.exe,0"
  WriteRegStr SHCTX "Software\Classes\Paperbat.PDF\shell\open\command" "" '"$INSTDIR\paperbat-desktop.exe" "%1"'
  WriteRegStr SHCTX "Software\Classes\.pdf\OpenWithProgids" "Paperbat.PDF" ""
  WriteRegStr SHCTX "Software\Classes\Applications\paperbat-desktop.exe\SupportedTypes" ".pdf" ""
  WriteRegStr SHCTX "Software\Classes\Applications\paperbat-desktop.exe\shell\open\command" "" '"$INSTDIR\paperbat-desktop.exe" "%1"'
  WriteRegStr SHCTX "Software\Paperbat\Capabilities" "ApplicationName" "Paperbat"
  WriteRegStr SHCTX "Software\Paperbat\Capabilities" "ApplicationDescription" "Free offline PDF viewer and editor"
  WriteRegStr SHCTX "Software\Paperbat\Capabilities\FileAssociations" ".pdf" "Paperbat.PDF"
  WriteRegStr SHCTX "Software\RegisteredApplications" "Paperbat" "Software\Paperbat\Capabilities"
  System::Call 'shell32.dll::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegValue SHCTX "Software\RegisteredApplications" "Paperbat"
  DeleteRegKey SHCTX "Software\Paperbat"
  DeleteRegValue SHCTX "Software\Classes\.pdf\OpenWithProgids" "Paperbat.PDF"
  DeleteRegKey SHCTX "Software\Classes\Paperbat.PDF"
  DeleteRegKey SHCTX "Software\Classes\Applications\paperbat-desktop.exe"
  System::Call 'shell32.dll::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
