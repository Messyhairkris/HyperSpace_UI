# HyperSpace

A tool for people and AI agents to design programs together, in the spirit of HyperCard. You draw screens as cards,
say what each is for, and make them work with rules in plain words, formulas and scripts, or let an agent propose
those for you to look over. A finished stack of cards becomes a Windows program or a web page of its own.

It can be a slideshow with buttons, a point and click game, or the front end of a larger program. HyperSpace is
written in Rust; there is no browser inside.

**It is young, and changes from week to week.** What it is for, what is built and what comes next is in
[the plan](docs/plans/WORKSPACE.md).

## Get it

For Windows 10 or 11: download `HyperSpace-windows.zip` from the
[newest build](https://github.com/Messyhairkris/HyperSpace_UI/releases/latest), unpack it in a folder of its own, and
start `hyperspace.exe`. Nothing needs to be installed beside it. The programs are not signed, so Windows may ask whether
you trust them; each build is made and tested by GitHub from the code here, and the page of the build says from which commit.

With a copy of this repository it is one double-click: **`Update HyperSpace.cmd`** fetches the newest build, puts
HyperSpace in the Start menu and opens it. The same double-click brings it up to date later.

## Try it

While working on the code (see *Building*), **`Launch HyperSpace.cmd`** runs it from here without putting it anywhere; drag a
`.stack` or `.toolstack` file onto it to open that stack. From a terminal:

```powershell
cargo run -p hyperspace-desktop -- examples\inventory.stack
```

```powershell
cargo run -p hyperspace-desktop -- examples\arcade.stack
```

In the editor: **Ctrl+E** switches Edit / Browse, **Ctrl+M** opens the Message Box (try
`put 6 * 7`, `go to the next card`, `help`), **Ctrl+Z / Ctrl+Y** undo and redo, **Ctrl+C / X / V**
copy, cut and paste widgets, **Alt** while dragging turns snapping off. File > Permissions shows
what a stack may do outside itself.

The examples: `installer` (a setup wizard that extracts its bundled payload; asks for file
access), `inventory` (inventory and contacts on the stack's own SQLite database, with a live
formula), `arcade` (Star Catcher, a game on `on tick dt` and the mouse), `design` (objects, tokens
and components), `harbour` (keys, timers, waits and messages, in rules made from English
sentences and no script) and `computer` (a front end for three programs every Windows has, and a card that asks what is open). The first and the last
work with this computer, and end in `.toolstack`: see [Programs on this computer](#programs-on-this-computer). Write them
afresh with `stack-cli example <name> <file>`.

**File > Open an example** opens a copy of any of these, and of [eleven apps that AI agents made](examples/agents/README.md)
with HyperSpace: a bill splitter, a kitchen timer, a workshop's repairs and bills, three games, a story with four endings.

![Nine of the apps that agents made](examples/agents/apps.png)

### Staying up to date

**`Update HyperSpace.cmd`** looks on GitHub for a newer build, fetches it, checks that it is exactly what GitHub made and
that it opens an example, and puts it in place with the examples. HyperSpace may stay open meanwhile: the open one carries on, and the
next start is the new one. If anything is wrong, what you had stays.

The version before is kept. To go back to it, and forward again with the same words:

```powershell
& '.\Update HyperSpace.cmd' -Back
```

**`Rebuild HyperSpace.cmd`** builds HyperSpace from the code in this folder instead, for when you changed it. It builds
only what changed. It makes the program that goes into what you make with **File > Make a program…** too, in seconds;
the one in GitHub's builds is less than half its size. To build that one here, which takes much longer:

```powershell
& '.\Rebuild HyperSpace.cmd' -Small
```

Both put HyperSpace into `%LOCALAPPDATA%\Programs\HyperSpace`, for you alone, without asking for an administrator.

### Starting something new

HyperSpace opens empty, with one tool lit: the frame. Drag a frame on the workspace, or click, and say
what you are designing for: a phone, a tablet, a computer, or a size of your own, which you can keep for
your next projects. That becomes the first card, and every card after it is the same size.

The screen's name is at the top right; click it to choose another. On a phone or a tablet the strips its
system keeps for itself, for the clock, the camera and the bar to swipe up from, are drawn on the card, and
what you draw snaps to them. An orange **!** marks what will not work well there: something to press that is
too small for a finger, or words under the clock. The panel says which, with a button that puts it right.

From a terminal: `stack-cli new app.stack --screen "iPhone 17"`. Agents have `screen.list` and `stack.screen`, and
`stack.check` tells them the same as the orange marks.

### Drawing

A drawing tool stays in your hand: press **R** once and draw as many rectangles as you like. Esc goes back a step at
a time: it gives up what is being drawn, then lets go of what is selected, then puts the tool down. **V** goes
straight back to selecting. With the text tool a click starts typing, and a click on words changes them.

Under the list of cards, **Layers** has everything on the card, the front-most first, with what is in a group and an
object's outline, gradient and shadow folded under it. Click to select, double-click to rename, drag to put
something in front of another or into a group; the eye hides, the lock keeps it in place.

### Changing things

Double-click any words on a card and type; Enter or a click elsewhere takes them, Esc gives up.

The panel on the right shows what the selected object has, in sections: **Text**, **Control**, **Look**,
**Place and size**, and others where they apply. Click a title to fold a section or open it; it stays
that way for every object, also the next time you start HyperSpace. What an object could have and has not is
behind a **+**, and every × takes away what its row sets. **Scale in proportion**, under Place and size, makes the
words, corners, outlines and shadows grow with a shape, there and when you pull its corner. With nothing selected the panel is about the card, with
several objects it lines them up.

A ready-made button, checkbox or text input is a group of ordinary shapes: its panel changes them, its size
takes them along, and a double-click goes into the group to change one shape by itself.

### Windows: pop-ups, dropdowns and side panels

Draw a frame on a card and you are asked once, beside it, what it is. **Box**: it is always on the card and holds what is in
it together. The other three are windows, which open over the card and close again:

- a **pop-up** opens where you drew it, and the card behind it is darker and waits: a question, a notice, a picture made large;
- a **dropdown** opens under what was clicked: a menu, a list of choices;
- a **side panel** comes along an edge of the card, as long as that edge: a menu, tools, a basket.

You need not answer; drawing on is an answer too, and *+ Window* in the panel makes a frame one later. While you work on a
window it is open: what you draw or add goes into it, and a click beside it puts it away. The windows of a card stand over
it as tabs, one click from being open again.

Its panel says **what opens it**, with *+ A click on…* to pick a button, and how it goes away: by a click beside it and
Esc, by a *Close button* you put in with one click, or both. Going to another card closes it as well. In the logic there
are *Open a window*, *Open or close a window* and *Close a window*, and a window has the two events *it opens* and *it closes*.
The check says so when nothing opens a window, or when somebody could not get out of one again.

### Fonts

Under **Text**, *Font* opens a list of every font installed on your computer, each written in its own letters: type to find
one. Beside it is how heavy the letters are, in the weights that font has. With nothing selected, *App font* is the font of
all words that have none of their own.

**File > Fonts…** shows what the stack uses. A program or web page you make takes its fonts along, so that it looks the
same where they are not installed. A stack itself only names them: *Keep it in the stack* puts the files in, for somebody
who opens the stack without having the font. If a font is not there, words are shown in HyperSpace's own letters, and *Use
instead* sets them in another one everywhere. What each font says about its use is shown; whether you may give it away
with your program is for you to keep track of.

### What is wrong, before anybody finds out

An orange **!** on the card marks what will not work: a script that names something that is gone, words that do not fit
their box or are too pale to read, a button still called "Button". The panel says what it is, and *N to look at* at the top
right lists all of it for the whole stack, a click from each. **Try everything** there uses the stack in a copy, as somebody
would: it opens every card, presses every button before and after filling in the fields, and says which line failed and what
its values were.
Your stack and its database stay as they are. An agent's answer goes through all of this before you see it.

### Plan, design and logic

Every card is three layers. In the list on the left each has a **blue band** on one side of its picture and a
**green band** on the other: blue is its plan, the picture its design, green its logic. Click one, or press
Alt+1, Alt+2 or Alt+3. The workspace says where you are, in its corner and by its look: squared paper for the plan,
plain for the design, dots for the logic, and black while the stack runs.

- **Plan.** The card as a sheet of paper, with a box for everything on it. Say in plain words what the card is
  for and what should happen, or click a box and say it about that object. Draw what is not made yet, and see where
  everything leads: [Planning](#planning). None of it is in a finished app.
- **Design.** Drawing, moving and changing what is on the card. Nothing on it moves in the other two, and a drawing
  tool picked there comes back here.
- **Logic.** A section for each group or object that does something, then the card itself, its background and the
  whole stack. What you select on the card opens; the rest is a line each, which says what is in it. A number at an
  object's corner says how many things it does. The panel stays while the stack runs, so you can watch its rules
  light up.

**Switching logic off:** each section has a switch, for that object and everything in it, and each card has one, at
the top of the panel and under its picture, for everything on the card. Nothing is lost, and messages pass it by as if
it had no logic. What had begun is finished first. An agent can switch logic off, but only you can switch it on again.

### Planning

On a card's sheet, on the card or beside it, you put:

- a **box** (B) for something that is to be made: what it is called, what it is going to be, what it is for and what
  should happen when it is used. *Make it* turns it into the real thing, and what you wrote goes along;
- a **note** (N), a **link** (L) with what is to be seen there, or a **picture** (K), of which you can frame the part
  you mean. Pictures that only the plan shows are left out of a finished app.

A card, an object or a box can say **where it leads**: to which card, when, and how that card comes in. *All cards* (M)
is the map of it: every card, with an arrow for each. A line means a rule or a script does it already; dashes mean it is
only planned. Drag a card to where it belongs, and draw an arrow (A) from one card to another.

**Ask an agent**, about one card or all of them: *Look it over*, *Fill in what is missing*, *Make the design* or
*Build it*, with anything else it should know. The request is written out in full, in words; *Read what the agent is told* shows it. *Build
it* for more than three cards is asked in steps: the look of all of them first, then the logic of a few at a time. An agent that works on
your computer finds it in a folder beside the stack, with pictures of the cards and of what is on their plans, and puts its
answer there; for any other you copy the request into your conversation and paste the answer back.

The answer comes in parts, and **nothing changes until you take one**. Each part says what it is for and what would be
different: the words of the plan, the card as it would look, every rule in full. Take it, or leave it; what is only a
remark can become a note. Every part you take is one step for Undo. An answer that does not work is not shown to you
as one: HyperSpace says what is wrong, for the agent to put right.

### Notes: what should change

Press **N** in the design or the logic, click what is not right yet and say what you want: *too small for my thumb*. Enter pins the
note, and the next click begins another. A note stays with its object, wherever that goes, or with a spot of the card where
nothing is. A click on its pin opens it again; when it is done to your liking, tick it off. The panel of the card lists all
of them, and a pin in the list of cards says how many a card still has. None of it is in a finished app.

You can do yourself what they say, or press **Do what my notes say**. It is a request like those of the plan: the agent gets
your notes, a picture with their numbers on it and the logic that is there, and has to say something to every note. Its
answer has a part for each, with the card as it would look. Take one, and it is done and its note is ticked off, in one step
for Undo. An agent that has a question instead puts it under your note, which stays open. Every part that changes something says
for which note, and shows what would be different, so you see it when one does more than you asked for.

### Versions with names

Before you try something, **File > Keep this version…** keeps the stack as it is now, saved or not, under
a name and a note. **File > Versions…** lists them: pick one to look at its cards and read what is
different now, card by card.

- **Go back to this…** first keeps the stack as it is now, as a version of its own, so nothing is lost
  either way, and your file changes only when you save. If the stack's database has changed since, you
  can keep the data as it is and take back only the design.
- **Open a copy** makes a new stack of an old version. **Delete…** puts it in the Recycle Bin.
- Versions are ordinary `.stack` files in a folder beside the stack (`weather.versions` beside
  `weather.stack`), each a whole copy, pictures and sounds included. If you move or rename the stack,
  move or rename the folder with it; *Save as* starts with none.
- An agent can keep a version before it changes much, and compare; only you go back or delete.

### Libraries: components shared between stacks

Any stack with components or design tokens can be a library for others. In the stack that wants them,
**File > Libraries… > Take from another stack…** shows what is in it, each part with a picture, and
takes what you tick: components onto a card `Library: <name>`, their tokens, pictures and sounds with them.

- **When the library changes**, the stacks that use it say so in the status bar. The window names what is
  different, part by part, here and there side by side. Nothing changes until you press **Take what is
  ticked**, and one undo takes it back (pictures that came along stay in File > Media). Instances follow,
  and keep what you changed in them.
- **What you changed yourself is not ticked.** A component you altered here, or a colour you had under the
  same name before, is named and left alone unless you tick it.
- **Make version 1…** in the library's own stack gives it a number and a note, so others read what is new
  instead of finding out.
- A stack writes down where its libraries are from its own folder, so move or give them away together. If
  the file is gone, what you took goes on working; say where it is and it is followed again.

### A stack as a program

**File > Make a program…** puts the stack and the player into one `.exe` that runs on any computer with Windows. It
says what the program will ask of the people who start it, and what may not work in it. From a terminal:

```powershell
cargo run -p stack-cli -- build examples\arcade.stack --target windows -o StarCatcher.exe --player target\player\hyperspace-player.exe
```

The program runs the stack in Browse mode in its own window and keeps its data in
`%LOCALAPPDATA%\HyperSpace\apps\<program name>.stack` (or `.toolstack`). Plans, watches, versions and the card that holds a library's
parts are left out of it.

### A stack as a web page

```powershell
cargo run -p xtask -- web
```

```powershell
cargo run -p stack-cli -- build examples\design.stack --target web --out design.html
```

The first builds the player for WebAssembly into `target\web` (it needs
`rustup target add wasm32-unknown-unknown` and `cargo install wasm-bindgen-cli --version 0.2.130`).
The second writes one HTML file, about 13 MB, holding the player and the stack; it runs in Browse
mode in a browser. Serve it from a web server rather than opening the file: browsers refuse
WebAssembly from some `file://` pages. The file dialogs do nothing there, and a page has no
database, no sound and no network yet: building it says so, and what needs one of them fails there.

What people do in the page is saved in their own browser as they go, half-typed words included, and
is there again when they come back; nothing is sent anywhere. The label at the bottom right
says so, and holds **Download a copy** (a `.stack` file that opens in the editor), **Start over…**
and the copy from before that. Each page address has its own copy. When you publish a new version of
the stack at the same address, people get the new one with what they had typed, ticked and picked put
back where the controls are still the same; anything else they changed stays in the copy from the
version before, which they can download.

The stack file itself is documented in [docs/FILE_FORMAT.md](docs/FILE_FORMAT.md).

### Rules

A rule on an object, a card, its background or the stack says when, and then what: "When the Horn
button is clicked, send Fog horn". Type it as a sentence or build it from blocks, in the card's logic (the
green band). A copy of a component has the component's rules: change them there.

- **+ Do something** opens a search of everything a rule can do. Type a word or two for it (`next`, `popup`,
  `rotate`), or the name of something you have: `map` finds *Go to Map*, `hide light` finds *Hide Lighthouse*. The
  arrow keys and Enter pick, or a click; Esc closes it. Click the name of a block to put something else in its place.
- **What it needs** appears under it, and you can type at once. **Pick** lists what the stack has: its objects, cards,
  sounds, data sources and messages.
- **Write it instead** shows the same rule in HyperSpace's own language (see *Scripts*), to read it or to write it
  faster; **Show as blocks** goes back. What you write becomes blocks when blocks can say all of it, and stays a script
  when they cannot. A line that is not right is pointed out, and until it is, the rule stays as it was.
- **When:** clicked, changed, the card opens or closes, a key is pressed or let go (one key, or any),
  every so many seconds, something fails, or a message of your own.
- **Messages of your own:** a *Send message* block tells everyone on the card who listens for that
  name, or one object. The sender goes on at once and need not know who hears it. `stack.check` in the
  Message Box reports a name that nothing sends or nothing hears.
- **Wait** runs the rest of the rule later, while everything else goes on. If you leave the card
  first, the rest is done at once, so nothing stays half done; its sounds, dialogs and card changes
  are left out.
- A key that a rule takes does nothing else; with no rule for them, the left and right arrows
  still turn cards. Keys typed into a field stay in the field.

Sentences it understands, beside the ones about clicks: "When the space key is pressed, …", "When I
press Q, …", "Every 5 seconds, …", "When I hear Ball kicked, …"; and "send Ball kicked to the Cat",
"wait 2 seconds", "move me right by 10".

### When something goes wrong

A rule that fails is put back as if it had not run. Then the app can say so in its own words: give the
card a rule "When something goes wrong, set the text of Status to what went wrong", or say it in a
dialog with "When something fails, say what went wrong".

- **Who hears it:** the object whose rule failed, then the card, its background and the stack, until
  one has a rule for **error** whose *only if* holds. One rule on the stack (*The whole stack*, at the
  end of the logic panel) covers the whole app. If
  nobody has one, the status bar (in a built app, a red line) says what went wrong, as before.
- **What it can say:** `= the errorMessage` is what went wrong and `= the errorPlace` where, such as
  `button "Save"` or `data source "Weather"`. An *only if* like `the errorPlace contains "Weather"`
  picks out one of them. In a script: `on error what, where`.
- **A data source** that fails tells the card the first time, not at every try; `dataChanged` comes
  when it works again. A timer that fails each time is told once too.
- An error rule that fails is not told again, so nothing goes round in circles.
- A card whose *opens* or *closes* rule fails can still be opened and left.

### Trying one rule

Press the ▶ beside a rule to run just that rule now, without leaving Edit mode and without its click,
key or message having to happen. Each action has a ▶ of its own, and over a script box there is one
for each of its handlers.

- The actions light up in the logic panel in the order they run. One that waits stays lit until it
  goes on, one that fails turns red, and an orange *only if* means the rule did nothing because
  its condition does not hold now. In Browse mode the rules and handlers of the sections that are open
  light up the same way as they run.
- One Ctrl+Z puts the whole stack back, also in the middle of a wait: the objects, the card shown
  and the scripts' globals. It cannot take back what a rule did outside the stack (the database,
  files, a web service); the status bar says when there is any.
- A single action does not ask its rule's *only if*, and a rule that is switched off can be tried.

### Watching values

To see what a stack is doing while it runs, right-click an object, in Edit or Browse mode, and pick
one of its properties under **Watch**. A small label on the card shows its value as it changes. The
**Watch** menu in the toolbar does the same for script globals, data sources and any expression
(`score * 2`). Drag a label to move it; right-click it to set a number with a slider, or to stop.

Watches are saved with the stack, for you. The player never shows them, and a program or web page
you build does not contain them.

### Data from a file

**File > Take in data…** takes a table from Excel (`.xlsx`, `.xls`), LibreOffice (`.ods`), PDF, CSV, TSV or JSON, or from cells you
copied, also out of Google Sheets. You see it first: which sheet, which row has the names, what each column is, and which
cells do not fit. Change what is not right, leave columns out, and take it in, as a new table of the stack's own database, added
to one, or in place of it. Then show it on the card, as a table or as a **chart**: columns, bars or lines, with numbers that
appear when you point at them. A file dropped on the window is looked at in the same way.

A **PDF** has no tables, only letters and lines at places on its pages. HyperSpace finds the tables from those: by the lines round
their cells, or by columns that stand under each other. One that goes on over several pages is one table, and a cell of two
lines is one cell. It is a guess, so compare it with the PDF before you take it in; the last choice in the list is always all of
its text, line by line. A page that was scanned has no letters, and nothing can be read from it.

**File > One for each row…** makes something of every row, as mail merge does. Write places into the words of a card,
`Dear {{First name}},`, page through what each would look like, and make cards, PNG pictures or one PDF. `{{Title|friend}}` says
what to write when there is nothing in the cell; a line whose only places are empty is left out. A column of money is written
with its two places, `48.50`, though the database keeps 48.5.

**File > Cards as a PDF…** makes a page of every card, to send to somebody or to print. A button that goes to another card leads
to its page, so a story or a plan for an app can be clicked through in any PDF reader.

In both, words are real letters: they can be searched and copied, everything is sharp at any size, and of each font only the
letters that are used go along. Your fonts' licences are for you to keep track of here too.

### Data from the web

**File > Data sources…** keeps web addresses that answer JSON or CSV. Each fills a table of the stack's
database when Browse mode starts, every so many seconds, and when a rule or script asks; the card
then hears `dataChanged` and can show the rows.

- **Signing in.** Choose *with a token* or *with a name and password*, or put a key in a header or
  the address by name: `{{weather key}}`. The stack holds only that name. The key itself is typed
  into a box of its own and kept in Windows Credential Manager, for this stack and that one server.
- **Giving a stack away gives no key away.** Whoever opens it is asked for their own. If the source's
  address is changed to another server, you are asked again, and told which server. A copy of the
  stack file asks again too, but *Save as* takes your keys along.
- A request with a key never follows a redirect to another address (one without goes only to the
  stack's `hosts`, when it lists any), and the key is blotted out
  (`••••`) wherever a request or reply is shown. No command, rule, script or agent can read or give one.
- **When a source fails,** the window shows what was sent and what came back. After five failures in
  a row it is left alone until you press *Refresh now* (*Try again* in a built app), change it, or
  start Browse mode again.
- A web page cannot keep a secret, so `stack-cli build --target web` refuses a stack that needs one.
- Not yet: *Ask a web address* in a rule and `get url` in a script cannot sign in. A service may
  repeat your key in its reply, and then it is in the table like any other data.

To practise without a real service, run `python docs\testing\practice_service.py`; what it answers
and the made-up key it wants are at its top.

### Programs on this computer

There are two kinds of stack, and you can tell which one you have before you open it:

| | Plays inside HyperSpace | Works with this computer |
|---|---|---|
| Its file ends in | `.stack` | `.toolstack` |
| Its icon, and the mark in the top bar | blue | rose, with a plug |
| Programs and files | none, whatever is written in it | those you have allowed |

Every stack begins as the first kind. **File > Connections…**, or **+ Connection** at the end of the logic panel, makes one of
yours the second kind, and back; no command, script or agent can. The name of the file and what is in it have to say the same: a `.toolstack` renamed to
`.stack` starts nothing.

A **connection** is a program with a name. You type its command as in a terminal, `git status --short`, and say what it is like:

- **It does something and ends**: a backup, a script that counts something.
- **It keeps running, and can be told more**: a player, a server, anything that takes a line and answers.
- **It opens a window of its own**: Notepad. It is left to you, and stays when the stack closes.

What it says is shown in a text, field, list or table you pick, all of it or only the newest line, and can be kept in the stack's
database. `{{Folder}}` in the command is what the object *Folder* on the card holds when it starts. It is handed over as one
thing, whatever is in it: no shell reads the command, so nothing somebody types can become a second command. (For the same
reason there are no pipes and no `>` in one. A batch file does have a shell behind it, so it is given nothing with quotes, `&`,
`|`, `<` or `>` in it.)

In the logic there are *Start a program*, with or without waiting for its end, *Say something to a program* and *Stop a
program that runs*; and the card hears *a program says something* and *a program is done*, where `= the result` is what it said.

- **You are asked about each program, once for each stack.** You see the whole command and which file on your computer it is. You are
  asked again when the command changes, and when somebody else has changed the stack's file. **File > Permissions** shows what you
  allowed, and takes it back.
- **A program can do whatever you can do.** Where a shell or a language is told what to do by what is typed in the app, the
  question says so in orange.
- Programs end with the app, and with what they have started. Those with a window of their own stay.
- One fails when it ends with a number other than 0 *and* has said something about trouble; the number alone is often an answer.
  What waited for it is then not done, and the card gets `error`.
- A finished program (**File > Make a program…**) asks the same. The programs it starts are not in it: they have to be on that
  computer, or beside the `.exe` where the command says a path. A web page starts none.
- Not yet: giving a program a key or password.

**Other programs and their windows.** The same kind of stack can ask Windows whether a program is running, whether a window is open or in
front, and what its title is: `isRunning("notepad.exe")`, `windowOpen("Notepad")`, `windowInFront("Notepad")`, `windowTitle()`. They
stand in a rule's *only if* (**Ask** beside it lists them), in a value, in a script, and as blocks under *Programs*. *Wait until
something is so* does the rest once a program is there, or gone. The card *What is open* of the example `computer` shows it.

It can also take such windows in hand: bring one to the front, put it on a half or a quarter of a screen, move and size it, minimize it, keep it
on top, close it. These are blocks under *Programs* too, and `windowSnap("Notepad", "left")` in a script; the result says whether it was done.

**Shortcuts in any program.** A rule can begin when *a shortcut is pressed, in any program*: you put it together from Ctrl, Alt, Shift, Win
and a key. It works while you use another program, also when HyperSpace is minimized. With *Bring a window to the front* and no window
named, the app itself comes back. The card *Other windows* of `computer` has all of this: Ctrl+Alt+Left puts the window you are working
in on the left half, and Ctrl+Alt+H brings the app back.

- This is done by [AutoHotkey_H](https://github.com/HotKeyIt/ahkdll-v1-release), which has to be installed in `C:\Program Files\AutoHotkey`
  (`AutoHotkeyU64.exe`, and `AutoHotkey.dll` in `x64w_MT`); a folder `windows-helper` beside HyperSpace with these two files does as well.
  It runs as a small program beside HyperSpace: should a call hang or crash, nothing of your work is touched. It is not a part of
  HyperSpace and does not come with it: it has a licence of its own, the GPL.
- **Each is allowed by itself, once for each stack:** to look, because the titles of your windows can say a lot; to take windows in hand; and
  to hear the shortcuts, which are named. One more shortcut is asked about again. After *Not now* you are not asked again while the stack
  is open; **File > Permissions** has it.
- **Nothing is pressed or clicked in another program.** A window is closed as its own cross does it, so a program can still ask whether to
  save; the result is false when it stays. Windows of HyperSpace itself do not count.
- **What you type is never seen.** Windows is asked for each shortcut by its name, and tells of those and of nothing else. So one has Ctrl,
  Alt or Win in it, or is a key that writes nothing, such as F8. They are heard in Browse, on the card whose rule names them (one of the
  whole stack: on every card), and other programs do not get them meanwhile. When another program has it already, you are told.
- **Your own calls.** Write functions in AutoHotkey (version 1) in a file, and choose it in **File > Connections…** (*New…* makes one to
  begin with). Each can be used by its name, like the others. AutoHotkey reads the file over before it is run, and a mistake is told
  with its line. Such a file can do whatever you can do, so it is allowed by itself, as a program is.
- A call of your own may take five seconds, and HyperSpace waits for it. What takes longer is better a connection. So is a script for version 2.

### Scripts

The whole language, on one page: [Scripts](docs/SCRIPTS.md). In short:

```text
on mouseUp
  put field "Qty" * field "Price" into field "Total"
  if the checked of checkbox "Gift" then answer "We will wrap it."
  repeat with i = 1 to 3
    add i to count
  end repeat
  go to the next card
end mouseUp
```

Messages travel widget, enclosing frames, card, background, stack, as in HyperCard; `pass`
sends one on; `send "Ball kicked" to everyone` tells every object on the card, and `on ballKicked`
hears it (capitals and spaces do not count). `wait 2 seconds` (or `30 ticks`) works anywhere, in the
middle of a `repeat` too. `on keyDown key` gets every key by name (`Space`, `Left`, `A`), and `the
leftKey` is true while that key is held. Expressions are the formula language (`&` joins text,
`contains` looks inside it, `mod`, `round`, `min`, `max`, `if(c, a, b)` ...) plus chunks: `word 2 of x`, `item 1 to 3 of field "Tags"`,
`the number of lines in x`. Host statements: `query "SELECT ..." with a, b into table "T"`,
`extract "media:payload.zip" to folder`, `copy file`, `write ... to file`, `read file`,
`get url`, `run program "Backup"`. Games read `mouseH`, `mouseV` and `random`.

### Agents

Register `stack-cli mcp [file.stack]` as a stdio MCP server: every editor command (`widget.add`,
`logic.set`, `script.run` ...) is a tool. No command grants permissions; only the person does. With `see_card` an agent looks
at a card as it is now, a picture drawn without a window, and with `stack.try` it finds out what fails when the app is used.

A request made in the plan layer needs none of that: it is a text file, `Name.asks/1.md` beside `Name.stack`, which says
what is asked, what the plan says, which commands an answer may be made of and where to put it. Over MCP it is
`plan.asked`, answered with `plan.answer`. **Start it** beside the request starts an agent that is on this computer: you type its
command once, such as `claude -p "Read {{request}} and do what it asks." --permission-mode acceptEdits`, and it is kept on this
computer, not in the stack. An answer to *Make the design* has no logic in it, and none can open files,
change permissions, add a program or fetch data. An agent can fill in what is empty in a plan, but not change what you wrote there. It can read
your notes (`note.list`) and answer one in words, but ticking it off is yours.

What works best, from the [eleven apps](examples/agents/README.md) six models made this way: say on each card what it is for and
what should happen; ask for the design of all cards first, then for the logic of one to three cards at a time; and
play every part you take before you ask for the next. An answer that HyperSpace takes can still be wrong.

## Layout

```
crates/geom          L0  geometry and colour
crates/doc           L1  Stack, Background, Card, Widget, Logic
crates/layout        L2  layout (Auto Layout on the Crew's flow solver), hit testing, snapping
crates/render        L3  display list, transitions
crates/format        L3  the .stack file, bundles
crates/runtime       L4  messages, host trait, tick, formula, recalc, script parser
crates/engine        L5  session, commands, undo, scripts, control channel
crates/ui-egui       L6  the editor and the player UI
crates/host-desktop  L6  files, ZIP, SQLite, HTTP behind permissions
crates/mcp           L6  MCP server
crates/sync          L6  cloud sync: a beginning, used by nothing and in no plan at present
apps/desktop             hyperspace.exe
apps/player              hyperspace-player.exe
apps/cli                 stack-cli.exe
xtask                    cargo xtask layers | web | licences
```

| Read | For |
|---|---|
| [The workspace: plan, design, logic](docs/plans/WORKSPACE.md) | **Start here.** What HyperSpace is for, what is built, the ten steps, and what has been decided |
| [Architecture](docs/ARCHITECTURE.md) | How the code is laid out, from the document model up to the editor |
| [The stack file](docs/FILE_FORMAT.md) | What is inside a `.stack` file, for anyone who wants to read or write one |
| [Roadmap](docs/ROADMAP.md) | What was built, in order, and why |
| [The style guide, applied](docs/DESIGN_GUIDE_PLAN.md) | How drawing came first and controls second |
| [No-code builders](docs/research/no-code-builders-2026-12-18.md), [Roblox Studio, Scratch, ToolJet and Node-RED](docs/research/roblox-scratch-tooljet-node-red-2026-12-18.md) | What other tools do well, and what to take from them |
| [Attribution](ATTRIBUTION.md) | What comes from others |

Some modules say in their first lines that they are from *the Crew*: small AI models that each wrote one module or its
tests from a written specification, checked before they were taken in.

## Building

Needs Rust 1.95 or newer (MSVC toolchain on Windows) and, in a folder beside this one,
[storytold/craft-libs](https://github.com/storytold/craft-libs) at the commit HyperSpace is written for. The SQLite
database support compiles SQLite's C source (rusqlite `bundled`), the one non-Rust part. In this folder:

```powershell
git clone https://github.com/storytold/craft-libs ..\craft-libs
```

```powershell
git -C ..\craft-libs checkout 2bc2e9c18798d3c69827d487c8900921f1c09a3c
```

Then:

```powershell
cargo check --workspace --all-targets
```

```powershell
cargo test --workspace
```

```powershell
cargo clippy --workspace --all-targets
```

```powershell
cargo xtask layers
```

Every change on GitHub goes through the same four, and becomes a build when they are well
(`.github/workflows/build.yml`).

## What to know before trusting a stack

A `.stack` can start no program and use no file, whatever is written in it; the network only after you allow it. A `.toolstack`
may do all of that, each once you have allowed it: open one only from somebody you trust, and read the command it shows
you. See [Programs on this computer](#programs-on-this-computer).

## Licence

MIT: see [LICENSE](LICENSE). What comes from others keeps its own licence: see [ATTRIBUTION.md](ATTRIBUTION.md).
