# The workspace: plan, design, logic

24 December 2026, brought up to date on 28 December with what the first test pass found and decided, and on the 29th
with steps 4 and 5 and with
what six models made with it. From its owner's description of what HyperSpace is for and how it should work, set beside what it does today.
[workspace-sketch.html](workspace-sketch.html) is a clickable sketch of it. What is built says so. **What was
decided is at the end.**

## What it is for

To make it easier for people and AI to understand each other, by building the thing together:

1. small programs like a slideshow, with simple connections between the cards;
2. front ends that connect other programs: start them, send to them, hear from them;
3. complicated tools, with formulas as in a spreadsheet and code where that is not enough.

A person plans on a card, draws it, makes it work, and can hand any of those three to an agent. A choose
your own adventure, a point and click game, or a prototype that says exactly what is meant.

## The idea in one paragraph

A new workspace is empty but for one tool, the frame. The first frame chooses the screen (a phone, a
desktop, a size of your own) and becomes the first card. Every card is three layers, reached from the
card itself in the list: a **non-photo blue band** on its left is the plan, the card is the design, and a
band in a colour of its own on the right is the logic. Panels show what the layer and the selection
need and nothing else.

## Beside what there is

| You described | Today | Distance |
|---|---|---|
| Empty start; only the frame tool lit | Built as step 2 | done, to be tried |
| The first frame chooses a device; own sizes saved; other cards inherit | Built as step 2 | done, to be tried |
| Screen and input as limits for the tools (touch, notch, keyboard) | Built as step 2: the edges are drawn and snapped to, small targets and covered words are marked, a rule for a key says when there is no keyboard | done, to be tried |
| Adapt a finished stack to another screen | Pins and Auto Layout reflow; no preview at other sizes | medium |
| Frames after the first are windows: pop-ups, dropdowns, sub-windows | Built as step 7: a frame that is drawn asks once whether it is a box, a pop-up, a dropdown or a side panel. Its panel says what opens it and how it goes away | done, to be tried |
| Planning layer: wireframes with a purpose and a behaviour, notes, links, pictures cropped to a detail, arrows between cards | Built as steps 3 and 5: boxes for what is not made yet, notes, links, pictures and the part of them that is meant, on the card or beside it; a map of all cards, with an arrow for everything that leads from one to another, solid once a rule does it | done, to be tried |
| Agents in the planning layer: evaluate, expand, make the design, build it | Built as step 5: the four requests, about a card or all of them, by a folder beside the stack or by copying and pasting. The answer comes in parts, each told in words and as a picture, and does nothing until it is taken. Since step 8 HyperSpace starts your agent on a request, with a command you type once | done, to be tried |
| Design layer: vector tools, ready-made things that can be changed, grouping, behaviours on artwork | Built (tools, roles, components, tokens), and since step 1 they can be changed in the panel. Since the test pass a tool stays in hand, things grow in proportion, and a list shows what is on the card, front-most first | mostly there |
| Threshold values for an object's variables | Sliders have a lowest and highest; other values do not | small |
| Logic layer: one section for each thing, from a searchable list, options appearing as they are needed | Built as steps 3 and 4: a layer of its own with a section for each thing, and a search of everything a rule can do | done, to be tried |
| The language as the other way to write the same thing | Built as step 4: a rule can be shown and changed in the language, and goes back to blocks when blocks can say it. A whole script with handlers of its own stays a script | done, to be tried |
| Switching a card's or an object's logic off with a checkbox | Built as step 3 | done, to be tried |
| + Connection: start programs, run commands, listen to what they say, keep or show it | Built as step 8: a program with a name, started, told more and stopped by rules and scripts; what it says is shown, kept and heard | done, to be tried |
| + Advanced: Rust, Python, Lua | None | large; see the decision |
| Formulas as in Sheets and Excel | A formula engine that recalculates as cells do, with **twenty-four functions**, eleven of them a spreadsheet's (`abs avg if len lower max min round sum trim upper`) and the rest for scripts; no dates, lookups, counting with a condition, or ranges over a table | medium, with GridCraft (below) |
| Each layer looks like itself | Built after the test pass: squared paper for the plan, dots for the logic, a dark stage while it runs, each with its name and colour | done, to be tried |
| Data from Excel, Google Sheets, CSV, TSV and others; merging it into cards | CSV, TSV and JSON files, and web addresses that give CSV or JSON. No Excel, no merging | the new step 6 |
| Files that only play inside HyperSpace, told apart from those that may do more | Built as step 8: `.stack` and `.toolstack`, with an icon and a colour of their own in HyperSpace | done, to be tried |
| Related sections you can fold and switch | Built as step 1: sections that fold and remember it, only what applies, the rest behind + | done, to be tried |

## What Touch Up taught

Read: its requirements, handoff, status and devlog. These apply here as rules, not history.

- **Fix the foundation before adding features.** Touch Up grew an inventory while its inspector could not be
  used. HyperSpace did the same this month: seven suggestions built on a panel that kept nothing you
  typed. The panel comes first now.
- **Element first.** Nothing selected: nearly nothing shown. Something selected: what it is, what is set on
  it, what can be changed, and what can be added behind a +.
- **Words, not code.** Say *Space above*, never the property's name. Colours are swatches.
- **Enter confirms, Esc cancels, edits never lose your place**, and every action says how it went.
- **Done means it runs for its purpose on the real thing.** A step below is done when you have done it by hand
  on a stack of your own, not when its tests pass.
- **Decide together before building.** So this is a plan and a sketch.

## Steps

Each ends with something you can use, and with the one test pass for a person brought up to date.

1. **A panel you can use.** *Built on 24 December:* typing is kept; sections that fold
   and stay as they were left; only what applies to the selection, the rest behind +; the same for the card's own
   settings. On the way: a dropdown's choices, a slider's range and a table's rows can be typed at last, a
   control made bigger takes its artwork along, and the last shadow or outline can be taken away again.
2. **The empty start and the frame.** *Built on 24 December:* one tool lit, the choice
   of a screen, your own sizes kept on this computer, the device named at the top; the edges its system keeps
   drawn on the card, and a warning, with a button that puts it right, when something is too small for a finger
   or under the clock.
3. **Three layers and their bands.** *Built on 24 December, not yet tried by hand:* a blue band for the plan and a
   green one for the logic beside each card in the list; logic in a panel of its own, one folding section for each
   group or object, with switches for an object and a card. The plan has its first words: what a card or an object
   is for and what should happen, on a wireframe of the card, for agents to read as well. On the way: a click on a
   card in the list, which had never done anything, goes there.
4. **The logic list.** *Built on 29 December, not yet tried by hand:* *Do something* searches everything a rule can
   do, also by the names of the stack's own cards, objects and sounds; what a choice needs appears under it, with a
   list to pick from. *Write it instead* shows the same thing in the language, and what is written there becomes
   blocks again. The panel says *clicked*, not *mouseUp*. Agents have the same list (`logic.can`).
5. **The planning layer.** *Built on 29 December, not yet tried by hand:* boxes, notes, links and cropped pictures on a
   card's sheet; *Make it* turns a box into the real thing with what was written about it. Where things lead, when, and
   how the card comes in, with a map of all cards. Requests to an agent: look it over, fill in what is missing, make
   the design, build it. Everything an agent makes waits for you, part by part, and says beforehand what would change.
   Not in it: a line from a finished thing back to the box it was made of (its words go along, the box is gone), and
   *how much an agent decides* below, which for now is always *I decide*: nothing an agent makes is taken without you.
   Six models have made apps through it since ([what they made](../../examples/agents/README.md),
   [what they think is missing](CREW_REVIEW.md)).
6. **Data in and out.** *Built on 29 December, not yet tried by hand:* a table from an Excel, OpenDocument, CSV, TSV or JSON
   file, or from copied cells, looked at before it is taken in: which row holds the names, what each column is. Then
   **merging**: one card is the pattern, and every row makes its own copy of it, as cards, as pictures or as pages of a
   PDF. And charts. Since the same evening also tables out of a PDF, PDFs whose words can be searched, and all cards as one PDF
   that can be clicked through. Not in it: signing in to Google for a private sheet (its CSV, or its copied cells, do), a file
   that is looked at again when it changes, and a database in a web page. More below.
7. **Windows.** *Built on 29 December, not yet tried by hand:* a frame that is a pop-up, a dropdown or a side panel. Drawing
   a frame asks once what it is; drawing on is an answer too, and it can be changed later. What opens it is picked in its
   panel or written in the logic; a click beside it, Esc, a button in it or another card closes it. The windows of a card
   stand over it as tabs, and one that is worked on is open. The check says when nothing opens a window, or nothing
   closes it. Agents have the same. Not in it: a window that can be dragged about while the app is used, and one that
   several cards share other than through their background.
8. **Connections.** *Built on 30 December, not yet tried by hand:* a program with a name, in one of three manners: it does
   something and ends, it keeps running and can be told more, or it opens a window of its own. What it says is shown in an
   object, kept in a table, and heard by the card, line by line. Four blocks and four lines of the language start one, wait for it, tell it
   something and stop it. With them the two kinds of file, below. And the agent of the planning layer can be started from the
   request. A rule that asks whether one is running came with AutoHotkey, below. Not in it: giving a program a key or a password, drawing how programs and
   cards hang together on the map, and an icon for the two kinds of file in Windows itself, which would have to be told about them.
9. **Advanced.** Lua inside HyperSpace, for what the rest cannot do. Python and Rust connect as programs (step 8).
10. **Other screens.** The finished stack at another size, side by side, and a copy adapted to it.

Step 5 is the heart of the goal. It is fifth because it needs the bands (3) and is judged by whether an
agent's design can then be changed by hand (1).

**Beside these: a spreadsheet's functions, from GridCraft.**
[storytold/gridcraft](https://github.com/storytold/gridcraft): a clean-room spreadsheet in pure Rust by the
authors of the Craft libraries HyperSpace already builds on, under the same MIT or Apache-2.0 licence, with
500+ functions (its README's number). Read on 24 December, not yet built or measured:

- `gridcraft-functions` needs only its small `gridcraft-core` and `regex`. Its functions take values already
  worked out and ask their host for three things: the date system, the time and a random number (the rest has
  defaults). So this is a bridge, not a port.
- Every function comes with its category, signature and a one-line description: what a searchable list needs.
- Text and numbers cross over as they are; a table's column becomes a range, so `SUM`, `COUNTIF` and `XLOOKUP`
  have something to work on. How a column is written in a formula is ours to choose.
- HyperSpace keeps its own formula language and names (`= price * 1.2`, the words of a field), and asks GridCraft
  for any function it does not have. Its own must keep giving the answers they give today: where a
  spreadsheet differs, the difference is found by a test before anything is switched.
- `LET`, `LAMBDA`, `OFFSET` and the like live in GridCraft's calculation engine with its workbook, and stay out
  at first.
- To be measured before it is kept: what it adds to the 8.5 MB player and to building on this computer.

For the Crew: the examples. Each group of functions gets a table of formulas and the answers a spreadsheet
gives, which decides whether the bridge is right. It touches no file the steps above touch.

What was planned next, *a Start here stack*, waits: a tutorial for a workspace about to change would have
to be written twice. *Tags* and *other sizes* become part of steps 3 and 10.

## Data in and out

- **Excel and OpenDocument.** The Craft libraries this builds on read both, and are on this computer already.
- **Google Sheets.** A sheet that is shared by its link can be read as CSV from a web address, which data sources
  do today. One that is private needs signing in to Google, which is a piece of work of its own.
- **CSV and TSV**, with commas, semicolons or tabs, whichever the file has: built.
- **PDF**, out and in: built, after a look at how [PdfCraft](https://github.com/storytold/pdfcraft) does it. Its foundations are in the
  Craft libraries HyperSpace builds on already.
  - **Out.** Letters are letters and shapes are shapes, with the used part of each font inside. For a merged stack, and for all cards of
    any stack, where buttons lead to the pages of their cards.
  - **In.** A PDF has no tables, only letters and lines at places on a page. Tables are found from those: drawn cells first, then
    columns that stand under each other. It is offered as a guess to look over, never as data that is simply right.
  - **Not in it:** changing, signing and filling in PDFs, and reading scanned pages, which have no letters at all.
- **A tree of decisions** behind it, so that whatever comes in ends as the same kind of table: is it a file, an
  address or a paste; which sheet; which row holds the names; numbers, dates or words; new table, or added to
  one that is there. Every branch says what it chose and can be changed. An agent answers the same questions
  through the same commands.

## How much an agent decides

Set by the person for each stack, changed whenever they like, and never by an agent:

| Level | What the agent does | What it asks |
|---|---|---|
| **It decides** | Plans, makes logic and code from what the person said they want | Only what it needs to know; an answer given often becomes the usual one, and can be looked at and taken back |
| **Together** | Makes proposals, piece by piece, beside what the person makes | Before anything it did not make is changed |
| **I decide** | Nothing on its own | Before every step |

At every level: what is drawn on the card is the person's to change, and what an agent made says so. No level
lets an agent give itself a permission, start a program or send anything outside: those are asked for each time.

## Two kinds of file

Someone who gets a stack from somebody else should know what it can do before it opens:

- **Plays inside HyperSpace.** The ordinary kind: its own cards, pictures, sounds and data. It cannot start a program
  or touch a file, however it is written. Its file ends in `.stack`.
- **Works with this computer.** It may start the programs or use the files it names. It has another ending to its
  name, another icon and another colour from the moment it is seen, and says what it wants before it runs. Each
  program is allowed by the person, once for each stack. Its file ends in `.toolstack`.

A stack becomes the second kind only when its maker says so, and HyperSpace refuses to run a connection in the first. *Built on
30 December.* Settled on the way:

- The ending and what is in the file have to agree. A `.toolstack` that somebody renames to `.stack` starts nothing, so the name can be relied on.
- Files belong to the second kind too. Until now an ordinary stack could ask for them; one that does says at the start why it has none
  and where to change it. The installer among the examples became a `.toolstack`.
- "Once for each stack" holds as long as nobody else changes the file, and the program with all it is given stays the same.
- An agent can write a connection where the stack is of the second kind already. It cannot make a stack one, nor allow a program; and an answer to
  a request can use the programs there are and add none.

## Decided on 28 December

1. **The order above**, with data as step 6.
2. **Starting programs**: yes, as the second kind of file.
3. **Which language first**: Lua inside; Python and Rust as connected programs.
4. **The colour of the logic layer**: green.
5. **A frame after the first one**: asks once, a box or a window.
6. **The card a library's parts are on** is left out of a finished app.
7. **Data that cannot be fetched**: the app says so and stops asking, with a button to try again (built).

## Decided on 29 December

8. **What the agents think is missing**: all [fourteen proposals](CREW_REVIEW.md) as they stand there. The first eight, about the
   request, the answer and the check, come before step 6. Built the same day: all eight; and of the others functions of one's own in a value (9),
   `touches` (11), a dialog that asks (12), where it leads as a sentence (13) and the fonts below.
9. **Fonts**: any that is installed, and a finished program takes along those it uses. Their licences are for the person
   who makes the program to keep track of.

10. **PDFs**: yes to the small libraries they need, and to building them before step 8. Built the same day.
11. **Notes pinned to the design**: the first of the four ideas below, before step 8. Built in the night to the 30th, not yet tried by hand.

## From FireCanvas: one built, three to be decided

[FireCanvas](https://github.com/matt765/firecanvas) (MIT) is an endless canvas in a browser on which a coding agent's designs, whole web pages, stand
side by side. It is near to the goal here, and goes the other way: a person there only looks and says what to change; here they
also change it by hand. Looked at on 29 December. Four things in it would help, in the order they are proposed:

1. **Notes on the thing itself.** In FireCanvas a note is pinned to a spot of a design, numbered, and ticked off when an agent has
   done it. *Built:* press N in the design or the logic and click an object, or a spot of the card where nothing is; the note stays
   with it, also when it moves; *Do what my notes say* is a request of its own, and taking a part of the answer
   ticks off the note it is for. It is the shortest way from "this is too small" to a change that can be seen. An agent has to say
   something to every note, has to say which one a change is for, and can ask back, under the note. The notes on the plan's
   sheet stay what they were: things to remember while planning. Not in it: notes while the app runs, moving a pin by hand, and
   notes between people.
2. **More than one design to choose from.** *Make the design* gives one answer. Proposed: ask for two to four, and the agent first writes a
   line for each (its idea, colours, letters, layout), so that none is another in new colours. They stand side by side, as large as
   there is room. You take one, or the first card of this and the buttons of that.
3. **What makes a design good, said to agents.** FireCanvas gives them rules: one thing that is seen first, distances from a few
   steps, real words instead of "Feature 1", what a card looks like when it is empty or something failed, and the looks that give a
   machine away. The request here says how things are made, and little about when they are good. Proposed: a short list of our own, and the
   part that can be measured (too many sizes, too many colours, uneven distances) in the check, for people as well.
4. **The look, in words.** A page about the whole stack beside its colours and font: how it should feel, what to keep to, what to
   avoid. Every request takes it along, and a library can bring one.

Not from there: designs as web pages, no way to change them by hand, and its collection of looks that imitate known brands.

## AutoHotkey: all but *Keys and clicks* is built

The owner's idea of 30 December, and their yes to the first part the same day. HyperSpace works on Windows first, and AutoHotkey can do on Windows what HyperSpace cannot: is a program running,
is its window there, press its keys. So choose the calls worth having, write them in AutoHotkey, make a DLL that holds them with
[HotKeyIt's AutoHotkey_H](https://github.com/HotKeyIt/ahkdll-v1-release), and call them.

**Read about it**

- It can be done. By [its documentation](https://hotkeyit.github.io/v1/docs/commands/AhkThread.htm) a script can be compiled into that DLL, and a function in it is
  called by its name (`ahkFunction`), waiting for the answer or not. It runs in a thread of its own, so a shortcut is still heard while something else waits.
- It speaks version 1 of AutoHotkey, brought up to 1.1.37.02 in September 2026. A script for version 2 does not run in it.
- AutoHotkey, and so this DLL, is under the GPL; HyperSpace is under the MIT licence.

**One thing different: a small program beside HyperSpace loads the DLL, not HyperSpace itself.** That program is driven by AutoHotkey too. HyperSpace starts
it, tells it a line and hears a line back, which step 8 calls *keeps running, and can be told more*.

- A call that hangs or fails takes that program down, not HyperSpace with what was not saved.
- Loading a DLL takes the kind of code this project forbids itself everywhere (`unsafe`). Talking to a program takes none.
- The program and its DLL are under the GPL, with their source beside them, and HyperSpace stays under MIT. A DLL inside HyperSpace might put the
  whole of it under the GPL. (To be looked at by somebody who knows before it is given away.)

Whoever builds a stack sees none of this. The calls stand in the list of *Do something*, under *Programs*, and in *only if*:

| Allowed by itself | What it gives |
|---|---|
| **Look** | Is a program running? Is a window there, is it in front, what is its title? Wait until it is there, or gone |
| **Windows** | Bring one to the front, move it, size it, minimise it, close it |
| **Keys and clicks** | Press keys, type words, click in another program |
| **Shortcuts** | The card hears a shortcut you name, also while another program is in front. Only those: it never hears what is typed |

- **Your own calls.** A function you write stands in the same list under its own name. A script for version 2 is connected as a program, as
  step 8 does already.
- Only in a stack that works with this computer, and asked about as programs are. An agent can use what is allowed and allow nothing.
- Whether a program of the stack's own connections is running, HyperSpace knows without AutoHotkey. The same question asks both.

**Built on 30 December, not yet tried by hand:** *Look*, as `isRunning`, `windowOpen`, `windowInFront` and `windowTitle`; one's own calls, from
a file of functions; and *Wait until something is so*, which serves any condition. Tried with the AutoHotkey_H that is on this computer
(1.1.33). What came out on the way:

- The DLL holds the calls while it runs: the small program reads them from HyperSpace and puts them in. It is ready in 0.2 seconds, and
  nearly every question takes less than 20 milliseconds. Kept in the file of the DLL itself, in the place AutoHotkey_H has for that, they made it crash
  here. It took down the small program and nothing else, which is what it is there for.
- A mistake in a script opens a box and waits for somebody. So AutoHotkey reads a file of one's own over first, without running it, and
  HyperSpace says which line is wrong. A call that goes wrong while it runs says why in the same way.
- HyperSpace waits for an answer, five seconds at most for a call of one's own, and then gives that program up and starts another. (Three were too few:
  Windows can hold up any program that long while many are started, as measured on 31 December.)
- The windows of HyperSpace itself are left out, or a card about Notepad would be taken for Notepad.

**To be decided: giving AutoHotkey along.** Now it has to be installed, by whoever uses such a stack. The two files it takes (2.9 MB) could lie in
a folder beside HyperSpace and beside a finished program. They are under the GPL, so their source has to be offered in the same place, and
somebody who knows should look at it first.

**Built on 31 December, with the owner's yes, not yet tried by hand:** *Windows* and *Shortcuts*. The owner's own programs from before said what is worth
having: a window on a half or a quarter of a screen, also of a second one, and kept on top of the others.

- *Windows*: `windowToFront`, `windowSnap`, `windowMove`, `windowMinimize`, `windowOnTop`, `windowClose`, and among the questions `windowPlace`. None presses
  a key. A window is closed as its own cross does it, never by force, and the answer is no when it stays. Windows draws a border round most windows that
  nobody sees; what is seen of them fills the half.
- *Shortcuts*: a rule begins when one is pressed, whatever program is in front. AutoHotkey can also watch every key there is; HyperSpace does not use that.
  Windows is asked for each shortcut by its name and tells of nothing else, so what somebody types never comes near it. One that has no Ctrl, Alt or Win in it
  and writes something is refused.
- Each of the two is allowed by itself, and every single shortcut is named in the question. `windowToFront()` without a window means the app itself, and
  needs no word from anybody.
- They made something else plain: while HyperSpace was minimized everything in it stood still, timers and programs too, and closing it from the taskbar
  asked about nothing that was not saved. Now all goes on but what only moves pictures (`tick`), it comes back to ask, and a finished program keeps
  what it holds.

**Left:** *Keys and clicks*, which needs the owner's yes by itself: it is the one that can do harm in whatever window happens to be in front. Before Lua
(step 9), if it comes at all. Lua stays for what should also run in a web page.

## Still open


- **GridCraft's source on this computer.** The bridge needs a copy of the repository beside `craft-libs`, as a
  library is used now (about 37 MB, from GitHub), and the `regex` library with the few it needs, from crates.io.