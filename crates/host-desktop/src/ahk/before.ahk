; Before every set of calls: they wait to be called, and a call that goes wrong says why instead of opening a box.
; What stands at their beginning, up to a "return", is done as a subroutine, so that it is known when that is over.
#NoEnv
#NoTrayIcon
#Persistent
SetBatchLines, -1
OnError("hsWentWrong")
gosub hsCalls
hsBegun := 1
return

; The first call of all, made before anybody asks: what Windows has to fetch for one is there afterwards.
hsAwake() {
  return 1
}

hsWentWrong(e) {
  global hsTrouble
  hsTrouble := IsObject(e) ? e.Message (e.Extra != "" ? ": " e.Extra : "") : e
  if (hsTrouble = "")
    hsTrouble := "it went wrong, and says nothing about it"
  return true
}

hsCalls:
