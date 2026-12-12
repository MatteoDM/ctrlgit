# A project from an idea

Nothing is built and nothing exists to copy: the features come from the user. The danger here is not missing a
feature, it is **specifying too much too early**. A catalog of hundreds of cards written before a line of code is
mostly guesses, and guesses written down look like decisions. So the frame is written whole, and the catalog grows
one milestone at a time, each card written just before the code that implements it.

## Where the documents go

A new repository, or the repository the user has already created, under `docs/`. If the user has not chosen a name,
language or platform, those are the first questions: most of the frame depends on them.

## The interview

Ask in rounds, not all at once, and write as you go so that the user reacts to text rather than to questions:

1. **What it is and for whom.** One paragraph a stranger would understand. Who uses it, what they do today instead,
   what will be better. This becomes the top of `product.md`.
2. **The first useful version.** What is the smallest thing that would be used for real? That is milestone M1 of the
   roadmap, and the only part whose cards are written now.
3. **The areas.** The groups of features the product will have, even the later ones, each with a prefix (`account.`,
   `invoice.`, `report.`). Areas are cheap to list and give the catalog its shape; their cards come later.
4. **The constraints.** Language, platform, dependencies allowed, where data lives, what must never happen (lose data,
   leak a secret, charge twice). Each becomes a decision. Secrets, a network or input from outside mean a security page;
   anything kept between runs means a stored data page. If one quality matters more than features (fast on huge
   inputs, works offline, accessible), offer the quality page. Offer the rules to offer of code-rules.md that fit (the
   identifiers of the elements, when there will be a UI and UI tests): they are cheapest from the first line of code.
5. **The words.** The names of the things the user handles, one meaning each. They start the glossary, and the cards of
   M1 use them.
6. **Per feature of M1**: what the user does, what they see, what can go wrong, what must never happen, how it is
   undone. Read each card back; a card is the cheapest place to find that two wishes contradict each other.

When the user does not know, do not invent: write the question in the open questions of `decisions.md` with the
card it concerns, and propose a default that the card marks as provisional.

## What to write now, and what later

| Now | Later, as the work reaches it |
| --- | --- |
| `product.md` as far as it is known, with the areas listed. | The pages and commands of later areas. |
| `architecture.md`: the modules and the spine (state, how an action becomes an effect). Keep it short. | Details that only code will settle. |
| `code-rules.md`, complete, and its check in milestone M0. Rules cost least before the first line. | — |
| `feature-contract.md`, complete. | — |
| `decisions.md`: the constraints and the choices made so far, and the open questions. | A decision each time one is made. |
| `glossary.md` with the words of M1. | The words of each new area, before its cards. |
| `security.md`, if it applies: the boundaries and the threats of M1. | The threats of each new boundary or secret. |
| `data.md`, if it applies: the formats M1 writes, at version 1. | A migration with every change of format, from the first release on. |
| The cards of M1 only. In the roadmap, M0 and M1 in full (every card linked, the modules, the rules checked, the exit criteria); each later milestone with its goal, its areas and the features expected, as planned identifiers in italics (*report.export*). | The cards of each later milestone, written and reviewed before its code starts; then its italic names become links and its section is completed. |
| `testing.md` and `roadmap.md`. | Updated at each milestone. |

The index (`catalog.py --index`) lists only the cards that exist; the roadmap lists by name the features still to be
written, so that nothing looks finished that is not, and the next milestone can be taken up in another session from
the roadmap alone.

## When a card turns out wrong

It will. Change the card first, then the code, in the same commit; if the change reverses a choice, write a decision
that replaces the old one. A catalog that is corrected as the product is learned is the point, not a failure.

## Clean room

Not applicable: there is nothing to copy from. Leave out `clean-room.md` and its rule in `AGENTS.md`. If the idea is
inspired by an existing product, say in a decision which behaviors are taken from it on purpose.
