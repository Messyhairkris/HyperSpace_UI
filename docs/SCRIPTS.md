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
| `openCard`, `closeCard` | a card is come to, and left |
| `startUp` | the program starts, and the first time you try the stack with Ctrl+E |
| `tick dt` | about sixty times a second, with the seconds gone by, for things that move |
| `dataChanged`, `error` | a data source has news; something went wrong (`the errorMessage`) |

A name of your own works too: write `on drawBoard` in the card, and `drawBoard` on a line by itself runs it.
It can take values (`on move thing, far`) and give one back with `return`, which is then `the result`.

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
`next repeat`; `wait 1 seconds`; `go to card "Map"`, `go to the next card`; `answer "Well done"`; `play "Chime"`;
`send "Story over" to everyone`, `send "drawBoard" to card`, `send … to button "Go"`.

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

## Two things that move

There is no `touches` yet: compare their places.

```
on tick dt
  global vy
  add vy * dt to the y of ellipse "Ball"
  put the y of ellipse "Ball" + the height of ellipse "Ball" into low
  put the x of ellipse "Ball" + the width of ellipse "Ball" / 2 into middle
  put the x of rectangle "Paddle" into left
  if vy > 0 and low >= the y of rectangle "Paddle" and middle >= left and middle <= left + the width of rectangle "Paddle" then
    put -vy into vy
  end if
end tick
```

There are no functions of your own inside expressions yet, and no chart: bars are rectangles whose `height` and `y` a
script sets, as in the agents' *Where did it go*.
