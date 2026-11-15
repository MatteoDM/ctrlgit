# Piano: la roadmap in filoni paralleli

Stato: **in corso** (scritto il 15 novembre 2026). Le voci della sezione 1 di `docs/ROADMAP.md`
(media e bassa priorità), divise in filoni che toccano parti diverse del codice, ognuno in una
sessione con il suo worktree e il suo branch. Le tre voci ad alta priorità sono del piano
[`PIANO_BITBUCKET_PR_REPO_ENORMI.md`](PIANO_BITBUCKET_PR_REPO_ENORMI.md), che la sessione
principale finisce su `main` nel frattempo.

## 1. Filoni

| Filone | Voci, in ordine | Dove lavora | Stato |
|---|---|---|---|
| A. Box di commit | `commit.template` → cronologia dei messaggi (↑ / ↓, anche di un commit fallito o annullato) → trailer `Co-authored-by` con gli autori completati | box di commit dell'inspector, `config.rs`, core per leggere template e autori | ondata 1 |
| B. Storia e ricerca | vista first-parent del grafo → cercare nel codice a una revisione (`git grep`) → storia di una riga o funzione (`git log -L`) → `range-diff` | `ops/history.rs`, `graph/`, `app/graph_tab.rs`, `app/compare_view.rs`, letture in process | ondata 1 |
| C. Branch e remoti | upstream senza push (`--set-upstream-to` / `--unset-upstream`) → pulizia dei branch (uniti, *GONE*) → `rebase --update-refs` → anteprima dei conflitti (`merge-tree --write-tree`) → commit sul servizio e link automatici (`#123`, `!45`, chiavi Jira) | `ops/branch.rs`, `ops/replay.rs`, `branch_menu.rs`, `sidebar/`, `forge.rs` (solo URL dei commit) | ondata 1 |
| D. Finestra e sistema | riaprire le schede all'avvio → avviso di nuova versione → cartella trascinata sulla finestra e *Open in CtrlGit* in Esplora risorse → Discard nel cestino | `app/repo_tabs.rs`, `app/latest.rs`, `app/status_bar.rs`, `scripts/package.ps1` e installer, `ops/index.rs`, `ops/undo.rs` | ondata 2, quando uno dei primi tre finisce |

Dopo: comandi personalizzati e più repository insieme (toccano menu e sidebar di tutti: da soli),
le voci di bassa priorità (ripristino da Compare, AI, dividere un commit e `amend!`, `git notes`
e `subtree`), test e copertura. Per ultime e da sole, perché toccano tutta la UI: scorciatoie
personalizzabili, poi l'interfaccia in altre lingue. Pageant e le app OAuth restano rimandate per
scelta (roadmap).

## 2. Regole per ogni sessione di filone

- **Una voce = un commit** sul branch del filone, con `verify` verde prima di ciascuno (numeri nel
  commit). Niente push, niente merge su `main`: li fa la sessione principale.
- **Risorse**: tutte le sessioni compilano nella stessa cartella,
  `CARGO_TARGET_DIR=D:/Local_projects/gitardo-app/target`. Cargo la blocca, quindi le
  compilazioni e le suite delle sessioni si mettono in fila: *Blocking waiting for file lock* è
  normale, si aspetta, non si cambia cartella né si fa `cargo clean`. Mentre si lavora solo test
  mirati (`cargo test -p … nome`); la suite completa una volta per voce, prima del commit, con
  `-j 6` per lasciare spazio alle altre. Benchmark in release solo se la voce tocca un percorso
  caldo (skill `performance`).
- **Worktree**: il tool Bash rifiuta i comandi composti che nominano `git` dentro
  `.claude/worktrees/`: separarli o metterli in uno script.
- **Conflitti attesi** al merge: `CHANGELOG.md`, `docs/USER_GUIDE.md`, `README.md`,
  `docs/ROADMAP.md`, `modals/command_palette.rs`, `app/actions.rs`, `app.rs`. Ogni sessione
  aggiunge in coda alle sezioni e non riordina né riformatta il codice altrui, così si risolvono
  in fretta.
- Ogni voce segue le skill del progetto: `feature-completeness` (palette, prerequisiti detti
  prima, menu), `git-semantics`, `add-git-operation` / `add-setting` dove servono, `write-tests`,
  `performance`, `verify`. Una voce fatta si toglie dalla roadmap e va nel `CHANGELOG.md`.
- Si chiede a Matteo solo ciò che cambia quello che l'utente vede e non ha un precedente chiaro
  nei client professionali; il resto si decide e si scrive nella sezione 3 del filone.

## 3. Decisioni prese

(Ogni filone aggiunge qui "Filone X, voce: …" con la data.)

- Filone B, vista first-parent (15/11/2026): `--first-parent` si applica ai punti di partenza
  che il grafo ha già (tutti i ref, *Solo*, i ref nascosti), come `git log --first-parent --all`
  e gitk: con tutti i branch si vede anche la linea propria di un branch non ancora unito; con
  *Solo* sul ramo principale resta solo quella. La scelta è per repository
  (`ctrlgit.graph.firstParent`, come `ctrlgit.graph.hiddenRefs`), dal menu *View* e dalla
  palette, con una barra sopra il grafo mentre è attiva. I merge restano disegnati come merge, senza
  linea verso il secondo genitore (non letto); `parents` della riga resta completo (`%P` lo
  stampa così). La ricerca per messaggio cerca in tutta la storia; il filtro per percorso segue
  i primi genitori.
- Filone B, build (15/11/2026): con la `target` condivisa cargo usa per `ctrlgit-core` /
  `ctrlgit-ui` lo stesso hash in ogni worktree e può linkare il codice di un'altra sessione
  (visto qui). Il filone B compila con `--config profile.<dev|release>.package.<crate>.codegen-units=251`
  sui tre crate del workspace: stessa cartella, nomi suoi. Nota per tutte le sessioni nelle note
  condivise (`target-condivisa-collisione.md`).
- Filone B, cercare nel codice (15/11/2026): una finestra *Search Code* (risultati a sinistra,
  il file della riga scelta a destra, com'è nel commit), dal menu del commit e dalla palette (il
  commit selezionato, altrimenti HEAD), come Sublime Merge. `git grep -I -n --column -z` sul
  commit, testo (`-F`) o espressione regolare estesa (`-E`), maiuscole ignorate se non si chiede
  *Match Case*; le impostazioni `grep.*` dell'utente non cambiano il risultato. Al massimo 20 000
  righe per ricerca (si dice, e si può fermare prima). Ultima ricerca ricordata per repository solo
  nella sessione. Nessuna lettura in process: `git grep` è un comando solo, e gix non ha un grep.
- Filone B, storia di righe (15/11/2026): nella vista *File History* (stesso posto, stessi tasti),
  con l'intestazione "N commits of lines a–b" e la patch di `git log -L` di ogni commit come diff.
  Righe di un diff di commit: lato nuovo, in quel commit (file cancellato: lato vecchio, nel
  genitore). Diff del working tree: lato vecchio, HEAD, solo se il lato sinistro è HEAD (diff
  staged, o unstaged di un file senza nulla in stage), altrimenti il motivo detto prima. Blame:
  per riga, solo nel blame di un commit. La "funzione" è la selezione delle sue righe (niente
  `-L :funzione:`, che dipende dalle regole `diff=` di git per ogni linguaggio).
- Filone B, range-diff (15/11/2026): una finestra con le coppie a sinistra e l'interdiff a
  destra. Dal menu del branch locale (versione precedente `<branch>@{1}`, e upstream se c'è) e
  dalla palette (branch corrente). Base predefinita: la linea principale del repository (`main`,
  `master`, `trunk`, `develop`, locale poi remota), con la forma a tre argomenti `git range-diff
  <base> <vecchia> <nuova>`: con la forma simmetrica `vecchia...nuova` un rebase su un `main`
  avanzato mostrerebbe come "nuovi" tutti i commit di `main` saltati. Base vuota: forma
  simmetrica. I tre campi si possono cambiare. Il `creation-factor` resta quello di git.
- Filone B, build (15/11/2026): numeri assegnati dalla principale (B 252); clippy in
  `target/clippy-filone-b`, perché con clippy gli override di profilo non cambiano l'hash.

## 4. Merge su main

| Filone | Branch | Merge | Esito |
|---|---|---|---|
