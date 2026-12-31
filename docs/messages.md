# How the compiler words what it says

Every error, warning and hint is a `Diagnostic` (`crates/core/base/src/diagnostics/`), made of parts
that each say one thing:

| Part | In code | Says |
| --- | --- | --- |
| Headline | `Diagnostic::error(…)` | What's wrong, in one clause: not why, nor what to do. |
| Label | `Label::primary(span, …)`, `label(…)` | A fact about the code underlined. Never an instruction, nor the headline again; left empty where there's nothing to add. |
| Reason | `with_reason(…)`, `reason(…)` | The rule behind it, where it came up, or where was looked, when no label can say it. |
| Advice | `with_advice(…)`, `advice(…)` | What to do, one thing a line. |
| Fix | `with_fix(…)` | The edit, named by its verb: `change to x`, `remove x`, `add x`, `write x`. |

The parser and the shader compiler give these as `Notes`: words alone are the label, and
`reason(…).advice(…)` lines of their own.

**Severity.** An error: it can't be compiled. A warning very likely doesn't do what it reads like, and
is always shown. A hint means the same written more simply, and is shown with `--hints`.

**Words**

- Lower case, no full stop, present tense: `x is used after it's consumed`. What did happen outside
  the program may be past: `git failed`.
- `can't`, `isn't`, `doesn't`, never `cannot`, `could not` or `is not`.
- Code is tagged, `code(…)`, `ty(…)`, `path(…)`, `command(…)`, so a terminal colours it. In plain
  text, `"…"`, what's between backticks is tagged as code by itself.
- One wording for one thing:

| When | Say |
| --- | --- |
| Something the syntax needs isn't there | missing `;` |
| It isn't found | can't find module `x` |
| The prover can't show it | can't tell `c` holds here |
| It refers to itself | `x` depends on itself |
| It's there twice | `x` is defined twice |
| A number is too big | this number doesn't fit in 128 bits |
| Nothing uses it | `x` is never used |
| It can go | `x` isn't needed |
| It has a shorter form | `x` can be written `y` |
| It's another language's | som writes `x`, not `y`; som has no `x` |
| What a function produces | returns |
| How a value is found | worked out |
| When | while compiling; when the program runs |

Three of the prover's say what goes wrong instead: index `i` is possibly out of bounds; dividing by
`d`, which might be 0; `n` might not fit in a `u8`.
