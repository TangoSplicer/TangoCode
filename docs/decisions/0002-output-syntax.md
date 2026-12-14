# ADR 0002: Output syntax is `show(...)`

Date: 13 December 2026
Status: accepted. Proposed by Muse and agreed by Jason on 13 December 2026 ("I agree with you on all so far"), including the decision principles and the no-outside-help approach.
Supersedes the plan to choose output syntax through beginner
usability testing with outside participants: Jason decided on
13 December 2026 that beginner-friendliness will be decided by
Jason and Muse, with no outside help. The usability documents
are kept as a record and for possible future use if real users
arrive; they are not evidence for this decision, and this ADR
must not claim they are.

## Decision principles (how we judge "beginner friendly" ourselves)

1. **Plain verb, everyday meaning.** The word should mean in
   TangoCode what it means in ordinary English.
2. **No misleading physical metaphor.** It must not imply paper,
   speech, a file, or hardware that is not involved.
3. **Works everywhere TangoCode runs.** Scripting terminal,
   Linux desktop and Android app alike — output is not always
   a console.
4. **Short and easy to type** on a phone keyboard in Termux.
5. **Distinctive but not cute.** TangoCode is not English-like
   prose and not a children's toy; it should still feel like a
   real language an advanced user respects.
6. **Consistent with the agreed keywords.** `define`, `change`,
   `function`, `if`, `when` are all plain, short, everyday words.
   Output should sit naturally beside them.
7. **Errors can teach.** When a beginner misuses it, the
   diagnostic should be explainable in one plain sentence.

## Candidates

| Word | For | Against |
| --- | --- | --- |
| `print` | Every programmer knows it; Python beginners meet it first | Means paper/printer in everyday English; console-bound metaphor; borrowed convention, not TangoCode's own |
| `show` | Plain verb; "show this on the screen" is exactly what happens; works in terminal and app UI; short; already used in the v0.2 guide examples | Slightly broad — show where? Answered by context/host, like `when` |
| `say` | Friendly; Scratch uses it | Implies speech aloud; reserves nothing for actual speech features later; childish for advanced use |
| `display` | Accurate for screens | Long to type; formal; noun as easily as verb; console output is not really a "display" |
| `write` | Short, plain | Implies writing to a file; needs a destination to make sense |

## Decision

Output is the built-in function **`show`**:

```text
show("Hello")
show(2 + 3)
show(score)
```

- One argument for now. Multiple arguments and string
  interpolation are later decisions, not invented here.
- `show` displays the value's text form. In the CLI host that
  is a line on standard output; in a future app host it is the
  app's output area. The language semantics do not change.
- `show` returns `Unit`: it does something, it does not produce
  a value to calculate with. Using its result in arithmetic is
  a type error with a plain-English diagnostic.
- `show` is a reserved built-in name for now, so a beginner
  cannot accidentally redefine it and confuse themselves.
  Shadowing rules can be revisited with modules.
- The Work order 1 behaviour (CLI prints the program
  expression's value) was a slice expedient. Once statements
  exist in Work order 2, programs show output explicitly with
  `show(...)`; whether a bare final expression still displays
  is decided with the statement grammar, not assumed here.

## Consequences

- Work order 2 examples and the calculator use `show(...)`.
- Strings (`Text`) become necessary to make `show("Hello")`
  real; they were already in Work order 2 scope.
- If real beginners ever do use TangoCode and stumble over
  `show`, this ADR is revisited with that evidence. Until then
  it stands on the principles above, honestly labelled as our
  judgement, not user research.
