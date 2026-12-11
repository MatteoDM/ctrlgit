# Skeletons of the documents

The skeleton of every document but the code rules (code-rules.md) and the contract (feature-contract.md). Fill them
with the project's facts; drop a section that does not apply rather than leaving it empty.

## Contents

- README
- Clean room
- Product
- Architecture, with the C4 diagrams
- Platform
- Testing
- Roadmap
- Decisions
- Glossary
- Security
- Stored data
- Quality (optional)
- Risks and debt (optional)
- Proposals (optional)
- SECURITY.md (optional)
- Settings
- AGENTS

## README

The README of the documents (or of the repository, for a new one): what the project is in two sentences, the state of
the work ("no code yet", "milestone M3", with a link to that milestone), a table of the documents with one line each on
what it says, in the order to read them (the file names carry no numbers, so this table is the order), what to read
first, how to build (or that there is nothing to build yet), the license. Name the documents left out and why ("no
stored data", "no threat model: a local tool with no network and no secrets").

## Clean room

Only for a rewrite in a clean room (rewrite.md). A project from an idea or an existing project has none.

```markdown
# The clean room
## Why                       — a design of its own; no hidden debt; clean provenance
## The two sides             — a table: who, may read, may not, writes
## When the specification is not enough   — open questions, answered by changing the card
## What counts as copying    — not allowed / allowed, as lists
## How a feature goes through the room    — specified, reviewed, built, checked, seen
```

## Product

```markdown
# The product
<What it is, for whom, in a paragraph.>
## Who it is for
## The window | The pages | The commands      — an ASCII sketch of the main layout, then each part in a line
## What replaces <the old host>              — rewrites only: a table, old concept → new one
## Settings                                  — where they live, how they are named, the page that lists them
## What stays the same                       — the promises carried over
```

## Architecture

```markdown
# Architecture
## What "<dependency policy>" means          — what counts as a dependency, the exceptions
## Context                                   — optional: C4 level 1, below
## Containers                                — optional: C4 level 2, below
## Modules (or crates, packages)             — a tree with one line each
### Who may use whom                         — an ASCII graph, and the rules it implies
## From an action to its effect              — a numbered flow from input to the state read again
## Threads (or processes, tasks)             — a table: what runs where and how they talk
## State                                     — where it lives, the one function that changes it, what is persisted
## Drawing | Rendering | Serving             — what applies
## Long work and cancellation
## Where things are                          — a table: "you want to change X" → "look in Y"
```

In an existing project, draw the graph as it is and mark the edges that should not be there.

### The C4 diagrams (optional)

*Source: Simon Brown, the C4 model (c4model.com).* Two levels of zoom, each answering one question. Only these two:
the modules graph above is level 3, and level 4 (classes) is what the code and the editor already show.

- **Context** (level 1): who and what the system talks to. The system is one box; around it the people who use it and
  the external systems (programs it runs, services it calls, the operating system's stores).
- **Containers** (level 2): the separately running or stored pieces: processes, child processes, servers, databases,
  files the program keeps. "Container" has nothing to do with Docker.

The rules that make them readable to anyone: every box has a name, its kind and technology, and one line on what it
does; every arrow goes one way and says what passes and how ("runs commands, reads stdout", "HTTPS, JSON"); every
diagram has a title. When there is a threat model, mark the trust boundaries on the context diagram: it is the picture
the security page starts from.

Write them in Mermaid, which GitHub draws and agents read as text. Use a plain `flowchart` with these conventions
rather than Mermaid's own C4 syntax, which is experimental and lays out poorly:

````markdown
```mermaid
flowchart LR
  user([Person: who uses it])
  app[App: the program<br/>Rust, desktop]
  git[External: git<br/>installed on the system]
  api[External: the service's API<br/>HTTPS, JSON]
  subgraph untrusted [Not trusted]
    git
    api
  end
  user -->|clicks, keys| app
  app -->|runs commands, reads output| git
  app -->|requests, sign-in| api
```
````

Levels 1 and 2 change rarely; update them in the commit that adds an external system or a running piece.

## Platform

What is asked of each operating system, runtime or cloud: an interface table (area → what the rest of the program
sees), then one table per platform (need → the calls, libraries or services used), then the cross-cutting parts
(text, networking, credentials). Name the minimum versions.

## Testing

```markdown
# Testing
## The kinds, from cheapest to most real     — a table: kind, tests what, where, how it runs
## Throwaway resources                       — how tests make real repositories, databases, servers; the awkward cases
## Determinism                               — seeds, fixed time, fonts and images for snapshots
## <Special suites>                          — fuzzing against a reference, property tests
## What a change runs before it is committed
## What no test reaches                      — and the manual checklist that covers it
```

## Roadmap

`roadmap.md`. It is what a person or an agent opens, often in another session with nothing else in mind, to build the
next milestone. So a milestone says **exactly** what it builds, by reference, never by summary: not "the branch area"
but each card by identifier, linked to its heading; not "the core" but the modules by name; not "security" but the
threats by number. Whoever reads one milestone and the pages it links knows what to build, in which order, when it is
done, and what is not part of it.

```markdown
# Roadmap
<One paragraph: the milestone in progress (linked); how a milestone is taken: read its section, then each card it
lists, in order; the index of the catalog shows each card's status and milestone.>

## M1 — <What the user can do at the end, as a short name>

**Goal**: <what the user can do at the end, from the user's side, in a sentence or two.>
**Depends on**: [M0](#m0--the-workshop).
**Status**: planned | in progress | done (<commit or date>)

### Features

In the order to build them; each card's acceptance lines are this milestone's tests.

1. [`branch.list`](features/branch.md#branchlist--list-the-branches) — List the branches. Local only; the remote ones
   come with `remote.list` in M3.
2. [`branch.create`](features/branch.md#branchcreate--create-a-branch) — Create a branch.
3. *branch.rename* — Rename a branch. Card to write before this milestone starts.

### Extends

Cards built in an earlier milestone that change here, with what changes:

- [`graph.show`](features/graph.md#graphshow--show-the-graph) — shows the new branches' labels (its acceptance
  lines 4 and 5, added in this milestone).

### Beyond the cards

- **Modules**: `features::branch` (new), `engine::undo` (new) — as in [architecture](architecture.md#modules).
- **Code rules checked from now**: R3, R7, with the check that fails the build.
- **Decisions**: relies on D4; settles Q2 (and writes the decision that answers it).
- **Threats**: mitigates T2 (by an acceptance line of `branch.create`).
- **Stored data**: introduces the settings file at version 1 ([stored data](data.md#what-is-stored)).
- **Quality**: QA1 is met and its test runs.
- **Gaps closed** (existing project): `graph.fold-merge` no longer *Differs*; R12 from *target* to *enforced*; the
  edge `ui → db` removed; RS3.

### Exit criteria

- [ ] Every acceptance line of the cards above has a test, and they pass: `<the test command>`;
      `catalog.py --tests` reports none missing for these cards.
- [ ] <A thing the user can do with the product alone, step by step>, checked by <a test, or an item of the manual
      checklist of testing.md>.
- [ ] <A number that is met>, checked by QA1's test.
- [ ] The cards above are *Built* in the index, and the docs' README says M2 is next.

### Not in this milestone

- Pushing a branch: M3 (`remote.push`).
- Branch descriptions: not planned (Q5).

## Not planned

Cards that exist and are not built, or *Differ*, and that no milestone takes yet, each with why:

- [`tag.sign`](features/tag.md#tagsign--sign-a-tag) — waits for D9.

## Before a release
- [ ] <the checklist>
```

The rules that keep it exact:

- **Every card belongs to one milestone.** A card not yet built, or that *Differs*, is in the **Features** of exactly
  one milestone, or in **Not planned** with a reason. Only the card that starts an item of those lists counts; the
  identifiers in the rest of the line are references. A feature that grows later is extended (**Extends**, with what
  changes) or gets a card of its own; it is never planned twice. `catalog.py` reports a card planned nowhere
  (UNPLANNED) or twice (TWICE), and writes each card's milestone in the index.
- **Links, not names.** Each card is written as a link to its heading (`features/<area>.md#<anchor>`, the anchor as
  GitHub makes it: lower case, punctuation dropped, spaces to hyphens, so `` ### `branch.create` — Create a branch ``
  gives `#branchcreate--create-a-branch`). `catalog.py` checks the identifier and the link (BAD LINK when the card
  moved). Everything else by its own identifier: R…, D…, Q…, T…, QA…, RS…, module names.
- **Cards not yet written** (a project from an idea) are written as the planned identifier in italics, without
  backticks, *branch.rename*, with "card to write". The cards of a milestone are written and reviewed before its code
  starts; then each italic name becomes a link. `catalog.py` reports an italic name whose card already exists
  (WRITTEN).
- **The order of the features is the order to build them**: what a feature **Uses** comes before it.
- **The size.** A milestone ends with something that runs and is small enough to review as one piece: usually five to
  twenty cards. A bigger one is split.
- **M0 is the workshop**: the empty structure, the build, the checks of the code rules, `catalog.py` in the checks; it
  has no cards, only **Beyond the cards** and exit criteria.
- **Kept up to date**: a milestone's **Status** changes in the commit that finishes it; a card added to the catalog is
  added to a milestone (or **Not planned**) in the same commit.

In an existing project the roadmap holds the gaps: the cards marked *Differs* (in **Features** of the milestone that
fixes them, or in **Not planned**), the rules marked *target*, the architecture edges to remove, the open threats,
each in **Beyond the cards** of the milestone that deals with it. The cards already *Documented* need no milestone.
When the project has a risks page, the gaps are listed there with why they matter, and the roadmap only says when each
is dealt with.

## Decisions

```markdown
# Decisions
<One paragraph: decisions are replaced by new ones, never edited away.>

## D1 — <The decision, as a short statement>
<Why, in a few sentences. What was rejected and why. The cost it accepts.>

## D5 — <…>
*Replaced by [D13](#d13--…).*

## Open questions
- **Q1** — <The question>, with the card it concerns.
```

GitHub's anchor for `## D13 — One library, for TLS` is `#d13--one-library-for-tls`: the dash becomes nothing and its
spaces become two hyphens. Use that form in links.

In an existing project, decisions reconstructed from history say *Reconstructed from <commit>*.

## Glossary

`glossary.md`. *Source: arc42 §12; the ubiquitous language of Domain-Driven Design (Eric Evans, 2003); the
definitions of ISO/IEC/IEEE 29148.* Written with the frame, before the cards, and given to everyone who writes them: a
word with two meanings ends up as two names in the code, two settings and two texts on screen.

```markdown
# Glossary
<The words of the product, as the user reads them and as the code names them. One meaning per word. A word that is not
here means what a dictionary says.>

| Term | Means | Not to be confused with | Avoid | In code |
| --- | --- | --- | --- | --- |
| worktree | A second checkout of the same repository, in a folder of its own, on a branch of its own. | clone (a copy with its own history) | working copy, checkout folder | `Worktree` |
```

- **Term**: the word as the UI shows it, in lowercase unless it is a name.
- **Avoid**: synonyms that must not be used, comma separated. `catalog.py` reports them anywhere in the documents
  outside code spans (also in the plural), the README and the CHANGELOG included, so put only words that are always
  wrong. Not a word with another meaning elsewhere (*grid* of a layout, *job* of a CI, *group* of tabs), not a noun that
  is also a verb (*record*), and no qualifiers such as "(in UI text)": the whole cell is then one word that never
  matches. Run the check right after writing the glossary, before any card, and drop the words it finds used rightly.
- **In code**: the type or module name, so that a search finds the term in both.
- In a rewrite in a clean room, the terms are the words the user reads, never the old code's internal names. In an
  existing project, build the table from the UI and the code; where they disagree, list both and ask which wins.

## Security

`security.md`, when the project has secrets, talks to a network, or reads input it does not control (files,
repositories, uploads, replies of services). *Source: the Threat Modeling Manifesto (2020) for the four questions;
STRIDE (Microsoft; Adam Shostack, "Threat Modeling", 2014) for finding threats; OWASP ASVS as the checklist of
mitigations for anything web or network.*

```markdown
# Security
## What we are working on      — the context diagram with its trust boundaries; what is worth protecting (secrets,
                                 the user's data, the user's machine, other people's data)
## What can go wrong           — a table, one row per threat:
                                 | T1 | STRIDE letter | the threat, concretely | where: boundary or card | mitigation | status |
## What we do about it         — each mitigation is a code rule (R…), an acceptance line of a card, or a decision
## Secrets                     — each secret: where it is kept, who reads it, never in logs, previews, crash reports
## Input that is not trusted   — each source, and what the program refuses or neutralizes
## What is not defended        — out of scope, said plainly (a user with the machine's admin rights, …)
## Did we do a good enough job — when this page is reviewed: a new boundary, a new secret, before a release
```

STRIDE: **S**poofing (who is it?), **T**ampering (was it changed?), **R**epudiation (who did it?), **I**nformation
disclosure (who can read it?), **D**enial of service (can it be stopped?), **E**levation of privilege (can it do more
than allowed?). Ask each at each arrow that crosses a boundary.

A threat with no mitigation yet has status *open* and goes to the risks page or the roadmap. Write the threats after
the catalog: the mitigations name its cards.

## Stored data

`data.md`, when the program keeps anything between runs: settings, state, caches, databases, exported files. What
the program writes today, the next version must read: these formats are promises from the first release.

```markdown
# Stored data
## What is stored     — a table: what, where (path per platform), format, written by (card), read by, may it be lost?
                        (a cache may; settings and the user's data may not)
## Versions           — each format carries a version; what the program does with an older one (migrates), a newer one
                        (reads what it can, never overwrites it), a damaged one (keeps it aside, never crashes)
## Migrations         — a table: from, to, what changes, the function, the test that reads a recorded old file
## How it is written  — atomically (write beside, then rename); who may write it at the same time; locks
## What never changes — names and meanings that are promised (settings names, file names)
```

Add the matching rules to the code rules (theme 15 of code-rules.md). In an existing project, describe the formats as
they are first: they are already on users' machines, and any change to them needs a migration. For each file, read the
code that loads it and write down what happens when it cannot be parsed: a loader that treats a damaged file as empty,
followed by a cleanup or a write, silently deletes the user's data, and this question is the cheapest way to find it.
Do the same for files shared by several processes or windows: who writes, under which lock. For a rewrite, decide
whether the new product reads the old one's data, imports it once, or starts fresh, and write it as a decision.

## Quality (optional)

`quality.md`, when some qualities matter more than features: speed on large inputs, memory, start time,
availability, accessibility. *Source: ISO/IEC 25010:2023 for the list of qualities; arc42 §10 for quality scenarios.*

```markdown
# Quality
## The goals          — the three to five qualities that matter most, in order, and what is traded for them
## Scenarios          — a table, one row per scenario:
                        | QA1 | when (the situation and its size) | what must happen | the measure | checked by (test) |
```

Each scenario has a number a test can check ("a repository of 100 000 commits shows its first screen in under 500 ms on
<the reference machine>") and the test that checks it, usually in a performance suite. A scenario no test checks says
so. The ISO 25010 qualities to go through: functional suitability, performance efficiency, compatibility, interaction
capability (usability and accessibility), reliability, security, maintainability, flexibility (portability), safety.

## Risks and debt (optional)

`risks.md`, for what is known to be weak and not yet fixed. *Source: arc42 §11.* Most useful in an existing project,
where it gathers the gaps: cards that *differ*, rules that are *target*, edges to remove, open threats.

```markdown
# Risks and debt
| RS1 | risk or debt | what it is | what happens if it bites | how likely | what we do (roadmap item, decision, nothing) |
```

A risk is something that may go wrong; debt is something already wrong that costs on every change. Remove a row in the
commit that fixes it, and say so in the commit message. The roadmap says when each is dealt with; this page says why.

## Proposals (optional)

`docs/proposals/<short-name>.md` (no number in the file name), for a change too big for one card: one that touches several areas, replaces a
decision, adds a dependency or changes stored data. *Source: the Rust RFC process; Python PEPs; design documents.* It
is where "an idea is proposed before it is built" happens in writing, when several people or agents need to agree.

```markdown
# P<n> — <Title>
**Status**: draft | accepted (D<n>, built in M<n>) | rejected | withdrawn
## Summary                 — one paragraph
## Why                     — the problem, from the user's side
## What changes for the user — cards added, changed, removed (by identifier)
## Design                  — enough for someone to build it: modules, data, steps
## Alternatives            — each with why not
## Costs                   — what gets harder, what breaks, migrations
## Open questions
```

An accepted proposal becomes a decision (D<n>) and changes to cards; the proposal stays as the record of the
discussion. Its identifier P1, P2, … is in the title, not in the file name; number them in order and never reuse a
number. Once accepted, its cards go into a milestone of the roadmap like any other.

## SECURITY.md (optional)

At the root of the repository, for a project other people run: how to report a vulnerability, which versions get
fixes, what to expect. *Source: GitHub's security policy convention.*

```markdown
# Security policy
## Supported versions      — a table: version, gets security fixes (yes/no)
## Reporting a vulnerability — privately: <the project's private channel>; never in a public issue
## What happens next       — when the reporter hears back, how a fix is released and credited
```

Never invent the channel: ask the user for the address, or for whether GitHub's private vulnerability reporting is on.
Link `security.md` for what the project defends against.

## Settings

A page in the catalog (`features/settings.md`) with where the settings are read from, a card for reading them and
one for the settings page if there is one, then one table: setting, default, scope, what it does, the card that uses
it. Write it after the catalog, so that the cards it names exist. Mark settings new to a rewrite as **New**, and list
the old ones that have no place.

## AGENTS

At the root of the repository, for whoever changes it, person or agent. `CLAUDE.md` beside it holds only `@AGENTS.md`.

```markdown
# Working on <project>
<What it is in a sentence; where the product is described.>
## Ground rules          — clean room (if any); dependencies; every feature is a function; code rules and the check;
                           the words of the glossary; a change to stored data adds its migration; secrets never logged;
                           language of the repository; commit only when asked, one per piece of work, never push;
                           a visible change updates its card and the changelog in the same commit; ideas proposed first
                           (as a proposal, when the project has them)
## Commands              — build, test, check, run, in a fenced block
## Where to start        — read these documents; open the milestone in progress in roadmap.md; build its Features in
                           order, one card at a time, each with the tests of its acceptance lines; then its Beyond
                           the cards; tick its exit criteria; mark the cards Built in the index; nothing outside
                           the milestone without asking
```

In an existing project with an `AGENTS.md` already, add these points to it rather than replacing it.
