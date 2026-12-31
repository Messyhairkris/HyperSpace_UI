; Look: what is open on this computer. These calls only look. Nothing here presses a key, clicks, or changes a window.
;
; A program is meant by its file (notepad.exe, or just notepad). A window is meant by a part of its title, whatever
; its capitals; by its program (notepad.exe); or as AutoHotkey says it (ahk_class Notepad, ahk_exe notepad.exe).
; Windows of the program that asks are left out: a card about Notepad is not Notepad.
return

isRunning(program) {
  SplitPath, program, name
  if (name = "")
    return 0
  Process, Exist, % name ~= "^\d+$" ? name ".exe" : name
  if (!ErrorLevel && !InStr(name, "."))
    Process, Exist, %name%.exe
  return ErrorLevel ? 1 : 0
}

windowOpen(window) {
  return hsWindows(window).Length() ? 1 : 0
}

windowInFront(window) {
  front := WinExist("A")
  for i, id in hsWindows(window) {
    if (id = front)
      return 1
  }
  return 0
}

; The title of that window; without one, of the window in front.
windowTitle(window := "") {
  id := window = "" ? WinExist("A") : hsWindows(window)[1]
  if !id
    return ""
  WinGetTitle, title, ahk_id %id%
  return title
}

; Where it is and how large: left,top,width,height, as WinGetPos says it. Nothing while it is minimized.
windowPlace(window) {
  id := hsWindows(window)[1]
  if !id
    return ""
  WinGet, how, MinMax, ahk_id %id%
  if (how = -1)
    return ""
  WinGetPos, x, y, w, h, ahk_id %id%
  return x "," y "," w "," h
}

hsWindows(window) {
  global hsAsker
  found := []
  window := Trim(window)
  if (window = "")
    return found
  if (window ~= "i)^ahk_") {
    SetTitleMatchMode, 2
    means := window
  } else if (window ~= "i)^[^\\/:*?""<>|]+\.exe$") {
    SetTitleMatchMode, 2
    means := "ahk_exe " window
  } else {
    SetTitleMatchMode, RegEx
    means := "i)\Q" StrReplace(window, "\E", "\E\\E\Q") "\E"
  }
  DetectHiddenWindows, Off
  WinGet, all, List, %means%
  Loop, %all% {
    id := all%A_Index%
    WinGet, whose, PID, ahk_id %id%
    WinGetTitle, title, ahk_id %id%
    WinGetClass, class, ahk_id %id%
    ; The desktop is a window called "Program Manager", and is always there.
    if (whose != hsAsker && title != "" && class != "Progman")
      found.Push(id)
  }
  return found
}
