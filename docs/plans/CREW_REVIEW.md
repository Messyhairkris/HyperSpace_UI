# What the agents think is missing

29 December 2026. Six models made eleven apps with HyperSpace ([the apps](../../examples/agents/README.md)), and were then asked
what is missing and what needs improving. Each proposal has a verdict from the architect. **The owner read them the same day
and agreed with all of them**: 1 to 8 are built before step 6, 9 to 14 along the way, and where the models disagreed the
verdict stands. The owner added one: *fonts*, after the proposals.

They were given the README, [the plan](WORKSPACE.md), what went wrong while they built, and two of them four pictures
of the editor. They did not see each other's answers. Every claim was looked up in the code before it was taken
over; what turned out not to be so is at the end.

| Who | Model | Made | Its one thing |
|---|---|---|---|
| Gordon | DeepSeek V4.1 Flash, with pictures | Breathe, Capital quiz, the kitchen's look, Bicycle workshop | A picture in the request and in the answer |
| Deepak | DeepSeek V4.1 Flash, with pictures | Pairs, Where did it go, Brick by brick, Lemonade summer | Run an answer, and tell the agent what failed |
| Barry | GLM 5.3 Flash | none | That the owner tries steps 3 to 5 by hand before step 6 |
| Hoss | gpt-oss 120B | Split the bill, the kitchen's logic | A guided first hour |
| Larry | GLM 4.7 Flash | Packing list | Say what agents cannot do |
| Haiku | Claude Haiku 4.5 | The Lantern of Gull Point | Read the state of an app from outside |

**Built on 29 December:** 1 to 13 and 15, not yet tried by hand. Of 14: the command that makes a page says what it has not, and that
is a database, sound and the network; giving it a database is still to do.

## Proposed: yes, before step 6

These are about the request, the answer and the check: the part everything else goes through.

**1. An answer is run before you see it.** Today the check only reads: it finds a name that is not there, not a script
that fails when it runs. That is how all apps of the first round passed and broke at the first press. HyperSpace
would open every card in a copy, press what can be pressed, let some seconds go by, and send back which line failed
and what the values were. The copy reaches no file and no address. *From:* Deepak, Barry; Haiku in part. *Size:* medium.

**2. You see what the check finds.** The orange mark shows what is too small or under the clock. Words that do not fit,
a button still called "Button", a script that names something that is gone: only agents are told. The same marks on
the card, and a list of what is wrong with a click to each. *From:* Deepak, Gordon, Barry. *Size:* medium.

**3. Words too pale to read** as one more orange mark, with a colour that would do. *From:* Gordon, Barry, Hoss, Larry; all four
had been told that the check lacks it. *Size:* small, with 2.

**4. Examples that do not look like rules.** The empty box for a sentence shows "When the Next button is clicked, g…" in
grey. Two of two who saw the picture took it for a rule of the object, and one called it a contradiction. Its
neighbours are cut off as well ("always; or field "Name" is not e…"). Say *for example*, and let it wrap. *From:* Gordon,
Deepak, without knowing of each other. *Size:* small.

**5. The answer beside the card, not over it.** A design part has a picture of the card; a part with logic has only words,
and the window opens on top of the very card it is about. Open it beside, and light up on the card what the part
is about. *From:* Gordon, Deepak. *Size:* medium.

**6. Read the request before it goes.** There is a button to copy it and none to look at it. *From:* Deepak; Hoss and Barry would
have liked to see one. *Size:* small.

**7. A big request goes in pieces.** Four times a model asked about three cards at once thought until its limit and answered
nothing. Asked for the look first, then for the logic of one to three cards, it worked. *Build it* for all cards would
do that by itself, one request after the other. *From:* Barry, Larry, and the sessions. *Size:* medium.

**8. An agent can see.** A picture of the card, and the part of a picture that you framed in the plan, beside the request;
and a command that gives a picture of a card as it is now, for agents that work on this computer. *From:* Gordon,
Haiku. *Size:* medium.

## Proposed: yes, along the way

**9. Functions of your own inside a value**, `put clockTime(left) into …`. Today a handler gives its value back as `the result`,
on a line of its own. One model wrote it the other way in two of its answers, and was
refused. *From:* Hoss's sessions; Barry, Larry. *Size:* medium.

**10. A chart**, filled from a table or a list. Two of the eleven apps have one, made of up to fourteen rectangles and thirty
lines of script. Best with step 6, which brings the tables. *From:* Deepak. *Size:* medium to large.

**11. `touches`**: `if ellipse "Ball" touches rectangle "Paddle"`. Every game with something that moves works this out for itself.
*From:* Deepak. *Size:* small.

**12. A dialog that asks for a line of text**, in the language and as a block. *From:* Barry, Larry; both had been told it is lacking.
*Size:* small.

**13. "Where does it lead" as a sentence**: *To Cave, when it is dark, comes in from the right.* Today it is three boxes, and
which is which has to be guessed. *From:* Gordon. *Size:* small.

**14. A page with a database, tried in a browser.** Not one has been, and step 6 is about data. Until then the command that
makes one should say so. *From:* Barry, Gordon. *Size:* small to try; what it finds is not known.

## Added by the owner

**15. Fonts.** A text can be set in any font that is installed on the computer it is made on, in the weights that font has, and
a finished program takes the fonts it uses along, so that it looks the same where they are not installed. Which fonts may be
given away with a program is for the person who makes it to know: HyperSpace says which ones go along, and does not judge.

## Taken over at once: how to work, nothing to build

- **Steps 3, 4 and 5 are tried by hand before step 6 begins** (Barry's one thing). The plan says that a step is done when its owner
  has used it, and these three have not been.
- **The apps are played again after every step** (Barry). Every build opens all cards of the eleven and lets time pass; when the
  request to an agent changes, models are asked again.

## Where they disagree

| | For | Against | The architect's verdict |
|---|---|---|---|
| A guided first hour | Hoss: the first thing to do | Gordon, Deepak: wait until the request and the answer stop changing | Wait. *File > Open an example*, built today, is the small version of it |
| The 500 spreadsheet functions | Barry: give it a number, beside step 6 | Gordon, Deepak, Larry: no app failed for want of one | After step 6, which brings the tables they work on; measured then |
| Starting programs (step 8) | the plan | Hoss, Larry: later | As planned: it is the second of the three things HyperSpace is for |
| The two kinds of file | Barry: build the marks before step 8 | | First half of step 8. A mark for what no file can do yet tells nobody anything |
| Lua (step 9) | the plan | Hoss, Barry: nothing in the eleven apps needed it | As planned, and last but one |

## Not so, or there already

- *The panel forgets what is typed when you click elsewhere* (Hoss): it did, until 24 December.
- *The request leaves out the system's edges, the design tokens and the components* (Gordon), *how the language is written, and
  where x and y begin* (Deepak, Barry): all of it is in the request. They were not shown one, which is what 6 is about.
- *The check does not look at card names* (Deepak): it does, since step 4.
- *What was written about a box is lost when it is made real* (Barry): it goes along.
- *The search lists actions by the alphabet* (Hoss): by what they are about, and the best match first as you type.
- *A global cannot be read from outside* (Haiku): the Message Box and Watch show it, and agents have `script.run`.
- *Things that lie over others are not found* (Haiku): words are, since today.

What was simply wrong in the documents has been put right: the plan named the wrong level for how much an agent decides,
counted eleven functions where there are twenty-four, and the page about scripts did not say where x and y begin.
