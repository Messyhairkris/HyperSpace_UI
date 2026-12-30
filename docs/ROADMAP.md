# Roadmap

Each step ends with `cargo check`, `cargo test`, `cargo clippy` and `cargo xtask layers` passing.

## Step 1: workspace scaffold (done)

- Workspace on the Craft layering (L0-L6), edition 2024, `unsafe_code = "forbid"`, the Craft lint
  set, versions aligned with figcraft/deckcraft (egui/eframe 0.37, kurbo 0.13, zip 9.8.2).
- Craft libraries by path from `../craft-libs`: craft-geom, craft-zip, craft-mcp-server, craft-theme.
- Working core: the document model, deterministic `.stack` files, the `spec!` command registry
  with snapshot undo/redo, the JSON control channel, the MCP server, message paths, host
  permissions, the tick clock, `stack-cli` (new, info, validate, run, control, mcp).
- A first editor window: toolbar with Edit/Browse, card sorter, canvas (select, drag to move),
  inspector (name, frame, text, formula, script), Message Box, ArtCraft theme.

## Step 2: model and editor depth (done)

- Card sorter with live thumbnails (the display list painted small), sections (new, rename by
  double-click, delete), drag to reorder, right-click Duplicate / Mark / Delete.
- Backgrounds: create, rename, fill, assign per card; a Card / Background layer toggle in Edit
  mode (each layer selects only its own widgets).
- Shift-click multi-select, move several at once, corner resize handles, arrow-key nudge (Shift:
  10), Ctrl+D duplicate, arrange front/back, right-click menu.
- Style editing (fill, stroke, width, radius, text colour and size, alignment, opacity) with one
  undo step per gesture; card transition and mark in the inspector.
- Auto Layout on the Crew's `flow` solver (`hs_layout::solver`): row/column, gap, padding, the
  four alignments each way, wrap, Fixed / Hug / Fill sizing per side; hugging nests to any depth;
  hidden children take no space.
- Smart guides: edges and centre lines snap to the layer's other widgets and the card while moving
  or resizing (Alt: free); the guides are pure geometry in `hs_layout::snap`.
- Copy, cut and paste (`widget.copy` / `widget.paste`), between cards and layers and through the
  system clipboard as JSON; plain text pastes as a text widget.
- File menu with native Open / Save / Save As dialogs (`rfd`, as figcraft), and an unsaved-changes
  prompt on New, Open and closing the window.
- Crew module `recalc` landed in `hs_runtime::recalc` for Step 4.

## Step 3: Browse mode for real (done)

- Browse mode: fields take typing in place, checkboxes toggle, sliders drag, dropdowns open their
  options, tables show `columns` and `rows`; values go through `browse.set`, which sends `change`.
- `mouseDown`, `mouseUp`, `openCard`, `closeCard` (and `startUp` in the player) travel the message
  path: script handlers first (with `pass` and arguments), then the object's rules.
- Card transitions as display-list layers (`hs_render::transition`): dissolve, push in four
  directions, morph (widgets matched by name move and resize).
- Message Box: script statements and expressions (`put 6 * 7`, `go to the next card`).
- `answer` dialogs; handler errors in the status bar; a failing handler changes nothing.

## Step 4: Logic cards (done, one item open)

- Formulas: `hs_runtime::formula` (Crew module `formula`, written by Kimi; 66 hidden tests and 68 more)
  recalculated after every command in `recalc` order; `#error: ...` and `#cycle` show in place.
- Script language: tokenizer (Crew module `script_lex`, written by Deepak), parser (`hs_runtime::script`) and interpreter (`hs_engine::script`): `on` handlers,
  `put`/`set`/`get`/`go`/`send`/`pass`/`exit`/`return`, `if`/`else if`/`else`, `repeat` (forever,
  times, while, until, with), `global`, `answer`, `show`/`hide`, arithmetic commands, calls with
  arguments, and host statements (`query`, `extract`, `copy file`, `write`, `read file`,
  `get url`); runaway loops stop after a million turns.
- Visual action blocks in the inspector (eight kinds) for widgets and cards; `logic.set` /
  `logic.get` for any object, refusing scripts that do not parse.
- Desktop host (`hs-host-desktop`): files, ZIP extraction (zip-slip refused, payloads from the
  stack's media), the stack's SQLite database, HTTP; permissions granted only by the person
  (File > Permissions, or the prompt for a stack's `requests`).
- Plain-English rules: a sentence on the Logic Card is stored as a rule waiting for actions;
  `logic.pending` lists them for an MCP agent, which fills them in with `logic.set`.
- Open: the offline English fallback (Crew module `english`: contract accepted 2026-12-14, in
  lane B).

## Step 5: templates and export (done, sync open)

- `examples/installer.toolstack`, `examples/inventory.stack`, `examples/arcade.stack`, written by
  `stack-cli example` through engine commands and played end to end by tests.
- `apps/player` (`hyperspace-player`): the stack alone in Browse mode, fitted to the window,
  saving its data on close; the `player` profile (size-optimised, stripped).
- `stack-cli build --target windows`: the player with the `.stack` appended and a trailer
  (`hs_format::bundle`); on first start the program copies its stack to
  `%LOCALAPPDATA%\HyperSpace\apps`.
- Open: the GitHub and Google Drive adapters behind `CloudSyncProvider` (stubs today).

## After Step 5 (2026-12-14, overnight)

Done:
- Plain-English rules through MCP (`logic.pending`, `logic.set`); `cardOpen` / `cardClose`
  accepted for `openCard` / `closeCard`; Edit to Browse sends `openCard`.
- Drag a widget into or out of a frame (`widget.reparent`); new widgets cascade; background and
  stack scripts in the inspector; parsed scripts cached.
- The Crew's `formula` (Kimi) replaced the PA reference; the Crew's `script_lex` (Deepak)
  replaced the stand-in tokenizer; chunk expressions; `the ticks` and `the seconds`.
- A 47-point test pass for a person.

## 2026-12-14, day

Done:
- Sound: `play "name"` plays one of the stack's media (WAV, MP3, Ogg Vorbis, FLAC; extension
  optional), `play stop`, `beep`; the Play sound block. rodio on its own thread in
  `hs-host-desktop`, with the permissive pure-Rust decoders (hound, lewton, claxon) rather than
  the MPL Symphonia ones; MP3 through Symphonia's MP3 decoder alone (added the same day). A sound that is not allowed, or a machine with
  no output, is silent; a sound the stack does not have is an error.
- Media commands (`media.list`, `media.add`, `media.remove`, `media.play`) and File > Media in
  the editor (import, play, remove). Star Catcher carries a catch chime and a miss tone.
- OpenCode reached the model again; Gordon wrote the `english` contract, reference and 97 hidden
  tests.
- The outside engineering review compared point by point.
  Done from its list the same day: agents' rules are proposals until approved; a rebuilt program
  keeps its users' databases; "only if" conditions with Show message and Show or hide blocks;
  HTTP timeouts, a per-stack hosts list and ZIP caps; a trace in the Message Box; `stack.check`
  and build diagnostics; editor autosave and recovery; saves that never overwrite someone else's,
  a read-only MCP mode and revision checks.
- The Crew's `english` module (Qwen, Deepak's tests; contract and hidden tests by Gordon):
  `logic.english` and the inspector's Add box make working rules from sentences offline.

## 2026-12-17: the Visual Design & Style Guide

The owner's style guide, after the first test use: design objects first, widgets as
optional roles. The plan and its order: [DESIGN_GUIDE_PLAN.md](DESIGN_GUIDE_PLAN.md). Done in the first
slice: the editor's colours from the guide's tokens (the ArtCraft theme and craft-theme are gone);
roles on any object (`widget.role`: Make interactive, Detach behavior; a role owns its whole
bounds, shows a pressed state and gets the click); Group and Ungroup (Ctrl+G, Ctrl+Shift+G);
Convert to editable shapes for buttons; + Shape and + Control menus.

Second slice, the same day: the tool rail (Select first; shapes and prebuilt controls in
flyouts; text, image, frame), drag to draw with Shift/Alt/Ctrl and smart guides, click to place,
keys V R O L T K F; the `line` kind with end handles. The rail replaces the + Shape and
+ Control menus. The test pass, broken since 14 December by a half-deleted item, loads again.

## 2026-12-18: geometry, the plan's step 6

Polygon and star kinds in the shapes flyout; the path kind (`d`, SVG path data drawn fitted to
its frame); Convert to path; the pen (P) and point editing (double-click a path); fills of any
outline, concave or crossing, through `hs_geom::tess`, since egui fills only convex shapes.

Rotation, the same day: any object turns about its centre (a knob above the selection, Shift for
15° steps, or the inspector), its children with it; turned objects resize along their own sides,
hit and snap as they show, and keep their look through ungroup, moving between frames, copy and
point editing. Scripts read and set `rotation`.

Step 7, the same night: the canvas is a workspace round the card that pans and zooms (wheel,
middle-drag, Space+drag, the Hand tool; Ctrl+wheel about the pointer; Shift+1, Shift+2, Shift+0, + and -;
a zoom menu), and a stack opens fitted to its card. Objects outside the card show dimmed and stay
out of the running app. Dragging on empty space selects an area.

Step 8: fills and strokes as lists, linear gradients and drop shadows on any object, in the
inspector's Style section and through `widget.set`. Blend modes are not done: egui blends normally or
additively only.

Step 9: design tokens. Named colour and number tokens with a value per mode (light, dark, more)
or an alias; widgets bind their fill, stroke, text colour, sizes and spacing to them; switching the
mode restyles the stack. A starter set, a contrast audit, and DTCG JSON import and export.

Photos: `hyperspace --photos plan.json` takes screenshots of the real editor from a plan, so work can be checked by eye; `examples/design.stack` is the guide's acceptance card.

Step 10: components. Any object or group becomes a component; instances follow it and keep their own words, colours and sizes as overrides; reset and detach.

Step 11: checkbox, toggle, slider, text input and list are roles on design objects: a state shown through named parts, used in Browse mode and by scripts; prebuilt ones made of shapes in the controls flyout. Align and distribute, written by the Crew (`hs_geom::align`).

Step 12: text wraps, with line height, letter spacing and styled runs; image objects draw their pictures with fill, fit or stretch, a focal point and a crop; SVG import as editable paths, reporting what it leaves out (the Crew's SVG reader and shape import). The guide's twelve steps are done but blend modes.

Next: bold text (needs a bold font); text from SVG files; blend modes (the owner's call).

## 2026-12-18, morning: from the research

From [the no-code builders report](research/no-code-builders-2026-12-18.md): a web player
(`cargo run -p xtask -- web`, then `stack-cli build --target web`: one HTML file); pins, so objects
follow a resized frame or card; Swap instance and an instance's texts in the Components panel;
Import data (CSV or JSON into the stack's database); Import library (another stack's tokens and
components, updated by importing again); the stack file format published as
[FILE_FORMAT.md](FILE_FORMAT.md). Rules already undo on failure.

Afternoon: variant sets. Components share a set and give values for its properties
(`state=Hover`); + Variant adds the next of Default, Hover, Pressed, Disabled below a main; an
instance's panel picks its variant and keeps its own changes, matched by part name; Browse mode,
the player and the web page draw the Hover, Pressed and Disabled variants of a button as it is
used; an object with a role can be disabled (inspector, or `set the enabled of … to false`). Photo
plans can hover and press.

Then live data sources: File → Data sources… names web addresses whose JSON or CSV fills tables of
the stack's database (`path` picks the rows out of a reply). The editor and the player fetch them
on their own threads when Browse mode starts and every so many seconds, so a slow server never
stalls the app; the card gets `dataChanged`, so a rule can query the table again. Rules have a
Refresh data action and scripts `refresh data "name"`. Network access and the stack's hosts list
still decide what may be reached.

Then component properties and slots: a part of a main is exposed under a name (its words, its
picture, or whether it shows), each instance sets it in the Components panel, and scripts and
rules use it as the instance's own property; a frame or group of a main can be a slot, which each
instance fills with objects of its own (and only a slot takes new content inside an instance,
where before it vanished at the next rebuild). The design example's fifth card shows both.

Then saving in the web page: what a visitor does is kept in their own browser soon after each change,
with Download a copy, Start over and the earlier copy in a small menu. Two tabs never write over each
other, and a new version of the page takes over what was typed, ticked and picked. The web page now
runs a stack's `startUp` like the Windows player, and closing the Windows player keeps a field
still being typed in. Still open from the research: sources that need sign-in headers or POST (built
later, see below), and swapping nested instances through a property.

A second comparison, [Roblox Studio, Scratch, ToolJet and Node-RED](research/roblox-scratch-tooljet-node-red-2026-12-18.md),
looks at making an app work and seeing why it doesn't. Its ten suggestions, in order, start with rules
that send and hear messages, keys and timers, then live values on the card.

Evening: that first suggestion. Rules send messages of the stack's own (to everyone on the card, or to
one object) and listen for them; they run when a key is pressed or let go, and every so many seconds;
a Wait block, and `wait` in scripts, runs the rest later without stopping anything else
(`hs_engine::cmd::clock`). Leaving the card, closing the app or going back to Edit mode finishes at
once what was still waiting, so nothing stays half done, and a page saved meanwhile is saved
finished. Ticks, keys and timers make no undo steps, and one that fails is put back on its own. A
rule's value can mention objects (`= the left of me + 10`). The sentence parser knows all of it, and
`stack.check` reports a message that nothing sends or nothing hears. The fifth example, `harbour`, is
made of sentences alone. Left for later: a value sent along with a message, and waiting until every
listener is done.

Then the second: watches (`hs_doc::watch`, `hs_engine::cmd::watch`). A property, a global, a data
source or an expression shows as a label on the card in the editor, live in Browse mode, and a number
can have a slider that sets it, one undo step a drag. They are saved with the stack, refer to objects
by id so a new name does not lose them, and are left out of built programs and web pages. Photo plans
can right-click.

Then the third: a ▶ beside each rule, action and script handler (`logic.try`,
`hs_engine::cmd::tries`) runs just that one, in Edit mode too. Its waits take their time there as they
would in the app; everything it changes in the stack, globals and the card shown included, is one
undo step, and what undo cannot reach (the database, files, a web service) is named. The engine notes
each step that runs (`Session::ran`), so the inspector lights up the blocks it shows in order: the
ground for a debugger that pauses and steps. An agent can try rules, but not its own proposals.

Then the fourth: data sources that sign in (`hs_doc::source`, `hs_engine::cmd::sign_in`,
`hs_runtime::secrets`): a token, a name and password, headers, and a POST with a body. The stack names
a secret, `{{weather key}}`; the person gives it, and it is kept in Windows Credential Manager for that
one stack file and server, so neither a changed stack nor an agent can have it sent elsewhere. A
running stack asks for a key it lacks, and again when the server refuses it. A source that fails
shows what was sent and what came back, secrets blotted out, and after five failures in a row it is
left alone until asked for. A web page cannot keep a secret, so `--target web` refuses a stack that
needs one. On the way: a reply still coming when another stack is opened no longer lands in that
stack's table of the same name, and the player fetches only after the person has answered the
permission question. Left for later: signing in from a rule's HTTP request block and from scripts, and
OAuth.

19 December: the fifth, errors an app can speak of itself (`hs_engine::cmd::failures`). What fails in
Browse mode is put back, and then `error` goes to the object it failed in and up its path, with what
went wrong and where. Nothing that fails while an error is told is told again, and what fails by the
clock is told once until it works. `openCard`, `closeCard` and `dataChanged` became steps of their own,
so one that fails no longer keeps a card from being opened or left. With it: expressions have
`contains`; a failing `tick` stops the card in the player instead of reopening it on every frame, and
leaves its reason in sight in the editor; a `startUp` that fails is said on the screen; a server a
stack may reach cannot send a request on to one it may not; and the inspector has rules for the
background and the stack, where there were only script boxes.

The sixth: versions with names (`hs_engine::cmd::versions`, `hs_format::version`). The stack as it is,
kept under a name and a note as a read-only file in a folder beside it; a window that shows any
version's cards and what is different now, object by object (`hs_engine::cmd::changes`); and a way back
that keeps today's stack first and can leave the data alone. Files only, no server, and each opens by
itself. An agent can keep and compare versions, not go back or delete. Each version is a whole copy:
sharing the pictures between them would save room and is left for when somebody misses it.

The seventh: libraries that say what changed (`hs_doc::library`, `hs_engine::library`). A stack remembers a
fingerprint of each part it took, so it can tell what the library changed since from what was changed
here: the first is offered, with a note, details and a picture of each side; the second is named and left
alone until the person asks for it. A library gives itself versions with notes. On the way, what an
import got wrong: properties, rules and nested instances pointed at the library's ids instead of this
stack's, pictures did not come along, and a token of the same name was overwritten without a word. And
a token's new value no longer passes for a change of every instance's own until the next command.

24 December: the owner's own account of what HyperSpace is for, and the first real use of the panel, which kept
nothing that was typed: since 18 December the ▶ buttons had asked the engine for an object's handlers in
every frame, any command counted as a change, and the panel read its boxes afresh after every change.
Commands that only look (`hs_engine::cmd::LOOKS`) no longer count as one, and a box being typed into is left
alone whatever changes. With it: a group shows its parts' words and colours under its name, words are typed
on the card after a double-click, Esc gives up what a box holds, Ctrl+Z in a box is the box's own, and tests
drive the whole editor with a pointer and a keyboard (`crates/ui-egui/src/hand.rs`), which none had done.

The same day, step 1 of the plan for the workspace, a panel you can use. It is made of sections
(`crates/ui-egui/src/sections.rs`) that fold and stay as they were left, in `HyperSpace\editor.json` under the
local app data folder (`settings.rs`); it lists only what is set and offers the rest behind + (`look.rs`: a test
draws every kind of object and holds what the panel offers against what makes a difference on the card). A group
of one shape and one text, as a ready-made button is, looks like that shape. The older kinds got what they never
had: a dropdown's choices, a slider's range, a table's columns and rows, every formula instead of the first.
Two faults went with it: taking away the last shadow, second fill or styled word did nothing, because a style
leaves an empty list out and the change was told by what it holds (`hs_doc::style::changes`); and a group made
bigger left its artwork behind (`hs_doc::pins::follow`: a group's parts scale with it, in instances too).

And step 2, the empty start (`crates/ui-egui/src/start.rs`): nothing but the frame tool until a frame is drawn
and says which screen it is for. There is no flag for it: a stack nobody has touched is empty, so undoing
everything comes back there. The screen is part of the stack (`hs_doc::screen`: its name, what it is worked with,
the edges its system keeps, the least side of something to press), chosen with `stack.screen`, which an agent has
too; `hs_engine::cmd::screen::remarks` says what on a card will not work there, for the marks on the card
(`screens.rs`), the panel and `stack.check` alike. Ready-made controls come big enough for the screen. Apple's
sizes are of the model named; Android's are common ones, as they differ from maker to maker.

And step 3, a card's three layers (`crates/ui-egui/src/band.rs`): its plan, its design and its logic, gone to by the
bands beside its picture in the list. The logic left the detail panel for one of its own (`logic_panel.rs`): a
section for each group or object, the selected one open, each with a switch. Being switched off (`Logic::off`)
covers what is inside, so it is asked in one place: whatever runs logic asks `hs_engine::cmd::switch`, not the
object. The plan (`hs_doc::Plan`, `plan_ui.rs`) is two texts for a card and each object so far. Three faults went
with it: a card in the list could be dragged but not clicked, since what is dragged lay over the picture; rules set
on a copy of a component were gone with the next change, and are now refused with the reason; and an agent's rules
written with `widget.set` did not wait for approval as those of `logic.set` do.

28 December: what the first test pass found. A drawing tool stays in hand, and Esc goes back a step at a time; the
text tool types where it is clicked. Things grow in proportion on request, letters, corners, outlines and shadows
with them (`widget.scale`, `hs_doc::pins::enlarge`). A picture that fits its box stands where it is told. A list of
what is on the card (`crates/ui-egui/src/outline.rs`), the front-most first, reorders and nests by dragging. The plan,
the design, the logic and a running stack each have a workspace of their own look (`surroundings.rs`), told apart by
pattern as well as colour. File > Make a program does what only the command line did (`program.rs`,
`hs_engine::cmd::release`), and leaves out the card that only holds what was taken from a library. Data files may have
tabs or semicolons between their cells. And `Update HyperSpace.cmd` brings HyperSpace up to date, with a way
back. Four modules for the next steps came from the Crew the same evening and wait for those steps to use them: the
search in the logic list (`hs_runtime::find`), merging (`merge`), what a table holds (`table_shape`), and the arrows
between cards (`hs_geom::arrows`).

On 29 December the code went public. GitHub tests every change and builds the programs (`.github/workflows/build.yml`),
and updating fetches the finished ones; `Rebuild HyperSpace.cmd` builds from the folder, as updating did for a day.

The same day, step 4: the logic list. `hs_engine::deeds` has everything a rule can do in the words people look for it by,
then what this stack can do by its own names, and `hs_runtime::find` searches it (`crates/ui-egui/src/finder.rs`; for
agents `logic.can`). What an action needs is picked from what there is (`needs.rs`). `hs_engine::written` turns a rule's
actions into the script language and back: each block and its words are run side by side in a test and must leave the
stack the same, and what does not come back the same is not offered. Requests other than a plain GET have no words yet.

And step 5, planning. A card's sheet (`hs_doc::sheet`, `crates/ui-egui/src/sheet.rs`) holds boxes, notes, links and
pictures; `hs_engine::map` finds what leads where in rules and scripts and adds what is only planned, and `map_ui.rs` draws
it, the arrows laid by the Crew's `hs_geom::arrows` and led round the cards in their way by `detour`. A request to an agent
(`hs_doc::ask`, `hs_engine::asks`) is written out by `brief`, and its answer is a list of commands in parts: tried on a copy
when it comes in, told in words by `told`, which compares the stack before and after instead of believing the agent, and
run only when a part is taken. Asks are not steps for Undo; what was taken from one is. Two of the Crew's members were
given a request about a made-up story and nothing else. Their answers failed on small things that are now
accepted (a card by its name, `true` for `"true"`), and what they had to guess is now in the request; one then
worked whole. A rule's condition can now read a global, which it never could.

Then the apps. Five models of the Crew and a small Claude made eleven of them from a person's plan
([examples/agents](../examples/agents/README.md)), and the first ten all broke at the first press, though every answer had passed
the check. What came of it: the script language has what models and people write from habit ([SCRIPTS.md](SCRIPTS.md)); `stack.check`
reads every expression for names, objects and functions that are not there (`hs_engine::cmd::names`) and measures words against
their boxes with a table of the font's widths (`hs_doc::words`, `cmd::fit`); what is set on a control goes to the part
of it that shows it (`hs_engine::looks`); refusals show the expression and what was expected; and a request shows the logic the
stack has already. A test opens every card of the eleven and lets time pass. Then they were asked what is missing:
[plans/CREW_REVIEW.md](plans/CREW_REVIEW.md). The owner agreed with all fourteen proposals and added fonts.

The same evening most of them. An answer that builds something is used before the person sees it (`hs_engine::tryout`: every card
opened in a copy with no way out, fields typed in, everything pressed; the failing line and what its globals held go back to the
agent). What `stack.check` finds is marked on the card and listed (`crates/ui-egui/src/check.rs`), now with words too pale for what
is under them (`cmd::fit`). *Build it* for many cards is asked in stages (`hs_doc::ask::stages`). `touches` in scripts and rules.
An agent sees: the editor's own drawing code paints a card, and the triangles are filled in by hand
(`crates/ui-egui/src/snapshot.rs`), so no window and no graphics card is needed; `see_card` over MCP, `card.picture` into a
file, and pictures beside every request.

Scripts wait for an answer: `ask` and `answer … with "Yes" or "No"` park the rest of the script or rule as `wait` does, until
`browse.reply` brings what the person typed (`cmd::clock`). And a handler that gives a value back can be a part of one: the calls in
a statement are run before it, and what they gave stands in their place (`script::Call`).

And fonts. A style names a family, a weight and a slant (`hs_doc::fonts`); which file that is, `hs_engine::fonts` finds among those
the stack carries in `media/fonts/` and those installed, whose names and widths `hs_format::font` reads. The editor gives egui
only the fonts that are drawn (`crates/ui-egui/src/fonts.rs`). A font without bold letters is drawn thicker. A finished program
takes the files along (`fonts::pack`). How fonts are found and listed follows the Craft libraries' font catalogue.

Step 6, data in and out. Whatever a table comes from, it ends as rows of text and is judged from there
(`hs_runtime::table_shape`): `crates/sheets` reads Excel's files through the Craft libraries and OpenDocument's by itself, and says
each cell as it is read, a date as a date. It is lent to the session by the editor and `stack-cli` (`Session::reader`), so the players do
not carry it. `data.look`, `data.take` and the window (`crates/ui-egui/src/intake.rs`) share one plan of what is taken as what.
Numbers are read a column at a time, for `1.234` alone can be two things. A column written with two places is made as
`DECIMAL(12,2)`, so that 48.5 is written `48.50` in a letter. `rows.make` fills a copy of a card for each
row (`hs_runtime::merge`) and has it drawn by the same code that draws for agents; a PDF takes a PNG's packed pixels as they are
(`hs_engine::pdf`). The chart (`hs_render::chart`) has one scale, thin marks and eight colours in a fixed order.

Step 7, windows. A window is a frame with `window` (`hs_doc::window`), not a kind of its own, so everything that works on
frames works on it. Whether one is open lies beside the document: it is never saved and is no step for Undo. Layout places the
open ones last (`CardLayout::windows`) and drawing puts them over the rest, with the darker card before one that dims; so the
players, the web page and the pictures for agents have them without a line of their own. `hs_engine::cmd::windows` opens and
closes, and reads scripts and rules backwards for what opens a window and whether anything closes it. A click beside one
is the front end's (`press_beside` in `crates/ui-egui/src/windows_ui.rs`): it closes the window and does nothing else. On the way: a
command from a terminal, the control channel, MCP or the Message Box says when it is given a name it does not know
(`Session::execute_written`); before, that was passed over in silence.

PDFs, out and in (`crates/pdf`, on Krilla and Hayro as the Craft libraries keep them). A page is handed over as what is on it with
every letter at its place (`hs_render::page`): the front end makes it, because it alone knows where its letters stand
(`crates/ui-egui/src/printed.rs`), and neither knows the other. egui says where a letter is but not which sign of the font it
became, so its shaper is asked once more, for "ffi" may be one sign. Only shadows are pictures. The other way round, letters and
lines come in with their places and `tables.rs` finds what is a table; its tests are letters at places, not files. A test
writes a card as a PDF and reads its words out of it again.

Notes pinned to the design, the first idea taken over from FireCanvas. A note (`hs_doc::note`) names its object and a spot as parts of
that object's size, so moving, growing and turning need no line of code. *Do what my notes say* is a fifth wish, with the
commands and the checks of *Build it* and one more (`asks::unanswered`): every note asked about is answered, and a part that
changes something says for which note. Taking the last part that waits for a note ticks it off in the same step for Undo. The
agent gets a second picture of the card with the pins on it (`Show::Noted`), drawn by the editor's own `notes::pins`.
Three of the Crew's members were given notes as a person writes them (*a bit more fun*, *which currency is this?*). Their
first answers worked and did not fit: new buttons were blue on a green card, for a request had never said what things look
like. Now it does, for every request that makes something (`brief::looks`), and the same notes gave buttons like those beside
them. A question used to become a change; now it is answered in words. One answer passed the try-out with a broken button: the app
wrote *Only you* into a field, and the try-out typed over it before it pressed. Now it presses the card as it opens, then with
only the empty fields filled in, then with all of them (`tryout::explore`).

Step 8, connections (`hs_doc::connection`, `hs_engine::programs`, `crates/host-desktop/src/programs.rs`). A program is started from the file
it was found as, with what it is given one by one, so no shell reads what somebody typed. The first test with a batch file showed the
exception: it has a shell behind it, and a value with `"` and `&` in it ran a command of its own. A batch file is given no such thing now.
What was allowed goes with the SHA-256 of the stack's file. Bytes become lines in one place (`Lines`): in pieces, with a carriage
return that begins the line anew, a question without a line end, the letters of older Windows programs, and the colours of a
terminal taken out. A rule that waits for a program is parked as one that waits for an answer. An ending with a number other than 0 is a
failure only when something was said about trouble. Nothing in the engine waits: its tests have a stand-in for programs, and the
host's and the editor's use those every Windows has. Typing to a running program by an automatic hand found that the
box lost the keys as soon as the program answered. The Craft libraries were of no help here: they start no programs.
The example `computer` is played through by a test with the real `tasklist` and `ping`.

**What comes next is in [plans/WORKSPACE.md](plans/WORKSPACE.md)**: the workspace as three layers, plan, design
and logic. The list below is from before it.

Next, roughly in order (re-ordered by the first comparison):
- Files limited to the stack's folder and folders the person picks, read and write apart.
- Debugger: pausing and stepping, after the trace and the watches.
- Run a built program on a clean Windows user profile (the review's Gate 4 evidence).
- Scripts: user functions in expressions, `the date` / `the time`, table row clicks (`the clickedRow`).
- Editor: reorder children of an Auto Layout frame by dragging; multi-card selection in the sorter.
- Sync: real GitHub and Google Drive adapters behind `CloudSyncProvider` (need sign-in).
- Android: a front end painting `hs-render` display lists over L0-L5 as they are.