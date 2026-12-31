; Windows: taking those of other programs in hand. Nothing here presses a key or clicks in one, and none is closed by
; force. Each does it to the first that fits, the one lying highest, and gives 1 when it is so afterwards. It finds
; them as look.ahk does, which stands before this.

windowToFront(window) {
  id := hsWindows(window)[1]
  if !id
    return 0
  SetWinDelay, -1
  WinGet, how, MinMax, ahk_id %id%
  if (how = -1)
    WinRestore, ahk_id %id%
  WinActivate, ahk_id %id%
  WinWaitActive, ahk_id %id%,, 1
  return ErrorLevel ? 0 : 1
}

; To a part of a screen: left, right, top, bottom, top left, top right, bottom left, bottom right, or whole.
windowSnap(window, where, screen := 1) {
  static parts := {"left": [0, 0, 1, 2], "right": [1, 0, 1, 2], "top": [0, 0, 2, 1], "bottom": [0, 1, 2, 1]
    , "top left": [0, 0, 1, 1], "top right": [1, 0, 1, 1], "bottom left": [0, 1, 1, 1], "bottom right": [1, 1, 1, 1], "whole": [0, 0, 2, 2]}
  StringLower, where, where
  where := Trim(RegExReplace(where, "\s+(half|quarter)$"))
  if !parts.HasKey(where)
    throw Exception("""" where """ is no part of a screen", -1, "left, right, top, bottom, top left, top right, bottom left, bottom right or whole")
  SysGet, screens, MonitorCount
  if !(screen ~= "^\d+$") || (screen < 1) || (screen > screens)
    throw Exception("there is no screen " screen, -1, screens = 1 ? "there is one" : "there are " screens)
  id := hsWindows(window)[1]
  if !id
    return 0
  SysGet, area, MonitorWorkArea, %screen%
  part := parts[where], w := (areaRight - areaLeft) / 2, h := (areaBottom - areaTop) / 2
  x := areaLeft + part[1] * w, y := areaTop + part[2] * h
  return hsPut(id, x, y, part[3] * w, part[4] * h, true)
}

; To a place in points of the screen, and with a size. What is left empty stays as it is.
windowMove(window, left, top, width := "", height := "") {
  for i, n in [left, top, width, height] {
    if (n != "") && !(n ~= "^\s*-?\d+(\.\d+)?\s*$")
      throw Exception("""" n """ is no number", -1)
  }
  id := hsWindows(window)[1]
  if !id
    return 0
  hsLoose(id)
  WinGetPos, x, y, w, h, ahk_id %id%
  return hsPut(id, left = "" ? x : left, top = "" ? y : top, width = "" ? w : width, height = "" ? h : height, false)
}

windowMinimize(window) {
  id := hsWindows(window)[1]
  if !id
    return 0
  SetWinDelay, -1
  WinMinimize, ahk_id %id%
  Loop, 20 {
    WinGet, how, MinMax, ahk_id %id%
    if (how = -1)
      return 1
    Sleep, 10
  }
  return 0
}

; It lies over all others until this is taken back.
windowOnTop(window, on := 1) {
  id := hsWindows(window)[1]
  if !id
    return 0
  on := (on = "" || on = "0" || on = "false" || on = "no" || on = "off") ? 0 : 1
  WinSet, AlwaysOnTop, % on ? "On" : "Off", ahk_id %id%
  WinGet, style, ExStyle, ahk_id %id%
  return ((style & 0x8) ? 1 : 0) = on ? 1 : 0
}

; As its own cross does: a program that wants to ask first can.
windowClose(window) {
  id := hsWindows(window)[1]
  if !id
    return 0
  WinClose, ahk_id %id%,, 1
  return WinExist("ahk_id " id) ? 0 : 1
}

; Neither small nor filling the screen: only then has it a place.
hsLoose(id) {
  SetWinDelay, -1
  WinGet, how, MinMax, ahk_id %id%
  if (how != 0)
    WinRestore, ahk_id %id%
}

; Puts it there. Windows draws a border around most that nobody sees: with "seen" what is seen fills the place.
hsPut(id, x, y, w, h, seen) {
  hsLoose(id)
  Loop, 2 {
    dx := 0, dy := 0, dw := 0, dh := 0
    WinGetPos, wx, wy, ww, wh, ahk_id %id%
    if seen {
      VarSetCapacity(box, 16, 0)
      if !DllCall("dwmapi\DwmGetWindowAttribute", "ptr", id, "uint", 9, "ptr", &box, "uint", 16) {
        dx := NumGet(box, 0, "int") - wx, dy := NumGet(box, 4, "int") - wy
        dw := ww - (NumGet(box, 8, "int") - NumGet(box, 0, "int")), dh := wh - (NumGet(box, 12, "int") - NumGet(box, 4, "int"))
      }
    }
    ; Once more, for on another screen its border and its letters may be of another size.
    WinMove, ahk_id %id%,, % Round(x) - dx, % Round(y) - dy, % Round(w) + dw, % Round(h) + dh
  }
  WinGetPos, nx, ny,,, ahk_id %id%
  return Abs(nx + dx - x) < 2 && Abs(ny + dy - y) < 2 ? 1 : 0
}
