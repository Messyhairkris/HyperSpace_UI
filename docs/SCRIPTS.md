# Scripts

Most of what a card does can be said with rules, picked from a list. A script says the rest, in a language close to
HyperTalk's. Everything has one place for it: an object, a group, a card, a background, the whole stack. This page is
what the language has today; `File > Open an example` has whole apps written in it.

```
on mouseUp
  global tries
  add 1 to tries
  put "Try " & tries into field "Score"
  if tries > 3 then
    hide image "Lamp"
  else
    wait 1 seconds
    show image "Lamp"
  end if
end mouseUp
```

A script is made of handlers, `on` a message to `end`. A message goes to the object it is about, then to what that is
in, the card, its background and the stack, until a handler takes it; `pass mouseUp` lets it go on. So a card can hear
the clicks of everything on it: `the target` is the name of what was clicked, as in `if the target is button "Plus"` and
`hide the target`.

| Message | When |
|---|---|
| `mouseDown`, `mouseUp` | something is pressed, and let go |
| `change` | somebody types, ticks, slides or chooses |
| `keyDown key`, `keyUp key` | a key: `Space`, `Left`, `A` |
| `shortcut which` | a shortcut that a rule names is pressed, in any program: `Ctrl+Alt+H` |
| `openCard`, `closeCard` | a card is come to, and left |
| `openWindow`, `closeWindow` | a window opens, and closes |
| `startUp` | the program starts, and the first time you try the stack with Ctrl+E |
| `tick dt` | about sixty times a second, with the seconds gone by, for things that move |
| `programSaid name, line`, `programDone name, all` | a program of the stack's says something; it has ended |
| `dataChanged`, `error` | a data source has news; something went wrong (`the errorMessage`) |

A name of your own works too: write `on drawBoard` in the card, and `drawBoard` on a line by itself runs it.
It can take values (`on move thing, far`) and give one back with `return`. One that does is a function of your own, to be
used inside any value of a script or a rule, with parentheses: `put clockTime(left) into field "Clock"`.

```
on clockTime left
  put left mod 60 into s
  if s < 10 then put "0" before s
  return trunc(left / 60) & ":" & s
end clockTime
```

A formula of an object cannot call one, and one that waits cannot be a part of a value.

## Remembering

`put 3 into x` keeps something until the handler ends. A **global** stays while the app runs, and every handler that uses
it says so: `global score`. Above the handlers of a script it counts for all of them. Give globals their first value in
the stack's `on startUp`. What has to be there tomorrow belongs in the stack's database, below.

## Things on the card

`field "Name"` is what is typed there, `slider "Tip"` its value, `checkbox "Gift"` true or false, `dropdown "Kind"` the words
chosen. Any object can be called `object "Name"` or, after *of*, by its name alone. A name can be worked out:
`button ("Card " & i)`. Only what is on the card shown can be reached: keep what other cards need in globals, and set a
card up in its `on openCard`.

| | |
|---|---|
| `set the text of button "Go" to "Stop"` | its words, wherever a control keeps them |
| `set the fill of button "Go" to "#1b2a5c"` | also `stroke`, `textColor`, `fontSize`, `opacity`; colours also by name: red, navy, gold |
| `set the font of text "Title" to "Georgia"` | also `fontWeight` (400, 700, `"Semibold"`), `bold`, `italic`, `underline` (true or false) |
| `set the x of me to the x of me + 10` | also `y`, `width`, `height`, `rotation`. A card begins at 0, 0, its top left; `y` grows downwards, and an object's `x` and `y` are its own top left |
| `show`, `hide`, `set the enabled of … to false` | seen or not, usable or not |
| `set the items of list "Repairs" to lines` | one a line; `the selectedLine of list "Repairs"` counts from 1, 0 is none; `the selectedText` |

## Values

| | |
|---|---|
| `+ - * / ^`, `7 div 2`, `7 mod 2` | a field with nothing in it counts as 0 |
| `"a" & "b"`, `"a" && "b"` | joined, and joined with a space |
| `=`, `is`, `is not`, `<`, `>=`, `and`, `or`, `not` | capitals do not matter |
| `contains`, `is in`, `is a number`, `is empty` | and each with `not` |
| `random(6)` or `the random of 6` | a whole number from 1 to 6 |
| `round(x, 2)`, `floor`, `ceil`, `trunc`, `abs`, `sqrt`, `sin`, `cos` | |
| `fixed(2.5, 2)` | `2.50`, for money |
| `min(3, 8)`, `max`, `sum`, `avg`, `if(test, this, that)` | |
| `length`, `upper`, `lower`, `trim`, `offset("b", "abc")`, `replace(text, old, new)`, `charToNum`, `numToChar` | |
| `the leftKey`, `mouseH`, `mouseV`, `the seconds`, `the ticks` | for games and clocks |

A text can be taken apart by `char`, `word`, `item` (between commas) and `line`: `item 2 of x`, `line 1 to 3 of x`,
`the number of items in x`. One can be put into (`put "x" into item 3 of board`) and taken out (`delete item 3 of board`).

## Doing

`if … then … else if … else … end if`; `repeat with i = 1 to 9`, `repeat 3`, `repeat while`, `repeat until`, `exit repeat`,
`next repeat`; `wait 1 seconds`; `wait until score > 9`; `go to card "Map"`, `go to the next card`; `answer "Well done"`; `play "Chime"`;
`send "Story over" to everyone`, `send "drawBoard" to card`, `send … to button "Go"`.

## Asking the person

`ask "What is your name?"` shows a box to type in, and the script waits; then `it` is what was typed. `ask "How many?" with 1`
has something in the box already. After *Cancel* the rest of the script is not done.

`answer "Throw it away?" with "Yes" or "No"` waits for a choice in the same way: `if it is "Yes" then …`. A plain
`answer "Well done"` only says something, and the script goes on. Leaving the card takes a question back. While a
stack is edited nobody is asked: `it` is what stands in the box, or the first choice.

In a rule it is the block *Ask for a line of text*, which puts the answer into an object; after it `= the result` is the
answer too.

## Programs

A stack that works with this computer can start the programs of its connections (File > Connections, or + Connection in the logic panel), by name.

| | |
|---|---|
| `run program "Backup"` | starts it and waits for its end; then `it` is what it said |
| `start program "Player"` | starts it and goes on at once |
| `send "pause" to program "Player"` | tells it a line, as if it were typed |
| `stop program "Player"` | ends it, and what it has started |

The first time, the person is asked whether it may start, and the script waits as it does for the program. If it fails, or
the person does not allow it, the rest is not done and `error` is sent. The card hears what a program says while it
runs: `on programSaid name, line`.

### Other programs and their windows

In the same kind of stack a script, a rule's *only if* and a value that begins with `=` can ask Windows. It is done by AutoHotkey,
which has to be on the computer (see the README).

| | |
|---|---|
| `isRunning("notepad.exe")` | whether that program runs; `isRunning("Player")` for one of the stack's own connections |
| `windowOpen("Notepad")` | whether there is such a window: by a part of its title, its program (`"notepad.exe"`), or as AutoHotkey says it (`"ahk_class Notepad"`) |
| `windowInFront("Notepad")` | whether it is the one being used |
| `windowTitle("notepad.exe")`, `windowTitle()` | its title; that of the window in front |
| `windowPlace("Notepad")` | where it is on the screen: `left,top,width,height`, so `item 3 of` it is the width; nothing while it is minimized |

And it can take such a window in hand, once the person has allowed that too. Each gives true when it is done.

| | |
|---|---|
| `windowToFront("Notepad")`, `windowToFront()` | brings it to the front, also when it is minimized; with nothing given, this app itself |
| `windowSnap("Notepad", "left")` | to a part of the screen: left, right, top, bottom, top left, top right, bottom left, bottom right, or whole; a third value is the number of the screen |
| `windowMove("Notepad", 100, 100, 800, 600)` | to a place, in points from the top left of the screen, and with a size; what is `""` stays as it is |
| `windowMinimize("Notepad")` | down to the taskbar |
| `windowOnTop("Notepad")`, `windowOnTop("Notepad", false)` | keeps it over all others; no longer |
| `windowClose("Notepad")` | as its own cross does, so it may ask whether to save; false while it is open |

What a shortcut does is written in a rule with that shortcut, in the panel. A script hears those as well, whichever it was, with `on
shortcut which`. A rule is what names them: one that no rule names is not heard.

`wait until not isRunning("notepad.exe")` does the rest once that is so. It looks four times a second, for any condition there is;
when the card is left first, the rest is not done. A formula of an object cannot ask: let a `timer` rule put the answer there.

A stack can bring calls of its own: a file of functions written in AutoHotkey (version 1), chosen in File > Connections. With
`greet(who) {` … `}` in it, a script says `put greet("you") into field "Name"`, or `greet "you"` on a line by itself, and then `the
result` is what it gave. What is `true` arrives there as 1. A mistake in it is told as any other, with its line. A call may take
five seconds, and HyperSpace waits for it; what takes longer is better a program of its own.

## Windows

A frame can be a window: a pop-up, a dropdown or a side panel, closed until something opens it.

| | |
|---|---|
| `open window "Menu"` | over the card; a dropdown under the object whose script this is |
| `close window "Menu"`, `close window` | by its name, or the one this object is in |
| `open or close window "Menu"` | whichever it is not |
| `the visible of window "Menu"` | whether it is open |

`show` and `hide` do the same to a window. It hears `openWindow` and `closeWindow`: fill it in on the first, take what was
typed on the second. Leaving the card closes every window on it.

## The stack's own database

```
query "create table if not exists spent (what text, amount real)"
query "insert into spent values (?1, ?2)" with field "What", field "Amount"
query "select what as What, amount as Amount from spent" into table "All"
query "select sum(amount) from spent" into total
```

It is SQLite, inside the stack. Rows go into a table object with their headings, or into a variable as lines with a
tab between the cells. Give values with `with`, never inside the words of the query; `into total` may come before it.

## What is wrong, before it runs

`stack.check` (and **Make a program**, and the check on every answer of an agent) goes through all scripts, rules and
formulas and says what would fail: a name nothing was put into, a global that is not declared, an object that is on
another card, a function there is none of, and words that do not fit their box or lie over others.

## Two things that meet

`ellipse "Ball" touches rectangle "Paddle"` is true while they lie over each other: by their boxes, and for an ellipse by its
round edge. What is hidden touches nothing.

```
on tick dt
  global vy
  add vy * dt to the y of ellipse "Ball"
  if vy > 0 and ellipse "Ball" touches rectangle "Paddle" then
    put -vy into vy
  end if
end tick
```

## Charts

A chart object shows rows as a table does: the first column names them, and every column of numbers after it is a series.

```
query "select month, sum(amount) from spent group by month" into chart "Spent"
set the shows of chart "Spent" to "line"
```

`shows` is `columns`, `bars` or `line`. Without a query: `set the rows of chart "Spent" to lines`, one row a line with a tab
between its name and its numbers.
