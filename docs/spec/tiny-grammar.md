# TangoCode specification — Work order 1 slice

Status: provisional experiment (see ADR 0001). This describes only
what is implemented and tested today.

```text
program    := expression ";"? EOF
expression := primary ( "+" primary )*
primary    := INTEGER | "(" expression ")"
INTEGER    := [0-9]+        (checked i64 range)
```

- Whitespace, including newlines, may appear between any tokens.
- `+` is left-associative and checked: overflow is error TC101.
- The value of the program expression is printed by `tango run`.
- Anything else is a diagnostic with a stable code and location:
  TC001 unexpected character, TC002 literal out of range,
  TC003 expected an expression, TC004 expected end of program,
  TC005 expected `)`, TC006 nested too deeply, TC101 overflow.

Not yet specified or implemented: bindings, functions, types,
strings, conditionals, loops, events, tasks, modules, output syntax.
Those follow the v0.2 design guide and beginner usability testing.
