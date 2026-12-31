; Перед удалением программы вернуть Windows её Проводник и Диспетчер: иначе
; папки остались бы без программы. При обновлении замена остаётся.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --step-back'
  ${EndIf}
!macroend
