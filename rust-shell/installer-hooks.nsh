; 2026-12-22 Batch 8: the Rust shell no longer ships the Node runtime.
; NSIS over-install (upgrade) keeps files left by the old version, so after installing remove the
; old Node leftovers from bundle-runtime. On a clean install these paths do not exist and Delete /
; RMDir simply skip them. (Keep this file ASCII-only: makensis reads hook files with the ANSI code page.)
!macro NSIS_HOOK_POSTINSTALL
  Delete "$INSTDIR\bundle-runtime\node.exe"
  Delete "$INSTDIR\bundle-runtime\shell.mjs"
  Delete "$INSTDIR\bundle-runtime\update-verify.mjs"
  RMDir /r "$INSTDIR\bundle-runtime\plugin\lib"
  Delete "$INSTDIR\bundle-runtime\plugin\bridge\server.mjs"
  Delete "$INSTDIR\bundle-runtime\plugin\bridge\svc-bridge.log"
  RMDir /r "$INSTDIR\bundle-runtime\plugin\bridge\__pycache__"
  RMDir /r "$INSTDIR\bundle-runtime\plugin\bridge\work"
  Delete "$INSTDIR\bundle-runtime\home.txt"
  ; 2026-12-23: desktop shortcut (Tauri NSIS only creates the Start Menu shortcut by default)
  CreateShortCut "$DESKTOP\XiaomanSing.lnk" "$INSTDIR\xiaoman-rust-shell.exe" "" "$INSTDIR\xiaoman-rust-shell.exe" 0
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  Delete "$DESKTOP\XiaomanSing.lnk"
!macroend
; 2026-12-24: finish page second option opens the bundled detailed manual (HTML).
; Tauri default uses the SHOWREADME slot for "create desktop shortcut"; our desktop shortcut is already created in NSIS_HOOK_POSTINSTALL below.
!macro NSIS_HOOK_PREFINISHPAGE
  !undef MUI_FINISHPAGE_SHOWREADME_TEXT
  !define MUI_FINISHPAGE_SHOWREADME_TEXT "查看详细说明书"
  !undef MUI_FINISHPAGE_SHOWREADME_FUNCTION
  !define MUI_FINISHPAGE_SHOWREADME_FUNCTION OpenBundledManual
  !define MUI_FINISHPAGE_RUN_TEXT "运行小满的歌"
  !define MUI_FINISHPAGE_TEXT "安装好了。第一次打开会自动显示新手指引，三步带你学第一首歌。"
!macroend

Function OpenBundledManual
  ExecShell "open" "$INSTDIR\bundle-runtime\docs\manual.html"
FunctionEnd
