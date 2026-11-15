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
- **Ogni sessione con i suoi crate** (trovato dal filone A): nella cartella condivisa cargo dà ai
  pacchetti del workspace lo stesso hash in ogni worktree (il percorso è relativo alla radice), e
  una sessione può compilare e testare il codice di un'altra. Ogni comando cargo (check, test,
  clippy, build; per la release `profile.release.package…`) porta un `codegen-units` suo:
  `--config 'profile.dev.package.ctrlgit-core.codegen-units=N'` e lo stesso per `ctrlgit-ui` e
  `ctrlgit`. N: sessione principale 250, filone A 197, B 252, C 253, D 254 (il 251 non si usa:
  l'hanno preso A e B insieme). In `cargo test` i `--config` vanno prima di `--`, altrimenti
  finiscono al binario dei test. Le dipendenze restano condivise.
- **Clippy in una cartella propria** (trovato dal filone B): clippy non genera codice, quindi il
  `codegen-units` non ne cambia l'hash, e due clippy in parallelo si riscrivono l'rmeta di
  `ctrlgit-core` (errori falsi, o lint saltati da un "Fresh"). Ogni sessione fa clippy con
  `CARGO_TARGET_DIR=D:/Local_projects/gitardo-app/target/clippy-<sessione>` (`clippy-main`,
  `clippy-filone-a`, …) e `-j 6`.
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

## 4. Merge su main

| Filone | Branch | Merge | Esito |
|---|---|---|---|
