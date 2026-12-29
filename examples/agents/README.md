# Made by agents

Eleven apps that AI models made with HyperSpace on 29 December 2026. A person wrote a plan (a few cards, what each is for,
what should happen) and asked for it with *Ask an agent*; the model answered with parts to take. The Lantern of Gull
Point is the exception: a small model had the command line in its hands and built it alone, from a page of instructions.

**File > Open an example** opens a copy of any of them. Press Ctrl+E to use it, and look at the three layers of its cards to
see how it is made. All of their logic is scripts and formulas a person can read and change: [the language](../../docs/SCRIPTS.md).

| App | What it shows | Cards | Made by | Answers | Put right by hand |
|---|---|---|---|---|---|
| [Split the bill](split-the-bill.stack) | sums that follow what you type | 1 | gpt-oss 120B | 17, of which 2 worked | one handler in place of three copies; the layout |
| [Breathe](breathe.stack) | a circle that moves with a timer | 1 | DeepSeek V4.1 Flash | 2, 1 worked | nothing |
| [Packing list](packing-list.stack) | ticks, a bar, remembering | 1 | GLM 4.7 Flash | 3, 1 worked | counting, the layout |
| [Pairs](pairs.stack) | a memory game of twelve cards | 1 | DeepSeek V4.1 Flash | 1 | the room for its letters |
| [Capital quiz](capital-quiz.stack) | questions by chance, a score | 3 | DeepSeek V4.1 Flash | 3, 2 worked | the right answer was too pale to read |
| [Pancake kitchen](pancake-kitchen.stack) | amounts for any number of people, a kitchen timer | 3 | DeepSeek V4.1 Flash (look), gpt-oss 120B (logic) | 15, 3 worked | the timer, what is hidden without it, the tips |
| [Where did it go](where-did-it-go.stack) | spending in a database, a chart | 1 | DeepSeek V4.1 Flash | 3, 2 worked | nothing |
| [Brick by brick](brick-by-brick.stack) | paddle, ball, three levels; mouse or keys | 3 | DeepSeek V4.1 Flash | 2 | nothing |
| [Bicycle workshop](bicycle-workshop.stack) | customers, repairs and bills in one database | 4 | DeepSeek V4.1 Flash | 7, 5 worked | a price that is no number; more customers than fit; the columns |
| [Lemonade summer](lemonade-summer.stack) | a trading game of fourteen days | 5 | DeepSeek V4.1 Flash | 7, 4 worked | the weather's pictures; the street party did nothing; $100 a glass won the game |
| [The Lantern of Gull Point](lantern-of-gull-point.stack) | a story with puzzles and four endings | 16 | Claude Haiku 4.5 | built by commands | one button's words |

*Worked* means that HyperSpace took the answer: every step runs, and its check finds nothing wrong. It does not mean that
the app was right, which is what the last column is about. Each was then played by a script that presses, types and lets
time go by, with 7 to 115 things to check.

The first round is not counted: every answer passed the check of that morning and broke at the first press. What that
changed in HyperSpace, and what the models themselves think is missing, is in
[What the agents think is missing](../../docs/plans/CREW_REVIEW.md).
