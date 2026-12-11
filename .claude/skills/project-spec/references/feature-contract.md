# The feature contract and the card

How "every feature is a function" is written down, in any language, and the template of a card. Adapt the names to
the project's language and words; keep the ideas.

## Contents

- Why
- The four kinds
- Operations: questions, reads, refusals, plans
- Signatures in a few languages
- Identifiers
- The card

## Why

A feature written as one function, with everything it needs given to it and everything it does returned from it, can
be read in one place, tested without a UI, a network or a disk, shown before it runs, logged as it runs and undone
after. The machinery that feeds these functions and carries out what they return is written once; the features are
many.

## The four kinds

| Kind | What it is | Pure? |
| --- | --- | --- |
| **Read** | Asks the outside world something (a database, an external program, the disk, an API) and returns data. Changes nothing. Split into building the request and parsing the answer, both pure, so that parsing is tested on recorded answers. | The two halves are. |
| **Operation** | Something the user does that changes something. Returns questions, then a plan of effects. Runs nothing itself. | Yes. |
| **View** | How state is shown and what the user can do there. Returns intents. Changes no state, runs nothing. | Yes, given its state. |
| **Derivation** | Turns data into other data: a layout, a diff, a formatted text, a ranking. | Yes. |

A feature the user sees is usually one Operation or View plus the Reads and Derivations it uses; its card names them.

## Operations: questions, reads, refusals, plans

An operation is called again and again by an engine, each time with what has been learned so far, and each time says
what it needs next:

- **Ask** a question of the user (text with validation, pick one, pick many, confirm). The answer comes back by key.
- **Read** something more; the result comes back by key.
- **Refuse**, saying why in words for the user.
- **Run** a plan: a title, the steps in order (each exactly what the preview shows and the log records), how dangerous
  it is, how Undo takes it back, and what follows on success and on failure (select something, open a page, copy to
  the clipboard, offer a next step, say something).

The engine, not the feature, decides whether to show the plan first (from a setting and the plan's danger), runs the
steps, logs them, records what Undo needs, and reads the state again. A step is the only way a feature changes
anything; no feature touches the disk, the network or a process directly.

Not every project needs every part. A web API may have no questions (the request carries the answers) and a CLI may
have no views. Keep what applies and say what was left out.

## Signatures in a few languages

Rust:

```rust
pub fn create(context: &Context, answers: &Answers) -> Outcome
pub enum Outcome { Ask(Question), Read(Query), Refuse(Refusal), Run(Plan) }
```

TypeScript:

```ts
export function create(context: Context, answers: Answers): Outcome
type Outcome =
  | { kind: 'ask'; question: Question }
  | { kind: 'read'; query: Query }
  | { kind: 'refuse'; reason: string }
  | { kind: 'run'; plan: Plan };
```

Python:

```python
def create(context: Context, answers: Answers) -> Outcome: ...
Outcome = Ask | Read | Refuse | Run   # dataclasses
```

`Context` is an immutable snapshot: the state as last read, the settings, the item the feature was invoked on, the
current time, the platform. A feature never reads the clock, the environment or a global.

## Identifiers

`area.action`, lower case, words joined by `-`: `branch.create`, `graph.fold-merge`. The identifier:

- heads its card;
- names its function, in the module of its area (`features::branch::create`, `features/branch/create.ts`). When the
  action is a keyword of the language (`continue`, `delete`, `import`), choose another word for the action
  (`continue-operation`), not an escape;
- is written in the function's doc comment (`Feature: branch.create`);
- starts the name of each of its tests (`branch_create__refuses_a_taken_name`);
- when the project picked the rule of the elements (code-rules.md, *Rules to offer*), is carried by every control that
  starts the feature, with where the control is: `branch.create@toolbar`, `branch.create@branch-menu`;
- with the rule of the codes, starts the code of each of its refusals: `branch.create/name-taken`.

Fix the list of areas and their prefixes before writing cards, and give it to everyone who writes cards.

## The card

Leave out a line that does not apply rather than writing "none", except **Danger** and **Undo** on an operation, which
are always said. In an existing project add **Implemented in**, **Tested by** and, when it applies, **Differs** (see
existing-project.md).

````markdown
### `area.action` — Title in sentence case

What it is for, in one or two sentences, from the user's side.

- **Kind**: Operation | Read | View | Derivation
- **Function**: `features::area::action(context, answers) -> Outcome`
- **Entry points**: where the user finds it (toolbar, a context menu, the command palette, a key, a route). With the
  rule of the elements, each control's place in code: the toolbar (`@toolbar`), the menu of a branch (`@branch-menu`).
- **Offered when**: the conditions under which the entry points show it.
- **Asks**: the questions, in order, with their defaults.
- **Reads**: the queries it needs before it can decide, and why.
- **Plan**: the steps, as they appear in the log.
- **Danger**: None | Confirm, because… | Destructive, because…
- **Undo**: how it is taken back, or why it cannot be.
- **After**: what is selected, said or offered once it has run.
- **Refuses**: when, and what it says; with the rule of the codes, each with its code: a taken name (`/name-taken`).
- **Commands**: with the rule of the commands, the commands the platform registers for it (`app.createBranch`).
- **Settings**: the settings that change what it does.
- **Uses**: other features, reads and derivations, by identifier.

Acceptance:

- [ ] A sentence a test can check, from the user's side, with exact values.
- [ ] …
````

A Derivation card replaces the operation lines with the **rules of its result**: inputs, outputs, invariants, and
worked examples (input → output). For an algorithm, name a published one to implement and say what the result must
satisfy, rather than describing an implementation.

### What makes an acceptance line good

- It can fail. "Works correctly" cannot; "Creating `feature/x` from `main` runs `git branch feature/x main`" can.
- It is about what the user sees or what the outside world ends up as, not about internal calls.
- It has the exact numbers, texts and commands: 300 files, *Nothing to undo*, `--force-with-lease`.
- It covers the refusals and the edge cases the card names, not only the happy path.
