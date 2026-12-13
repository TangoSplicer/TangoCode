# Beginner usability tests for TangoCode syntax

Decision (Jason, 13 December 2026): beginner usability tests come
**before** choosing new keywords. Agreed keywords (`define`,
`change`, `function`, `if`, `when`) are already settled; everything
else — starting with output — is tested first.

## How to run a session

- One beginner at a time, thinking aloud. No teaching during tasks;
  note where they hesitate, misread, or guess wrong.
- Show one variant at a time. Ask "what do you think this does?"
  before "which do you prefer?" — comprehension beats preference.
- Record: correct first guess? time to answer? exact words they use.
- A variant wins only if beginners predict it correctly unaided.

## Test 1: output (blocks Work order 2 examples)

Show each in isolation, in random order:

```text
print("Hello")
show("Hello")
say("Hello")
display("Hello")
```

Tasks: (a) What appears, and where? (b) Change it to show your name.
(c) Show the result of `2 + 3` instead of text.

## Test 2: bindings (validates agreed `define`/`change`)

```text
define pi = 3.14159
change score = 0
score = 10
pi = 3
```

Tasks: (a) Which of these lines are allowed? (b) Which value can
change later, and how can you tell? (c) What error would you expect
from the last line, in your own words?

## Test 3: condition vs event (validates `if` vs `when`)

```text
if score > 10 { show("You win") }
when button.clicked { show("Clicked") }
```

Tasks: (a) When does each message appear? (b) How many times can
each appear? (c) What happens if the button is never clicked?

## Results

None yet. Record date, participant background (no names needed),
variant order, and outcomes here as sessions happen.
