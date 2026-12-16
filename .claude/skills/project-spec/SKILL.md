---
name: project-spec
description: >-
  Writes the specification of a software project as documents kept in the repository: decisions, product,
  architecture, numbered code rules, a contract that makes every feature one function, and a catalog with one card per
  feature (its function, what it runs, how it is undone, acceptance criteria that become tests), plus a glossary,
  testing, a roadmap whose milestones name every card they build and, where they apply, a threat model and the formats of stored data. Three cases: a project from an idea, a rewrite of an existing product in another language or platform
  (optionally in a clean room), and an existing project in development. A light profile for small projects. Use it
  whenever the user asks for the documentation, specification, requirements, feature list, code rules or architecture
  of a project before or while building it; to document what an app does; to prepare a rewrite or a port; to onboard
  agents or developers onto a codebase; or for docs that keep maintenance easy, even if they never say "spec".
---

# Project specification

This skill writes the documents a project is built and maintained from. They are written for two readers: the people
and agents who change the code, and the reviewer who checks that a change does what the documents say. The model is a
specification made of **cards**, one per feature, each naming the function that implements it and the tests that prove
it, held together by a few documents that say how the code is shaped and why.

The value comes from three properties. Keep them in mind; every instruction below serves one of them.

1. **Traceable.** Every feature has an identifier (`area.action`) that names its card, its function and its tests. A
   script can then tell when the documents and the code drift apart.
2. **Verifiable.** A card ends with an acceptance list: sentences a test can check, with exact numbers, commands and
   conditions. "Done" means those tests pass, not that it looks done.
3. **Kept alive.** A change the user can see changes its card in the same commit, and the decisions are never
   rewritten, only replaced. Documents that are not kept in step with the code are worse than none, because they are
   believed.

## First: which case

| Case | When | Where the features come from | How much of the catalog is written now | Guide |
| --- | --- | --- | --- | --- |
| **From an idea** | Nothing is built, nothing is copied. | The user, by interview. | The first milestone only; later areas as one line each, their cards written just before their code. | [from-idea.md](references/from-idea.md) |
| **Rewrite** | A new project that does what an existing product does, elsewhere. | The existing product's behavior. Clean room only if the user wants it. | All of it: the behavior is known. | [rewrite.md](references/rewrite.md) |
| **Existing** | Code exists and is being worked on. | The code, its tests, its docs, its history. | Area by area, the riskiest first. Cards describe what is, then what is wanted. | [existing-project.md](references/existing-project.md) |

The clean room belongs to rewrites only, and even there it is a choice. A project from an idea or an existing project
has no `clean-room.md` and no rule about what may be read.

Ask only what the conversation does not already answer: usually the case, the name, the language and platform, and
for a rewrite the source product and whether to work in a clean room. Propose defaults for the rest and say what you
chose. Read the case's guide before writing anything.

## Then: how much

| Profile | For | Documents |
| --- | --- | --- |
| **Full** | A project that will live for years, has several contributors or agents, or behavior that is subtle or dangerous. | Every document of the table below marked *always*, and those marked *when* whose condition holds. The *optional* ones when the user wants them. |
| **Light** | A small project, one or two people, a tool, a library with a narrow surface. | `README.md`, `AGENTS.md`, `code-rules.md` (short, with its check), `decisions.md`, `glossary.md`, `feature-contract.md` in a paragraph, and cards only for the features where a mistake costs: destructive, money, data, security, or broken before. Security and stored data, when they apply, as a short section each in the README. Architecture, platform, testing and roadmap become a section of the README, or nothing. |
| **None** | A prototype to throw away, a one-off script, a project already fully described by its README and tests. | Say so, and suggest at most a `decisions.md` and the code rules. |

Choose with the user, and say why. Offer the optional documents by name, with one line each on what they would give
this project, and write only those the user picks. Moving from light to full later costs little: the identifiers and
the cards that exist stay as they are.

## The documents

All under `docs/` unless the table says otherwise. **No numbers in the file names**: `decisions.md`, not
`08-decisions.md`; `features/branch.md`, not `features/03-branch.md`. Names stay stable when a document is added or
dropped, and links to them never break. The order of reading is the order of the table in the docs' README. Leave out
what the case or the profile does not need, and say so in the README. In a project that already has numbered docs,
rename them (`git mv`) and fix every link in the same commit; `catalog.py` reports the numbered names it finds.

| File | When | Says | Template |
| --- | --- | --- | --- |
| `README.md` (of the docs) | always | What the project is, the table of the documents, what to read first, what was left out and why. | [documents.md](references/documents.md#readme) |
| `clean-room.md` | rewrite in a clean room | Who may read what, what counts as copying. | [documents.md](references/documents.md#clean-room) |
| `product.md` | always | The product as the user meets it: windows, pages, commands, and for a rewrite what replaces what. | [documents.md](references/documents.md#product) |
| `architecture.md` | always | Modules, which may use which, how an action flows, threads, state, where things are. Optionally the C4 context and containers diagrams. | [documents.md](references/documents.md#architecture) |
| `code-rules.md` | always | Numbered rules, each with its source, and which a tool enforces. | [code-rules.md](references/code-rules.md) |
| `feature-contract.md` | always | The kinds of feature, their signatures, and the template of a card. | [feature-contract.md](references/feature-contract.md) |
| `platform.md` | when it runs on more than one platform or asks much of one | What is asked of the operating systems or the runtime, and how. | [documents.md](references/documents.md#platform) |
| `testing.md` | always | The kinds of tests, where they live, how acceptance lines become tests. | [documents.md](references/documents.md#testing) |
| `roadmap.md` | always | Milestones (M0, M1, …), each with exactly what it builds: every card by identifier and link, the modules, the rules whose checks start, the decisions, threats, formats and gaps it closes, and exit criteria that point to tests. | [documents.md](references/documents.md#roadmap) |
| `decisions.md` | always | Decisions (D1, D2, …), each with why and what was rejected; open questions (Q1, …). | [documents.md](references/documents.md#decisions) |
| `glossary.md` | always | Each word of the product with one meaning, what it is not, the synonyms to avoid, its name in the code. | [documents.md](references/documents.md#glossary) |
| `security.md` | when there are secrets, a network, or input the project does not control | The threat model: trust boundaries, threats (T1, …) by STRIDE, mitigations, secrets, what is not defended. | [documents.md](references/documents.md#security) |
| `data.md` | when anything is kept between runs | What is stored where, its versions, the migrations, how it is written. | [documents.md](references/documents.md#stored-data) |
| `quality.md` | optional | The qualities that matter most and their scenarios (QA1, …), each with a number and a test. | [documents.md](references/documents.md#quality-optional) |
| `risks.md` | optional | Risks and technical debt (RS1, …): what, what if it bites, what is done about it. | [documents.md](references/documents.md#risks-and-debt-optional) |
| `proposals/<short-name>.md` | optional | A change too big for one card, discussed before it is built; accepted, it becomes a decision. | [documents.md](references/documents.md#proposals-optional) |
| `features/<area>.md` | always (light: only the costly features) | The catalog, one file per area named after its prefix (`features/branch.md` for `branch.`), one card per feature. | [feature-contract.md](references/feature-contract.md#the-card) |
| `features/README.md` | with the catalog | The index of the catalog with the milestone and the status of each card, written by the script. | `scripts/catalog.py --index` |
| `AGENTS.md` + `CLAUDE.md` (repo root) | always | For whoever changes the code: ground rules, commands, where to start. `CLAUDE.md` holds `@AGENTS.md`. | [documents.md](references/documents.md#agents) |
| `SECURITY.md` (repo root) | optional, for a project other people run | How to report a vulnerability privately, which versions get fixes. | [documents.md](references/documents.md#securitymd-optional) |

The optional documents to offer: the quality page, the risks page, proposals, `SECURITY.md`, and the C4 diagrams in
the architecture page. The quality page is the one place a number of speed or memory can come from: offer it to any
project whose README states one. Offer in the same way the **rules to offer** of [code-rules.md](references/code-rules.md#rules-to-offer),
such as the identifiers of the elements of the interface, a test per card or codes for refusals: rules that cost work
on every change, which a project may rightly not want. Ask about both together, with what each gives and costs for this project, and only those that fit it.

**The documents for the user are derived documents.** The README, the user guide and the release notes are not part
of the specification, but they say what the product does, so they follow it: each claim is one a card or a quality
scenario makes, and a number of speed or memory cites the measured scenario it comes from (`QA16`), or it is not
written. When the specification is written for an existing project, check them against it once (the first pass of
the rule in [code-rules.md](references/code-rules.md#the-documents-for-the-user-promise-only-what-the-specification-says))
and offer that rule with its check: it keeps them true after.

In a project that already has an `AGENTS.md`, `CLAUDE.md`, `CONTRIBUTING.md` or architecture notes, extend them and link
to the new documents instead of writing parallel ones.

## The order of work

1. **Gather**, as the case's guide says: the interview, the source product, or the code.
2. **Decide the frame** before any card: `product.md`, `feature-contract.md`, `glossary.md`, the list of
   **areas** with their identifier prefixes and file names, the settings naming, and the rules to offer that the user
   picked (the identifiers of the elements change what the cards say in **Entry points**). Cards written before the
   frame is fixed disagree with each other, and cards written before the glossary name one thing three ways.
3. **Write the cards the case calls for.** For more than about forty, split the areas among subagents running in
   parallel, with the brief of [catalog-briefs.md](references/catalog-briefs.md): the same frame for all, files of their
   own, the full list of prefixes. Meanwhile write the other documents yourself.
4. **Reconcile.** Run `python <this skill's folder>/scripts/catalog.py <docs> --fix-eol`. Fix every duplicate, every
   dangling identifier (rename the reference to the card that exists, or write the missing card), every card missing
   the lines its kind requires, every word the glossary says to avoid, every numbered file name, until it says *no
   problems*. Pass `--ignore`
   only for names that are truly not cards. Once code exists, add the checks of the rules to offer the user picked:
   `--sources`, `--tests`, `--commands`, `--settings`.
5. **Write what depends on the cards**: the settings page (its table names cards), the security page and the stored
   data page (their mitigations and formats name cards), the optional pages chosen, the roadmap, and the index with
   `catalog.py --index` (`--status Documented` the first time in an existing project). The roadmap names every card it
   builds, one milestone each, so that the person or agent who takes a milestone in another session knows exactly what
   to build and nothing else (template in [documents.md](references/documents.md#roadmap)). Run the check again: it
   reports a card not yet built that no milestone plans, and a card planned twice.
6. **Check facts.** Every number, command and condition in a card comes from the source (the user, the old product, the
   code) or is marked as a choice, in the card and in a decision. Spot-check the riskiest cards yourself: where
   behavior is subtle (undo, conflicts, destructive operations), agents fill gaps with plausible guesses.
7. **Review with fresh eyes**, then hand over: commit if the repository's rules and the user say so, one commit for the
   documents; tell the user what is there, which choices are yours and need confirming, and the open questions.

## Writing style

Write the documents in the language of the repository (often English, even when the conversation is not). Plain
sentences that say what a thing is and why, from the user's side. UI text in the cards word for word as the product
shows it. No marketing, no filler, no emojis. Markdown wrapped at about 120 columns, LF line endings. If the project
already has a style guide (an `AGENTS.md`, a `CONTRIBUTING.md`), follow it over this.

## Bundled files

- `references/from-idea.md` — a project from an idea: the interview, the frame now, the cards one milestone at a time.
- `references/rewrite.md` — a rewrite of an existing product, with or without a clean room.
- `references/existing-project.md` — an existing project: gathering from code, describing before prescribing, gaps.
- `references/feature-contract.md` — the kinds of feature, the function signatures in a few languages, the card.
- `references/code-rules.md` — how to write the numbered rules, with their sources and per-language sets.
- `references/documents.md` — skeletons of every other document: the glossary, the security page, stored data, the
  optional pages, the C4 diagrams, each with its source.
- `references/catalog-briefs.md` — splitting the catalog among subagents: the brief, and what goes wrong.
- `scripts/catalog.py` — checks the catalog (duplicates, dangling identifiers, links to cards that miss their heading,
  missing lines, words the glossary says to avoid, numbered file names, cards the roadmap plans nowhere or twice, and
  on request the checks of the rules to offer: elements and error codes in the sources, a test per card, commands and
  settings against the cards) and writes its index with each card's milestone, keeping statuses. Standard library
  only.
