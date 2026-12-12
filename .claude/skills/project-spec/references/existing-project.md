# Existing project

The code exists and is being worked on. The documents first **describe** what the project does and how it is built,
then say what is **wanted** where that differs. They are not a rewrite plan, and writing them changes no code.

## Gather

Read, in this order, and note where each fact comes from:

1. The user-facing docs: README, docs site, CHANGELOG, help texts. They say what the product promises.
2. The surface: commands, routes, menus, settings with their defaults, keybindings, CLI flags, public API. In many
   projects these are declared in one place (a manifest, a router, a settings schema, an OpenAPI file): list them
   from there, it is the most complete inventory of features.
3. The tests: what they check is the behavior the project already guarantees. A card's acceptance list should start
   from them.
4. The structure: modules, their dependencies, how an action flows from the UI to its effect. Follow one or two
   features end to end before writing the architecture page.
5. The conventions actually followed: linter and formatter configuration, `AGENTS.md`, `CLAUDE.md`, `CONTRIBUTING.md`,
   and what most of the code does.
6. The history: `git log` for why things are as they are. Messages that explain a choice become reconstructed
   decisions.

For a large codebase, split the gathering by area among subagents (catalog-briefs.md), each returning cards, not
summaries.

## Documents that already exist

Extend them rather than writing parallel ones, and ask the user how to name the result: keep the existing names and
name the new pages in the same style, or number everything. When renaming, use `git mv` so that the history follows,
move `CLAUDE.md`'s content to `AGENTS.md` (leaving `@AGENTS.md` in `CLAUDE.md`), and grep the repository for links to
the old names (README, `AGENTS.md`, the docs themselves) in the same change.

## Describe before prescribing

- **Cards describe the current behavior**, with the real names: the function, the file, the test that covers it.
  Add two lines to the card template:
  - **Implemented in**: `path/to/file.ext` and the function or class, as they are now.
  - **Tested by**: the existing tests, or *none*.
- **Status** in the index (`catalog.py --index --status Documented` for the first index; the script keeps statuses
  afterwards) is *Documented* when the card matches the code, *Differs* when the card says what is wanted
  and the code does something else (say what, in the card, under **Differs**). Do not write a wish as if it were the
  behavior.
- **The feature contract** describes how this project shapes a feature today. If that shape is not "one function with
  its effects as data", write the contract as the **target for new code and for code that is changed anyway**, and
  the current shape beside it. Do not plan a refactor of everything: list the gap as a decision and let the roadmap
  take it area by area, only where it pays.
- **Code rules** are first the rules the code already follows, each marked *enforced* (a tool checks it), *followed*
  (true of the code but not checked) or *target* (not yet true; with how it will become true). A rule marked enforced
  must really be checked by a tool the project runs.
- **Decisions** reconstructed from history say so: *Reconstructed from <commit or PR>*. Unknown reasons are open
  questions, not guesses.
- **Architecture** draws the dependencies as they are. Edges that should not exist are marked and become decisions or
  roadmap items.
- **The card template** gains the lines of the project's own promises, said on every card where they apply (in a
  database client: *Read-only*, *redis-oplog*; in a web service: *Auth*, *Rate limit*). They are what a reviewer checks
  first, and what the subagents check on every card.
- **Rules are verified, not assumed.** Before marking a rule *followed*, grep for its breaks (`eval`, `innerHTML`, line
  widths, imports); before calling it *enforced*, find the command that fails. Conventions of another project, or of
  the skill's examples, are not this project's.
- **Rules to offer** (code-rules.md) picked by the user start as *target*: the code changed anyway takes them, the
  cards list only what the code already does (for the identifiers of the elements, only the places already marked),
  and the roadmap says whether a whole area is ever converted.
- **The glossary** comes from the UI and from the names in the code. Where they disagree (the screen says "label", the
  code says `Ref`), list both and ask which wins; do not rename code as part of writing the documents.
- **Stored data** is described exactly as the code writes it today, versions included or their absence noted: those
  files are already on users' machines, so any change to them from now on needs a migration.
- **The security page** lists the mitigations the code already has, with where; threats with none are *open*.
- **Gaps** (cards that differ, rules that are target, edges to remove, open threats) go to the risks page if the user
  chose it, otherwise to the roadmap.

## Avoid duplicating

The README is for users and stays so. The catalog is for whoever changes the code; link the README's sections from the
cards rather than copying their prose, and copy only what a test needs (exact numbers, texts, commands). Where the
README already has the level of detail of a card, consider whether the catalog adds enough (functions, tests, undo,
danger) to be worth keeping in step; if not, document only the areas where it does.

## Keeping it alive

The documents of an existing project die the first time a change forgets them. Set up, in the same work:

- a ground rule in `AGENTS.md`: a change the user can see changes its card in the same commit;
- `catalog.py` copied into the repository (`docs/catalog.py`), so that anyone can run the check, not only whoever has
  this skill;
- the catalog check (`catalog.py`, or the project's own equivalent in its language) in the test or CI command, so that
  a renamed or removed feature fails until its card follows;
- where the language allows it cheaply, the card identifier in the doc comment of its function, and in the names of
  its tests, so that a search for `branch.create` finds the card, the code and the tests together;
- statuses in the index updated in the commit that earns them.

Without at least the first two, say so to the user: the documents will be right on the day they are written.

## Where to start in a big project

Do not try to write every card at once. Propose an order:

1. The frame: product, architecture as it is, code rules as they are, the contract, the list of areas.
2. The areas where mistakes cost most: anything destructive, anything with money, data loss or security, anything
   that broke before (the history shows where).
3. The areas that change most often (`git log --format= --name-only | sort | uniq -c | sort -rn | head`).
4. The rest, as each area is touched.
