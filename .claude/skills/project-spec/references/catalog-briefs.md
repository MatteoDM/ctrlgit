# Splitting the catalog among subagents

A catalog of a few hundred cards is too much for one pass. Split it by area among subagents running in parallel, each
writing whole files of its own, while you write the other documents. This page is the brief to give them and the
problems to expect.

It is mostly for a rewrite, where the whole catalog is written at once, and for documenting a large existing project.
A project from an idea writes the cards of one milestone at a time, usually few enough to write yourself, with the user
reading them as they come.

## Before launching them

Have these written and on disk, because every brief points to them:

- `feature-contract.md`, with the card template;
- `product.md`, with the table of what replaces what (for a rewrite) and the settings naming;
- `glossary.md`, so that every subagent names each thing the same way;
- the **list of areas**: prefix, file name, and which subagent owns it. Every card's identifier starts with one of these
  prefixes, and every subagent gets the whole list so that cross-references use prefixes that exist;
- the **identifiers others will reference**, fixed in the brief (`undo.record`, `document.delete-many`), each to be
  written by the author of its area with exactly that name. Without them, authors guess each other's names;
- in an existing project, the **promises to check on every card** (the read-only check, the undo, the confirmation,
  the types kept): ask for the promise as the acceptance line, marked `(differs)` with a **Differs** line and the
  file and line where the code does otherwise. This is where most of the value of documenting an existing project
  comes from.

Split so that each subagent gets related areas (graph with search and filters; branches with remotes) and roughly the
same amount: count the source's sections, commands or menu entries per area. Five to eight subagents is usually
enough. Keep for yourself the areas that are the engine's (undo, preview, log) and the settings page.

## The brief

Adapt it; keep every point. A subagent knows only what the brief says.

```text
You are writing part of the feature catalog of <project>, <one line on what it is and the mode: new, rewrite in
clean room, or existing>. The catalog is documentation only, no code. Write in <language of the repository>.

Read first, in full:
- <path>/feature-contract.md — the card template, the kinds, identifiers. Follow it exactly.
- <path>/product.md — <for a rewrite: the table of what replaces what; never write the old host's concepts, use
  the replacements>.
- <path>/glossary.md — use its terms; never a word of its Avoid column. A thing it does not name: use the plainest
  word and list it in your reply as a term to add.
- <the sources for your areas: README sections by heading or line numbers, the settings list, the commands list>.

<Rewrite or existing: you may read the source under <path> (name the most useful files) for exact commands,
conditions and edge cases. Rewrite in clean room only: the cards describe behavior, commands of external tools and
acceptance criteria; never code, pseudo-code translated from it, or the source's internal names of functions, types
and files. Existing: name the real function and file in **Implemented in**, and the tests in **Tested by**.>

Write each file as `# <Area title>`, a short paragraph on what the area covers, then one card per feature following
the template exactly. One card per thing the user can do or see that would be one function: each menu entry, each
command, each view or page. A setting that changes what a function does goes on that function's card. Non-trivial
derivations get their own card, with rules and worked examples. Acceptance items concrete and testable, with exact
numbers, texts and commands from the source.

Cross-reference other areas by identifier, with these prefixes only: <the full list>.

<The lines of the rules to offer the project picked, for example: In **Entry points**, give each control its place
as `@place`, from this list of places: <toolbar, branch-menu, …>. In **Commands**, the commands of <the registry> that
start the feature. In **Refuses**, each refusal's code as `/reason`. In an existing project, only what the code already
has: the places it marks, the codes it raises.>

Conventions: <settings naming>, <key names>, UI strings in bold as the product shows them, no emojis, Markdown wrapped
at about 120 columns.

YOUR PART — write these files in <path>/features/ (named after the area's prefix, no numbers):
1. `<area>.md` (prefixes a., b.): <what it covers, with pointers into the sources>.
2. …

Write only your own files. Do not edit, reformat or convert line endings of any other file, even to fix it: other
agents are writing them at the same time. Do not commit and do not run commands that change the repository.
When done, reply with the files written and every card as `id — title — kind`, one per line, then the terms to add
to the glossary, if any, nothing else.
```

## What goes wrong, and what to do after

- **A subagent "fixes" other files.** One rewriting line endings over the whole folder while others write can lose
  their writes. The brief forbids it; after they finish, compare each file's card count with its author's report.
- **Line endings.** On Windows the write tools may produce CRLF. Normalize once at the end:
  `python scripts/catalog.py <docs> --fix-eol`.
- **Identifiers that do not exist.** Subagents guess the identifiers of other areas (`conflicts.continue` when the card
  is `conflicts.continue-operation`). Run `catalog.py`, then rename each dangling reference to the card that exists, or
  write the missing card when the feature is real but no one covered it (copying a hash, a message).
- **Overlaps.** Two areas both write a card for the same thing (stashes shown in the graph, by the graph's author and
  the stashes' author). Keep one, make the other a reference.
- **Plausible guesses.** Where the source is subtle, a subagent may write what sounds right. Spot-check the cards of
  destructive or tricky features (undo, conflicts, force operations) against the source yourself.
- **Leaks of the old code** in a clean room. Scan the catalog:
  `grep -nE '\.(ts|tsx|js|py|java|cs)\b|<OldTypeName>|<old function names>' features/*.md`, and for fenced code blocks
  and lines that look like code. File names used as examples of data (a file called `pages/[id].tsx`) are fine.
- **The settings page and the roadmap name cards.** Write them after the catalog, or check them with `catalog.py`.
- **Pages written before the cards are wrong where the cards look closer.** The security page in particular: write the
  threats after the cards come back, or read every **Differs** against it before handing over.
- **Two authors disagree about what is wanted.** One marks a gap as *Differs* because a rule says so, the README
  documents it as intended. Do not settle it yourself: write an open question naming the cards, and qualify the
  promise or the rule until the user answers.
- **Cost.** Six subagents on about 140 cards of a 60,000-line project took about 1.7 million tokens and fifteen
  minutes. Say so before launching them.
