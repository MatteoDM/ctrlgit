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

- **Filone A, `commit.template`** (15/11/2026): il template si legge con l'identità
  (`Identity::commit_template`, nessun processo git in più; il file solo se configurato, fino a
  64 KB) e riempie il box quando è vuoto, come VS Code: all'apertura, dopo ogni commit riuscito,
  togliendo *Amend*. Un template non modificato vale come box vuoto e blocca il commit (*Edit the
  template to commit*), perché git rifiuta un messaggio uguale al template. Con
  `core.commentChar=auto` nessuna riga è un commento (git sceglie un carattere che il testo non
  usa). Un file che non si legge non blocca il commit (CtrlGit passa il messaggio con `-m`): lo
  dice una nota sopra il pulsante, con **Commit Template Settings…**. Impostazione nella pagina
  *Git & Identity*, accanto alla firma; il titolo della palette diventa *Preferences: Git
  Identity, Commit Signing and Template*.
- **Filone A, target condiviso** (15/11/2026): i pacchetti del workspace hanno lo stesso hash in
  ogni worktree, quindi una sessione può compilare e testare il codice di un'altra. Il filone A
  compila con `--config 'profile.dev.package.<pacchetto>.codegen-units=251'` per i tre pacchetti
  (prima di `--`), che separa solo i loro artefatti; nota nella cartella condivisa delle sessioni.
- **Filone A, cronologia dei messaggi** (15/11/2026): un file a sé, `commit-messages.json` accanto
  a `config.json`, non un'impostazione: è un dato scritto a ogni commit, può contenere testo
  riservato e non deve finire nell'export delle impostazioni. Per repository (la radice del
  working tree, quindi ogni worktree ha la sua), il più recente prima, un messaggio ripetuto
  sale invece di comparire due volte; 64 KB per repository e 1 MB in tutto, via i più vecchi.
  Letto una volta all'avvio, scritto da un thread suo (solo la copia più recente) dopo ogni
  commit chiesto, mai nel frame. Il messaggio si salva quando si chiede il commit, prima di git:
  così ci sono anche quelli rifiutati da un hook o annullati. ↑ / ↓ solo nel summary (una riga,
  dove le frecce non servono ad altro), come VS Code; nella descrizione restano per muoversi tra
  le righe. Menu con il pulsante orologio accanto ad *Amend* (con *Clear History*) e il comando
  *Git: Use a Previous Commit Message…* con il secondo passo della palette.
- **Filone A, `Co-authored-by`** (15/11/2026): il trailer va scritto nella descrizione,
  visibile e modificabile (non aggiunto di nascosto al commit, come fa GitHub Desktop), così
  resta nella cronologia dei messaggi e si toglie a mano; in coda al blocco di trailer se c'è
  (un ultimo paragrafo di righe `Chiave: valore` con almeno una chiave col trattino, come
  `Signed-off-by`), altrimenti in un paragrafo nuovo, mai due volte. Gli autori: un solo `git log
  --branches --remotes --max-count=5000 --format=%aN%x09%aE` (`.mailmap` applicato), su un thread,
  la prima volta che il menu si apre in un repository; uniti per email, più commit prima, senza
  l'utente stesso. Pulsante con la persona accanto ad *Amend* (menu con campo di ricerca, Invio
  prende il primo, `Nome <email>` scritto a mano si aggiunge) e *Git: Add Co-Author
  (Co-authored-by)…* nella palette.

## 4. Merge su main

| Filone | Branch | Merge | Esito |
|---|---|---|---|
