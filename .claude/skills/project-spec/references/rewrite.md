# Rewrite of an existing product

A new project that does what an existing product does, in another language, platform or form: a VS Code extension
becoming a desktop application, a web app becoming a mobile one, a Python service becoming a Rust one. The features
come from the existing product's behavior, which is known, so the whole catalog can be written before the code: unlike
a project from an idea, little of it will turn out wrong.

## Where the documents go

A new repository, or, when the user asks, an **orphan branch** in the existing one, so that the new project starts with
no files of the old:

```bash
git worktree add --orphan -b <branch> <path>    # git 2.42 or later; the branch exists once it has a commit
```

A worktree keeps the user's checkout untouched. Commit when the documents are written, if the repository's rules allow
it or the user asked: an orphan branch does not exist until its first commit.

## Gather

The source product's README and docs, its settings with their defaults, its commands and menus, its changelog, and,
when the user allows it, its source: the exact commands it runs, the conditions under which it offers something, the
edge cases its README leaves out. Running the old product to see what it does is always allowed.

## Clean room, or not

A clean room means the new code is written from the behavior of the old product, never from its code. It is a choice,
not a requirement: ask, and recommend it when

- the old design would be a bad fit for the new language or platform (a translation carries the old shape along);
- the old code's license or ownership is not the new project's;
- the user wants the documents, not the old code, to be the source of truth from now on.

Without a clean room, implementers may read the old code, and the cards may point at it (**Ported from**: the old file
and function) to speed the work. Everything else on this page still applies.

With a clean room, the documents are the only bridge. Write `clean-room.md` (template in documents.md) with:

- **Two sides.** The specification side may read the old product's docs, behavior and source. The implementation side
  reads only the new branch and public specifications. One person or agent may be on both sides, but not for the same
  feature at the same time.
- **What counts as copying**: code in any language, code rewritten line by line, internal names of the old code (its
  functions, types, files, messages between its parts), code of any other project, assets. What is allowed: commands
  and protocols of external tools (they are those tools' interfaces), the words the user reads, setting names,
  published algorithms implemented from their description with the source named.
- **Questions go through the documents.** The implementation side writes an open question with the card's identifier;
  the specification side answers by changing the card.
- **The AGENTS.md of the new branch** tells implementation sessions not to open the old source.

While writing the catalog from the old source, describe behavior: inputs, conditions, commands run, results, examples.
Never paste or paraphrase its code, never use its internal names. Scan the finished catalog for code-like lines and
for the old project's file extensions and type names (see catalog-briefs.md).

## The product page

The most useful table of a rewrite is **what replaces what**: every concept the old product got from its host (an
editor's diff view, its settings file, its account system, its terminal) and what the new product does instead. Write
it before the catalog and give it to every subagent, or the cards will describe the old host.

Then the window or pages as the user meets them, an ASCII sketch of the main layout, and the settings naming (for
example the old names without their prefix).

Put in the table what the old host gave for **security** too (a store for secrets, a trust prompt for opened folders,
a sandbox, sign-in): the new product has to do it itself, and each line becomes a threat of the security page.

Write the **glossary** with the product page, from the words the old product shows its users, and give both to every
subagent. In a clean room, never take a term from the old code's internal names.

## Decisions to make early

Write each as a decision with why and what was rejected. The ones that change the most cards:

- the platform and its order (which operating system or runtime first);
- what is reimplemented and what is called (an external program, a system library, a service);
- dependencies: allowed freely, allowed from a list, or none with named exceptions (and how a tool enforces it);
- the architecture's spine: where state lives, how a user action becomes an effect, how long work is run and cancelled;
- what is out of scope for the first release;
- whether the new product reads the old one's stored data (settings, state, caches), imports it once, or starts fresh:
  the stored data page follows from it.

When the user sets a strong constraint (no dependencies at all, one language only), work out its consequences
honestly in the decisions, such as security code that should not be written in-house, and ask before adopting an
exception.

## The catalog

Write all of it: the behavior is known, and a complete catalog is what lets the roadmap and the implementers see the
whole job. Split it among subagents (catalog-briefs.md). Spot-check the subtle areas against the source afterwards.

## Numbers

Use the old product's numbers (limits, defaults, timeouts) where it has them. Where the new product needs a number the
old one never had (because its host decided), choose one, mark it in the card as the new project's own, and list these
choices in one decision so they can be reviewed together.
