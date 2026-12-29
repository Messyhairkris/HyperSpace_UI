# Photo plans

Screenshots of the real editor, taken by the editor itself, so a change can be checked by eye.
Most plans open `examples/design.stack` (written by `stack-cli example design`). A plan runs engine
commands, sets controls and selects objects by name, and saves PNGs under `target/photos`, with
a `photos.txt` saying what each shot did and anything that failed. The window closes by itself
and saves nothing.

```
target\debug\hyperspace.exe --photos docs\photos\tour.json
```

| Plan | What it shows |
|---|---|
| `tour.json` | One picture of each part of the design example (into `target/photos/tour`) |
| `design.json` | The welcome card: workspace, selection, tokens, dark mode, Browse, player |
| `components.json` | The components card: the main, an instance, the card's component list, dark |
| `controls.json` | The controls made of shapes, in Edit mode and used in Browse mode |
| `text.json` | Text runs and spacing, pictures, the SVG badge; the controls used; the welcome card |
| `examples.json` | The installer, inventory and arcade examples, to catch changes to them |
| `variants.json` | The Action variant set: a main, an instance, then Browse mode at rest, hovered and pressed |
| `properties.json` | The Properties and slots card: the main, a part made a slot, an instance's properties, Browse |
| `harbour.json` | The harbour example: key, timer and message rules in the inspector, then the horn sounded in Browse mode and two seconds later |
| `logic-list.json` | *Do something* in the harbour example: the whole list, a search by an object's name, a rule as blocks and as it is written, and a search that finds nothing (into `target/photos/logic-list`) |
| `plan.json` | Planning a phone app: a card's sheet, a box, a picture and the part of it that is meant, the box made real, the map of all cards, a request to an agent, its answer in parts, and one part taken (into `target/photos/plan`; its picture is `lighthouse.png` here) |
| `watches.json` | Values kept in sight: the game's globals in Browse mode, labels and a slider in Edit mode, and the menus that add them |
| `try.json` | One rule tried in Edit mode: waiting, ended, not now (orange), failed (red), and a script's handlers |
| `data.json` | A live data source filling a table, and File > Data sources. Needs `docs\testing\practice_service.py` running |
| `versions.json` | File > Versions: a version picked, with its cards and what is different now, and after going back to another. It writes `versions-demo.stack` and its `.versions` folder in `target/photos`; delete both before taking them again, or each run adds to the list |
| `libraries.json` | File > Libraries: the design example made version 1, looked at from the inventory example, then version 2 with a button changed there, a chip changed on both sides and a colour; the note in the status bar; and after taking. It writes `shapes kit.stack` and `libraries-app.stack` in `target/photos` |
| `errors.json` | An app saying itself what went wrong: a data source that fails, the rule behind it, the installer not allowed to write files; then a card whose opening fails, with nobody listening and with one rule on the stack. Needs `docs\testing\practice_service.py` running |
| `outline.json` | The list of what is on the card, and how the plan, the design, the logic and a running stack each look (into `target/photos/outline`) |
| `layers.json` | A card's three layers: its plan and that of its button, the design, the logic of an object, of a group with an agent's proposal waiting, and of the card; then the whole card switched off |
| `sign-in.json` | A source that wants a key: the question, the table it fills, File > Data sources, a refused key and what came back, headers and a body, the player's notice. Needs `docs\testing\practice_service.py` running. Its keys are made up and held in memory |

A shot is `{"file", "open"?, "run"?: [[command, params]], "set"?: [[name, value]],
"click"?: name, "hover"?: name, "press"?: name, "rightClick"?: name, "select"?: [names], "windows"?: ["sources"|"media"|"versions"|"libraries"], "version"?: name, "library"?: a stack to look at, "part"?: name,
"allow"?: ["network"|"files"], "secrets"?: [[server, name, value]], "notNow"?: [sources], "scroll"?: points, "view"?: "card"|"all"|"selection"|"actual", "player"?, "frames"?}`.
`hover` and `press` hold an object hovered or pressed in Browse mode whatever the pointer does, so
its variant shows. `rightClick` opens an object's menu (give it `"frames": 20`). `start` begins with a new, empty stack
(`"empty"`, or `"screens"` with the choice of a screen open). `sections` opens or folds
sections of the panel by the name they are remembered by (`{"place": true}`), from that shot on, and `scroll`
scrolls the panel down. `band` shows the `"plan"` or the `"logic"` layer, and `logic` opens sections there beside the
one of the object selected (`["card", "background", "stack"]`). `find` opens *Do something* for the first rule of the object selected with
that typed (`""`: nothing yet), and `written` shows that rule in the language. In the plan, `map` shows
all cards, `item` a thing on the sheet by its number, and `ask` the window of a request. `allow` grants the stack what a person would. A picture waits for data sources
still being fetched. After a card change in Browse mode give it `"frames": 60`, so its transition
ends before the picture.
