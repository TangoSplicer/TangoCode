# Recruiting beginners when it is just Jason

Constraint recorded 13 December 2026: Jason has no one he can ask
to take part. That does not end beginner testing, but it changes
the method from moderated sessions to asynchronous recruitment,
and it must not be faked with simulated beginners. An AI playing
a beginner can dry-run the script for ambiguities; it is not
evidence and must never be scored as a participant.

## Option A: async form, shared publicly (recommended)

A 3-minute form anyone can complete on a phone. The first-card
design survives if the form exists in four versions, one per
first variant, and links are rotated — or one form that shows a
single randomly chosen first card before revealing the rest.

Form structure (wording matters; do not give the answer away):

1. Screening: "How much programming have you done?" — None /
   A little (tutorial, school) / I write code regularly.
   Only the first two count as beginners; the third group's
   answers are recorded separately and never pooled.
2. First card (one variant only): `print("Hello")` (or show /
   say / display). "What do you think happens when this runs?
   Where does anything appear?" Free text. This is the clean
   measurement, exactly as in the facilitator script.
3. "Change it so it shows your name instead. Type the whole
   line." Free text.
4. "Now make it show the answer to 2 + 3 instead of text."
   Free text.
5. The other three variants, together: "Which of these four
   would you pick if you were writing this yourself, and why?"
6. "Was there a word you expected to see that wasn't there?"
7. Optional: define/change and if/when comprehension, using the
   participant's picked word. Keep after the output questions.

Decision rule is unchanged from the facilitator script, with
one adjustment: async free text cannot be probed, so ambiguous
answers score as "unclear", never as correct. Fewer than 3
beginner responses means indicative only, not decided.

Where to share it, in order of likely beginner density:

- Jason's own Facebook / Instagram / Threads. Followers are
  mostly not programmers, which is exactly the audience.
  Draft post below; Jason approves before anything is posted.
- r/SampleSize (built for surveys; screening question matters).
- Local/community groups (Brighouse/Calderdale) — high beginner
  density, low response rate, no cost.
- Avoid r/learnprogramming and developer Discords as the main
  source: respondents there already know `print`, which would
  rig the result toward programmer convention.

Draft post (Jason to approve/edit; nothing posted without him):

> I'm designing a programming language for complete beginners
> and I need a few people who DON'T code to sanity-check it.
> 3 minutes, 6 questions, no wrong answers — if anything is
> confusing, that's the language's fault, not yours, and it's
> exactly what I need to hear. [form link]

## Option B: paid participants

UserTesting / PlaybookUX-style panels can supply screened
non-programmers for a moderated or unmoderated session. Real
evidence, real cost, and overkill until there is more than one
syntax question to ask. Park unless a later decision justifies
spending money.

## Option C: park the decision, keep building

Work order 2 does not strictly need the output keyword: the
current slice prints the expression value with no keyword at
all, and bindings/functions can be built and tested the same
way. Output syntax can stay explicitly provisional — guide
examples use `show(...)`, marked experimental — until real
beginners exist to test. Risk: provisional syntax hardens into
habit and examples. Mitigation: mark it provisional in the
spec, README and reference, and keep the test ready to run.

## Recommendation

A, then C in parallel: publish the async form and share it
once, and meanwhile do not let the missing keyword block
Work order 2. If the form returns 3+ beginner responses, apply
the decision rule. If it returns nothing after a fair share,
record that honestly and revisit — do not substitute AI
personas, programmer friends, or Jason's own guesses and call
it beginner evidence.
