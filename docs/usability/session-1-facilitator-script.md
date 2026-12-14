# Session 1 facilitator script: output syntax

Status: prepared 13 December 2026, no sessions run yet.
Decision it informs: TangoCode's output syntax (currently none —
`tango run` prints the program expression's value). This blocks
Work order 2 examples, not Work order 2 itself.

## Who counts as a beginner

- Little or no programming experience. Someone who has done a
  tutorial or two is fine; someone who writes code for work is not
  the audience for this test.
- Not Jason: he designed the language, so his guesses prove nothing.
- Aim for 3–5 people. Three agreeing is a signal; five lets one
  odd result be an outlier instead of a tie.
- Record background only ("no coding", "did Scratch at school",
  "Excel formulas"), never names, in the results.
- 15 minutes maximum. Stop early if they are bored or frustrated;
  that is a result too.

## The trap to design around

Showing `print`, then `show`, then `say` teaches the participant
what the task is about — by the third card they know every card
displays text, so their "guess" is no longer a first impression.
So:

- **The first card each person sees is the clean measurement.**
  Rotate which variant is first across participants (table below).
- Later cards measure preference and misconceptions, not first
  comprehension. Score them separately; never average them in.
- Ask "what do you think this does?" before "which do you prefer?"
  Comprehension beats preference, every time.

| Participant | Card order |
| --- | --- |
| 1 | print, show, say, display |
| 2 | show, say, display, print |
| 3 | say, display, print, show |
| 4 | display, print, show, say |
| 5 | print, say, display, show |

## Verbatim intro (say this, nothing more)

> "I'm designing a programming language for beginners. I'll show
> you some short pieces of code, one at a time. There are no wrong
> answers and you're not being tested — the code is. Please say
> out loud what you're thinking as you look at each one. I won't
> explain anything until the end, even if you ask — that's
> deliberate, not rude."

Do not say: "output", "display on screen", "print to console", or
anything that gives the answer away. If they ask what a word
means: "What would you guess it means?"

## Part 1: output (the decision)

Show one card at a time, exactly as written, nothing else on it:

```text
print("Hello")
```

```text
show("Hello")
```

```text
say("Hello")
```

```text
display("Hello")
```

For each card, in this order:

1. "What do you think happens when this runs? Where does anything
   appear?" — record their exact words, and whether the first
   guess was right, before any prompting.
2. "Change it so it shows your name instead." — watch what they
   edit: the word, the quotes, the brackets. Note any hesitation
   over punctuation.
3. "Now make it show the answer to 2 + 3 instead of text." —
   do they write `2 + 3`, `"2 + 3"`, or `5`? Each tells us
   something different about how they think it works.

Watch specifically for:

- **print = paper.** If anyone thinks it uses a printer, that is
  a systematic misconception, not a silly answer. Record it.
- **say = speech.** Does anyone expect the phone/computer to speak
  aloud? That would rule `say` out or reserve it for speech.
- **show/display = screen.** Where on the screen? A popup? The
  whole screen changing?
- Quotes: does anyone read `"Hello"` as including the quote marks
  in what appears?

After all four cards:

4. "If you were writing this yourself tomorrow, which one would
   you pick, and why?" — record the pick and the reason verbatim.
5. "Was there a word you expected to see that wasn't there?"
   (Catches candidates we did not think of, e.g. `write`.)

## Part 2: agreed keywords (validation only, 5 minutes)

These are already decided; this checks beginners read them the
way Jason intends. Use whichever output word the participant
picked in Part 1, so this part does not contaminate Part 1.

```text
define pi = 3.14159
change score = 0
score = 10
pi = 3
```

1. "Which of these lines do you think are allowed?"
2. "Which value can change later? How can you tell?"
3. "The last line — what would you expect the computer to say
   about it, in your own words?" (Their wording is candidate
   diagnostic text. Steal good phrasing.)

```text
if score > 10 { show("You win") }
when button.clicked { show("Clicked") }
```

(with `show` replaced by their Part 1 pick)

1. "When does each message appear?"
2. "How many times can each one appear?"
3. "What if the button is never clicked?"

## Scoring and decision rule

Score each participant on one row:

| # | Background | First card | First guess right? | Misconception | Edited name OK? | `2 + 3` form | Final pick + why |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | | | | | | | |

Decision rule, agreed before seeing results so we cannot move
the goalposts afterwards:

1. A variant needs correct first guesses from a majority of the
   people who saw it first, with no systematic misconception
   (paper printer, speech) attached to it.
2. Tie-break, in order: success at the name/`2 + 3` edits, then
   final preference picks, then Jason's judgement.
3. If nothing clears rule 1, that is evidence for a different
   design (e.g. no keyword, expression value shown — which is
   what the current slice does), not for picking the least bad.
4. Fewer than 3 participants means "indicative", not decided.
   Record it as such in the reference.

## Afterwards

- Thank them, then explain what each card meant. Answer their
  questions; note any that reveal confusion we did not probe.
- Write results into `beginner-syntax-tests.md` the same day:
  date, background, card order, exact quotes for misconceptions
  and final picks. No names.
- Update the TangoCode reference with the outcome and whether
  the decision rule was met.
