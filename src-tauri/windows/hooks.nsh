!macro NSIS_HOOK_POSTINSTALL
  ; On *-windows-gnullvm / *-windows-gnu targets, webview2-com-sys links dynamically
  ; against WebView2Loader.dll, which tauri-bundler 2.x omits from installer.nsi.
  File /nonfatal "/oname=WebView2Loader.dll" "..\..\WebView2Loader.dll"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  Delete "$INSTDIR\WebView2Loader.dll"
!macroend
