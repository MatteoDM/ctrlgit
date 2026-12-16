# Code rules

How to write `code-rules.md`: numbered rules grouped by theme, each with where it comes from and how it is
enforced, so that a review can cite "R6.1" and a reader can tell a convention from a whim.

## Contents

- The form of a rule
- Sources to cite
- The themes, with rules to start from
- Rules to offer (among them: the documents for the user promise only what the specification says)
- Language sets: Rust, TypeScript, Python
- The table of what the tool checks

## The form of a rule

```markdown
- **R6.1** A function has at most 60 lines, 5 parameters and 3 levels of nesting. More parameters become a named
  struct; more nesting becomes a named function. *Source: Power of Ten, rule 4 (60 lines); project choice (5, 3).*
  *Enforced: clippy too_many_lines, too_many_arguments.*
```

- One idea per rule, stated so that a change either breaks it or does not.
- The reason when it is not obvious, in a clause.
- **Source**: a standard, a guideline, the language's own convention, or *project choice*. Be honest: most numbers are
  choices.
- **Enforced** by a tool, or *Review* when only people check it. In an existing project, also *followed* or *target*
  (existing-project.md).
- A change that needs to break a rule changes the page first, in its own commit, with the reason.

## Sources to cite

Cite what a rule really comes from; do not dress a choice up as a standard.

| Source | Good for |
| --- | --- |
| Gerard Holzmann, "The Power of Ten — Rules for Developing Safety-Critical Code" (NASA/JPL, 2006) | Short functions (about 60 lines), simple control flow, bounded loops, checked return values, few globals, compiler warnings as errors. |
| ISO/IEC/IEEE 29148:2018 (requirements engineering) | That requirements, here the cards, are unambiguous, verifiable and traceable. |
| ISO/IEC/IEEE 42010 (architecture description), or the arc42 template | The structure of the architecture page, when the project wants a formal one. |
| ISO/IEC/IEEE 29119 (software testing) | Vocabulary and structure of the test documents, when wanted. |
| Michael Nygard, "Documenting Architecture Decisions" (2011) | The decisions page: context, decision, consequences; replaced, never edited away. |
| Keep a Changelog | The `Unreleased` section and the form of the changelog. |
| Eric Evans, "Domain-Driven Design" (2003): the ubiquitous language | Names taken from the glossary, in the code as on screen. |
| OWASP ASVS; the CWE list (for example CWE-88, argument injection) | Rules for secrets and untrusted input, each answering a threat of the security page. |
| ISO/IEC 25010:2023 | Rules that serve a quality goal (performance, accessibility), when the quality page names one. |
| WCAG 2.2, success criterion 4.1.2 (Name, Role, Value); Testing Library's "Which query should I use?" | That every control has a role and a name a person and a test can find it by; a stable identifier as the fallback. |
| WCAG 2.2 levels A and AA; axe-core's rule set | An accessibility check in the UI tests. |
| RFC 9457, Problem Details for HTTP APIs | A stable code for each kind of error, apart from its message. |
| The SPDX license list | Naming the licenses a dependency may have. |
| Rust API Guidelines; rustdoc; clippy; rustfmt | Rust naming, documentation, lints, layout. |
| The Safety-Critical Rust Coding Guidelines (Rust Foundation consortium), the Ferrocene Language Specification | Rust where failure is costly. |
| MISRA C / C++, CERT C | C and C++ where failure is costly. |
| The TypeScript handbook's strict options; typescript-eslint; Prettier | TypeScript. |
| PEP 8, PEP 257, PEP 484; ruff; mypy or pyright | Python. |
| The project's existing `AGENTS.md`, `CONTRIBUTING.md`, linters | An existing project's conventions, which come first. |

## The themes, with rules to start from

Start from these and keep only what the project wants. Number them `R<theme>.<n>`.

1. **Dependencies.** What may be depended on (anything; an allowlist with exact versions; nothing outside the
   repository with named exceptions). Which modules may use which (the architecture's picture). Which external
   programs may be run, and from where. How the tool checks it (lockfile against an allowlist; import graph).
2. **Features are functions.** One public function per card, named from its identifier, with the identifier in its doc
   comment; operations pure; only the engine runs effects; reads split into request and parse; views return intents;
   each acceptance line has a test named after the identifier.
3. **Purity and effects.** The pure modules use no I/O, clock, environment, randomness or threads; time is passed in;
   no global mutable state; output that is compared (screen, log, files) is deterministic.
4. **Errors.** No crash on a path a user can reach; one error type per module with what the user needs; errors said in
   the domain's words, with the raw cause under details; nothing swallowed without a logged reason; a failing step
   stops its plan.
5. **Unsafe code and the system** (when the language has an escape hatch or FFI): only in one module, each use
   justified in a comment, wrapped at once in safe functions that own what they create.
6. **Size and shape.** Lines per function and per file, parameters, nesting; modules that do one thing their name says
   (no `utils`); few public items; types that carry meaning instead of bare strings; no boolean parameters that switch
   behavior; exhaustive matches.
7. **Names.** Words, not abbreviations; types are nouns, functions verbs, predicates questions; the terms of the
   glossary, with the name its **In code** column gives, and never a word in its **Avoid** column (`catalog.py` checks
   the documents; the project's check can do the same for UI text); no negated names.
8. **Comments and documentation.** Every public item documented; comments say what and why from the user's side, not
   how; a surprising line says why; algorithms cite their publication; no commented-out code; no TODO without an open
   question; a visible change updates its card in the same commit.
9. **The external tools the product drives** (git, a database, a cloud API): how they are invoked safely (arguments,
   never a shell; machine-readable output; no interactive prompts), version requirements as named constants.
10. **User interface.** Text short, plain, in sentence case, word for word from the card, kept in one place; colors and
    sizes from theme tokens; everything reachable by keyboard; every control has a role and an accessible name; the UI
    thread never waits. Identifiers on the elements are a rule to offer (below).
11. **Tests.** Pure code as tables of cases; parsers on recorded real output, including the awkward cases; operations as
    functions and as plans run against throwaway real resources; views as snapshots; a fixed bug gets a test that
    failed before; deterministic tests (seeded randomness, fixed time).
12. **Formatting and lints.** The formatter and its configuration; the linter's configuration, with warnings as errors;
    line endings and encoding.
13. **Changes and commits.** One commit per piece of work; the message's form; what a commit must pass; changelog and
    card in the same commit; who pushes and publishes.
14. **Secrets and untrusted input** (when there is a security page; each rule cites the threat it answers, `T<n>`).
    Secrets kept only in the system's store, never in settings files, logs, command previews, crash reports or
    screenshots; untrusted input (files, repositories, replies of services) parsed with limits on size and depth, never
    run or interpreted; arguments to external programs passed as a list, with `--` before names that could start with
    `-`; no network call the user did not cause or a setting did not allow.
15. **Stored data** (when there is a stored data page). Every stored format carries a version; an older version is
    migrated by a function with a test that reads a recorded old file; a newer version is never overwritten; a damaged
    file is kept aside and never crashes the program; writes are atomic (write beside, then rename); a change to a
    format adds its migration in the same commit.

## Rules to offer

Some rules cost work on every change, or a migration of what exists, and a project may rightly not want them. Do not
write them by default: offer each by name, with what it gives and what it costs for this project, and write only those
the user picks, in their theme, with the next free number. In an existing project a picked rule usually starts as
*target*, kept by code that is changed anyway; its check runs in the CI once it passes, and until then the names it
reports that are not done yet can be passed to `--ignore`, a list that only shrinks.

| Rule | Gives | Costs | Suits | Check |
| --- | --- | --- | --- | --- |
| Elements carry their feature | From a control to its card and tests in one search; stable names for UI tests | An attribute per control, places on the cards | A UI with UI tests | `catalog.py --sources` |
| Every command has a card | No feature without a card, no card without its command | A **Commands** line per card | Commands registered in one place (a manifest, a CLI, routes) | `catalog.py --commands` |
| Every card has a test named after it | No card left untested; a renamed card finds its tests | Test names that follow the cards | Any project with tests | `catalog.py --tests` |
| Refusals and errors have codes | Tests, logs and reports name a refusal by a code that a reworded message keeps | A code per refusal, listed on the card | A product with users who report problems | `catalog.py --sources` |
| The log names the feature | From a line of the log to the card that planned it | A prefix per step | Products with a log or error reports | Review, and a test of the engine |
| Settings declared are documented | No hidden setting, no documented one that is gone | A row per setting | A product with settings | `catalog.py --settings` |
| Accessibility checked by a test | Accessibility problems fail a test instead of waiting for a user | UI tests; fixing what they find | A UI with UI tests | The UI tests |
| Licenses and sources of dependencies | No dependency the project may not ship; no package from an unknown place | A list of licenses; a tool in the CI | Anything distributed | cargo-deny, license-checker, pip-licenses |

### Elements of the interface carry the identifier of their feature

What it gives: from a button or a menu entry to its card, its function and its tests with one search; tests that find
an element by a name that does not change when its text is reworded or translated; a check that every place a card
names exists in the interface, and that nothing in the interface starts a feature without a card. What it costs: an
attribute on every control that starts a feature, and the places listed on the cards. It suits a project with a UI and
UI tests; it gives little to a CLI or a library.

The rule to write, in theme 10:

```markdown
- **R10.n** Every control that starts a feature (button, menu entry, link, field that acts when changed) carries the
  identifier `area.action@place` of its card and of where it is, written whole in the code, never built from parts:
  `data-feature="branch.create@toolbar"`. The card lists its places in **Entry points**. Tests find a control by its
  role and accessible name first, and by this identifier when the name repeats or changes. *Source: WCAG 2.2, 4.1.2
  (Name, Role, Value); Testing Library's query priority; project choice for the form.*
  *Enforced: `catalog.py --sources`.*
```

- The attribute is the platform's own where it has one: `data-*` on the web, `accessibilityIdentifier` on Apple
  platforms, `testTag` in Jetpack Compose, `AutomationId` in Windows UI Automation. The value has the same form
  everywhere.
- Only controls that start a feature; a container, a label or a picture has none.
- The place is a word of the interface, from the glossary where it names one: `toolbar`, `branch-menu`, `palette`.
- A command run from the command palette or a key is not an element: it is the next rule's.
- Written whole so that a search finds it, and so that `catalog.py --sources <folders>` can check it: every place a
  card lists is somewhere in those folders, and every `area.action@place` there is a card that lists that place. Point
  it at the product's sources, not at the tests, or a test alone will satisfy it.

### Every command the platform registers has a card

What it gives: what the user can run is what the catalog describes, both ways; a command added without a card, or a
card whose command was removed, fails the check. What it costs: a **Commands** line on each card that has one, and a
card (or a reason in `--ignore`) for each internal command. It suits projects whose commands are declared in one place:
a VS Code `package.json`, the subcommands of a CLI, the routes of an API, a table of key bindings.

The rule to write, in theme 2:

```markdown
- **R2.n** Every command the product registers is on the **Commands** line of exactly one card, and every command a
  card lists is registered. A command with no feature behind it (focus a view, an internal step) is named in the
  check's ignore list with why. *Source: ISO/IEC/IEEE 29148 (traceable requirements); project choice.*
  *Enforced: `catalog.py --commands <files>`.*
```

- `--commands` reads the files that register the commands. The default pattern finds `"command": "…"`, which fits a
  VS Code `package.json`; another registry gives its own with `--command-pattern`, a regular expression whose first
  group is the command: `@app\.(?:get|post|put|delete)\("([^"]+)"` for the routes of a Flask app,
  `\.command\(["']([a-z-]+)` for a CLI built with commander.
- The command is written on the card as the platform names it: `` - **Commands**: `gitardo.createBranch` ``.

### Every card has a test named after it

What it gives: the step from "each acceptance line has a test" (theme 2) to a check; a card nobody tests is listed,
and a test whose card was renamed or removed is found. What it costs: test names that start with the card's identifier,
in every new test. It suits any project with tests.

The rule to write, in theme 11:

```markdown
- **R11.n** Every card has at least one test whose name holds its identifier: `describe('branch.create', …)`,
  `fn branch_create__refuses_a_taken_name()`, `def test_branch_create__refuses_a_taken_name()`. A test title or name
  that starts with an identifier of an area of the catalog names a card that exists. *Source: ISO/IEC/IEEE 29148
  (verifiable, traceable requirements); project choice for the form.* *Enforced: `catalog.py --tests <folders>`.*
```

- The check takes the identifier as written (`branch.create`) or with `_` for `.` and `-` (`branch_create`), followed
  by `__` or the end of the name.
- A test of several cards names each of them, or there is one test per card.
- In an existing project, the cards reported *NO TEST* are the debt of the testing page; they go in `--ignore` until
  their area is tested, and the list only shrinks.

### Refusals and errors have codes

What it gives: a refusal or an error has a name that does not change when its message is reworded or translated, so
that tests check the code rather than the text, the log and a user's report name it exactly, and the card says which
refusals exist. What it costs: a code per refusal, written where it is raised and listed on the card. It suits a
product whose users report problems, or whose messages are translated.

The rule to write, in theme 4:

```markdown
- **R4.n** Every refusal and every error the user can meet has the code `area.action/reason` of the feature that
  raises it, written whole where it is raised: `refuse('branch.create/name-taken', …)`. The card lists its codes in
  **Refuses** as `/reason`. Tests check the code, not the message; the log writes it; the message may show it under
  details. *Source: RFC 9457 (problem details: a stable type for each error); project choice for the form.*
  *Enforced: `catalog.py --sources`.*
```

- Errors that are not a feature's (the disk is full, the network is down) get codes of the area that handles them,
  with a card, or are left out of the rule by name.
- `catalog.py --sources` reports a code a card lists that no source raises, and a code of an area of the catalog in
  the sources that no card lists.

### The log names the feature

What it gives: from a line of the log, or an error report, to the card that planned it and its function. What it costs:
little where one engine runs every plan and writes the log (one prefix in one place); a change to every log call
otherwise. It suits products with a log, an output channel or error reports.

The rule to write, in theme 4:

```markdown
- **R4.n** The log writes each step with the identifier of the feature that planned it, `[branch.create] git branch
  feature/x main`, and an error report carries the identifier and the code of the refusal (R4.m). The engine writes
  the prefix, not each feature. *Source: project choice.* *Enforced: a test of the engine that runs one plan and
  reads the log.*
```

### The settings declared are the settings documented

What it gives: no setting that only the code knows, and no documented setting that no longer exists. What it costs: a
row in the settings page for every setting, in the commit that adds it. It suits any product with settings declared in
a file (a VS Code `package.json`, a JSON schema, a typed configuration).

The rule to write, in theme 8:

```markdown
- **R8.n** Every setting the product declares is a row of the settings page, with its default and the cards it
  changes, and every row is a declared setting. *Source: project choice.* *Enforced: `catalog.py --settings <file>`.*
```

- `--settings` reads a VS Code `package.json` (`contributes.configuration`) or a JSON schema (`properties`) as they
  are; another file gives `--setting-pattern`, a regular expression whose first group is a setting's name.
- The settings page is the docs' file whose name holds `settings`; the names are the first column of its tables.
  Settings of the platform that the page mentions (a fallback to the editor's own setting) go in `--ignore`.

### The documents for the user promise only what the specification says

What it gives: a README, a user guide and release notes that stay true. They are written for people deciding whether
to use the product, so they drift toward claims no one checks (*instant*, *lightweight*, *< 60 MB*), and no card owns
their general sentences. What it costs: a measured scenario in the quality page before any number of speed or memory
can be written, and a check that reads the documents. It suits any project whose README or guide is read by users.

The rule to write, in theme 2, beside the rule that a visible change updates its card:

```markdown
- **R2.n** The README, the user guide and the release notes are derived from the specification: they promise only
  what a card or a scenario of the quality page says. A number of a quality (ms, FPS, MB of memory, seconds to start)
  cites its measured scenario (`QA16`) in the same paragraph, or the sentence is not there; a size or a time that is
  a behavior (a limit, a timeout) is the one its card writes; a claim without a number (*fast*, *safe*) has a card or
  a scenario behind it, or goes. *Source: project choice.* *Enforced: a script beside `catalog.py` for the numbers,
  the configuration example, the shortcuts and the command names; review for the rest.*
```

- The check is the project's own script, since the shapes differ: numbers with a unit and the `QA` they cite; the
  keys of a configuration example against the declared settings (and their defaults, where the script can read
  them); the shortcuts written against the one place the code declares them; command names against the registry.
  Give each check a test case that must trip it, run before the real documents, so that a check that silently stops
  finding anything fails.
- Exceptions are few, listed in the script with their reason.
- A first pass over the documents is part of adopting the rule: every claim against the code or a measure, by
  readers in parallel, each false sentence checked by another reader before it is corrected.

### Accessibility checked by a test

What it gives: missing names, wrong roles, poor contrast and traps for the keyboard fail a test instead of waiting for
a user to find them. What it costs: UI tests that open each page, and the work of fixing what the first run finds. It
suits a product with a UI and UI tests; it is the check behind the accessible names of theme 10.

The rule to write, in theme 10:

```markdown
- **R10.n** Every page and view passes an automated accessibility check in the UI tests, against the rules of
  WCAG 2.2 levels A and AA that the tool covers; a rule disabled on purpose is named in the test with why.
  *Source: WCAG 2.2; the tool's rule set.* *Enforced: the UI tests (axe-core).*
```

- Tools: axe-core (`@axe-core/playwright`, `jest-axe`, `vitest-axe`) on the web and in webviews; the Accessibility
  Inspector's audit and `XCUIApplication.performAccessibilityAudit()` on Apple platforms; the Accessibility Test
  Framework in Espresso on Android.
- An automated check finds part of the problems, not all: say so on the testing page, with the manual checks (a
  screen reader, the keyboard alone) that complete it before a release.

### Licenses and sources of dependencies

What it gives: no dependency under a license the project may not ship with, and no package from a registry or a
repository nobody chose. What it costs: a list of allowed licenses, a tool in the CI, and a decision for each new
license. It suits anything distributed, open or not.

The rule to write, in theme 1:

```markdown
- **R1.n** Every dependency, direct or not, has a license of the allowed list (`MIT`, `Apache-2.0`, `BSD-2-Clause`,
  `BSD-3-Clause`, `ISC`, …, by SPDX identifier), comes from the registry the project names, and is pinned by the
  lockfile. A new license, or a new source, is a decision. *Source: the SPDX license list; project choice for the
  list.* *Enforced: cargo-deny (`licenses`, `sources`) | license-checker `--onlyAllow` | pip-licenses
  `--allow-only`.*
```

- The same tool can also fail on known vulnerabilities (cargo-deny `advisories`, `npm audit`, `pip-audit`); offer it
  with the security page, as a rule of theme 14.
- A bundled product (esbuild, webpack) ships its dependencies inside it: their licenses go in the package's notices,
  which the same tool can write.

## Language sets

### Rust

- `[workspace.lints]` in the root `Cargo.toml`: `unsafe_code`, `missing_docs`, `unused_results` denied;
  `clippy::pedantic` denied as a group; `unwrap_used`, `expect_used`, `panic`, `indexing_slicing`, `todo`,
  `unimplemented`, `dbg_macro`, `print_stdout`, `print_stderr`, `undocumented_unsafe_blocks`, `too_many_lines`,
  `too_many_arguments`, `cognitive_complexity` denied; thresholds in `clippy.toml`.
- `rustfmt.toml`: `max_width`, `edition`, `newline_style = "Unix"`.
- `#![forbid(unsafe_code)]` in every crate but the one allowed; `// SAFETY:` on every unsafe block.
- Errors: one `enum Error` per crate; no `Box<dyn Error>` across crates.
- Determinism: no `HashMap` iteration reaching output; `BTreeMap` or sort.
- A `cargo xtask check` that runs fmt, clippy, tests and the project's own checks.

### TypeScript

- `tsconfig.json` with `strict`, `noUncheckedIndexedAccess`, `exactOptionalPropertyTypes`,
  `noImplicitOverride`, `noFallthroughCasesInSwitch`.
- ESLint with typescript-eslint's strict type-checked rules; `no-floating-promises`, `switch-exhaustiveness-check`,
  `no-explicit-any`; `max-lines-per-function`, `max-params`, `max-depth`, `max-lines`.
- Prettier with the project's width; or, without a formatter, "match the file you are in".
- Errors: typed results or error classes per module; no `throw` of strings.
- Boundaries: an import rule (eslint-plugin-boundaries or dependency-cruiser) for the architecture's picture.

### Python

- `ruff` with a selected rule set (including `B`, `SIM`, `PL`, `C90` with `max-complexity`), `ruff format`.
- `mypy --strict` or `pyright` strict.
- Errors: exception classes per module; no bare `except`.
- Determinism: sorted output; no reliance on set order.
- Boundaries: `import-linter` contracts for the architecture's picture.

## The table of what the tool checks

End the page with a table: each automated check and the rules it enforces. Everything not in the table is checked by
review, and the page says so. In a new project the tool is part of the first milestone; in an existing one, list only
what is really checked today, and put the rest in the roadmap.
