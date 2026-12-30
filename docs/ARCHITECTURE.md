# HyperSpace architecture

HyperSpace is a HyperCard-style "software erector set" in pure Rust: design screens, organise
them as a stack of cards on shared backgrounds, and wire behaviour with visual rules, reactive
formulas and scripts. This document is the map; each crate's `lib.rs` has the detail.

## Layers

The workspace follows the Craft apps' layering (figcraft, deckcraft). A crate depends only on its
own layer or lower ones, and **nothing below L6 depends on egui, eframe, winit or glow**, so
L0-L5 build unchanged for an Android front end. `cargo xtask layers` checks both rules.

| Layer | Crate | What it is |
|---|---|---|
| L0 | `hs-geom` | Points, sizes, rects (kurbo via craft-geom), `Color`, `Insets` |
| L1 | `hs-doc` | The document: `Stack`, `Background`, `Card`, `Widget`, `Logic`, `Value` |
| L2 | `hs-layout` | Card layout in card coordinates, Auto Layout (the Crew's `flow` solver), hit testing, snapping |
| L3 | `hs-render` | A toolkit-free display list for a card; transition frames |
| L3 | `hs-format` | The `.stack` file: deterministic ZIP; bundles (player + stack) |
| L3 | `hs-sheets` | Excel and OpenDocument files as rows of text; only the editor and `stack-cli` link it |
| L3 | `hs-pdf` | Cards as the pages of a PDF, and the tables of a PDF as rows of text; only the editor and `stack-cli` link it |
| L4 | `hs-runtime` | Message paths, the `Host` trait and permissions, the fixed-step tick, `formula`, `recalc`, the script tokenizer and parser |
| L5 | `hs-engine` | `Session`, the `spec!` command registry with undo/redo, message dispatch, the script interpreter, formula recalculation, the JSON control channel |
| L6 | `hs-ui-egui` | The desktop editor and the player UI (egui 0.37, glow) |
| L6 | `hs-host-desktop` | The desktop `Host`: files, ZIP, SQLite (rusqlite), HTTP (ureq) |
| L6 | `hs-mcp` | The stdio MCP server (craft-mcp-server) |
| L6 | `hs-sync` | `CloudSyncProvider`; GitHub and Google Drive adapters |
| app | `apps/desktop` (`hyperspace`) | The editor executable |
| app | `apps/player` (`hyperspace-player`) | Runs one stack as an app; the base of `stack-cli build` |
| app | `apps/cli` (`stack-cli`) | New, info, validate, run, control, mcp, build, example |

`unsafe_code = "forbid"` and the panic-free lints (`unwrap_used`, `expect_used`, `panic`...) apply
to every crate, as in the Craft repositories.

## The document model (hs-doc)

- A **Stack** holds backgrounds, cards in order, card-sorter **sections** (a section runs from its
  `startsAt` card to the next section), stack-level logic, the card size and one id counter.
- A **Background** is a master layout (deckcraft's master/layout): its widgets appear on every card
  that uses it. A card may override a background widget's properties for itself (`overrides`):
  HyperCard's per-card background field text.
- A **Card** has a background, its own widgets, an optional **Transition** (cut, dissolve, push,
  morph) and a `marked` flag.
- A **Widget** has a kind (frame, group, rectangle, ellipse, line, polygon, star, path, text,
  button, field, checkbox, slider, dropdown, table, image, media, canvas), a frame relative to its
  parent (a polygon, star or path is drawn fitted to it: a path's `d` is SVG path data in any
  units, see `hs_doc::shape`), a `rotation` (degrees about its centre; layout turns it and its children through each placed widget's `transform`), a `Style` (fills, strokes and drop shadows as lists, fills solid or linear gradients: `hs_doc::style`),
  an optional **Role** (button, link: what it means to the running app, apart from its look),
  free-form `props`, children, optional **AutoLayout** (figcraft's model: direction, gap,
  padding, main and cross alignment, wrap) with Fixed/Hug/Fill sizing, a **Logic** card, and
  `tokens`: which style or layout properties are bound to which design token.
- The stack's **Tokens** (`hs_doc::tokens`): modes, the current mode, and named colour or number
  tokens, each with a value per mode or an alias of another token. A bound property stores the
  token's resolved value, so drawing never looks tokens up; `Stack::apply_tokens` rewrites every
  bound property after a token or the mode changes, and an edit by hand detaches it.
- The stack's **components** (`hs_doc::components`): each names its main widget, an ordinary
  widget in the tree. An instance's root has `instanceOf` and `overrides` (by the main part's id:
  props, single style properties, visibility, token bindings, size); its parts have `master`,
  the main part they mirror. After every command the session runs `components::sync`: what the
  command changed in an instance becomes an override, then each instance is rebuilt from its main
  and its overrides, its parts keeping their ids.
- **Roles** (`hs_doc::roles`): button and link take clicks; checkbox, toggle, slider, text input
  and list keep a state in props and show it through parts found by name (`On`/`Off`,
  `Track`/`Fill`/`Thumb`, `Text`/`Placeholder`, `Items`/`Highlight`). The session runs
  `roles::apply_all` after every command, after `components::sync`.
- A **Logic** card has three parts that can be used together: `script` (event handlers such as
  `on mouseUp ... end mouseUp`), `rules` (an event plus visual **Action** blocks such as Go To
  Card, Set Property, Run Query, Copy File, Extract Archive, HTTP Request, Play Sound), and
  `formulas` (`"text": "= count * price"`). `off` switches it off with everything inside
  (`Stack::switched_off_by`); the engine asks `cmd::switch` for logic that runs, never the object itself.
- A card and an object can have a **Plan** (`purpose`, `behaviour`, `leads`, a card's `sheet`): plain words and what is
  not made yet, for whoever makes the stack, left out of a built app. `Stack::asks` are requests to agents and their
  answers; an answer is a list of commands that nothing runs until a person takes a part of it (`hs_engine::asks`).
  `Stack::notes` are pinned to objects by id and by a part of their size, so they go where the object goes.

Serialisation is deterministic: ordered lists, `BTreeMap`s, ids from the stack's counter.

## Commands (hs-engine)

Every change is a command registered with `spec!(id, label, params_doc, history, run)`, the
figcraft pattern. `Session::execute(id, params)` runs it: a `history` command that changes the
stack is one undo step (snapshot undo, 200 deep); a failing command leaves the session exactly as
it was. The UI, the Message Box, `stack-cli run`, the JSON control channel and the MCP server all
dispatch the same ids, so whatever a person can do, an agent can do. `session.commands` lists
them with their parameter docs.

Commands today:

| Area | Commands |
|---|---|
| stack | `stack.info`, `stack.get`, `stack.set` |
| card | `card.new`, `card.go`, `card.rename`, `card.move`, `card.delete`, `card.duplicate`, `card.setBackground`, `card.mark`, `card.transition` |
| background | `background.new`, `background.set`, `background.delete` |
| section | `section.new`, `section.rename`, `section.delete` |
| widget | `widget.add`, `widget.set`, `widget.delete`, `widget.select`, `widget.duplicate`, `widget.nudge`, `widget.arrange`, `widget.copy`, `widget.paste` |
| browse | `message.send`, `browse.set`, `browse.tick`, `script.run`, `logic.set`, `logic.get`, `logic.list`, `logic.switch` |
| plan | `plan.set`, `plan.get`, `plan.draw`, `plan.change`, `plan.erase`, `plan.lead`, `plan.place`, `plan.make`, `plan.map` |
| notes | `note.pin`, `note.change`, `note.remove`, `note.list` |
| requests | `plan.ask`, `plan.asked`, `plan.answer`, `plan.take`, `plan.leave`, `plan.unask` |
| session | `mode.set`, `edit.undo`, `edit.redo`, `session.commands`, `file.save`, `file.open` |

The editor commits a gesture as one command: a drag of several widgets is one `widget.nudge`, a
resize one `widget.set`, a colour-picker or slider gesture one `widget.set` when the mouse button
is released, so each is one undo step.

## The `.stack` file (hs-format)

A ZIP container, byte-for-byte reproducible:

| Entry | Compression | Contents |
|---|---|---|
| `mimetype` | stored, first | `application/vnd.hyperspace.stack+zip` |
| `stack.json` | deflate | the `Stack`, pretty JSON, `format` = 1 |
| `data.sqlite` | deflate | the embedded database, when there is one |
| `media/<name>` | stored | assets, in name order |

Every entry has the 1980-01-01 timestamp and 0644 permissions. Reading checks the entry count
(craft-zip) before parsing, caps entry sizes, refuses names that could escape `media/`, and
refuses a `format` newer than the build. Saving goes through a temporary file and a rename.

## Messages and the runtime (hs-runtime, hs-engine)

`message_path` gives the HyperTalk order: the widget, its enclosing groups from the inside out,
the current card, its background, the stack. A background widget's message also passes through the
current card. On each object of the path a script handler (`on mouseUp`) runs first and may `pass`
the message on; otherwise the object's enabled rules for that event run their action blocks.

Scripts are parsed in L4 (`hs_runtime::script`, tokens from `script_lex`) and run in L5
(`hs_engine::script`), because running them changes the stack. An expression is the formula
language: the parser lifts object references (`field "total"`, `the label of me`) out as
placeholder names, so `hs_runtime::formula` only ever evaluates names. Widget formulas
(`= qty * price`) are re-evaluated after every command in `recalc` order, inside the same undo
step; a command that fails, a script error or a runaway loop changes nothing.

Everything outside the stack (files, archives, SQLite, HTTP, audio) goes through the `Host`
trait, gated by `Permissions` per capability. The session makes its host with a factory the front
end installs (`hs_host_desktop::factory` on desktop); `DenyAll` is the default. Permissions are
set only by the front end on the person's say-so (File > Permissions, or the prompt for a stack's
`requests`): no command can grant them, so neither a script nor an MCP agent can give itself file
or network access, and opening another stack goes back to the safe set (own database, sound).

Programs have one gate more. `Session::may_reach_out` asks two things: that the stack says it works with this computer, and that its file is
not named as one that only plays; without both, the host is made without files and programs, whatever was granted. Each
connection (`hs_doc::connection`) is allowed by itself: `Session::allow_program`, for front ends only, keeps what
`Connection::agreed` says of it, everything the person saw, through `hs_runtime::grants::Grants`. On the desktop
(`hs_host_desktop::grant_store`) that is kept with the SHA-256 of the stack's file, so a file somebody else has changed asks anew.
`hs_engine::programs` starts, hears and ends them without ever waiting: a front end calls `poll` on each frame and runs
`connection.listen` when there is something. What wanted a program that nobody has allowed yet waits for the
person like a question; where there is nobody (`Programs::somebody`), as in a try-out, over MCP and on the command line, it is
refused. `hs_host_desktop::programs` starts from the file it has found, with the arguments one by one, reads on threads of its own
into a channel with an end to it, and ends a program with all it has started.

Keys and passwords are the same: `Session::keep_secret` is for front ends only, never a command, and
nothing hands one back. `hs_runtime::secrets::Secrets` is where they are kept, by stack file, server
and name: Windows Credential Manager on the desktop (`hs_host_desktop::secret_store`), memory in tests,
photos and a stack not saved yet. They meet the request in `hs_engine::cmd::sign_in::request`, and
whatever is said of it afterwards goes through `mask` in the same file.
`FixedStep` turns frame times into whole `tick` steps (60 Hz, at most five per frame).

## The player and bundles

`apps/player` runs one stack in Browse mode with the editor's canvas code and nothing else.
`stack-cli build --target windows` writes `[player][stack][length][HSSTACK1]`
(`hs_format::bundle`); the program finds its stack at its own end, copies it to its data folder on
first start, and saves its data back there on close.
## Mobile and cloud readiness

- L0-L5 use only `std` plus serde, kurbo, zip and the Craft libraries: no windowing, no threads
  required, file access only in `hs-format::save`/`load` (which work on Android too).
- `hs-render` produces a display list any front end can paint.
- `hs-sync::CloudSyncProvider` is the sync contract (list, pull, push guarded by the base
  revision). Network access goes through a `Transport` trait the platform supplies. The GitHub
  (REST contents API) and Google Drive (v3) adapters are stubs that report `NotConfigured`.

## Craft libraries

The workspace takes `craft-geom`, `craft-zip`, `craft-mcp-server`, `craft-png`, `craft-xml`, `craft-xls` and `craft-xlsx` by
path from the sibling checkout `../craft-libs` (storytold/craft-libs at `2bc2e9c`, also in `.github/workflows/build.yml`; the
folders GitHub fetches are listed in `.github/actions/ready`, and `cargo xtask layers` checks that none is missing), and patches
`kurbo` to craft-libs' vendored 0.13.1, exactly as craft-libs builds it. figcraft and deckcraft pin
the same crates by git revision; switching to a pinned git dependency later is a one-line change
per crate in the root `Cargo.toml`.

egui and eframe are 0.37, as in figcraft and deckcraft, but from crates.io rather than storytold's
egui fork (its git checkout is large and nothing here needs its patches yet), and with the
`glow` backend rather than `wgpu` so the first build fits the development machine.

## Development machine

The project is kept fit to be developed on a small computer (4 cores, 8 GB of memory):

- `.cargo/config.toml` limits builds to 2 jobs;
- `target/` is a directory junction to a folder on a drive with room (machine-local, not in git);
- dependencies build without debug info and at `opt-level = 1`; workspace crates keep line tables;
- prefer `cargo check -p <crate>` and `cargo test -p <crate>` over whole-workspace builds;
- one build at a time.
