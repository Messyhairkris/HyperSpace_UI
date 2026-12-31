; HyperSpace starts this beside itself and asks it things, a line at a time (crates/host-desktop/src/look.rs).
; It puts calls written in AutoHotkey into AutoHotkey_H's DLL, where they run on a thread of their own, and calls
; them by their names. It is a program of its own on purpose: a call that hangs or crashes takes this down, and not
; HyperSpace with somebody's work in it.
;
;   given:  the DLL, the file with the calls, the number of the program that asks
;   says:   "ready", or "0<tab>why not"
;   hears:  name<tab>value<tab>value ...    says: "1<tab>what it gave", or "0<tab>why it gave nothing"; "2<tab>why" when
;           the calls are gone and it is of no use any more
;
; In a value a tab, a line end and a backslash are \t, \n, \r and \\. It ends when there is nothing more to hear.
#NoEnv
#NoTrayIcon
#SingleInstance Off
SetBatchLines, -1
out := FileOpen("*", "w `n", "UTF-8-RAW")
in := FileOpen(DllCall("GetStdHandle", "int", -10, "ptr"), "h `n", "UTF-8-RAW")
dll := A_Args[1]
if !DllCall("LoadLibrary", "str", dll, "ptr")
  leave("AutoHotkey's DLL does not load: " dll " (" A_LastError ")")
FileRead, calls, % "*P65001 " A_Args[2]
if ErrorLevel
  leave("the calls cannot be read")
DllCall(dll "\ahktextdll", "str", calls, "str", "", "str", "", "cdecl ptr")
begun := 0
since := A_TickCount
while (!begun && A_TickCount - since < 8000) {
  Sleep, 5
  if DllCall(dll "\ahkReady", "cdecl int")
    begun := DllCall(dll "\ahkgetvar", "str", "hsBegun", "uint", 0, "cdecl str")
}
if !begun
  leave("what stands before the first return in the file does not come to an end")
DllCall(dll "\ahkassign", "str", "hsAsker", "str", A_Args[3], "cdecl int")
awake := answer(dll, ["hsAwake"])
if (awake != "1`t1")
  leave("the calls do not answer: " SubStr(awake, 3))
say("ready")
Loop {
  line := in.ReadLine()
  if (line = "")
    break
  parts := StrSplit(RTrim(line, "`r`n"), "`t")
  say(answer(dll, parts))
}
ExitApp

answer(dll, parts) {
  name := parts[1]
  if !DllCall(dll "\ahkFindFunc", "str", name, "cdecl ptr")
    return "0`tthere is no call " name
  if (parts.Length() > 11)
    return "0`ta call takes ten values at most"
  given := []
  Loop, 10 {
    if parts.HasKey(A_Index + 1)
      given[A_Index] := plain(parts[A_Index + 1])
  }
  DllCall(dll "\ahkassign", "str", "hsTrouble", "str", "", "cdecl int")
  ; What is not given is a null, so that the call's own "b := 5" holds.
  gave := DllCall(dll "\ahkFunction", "str", name
    , kind(given, 1), value(given, 1), kind(given, 2), value(given, 2), kind(given, 3), value(given, 3)
    , kind(given, 4), value(given, 4), kind(given, 5), value(given, 5), kind(given, 6), value(given, 6)
    , kind(given, 7), value(given, 7), kind(given, 8), value(given, 8), kind(given, 9), value(given, 9)
    , kind(given, 10), value(given, 10), "cdecl str")
  gave := gave ""
  ; ExitApp in a call ends the thread they run on, and not this program.
  if !DllCall(dll "\ahkReady", "cdecl int")
    return "2`t" name " ended AutoHotkey"
  trouble := DllCall(dll "\ahkgetvar", "str", "hsTrouble", "uint", 0, "cdecl str")
  return trouble != "" ? "0`t" escaped(trouble) : "1`t" escaped(gave)
}

kind(given, n) {
  return given.HasKey(n) ? "str" : "ptr"
}

value(given, n) {
  return given.HasKey(n) ? given[n] : 0
}

plain(text) {
  text := StrReplace(text, "\\", Chr(1))
  text := StrReplace(text, "\t", "`t")
  text := StrReplace(text, "\n", "`n")
  text := StrReplace(text, "\r", "`r")
  return StrReplace(text, Chr(1), "\")
}

escaped(text) {
  text := StrReplace(text, "\", "\\")
  text := StrReplace(text, "`t", "\t")
  text := StrReplace(text, "`n", "\n")
  return StrReplace(text, "`r", "\r")
}

say(line) {
  global out
  out.WriteLine(line)
  out.Read(0)
}

leave(why) {
  say("0`t" why)
  ExitApp
}
