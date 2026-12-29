# The Visual Design & Style Guide, applied

The owner's *HyperSpace Visual Design & Style Guide* (17 December 2026) came out of the first
test use. Its core rule: **the canvas is a general-purpose design surface; widgets are
optional functional roles attached to ordinary, editable design objects.** This file is the
guide's own first step ("inspect the current code and report where widget-first design constrains
freeform editing; propose the smallest architectural changes; implement one capability at a
time") and tracks the work.

## Where HyperSpace is widget-first today

1. **Interactivity is a kind, not a role.** `Button`, `Field`, `Checkbox`, `Slider` and `Dropdown`
   are `WidgetKind`s: the kind decides both the look and the behaviour. A shape you draw can run a
   script on `mouseUp`, but it cannot *be* a button: no hit area, no pressed state, no role.
2. **Controls' artwork is hard-coded.** The renderer paints a button as one fill plus a label and
   draws checkboxes and sliders procedurally, so their looks cannot be edited as shapes.
3. **The palette is a widget list.** "+ Widget" puts fourteen kinds side by side, controls next to
   shapes. There are no drawing tools: shapes appear at a default size and are then resized. No
   line, polygon, star or path, no pen, no node editing.
4. **One fill and one stroke.** No gradients, shadows, blur, multiple fills or strokes, no rotation.
5. **The card is the canvas.** The card's edge is the edge of the workspace; nothing can sit
   outside it, and there is no pan, only a zoom slider.
6. **No grouping command.** Groups exist in the document but only an agent or the Message Box can
   make one.
7. **Text is one style per object**: no runs, no line height or letter spacing.
8. **No components or tokens.**

What already fits the guide: every object is a node in one tree with a stable id, style,
children, layout and logic; frames, groups, rectangles, ellipses, text and images are primitives;
Auto Layout, smart guides and z-order exist; every change is an undoable command that agents can
use; and the editor's Browse mode and the standalone player paint the same display list (Gate F's
parity, by construction).

## The smallest changes, in order

| # | Change | Guide gate | State |
|---|---|---|---|
| 1 | Editor chrome from the guide's baseline tokens, replacing the borrowed ArtCraft theme. Dark and light are both defined and contrast-tested (every text colour on every surface); the editor starts dark and has no switch yet | 5 | done (dfe0716) |
| 2 | **Roles on any object**: `role` (button, link) beside `kind`; Make Interactive and Detach Behavior; a role owns its whole bounds as hit area and shows a pressed state | E | done (dfe0716) |
| 3 | Group and Ungroup (Ctrl+G, Ctrl+Shift+G) | A | done (dfe0716) |
| 4 | Convert to editable shapes: a Button widget becomes a group (rounded rectangle + text) with the button role, keeping its id, name and logic | E | done (dfe0716) |
| 5 | Drawing tools on a left rail, selection first: drag to draw rectangle, ellipse, line, frame, text, image (Shift square/45°, Alt from the centre, Ctrl no snapping, a click places the usual size, drawing starts inside a frame goes into it); shapes and the prebuilt controls in flyouts; keys V R O L T K F, Esc. The **line** kind came with it: a segment corner to corner of its frame (`rising`), zero-high allowed, hit near its stroke only, end handles | B | done (94ccdcf) |
| 6 | Geometry: **polygon** (`sides`) and **star** (`points`, inner `ratio`) kinds in the shapes flyout; the **path** kind (`d`: SVG path data in any units, drawn fitted to its frame, so resizing never rewrites it and an icon's path pastes in as it is); Convert to path for rectangles, ellipses, lines, polygons and stars; the **pen** (P: click for corners, drag for curves, click the first point to close, Enter or Esc to keep it open, Backspace takes a point back); **point editing** (double-click a path or Enter: drag points and handles, Alt for one handle, double-click to add a point or switch corner/smooth, Delete). Concave and self-crossing fills through `hs_geom::tess` (egui fills only convex shapes); outlines hit by their fill or near their stroke (6a70dca). **Rotation**: a widget's ``rotation`` (degrees about its centre) turns it and its children; layout gives each widget a transform that hits, drawing, snapping and drop targets use; a knob above the selection turns it (Shift: 15° steps), corner handles resize along its own sides with the opposite corner fixed; ungroup, moving into or out of frames, copy, drawing and pen paths in a turned frame, and point editing keep the look; Morph turns the short way; scripts read and set ``rotation`` | B | done |
| 7 | An unbounded canvas: the card is a frame (named above it) in a workspace that pans (wheel, Shift+wheel, middle-drag, Space+drag, the Hand tool H) and zooms about the pointer (Ctrl+wheel, pinch); Shift+1 fit all, Shift+2 the selection, Shift+0 100 %, + and -, and a zoom menu in the toolbar; a stack opens fitted to its card. Objects may lie outside the card: Edit mode shows them dimmed, Browse mode and the player show the card alone. Marquee selection by dragging on empty space (Shift adds) | A | done |
| 8 | Style: **fills** as a list (solid or **linear gradient**: angle and stops), **strokes** as a list (colour and width each), **drop shadows** (x, y, blur, spread; cast by an object with a fill). The first solid fill and first stroke stay in `fill` and `stroke`, so files, scripts and agents keep working. Gradients are drawn exactly (each triangle cut at its stops, `hs_geom::tess::graded`); box shadows use egui's blur, other outlines a soft ring (`tess::halo`). **Per-object blend is not done**: egui draws normal and additive blending only, so multiply, screen and the rest need another renderer (a decision for the owner) | B | done, but blend |
| 9 | **Design tokens**: a stack holds named colour and number tokens (`color/accent`, `spacing/md`), each with a value per mode (light, dark, any you add) or an alias of another token; modes switch the whole stack at once. A widget **binds** fill, stroke, text colour, stroke width, corner radius, font size, gap or padding to a token; the bound property holds the token's resolved value, rewritten whenever a token or the mode changes, and an edit by hand detaches it. Aliases resolve through chains, and cycles, missing targets and wrong kinds are refused. The card inspector's Design tokens section edits them (+ mode, + colour, + number, a 13-token starter set, an audit of WCAG contrast for every bound text colour on its fill); the widget inspector's Tokens section binds. File > Import / Export tokens reads and writes DTCG JSON (other modes under `$extensions`). Commands `token.*` and `widget.bind` for agents and scripts | C | done |
| 10 | **Components**: any object or group becomes a component (Create component, Ctrl+Alt+K, or the right-click menu); it stays where it is as the **main**, and editing it edits every instance. An **instance** (+ Instance, or Insert from the card inspector's Components list) keeps its own name, place, turn and size; whatever else is changed in it - words, single style properties, whether a part shows, token bindings - is an **override**, kept by the main part it changes, so later changes to the main still arrive around it. Deleting a part of an instance hides it there. Reset drops the overrides, Detach makes an ordinary group that keeps its look, Go to main finds the main. Components and instances are outlined in violet. Instances keep ids, survive undo, save and reopen; a main may hold instances of other components; an instance inside its own main is refused. hs_doc::components::sync runs after every command; commands `component.*` | D | done |
| 11 | **Input roles on design objects**: checkbox, toggle, slider, text input and list join button and link as roles any object or group can take. Each is a contract (`hs_doc::roles`): a state in the object's props (`checked`, `value` with `min`/`max`/`step`, `text`, `items`/`selected`) shown through parts found by name - `On`/`Off`; `Track`, `Fill`, `Thumb`; `Text`, `Placeholder`; `Items`, `Highlight` - kept in step after every command, so a click, a script, an agent or the inspector all show at once. Browse mode clicks, drags and types on them; scripts read and set them as the object's value. The rail's controls flyout inserts **prebuilt** ones made of plain shapes (`widget.prebuilt`); the classic control kinds stay for old stacks. The inspector shows a role's state and names any part it is missing. Align and distribute came with this step, from the Crew (`hs_geom::align`: Alt+A/H/D/W/V/S, right-click > Align) | E | done |
| 12 | **Text**: words wrap at their box's width, many lines start at its top; **line height** and **letter spacing** per object; **text runs** (`style.spans`: characters from-to with their own colour, size, italics, underline). **Pictures**: image objects now draw their PNG or JPEG media (they were a grey placeholder), with **Fill** (cut about a **focal point**), **Fit** or **Stretch**, and a **crop**; the inspector's Picture section adds and picks them. **SVG import** (File > Import SVG…, `svg.import`): paths, rectangles, circles, ellipses, lines, polylines and polygons become path objects with their fills (linear gradients too), strokes and opacity, in one group, with transforms and the viewBox applied; text, images, filters, gradients and other effects are left out and named in the status bar. The reader and the shape import are the Crew's (`hs_format::svg_xml`, `hs_format::svg_shapes`, Gordon's references, which pass his 82 hidden tests; the coding campaigns were still running) | B | done |

Crew candidates (pure, checkable modules with hidden tests): polygon and star geometry;
alignment and distribution; WCAG contrast and token resolution (aliases, modes, cycles); component
override merging; path hit-testing tolerances.

The first acceptance project, from the guide: an app card with no prebuilt widgets - a header
panel, a logo drawn from paths, a heading, a divider, a custom button group and a decorative
illustration; only the button group made interactive, with a Logic Card; it stays editable, and
saves, reopens and runs in Browse mode. Steps 1-4 make the button part possible with rectangles,
ellipses and text; the logo and illustration need step 6.
