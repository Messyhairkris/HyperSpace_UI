# Who else has tried this: no-code app builders, old and new

18 December 2026. Research for HyperSpace: what the products in Zapier's
[best no-code app builders](https://zapier.com/blog/best-no-code-app-builder/) list (Softr, Bubble,
Momen, WeWeb, FlutterFlow) and the older and adjacent tools did about the same problem — letting
people who are not programmers design an app and make it work — and what HyperSpace should take
from them. Facts are linked to their sources; where a source is a vendor or a competitor it says
so. Prices are as Zapier states them and change often.

## The short version

1. **Every one of the five went AI-first in 2026.** Softr's AI Co-Builder (31 March), FlutterFlow's
   new AI-native builder (November, the old one renamed *FlutterFlow Studio*), Bubble's AI Agent and
   MCP beta, WeWeb's agent with build/plan/ask modes, Momen's agent builder. The ones that stayed
   trustworthy generate **their own editable building blocks, not code** (Softr says so outright).
   That is HyperSpace's model already: an agent can only run the same commands a person can, its
   rules arrive switched off, and everything is one undo step.
2. **Layout split in two.** Builders for the web and phones (Bubble, WeWeb, Momen, FlutterFlow,
   Figma Sites) lay out with rows and columns (Flexbox, Flutter's Row/Column/Stack) so pages
   reflow; the HyperCard line (HyperCard, Visual Basic, Decker, Power Apps canvas apps) places
   things freely on a fixed card. Power Apps tried free placement plus formulas for X and Y and is
   now steering people to containers. HyperSpace's mix — free placement on the card, Auto Layout
   frames where you want them — is Figma's, and is the right one; what it lacks is *reflow when the
   card's size changes*.
3. **Lock-in is the loudest complaint.** Bubble cannot export code or be self-hosted. FlutterFlow and
   WeWeb sell code export as a paid feature, and FlutterFlow's new AI builder cannot export source at
   all. A HyperSpace stack is a file on your disk and a built program runs on its own: say so
   loudly, and keep the file format documented.
4. **Design systems became table stakes.** Bubble has styles and colour/font variables, FlutterFlow a
   light and a dark theme published as a library, WeWeb imports a design system from Figma, Figma
   and Penpot have tokens with modes, and the W3C token format went stable in October 2025.
   HyperSpace's tokens (modes, aliases, DTCG import and export) are level with the best; components
   lack what Figma and FlutterFlow have: **variants, properties and slots**.
5. **The HyperCard line lost on sharing, not on design.** HyperCard (1987) shipped free on every Mac
   and still faded once the web arrived; Visual Basic (1991) won by letting others sell controls for
   it. The modern revival, Decker, runs in a browser and keeps its files as readable text. HyperSpace's
   biggest strategic gap is **a way to share a stack with someone who doesn't have HyperSpace**: a web
   player.

## The five, one by one

### Softr — blocks over your data
- **Model:** pages built from pre-made blocks (lists, forms, tables, pricing) that look good by
  default; no free canvas ([Zapier](https://zapier.com/blog/best-no-code-app-builder/#softr)).
  Data from its own database or 50+ connected sources (Airtable, Google Sheets, Notion, PostgreSQL,
  BigQuery, HubSpot, Xano).
- **2026:** the [AI Co-Builder](https://siliconangle.com/2026/03/31/softr-launches-ai-native-no-code-business-software-building-platform/)
  (31 March) writes the database, screens, permissions and logic from a description — out of
  [pre-built blocks rather than generated code](https://www.softr.io/blog/introducing-softr-ai).
  Block-built apps are now "classic" in [Softr's docs](https://docs.softr.io/classic/overview).
- **Complaints:** design you cannot push past what the blocks allow
  ([G2 reviews](https://www.g2.com/products/softr/reviews), a [Zite review](https://www.zite.com/blog/softr-reviews)),
  newer blocks with fewer styling options than older ones
  ([one forum thread](https://community.softr.io/t/the-new-softr-is-worrisome/12715)), no app-store
  publishing (reviews), and user caps that rule out SaaS (Zapier).
- **Price (Zapier):** free for 3 builders and 5 app users; Basic $19/month; Business $329/month.
- **For HyperSpace:** the warning case for "fast because constrained". Keep prebuilt things
  (controls, templates) as starting points made of editable shapes, never as the ceiling.

### Bubble — the full-power web builder
- **Model:** a drag-and-place editor over a [responsive engine that is "a layer on top of
  Flexbox"](https://manual.bubble.io/help-guides/design/responsive-design) ([launched in 2022](https://bubble.io/blog/new-responsive-2022/));
  [styles tied to element types](https://manual.bubble.io/help-guides/design/variables-and-styles/styles)
  plus colour and font variables; reusable elements; logic as event-then-steps **workflows** with
  an expression composer built from dropdowns; its own database; an API connector.
- **Platforms:** web, and since 2025 [native iOS and Android through React Native](https://bubble.io/blog/native-mobile-beta/)
  (public beta 11 June 2025, [since out of beta](https://bubble.io/blog/native-mobile-ga/)).
- **Ownership:** [no code export and no self-hosting](https://bubble.io/support/en/articles/8525080-can-i-export-my-bubble-application);
  the JSON export only moves an app between Bubble accounts. The
  [manual](https://manual.bubble.io/account-and-marketplace/application-and-data-ownership) promises
  the source would be opened if Bubble shut down.
- **2026:** AI Agent and "Agent 2" for larger edits; an MCP server in beta that lets Claude Code or
  Codex connect, but cannot merge branches or deploy yet (Zapier).
- **Complaints:** a steep learning curve; workload-unit pricing that charges for inefficient apps
  (Zapier, whose author discloses having worked with Bubble).
- **Price (Zapier):** free to build, paid to go live; web $32, mobile $42, both $59 a month.
- **For HyperSpace:** Bubble's "workflow" is HyperSpace's rules; its expression composer is what
  HyperSpace's rule blocks and English sentences do. Its lock-in is HyperSpace's opening.

### Momen — full stack with transactional backend logic
- **Model:** [Flexbox layout with desktop, tablet and mobile pages designed side by side](https://docs.momen.app/docs/design/concept/layout_concepts/),
  fixed and sticky positions; backend logic as **Actionflows**, multi-step workflows that
  [undo their earlier steps if a later one fails](https://dev.to/momen_hq/beyond-the-visual-editor-a-developers-guide-to-unlocking-full-control-with-momen-4ef5)
  (Momen's own guide); custom code in a V8 sandbox; usable as a headless backend.
- **AI:** an agent builder (2024) with role, goals and constraints, tools, image and video input;
  Actionflows can be exposed as agent tools (Zapier).
- **Price (Zapier):** free preview with one API, one Actionflow, one agent; Basic $33/project/month.
- **For HyperSpace:** the transaction idea is worth copying for rules: a rule whose fifth action
  fails should leave nothing half-done. HyperSpace's engine already does this per command; a rule
  run as one command would inherit it.

### WeWeb — the front end you can take with you
- **Model:** point-and-click, prompt or code editing of a Vue.js front end; design-system
  **libraries** of styles, templates and components ([docs](https://docs.weweb.io/libraries/intro-to-libraries.html));
  [import of a whole design system from Figma](https://www.weweb.io/ui-builder-nocode) — colours,
  type, spacing, icons. Formerly front end only, it now has its own data, backend and API layer
  (Zapier).
- **Ownership:** [export as a standalone Vue.js app and host it anywhere](https://www.weweb.io/product/code-export),
  on the $20/month Essential plan (Zapier); third parties report that some plugins (auth, payments)
  need WeWeb's services even when self-hosted.
- **Complaints:** "looks easy" but has a steep learning curve; hosting billed apart from the editor
  and rising with use (Zapier).
- **For HyperSpace:** design-system libraries shared across projects, and Figma import, are the
  two features HyperSpace lacks here. HyperSpace already reads and writes the W3C token format, so
  a Figma variables export can be imported today.

### FlutterFlow — multi-platform, one widget tree
- **Model:** Flutter's own layout — [Row, Column and Stack](https://docs.flutterflow.io/resources/ui/widgets/composing-widgets/rows-column-stack)
  in a widget tree; [components with parameters](https://docs.flutterflow.io/resources/ui/components/creating-components)
  and *widget-builder* parameters that put caller-supplied UI into a slot; a
  [design system](https://docs.flutterflow.io/concepts/design-system) (colours, type, icons, nav and
  app bars) published as a library to other projects; custom widgets in code.
- **Platforms and ownership:** iOS, Android, web and desktop through Flutter;
  [code export with a CLI](https://docs.flutterflow.io/flutterflow-cli/exporting) on paid plans. No
  backend of its own: Firebase or Supabase, billed separately and hard to cap (Zapier).
- **2026:** in November FlutterFlow launched a [new AI-native builder](https://community.flutterflow.io/announcements/post/two-ways-to-build-one-flutterflow-R1LnITgkRWtxoZO)
  on a different architecture; the visual builder became *FlutterFlow Studio*, and projects cannot
  move from one to the other. According to [its developer docs](https://docs.flutterflow.io/ffx/for-developers), the AI product gives you compiled phone builds but not source code.
- **Complaints:** the most complex stack Zapier tried; suited to people after a few real projects.
- **Price (Zapier):** free with 2 projects and no code download; Basic $29.25/month.
- **For HyperSpace:** component *parameters and slots* are the next step for HyperSpace's
  components. The split into two products that cannot share projects is the thing to avoid: one
  document, edited by person and agent alike.

## Older and neighbouring tools

| Tool | When | What it got right | What went wrong, or the lesson |
|---|---|---|---|
| [HyperCard](https://en.wikipedia.org/wiki/HyperCard) | Aug 1987; last release 2.4.1 in 1998 | Cards and backgrounds anyone could draw on; HyperTalk (Dan Winkler) in plain English; free on every Mac; *Myst* (1993) was built in it | Black and white, no network; Apple let it lapse and the web took its place |
| [Visual Basic](https://retool.com/blog/the-history-and-legacy-of-visual-basic) | 1991 (Alan Cooper's Tripod / "Ruby" + Microsoft's BASIC) | Drag controls onto a form, double-click to write the event handler; **third-party controls** (VBX) made a market | Tied to Windows; the web again |
| [Power Apps canvas apps](https://learn.microsoft.com/power-apps/maker/canvas-apps/working-with-formulas) | 2016– | Spreadsheet formulas (Power Fx) for logic *and* properties, recalculated automatically | X/Y/Width/Height formulas for responsiveness are [replaced by constants when you drag a control](https://learn.microsoft.com/power-apps/maker/canvas-apps/create-responsive-layout); Microsoft now steers people to containers |
| [Decker](https://beyondloom.com/decker/decker.html) | 2022–, 1.65 in March 2026 | HyperCard's cards *and* its painting; a readable plain-text file; runs on Windows, Mac and in a browser | Not compatible with HyperCard; its language, Lil, is a hurdle for some ([Fast Company](https://www.fastcompany.com/91528900/hypercard-alternative-decker), [response](https://beyondloom.com/blog/responses.html)) |
| LiveCode / SuperCard | 1989– | The HyperCard language carried on, to many platforms ([LiveCode went GPL in 2013](https://www.linux-magazine.com/Online/News/RunRev-Releases-Open-Source-Version-of-LiveCode)) | Current status not checked here |
| [Figma](https://help.figma.com/hc/en-us/categories/360002042553-Using-Figma) | design tool | Components with variants, slots and instance swaps; variables with modes; prototypes driven by variables; now [Sites and Make](https://techcrunch.com/2025/05/07/figma-releases-new-ai-powered-tools-for-creating-site-app-prototypes-and-marketing-assets) toward real sites and apps | Prototypes are still not programs; Make writes code you then own |
| [Penpot](https://help.penpot.app/user-guide/design-tokens/) | open source | Native W3C design tokens ([stable spec, Oct 2025](https://w3.org/community/design-tokens/2025/10/28/design-tokens-specification-reaches-first-stable-version/)), self-hostable | A design tool, not an app builder |
| [Framer](https://framer.com/docs/components) / [Plasmic](https://docs.plasmic.app/learn/comparisons/) | web | Canvas work becomes React components; code components with visual controls; Plasmic lives inside your own codebase | Websites, not applications |

## HyperSpace against the field

| | Softr | Bubble | Momen | WeWeb | FlutterFlow | HyperSpace today |
|---|---|---|---|---|---|---|
| Canvas | blocks | flex | flex, 3 breakpoints | flex | Flutter tree | **free on a card** + Auto Layout frames |
| Design system | block styles | styles, variables | — | libraries, Figma import | theme (light/dark), libraries | **tokens with modes and aliases, W3C import/export** |
| Components | — | reusable elements | components | components | components + parameters + slots | components + overrides; no variants or parameters |
| Interactive objects | blocks | elements | components | elements | widgets | **roles on any shape** (button … list) |
| Logic | workflow actions | workflows + expressions | Actionflows (transactional) | workflows, code | actions, custom code | **scripts + rules + formulas**, English sentences to rules |
| Data | 50+ sources | own DB | own DB | own backend or yours | Firebase/Supabase | SQLite inside the stack; HTTP requests |
| Runs on | web | web, iOS, Android | web | web | iOS, Android, web, desktop | **Windows desktop**, standalone player; Android planned |
| Ownership | hosted | no export | hosted | Vue export (paid) | Flutter export (paid) | **your file; built programs run alone** |
| AI | Co-Builder (blocks) | Agent, MCP beta | agent builder | agent, MCP | AI builder (no export) | MCP server; agents use the same commands, read-only mode, rules as proposals |

## What this suggests for HyperSpace

In rough order of value. **Update, 08:00 the same morning:** you said "Start the web player",
then "complete as many items as possible before 9 am". Where each stands:

| # | Suggestion | Done |
|---|---|---|
| 1 | Web player | `stack-cli build --target web`: one HTML file with the player (WebAssembly) and the stack. Checked in a browser: the design example's first card draws and its button's script runs. Saving, added that afternoon: what a visitor does is kept in their own browser, can be downloaded as a stack or started over, and carries across a new version of the page |
| 2 | Reflow | Pins on every object (start, end, both, centre, scale, each way); children of a frame without Auto Layout and objects on cards follow a resize |
| 3 | Variants and properties | Variant sets (added that afternoon, when you chose them next): components grouped by property values such as state=Hover; + Variant on a main; an instance picks its variant and keeps its own changes; a button shows its Hover, Pressed and Disabled variants in Browse mode. Also Swap instance and the instance's texts in the Components panel. Then component properties (a part's words, picture or visibility, named and set per instance, also from scripts and rules) and slots (a frame each instance fills with its own content). Swapping a nested instance through a property is not done |
| 4 | Shared libraries | File → Import library…: another stack's tokens and components; importing it again updates them, instances keep their overrides |
| 5 | Connectors | File → Import data…: CSV or JSON as a table in the stack's database (`data.import`). Live REST sources, added that afternoon: File → Data sources… keeps web addresses whose JSON or CSV fills tables, fetched in the background when Browse mode starts and every so many seconds; the card hears `dataChanged`. GET only, no sign-in headers yet |
| 6 | Rules as transactions | Already so: a rule runs as one command, and a failure in it puts the stack back as it was |
| 7 | Say what you own | [FILE_FORMAT.md](../FILE_FORMAT.md) |
| 8 | AI on the document | Nothing new: the new features are commands too, so agents and scripts use them |

1. **A web player.** Share a stack as a link or a single HTML file. egui already runs in browsers
   (WebAssembly), and HyperSpace's drawing goes through one display list, so the player is the part
   that would move. This is what HyperCard never had and Decker has.
2. **Reflow when the card's size changes.** Pins and stretch on objects (left/right/top/bottom,
   centre, scale) — Figma's constraints — so a card fits a window, a phone or a browser, without
   giving up free placement. Power Apps shows what not to do: position formulas that a drag wipes.
3. **Variants and component properties.** A button component with Default / Hover / Pressed /
   Disabled variants that the role switches between; exposed text and image properties and slots,
   as FlutterFlow's parameters and Figma's properties do. This also gives roles proper visual states.
4. **Shared libraries.** A stack of components and tokens that other stacks link to and update
   from (WeWeb, FlutterFlow, Figma). HyperSpace's token export/import is the start.
5. **Connectors.** Softr's value is the 50 data sources. A REST/JSON source and CSV import as
   tables in the stack's database would cover most of it.
6. **Rules as transactions.** Run a rule's actions as one command, so a failure undoes the steps
   before it (Momen's Actionflows).
7. **Say what you own.** Publish the stack file format; keep built programs independent. It is the
   clearest difference from Bubble and from the AI-only builders.
8. **Keep the AI on the document.** The 2026 split — FlutterFlow's two products that cannot share a
   project, Softr's "classic" apps — comes from AI generating something other than what people
   edit. HyperSpace's agents already work through the same commands; keep it that way as the AI
   side grows (an agent panel in the editor is the natural next step).

## Not covered

Glide, Adalo, AppSheet, Retool, Webflow and Toolbook were not researched. LiveCode's and
SuperCard's 2026 status was not checked. Prices and plan limits are Zapier's as of December 2026.
