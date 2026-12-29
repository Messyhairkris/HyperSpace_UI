# Roblox Studio, Scratch, ToolJet and Node-RED: what to take

18 December 2026. The second comparison, after [the no-code builders](no-code-builders-2026-12-18.md).
Four links to look at: [Roblox Studio](https://create.roblox.com/docs/studio),
[a Scratch 1.4 textbook](https://discoro.wordpress.com/wp-content/uploads/2017/03/scratch-14-textbook.pdf),
[ToolJet](https://github.com/ToolJet/ToolJet) and [Node-RED](https://github.com/node-red/node-red).
What each does is from its own documentation, linked where it is used; what was not read is listed
at the end. What HyperSpace does or lacks was checked in its code.

## The short version

The first report was about making an app and sharing it. These four are about **making it work and
seeing why it doesn't**, and that is where HyperSpace is now weakest.

1. **All four show what a program is doing while it runs.** Scratch puts a variable's value on the
   stage with one tick box, ToolJet has an inspector of every live value, Node-RED shows a status
   under each node, Roblox can pause and step. HyperSpace has a text trace in the Message Box.
2. **HyperSpace's visual rules cannot talk to each other.** Scratch teaches sending a message in its
   fourth chapter; Node-RED is nothing but messages. HyperSpace's scripts can `send` a message, but a
   rule has no "send a message" block, and the editor offers it only eight fixed events to listen for.
   (The engine already runs a rule for a message of any name, so half of this is there.)
3. **Some ordinary events are missing.** No "when a key is pressed", no "every 10 seconds", no "wait
   2 seconds". Scratch's first game needs the first and the last.
4. **Data sources need a place for secrets.** Both ToolJet and Node-RED keep them apart from the
   document, so sharing the document never shares a password.

## The four

### Scratch, through a textbook

*Computer Science Concepts in Scratch*, Michal Armoni and Moti Ben-Ari, Weizmann Institute, 2013,
230 pages (page numbers are the book's). It covers Scratch 1.4, long replaced, so it is read here for
how it teaches, not for what Scratch does today.

- **Order.** One sprite moving (ch. 1), several sprites (2), running forever and conditions (3),
  **messages between sprites (4)**, repeating (5), variables (6), if and a maze game (7), arithmetic
  (8), lists (9), things running at once (10). Messages come before loops and before variables.
- **Each lesson is a finished thing that then gets a twist** (p. 6): make the cat kick the ball; now
  make the ball wait for it. New ideas arrive only when the twist needs them.
- **Say it in words first** (pp. 22, 222): every script starts as numbered English steps, and the
  authors say the words are often the hard part and the blocks the easy one. HyperSpace's English
  sentences that become rules are exactly this, and deserve to be the front door.
- **Monitors** (pp. 85-90): tick the box beside a variable and its value sits on the stage, updating.
  Right-click it and it becomes a slider you drag while the program runs.
- **Run one piece** (p. 168): double-click a block and it runs by itself, so you see what `ask` does
  before building with it.
- **Shape says what fits** (pp. 89, 112): a condition's slot takes only conditions. A `forever` block
  has a flat bottom because nothing can come after it (p. 62).
- **What learners trip on:** an instruction so quick its effect is never seen, fixed with a short wait
  (p. 85); forgetting to set things back at the start (pp. 19, 24); two things changing one value at
  once (ch. 10).

### Node-RED (Apache-2.0; 24,000 stars; 5.0.12)

Programs drawn as boxes joined by wires, with a message passing along them; much used for homes and
factories.

- **Status under a node:** a coloured dot and a few words ("connected", "waiting"), set by the node
  itself ([docs](https://nodered.org/docs/creating-nodes/status.html)).
- **Debug sidebar:** the last 100 messages, with pause, filter and a separate window
  ([docs](https://nodered.org/docs/user-guide/editor/sidebar/debug.html)).
- **Inject:** a node with a button that starts a flow by hand, or on an interval or at a set time
  ([docs](https://nodered.org/docs/user-guide/nodes.html)).
- **Catch:** a node that receives errors, with the message and which node failed; a guard stops an
  error handler that itself fails from looping
  ([docs](https://nodered.org/docs/user-guide/handling-errors.html)).
- **Subflows:** a piece of program collapsed into one reusable box with its own settings
  ([docs](https://nodered.org/docs/user-guide/editor/workspace/subflows.html)).
- **Credentials** live in a separate file and are left out when a flow is exported
  ([docs](https://nodered.org/docs/creating-nodes/credentials.html)).
- **A library people add to:** 6,570 nodes and 3,221 flows ([library](https://flows.nodered.org/)).

### ToolJet (AGPL-3.0; 41,000 stars; 4.0.16-lts)

Internal tools over databases and web services: the nearest of the four to HyperSpace's data side.

- **When a query runs** ([docs](https://docs.tooljet.com/docs/app-builder/connecting-with-data-sources/query-settings/)):
  on load, on a timer that pauses while the tab is in the background, **after N failures it stops**,
  a question first ("Do you want to run this?"), a notice on success, up to 3 retries for web requests.
- **Transformation:** a few lines of code reshape each reply before anything sees it
  ([docs](https://docs.tooljet.com/docs/app-builder/connecting-with-data-sources/transforming-data/)).
- **Inspector:** a tree of every query, component and variable with its value now, and Copy path
  ([docs](https://docs.tooljet.com/docs/app-builder/debugging/inspector/)). A **debugger** lists failed
  requests with what was sent and what came back
  ([docs](https://docs.tooljet.com/docs/app-builder/debugging/understanding-logs/)).
- **Secrets:** written `{{secrets.name}}`, filled in on the server, never sent to the browser, with a
  different value for trial and real use ([docs](https://docs.tooljet.com/docs/security/constants/)).
- **Sign-in for a web service:** basic, bearer token, OAuth 2.0 or AWS; an API key goes in a header
  ([docs](https://docs.tooljet.com/docs/data-sources/restapi/authentication/)).
- **Draft and saved versions:** you edit a draft; a saved version can never change, and only a saved
  one can be released ([docs](https://docs.tooljet.com/docs/development-lifecycle/release/version-control/)).
- **What you pay for:** the docs mark saved versions, Git sync, modules, custom themes and editing
  together as paid plans.

### Roblox Studio

A professional editor used by a great many beginners.

- **Packages** ([docs](https://create.roblox.com/docs/en-us/projects/assets/packages.md)) are
  components shared between projects. Publishing makes a numbered version with notes; copies update by
  themselves or show that a newer one exists; a copy you changed is marked, and is **skipped** by
  updates until you publish or undo your change; two versions can be compared side by side.
- **Attributes and tags** ([attributes](https://create.roblox.com/docs/en-us/scripting/attributes.md),
  [properties](https://create.roblox.com/docs/en-us/studio/properties.md)): named, typed values on any
  object, edited in its panel; and labels, so that search, styles and scripts can speak of every
  object with one.
- **Test modes** ([docs](https://create.roblox.com/docs/studio/testing-modes)): start from where you
  are looking, pause, step one frame, and **Stop puts everything back as it was**.
- **Device simulator** ([docs](https://create.roblox.com/docs/en-us/studio/device-simulator.md), beta):
  pick a phone, rotate it, switch while the game runs; shown at true size, true pixels or to fit. Also
  a setting that lengthens every text, to find the boxes that overflow.
- **Version history** ([docs](https://create.roblox.com/docs/en-us/projects/version-history.md)): save
  with a name and notes, search them, restore one; restoring makes a new version, so nothing is lost.

## HyperSpace beside them

| | Scratch 1.4 | Node-RED | ToolJet | Roblox Studio | HyperSpace today |
|---|---|---|---|---|---|
| Logic | blocks | wired nodes | events and actions | code | scripts, rules, formulas, **English sentences** |
| Messages of your own | broadcast | everything | run a query, then another | events | scripts only; **not in rules** |
| Key, timer, wait | all three | timers, delay | timers | all three | `tick` only |
| See values live | on the stage | debug bar, node status | inspector | output, properties | trace text |
| Stop, pause, step | stop | pause the debug bar | — | pause and step | — |
| When something fails | — | Catch | failed request details | output | status bar; **the rule is undone** |
| Try it, then put it back | — | — | — | Stop restores | **undo does, step by step** |
| Share parts | — | library, subflows | modules (paid) | packages with versions | libraries, updated by importing again |
| Versions | — | Git projects | drafts, saved (paid) | named history | undo, recovery copy |
| Secrets | — | kept apart | kept apart | — | none yet |
| Yours to keep | file | file | your server | their cloud | **a file; a program; a web page** |

## What I would take, in order

**Update, the same evening:** you chose the first, and it is built: Send message, Wait, keys, "every N
seconds" and messages of your own, in rules, sentences and scripts. Then the second: values on the
card, with sliders. Then the third: ▶ beside each rule, action and handler. Then the fourth: data
sources that sign in, with keys kept on your computer. The table above is from before all four. The
fifth, an error event, the sixth, versions with names, and the seventh, libraries that say what
changed, followed on 19 December.

Sizes compare with what was built on 18 December: S is like pins or swapping an instance, M is like
variant sets or live data sources.

1. **Rules that send and hear messages, keys and timers (S-M).** A *Send message* block; *When I hear
   …* with a name of your own; *When a key is pressed*; *Every N seconds*; *Wait*. This is the largest
   hole in the visual side: without it, anything with two parts that co-operate needs a script.
   (Scratch ch. 4 and 7, Node-RED Inject.)
2. **Values on the card (S-M).** Right-click a property, a global or a source: *Watch*. A small label
   on the canvas shows it live in Browse mode, and a number can be a slider. Nothing of it goes into
   the running app. It finishes the "watches" already on the roadmap. (Scratch monitors.)
3. **Try it (S).** A ▶ beside each rule, handler and action runs just that one from Edit mode, and the
   actions light up as they run; one undo puts everything back. (Scratch, Node-RED Inject, Roblox Stop.)
4. **Data sources that can sign in (M).** Headers, a bearer token, POST with a body; secrets named in
   the stack but **stored on this computer only**, so a shared stack asks for them instead of carrying
   them; stop after five failures in a row; show the request and the reply when one fails. This is the
   item already open from the first report. A web page cannot keep a secret, so `--target web` should
   refuse a stack that needs one. (ToolJet, Node-RED.)
5. **When something fails (S).** An *error* event with what went wrong and where, so an app can say
   "could not reach the server" itself. Guarded against looping. (Node-RED Catch.)
6. **Versions with names (M).** *File > Keep this version…* with a note; a list to look at and
   restore from; restoring keeps the present one too. Files beside the stack, no server.
   (Roblox, ToolJet.)
7. **Libraries that say what changed (M).** A version and note on a library; "newer version: 2 parts
   changed" with a before and after; copies you changed are named, not silently merged.
   (Roblox packages.)
8. **A Start here stack (M, mostly writing).** The book's method as a stack that teaches HyperSpace:
   five small finished things, each with a twist, each beginning as a sentence that becomes a rule.
9. **Try other sizes (M).** The card in a phone, a tablet or a narrow window, with pins at work, and
   *longer words* to find text that will not fit. (Roblox.)
10. **Tags (M).** Labels on objects: *hide everything tagged "admin"*, find them, style them.

**What I would leave.** Node-RED's canvas of wires: it would be a second place for logic, away from
the object it belongs to, which is the thing HyperCard got right. Editing together, accounts and
hosting: they need a server, and the file being yours is HyperSpace's best argument. A marketplace of
other people's code: Roblox's own docs warn that packages may carry malicious scripts; if it ever
comes, HyperSpace's rule that only the person grants permissions has to stay. Code from ToolJet: its
licence (AGPL) would reach HyperSpace, so ideas only.

## Not covered

Read from documentation, not by using the products. Roblox: the script editor, the Style Editor, the
Assistant and data stores were not read. ToolJet: the list of events each component has, and themes.
Node-RED: the editor's partial Deploy choices were found only in its
[admin API](https://nodered.org/docs/api/admin/methods/post/flows.html), and
[Dashboard 2](https://dashboard.flowfuse.com/) only in outline. Star counts and releases are GitHub's on
the day.
