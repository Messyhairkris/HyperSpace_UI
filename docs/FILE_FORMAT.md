# The `.stack` file format (format 1)

A stack that works with this computer is the same file with another ending, `.toolstack`, and `worksWithComputer` in its
`stack.json` (*Connections*, below).

A HyperSpace stack is one file that belongs to whoever has it. This page says what is inside, so
any program can read or write one without HyperSpace, and so a stack outlives the editor. The
code that reads and writes it is `crates/format` (`hs_format::read`, `hs_format::write`); the
document model is `crates/doc`.

## The container

A ZIP file, written deterministically: the same stack always gives the same bytes.

| Entry | Compression | Contents |
|---|---|---|
| `mimetype` | stored, **first** | `application/vnd.hyperspace.stack+zip` (no newline), so a file can be recognised as EPUB and ODF files are |
| `stack.json` | deflate | the stack: cards, objects, logic, tokens, components (below), pretty-printed |
| `data.sqlite` | deflate | the stack's own database (SQLite 3), when it has one |
| `media/<name>` | stored | pictures, sounds and other assets, by name (`media/landscape.png`, `media/sounds/click.wav`). Those in `media/fonts/` are fonts the stack carries (`.ttf`, `.otf`, `.ttc`); what they are called is read from the files |

Every entry has the timestamp 1980-01-01 00:00 and the same permissions. Readers should refuse a
file whose first entry is not `mimetype` with that value, more than 20,000 entries, a
`stack.json` over 64 MB, a database over 2 GB, a media file over 1 GB, or a media name that
leaves `media/` (`..`, absolute paths).

A **built program** (`stack-cli build --target windows`) is the player followed by these bytes:
`[player][stack file][stack length, u64 little-endian][magic]` (`crates/format/src/bundle.rs`).
A **web page** (`--target web`) holds the stack as base64 inside the HTML. What a visitor changes is
kept in their browser as a whole stack file: IndexedDB database `hyperspace`, store `stacks`, under
the page's path (and the path followed by `#earlier` for the copy before it), as
`{ build, stack, at, stamp }`. `build` is the FNV-1a hash of the stack the page was built from, so a
copy from another version of the page is recognised.

## `stack.json`

JSON with camelCase names. Fields at their default value are left out; readers fill them in. Ids
are whole numbers from one counter (`nextId`), unique across the whole stack and never reused.
Colours are `"#rrggbb"` or `"#rrggbbaa"`; lengths are points (logical pixels), angles degrees.

```
{
  "format": 1,                       // readers refuse a larger number
  "name": "Design objects",
  "cardSize": {"width": 900, "height": 600},
  "font": "Georgia",                 // of all words that have none of their own
  "backgrounds": [Background],
  "cards": [Card],                   // in stack order
  "sections": [{"id", "name", "startsAt": card id}],
  "logic": Logic,                    // the stack's own script and rules
  "worksWithComputer": true,         // it may start programs and use files; left out: it may not
  "connections": [Connection],       // the programs it may start (below)
  "calls": "mine.ahk",               // the file with its own calls, written in AutoHotkey (below)
  "requests": ["files"|"network"|"database"|"audio"],  // asked of the person, never granted
  "hosts": ["api.example.com", "*.example.com"],       // the only web hosts it may reach
  "tokens": Tokens,
  "components": {"<component id>": {"name", "main": widget id, "library"?: name, "set"?: name,
                                    "variant"?: {"state": "Hover"},
                                    "properties"?: [{"name", "kind": "text"|"image"|"visible", "part": widget id}]}},
  "sources": [{"name", "url", "table", "path"?, "every"?: seconds, "method"?: "POST",
               "headers"?: [{"name", "value"}], "body"?, "signIn"?}],       // live data (below)
  "releases": [{"version", "note"?, "at", "mark"}],      // its versions as a library (below)
  "libraries": [Library],                                // the libraries it uses (below)
  "nextId": 109
}
```

**Background**: `{id, name, fill, widgets: [Widget], logic}`: objects every card on it shows.
**Card**: `{id, name, background, widgets: [Widget], overrides, transition, marked, logic, plan}`.
`overrides` holds this card's own values for its background's objects
(`{"<widget id>": {"text": "…"}}`); `transition` is `{kind: cut|dissolve|push|morph, durationMs}`.

### Widget (every object)

| Field | Meaning |
|---|---|
| `id`, `name` | |
| `kind` | `frame`, `group`, `rectangle`, `ellipse`, `line`, `polygon`, `star`, `path`, `text`, `image`, and the classic controls `button`, `field`, `checkbox`, `slider`, `dropdown`, `table`, `chart`, `media`, `canvas` |
| `frame` | `{x0, y0, x1, y1}` relative to its parent (the card for a top-level object) |
| `rotation` | degrees clockwise about the frame's centre, in (-180, 180] |
| `style` | `fill`, `stroke`, `strokeWidth`, `cornerRadius`, `textColor`, `fontSize`, `textAlign` (left, center, right), `opacity` (0 to 1), `fills` (more fills over `fill`: `{"solid": colour}` or `{"linear": {"angle", "stops": [{"at": 0..1, "color"}]}}`), `strokes` (`[{color, width}]`), `shadows` (`[{color, x, y, blur, spread}]`), `lineHeight` (times the font size, default 1.25), `letterSpacing`, `font` (a family by name; without one the stack's `font`, and without that the letters HyperSpace brings along), `fontWeight` (100 to 900, default 400), `italic`, `underline`, `spans` (text runs: `[{start, end, color?, size?, italic?, underline?, bold?}]`, in characters) |
| `props` | what the kind needs: `text`; `label`; `d` (a path's SVG path data, drawn fitted to the frame); `sides`; `points` and `ratio`; `rising` (a line from bottom-left); `media`, `fit` (fill, fit, stretch), `focusX`, `focusY`, `cropLeft`, `cropTop`, `cropRight`, `cropBottom` for an image; a role's state (below); and anything a person or script adds |
| `children` | for frames and groups |
| `layout` | Auto Layout of a frame's children: `{mode: horizontal|vertical, gap, padding, mainAlign, crossAlign, wrap}` |
| `window` | a frame that opens over the card and closes again: `"popUp"`, `"dropdown"`, `"side"`, or `{kind, edge, dims, clickAway}` (below) |
| `widthSizing`, `heightSizing` | `fixed`, `hug`, `fill` |
| `pins` | `{horizontal, vertical}`: `start`, `end`, `both`, `center`, `scale`: how it follows its container when that changes size |
| `visible`, `locked` | |
| `role` | what it means to a running app: `button`, `link`, `checkbox`, `toggle`, `slider`, `textInput`, `list` |
| `logic` | `{script, rules, formulas, off}` (below) |
| `plan` | what is written about it while it is made: `{purpose, behaviour}`, plain words, each left out when empty |
| `tokens` | properties bound to design tokens: `{"fill": token id, "fontSize": token id}` |
| `instanceOf`, `overrides`, `master`, `slot` | components (below) |

An object with a role takes no clicks while `props.enabled` is false.

**Roles keep their state in `props`** and show it through children found by name: checkbox and
toggle `checked` (parts `On`, `Off`); slider `value`, `min`, `max`, `step` (`Track`, `Fill`,
`Thumb`); text input `text` (`Text`, `Placeholder`); list `items`, `selected` (`Items`,
`Highlight`).

**Windows.** Only a frame that stands on the card or its background itself can have `window`. `popUp` opens where its `frame`
is; `dropdown` under the object it was opened for (over it where there is no room), or at its own place when there is none;
`side` along `edge` (`left`, `right`, `top`, `bottom`; default left), as long as that edge and as thick as its `frame`.
`dims`: what is behind it is darker and takes no clicks (default true for `popUp` and `side`). `clickAway`: a click beside
it closes it, and Esc (default true). Whether a window is open is never saved: a card is come to with all of them
closed, and leaving it closes them. Open ones are drawn over everything else, the last opened on top. A reader that does not
know `window` shows it as a frame.

### Watches

`watches` (left out when empty) are the values the person building the stack keeps in sight:
`{watch, x, y, slider?}` with `watch` one of `property` (`object`: widget id, `property`), `global`
(`name`), `source` (`name`) or `expression` (`text`, and `card` when it is about that card's objects).
`x` and `y` are the label's place in card units, `slider` the lowest and highest number it sets. They
are no part of the app: `stack-cli build` leaves them out, and players ignore them.

### Logic

`script` is HyperTalk-style text (`on mouseUp … end mouseUp`). `rules` is a list of
`{event, key?, every?, english?, condition?, actions: [Action], enabled}` (a rule an agent wrote
stays switched off until the person approves it). `event` is `mouseUp`, `mouseDown`, `change`,
`keyDown`, `keyUp` (with `key`: `"Space"`, `"Left"`, `"A"`; left out, any key), `shortcut` (with `key`: `"Ctrl+Alt+H"`, heard whatever
program is in front: the keys held, in the order Ctrl, Alt, Shift, Win, and the one pressed), `programSaid`, `programDone` (with `key`: the name
of a connection; left out, any), `timer` (with `every`,
in seconds), `openCard`, `closeCard`, `openWindow`, `closeWindow`, `startUp`, `dataChanged`, `error`, `tick`, or a message name of the
stack's own (`"Ball kicked"`; capitals and spaces do not count when names are compared). Each action
is tagged by `do`: `goToCard`, `setProperty`, `runQuery`, `copyFile`, `extractArchive`, `httpRequest`,
`playSound`, `refreshData` (`{source}`, empty for all), `showMessage`, `setVisible`, `openWindow` (`{window, toggle?}`, an object;
with `toggle` it closes one that is open), `closeWindow` (`{window?}`; without, the one it is in), `sendMessage`
(`{message, to?}`; without `to`, everyone on the card), `wait` (`{seconds}`, a number as text or a
formula: the actions after it run later, or at once when the card is left first), `ask` (`{question, given?, into?}`: the
actions after it run once the person has answered, and not at all after Cancel), `startProgram` (`{program, wait?}`, the name of
a connection; with `wait` the actions after it run once it has ended, and not at all when it failed), `tellProgram` (`{program,
text}`), `stopProgram` (`{program}`), `waitUntil` (`{condition}`, written as a rule's own: the actions after it run once it holds, and not
at all when the card is left first), `call` (`{call, give?}`, a function by its name with what it is given, formulas among it), `script`. `formulas` maps a
property to an expression: `{"text": "= count * price"}`. A click or any other message runs as
one step: if an action fails, everything the step changed is put back.

`off: true` (left out otherwise) means the person has switched this logic off: none of it runs, nor that of
anything inside: a group's parts, everything on the card or the background. The stack's covers only the stack's
own. A runtime passes such an object by as if it had no logic, and leaves what its formulas last gave.

### Plans

A card's and an object's `plan` is for the people and agents who make the stack. It is no part of the app:
`stack-cli build` leaves it out, with the media nothing else uses, and players ignore it.

`{purpose, behaviour, leads: [{to: card id, when, transition}], sheet: [Item], place: [x, y]}`, each left out when empty.
`leads` says which cards it should lead to, `when` in plain words. A card's `sheet` has what was put on it, the
front-most last, and `place` is where the card was put on the map of all cards.

**Item**: `{n, what: "box"|"note"|"link"|"picture", frame, name, is, text, purpose, behaviour, leads, address, media, crop,
byAgent}`. `n` is its number on this sheet. `frame` may lie beside the card. `is` says what a box is going to be:
`button`, `text`, `textInput`, `checkbox`, `toggle`, `slider`, `list`, `picture` or `area`; left out: not decided. `crop` is the
part of the picture that is meant: left, top, right and bottom, as parts of 1.

The stack's `asks` are requests to agents and their answers: `{n, wish: "look"|"fill"|"design"|"build"|"notes", words, cards, notes, answer:
{says, parts: [{title, says, card, notes, run: [{do: command, with, as}], fate: "waiting"|"taken"|"left", made}]}}`. No `cards`: all of
them. A part's `run` is done only when a person takes it; `made` then has what its steps made, by the names in `as`. They
are left out of a built app too.

Its `notes` are what somebody wants changed, pinned to what it is about: `{n, card, on, at, text, reply, done, byAgent}`. `n` is the
note's number, which no other of the stack has. `on` is an object's id; left out, the note is about the card itself. `at` is the
spot, across and down, as parts of 1 of that object or card. `reply` is what an agent said to it, `done` whether it is ticked off.
An ask with the wish `notes` names those it is about; a part names those it is for, and taking the part ticks them off. A
note whose object is gone is kept. A built app has none of them.

A request also goes into a folder beside the stack, `Name.asks`: `1.md` (the request in words), `1.stack` (the stack as it was
then), and what comes back, `1.answer.json` (`{says, parts}`, as above) or `1.trouble.txt` (why an answer could not be used).
HyperSpace takes the files away with the request.

### Tokens

```
"tokens": {
  "modes": ["light", "dark"], "mode": "light",
  "tokens": {"<token id>": {"name": "color/surface/base", "kind": "color"|"number",
             "values": {"light": "#ffffff", "dark": "#202833"}}}
}
```

A value is a colour, a number, or `{"alias": token id}`. Bound properties also hold the resolved
value, so a reader that ignores tokens still draws the stack correctly. Tokens import from and
export to the W3C Design Tokens format (`token.import`, `token.export`).

### Components

`components` names each component's **main**, an ordinary widget somewhere in the stack. An
**instance** is a widget with `instanceOf: component id`; its descendants each have `master`: the
id of the main's widget they mirror. `overrides` on the instance holds what it changes, by the
main's widget id: `{"<id>": {props?, style?: {just the changed style fields}, visible?, tokens?,
size?: [w, h], off?}}`. An instance's logic is its main's; `off` switches it off in this one. Instances are stored fully drawn, so a reader that ignores components still
draws them; HyperSpace rebuilds them from their main and overrides after every change.

A component with `library` came from another stack of that name ([Libraries](#libraries)): its main sits
on the card `Library: <name>` unless the person moved it.

**Properties.** A component's `properties` name parts each instance sets: a `text` property is the
part's `text` (a button's or checkbox's `label`), an `image` property its `media`, a `visible`
property whether it shows. The values are ordinary overrides of those parts, so a reader that
ignores properties loses nothing; scripts and rules read and set them as the instance's own
properties by name (`set the Title of group "Ada's card" to "Ada"`); names every object has already (`name`, `visible`, `x`, `width` and the like) are refused.

**Slots.** A frame or group in a main with `slot: true` is filled by each instance: an instance's
copy of it holds children of its own (with no `master`), which replace the main's children there;
with none, it shows the main's. Only a slot takes new content inside an instance.

**Variant sets.** Components with the same `set` are variants of one thing; `variant` gives each
its value for the set's properties (`{"state": "Pressed", "size": "Large"}`). An instance changes
variant by becoming an instance of another member (`component.switch`); its overrides move to the
parts with the same names. A set with a `state` property whose values include `Hover`, `Pressed`
or `Disabled` (also `over`, `down`, `inactive`, any case) is drawn in that variant while an
instance with a role is hovered, pressed, or has `props.enabled` false, in Browse mode only; the
file does not change.

### Libraries

A stack whose components and tokens others use says its versions in `releases`, the newest last:
`version` counts from 1, `note` says what is new, `at` is in seconds since 1970, and `mark` is the
fingerprint of all its parts at that moment. A stack that uses one remembers it in `libraries`:

```
{"name": "kit", "file": "../shared/kit.stack", "version"?: 2, "mark": "…",
 "components": [Taken], "tokens": [Taken], "media": {"<name>": "<fingerprint>"}}
Taken: {"name", "from": id in the library, "here": id in this stack, "theirs": fingerprint,
        "ours"?: fingerprint, "parts"?: {"<widget id there>": widget id here}}
```

`file` is the library's path from this stack's folder, with `/`; `~/…` from the person's own folder when
the way there would name it; or a full path, on another drive. `theirs` is what the library's part was
when it was taken. So a part is *changed in the library* when its fingerprint there is another now, and
*changed here* when its fingerprint here is neither `theirs` nor `ours` (which is there only when the two
differed from the start, as when this stack has its own picture of that name). `parts` pairs the
widgets of a main, so instances keep their overrides when the library moves or adds parts.

A fingerprint is the FNV-1a hash, 64 bits in hexadecimal, of the part without what differs between stacks
though nobody changed it (`crates/engine/src/library/prints.rs`). One that cannot be computed may be taken
as another: the part then reads as changed, and nothing is lost. `stack-cli build` leaves out `releases`
and `libraries`, and readers that show a stack ignore them.

### Data sources

Each of `sources` is a web address answering JSON or CSV. Each time it is refreshed, its
reply fills the table `table` of `data.sqlite`, made afresh so its columns follow the reply.
`path` picks the rows out of a JSON reply (`data.items`; a number picks from a list); without it,
the reply itself, or its first list of objects. `every` refreshes it that often while the stack is
in use; without it, when Browse mode starts and when a rule, script or person asks. After each
refresh the card in Browse mode gets the message `dataChanged` with the source's name. Fetching
needs the network permission, and when `hosts` is not empty the address must be one of them.

`method` is `GET` unless it says `POST`, which sends `body`. `signIn` is `{"kind": "bearer", "token"}` or
`{"kind": "basic", "user", "password"}`. **A key or password is never in the file.** Where one goes, in
`signIn`, a header's value, `body` or the part of `url` after the server's name, the file has its name
in double braces: `{{weather key}}` (letters, digits, spaces, `-`, `_` and `.`, at most 60 characters;
capitals do not count; braces round anything else are plain text). A reader asks the person for it,
keeps it outside the file, sends it only to the server (scheme, host and port) it was given for, and
does not follow a redirect with it.

### Connections

Each of `connections` is a program:

```
{
  "name": "Ping",                    // what rules and scripts call it by
  "program": "ping",                 // a name the computer knows, a whole path, or one from the stack's folder; never a blank
  "give": ["-n", "4", "{{Address}}"],// what it is given, one thing each
  "folder": "work",                  // where it works, from the stack's folder
  "manner": "talks"|"opens",         // left out: it does something and ends
  "say": "…",                        // what it is told first
  "atStart": true, "every": 60,      // it starts by itself, and again so many seconds after its end
  "into": 12, "newest": true,        // the object that shows what it says, or only the newest line
  "table": "log", "lines": true,     // the table that keeps it: CSV or JSON as a whole, or a row (at, said) for each line
  "errors": true                     // what it says on the way for errors counts as said
}
```

`{{Address}}` in `give` and `say` is a blank: what the object of that name on the card shown holds when the program is started, or
a global. The names follow the rules of a source's secrets. What stands there is one argument, or a part of one, and is never
read by a shell.

**A reader must not start a program unless** `worksWithComputer` is true, the file does not end in `.stack`, and the person has
allowed this very program with what it is given, its folder, its manner and what it is told first. HyperSpace keeps what was
allowed outside the file, with the file's path and the SHA-256 of its contents, and asks again when either is another. It
treats files in the same way, but asks for those each time.

`calls` is a file ending in `.ahk`, a whole path or one from the stack's folder. It is not a part of the stack. Its functions are called
by their names. The same holds for it as for a program, with its path in place of the program. Three more things are allowed by
themselves, once for each stack: to ask about other programs (`isRunning`, `windowOpen`, `windowInFront`, `windowTitle`,
`windowPlace`); to take their windows in hand (`windowToFront`, `windowSnap`, `windowMove`, `windowMinimize`, `windowOnTop`,
`windowClose`); and each `shortcut` a rule names. A reader must not watch the keyboard for one: it asks the system for it by name.

### Kept versions

The versions of `weather.stack` are in the folder `weather.versions` beside it, as
`001 As it came.stack` and so on: each a whole `.stack` file with one entry more, `version.json`, stored
second, right after `mimetype`:

```json
{"number": 1, "name": "As it came", "note": "…", "at": 1766102400.0, "cards": 5}
```

`at` is in seconds since 1970. A program that knows nothing of versions opens the file as the stack it
is, and what it saves has no `version.json`, so is a version no longer. HyperSpace makes these files
read-only and opens one as a copy without a file.

## Compatibility

- Readers must refuse `format` larger than they know, and must ignore fields they do not know.
- New fields arrive with defaults, so older stacks keep opening; `format` goes up only when an
  older reader would get a stack wrong.
- Every stack HyperSpace writes passes `Stack::problems` (unique ids below `nextId`, cards on
  backgrounds that exist, sections starting at cards that exist).
