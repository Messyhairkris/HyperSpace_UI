# HyperSpace

A tool for people and AI agents to design programs together, in the spirit of HyperCard. You draw screens as
cards, say what each is for, and make them work with rules, formulas and scripts, or let an agent propose
those for you to look over. A finished stack of cards becomes a program of its own.

It can be a slideshow with buttons, a point and click game, or the front end of a larger program. It is
written in Rust and runs on Windows; there is no browser inside.

**What is here now is the plan.** The program itself is being built from it and works on its author's
computer; its code is not in this repository yet.

## The plan

| Read | For |
|---|---|
| [The workspace: plan, design, logic](docs/plans/WORKSPACE.md) | **Start here.** What HyperSpace is for, what is built, the ten steps, and what has been decided |
| [A sketch you can click](docs/plans/workspace-sketch.html) | How the three layers of a card were first imagined (download it and open it in a browser) |
| [Roadmap](docs/ROADMAP.md) | What was built, in order, and why |
| [Architecture](docs/ARCHITECTURE.md) | How the code is laid out, from the document model up to the editor |
| [The stack file](docs/FILE_FORMAT.md) | What is inside a `.stack` file, for anyone who wants to read or write one |
| [The style guide, applied](docs/DESIGN_GUIDE_PLAN.md) | How drawing came first and controls second |
| [No-code builders](docs/research/no-code-builders-2026-12-18.md), [Roblox Studio, Scratch, ToolJet and Node-RED](docs/research/roblox-scratch-tooljet-node-red-2026-12-18.md) | What other tools do well, and what to take from them |

## What to know before trusting a stack

A stack can use files or the network only after you allow it. Today no stack can start another program at all.
When that becomes possible, such stacks will be a separate kind of file that you can tell apart before you
open it: see *Two kinds of file* in the plan.

## Licence

MIT: see [LICENSE](LICENSE).
