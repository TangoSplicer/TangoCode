# TangoCode error catalogue

Every diagnostic code, its plain explanation (the same text
`tango explain TC202` prints), and whether it is retired.
Retired codes are never raised again but stay explainable forever.
Source of truth in code: `codes::CATALOGUE` in tango-syntax;
a test keeps this file, the spec and the code in step.

| Code | Name | Explanation |
|---|---|---|
| TC001 | Unexpected character | That character is not part of TangoCode here. Remove it or check for a typo. |
| TC002 | Integer too large | That whole number is too large. Use a smaller number or Decimal. |
| TC003 | Expected a value | A value is missing here, like a number, text or name. |
| TC004 | Expected end of program | Extra writing follows the end of the program. Remove it. |
| TC005 | Expected closing bracket | A closing bracket ) is missing. |
| TC006 | Nested too deeply | This is nested too deeply. Split it into smaller named steps. |
| TC007 | Expected a name | A name is missing here. |
| TC008 | Expected equals | Use = to give the name its value, like define score = 0. |
| TC009 | Expected end of statement | Something extra follows this statement. Check for a missing bracket or operator. |
| TC010 | Text not closed | Text needs a closing quote mark. |
| TC011 | Unknown escape in text | That backslash escape is not one TangoCode knows. Check the text. |
| TC012 | Expected call brackets | Calls use brackets, like show(score), and separate values with commas. |
| TC013 | Word not available yet | That word is reserved for later and does not work yet. |
| TC014 | Expected a block | A block in braces { ... } is expected here. |
| TC015 | Expected closing brace | A closing brace } is missing. |
| TC016 | Chained comparison | Comparisons cannot be chained. Write them separately with and. |
| TC017 | Expected a type | A type is expected here, like Int, Decimal, Float64, Text or Bool. |
| TC018 | Expected function header | A function header needs : types and -> result type. |
| TC019 | Malformed number | That number is written in a way TangoCode cannot read. Check it. |
| TC101 | Integer overflow | That whole-number answer is too large and was stopped instead of wrapping round. |
| TC102 | Loop or step limit | The program took too many steps and was stopped. Check for a loop that never ends. |
| TC103 | Call depth limit | Functions called each other too deeply. Check for recursion with no stopping case. |
| TC104 | Division by zero | Cannot divide by zero. |
| TC105 | Maths domain error | That maths has no real answer here, like the square root of a negative number. |
| TC106 | Conversion failed | That value cannot be converted that way. Only numbers convert, and only when they fit. |
| TC107 | Index out of bounds | That position is outside the list. Positions start at 0. |
| TC108 | Memory limit | A list, map or text grew too large and was stopped to protect memory. |
| TC109 | Internal error | Something went wrong inside TangoCode itself. That is a TangoCode bug, not your code. |
| TC201 | Unknown name | Check the spelling, or define it first with define name = ... . |
| TC202 | Cannot change define | define never changes. Use change if it needs to. tango fix can do this for you. |
| TC203 | Name already defined | That name is already defined here. Pick a new name or remove one. |
| TC204 | Type mismatch | Types do not match. TangoCode never silently converts; convert explicitly, like Decimal(x). |
| TC205 | show needs one value | show needs exactly one value in brackets, like show(score). |
| TC206 | Calling a value | Only a function can be called with brackets. That name holds a value. |
| TC207 | break or continue outside loop | break and continue only work inside a while or for each loop. |
| TC208 | Condition is not Bool | A condition must be true or false, not a number or text. |
| TC209 | return in wrong place | return only works inside a function. |
| TC210 | Function result mismatch | A function final expression must match its declared -> Type. |
| TC211 | Wrong call arguments | Wrong arguments in a call. Check how many values it takes and their types. |
| TC212 | Result needs context | success and failure need the full Result type. Annotate it, like define r: Result<Int, Text> = success(1). |
| TC213 | match needs Result, Option or record | match needs a Result, Option or record value. |
| TC214 | match not exhaustive | A match must cover every case: success and failure, or some and none. |
| TC215 | Result dropped | A Result cannot be ignored or shown. match it, or pass it on with try. |
| TC216 | try in wrong place | try only works inside a function that returns a Result with the same error type. |
| TC217 | Retired: experimental pack | Retired code. That feature is stable now; just run it without trying. |
| TC218 | Retired: modules experimental | Retired code. Modules are stable now; just run it. |
| TC219 | Module not found | That module file cannot be found. Check the name and that it sits beside the file that uses it. |
| TC220 | Module cycle | Modules use each other in a circle. Break the circle. |
| TC221 | Retired: text experimental | Retired code. Text features are stable now; just run it. |
| TC222 | Module name clash | Two modules provide the same public name. Rename one. |
| TC223 | Module top level | A module file may only contain use, function, record and define. Move the rest into your main program. |
| TC224 | use not at top | use lines must sit at the top of the file. |
| TC225 | Module limit | Too many modules, or modules nested too deeply. |
| TC226 | Retired: async experimental | Retired code. Tasks are stable now; just run it. |
| TC227 | Task misuse | That task was used in a way tasks do not allow, like awaiting it twice. |
| TC228 | Option needs context | some and none need the full Option type. Annotate it, like define answer: Option<Int> = none. |
| TC229 | Option dropped | An Option cannot be ignored or shown. match it with some(name) and none. |

Checked 25 Dec 2026 (1.13.1 local; 1.13.0 signing transcription only): catalogue unchanged, TC001-TC229 as above; no new codes in ADR 0042.
