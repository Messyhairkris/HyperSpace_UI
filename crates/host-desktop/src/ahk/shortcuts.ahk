; Shortcuts: which are pressed while any program is in front. Windows is asked for each by its name, and tells of
; those and of nothing else. No key is watched, so what somebody types is never seen here.
hsOut := FileOpen("*", "w `n", "UTF-8-RAW")
hsNames := {}
hsCount := 0
OnMessage(0x312, "hsPressed")
return

; Gives nothing, or why it cannot be had. mods: 1 Alt, 2 Ctrl, 4 Shift, 8 Win.
hsHear(name, mods, key) {
  global hsNames, hsCount
  code := GetKeyVK(key)
  if !code
    return "this keyboard has no such key"
  hsCount += 1
  ; 0x4000: once, however long it is held.
  if !DllCall("RegisterHotKey", "ptr", A_ScriptHwnd, "int", hsCount, "uint", mods | 0x4000, "uint", code)
    return A_LastError = 1409 ? "Windows or another program has it already" : "Windows does not give it (" A_LastError ")"
  hsNames[hsCount] := name
  return ""
}

hsForget() {
  global hsNames
  for id in hsNames
    DllCall("UnregisterHotKey", "ptr", A_ScriptHwnd, "int", id)
  hsNames := {}
}

hsPressed(id) {
  global hsNames, hsOut
  if !hsNames.HasKey(id)
    return
  hsOut.WriteLine("3`t" hsNames[id])
  hsOut.Read(0)
}

; For the tests, which press no keys: Windows' word that a shortcut was pressed, without anybody pressing it.
hsAsIf(name) {
  global hsNames
  for id, is in hsNames {
    if (is = name)
      DllCall("PostMessage", "ptr", A_ScriptHwnd, "uint", 0x312, "ptr", id, "ptr", 0)
  }
}
