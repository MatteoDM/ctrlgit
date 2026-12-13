# La passata sulla specifica (fase 6 della 0.32)

Fase 6 di [`PIANO_0_32.md`](PIANO_0_32.md), 13/12/2026, da `main` a `e20b1f09` (dopo le fasi 1–5b). Controlla
le lacune della specifica in [`docs/spec/`](../spec/README.md) contro il codice di oggi, riduce le due roadmap a
una sola lista di decisioni, porta a Matteo le domande Q11 e Q12 e sistema gli `allow` di R11.1. Il
confronto riga per riga di tutte le 330 schede non è in questa fase: Matteo ha scelto il 13/12/2026 di
farne una voce di [`docs/ROADMAP.md`](../ROADMAP.md) (*Le milestone della specifica*).

## Verdetto

La specifica è **completa nella struttura** che chiede la skill `project-spec` (decisioni, prodotto,
glossario, contratto, catalogo con indice, regole numerate, piattaforme, test, dati, sicurezza, qualità,
rischi, roadmap a milestone, il controllo `check.sh` nel `verify`), e **le sue lacune sono vere**: delle 86
schede *Differs*, 85 dicono ancora il vero, una era vera solo in parte ed è corretta. Le fasi 1–5b hanno
aggiornato le loro schede (R2.7); nessuna ha tolto un *Differs*, e una scheda (`branch.drag-and-drop`,
fase 3, D25) era rimasta nella milestone M1 senza più differire. Resta aperto il confronto delle altre 244
schede riga per riga, che questa fase non ha fatto (voce in roadmap).

## Che cosa è stato controllato e che cosa è cambiato

**Le 86 schede *Differs*.** Il piano diceva 88, il README della specifica 87: erano 86 (contate sulle
schede e sull'indice). Quattro lettori indipendenti, per area, ogni affermazione cercata nel codice e
nella guida:
- `account`, `ai`, `app`, `bisect`, `branch`, `changes`, `commit`, `compare`, `conflict` (24): 23 vere;
  `app.git-console` vera in parte (il `>_` è nella barra di stato, come dice ormai anche la guida), riga
  corretta.
- `diff`, `graph`, `history`, `hooks`, `large-repo`, `lfs`, `operation`, `patch`, `pick`, `pr`, `rebase`
  (26), `reflog`, `remote`, `repo`, `stash`, `submodule` (18), `settings`, `sync`, `tag`, `undo`, `worktree`
  (18): tutte vere.
- Molti numeri di riga citati sono spostati di 5–30 righe dalle fasi 1–5b; le affermazioni restano vere.
  Le righe toccate qui citano la funzione invece del numero; le altre si correggono quando si tocca la
  scheda.

**Le schede nuove che differiscono** (dalla decisione D26): `patch.apply`, `patch.export-working`,
`stash.export-patch` (in M6) e una frase in più nella riga di `patch.export` (M4). Le schede che
differiscono sono ora 89.

**Le milestone.** `branch.drag-and-drop` esce da M1 (non differisce più dalla fase 3); M0 è chiusa (il suo
ultimo criterio era Q11–Q12 lette da Matteo); M1 dipende da D27 invece che da Q12. RS11 diceva M5, la
milestone della guida è M6: corretto.

**Le regole *Target*.** R2.8 (forma *Outcome*), R5.2 (`SAFETY:` controllato dal linter: il lint non è
acceso), R7.1 per i testi dell'interfaccia, R11.1: restano
*Target*, vere come sono scritte. R10.6 diceva "circa 14 file" con colori letterali: sono 15, ora elencati.

**I rischi.** RS7, RS8 e RS10 dicevano M4, RS11 M5: la roadmap li mette in M5 e M6, corretti; RS4 nomina
anche `settings.autocrlf` (diceva "tre schede" e ne nominava due); RS12 dice 15 file come R10.6. RS2 non cita più il *Force Push* del menu di trascinamento (D25); RS9 rimanda a D27; RS14
dice che i difetti dietro QA8, QA17, QA46 e QA63 sono voci di `docs/ROADMAP.md` e che la riga è solo il loro
test mancante.

**`docs/spec/check.sh`**: *no problems* (170 comandi, 114 impostazioni, 330 schede). **`check.sh
--tests`** (2 min 53 s): 55 schede su 330 hanno un test che le nomina, 275 no (erano 284 l'11/12). È il
debito di R11.1, che la regola stessa dice *Target*: le schede di ogni milestone prendono il loro test
quando la milestone si fa, le altre quando la loro area si tocca ([`roadmap.md`](../spec/roadmap.md), *Not
planned*). Nessun altro problema. `testing.md` ha il numero nuovo.

**R11.1 e `non_snake_case`.** Restava un solo `#[allow(non_snake_case)]` su un test singolo
(`config.rs`, dalla fase 5b): spostato sul `mod tests`. Gli altri erano già per file o per `mod tests`; due
senza commento ora lo hanno. R11.1 in `code-rules.md` scrive la regola (decisione di Matteo del
12/12/2026).

## Una sola lista di decisioni

`docs/ROADMAP.md` ha una sezione nuova, *Le milestone della specifica*, con una voce per M1–M6 (M0 è chiusa)
che rimanda a [`roadmap.md`](../spec/roadmap.md), e la voce del confronto delle 330 schede.
[`roadmap.md`](../spec/roadmap.md) dice la regola: un difetto con una scheda vive nella sua riga
**Differs**, uno senza scheda è una voce di `docs/ROADMAP.md` e `risks.md` rimanda.

I doppioni trovati (un lettore su tutta `docs/ROADMAP.md`, sezioni 1–4) e dove restano:

| Voce di `docs/ROADMAP.md` | Scheda o rischio | Dove resta |
| :--- | :--- | :--- |
| La vista di un file della working tree legge per intero un file enorme (B25) | `diff.file-view` (M3), RS4 | la scheda, con il *Fatto quando* della voce |
| *Save and mark resolved* e *Mark resolved* sul thread della finestra | `conflict.save`, `conflict.mark-resolved` (M3), RS4 | le schede, con il costo misurato e il *Fatto quando* |
| Il cherry-pick fermo si chiama *Rebase Conflicts* | `pick.cherry-pick` (M1), RS9 | la scheda, riscritta con D27 |
| Hard Reset su Windows con un file tenuto aperto | RS14 (QA8) | la voce; RS14 rimanda |
| *Cancel* di `git diff` lascia `index.lock` su Windows | RS14 (QA46) | la voce; RS14 rimanda |
| Il difftool con molti file su Windows | RS14 (QA63) | la voce; RS14 rimanda |
| Lettura dello stato: manca la misura del PC di lavoro | RS14 (QA17), Q3 | la voce; RS14 e Q3 rimandano |
| Limite noto *Letture al clic sul thread UI* | RS4 | il limite diceva che sul thread della finestra restano solo le sonde della fiducia, RS4 ne elenca una dozzina: il limite ora rimanda a RS4 e M3 |

Nessun sotto-punto di una voce più grande (i minori delle revisioni) ripete una riga *Differs*. 81 schede
*Differs* e 12 rischi non hanno una voce in `docs/ROADMAP.md`: stanno solo nella specifica, e le voci delle
milestone li portano nella lista delle decisioni.

## Le domande Q11 e Q12

- **Q11 → D26**: l'interfaccia dice *working tree*, mai "Working Copy". I testi da cambiare (il radio di
  *Apply Patch from File*, le note degli export di patch, i tooltip dell'export di uno stash) sono righe
  *Differs* delle loro schede (M6, M4 per `patch.export`); "working copy" entra nella colonna **Avoid** del
  glossario quando nessun testo lo dice più (prima `check.sh` segnalerebbe le schede e la guida che citano
  il testo di oggi). Nella guida, due frasi che lo usavano come parola loro, e due titoli del `README.md`,
  ora dicono *working tree*.
- **Q12 → D27**: il cherry-pick resta `git rebase -i --autostash HEAD` (l'editor, l'autostash, un solo
  modo di fermarsi e continuare), un'eccezione voluta a D15, ma la finestra lo chiama cherry-pick e la guida dice che da terminale si
  continua con `git rebase --continue`. È la riga *Differs* di `pick.cherry-pick` (M1).

## Che cosa resta

- Il confronto delle altre 244 schede riga per riga e la ricerca delle funzionalità senza scheda: voce di
  `docs/ROADMAP.md`, **L**. Un primo sguardo alle 345 funzioni pubbliche di `ctrlgit-core::ops`: 107 non
  sono nominate da nessuna scheda, ma le schede nominano la funzione dell'interfaccia o un'altra della
  stessa operazione; le poche che l'interfaccia non chiama (`rerere_forget`, `cherry_pick_multiple`,
  `sparse_checkout_add`, …) non sono funzionalità. Va fatto con il confronto.
- I numeri di riga spostati nelle righe *Differs* non toccate.
- Il debito di R11.1: 275 schede senza un test che le nomini.
- Le domande Q1–Q10 restano aperte; M2 aspetta Q4–Q6.

## Contro-revisione

Un subagente indipendente ha riletto il diff contro il codice e ha rilanciato `check.sh` (*no problems*) e
`--tests` (275). Nessun blocco. Confermati e corretti: RS7, RS8 e RS10 con la milestone sbagliata (M4 invece
di M5), RS12 con "circa 14 file", D27 che non diceva di essere un'eccezione a D15; i minori: la riga di
`pick.cherry-pick` citava la promessa di `operation.panel` invece di D27, il `README.md` diceva ancora
"Working Copy", il conteggio 88/87/86 non spiegato, la ricerca delle funzionalità senza scheda non detta
nella riga del piano, una riga lunga in `roadmap.md`, D25 fra le decisioni di M1 senza dire che è fatta, RS4
senza `settings.autocrlf`, la frase di R11.1 sui file dei moduli di test. Ha confermato vere le affermazioni
sul codice di tutte le righe toccate, i conteggi (89 schede *Differs* = 11 + 3 + 14 + 20 + 19 + 22), le
ancore dei link, e che il codice cambia solo negli `allow` e nei loro commenti. Lasciato com'è: il limite
noto *Letture al clic sul thread UI* resta fra i limiti di `docs/ROADMAP.md` e rimanda a RS4/M3.
