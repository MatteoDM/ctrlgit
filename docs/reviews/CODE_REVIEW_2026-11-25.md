# Quinta code review completa (2026-11-25)

Review del codice scritto dopo la quarta review completa: `9cf1b61..78a153f` su `main`
(chiusura della review del 18/11 → v0.23.0, v0.24.0, v0.24.1 e il lavoro non rilasciato). Stesso
metodo, stesse gravità e stessi stati di verifica di `PIANO_CODE_REVIEW.md`,
`CODE_REVIEW_2026-11.md`, `CODE_REVIEW_2026-11-12.md`, `CODE_REVIEW_2026-11-16.md` e
`CODE_REVIEW_2026-11-18.md`; i controlli sono quelli della skill `revisione-completa`.

Stato: **concluso il 26/11/2026**. Fasi 1–10 del piano fatte (sezione 12); la fase 11, la passata su Windows (sezione 13), non è fatta e, per scelta di Matteo (26/11), è una voce aperta della roadmap; la fase 12 ha portato nella roadmap ogni punto aperto.

## Perché

La quarta review si è chiusa sul commit `9cf1b61` (18/11, fase 13). Dopo sono arrivati 101
commit e tre release: circa 49.000 righe di Rust in 242 file, di cui circa 29.000 di codice e
20.000 di test. Una parte (v0.23.0 → v0.24.0) è passata da una `/code-review` il 21/11
(`ac1b3d3`), e i sottomoduli da una contro-revisione il 24/11; il resto non è stato rivisto da
nessuno, e nemmeno quelle due erano una review completa con i percorsi dell'utente e la passata
avversaria. I blocchi:

- **la vista di git sul working tree** (`REVISIONE_VISTA_GIT_2026-11-20.md`, fasi 1–6): monitor
  ignorato in ogni comando, untracked cache e *Refresh Git's View*, azioni che escono con 0 senza
  effetto, checkout e stash lasciati a metà, file in uso su Windows (`git_view`, `half_done`,
  `left_locks`, `action_check`, `status_choice`, `exec.rs`);
- **il piano delle correzioni piccole** (`PIANO_CORREZIONI_PICCOLE_2026-11-18.md`): token nella
  traccia, portachiavi che non risponde al primo frame, diff tool batch, test instabili;
- **patch**: esportare stash e merge, applicare accanto a modifiche non in stage (`ops/patch.rs`,
  `ops/partial.rs`);
- **sottomoduli e repository annidati**: lavoro dentro un sottomodulo nella lista, *Discard
  Submodule Changes…*, URL diversi da `.gitmodules` e *Sync URL*, repository annidati aperti,
  aggiunti come sottomodulo o messi in stage, push dei commit dei sottomoduli che nessun remote ha;
- **force push**: *Replace the Remote Branch*, *Push Rejected*, *Force Push ↑N* nella toolbar,
  *Integrate and Replace*, force dopo un amend (`inproc_push`, `push_refusal`, `ops/remote.rs`);
- **drop di commit dal grafo** e selezione multipla nell'editor del rebase;
- **hook visibili**: un hook che ferma un'operazione detto in riga, con la strada per andare
  avanti, in ogni push, drop, reword, continue, skip, editor e post-checkout (`hooks.rs` nel core e
  nella UI, `inspector/hook_note.rs`); skip e continue che lasciano un pannello pulito, stash
  applicato in conflitto che si annulla;
- **finestra e interfaccia**: animazione d'avvio e logo, finestra centrata su Windows
  (`apps/ctrlgit/src/placement.rs`, `windows_window.rs`), schede che non entrano in un menu,
  ingranaggio delle Impostazioni e zoom nella barra di stato, dialoghi larghi e pagine delle
  Impostazioni alla finestra minima, corsie del grafo che scorrono di lato;
- **Markdown**: un occhio che accende l'anteprima, anteprima come quella di GitHub, HTML dei
  README, testo e annidamento degli SVG (resvg 0.45 → 0.50), icone fuori dal range dei Nerd Font.

## Ambito

`git diff 9cf1b61..78a153f`: 278 file, +53.343 / −3.930 righe; Rust 242 file, +49.143 / −3.549
(codice circa +29.300, test circa +19.900). Dipendenze: resvg 0.50, `raw-window-handle` e
`windows-sys` per la finestra su Windows. Il resto dell'app è stato rivisto quattro volte e si
guarda solo dove il codice nuovo ci passa.

## Metodo

- Gravità: **Critico** (perdita di dati, credenziali esposte, esecuzione di codice) · **Alto**
  (crash, risultato sbagliato senza avviso) · **Medio** (comportamento scorretto ma visibile,
  prestazioni) · **Basso** (pulizia, stile, manutenibilità).
- Stato di verifica: **Riprodotto** · **Verificato sul codice** · **Dedotto**. Un punto riportato
  da un subagente e non ancora controllato sul codice è scritto **Non verificato**.
- Formato di ogni punto: **Dove** (file:riga), **Cosa succede**, **Riproduzione**, **Correzione
  proposta**, **Test di regressione**.
- **Prima la review, poi le correzioni**: nessuna correzione prima della risposta di Matteo sulle
  fasi del piano.
- La baseline finisce prima che partano i revisori; ogni revisore lancia cargo nella sua
  cartella target (`~/.cache/ctrlgit-review/<nome>`, copia reflink di un seme già compilato) e
  riproduce con un test. I test esplorativi stanno in file loro (`e2e_tests/flows_<x>.rs`,
  compilati solo con `--cfg flows_<x>`; nel core `tests/flows_<x>.rs`) e alla fine passano in
  `docs/reviews/CODE_REVIEW_2026-11-25_tests/`.
- Quando l'effetto di una chiamata a egui, eframe, gix, resvg o un'altra dipendenza decide il
  risultato, si legge il suo sorgente alla versione di `Cargo.lock`.
- La tabella *Escaped bugs* della skill è una lista di controllo per ogni revisore.

| Controllo | Come | Modello |
| :--- | :--- | :--- |
| Baseline | skill `verify` completa (fmt, clippy Linux, `aarch64-apple-darwin` e `x86_64-pc-windows-msvc`, suite intera) su Linux nativo (`omarchy`, questa macchina) | — |
| Prestazioni | skill `performance`: `scripts/bench_repos.py` e i `bench_*` in release, a macchina ferma prima dei revisori, contro `9cf1b61` misurato di nuovo oggi | — |
| Correttezza | subagenti per area, solo punti verificati con file, riga e scenario che fallisce | Opus, effort high |
| Percorsi dell'utente | un subagente per finestra o pannello nuovo o cambiato, che lo *usa*: test e2e headless su tutta l'app, o la finestra vera su Xvfb | Opus |
| Semantica git e completezza | skill `git-semantics` su ogni azione nuova o cambiata che esegue git o riscrive la storia; skill `feature-completeness` e i suoi test | Opus |
| Sicurezza | `/security-review` su portachiavi, askpass, ambiente dei processi git e degli hook, URL dei sottomoduli, HTML e SVG del Markdown, finestra su Windows | Opus |
| Finestra vera | skill `run-app` su Xvfb, `CTRLGIT_CONFIG_DIR` in una cartella di prova | — |
| Documentazione | `README.md`, `docs/USER_GUIDE.md`, `docs/ARCHITECTURE.md`, `CHANGELOG.md` contro il codice | Sonnet |
| Passata avversaria | per ultima: un subagente su un altro modello con la lista di tutti i punti, che cerca solo ciò che manca | Fable 5.2 |

Aree della correttezza:

1. **Hook, drop e operazioni in corso**: `ctrlgit-core/src/hooks.rs`, `interactive_rebase.rs`,
   `ops/stash.rs`, drop dei commit; `app/hooks.rs`, `inspector/hook_note.rs`, `rebase_editor.rs`,
   il pannello delle operazioni (skip, continue, abort), la palette che nomina l'operazione.
2. **Push e force push**: `git/inproc_push.rs`, `ops/remote.rs`, `ops/submodule_push.rs`,
   `app/push_refusal.rs`, `app/submodule_push.rs`, `app/top_bar.rs`, *Integrate and Replace* con
   conflitti, hook e lock LFS.
3. **Sottomoduli e repository annidati**: `ops/submodule.rs`, `ops/nested.rs`,
   `git/submodule_url.rs`, `git/parse.rs` (`declared_submodules`), `ops/index.rs`
   (`stage_all_keeping`, `refuse_nested_repositories`), `repo.rs` (lavoro dentro i sottomoduli),
   `app/submodules.rs`, `app/nested_repos.rs`, `app/working_changes.rs`.
4. **Vista di git, operazioni lasciate a metà e patch**: `git/exec.rs`, `git/status_choice.rs`,
   `git/left_locks.rs`, `ops/git_view.rs`, `ops/speedups.rs`, `ops/patch.rs`, `ops/partial.rs`,
   checkout annullato e file in uso; `app/git_view.rs`, `app/half_done.rs`, `app/action_check.rs`.
5. **Finestra, schede, dialoghi e impostazioni**: `splash/`, `apps/ctrlgit/src/placement.rs` e
   `windows_window.rs`, `app/repo_tab_bar.rs`, `app/prompt_modal.rs`, `app.rs`, `app/actions.rs`,
   `modals/command_palette.rs`, `sidebar/mod.rs`, `settings/` (larghezze, `large_repos.rs`),
   portachiavi al primo frame (`secrets`), `graph/canvas.rs` (corsie che scorrono).
6. **Markdown, SVG e icone**: `markdown/` (`parse`, `render`, `html`), `inspector/image_diff.rs`,
   l'occhio dell'anteprima, resvg 0.50 e l'annidamento degli SVG, icone nel piano 16.

Percorsi dell'utente:

- A. **Hook e operazioni in corso**: un pre-commit, un commit-msg, un pre-push, un post-checkout e
  un pre-rebase che falliscono durante commit, push, drop, reword, rebase, continue e skip; la
  nota in riga, la strada per andare avanti, *Abort*; uno stash applicato in conflitto e annullato.
- B. **Push**: *Push Rejected*, *Replace the Remote Branch*, *Force Push ↑N*, *Integrate and
  Replace* con e senza conflitto, amend di un commit pushato; push dei commit dei sottomoduli.
- C. **Sottomoduli e annidati**: pannello del sottomodulo, *Discard Submodule Changes…*, *Sync
  URL*, repository annidato aperto, aggiunto come sottomodulo, messo in stage.
- D. **Finestra e dialoghi**: schede nel menu, ingranaggio e zoom, ogni pagina di *Settings* alla
  finestra minima, dialoghi con nomi lunghi, animazione d'avvio, *File in Use*, *Refresh Git's
  View*, drop dal grafo e selezione multipla nell'editor del rebase.
- E. **Markdown**: l'occhio nell'editor, nella blame e nella storia; HTML e immagini dei README,
  SVG con testo, cambio di repository e ritorno.

## Punti aperti delle review precedenti

Letti il piano (sezione 12) e la sezione 13 della review del 18/11: ogni punto non fatto
(W6, W7, W12, W14, W15, W16, M29 e i "Non provato" della sezione 11) è nella sezione 2 della
roadmap. Le voci della roadmap che nominano una review e cadono nell'ambito di questa vanno ai
revisori della loro area, che le ricontrollano sul codice nuovo:

- code review del 21/11: discard di una cartella non tracciata con un repository più in
  profondità; cartelle lasciate da *Move Submodule* (area 3);
- contro-revisione dei sottomoduli del 24/11: *Push Submodules First* che non scende di livello
  (area 2), *Stage all* oltre la riga di comando di Windows, scansioni O(modifiche × sottomoduli)
  a ogni refresh, i punti minori di `read_submodules`, `collect_uncommitted` e `with_nested_work`
  (area 3);
- force push: il bottone della toolbar con un `pushRemote` diverso dall'upstream o un refspec di
  push (area 2);
- *Create Pull Request* aperta mentre si spengono le pull request (area 5).

Trovati fuori posto:

- la riga di `REVISIONE_VISTA_GIT_2026-11-20.md` in `docs/reviews/README.md` dice ancora "Aperta
  … fase 5 da fare", mentre il documento è concluso dal 21/11 (fase 5 fatta, fase 7 chiusa senza
  passata per decisione di Matteo);
- la voce della roadmap sul client fsmonitor rimanda la scelta sulla lettura in-process ("due
  volte più lenta di `git status`") alla fase 7 di quella revisione, che si è chiusa senza
  passata: la scelta non ha più un posto dove essere presa. Da portare nella roadmap come voce
  aperta nella fase di chiusura.

## Fasi e stato

| Fase | Stato |
| :--- | :--- |
| 0. Baseline automatica | fatta: fmt e clippy puliti sulle tre piattaforme, suite 2132 passati, 0 falliti, 24 ignorati (sezione 1) |
| 1. Prestazioni | fatta alla fine, a macchina ferma (sezione 9): Markdown e status sparse più veloci, +2–5% su quasi ogni frame (M29) |
| 2. Correttezza per aree | fatta: 6 subagenti (Opus, effort high); ogni test rilanciato da chi scrive |
| 3. Percorsi dell'utente | fatta: 5 subagenti (Opus), 68 test e2e, 24 falliti, finestra vera su Xvfb (sezione 5) |
| 4. Semantica git e completezza | fatta: 1 alto, 2 medi, 3 bassi |
| 5. Sicurezza | fatta: 2 critici (C1, C3), 1 medio (M10) |
| 6. Finestra vera | fatta (sezione 8) |
| 7. Documentazione | fatta (sezione 10): 14 punti bassi |
| 8. Passata avversaria | fatta (Fable), mirata, 3 punti nuovi riprodotti e 2 dedotti (sezione 6): deciso con Matteo, visto il piano già denso, un solo agente su codice non esercitato, interazioni tra funzioni nuove, stato nel tempo, egui e tastiera, fuori dalle aree già sature |
| 9. Stesura e piano di correzione | fatta (sezioni 2–4 e 12); nessuna correzione prima della risposta di Matteo |

## 1. Baseline

Su Linux nativo (`omarchy`, 6 core, 31 GB, Rust 1.99.1 di Arch), al commit `78a153f`, uguale a
`origin/main`; questa macchina è quella della suite nativa Linux, quindi non serve una sessione a
parte:

- `cargo fmt --all --check`: pulito.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: nessun avviso.
- clippy per `aarch64-apple-darwin` e per `x86_64-pc-windows-msvc` (`ctrlgit-core` e
  `ctrlgit-ui`, toolchain rustup 1.99.1 in `~/.cache/ctrlgit-cross`): nessun avviso.
- `cargo test --workspace --locked --no-fail-fast`: **2132 passati, 0 falliti, 24 ignorati**, in
  131 secondi, 86 binari (quarta review: 1644 passati, 1 fallito, 18 ignorati; passata Windows
  del 24/11: 1956 passati, 24 ignorati).

Su Windows e su macOS la suite non è stata lanciata in questa review.

## 2. Riepilogo dei punti

Stato: **Riprodotto** · **Verificato sul codice** · **Dedotto** · **Non verificato**. *Ricontrollato*:
il punto riportato da un subagente è stato riletto sul codice da chi scrive e il suo test
rilanciato, con lo stesso esito del subagente salvo dove è scritto. Tutti i test esplorativi
(33 del core, uno ignorato, e 91 e2e) sono stati rilanciati da chi scrive: 72 falliscono, uno per punto
(sezione 7). I nomi dei test sono quelli dei file `flows_<revisore>.rs`, ora in
`docs/reviews/CODE_REVIEW_2026-11-25_tests/` (`core/` ed `e2e/`, sezione 7).

Alcuni punti sono in codice più vecchio di `9cf1b61`: sono qui perché il codice nuovo ci passa
o li rende visibili. Dove è così, è scritto.

### Critici

| # | Punto | Dove | Stato |
| :--- | :--- | :--- | :--- |
| C1 | Selezionare un repository annidato esegue i comandi del suo config (un `filter.<x>.clean`), senza la domanda di fiducia | `ops/nested.rs:101`, `app/nested_repos.rs:60`, `:134`, `trust.rs:120-160` | Riprodotto (core ed e2e), ricontrollato |
| C2 | *Force Push…* confermato per un branch spinge con `--force` il branch estratto in quel momento: dopo un checkout in coda dietro un push lento cancella il commit di un collega su un altro branch remoto, e la barra dice di aver spinto il primo | `app/submodule_push.rs:259-262`, `:349-366`, `app/prompt_modal.rs:3300-3322` | Riprodotto, ricontrollato |
| C3 | *Delete Submodule…* con *Also delete its clone* cancella `.git/modules` unito al nome di `.gitmodules`: su Windows un nome assoluto (`C:\Users\Public`) sostituisce la base; su Unix un symlink dentro `.git/modules` porta fuori | `ops/submodule.rs:676-698` | Riprodotto (variante Unix), Verificato sul codice (Windows) |

### Alti

| # | Punto | Dove | Stato |
| :--- | :--- | :--- | :--- |
| A1 | *Delete Submodule…* con il clone, da un worktree collegato, cancella il clone del checkout principale (`$GIT_COMMON_DIR/modules/<nome>`) e lascia quello del worktree | `ops/submodule.rs:678` | Riprodotto, ricontrollato |
| A2 | I comandi sui sottomoduli passano il percorso come pattern: *Delete* e *Discard* di `lib[1]` agiscono anche su `lib1` (lavoro perso, commit staccato) | `ops/submodule.rs:72-73`, `:102-103`, `:392`, `:467-468`, `:671`, `:673` | Riprodotto, ricontrollato |
| A3 | *Delete Submodule…* conta i file non tracciati con lo status del sottomodulo: con `status.showUntrackedFiles=no` dice che nulla si perde, e `deinit -f` li cancella | `ops/submodule.rs:302`, `:351-360` | Riprodotto |
| A4 | *Discard Submodule Changes* con "Also delete N untracked" lancia `git clean -fd` su tutto: cancella anche file mai elencati | `ops/submodule.rs:374-387`, `ops/index.rs:911-912` | Riprodotto |
| A5 | *Undo Stash Apply* riporta a `HEAD` i file che lo stash ha applicato senza conflitto anche se l'utente li ha cambiati (o messi in stage) dopo; la conferma dice che il resto è tenuto | `ops/stash.rs:474-477` | Riprodotto, ricontrollato |
| A6 | *Undo Stash Apply* con `submodule.recurse=true` riporta un sottomodulo al commit registrato e ne perde il lavoro: il suo `checkout HEAD` non ha `--no-recurse-submodules` (la correzione `e0bbb40` non l'ha raggiunto) | `ops/stash.rs:476` | Riprodotto, ricontrollato |
| A7 | *Retry without hooks* di un rebase (o pull) rifiutato da `pre-rebase` ribasa il branch estratto adesso, non quello rifiutato; il push ha la guardia, rebase e pull no | `app/hooks.rs:581-588`, `app/actions.rs:359`, `:604`, `app/graph_tab.rs:1622` | Riprodotto |
| A8 | Checkout annullato con l'autostash: *Put Back* e *Finish* lasciano la versione del ramo di destinazione sui file che l'utente aveva cambiato e dicono che è tutto com'era; l'autostash non torna | `app/action_check.rs:282`, `app/half_done.rs:44-58`, `:80` | Riprodotto |
| A9 | *Apply Patch* con il 3-way: git non applica nulla (un file "does not match index") e CtrlGit risponde "applicata con conflitti, risolvili" | `ops/patch.rs:886-891` | Riprodotto |
| A10 | *Stay (Esc)* di *Leave This Repository?* arriva anche all'editor del rebase, che si chiude: il piano che il dialogo doveva proteggere è perso | `rebase_editor.rs:594-600`, `app/prompt_modal.rs:4398` | Riprodotto (e2e e finestra vera) |

### Medi

| # | Punto | Dove | Stato |
| :--- | :--- | :--- | :--- |
| M1 | *Integrate and Replace* ripropone per sempre un commit del collega diventato vuoto e saltato; l'unica uscita è `--force` senza lease | `ops/remote.rs:720-744`, `:820-852`, `ops/replay.rs:226` | Riprodotto |
| M2 | Un commit del collega preso con pull e poi riscritto da un reword o rebase sotto di lui è detto "you had it, then dropped it", con *Pull* come scelta principale e senza *Integrate* | `ops/remote.rs:826` | Riprodotto |
| M3 | In un fork con `pushRemote`, la conferma di *Force Push…* nomina `origin/main` e i suoi commit, ma il push sostituisce `fork/main` | `app.rs:2264-2268` | Riprodotto |
| M4 | Cambiando scheda il pannello dimentica che un hook ha fermato l'operazione: torna *Drop Conflicts*, "All conflicts resolved", *Restart conflicts* (due revisori) | `app/repo_view.rs:191-192` | Riprodotto |
| M5 | *Dismiss* sulla nota dell'hook del pannello fa lo stesso di M4 | `inspector/operation_panel.rs:317` | Riprodotto |
| M6 | Un commit annullato dall'utente mentre gira `pre-commit` è attribuito all'hook, con *Commit without hooks* | `hooks.rs:390` | Riprodotto |
| M7 | Il drop è proposto mentre uno stash applicato ha lasciato file in conflitto; git lo rifiuta dopo la conferma | `interactive_rebase.rs:387`, `modals/command_palette.rs:948` | Riprodotto (core ed e2e) |
| M8 | *Export Working Changes as Patch* (non tracciati inclusi, il default) fallisce con un repository annidato senza commit, e con un commit scrive nella patch un gitlink che nessun `git apply` usa | `ops/patch.rs:662` | Riprodotto |
| M9 | Il ripiego 3-way di *Apply Patch* mette in stage anche con lo stage spento, senza dirlo | `ops/patch.rs:886` | Riprodotto |
| M10 | Un'immagine Markdown che è un symlink viene seguita: verso `/dev/zero` legge fino a esaurire la memoria, verso un file fuori dal repository lo mostra (su Windows un symlink UNC è la classe di A11 del 18/11). Codice di prima, ora raggiunto anche da `<img>` (tre revisori) | `markdown/images.rs:262-290` | Riprodotto |
| M11 | Il tasto indietro del mouse conta due volte (pressione e rilascio): dall'anteprima aperta da un diff chiude anche il diff, tra i link salta due pagine. Codice dell'8/11, reso visibile dalla catena nuova di `7f7d216` | `app/graph_tab.rs:1171-1183`, `:1239-1252` | Riprodotto (e2e e finestra vera), ricontrollato |
| M12 | `Alt+←` dopo un link seguito non torna più al diff, come invece dice il CHANGELOG | `app/markdown_view.rs:96`, `:455-470` | Riprodotto (due revisori) |
| M13 | Una storia dei link di una visita precedente si prende `Alt+←` sull'anteprima aperta da un diff | `app/markdown_view.rs:135`, `:455` | Riprodotto |
| M14 | *Next/Previous File* dall'anteprima di un commit mostra la versione del working tree, senza "at <sha>"; un test esistente lo dà per giusto | `app.rs:4233`, `:4282`, `:4378` | Riprodotto |
| M15 | Un README con molti `<a href>` lasciati aperti oltre i 256 tag si legge in tempo quadratico (650 KB: 181 s in debug), e la lettura non si annulla | `markdown/parse.rs:587`, `:1072-1076`, `:1113` | Riprodotto |
| M16 | Un SVG che dichiara un'altezza enorme porta a NaN le posizioni dell'anteprima (panic in debug, rettangoli NaN in release) | `markdown/render.rs:1795-1822`, `markdown/images.rs` | Riprodotto (debug), Dedotto (release) |
| M17 | Un `alt` enorme di un'immagine è disegnato intero a ogni frame, fuori dal limite di 64 KB per blocco (come M20 del 18/11) | `markdown/render.rs:1853-1877` | Riprodotto |
| M18 | Con *File in Use* aperto, `Delete` nel grafo apre *Drop Commits* | `app/graph_tab.rs:1378-1395` | Riprodotto |
| M19 | Il menu delle schede che non entrano non scorre: a 800×600 le ultime righe sono sotto lo schermo | `app/repo_tab_bar.rs:422` | Riprodotto (e2e e finestra vera) |
| M20 | L'ingranaggio delle Impostazioni è tagliato a metà fino a 900 px con il font di default | `app/top_bar.rs:34` | Riprodotto (e2e e finestra vera) |
| M21 | *Conflict Preview* e *Delete Remote Tag* con nomi lunghi, a 800×600 e font 22, sono più alti dello schermo: barra del titolo e pulsanti fuori | `app/conflict_preview.rs`, `app/prompt_modal.rs` | Riprodotto (e2e e finestra vera) |
| M22 | Il pannello di un sottomodulo spostato con lavoro dentro sparisce sotto la vista file, che a ogni frame prova ad aprire la cartella ("Is a directory") | `app/graph_tab.rs:631`, `:1028-1033`, `app/diffs.rs:139-151` | Riprodotto |
| M23 | *Discard Submodule Changes* rilegge l'anteprima al clic e fa anche ciò che il dialogo non ha detto (un `submodule update --checkout` dopo un commit fatto nel frattempo) | `app/submodules.rs:1015-1030`, `ops/submodule.rs:368-395` | Riprodotto |
| M24 | *Discard Hunk* sul diff di un sottomodulo spostato dice "Discarded hunk" in verde e non fa nulla (codice di prima, il controllo nuovo delle azioni senza effetto non lo copre) | `app/prompt_modal.rs:1083` | Riprodotto (e2e e finestra vera) |
| M25 | Discard nei repository con molti sottomoduli oltre la riga di comando di Windows: un pathspec per sottomodulo senza lotti, in punti nuovi oltre quelli della roadmap | `ops/submodule.rs:467`, `:619` | Dedotto |
| M26 | `Delete` nell'editor del rebase arriva anche alla sidebar: gli stash (rami, tag) scelti prima con Ctrl/Shift+clic sono proposti per il drop, o cancellati subito con la conferma degli stash spenta (allora è un alto); la sidebar non guarda nemmeno un dialogo aperto (passata avversaria, X1) | `sidebar/mod.rs:1226-1231`, `rebase_editor.rs:629-632` | Riprodotto, ricontrollato |
| M27 | Le letture in process con `with_hidden` di gix contano come non spinti commit che il remote ha, quando i commit del remote sono datati prima dei loro antenati (orologio indietro): *Submodule Commits Not Pushed* per un commit già sul remote, contatore ↑ sbagliato. Causa in `gix-traverse` 0.64 (`compute_hidden_frontier`) (X2) | `git/inproc_push.rs:39-43`, `:156-160`, `:400-402`, `git/inproc_state.rs:491-497` | Riprodotto, ricontrollato |
| M28 | Con la lista delle azioni di una riga aperta, Esc chiude l'editor del rebase (piano perso) e `Delete`, le lettere e le frecce cambiano la riga sotto (X3) | `rebase_editor.rs:594-600`, `:700` | Riprodotto, ricontrollato |
| M29 | Quasi ogni frame costa 0,02–0,05 ms in più di `9cf1b61` (+2–5%), anche senza sidebar: un costo fisso nuovo, causa non misurata (sezione 9) | probabile `app/repo_tab_bar.rs` | Misurato (benchmark), causa Dedotta |

### Bassi

| # | Punto | Dove | Stato |
| :--- | :--- | :--- | :--- |
| B1 | Il rifiuto di *Force with Lease* conta tra i commit "mai avuti" anche le vecchie versioni dei propri | `ops/remote.rs:551-559` | Verificato sul codice |
| B2 | Undo e Redo di un drop non rimettono i rami impilati che il drop ha spostato. È una scelta registrata (`GIT_SEMANTICS_AUDIT.md`, 49 c); due revisori la trovano sbagliata: decide Matteo | `ops/undo.rs:260-267` | Riprodotto (due revisori) |
| B3 | *Undo Stash Apply* non passa dal Cestino | `ops/stash.rs:411-485` | Verificato sul codice |
| B4 | *Retry without hooks* dopo `pre-rebase` spegne tutti gli hook (anche `prepare-commit-msg`, `post-rewrite`, il `post-checkout` di LFS), dove `git rebase --no-verify` salta solo `pre-rebase`; il pulsante non lo dice | `app/hooks.rs:572-588` | Verificato sul codice e con git |
| B5 | *Submodules on Push* è in *Git & Identity*, non in *Submodules & Worktrees*, e il dialogo non ci porta | `settings/git.rs:232` | Verificato sul codice |
| B6 | *Put Back* fallisce del tutto con un file il cui nome comincia con `"` (`hash-object --stdin-paths` lo legge come C-quoted) | `ops/index.rs:422` | Riprodotto |
| B7 | I lock dei sottomoduli di un worktree collegato sono cercati in `common_dir/modules` (stessa classe di A1) | `git/left_locks.rs:133` | Verificato sul codice e con git |
| B8 | `gh pr checkout`, `glab mr checkout`, `az repos pr checkout` girano senza `core.fsmonitor=false` | `forge.rs` (`checkout_pull_request`) | Verificato sul codice |
| B9 | Il menu delle schede nascoste si chiude da solo quando la barra cambia quante schede ci stanno (id automatico della freccia; `Popup::menu` usa `response.id`) | `app/repo_tab_bar.rs:242`, `:414-422` | Riprodotto, ricontrollato su egui 0.37 |
| B10 | La nota sopra il grafo è una per tutta l'app: quella di un altro repository la sostituisce | `app.rs:1008` | Riprodotto |
| B11 | Un commit rifiutato mentre è mostrata un'altra scheda perde il messaggio e la nota (codice di prima, ora perde anche *Commit without hooks*) | `app/messages.rs:256-273` | Riprodotto |
| B12 | L'occhio sul diff di un `.md` cancellato è attivo ma dice solo "deleted" nella barra di stato | `app/markdown_view.rs:276` | Riprodotto |
| B13 | *View → Markdown Preview* senza spunta; la riga di origine non resta evidenziata | `app/top_bar.rs:792` | Finestra vera |
| B14 | Il 257° tag HTML aperto resta in vigore fino alla fine del documento | `markdown/parse.rs:1078-1113` | Riprodotto |
| B15 | Gli SVG dell'anteprima non guardano il `max_texture_side` del contesto (l'app chiede 8192: tocca solo i test) | `markdown/images.rs:338-342` | Riprodotto |
| B16 | Un sottomodulo annidato cancellato è detto "at another commit" (era nella roadmap, ora riprodotto) | `ops/submodule.rs:315-316` | Riprodotto |
| B17 | Lo "100%" dello zoom copre `−` e `+` con il font a 22, a qualunque larghezza | `app/status_bar.rs:9` | Riprodotto |
| B18 | Dopo il drop di più commit con la stessa data d'autore restano selezionati altri due commit | `app/refresh.rs:739-750` | Riprodotto |
| B19 | *Discard All Unstaged* conta il sottomodulo come un file | `inspector/mod.rs:1599`, `app/prompt_modal.rs:819`, `:1060` | Riprodotto |
| B20 | Discard sulla riga di un sottomodulo spostato con lavoro dentro chiede, poi "Discard failed" | `app.rs:2381-2394` | Riprodotto |
| B21 | Un repository annidato senza commit: menu e domanda di Stage offrono azioni che git rifiuta | `inspector/mod.rs:3410-3416`, `app/prompt_modal.rs:1893-1914` | Riprodotto |
| B22 | Il menu di un ramo dal nome lungo a 800 px taglia le voci senza "…"; con il font a 22 è più alto della finestra e *Delete Branch* non si raggiunge | menu del ramo | Finestra vera |
| B23 | *Replace the Remote Branch* scrive "Arrives: 1 commit(s)" | `app/prompt_modal.rs` | Finestra vera |
| B24 | *Push Anyway* e *Push Submodules First* dopo un checkout spingono il branch nuovo senza il controllo dei sottomoduli: variante di C2 se la correzione di C2 tocca solo `Force` (X4) | `app/submodule_push.rs:243-262`, `:505-530`, `app.rs:4991-5004` | Dedotto |
| B25 | Su Unix, dopo un `SIGKILL`, `left_locks` toglie qualunque `index.lock` nato durante il comando, anche quello di un git da terminale ancora al lavoro (X5) | `git/left_locks.rs:120-137`, `:176-193` | Dedotto |

## 3. Critici e alti, nel dettaglio

### C1. Un repository annidato esegue i comandi del suo config senza la domanda di fiducia

- **Dove**: `ops/nested.rs:101` (`read_nested_repository` → `repo::working_status(&dir)`), chiamato da
  `app/nested_repos.rs:134` a ogni selezione della riga e ogni `NESTED_READ_INTERVAL` con la
  finestra a fuoco, e da `:60` (*Add as Submodule…*). `trust::commands_run_by` (`trust.rs:120-160`)
  entra solo nei sottomoduli di `.gitmodules`.
- **Cosa succede**: un repository senza nulla da segnalare si apre senza *Trust This Repository?*.
  Se contiene una cartella con un suo `.git` (da un archivio o una copia: git non estrae un `.git`),
  un clic sulla sua riga in *Changes* ne legge lo stato, e la lettura (gix in process o `git
  status`) esegue il `filter.<x>.clean` del suo config, perché dopo un'estrazione lo stat
  dell'indice non corrisponde mai.
- **Riproduzione**: `flows_sec_nested_repository_filter_runs_without_trust` (core: `commands_run_by`
  vuoto, il marcatore del filtro creato) e `flows_sec_selecting_a_nested_repository_runs_none_of_its_commands`
  (e2e: nessuna domanda, clic su `nested`, il pannello mostra "1 uncommitted change", il marcatore c'è).
- **Correzione proposta**: prima di leggerne lo stato, passare il repository annidato da
  `trust::commands_run_by` (esito in cache per percorso); se esegue qualcosa, il pannello mostra
  solo ciò che si legge senza status (HEAD, branch, remote) e propone *Open Repository*, che fa la
  domanda. `commands_run_by` elenca anche i repository annidati già noti al refresh.

### C2. *Force Push…* spinge il branch estratto, non quello che nomina

- **Dove**: `app/submodule_push.rs:349-366`: `PushRequest::Force { branch, flag }` esegue
  `push(root, Some(&flag))`, cioè `git push --force` di HEAD; `branch` serve solo al messaggio.
  `still_on_branch` (`:259-262`) controlla solo quando `off` (il retry senza hook) c'è. Stesso
  percorso per *Force with Lease (Safe)* e *Force (--force)* di `app/prompt_modal.rs:3300-3322`.
- **Cosa succede**: un push di `main` è lento (un `pre-push`, la rete); l'utente fa checkout di
  `feature`, che va in coda dietro il push. Il push è rifiutato, *Push Rejected* si apre per
  `main`, *Force Push…* dice "Branch: 'main'". Con *Force (--force)* git spinge **feature**: il
  commit di un collega su `origin/feature` sparisce, e la barra dice "Force-pushed 'main' (--force)
  successfully". Con *Force with Lease* il lease protegge solo i commit già scaricati. Il *Pull* di
  *Push Rejected* e di *Replace the Remote Branch* ha lo stesso difetto (fa il pull nel branch
  estratto).
- **Riproduzione**: `flowb_a_force_push_from_push_rejected_after_a_checkout_pushes_the_branch_it_names`:
  `origin/feature` passa da "colleague on feature / feature work / base" a "feature work / base";
  la traccia mostra `git push`, `git checkout feature`, `git push --force`.
- **Correzione proposta**: `PushRequest::Force` spinge solo il branch che nomina, come
  `push_replacing`: controlla che sia ancora quello estratto ("Nothing pushed: 'main' is no longer
  the branch checked out") e usa un refspec esplicito `refs/heads/<branch>`. Lo stesso controllo
  per il *Pull* dei due dialoghi.

### C3. *Delete Submodule…* può cancellare una cartella fuori da `.git/modules`

- **Dove**: `ops/submodule.rs:676-698` (`delete_submodule`): `modules.join(name)`, con `name` dal
  `.gitmodules` del repository; l'unico controllo è che nessun componente sia vuoto o `..`.
- **Cosa succede**: su Windows un nome `C:\Users\Public` o `D:/Projects` passa sia quel controllo
  sia `check_submodule_name` di git, e `Path::join` con un percorso assoluto o con un'unità
  sostituisce la base: spuntando *Also delete its clone*, quella cartella va nel Cestino (o è
  cancellata, con il Cestino spento). Su Unix basta un symlink `.git/modules/link → <fuori>` (da
  un archivio) e il nome `link/important`. Il dialogo mostra `.git/modules/C:\Users\Public`, facile
  da non notare.
- **Riproduzione**: `flows_sec_delete_submodule_clone_stays_inside_git_modules` (Unix): "Delete
  Submodule removed '…/victim/important', outside the repository". Windows: verificato sul codice
  e sulla documentazione di `PathBuf::push`; da provare nella passata su Windows (sezione 13).
- **Correzione proposta**: insieme ad A1, ricavare la cartella del clone da git (`git rev-parse
  --git-path modules/<nome>` nel worktree, prima del `deinit`, o dal file `.git` del sottomodulo),
  rifiutare i nomi con componenti diversi da `Normal` (radice, unità, `:`), canonicalizzare e
  cancellare solo se resta sotto la cartella dei moduli di quel worktree, senza seguire link.

### A1. *Delete Submodule…* da un worktree collegato cancella il clone del checkout principale

- **Dove**: `ops/submodule.rs:678` (`dirs.common_dir.join("modules")`).
- **Cosa succede**: in un worktree collegato git mette il clone in
  `.git/worktrees/<wt>/modules/<nome>`. CtrlGit cancella `$GIT_COMMON_DIR/modules/<nome>`, il clone
  del checkout principale, ancora in uso, con i suoi commit non pushati (nel Cestino, che è acceso
  di default; per sempre se è spento), e lascia quello del worktree. Il dialogo nomina la cartella
  sbagliata.
- **Riproduzione**: `deleting_a_submodule_with_its_clone_in_a_worktree_keeps_the_main_checkouts_clone`.
- **Correzione proposta**: quella di C3 (la cartella vera del clone, presa da git).

### A2. Comandi sui sottomoduli con il percorso come pattern

- **Dove**: `ops/submodule.rs:671`, `:673` (`deinit -f`, `rm -f` di *Delete*), `:392` (`submodule
  update --checkout` di *Discard Submodule Changes*), `:467-468` (`put_back_discarded_submodules`),
  `:102-103` (`update_submodule_from_remote`), `:72-73` (`deinit_submodule`). Il CHANGELOG corregge
  solo *Sync URL*.
- **Cosa succede**: con i sottomoduli `lib[1]` e `lib1`, *Delete* di `lib[1]` toglie anche `lib1` e
  ne cancella il lavoro non committato; *Discard* di `lib[1]` porta `lib1` al commit registrato
  senza il controllo `why_a_submodule_stays`, lasciando il suo commit su nessun branch.
- **Riproduzione**: `deleting_a_submodule_named_with_brackets_leaves_the_one_its_pattern_matches`,
  `discarding_a_submodule_named_with_brackets_leaves_the_one_its_pattern_matches`.
- **Correzione proposta**: `:(literal)<percorso>` in tutti questi comandi, come in `sync_submodules`.

### A3. *Delete Submodule…* non conta i file non tracciati che il sottomodulo nasconde

- **Dove**: `ops/submodule.rs:351-360` (`submodule_uncommitted`) e `collect_uncommitted` (`:302`), che
  usano `working_status` e quindi lo `status.showUntrackedFiles` del sottomodulo.
- **Cosa succede**: con `no` nel sottomodulo la conferma non dice nulla e `deinit -f` cancella la
  cartella con i file; `git submodule deinit` senza `-f` invece rifiuta (`bad_to_remove_submodule`
  legge con `-u`).
- **Riproduzione**: `deleting_a_submodule_counts_the_untracked_files_its_own_setting_hides` ((0,0)
  invece di (0,1)).
- **Correzione proposta**: per *Delete* e per l'anteprima del discard, i non tracciati con `ls-files
  --others --exclude-standard` (o lo status in process con `all`), qualunque sia l'impostazione.

### A4. *Discard Submodule Changes* cancella anche non tracciati mai elencati

- **Dove**: `ops/submodule.rs:374-387`, `ops/index.rs:911-912` (`git clean -fd` in ogni repository).
- **Cosa succede**: il sottomodulo ha `status.showUntrackedFiles=no` e il suo annidato un file non
  tracciato: la conferma elenca `inner/scratch.txt`, `clean -fd` cancella anche `notes.txt`, che non
  compariva da nessuna parte.
- **Riproduzione**: `discarding_untracked_files_deletes_only_the_ones_listed`.
- **Correzione proposta**: passare a `clean` i percorsi elencati (`:(literal)`), non tutto.

### A5. *Undo Stash Apply* butta il lavoro fatto dopo l'apply

- **Dove**: `ops/stash.rs:474-477` (`reset -q HEAD -- <percorsi dello stash>`, poi `checkout HEAD`).
- **Cosa succede**: il record dell'apply tiene solo i conflitti (blob di stage 3). Un file applicato
  pulito e poi cambiato dall'utente torna come in `HEAD` senza controllo; per i file *aggiunti* il
  confronto byte per byte c'è (`stash_files_matching`, `kept`). La conferma dice "your other
  changes are kept" e non elenca i file.
- **Riproduzione**: `undo_stash_apply_keeps_work_done_after_the_apply`,
  `undo_stash_apply_keeps_work_staged_after_the_apply`.
- **Correzione proposta**: all'apply registrare il blob lasciato nell'indice e nel working tree per
  ogni file dello stash non in conflitto (un `hash-object`, fino a 2000 percorsi); all'undo tenere e
  nominare (come `kept`) quelli cambiati; la conferma elenca i file. Con A6 e B3 in una fase.

### A6. *Undo Stash Apply* con `submodule.recurse=true` perde il lavoro di un sottomodulo

- **Dove**: `ops/stash.rs:476` (`checkout HEAD -- <percorsi>` senza `--no-recurse-submodules`);
  `applying_stash` guarda lo status con `--ignore-submodules=all`.
- **Cosa succede**: uno stash con il gitlink di un sottomodulo, applicato in conflitto su un altro
  file; l'undo riporta il sottomodulo al commit registrato e ne perde le modifiche non committate,
  senza Cestino. L'apply di git le aveva lasciate. Serve `submodule.recurse=true`, spesso
  consigliato.
- **Riproduzione**: `undo_stash_apply_keeps_the_work_inside_a_submodule_with_submodule_recurse`.
- **Correzione proposta**: `restore --source=HEAD --staged --worktree --no-recurse-submodules` come
  gli altri discard; togliere i gitlink dai percorsi dello stash, o rifiutare se il sottomodulo ha
  lavoro dentro.

### A7. *Retry without hooks* di un rebase ribasa il branch estratto adesso

- **Dove**: `app/hooks.rs:581-588` (`HookRetry::Again(Retryable::Job)`), i job di `app/actions.rs:359`
  e `:604`, `GraphAction::Rebase` in `app/graph_tab.rs:1622`: `rebase(root, &onto)` sul HEAD di
  quel momento; lo stesso per il *Pull* (`Retryable::Async`).
- **Cosa succede**: `pre-rebase` rifiuta il rebase di `topic` ("never rebase a published branch");
  l'utente fa checkout di `release` da terminale (o *Undo* di un checkout, che non toglie la nota);
  *Retry without hooks* riscrive `release` senza hook, e la barra dice "Rebased onto 'main'". Il
  push ha `still_on_branch`, il drop `drop_planned`, il reword `HEAD_MOVED_BEFORE_REWORD`.
- **Riproduzione**: `e2e_flows_hooks_a_rebase_retry_never_rebases_a_branch_checked_out_since`.
- **Correzione proposta**: il `Retryable` tiene branch e tip del rifiuto e il retry rifiuta se sono
  cambiati; la nota sparisce al primo refresh che vede HEAD cambiato.

### A8. Checkout annullato con l'autostash: *Put Back* e *Finish* sbagliano e dicono il contrario

- **Dove**: `app/action_check.rs:282` (`HalfDone::written` scarta i percorsi già in
  `before.changed`), `app/half_done.rs:44-58` (`put_back_job`, messaggio a `:50`), `:80`
  (`finish_job`).
- **Cosa succede**: con l'autostash i file cambiati dall'utente vanno nello stash e git li riscrive
  con la versione del ramo di destinazione; essendo nella lista "prima", non contano come scritti.
  *Put Back 'main'* lascia `a.txt` con la versione di `slow` (presentata come modifica dell'utente:
  un *Stage all* la porta su `main`) e dice "'main' is as it was before the checkout"; lo stash
  resta. *Finish* fa un secondo autostash della copia sbagliata e dice "your uncommitted changes
  were stashed and applied again", mentre le modifiche vere restano nel primo stash.
- **Riproduzione**: `gitview_put_back_after_a_cancelled_autostash_checkout_is_as_it_was`,
  `gitview_finish_after_a_cancelled_autostash_checkout_brings_the_users_changes`.
- **Correzione proposta**: con `HalfDone.stash` presente, contare come scritti anche i percorsi di
  `before.changed` (il confronto di contenuto di `put_back_half_done` rimette solo quelli con la
  versione di destinazione); *Put Back* poi fa il pop dell'autostash nominato, *Finish* il checkout
  e il pop dell'autostash originale.

### A9. *Apply Patch* con il 3-way dice "applicata con conflitti" quando git non ha applicato nulla

- **Dove**: `ops/patch.rs:886-891` (`Err(error) if left_conflicts(...)`).
- **Cosa succede**: `git apply --3way` scrive "Applied patch to 'b.txt' with conflicts." già nel
  controllo; poi `a.txt: does not match index` fa annullare tutto (exit 1). CtrlGit vede "with
  conflicts" e risponde `Ok("Git error: … Resolve the conflicts, then stage the files.")`: nessun
  file cambiato, nulla in stage, nessun conflitto.
- **Riproduzione**: `gitview_a_patch_that_fails_on_one_file_leaves_the_other_untouched`.
- **Correzione proposta**: applicata solo se dopo l'errore l'indice ha voci non risolte (`ls-files
  -u` sui percorsi della patch) e lo stderr non ha `does not match index` / `patch does not apply`;
  altrimenti `three_way_refusal`. Togliere "Git error:" dal testo di successo.

### A10. *Stay (Esc)* chiude anche l'editor del rebase

- **Dove**: `rebase_editor.rs:594-600` (`handle_keys` guarda solo `egui_wants_keyboard_input`),
  `app/prompt_modal.rs:4398` (*Leave This Repository?* legge Esc con `key_pressed` senza consumarlo),
  `app/graph_tab.rs:422`.
- **Cosa succede**: piano cambiato nell'editor, clic sulla scheda di un altro repository, Esc su
  *Stay*: il dialogo si chiude e lo stesso Esc fa Cancel nell'editor. Piano e messaggi di reword
  persi. Anche P/R/E/S/F/C/D, `Delete` e le frecce dell'editor agiscono dietro qualunque dialogo.
- **Riproduzione**: `fd_stay_with_escape_keeps_the_rebase_editor`; finestra vera, schermate in
  `~/.cache/ctrlgit-review/flowd/shots/re_switch.png` e `re_started.png`.
- **Correzione proposta**: `handle_keys` non fa nulla con `prompt_modal` o `askpass_dialog` aperti;
  i dialoghi consumano Esc (`consume_key`).

## 4. Medi e bassi: correzioni proposte

| # | Correzione proposta |
| :--- | :--- |
| M1 | `git cherry-pick -x --allow-empty --keep-redundant-commits` in *Integrate* (il commit vuoto resta con la sua riga `-x` e conta come re-applied); in alternativa contare re-applied i commit saltati in quella sessione. Test `flows_push_an_empty_pick_skipped_is_not_offered_again`, `…_a_change_already_made_skipped_…` |
| M2 | `reapplied` (con `git cherry` e le righe `-x`) per ogni commit non dell'utente, anche quelli avuti. Test `flows_push_a_colleagues_commit_rewritten_by_a_reword_below_it_is_not_dropped` |
| M3 | Il testo della conferma da `push_target` (pushRemote, refspec), come `explain_push_refusal`. Test `flowb_a_forks_push_remote_is_the_one_named_and_replaced` |
| M4 | `hook_stop` e `commit_hook_stop` nel `RepoView` della scheda, rimessi al ritorno. Test `e2e_flows_hooks_the_hook_stop_survives_a_tab_switch`, `flowa_a_drop_stopped_by_a_hook_is_still_said_after_another_repository` |
| M5 | Un flag che nasconde solo la nota, `hook_stop` resta. Test `flowa_dismissing_the_panels_hook_note_does_not_turn_it_into_resolved_conflicts` |
| M6 | Nessun hook quando il job è stato annullato (`is_cancelled` sul messaggio grezzo). Test `flowa_a_commit_cancelled_while_its_hook_runs_is_not_put_on_the_hook` |
| M7 | `drop_plan` rifiuta con file in conflitto ("Resolve or undo the conflicts first"); la palette `DropSelectedCommits if c.has_conflicts`. Test `a_drop_is_refused_before_the_question_while_files_are_in_conflict`, `e2e_gitsem_drop_is_not_offered_while_a_stash_apply_left_conflicts` |
| M8 | `:(exclude,literal)` per ogni repository annidato nell'`add -N`, detto nel dialogo. Test `a_nested_repository_does_not_break_the_export_of_the_working_changes` |
| M9 | Dirlo nel messaggio ("…and staged it: the 3-way merge works in the index"). Test `gitview_the_3_way_fallback_with_stage_off_stages_and_says_so` |
| M10 | Solo file regolari dentro la radice (`symlink_metadata`, un link risolto e controllato), lettura con `take(MAX_IMAGE_BYTES + 1)`; lo stesso per i link dell'anteprima verso file `.md`. Test `flows_sec_markdown_image_symlink_to_device_is_refused`, `flowe_an_image_symlinked_outside_the_repository_is_not_read`, `flows_markdown_a_symlinked_image_out_of_the_repository_is_not_read` |
| M11 | Una sola fonte: il solo `button_clicked(Extra1)` (o il solo evento di pressione) in `graph_tab.rs` e `shortcuts.rs:409-421`, dove nello stesso modo un sottomodulo aperto torna al padre (Dedotto). Test `flowe_the_mouse_back_button_goes_back_to_the_diff`, `flowe_one_mouse_back_click_goes_back_one_link` |
| M12 | `PreviewOrigin` nel `PreviewPlace` di `push_back`, rimesso da `preview_go_back`. Test `flowe_alt_left_goes_back_to_the_diff_after_the_links_followed` |
| M13 | Svuotare `preview_back` quando si imposta `preview_origin`. Test `flowe_alt_left_from_a_diffs_preview_ignores_an_older_way_back` |
| M14 | Dentro un commit o un confronto, `open_file_at(path, committed_version(...))`; correggere il test esistente `e2e_the_eyes_way_back_follows_what_changed_meanwhile`. Test `flowe_next_file_from_a_commits_preview_shows_the_commits_version` |
| M15 | Oltre il limite dei tag aperti, il tag non ha effetto (prima del `match` di `html_open`). Corregge anche B14. Test `flows_markdown_unclosed_html_links_do_not_make_reading_quadratic` |
| M16 | Limitare la dimensione propria di un SVG in `images::decode` (16 384 punti per lato, stesso rapporto) e il risultato di `image_size`. Test `flows_markdown_an_svg_declaring_a_huge_height_keeps_the_view_finite` |
| M17 | Tagliare `alt` (e l'URL del tooltip) come un blocco, già in `parse::image`. Test `flows_markdown_a_huge_alt_text_is_cut_like_a_block` |
| M18 | `self.askpass_dialog.is_none()` nella condizione `keyboard` del grafo. Test `fd_file_in_use_keeps_the_graph_keys` |
| M19 | Le righe del menu in una `ScrollArea::vertical().max_height(...)`. Test `fd_many_tabs_in_a_small_window_menu_switch_close_narrow` |
| M20 | La zona di destra misurata sulle larghezze vere dei pulsanti; le schede primarie si stringono prima. Test `fd_the_settings_gear_is_whole_in_a_narrow_window` |
| M21 | Il corpo dei dialoghi in una `ScrollArea` limitata allo schermo, pulsanti fissi in fondo. Test `fd_long_name_dialogs_at_the_narrowest_window` |
| M22 | Reset di `diff_file_mode`/`diff_blame_active` per ogni gitlink, niente Edit/Blame per un gitlink, errore di `CodeEditor::open` in cache per percorso. Test `e2e_flowc_the_panel_above_a_moved_submodules_diff_has_working_buttons` |
| M23 | All'operazione l'HEAD e le liste dell'anteprima confermata; se è cambiato qualcosa, rifiutare ("changed since: look again"). Test `e2e_flowc_discard_submodule_does_only_what_its_dialog_said` |
| M24 | Niente pulsanti hunk per un gitlink, o instradarli a *Discard Submodule Changes*. Test `e2e_flowc_discard_hunk_of_a_moved_submodule_is_not_said_done` |
| M25 | `command_line_batches`, o `git diff` senza pathspec filtrato in memoria; con la voce *Stage all* della roadmap |
| M26 | Il `Delete` della sidebar solo quando i tasti sono suoi (`state.keys_free`, nessun editor del rebase al centro); con A10 e M28 una sola correzione: l'editor riceve un `keys_free`. Test `adv_delete_in_the_rebase_editor_keeps_the_stashes_picked_earlier`, `adv_delete_in_the_rebase_editor_does_not_ask_to_drop_the_stashes_picked_earlier` |
| M27 | Non usare `with_hidden` per queste risposte: una visita che estrae ogni commit prima di fermarsi (come lo "slop" di git), o per il controllo dei sottomoduli un `rev-list -n1 <commit> --not --remotes` sul solo commit trovato mancante, prima di chiedere. Test `a_commit_under_remote_commits_dated_before_it_is_not_called_unpushed`, `the_pushed_commits_are_the_ones_git_lists_under_remote_commits_dated_before_them`, `ahead_is_what_git_counts_under_remote_commits_dated_before_their_parent` |
| M29 | Misurare il frame vuoto con e senza la barra delle schede, l'input hook dell'animazione e le note degli hook contro `9cf1b61`; la barra misura i testi solo quando cambiano le schede, la larghezza o il font. Numeri prima e dopo nel commit |
| M28 | `handle_keys` esce anche con `egui::Popup::is_any_open`. Test `adv_escape_closes_the_action_list_not_the_rebase_editor`, `adv_delete_with_the_action_list_open_does_not_mark_the_row` |
| B1 | Contare `tip --not <history>`, già calcolato |
| B2 | Se Matteo lo vuole: Undo e Redo riportano anche i ref che il drop ha mosso (voce `ctrlgit-drop` del loro reflog); altrimenti dirlo anche nella barra di stato dell'Undo. Test `undo_of_a_drop_puts_a_stacked_branch_back_too`, `undo_of_a_reset_drop_puts_a_stacked_branch_back_too` |
| B3 | `trash_before_restoring` sui file che differiscono da HEAD |
| B4 | Per `pre-rebase`, rifare con `--no-verify` (`rebase`, `pull --no-verify`); o dirlo nel pulsante |
| B5 | L'impostazione anche in *Submodules & Worktrees*, un link nel dialogo |
| B6 | Percorsi con `"` iniziale già C-quoted per `--stdin-paths`, o esclusi dal confronto (in `kept`). Test `gitview_put_back_a_file_whose_name_starts_with_a_quote` |
| B7 | `before.git_dir.join("modules")` |
| B8 | `GIT_CONFIG_COUNT=1`, `core.fsmonitor=false` nell'ambiente della CLI |
| B9 | Un id fisso per la freccia (`Popup::menu(&arrow).id(...)`), come `popup::context_menu`. Test `flows_shell_hidden_tabs_menu_stays_open_when_the_bar_is_laid_out_again` |
| B10 | Una nota per repository (mappa limitata alle schede aperte, o nel `RepoView`). Test `flowa_each_repository_keeps_its_note_above_the_graph` |
| B11 | Per un `JobFollowUp::Commit` di un'altra scheda, messaggio e nota nel suo `RepoView`. Test `flowa_a_commit_refused_while_another_repository_is_shown_keeps_its_message` |
| B12 | Anteprima della versione cancellata, o occhio grigio con il motivo. Test `flowe_the_eye_of_a_deleted_markdown_files_diff` |
| B13 | Casella di spunta con `markdown_preview_visible()`; riga di origine evidenziata |
| B14 | Con M15. Test `flows_markdown_tags_past_the_cap_do_not_style_the_rest_of_the_document` |
| B15 | Limitare anche a `max_texture_side`, come Mermaid |
| B16 | In `nested_moved` solo le voci `M`. Test `a_deleted_nested_submodule_is_not_called_at_another_commit` |
| B17 | Lo spazio largo quanto "180%" nel font piccolo. Test `fd_status_bar_zoom_percent_fits_its_slot_at_every_font_size` |
| B18 | In un drop non cercare la "nuova versione", o confrontare anche l'oggetto. Test `fd_drop_a_shift_click_range_with_delete` |
| B19 | Togliere `work_inside_submodules` dal conteggio |
| B20 | Aprire direttamente *Discard Submodule Changes…* |
| B21 | Menu e domanda con le voci grigie e il motivo ("no commit yet") |
| B22 | Voci del menu con "…" e menu che scorre |
| B23 | "1 commit" / "2 commits" |
| B24 | Ogni `PushRequest` legato al branch per cui è nata la domanda, con C2 |
| B25 | Togliere solo un lock con data precedente all'uccisione e ferma dopo una breve attesa, o lasciarlo all'offerta dei 30 s |

### Voci della roadmap ricontrollate sul codice nuovo

| Voce | Esito |
| :--- | :--- |
| Discard di una cartella non tracciata con un repository più in profondità (code review del 21/11) | ancora aperta, riprodotta (`discarding_an_untracked_folder_with_a_repository_deeper_inside_says_what_stayed`); *Discard all* ancora senza controllo |
| *Move Submodule* lascia le cartelle create | ancora aperta (`ops/submodule.rs:157-160` invariato) |
| *Push Submodules First* non controlla il livello sotto | ancora aperta, riprodotta (`flows_push_push_submodules_first_checks_the_level_below`) |
| *Stage all* oltre la riga di comando di Windows | ancora aperta, e peggio: anche i discard (M25) |
| `pushed_gitlinks_cli` oltre i 20 000 commit e la riga di comando | ancora aperta; scatta anche in un clone shallow del padre, e l'errore fa partire il push senza controllo (Dedotto su Windows) |
| Scansioni O(modifiche × sottomoduli) a ogni refresh | ancora aperta, non misurata; si aggiunge `submodule_digest`, che scorre tutte le modifiche per ogni sottomodulo |
| `read_submodules` rilegge `.git` e config di ogni sottomodulo | ancora aperta, ma solo quando cambia il digest |
| `collect_uncommitted`: `nested_moved` per un annidato cancellato | ancora aperta, ora riprodotta (B16); un repository non tracciato nel sottomodulo contato come cancellato, ancora aperto |
| `with_nested_work` ignora `status.showUntrackedFiles=no` del sottomodulo | ancora aperta, riprodotta (`a_submodule_hiding_untracked_files_hides_them_in_its_nested_submodules_too`) |
| Il pulsante *Force Push ↑N* con un `pushRemote` o un refspec | ancora aperta, per scelta e senza rischio (resta *Push*, il rifiuto porta a *Replace the Remote Branch* sul fork); M3 è un punto diverso |
| *Create Pull Request* aperta mentre si spengono le pull request | ancora aperta, riprodotta (`flows_shell_create_pull_request_window_closes_when_pull_requests_are_turned_off`): *Create* invia ancora |
| `exercise_window` alla finestra minima | ancora aperta: a 727×545 clicca i controlli della finestra principale |
| Un SVG costruito apposta può ancora chiudere l'app | ancora aperta, non ricontrollata a fondo; l'espansione di `<use>` è limitata da usvg 0.50 (1 000 000 di nodi) |

## 5. Percorsi dell'utente

Cinque revisori hanno usato le finestre invece di leggerle: 68 test e2e su tutta l'app, e la
finestra vera su Xvfb per quello che i test non mostrano (schermate in
`~/.cache/ctrlgit-review/flow<x>/shots/`).

| Percorso | Test | Falliti | Punti |
| :--- | ---: | ---: | :--- |
| A. Hook e operazioni in corso | 13 | 5 | M4, M5, M6, B10, B11 |
| B. Push | 19 | 2 | C2, M3 |
| C. Sottomoduli e annidati | 14 | 3 | M22, M23, M24, B19, B20, B21 (gli ultimi tre registrati da test che passano) |
| D. Finestra e dialoghi | 12 | 7 | A10, M18, M19, M20, M21, B17, B18, B22 |
| E. Markdown | 10 | 7 | M10, M11, M12, M13, M14, B12, B13 |

Tenuti, provati: i pulsanti della nota del pannello e di quella sopra il grafo (con husky 9), drop
di commit non adiacenti rifiutato, ripreso senza hook, annullato e rifatto; *Continue* e *Abort*
dalla barra; *Replace the Remote Branch* chiuso e riaperto, con il remote sparito e tornato, con un
collega che spinge mentre è aperto (il lease rifiuta, nulla è perso); *Integrate and Replace* con
conflitto, abort, skip, annullato durante il push; *Submodule Commits Not Pushed* in tutte le
uscite; lavoro in sottomodulo annidato a due livelli, `ignore` come `git status`, nomi con spazio,
*Sync URL*, repository annidato con spazio e senza remote; animazione d'avvio saltata da un tasto,
da una scorciatoia e da un clic senza effetti sotto; corsie del grafo di lato e ritorno; ogni
pagina di *Settings* a 800×600 con font 12, 16 e 22; intestazione HTML di un README, `<img
width=100000>`, immagini di un altro repository con lo stesso percorso.

## 6. Passata avversaria

Fable 5.2, per ultima, mirata (decisione di Matteo, visto il piano già denso): un solo agente,
circa un'ora, con l'elenco di tutti i punti e fuori dalle aree già sature (*Undo Stash Apply*,
pathspec e cloni dei sottomoduli, navigazione dell'anteprima, nota dell'hook tra le schede,
destinazione del force push, dialoghi stretti). Cercava nel codice che nessuno aveva esercitato
davvero, nelle interazioni tra le funzioni nuove, nello stato nel tempo, nella semantica di egui e
nella tastiera.

Tre punti nuovi riprodotti (M26, M27, M28) e due dedotti (B24, B25); 8 test, 7 falliscono, tutti
rilanciati da chi scrive con lo stesso esito. M26 e M28 sono della stessa famiglia di A10 (due
lettori dello stesso tasto) ma per strade che la correzione ovvia di A10 non copre; M27 è l'unico
punto della review sulla correttezza delle visite in process di gix, letto nel sorgente di
`gix-traverse` 0.64.

Nulla di nuovo in: `status_choice` (si mostra sempre la lettura in process, git da solo solo dopo
un verdetto), *Refresh Git's View* durante un'operazione, `rewritten_here` con rami rinominati,
reflog assente o upstream sparito, `pushed_gitlinks_cli` (ha `--full-history`), le risposte tardive
di *Push Rejected*, *Replace the Remote Branch* e *Submodule Commits Not Pushed* (controllano la
radice), `Ctrl+Z` sotto *Drop Commits*, i nuovi `request_repaint`, gli id per indice. Non provati:
drop e *Integrate and Replace* su commit che toccano gitlink, hook insieme a LFS e al controllo dei
sottomoduli, *Sync URL*.

## 7. I test di questa review

124 test esplorativi, tutti rilanciati da chi scrive con le stesse build dei revisori: 72
falliscono (uno o più per punto), 51 passano (comportamenti tenuti), 1 ignorato (il figlio di
`flows_sec_markdown_image_symlink_to_device_is_refused`).

| File | Test | Falliti |
| :--- | ---: | ---: |
| `crates/ctrlgit-core/tests/flows_submod.rs` | 8 | 8 |
| `crates/ctrlgit-core/tests/flows_push.rs` | 4 | 4 |
| `crates/ctrlgit-core/tests/flows_hooks.rs` | 5 | 4 |
| `crates/ctrlgit-core/tests/flows_gitsem.rs` | 4 | 4 |
| `crates/ctrlgit-core/tests/flows_gitview.rs` | 5 | 3 |
| `crates/ctrlgit-core/tests/flows_sec.rs` | 4 | 3 |
| `e2e_tests/flows_flowa.rs` … `flows_flowe.rs` | 68 | 24 |
| `e2e_tests/flows_hooks.rs`, `flows_gitview.rs`, `flows_gitsem.rs`, `flows_sec.rs` | 6 | 6 |
| `e2e_tests/flows_shell.rs` | 4 | 2 |
| `e2e_tests/flows_markdown.rs` | 8 | 7 |
| `crates/ctrlgit-core/tests/flows_adv.rs` | 3 | 3 |
| `e2e_tests/flows_adv.rs` | 5 | 4 |

`flows_markdown_an_svg_of_nested_use_is_bounded` passa al revisore (0,55 s) e nel rilancio
supera la sua soglia di 1 s solo per il carico della macchina: non è un punto. I test del core
usano `CTRLGIT_REVIEW_SCRATCH` (o la cartella temporanea); quelli e2e si costruivano con
`--cfg flows_<x>` (sezione Metodo). Alla scelta delle fasi (25/11/2026) sono passati in
`docs/reviews/CODE_REVIEW_2026-11-25_tests/` (`core/`, `e2e/`, con un README), fuori dalla
compilazione, e le righe `#[cfg(flows_*)]` sono tolte da `e2e_tests/mod.rs`: ogni fase del piano
copia i test dei suoi punti nella suite vera come test di regressione.

## 8. Finestra vera

Build debug su Xvfb `:110` (rendering software), `CTRLGIT_CONFIG_DIR` di prova, un repository usa
e getta con un commit pushato e poi modificato con amend:

- l'animazione d'avvio gioca a 1280×820 e lascia il repository: corretto;
- il pulsante Push della toolbar è nel colore di avviso (bianco solo sotto il puntatore), il
  tooltip dice che il branch è stato riscritto; il clic apre *Replace the Remote Branch* con la barra
  del titolo su tutta la larghezza, il lease sul commit elencato; *Force Push (with lease)* esegue
  `git push --force-with-lease=refs/heads/main:b6160bc… origin refs/heads/main:refs/heads/main` e il
  remote è aggiornato: corretto;
- a finestra ferma, dopo l'animazione: 0 tick di CPU in 10 s, nessun ridisegno continuo;
- "Arrives: 1 commit(s)" (B23).

I revisori dei percorsi hanno usato la finestra vera per A10, M11, M19, M20, M21, M24, B13 e B22.

## 9. Prestazioni

Benchmark in release su questa macchina, a macchina ferma (dopo tutti i revisori), `9cf1b61`
(sorgenti estratti con `git archive`, cartella target sua) e `78a153f` alternati, tre lanci
ciascuno. Repository generati da `scripts/bench_repos.py` (`compare`, `history`, `conflicts`,
`sparse`, configurazione isolata); l'anteprima Markdown sul `CHANGELOG.md` di `78a153f` per tutti e
due. Mediane: il minimo e il massimo dei tre lanci.

| Misura | `9cf1b61` | `78a153f` | |
| :--- | :--- | :--- | :--- |
| refresh completo / tick idle / status (`bench_workflows`) | 36,0–36,6 / 29,7–30,1 / 19,4–20,0 ms | 36,8–42,4 / 29,7–30,1 / 19,5–19,9 ms | invariati (un lancio a 42,4) |
| status di un checkout sparse (`bench_status`) | 26,5–26,6 ms | 24,3 ms, 0 processi | **−8%** |
| grafo da 30 000 commit: idle / scroll / fino alla fine | 0,95 / 1,12 ms / 514–517 ms | 0,96–1,01 / 1,13–1,15 ms / 508–513 ms | +2% sui frame |
| grafo: freccia in profondità / salti tra 30% e 60% | 0,88–1,03 / 1,43–1,44 ms | 1,04–1,05 / 1,46–1,49 ms | +2–3% |
| grafo: heap alla fine | 41,7 MB | 41,7–41,8 MB | invariato |
| frame senza sidebar / costo della sidebar (`bench_sidebar`) | 0,65 / 0,26–0,29 ms | 0,66–0,72 / 0,27–0,29 ms | **+3–5% il frame**, sidebar invariata |
| Compare, 5 000 file: scroll / salto fino alla diff / tutti i file | 0,68–0,69 / 4,56–4,71 / 1,29–1,30 ms | 0,69–0,70 / 4,43–4,76 / 1,30–1,32 ms | invariati |
| conflitto da 20 000 righe: idle / scroll dei pannelli / scroll dell'output | 2,70–2,76 / 2,72–2,74 / 3,05–3,11 ms | 2,70–2,83 / 2,73–2,85 / 3,12–3,19 ms | +1–4% |
| conflitto: scegli un lato e vai al successivo / Take all | 27,7–28,0 / 21,5–21,9 ms | 27,9–28,3 / 21,8–22,6 ms | +1% |
| lista delle modifiche (piatta): idle / scroll | 0,86–0,87 / 0,97–1,00 ms | 0,88–0,91 / 1,00–1,07 ms | +5–6% |
| diff da 100k righe: idle / scroll (unificata), `Ctrl+F` | 1,10–1,14 / 1,51–1,56 ms, 8,1–8,4 ms | 1,11–1,15 / 1,58–1,63 ms, 8,0–8,5 ms | +3–5% lo scroll |
| memoria alla fine di `bench_workflows` | 33,1–33,3 MB | 33,3–34,3 MB | +1–3% |
| anteprima Markdown del `CHANGELOG.md`: idle / scroll / salto a un titolo | 0,50–0,51 / 0,93 / 1,28–1,30 ms | 0,47–0,49 / 0,75–0,77 / 0,49–0,50 ms | **−4% / −18% / −61%** |

Misure nuove, senza un prima:

| Misura | `78a153f` |
| :--- | :--- |
| barra delle schede da sola: frame vuoto / 3 / 40 / 100 schede (`bench_repo_tab_bar`) | 5 / 16 / 37 / 54 µs |
| tick idle con lo stato dei sottomoduli letto / tra due letture / spento (`bench_submodules`, 6 sottomoduli da 5 000 file) | 30,5 / 30,3 / 30,7 ms, 0 processi git |
| 50 sottomoduli letti per un refresh completo | 2,39 ms (2,21–2,79), 0 processi git |
| `bench_rewritten` (*Force Push ↑N*) | non misurato: serve un repository il cui branch è indietro rispetto all'upstream, e `big-history` non lo è |

Tutti i frame restano sotto il budget di 4 ms. La regola 0 della skill `performance` dice "più
veloce, mai peggio": l'anteprima Markdown e lo status sparse sono più veloci, ma **quasi ogni frame
costa 0,02–0,05 ms in più (+2–5%)**, in modo ripetibile nei tre lanci, anche il frame senza sidebar:
è un costo fisso per frame nuovo (M29). Causa non misurata: la candidata è la barra delle schede
nuova (16 µs con 3 schede contro 5 µs di un frame vuoto, senza un prima con cui confrontarla);
seguono l'input hook dell'animazione d'avvio e le note degli hook.

## 10. Documentazione

Un revisore (Sonnet) ha confrontato `README.md`, `docs/USER_GUIDE.md`, `docs/ARCHITECTURE.md` e
`CHANGELOG.md` con il codice: nessun punto che porti a un'azione sbagliata; comandi della palette,
voci di menu, chiavi `ctrlgit.*` e pagine di *Settings* nominati come nel codice. Ricontrollati da
chi scrive: D4, D9, D10, D12.

| # | Dove | Cosa | Correzione |
| :--- | :--- | :--- | :--- |
| D1 | `docs/ARCHITECTURE.md:48-57` | l'albero di `git/` non ha `inproc_push.rs`, `left_locks.rs`, `submodule_url.rs` | tre righe |
| D2 | `docs/ARCHITECTURE.md:66-98` | l'albero di `ops/` non ha `nested.rs`, `submodule_push.rs` | due righe |
| D3 | `docs/ARCHITECTURE.md:117-192` | l'albero di `app/` non ha `action_check.rs`, `half_done.rs`, `hooks.rs`, `nested_repos.rs`, `push_refusal.rs`, `submodule_push.rs`, `submodules.rs`; `inspector/` non ha `hook_note.rs` | una riga ciascuno, dal loro `//!` |
| D4 | `docs/ARCHITECTURE.md:253` | `without_hooks` "`-c core.hooksPath=` an empty place": è una cartella senza hook (`no_hooks_dir`, `git/exec.rs:975`) | "`-c core.hooksPath=<a folder with no hooks>`" |
| D5 | `docs/USER_GUIDE.md:478`, `CHANGELOG.md:149` | nel menu del ramo la voce è *Force Push branch…* (`branch_menu.rs:1337`) | il nome giusto |
| D6 | `CHANGELOG.md`, `docs/USER_GUIDE.md:540` | l'animazione si salta anche con la rotella, il testo, l'IME e l'incolla (`splash/mod.rs:127-160`) | "any key, click or wheel turn" |
| D7 | `settings/shortcuts.rs`, `README.md:190-244` | mancano `Shift`+rotella sulle corsie del grafo e il salto dell'animazione | due righe in ciascuno |
| D8 | `settings/shortcuts.rs` ("Back to Graph"), `README.md:244` | anche `Alt+←` chiude diff e file (`graph_tab.rs:1174`, `:1241`) | nominarlo |
| D9 | `settings/shortcuts.rs`, `README.md:227` | l'editor del rebase accetta anche `Backspace` (`rebase_editor.rs:629-630`) | "`Delete` / `Backspace`" |
| D10 | `README.md:87-91` | *Never-Automatic Force Push* descrive il vecchio dialogo unico; ora *Replace the Remote Branch* / *Push Rejected* e *Force Push ↑N* | aggiornare o rimandare alla guida, sezione 7 |
| D11 | `README.md:127-186` | l'albero del workspace non ha `placement.rs`, `windows_window.rs`, `splash/` | le righe |
| D12 | `docs/USER_GUIDE.md:49`, `:721` | "*Settings → Integrations*": la pagina è *Cloud & Forge Integrations* | il nome intero |
| D13 | `docs/reviews/README.md` | la riga di `REVISIONE_VISTA_GIT_2026-11-20.md` la dice aperta con la fase 5 da fare; è conclusa dal 21/11 | la riga aggiornata |
| D14 | `docs/ROADMAP.md`, *Client fsmonitor in process* | la scelta sulla lettura in process ("due volte più lenta di `git status`") è rimandata alla fase 7 di quella revisione, chiusa senza passata | una voce aperta nella roadmap |

## 11. Cosa non si è potuto controllare

- **Windows e macOS a run time**: tutto è provato su Linux; clippy passa per i tre target. I punti
  che dipendono da Windows sono nella sezione 13.
- **La macchina con l'antivirus aziendale**: le righe di comando lunghe (M25) e i costi per
  processo sono ragionati, non misurati lì.
- **Account e servizi veri**: i remote sono `file://`; nessun server vero di GitHub, GitLab,
  Bitbucket o Azure.
- **Una GPU vera**: M16 in release (rettangoli NaN) è dedotto.
- **Non provato**: annullare un `submodule update` mentre gira; `GIT_ASK_YESNO` e *File in Use*
  (solo Git for Windows); un push interrotto dalla rete su HTTP o SSH; `Am` con "No changes";
  le quattro varianti dell'animazione una per una (due viste); il drop del commit radice su una
  storia enorme (legge tutta la storia, non misurato); un remote con `pushurl` diverso dall'URL
  (un possibile ciclo di "stale info", Dedotto); un sottomodulo non estratto con la cartella in
  `.git/modules` (git lo controlla prima del push, CtrlGit lo salta, Dedotto).

## 12. Piano di correzione

Una fase, un commit. I test esplorativi del punto diventano i test di regressione della fase; ogni
fase ha la sua contro-revisione. Nessuna correzione prima della risposta di Matteo.

| Fase | Punti | Cosa | Stato |
| :--- | :--- | :--- | :--- |
| 1 | C1, C3, A1, B7 | **Sicurezza e clone dei sottomoduli** (scelta da Matteo il 25/11): il repository annidato passa dal controllo di fiducia prima di ogni lettura di stato; la cartella del clone di un sottomodulo presa da git (worktree collegati compresi), nomi con radice o unità rifiutati, nessuna cancellazione fuori dalla cartella dei moduli; i lock dei sottomoduli dal `git_dir` del worktree | fatta: il pannello dell'annidato passa da `NestedTrust::commands_of` (su un thread, esito in cache per la sua `git_dir`, mai quello del padre) e conta solo ciò che una lettura esegue (filtri, `core.fsmonitor`, `post-index-change`, anche in un `core.hooksPath`; gli altri hook no, scelta di Matteo); se esegue qualcosa mostra HEAD/branch/remote, nomina i comandi e offre *Open Repository*; *Add as Submodule…* e *Stage as Embedded* lo lasciano fuori; `commands_run_by` legge la config con `--git-dir` esplicito (git non risale al padre né salta una `.git` di un altro utente) e tratta come non letta una `.git` che git salta (estensione sconosciuta); un worktree collegato ha una `trust_key` sua quando lui o il principale hanno un `config.worktree`; gli hook da config (`hook.<nome>.command`, git ≥ 2.54) sono contati e "non esegue nulla" si tiene per `git_dir` (all'apertura e per gli annidati); contano anche le estensioni LFS e `post-index-change.exe`. `submodule_clone_dir`: `modules/<nome>` della `git_dir` del worktree, nomi non semplici e link rifiutati prima del `deinit`, il dialogo nomina la cartella. Lock da `git_dir/modules`. Test: `a_nested_repository_runs_none_of_its_commands_until_trusted`, `an_untrusted_nested_repository_that_runs_commands_is_not_embedded`, `a_nested_worktree_of_the_repository_opened_is_checked_on_its_own`, `a_nested_repository_with_hooks_a_read_never_runs_is_read_and_staged`, `a_repository_whose_settings_git_skips_is_not_said_to_run_nothing`, `deleting_a_submodules_clone_never_deletes_outside_its_modules_folder`, `a_submodule_named_with_a_root_or_a_drive_has_its_clone_refused`, `deleting_a_submodule_with_its_clone_in_a_worktree_keeps_the_main_checkouts_clone`, `a_submodule_update_stopped_in_a_linked_worktree_removes_the_worktrees_locks_only`, `a_worktree_with_settings_of_its_own_is_trusted_on_its_own`, `ops::nested::tests::only_what_a_status_read_runs_counts`, e2e `e2e_a_nested_worktree_with_settings_of_its_own_asks_before_it_opens`, `e2e_selecting_a_nested_repository_runs_none_of_its_commands` e `e2e_a_nested_repository_with_hooks_only_is_read_and_staged_as_before` (quelli dei punti della review e delle contro-revisioni sono rossi sul comportamento di prima, verificato rimettendolo; `a_nested_repository_with_hooks_a_read_never_runs_is_read_and_staged`, `e2e_a_nested_repository_with_hooks_only_is_read_and_staged_as_before` e `only_what_a_status_read_runs_counts` fissano la scelta di Matteo). Suite `--workspace` su omarchy: 2148 passati, 0 falliti, 24 ignorati (in suite precedenti sotto carico `e2e_conflicts_go_to_the_ai_only_after_confirming_and_come_back_as_a_proposal` e `e2e_settings_say_when_the_keychain_cannot_keep_a_token` sono falliti per tempi: verdi da soli, il primo 8/8 sotto carico come `847cd23`); fmt e clippy Linux, macOS e Windows puliti; quattro contro-revisioni. Aperti: *Add Submodule…* generico scritto a mano sul percorso di un annidato (in `prompt_modal.rs`, file della fase 2: fase 8); sezione `submodule.<nome>` di un sottomodulo mai clonato non più ripulibile senza clone; `submodule.<nome>.gitdir` (git ≥ 2.52) non seguito (il clone resta, il dialogo dice "no clone"); gli `includeIf "onbranch:…"`/`gitdir:` del config comune sono coperti dalla fiducia del repository anche quando la domanda non li elencava (altro worktree o branch: la direttiva sta nel file fidato); *Retry without hooks* (`core.hooksPath` vuoto) non salta gli hook da config (`hook.<nome>.command`): fase 5; un `hook.<nome>.event` locale che attiva un `hook.<nome>.command` della config globale dell'utente non è contato (il comando è dell'utente; minore); per un annidato un hook da config conta qualunque sia il suo evento (prudente, a differenza dei file di hook); `--git-dir` su Windows da provare in W1; W1 su Windows |
| 2 | C2, M3, M1, M2, M27, B1, B24 | **Push** (scelta da Matteo il 25/11): *Force Push…* e il *Pull* dei dialoghi agiscono solo sul branch che nominano; la conferma nomina la destinazione vera; *Integrate and Replace* tiene i pick vuoti; i commit del collega riscritti sotto di lui riconosciuti; letture in process che non sbagliano con date fuori ordine; il conteggio del rifiuto | fatta (26/11): `ops::push_checked_out` (controllo del branch estratto e refspec esplicito `refs/heads/<b>:<ref remoto>` dove va il `git push` di git, anche nel fork con `simple`), il *Pull* dei due dialoghi con `push_refusal::pull_into`, la domanda dei sottomoduli legata al branch su cui è nata (B24), la conferma da `ops::push_destination` letta su un thread (M3); *Integrate* con `-x --allow-empty --keep-redundant-commits`, e un suo pick risolto in nulla tenuto vuoto al *Continue* (`ctrlgit-integrate` nella cartella `.git`); `reapplied` per ogni commit non (avuto e mio), mai per patch id di un commit vuoto; `git/inproc_walk.rs`, porting di `limit_list` di git (SLOP compreso) al posto di `with_hidden` nei cinque punti (anche `range_commits`), e ↑/↓ come `%(upstream:track)` (`tip...upstream` nascosto dalle merge base); B1 conta `tip --not <reflog>`. Test che falliscono su `847cd23` e passano: `inproc_clock_skew.rs` (3), in `test_push_ops.rs` `integrate_and_replace_keeps_a_colleagues_empty_commit`, `…_keeps_a_change_the_amend_already_made`, `a_colleagues_commit_rewritten_by_a_reword_below_it_is_a_rewrite`, `force_with_lease_counts_only_the_commits_the_branch_never_had`, `a_pick_of_integrate_resolved_to_nothing_is_kept_empty_when_continued`, e2e `e2e_a_force_push_or_pull_asked_for_a_branch_never_acts_on_one_checked_out_since`, `e2e_the_submodule_question_pushes_only_the_branch_it_asked_about`, `e2e_a_forks_force_push_confirmation_names_the_fork_it_replaces`; guardie nuove (passano su entrambe): il commit del collega tolto con un reset, il commit vuoto del collega tolto, il cherry-pick a mano risolto in nulla, `a_force_push_of_a_named_branch_pushes_it_where_git_does_and_only_while_checked_out`; test di proprietà `the_commits_and_their_order_are_git_revlists_whatever_the_dates` (storie casuali con date fuori ordine, con e senza commit-graph, anche ↑/↓). `e2e_integrate_and_replace_stopped_on_an_empty_pick_says_to_skip_it` diventa `…_keeps_a_pick_whose_change_is_already_there`. Benchmark (release, tre lanci alternati, prima → dopo): refresh completo di `big-history` 36,5–38,2 → 36,3–38,5 ms, tick 30,0–30,5 → 29,9–30,4 ms; con un upstream 5 000 commit indietro 77–87 → 79–85 ms, tick 70–78 → 68–70 ms; conteggi del refresh (`bench_rewritten`, 5 000 avanti) 10,8–11,8 → 9,3–9,4 ms; `rewritten_here` dopo un amend 136–138 → 156–160 µs (+22 µs: i cinque commit in più dello SLOP di git, il prezzo dell'esattezza); sul kernel (contro-revisione) la visita nuova è più veloce di quella di gix (4,3 contro 5,0 s; 478 contro 575 s senza commit-graph). Suite `--workspace` su Linux 2149 passati, 0 falliti, 24 ignorati; clippy Linux, Windows e macOS puliti. Contro-revisione: 4 punti da correggere (↑/↓ diverso da `%(upstream:track)`, commit vuoto del collega preso per re-applicato, nessun refspec nel fork con `simple`, pick risolto in nulla) e 7 note, tutti corretti; su decisione di Matteo (26/11) ogni rifiuto per un branch non più estratto dice "Nothing was pushed: '<b>' is no longer checked out. Check it out and push again." (il *Pull* "Nothing was pulled: … pull again.") |
| 3 | A2, A3, A4, M23, B16, M25 | **Lavoro perso nei sottomoduli (core)**: `:(literal)` in ogni comando sui sottomoduli; non tracciati contati qualunque sia `showUntrackedFiles`; `clean` solo dei file elencati; il discard fa solo ciò che il dialogo ha mostrato; righe di comando a lotti | fatta (26/11): `:(literal)` in `deinit_submodule`, `update_submodules` (ora con `--`), `update_submodule_from_remote`, il `submodule update --checkout` del discard e di `put_back_discarded_submodules`, `deinit -f` e `rm -f` di *Delete* (il resto di `ops/` era già letterale; `set-url`, `set-branch`, `mv` prendono percorsi, non pathspec); `collect_uncommitted` aggiunge, quando `status.showUntrackedFiles` li nasconde, i non tracciati di `ls-files --others --exclude-standard` (solo all'apertura del dialogo e all'operazione; `put_back` non la fa); `discard_submodule_changes(root, path, shown, remove_untracked)`: il job porta l'anteprima mostrata, la rilettura deve dire lo stesso (HEAD, commit di destinazione, branch, commit su nessun branch, file cambiati, annidati spostati, non tracciati se da cancellare), altrimenti `Refused` "Nothing was discarded: submodule '…' has changed since its confirmation was read. Open Discard Submodule Changes again…" (rifiuto, non riapertura del dialogo: scelta di Matteo, 26/11); il discard per ogni repository (sottomodulo e annidati) pulisce solo i non tracciati elencati (`ops::discard_changes_in`, `ops::untracked_pathspecs`: una cartella che git elenca intera va come una sola voce, a `clean` e al Cestino, solo se tutto ciò che git vi trova è elencato e non contiene `.git`), poi le cartelle rimaste vuote; i file che l'indice aggiunge (anche `-N` e `-f`) se ne vanno col discard; nomi non UTF-8 rifiutati prima di toccare qualcosa; `nested_moved` solo per le voci `M`; `changed_submodules` e l'update di `put_back` in `command_line_batches`. Test che falliscono col comportamento di `a8da834` (rimesso a mano con la firma nuova) e passano: in `submodule_management.rs` `deleting_a_submodule_named_with_brackets_leaves_the_one_its_pattern_matches`, `discarding_a_submodule_named_with_brackets_leaves_the_one_its_pattern_matches`, `deleting_a_submodule_counts_the_untracked_files_its_own_setting_hides`, `discarding_untracked_files_deletes_only_the_ones_listed` (adattato: con A3 corretto `notes.txt` è elencato; il test controlla che si cancelli esattamente ciò che è elencato, più un file aggiunto all'indice), `a_discard_refuses_what_its_confirmation_did_not_show`, `a_deleted_nested_submodule_is_not_called_at_another_commit`; in `ops/tests.rs` `a_discard_puts_many_submodules_back_in_commands_that_fit_on_a_command_line` (M25: limite iniettabile per thread, `TEST_COMMAND_LINE_BUDGET`, comandi contati con `git::exec::record_commands` e non col log globale di 120 righe); e2e `e2e_discard_submodule_does_only_what_its_dialog_said`. Guardie nuove sul meccanismo: `a_discard_deletes_the_untracked_files_named_and_no_other`, `untracked_files_of_a_whole_untracked_folder_go_as_the_folder`. Suite `--workspace` su omarchy, con le fasi 4–6 che compilavano in parallelo: sul codice finale 2173 passati, 2 falliti, 24 ignorati (carico 13–19); falliti `e2e_what_may_be_a_secret_goes_to_the_ai_only_once_agreed_to` (verde da solo) e `e2e_settings_say_when_the_keychain_cannot_keep_a_token` (timeout di 30 s sul portachiavi finto, rosso anche da solo a carico 17,5; verde nella suite del secondo giro, 2175 passati e 0 falliti a carico ~14, codice che il punto non tocca); ai giri precedenti anche `e2e_conflicts_go_to_the_ai_only_after_confirming_and_come_back_as_a_proposal` (verde da solo): sono i test dei tempi già noti alla fase 1. fmt e clippy Linux, macOS e Windows puliti. Nessun percorso caldo toccato (refresh e frame invariati; le letture nuove solo all'apertura dei dialoghi e all'operazione). Contro-revisione in tre passate: 5 punti da correggere al primo giro (cartelle vuote sorelle rimaste, file aggiunti all'indice rimasti non tracciati, test dei lotti fragile sul log globale, un `clean` e un elemento del Cestino per file con migliaia di non tracciati, `ls-files` inutile in `put_back`), 3 al secondo (cartella presa intera con una `.git` non valida dentro, file `-N` e `-f`), 1 al terzo (file aggiunto poi sostituito da una cartella): tutti corretti e coperti dai test sopra. Aperti: un sottomodulo con `]` nel nome (`lib[1]`) cancellato lascia la sua sezione in `.gitmodules` e le chiavi in `.git/config` (`git config --remove-section` di git fallisce con `]`; aggirabile chiave per chiave con `--unset-all`); un annidato cancellato torna come cartella vuota non inizializzata (come fa git); un annidato aggiunto all'indice del sottomodulo resta come repository non tracciato; un repository non tracciato dentro il sottomodulo è contato tra i non tracciati ma `clean` lo tiene (già prima); *Stage all* oltre la riga di comando (voce della roadmap) non toccato; W3 su Windows |
| 4 | A5, A6, B3 | ***Undo Stash Apply***: tiene ciò che è cambiato dopo l'apply e lo nomina, `--no-recurse-submodules`, Cestino | fatta (26/11): il record dell'apply (versione `ctrlgit-stash-applied 2`) tiene per ogni file non in conflitto la voce dell'indice e l'impronta del working tree (`file_states`: `ls-files -s` a lotti e un solo `hash-object --no-filters --stdin-paths` per tutti, nomi C-quotati come li scrive git, bit eseguibile, link, cartelle); `stash_apply_undo_plan`, letto su un thread prima della domanda, divide i file in *Back as in HEAD*, *Removed*, *Left as untracked files* (non in HEAD e non più dello stash, p. es. la propria versione di un `DU`) e *Kept as they are* (cambiati o messi in stage dopo l'apply, lasciati intatti); la conferma li elenca (liste virtualizzate) e dice "perso" solo se un conflitto torna davvero indietro; il job (`undo_stash_apply_asked`) rifiuta se ora se ne andrebbe un file che la domanda non nominava. A6: `restore --no-recurse-submodules --source=HEAD --staged --worktree` (scelta di Matteo: il gitlink torna solo nell'indice, il sottomodulo non si tocca, com'era prima dell'apply). B3: `trash_before_restoring` prima di git. Record di una versione precedente: non letto, undo non offerto (scelta di Matteo). Rifiutato se un file da riportare è ora una cartella o se un suo percorso passa per un file (salvo che sia tutto dello stash e se ne vada comunque). Test che falliscono su `a8da834` e passano (verificato rimettendo il codice): `undo_stash_apply_keeps_work_done_after_the_apply`, `undo_stash_apply_keeps_work_staged_after_the_apply`, `undo_stash_apply_keeps_the_work_inside_a_submodule_with_submodule_recurse`, `undo_stash_apply_bins_what_it_takes_back` (`discard_to_trash.rs`), `a_stash_apply_remembered_by_an_earlier_version_is_not_offered`; nuovi: `undo_stash_apply_takes_back_the_files_untouched_since`, `undo_stash_apply_asked_is_refused_when_more_would_go_than_was_said`, `undo_stash_apply_leaves_a_conflict_on_a_file_head_deleted_untracked`, `undo_stash_apply_removes_a_link_it_added_untouched_since`, `undo_stash_apply_is_refused_over_a_folder_where_its_file_was`, `undo_stash_apply_never_deletes_a_kept_file_where_a_folder_of_head_was`, `undo_stash_apply_puts_back_a_file_the_stash_replaced_with_a_folder`, e2e `e2e_undo_stash_apply_names_and_keeps_the_files_changed_since`; guardia `undo_stash_apply_keeps_an_added_file_changed_since` (passa su entrambe). Misure (apply in conflitto, debug, mediane di 7, carico 6–10): 500 file 55,8–58,0 → 59,2–60,7 ms (+2 processi); 2 000 percorsi (il limite) 264,5–267,1 → 299,8 ms (+5 processi: 4 `ls-files` + 1 `hash-object`); 5 000 file invariato (nessun record). Suite `--workspace` su omarchy 2179 passati, 0 falliti, 24 ignorati; fmt e clippy Linux, Windows e macOS puliti. Due contro-revisioni: la prima 3 punti (testo "perso" con nulla che torna, file lasciati non tracciati detti "cambiati dopo l'apply", un conflitto sostituito da una cartella cancellata senza Cestino, già prima) e 7 note (liste non virtualizzate, conteggio del record senza limite, ecc.), corretti; la seconda 2 punti (un file tenuto cancellato dove lo stash o l'utente avevano sostituito una cartella di HEAD con un file), corretti, e confermate le correzioni della prima. Aperti: un file aggiunto dallo stash e cancellato dopo l'apply resta tenuto e in stage (`AD`, nominato); una cartella vuota lasciata dallo stash resta; il messaggio di un Cestino che rifiuta dice "Restore stopped…"; W1 su Windows (letture dei file con l'antivirus) |
| 5 | A7, M4, M5, M6, M7, B4, B10, B11, B2 | **Hook e operazioni in corso**: retry solo sul branch rifiutato; la nota dell'hook che sopravvive al cambio di scheda e al *Dismiss*; un annullamento non è un hook; drop rifiutato prima della domanda con file in conflitto; `--no-verify` dove basta; una nota per repository; il messaggio di un commit rifiutato in un'altra scheda; Undo/Redo dei rami impilati di un drop | fatta (26/11): A7 — `Retryable::ran_on` (`FailedOn`): HEAD letto sul thread dell'azione all'inizio e al rifiuto (dopo il checkout di un branch trascinato su un altro), il retry gira solo lì (`still_where_it_failed`: "Nothing was rebased: '<b>' is no longer checked out. Check it out and rebase again.", o che il branch si è mosso, anche mentre l'hook girava) e la nota sparisce al primo refresh che vede HEAD altrove (`settle_hook_notes`, anche su un refresh *Unchanged*), nessuna lettura per frame; `ops::checked_out` legge il branch come il refresh (mai `heads/x`). B4 (testo scelto da Matteo il 26/11) — **Retry without pre-rebase** per rebase, drop e rebase interattivo (`git rebase --no-verify`, `exec::without_pre_rebase`, solo su un `rebase` che parte), **Retry without any hooks** per il pull (`git pull --rebase --no-verify` esegue comunque `pre-rebase`, provato con git 2.56) e il reword dell'ultimo commit, tooltip che dicono cosa salta; punto aperto della fase 1: ogni spegnimento totale aggiunge `hook.<evento>.enabled=false` per ogni evento (`exec::no_hooks_config`, anche nei continue di `ops/operation.rs`), che spegne gli hook da config (`hook.<nome>.command`) che `core.hooksPath` lasciava girare. M4, M5, B10, B11 — `hook_stop`, `hook_note_dismissed`, `commit_error`, `commit_hook_stop`, `commit_hook_unread` e la nota sopra il grafo stanno nel `RepoView` della scheda; *Dismiss* nasconde solo la nota; un commit rifiutato in una scheda non mostrata tiene messaggio e nota nella sua (l'hook nominato al ritorno con gli hook del refresh; niente per una scheda chiusa); la fine di un'azione con hook toglie la nota della sua scheda anche se non mostrata. M6 — un job annullato non è mai dell'hook (`hook_stop` su `is_cancelled`, e il ciclo dei job). M7 — `drop_plan` rifiuta con file in conflitto (letti in process) prima della domanda; palette `DropSelectedCommits if has_conflicts`. B2 (scelta di Matteo, 26/11: Undo/Redo li riportano) — `ops/undo.rs` `branches_moved_along`: candidati `for-each-ref --contains <merge base> --merged <punta>`, soggetto di reflog esatto (`ctrlgit-drop`, `rewritten during rebase` di git, `ctrlgit-undo/redo reset keep`), voce entro 60 s da quella del ramo estratto, ancora lì, posizione di prima nella storia vecchia, non estratto altrove; `update-ref` con il valore vecchio, uno non spostabile detto nel messaggio senza far fallire l'Undo; `GIT_SEMANTICS_AUDIT.md` 49 (c) e (f) aggiornati. Test che falliscono su `a8da834` e passano (verificato rimettendo il codice di prima; per i due e2e di B4 il codice di prima ha solo un'etichetta diversa, il comportamento è provato dal test core): core `a_drop_is_refused_before_the_question_while_files_are_in_conflict`, `undo_of_a_drop_puts_a_stacked_branch_back_too`, `undo_of_a_reset_drop_puts_a_stacked_branch_back_too`, `a_retry_without_pre_rebase_runs_every_other_hook_as_git_rebase_no_verify`, `every_hook_off_includes_the_hooks_set_in_the_settings`; e2e `e2e_the_hook_stop_survives_a_tab_switch`, `e2e_dismissing_the_panels_hook_note_does_not_turn_it_into_resolved_conflicts`, `e2e_a_commit_cancelled_while_its_hook_runs_is_not_put_on_the_hook`, `e2e_a_commit_refused_while_another_repository_is_shown_keeps_its_message`, `e2e_each_repository_keeps_its_note_above_the_graph`, `e2e_a_rebase_retry_never_rebases_a_branch_checked_out_since`, `e2e_a_rebase_retry_never_rebases_a_branch_moved_since`, `e2e_a_retry_without_pre_rebase_runs_the_other_hooks`, `e2e_a_pull_refused_by_pre_rebase_is_retried_with_every_hook_off`, `e2e_drop_is_not_offered_while_a_stash_apply_left_conflicts`; dalla contro-revisione (rossi sulla prima versione della fase, verificato per B2 rimettendo il filtro): `undo_and_redo_of_a_drop_move_back_only_what_it_moved`, `undo_of_a_drop_says_a_stacked_branch_it_could_not_move_back`, `undo_of_a_drop_leaves_a_branch_it_did_not_move_or_moved_since`, e2e `e2e_a_retry_note_stays_for_a_branch_named_like_a_tag`, `e2e_a_checkout_while_the_hook_runs_leaves_nothing_to_retry`. I test esistenti cliccano le etichette nuove. Suite `--workspace` su omarchy (carico 9–16, altre tre fasi in parallelo): 2185 passati, 0 falliti, 24 ignorati; fmt e clippy Linux, macOS e Windows puliti. Contro-revisione (subagente): 1 da correggere (Undo di B2 riportava un ramo che era estratto durante un drop precedente, o impilato in un drop di un altro ramo), 3 da sistemare (checkout durante un `pre-rebase` lento, branch omonimo di un tag, nota non tolta nel ciclo delle azioni asincrone per una scheda non mostrata), 5 note (Undo che falliva dopo aver spostato HEAD, rami senza reflog, scheda chiusa, M7 con un processo git, git 2.54–2.55): tutte corrette o documentate. Aperti: `hook.<evento>.enabled` verificato solo con git 2.56 (con 2.54–2.55 gli hook da config potrebbero restare accesi; le chiavi sconosciute sono innocue); un rifiuto di `pre-rebase` arrivato mentre è mostrata un'altra scheda resta solo nella barra di stato (nessuna nota al ritorno); un ramo impilato senza reflog (`core.logAllRefUpdates=false`) non torna con l'Undo (detto nella guida); W su Windows (sezione 13) per la nota per scheda e `--no-verify` |
| 6 | A8, A9, M8, M9, B6, B8, B25 | **Operazioni lasciate a metà e patch**: *Put Back* e *Finish* con l'autostash; *Apply Patch* che dice il vero sul 3-way e sullo stage; export accanto a repository annidati; nomi con `"`; le CLI dei servizi senza monitor | fatta (26/11): A8 — con l'autostash `HalfDone::written` conta anche i percorsi elencati prima (non gli annidati né i sottomoduli, che `stash -u` non prende); *Put Back* rimette i file e fa il pop dell'autostash, *Finish* rimette, fa il checkout e poi il pop, trovato per messaggio e preso per id (`ops::autostash_id`, `ops::pop_autostash_id`: mai un altro stash con lo stesso nome, mai un pop sopra file già in conflitto, i non tracciati rimasti nello stash detti come tali solo se i tracciati sono davvero applicati); pop senza domanda (scelta di Matteo); i messaggi dicono cosa è successo. A9 — "applicata con conflitti" solo con voci non risolte nuove sui percorsi della patch (`ls-files -u` prima e dopo, solo dopo un errore; `--numstat -z` letto per i primi due tab), niente "Git error:". M9 — il 3-way con lo stage spento dice che ha messo in stage, anche nel controllo. M8 — `:(exclude,literal)` per ogni repository annidato nell'`add -N`, nominati nel dialogo; con solo annidati non tracciati lo dice. B6 — nomi con `"` iniziale C-quoted per `--stdin-paths`; nomi con `\n`/`\r` mai confrontati (tenuti e nominati). B8 — `core.fsmonitor=false` in `GIT_CONFIG_*` per `gh`/`glab`/`az` (`askpass::add_config_entry`, l'unico punto che le scrive, anche per l'helper delle credenziali). B25 — su Unix dopo un `SIGKILL` nessun lock tolto, resta all'offerta dei 30 s (scelta di Matteo, invece del controllo dell'età). Test che falliscono su `a8da834` e passano: e2e `e2e_put_back_after_a_cancelled_autostash_checkout_brings_the_users_changes_back`, `e2e_finish_after_a_cancelled_autostash_checkout_brings_the_users_changes`; `patch_files.rs` `a_patch_the_3_way_merge_refuses_on_one_file_applies_nothing_and_says_so`, `the_3_way_fallback_with_stage_off_stages_and_says_so`, `a_nested_repository_is_left_out_of_the_working_tree_patch`, `a_3_way_merge_that_leaves_conflicts_is_applied_and_says_so` (niente "Git error:"); `cancelled_checkout.rs` `put_back_half_done_puts_back_a_file_whose_name_starts_with_a_quote`; `forge_cli_environment.rs` `the_pull_request_checkout_of_a_cli_runs_git_without_the_file_system_monitor`; `left_locks::tests::a_lock_found_after_a_sigkill_is_left_on_unix`. Dalla contro-revisione (rossi sulla prima versione della correzione): `the_autostash_of_a_cancelled_checkout_is_popped_by_its_id_and_never_onto_conflicts`, `an_autostash_whose_untracked_file_is_in_the_way_says_what_it_applied`, `put_back_half_done_keeps_a_file_whose_name_ends_with_a_carriage_return`, `a_3_way_conflict_on_a_name_with_a_tab_is_applied_and_says_so`, `a_patch_on_a_file_already_in_conflict_is_not_said_applied`, e il caso annidato/sottomodulo in `a_cancelled_autostash_or_stash_says_where_the_changes_are`. Suite `--workspace` su omarchy: 2178 passati, 0 falliti, 24 ignorati (in una suite precedente, sotto carico 14–22, `e2e_conflicts_go_to_the_ai_only_after_confirming_and_come_back_as_a_proposal` e `e2e_what_may_be_a_secret_goes_to_the_ai_only_once_agreed_to` sono falliti per tempi, verdi da soli); fmt e clippy Linux, Windows e macOS puliti. Contro-revisione: 5 punti confermati (pop dell'autostash sopra i conflitti di un secondo autostash detto "conflitti", tab nel nome, conflitti preesistenti presi per applicati, annidati e sottomoduli contati come scritti, nome con CR) e uno al ricontrollo (non tracciati detti "tracciati applicati" quando git non ha applicato nulla), tutti corretti. Aperti: `autostash_id` prende uno stash più vecchio con lo stesso messaggio se quello giusto è stato tolto a mano; nomi non UTF-8 di annidati non esclusi; in *Finish* due note possono nominare due stash con lo stesso nome; `e2e_settings_say_when_the_keychain_cannot_keep_a_token` instabile anche su `a8da834` (1 su 5 da solo, sotto carico); W5 su Windows |
| 7 | A10, M26, M28, M18, M19, M20, M21, M29, B9, B17, B18, B22, B23 | **Dialoghi, tastiera e finestra stretta**: i tasti dell'editor del rebase, della sidebar e del grafo fermi dietro un dialogo, un popup o un'altra vista; Esc consumato; menu delle schede che scorre e resta aperto, il costo per frame della barra delle schede; ingranaggio intero; dialoghi più alti dello schermo che scorrono; zoom nella barra di stato; selezione dopo un drop; menu del ramo stretto | fatta (26/11): A10/M26/M28 — un solo `dialog_on_top`/`something_on_top` (ora con l'askpass, quindi anche *File in Use*) al posto delle quattro copie della condizione; l'editor del rebase riceve `keys_free` (nessun dialogo, palette, finestra o popup, la lista delle azioni compresa); il `Delete` della sidebar solo con `keys_free`, falso mentre l'editor del rebase è al centro della scheda Grafo; la catena di Esc di `handle_shortcuts` consuma Esc quando chiude palette, finestra sparse, clone, un dialogo o Settings, e quando chiude la console o le scelte della sidebar con l'editor del rebase aperto (trovato dalla contro-revisione); *Leave This Repository?* consuma il suo Esc. M18 — `keyboard` del grafo = `!dialog_on_top()`. M19/B9 — menu delle schede nascoste con id fisso, righe virtualizzate in una `ScrollArea` alta fino al fondo della finestra, riaperto dall'alto (`popup::from_the_top_when_opened`), un clic sulla barra di scorrimento non lo chiude. M20 — zona destra della barra in alto larga quanto disegnata al frame prima (`top_bar_right_w`), le schede primarie cedono il posto per prime. M21 — `prompt_modal::dialog_body` (corpo in una `ScrollArea` alta quanto la finestra meno barra del titolo e pulsanti, riaperta dall'alto) in *Conflict Preview*, *Delete Remote Branch*, *Delete Remote Tag*; *Push To*, *Pull From*, *Remove Remote* entravano già; `exercise_window` alla finestra minima non toccato. B17 — spazio dello zoom largo quanto "180%" nel font piccolo, e etichette corte (*Console*) quando le piene e lo zoom non entrano nel 55% della barra (nella finestra vera a 800 px e font 22 il − spariva). B18 — `replacements`: un commit nuovo con l'oggetto di un altro commit sparito è la nuova versione di quello. B22 — `popup::window_sized_context_menu` per i menu dei rami (grafo e sidebar): voci troncate con "…", larghezza e altezza della finestra, il menu sale intero e scorre. B23 — "1 commit" / "2 commits" (anche *Leaves 'x' (2 commits)*). M29 — misurato in release su `big-history` (`bench_sidebar` con marcatori per parte, temporanei), `9cf1b61` e `4e23338` alternati a macchina quieta (carico 3,3–3,8): frame senza sidebar 0,65–0,66 contro 0,67–0,68 ms; grafo, inspector, toolbar e banner, sidebar uguali entro 1–2 µs; barra di stato +7,5 µs (lo zoom spostato lì da `0911f61`, 5,6 µs) e barra in alto −3,5 µs: netto +3–4 µs a frame, non il +2–5% della sezione 9 (lì a macchina meno ferma); la barra delle schede non è disegnata con un solo repository, l'input hook dell'animazione e le note degli hook costano ~0 senza animazione e senza nota. Togliere lo zoom dalla barra di stato sarebbe un cambiamento visibile: non fatto. La barra delle schede ora misura nomi e larghezze solo quando cambiano schede, nomi, font o scala (`TabBarMeasures`): `bench_repo_tab_bar` 3/40/100 schede 15/34/50 → 15/25/28 µs (`9cf1b61`, barra vecchia: 22/155/355 µs); frame intero dopo la fase uguale a `4e23338`. Test che falliscono su `4e23338` e passano (verificato in un worktree a `4e23338` con i soli test): `fd_stay_with_escape_keeps_the_rebase_editor`, `adv_delete_in_the_rebase_editor_does_not_ask_to_drop_the_stashes_picked_earlier`, `adv_delete_in_the_rebase_editor_keeps_the_stashes_picked_earlier`, `adv_escape_closes_the_action_list_not_the_rebase_editor`, `adv_delete_with_the_action_list_open_does_not_mark_the_row`, `fd_drop_a_shift_click_range_with_delete` (rewrite), `fd_file_in_use_keeps_the_graph_keys` (graph), `fd_many_tabs_in_a_small_window_menu_switch_close_narrow`, `flows_shell_hidden_tabs_menu_stays_open_when_the_bar_is_laid_out_again` (repos), `fd_long_name_dialogs_at_the_narrowest_window`, `fd_the_settings_gear_is_whole_in_a_narrow_window`, `fd_status_bar_zoom_percent_fits_its_slot_at_every_font_size` (layout, anche a 800 px), `e2e_the_menu_of_a_long_named_branch_fits_the_narrowest_window` (branches, B22), l'asserzione B23 in `e2e_a_push_refused_after_a_rewrite_offers_to_replace_the_remote_branch`, `a_drop_of_commits_made_in_the_same_second_selects_the_row_in_their_place` (refresh); nuovi dopo la contro-revisione: `e2e_escape_closes_the_console_not_the_rebase_editor_under_it`, `the_widest_percentage_is_the_largest_zoom`. Finestra vera (Xvfb, 800×600, font 16 e 22, prima/dopo) in `~/.cache/ctrlgit-review/fase7/gui/shots/`. Contro-revisione (subagente): corretti la sidebar senza tasti su Compare/Reflog con un piano aperto, il corpo dei dialoghi riaperto scorso, l'Esc che chiudeva console o scelte e anche l'editor, il clic sulla barra di scorrimento del menu delle schede, un commento fuori posto; confermati corretti il resto della catena di Esc, l'askpass in `something_on_top`, la chiave della cache, la misura della barra in alto (nessun ciclo), B18. Aperti: le note dei menu dei rami ora troncate invece che a capo; B23 senza riga nel CHANGELOG (funzione mai rilasciata). Verify: fmt pulito, clippy Linux, macOS e Windows `-D warnings` puliti, suite `--workspace` 2238 passati, 0 falliti, 24 ignorati. |
| 8 | M22, M24, B19, B20, B21, B5 | **Pannello dei sottomoduli e degli annidati**: il pannello non lascia il posto alla vista file; niente hunk per un gitlink; conteggi; prerequisiti detti prima; *Submodules on Push* dove lo si cerca | fatta (26/11): M22 — un gitlink si riconosce dall'intestazione del suo diff (`ops::is_gitlink_diff`: ogni sezione con modo `160000`, ogni riga cambiata un `Subproject commit <id>[-dirty]`, diff oltre 4 KB mai guardati; mentre il diff si legge, dai sottomoduli dichiarati), quindi anche un repository embedded senza `.gitmodules`: vista file e blame spenti e i loro pulsanti grigi (*File History* resta), il pannello del lavoro dentro sopra il diff di un sottomodulo spostato non sparisce più; l'errore di `CodeEditor::open` resta in cache per percorso (`editor_open_error`, nella vista del diff e nell'editor), riprovato al clic su Edit e dopo un refresh del working tree, tolto al cambio di scheda: niente più apertura della cartella a ogni frame. M24 (scelta di Matteo, 26/11: togliere i pulsanti) — il diff di un gitlink non è selezionabile (niente *Stage/Unstage/Discard Hunk* né righe); `discard_hunk`/`discard_selected_patch` rifiutano una patch di soli commit su una cartella con `.git` ("Nothing was discarded: … is a repository recorded at a commit…"), percorsi C-quoted e `-dirty` compresi; un file di testo con le stesse righe si scarta come prima. B19 — *Discard All Unstaged* toglie dalla lista i sottomoduli col solo lavoro dentro: domanda e barra contano i file, la nota che li nomina resta. B20 — Discard sulla riga di un sottomodulo spostato con modifiche tracciate dentro (o un'operazione in corso) apre *Discard Submodule Changes…*; con un file accanto, domanda e messaggio di prima. B21 — il menu della riga di un annidato senza commit, o non fidato, mostra *Add as Submodule…* e *Stage as Embedded Repository…* grigi col motivo, da ciò che la lettura del pannello ha trovato (`InspectorState::nested_blocked`, nessuna lettura sua); la domanda di Stage si apre dopo una lettura su un thread di `repositories_without_commit`, dice chi non ha commit e, se nessuno ne ha, spegne *Stage as Embedded Repository* e *Add as Submodule…* (*Stage the Rest* resta). B5 (scelta di Matteo, 26/11: spostare) — *Submodules on Push* in *Submodules & Worktrees*, con un link da *Submodule Commits Not Pushed* (`DialogRun::OpenSettings`, nulla spinto). Punto aperto della fase 1 — `ops::add_submodule` prende la `NestedTrust` e rifiuta prima di git una cartella già repository i cui comandi non sono permessi, comunque scritto il percorso (`nosuch/../nested`, `./nested/` compresi). Test che falliscono col comportamento di `4e23338` (rimesso a mano con le firme nuove) e passano: e2e `e2e_the_panel_above_a_moved_submodules_diff_survives_a_file_view_left_on`, `e2e_a_moved_submodules_diff_has_no_hunk_buttons`, `e2e_discard_all_unstaged_counts_no_submodule_as_a_file`, `e2e_discard_on_a_moved_submodule_with_work_inside_opens_its_discard`, `e2e_the_submodule_push_question_links_to_where_git_decides`, `e2e_a_nested_repository_with_no_commit_is_offered_nothing_git_refuses`, `e2e_add_submodule_typed_on_an_untrusted_nested_repository_is_refused`, core `a_submodule_added_on_an_untrusted_nested_repository_is_refused_until_trusted`; dalla contro-revisione `e2e_an_embedded_repositorys_diff_has_no_hunk_buttons_nor_file_view` (rosso col riconoscimento dai soli sottomoduli dichiarati), `a_gitlink_is_told_by_its_diff_and_its_lines_are_never_said_discarded`, `a_submodule_added_through_dot_dot_on_an_untrusted_nested_repository_is_refused`; `e2e_a_discard_git_leaves_undone_says_so_instead_of_discarded` aggiornato a B20. Il `Driver` dei test legge "disabilitato" da AccessKit (`Driver::enabled`). Suite `--workspace` su omarchy (carico 4–13, fasi 7 e 9 in parallelo): 2233 passati, 0 falliti, 24 ignorati; in un giro precedente `e2e_conflicts_go_to_the_ai_only_after_confirming_and_come_back_as_a_proposal` e `e2e_what_may_be_a_secret_goes_to_the_ai_only_once_agreed_to` falliti per tempi (carico 19), verdi da soli. fmt e clippy Linux, macOS e Windows puliti. Finestra vera su Xvfb: pannello e diff del sottomodulo spostato con la vista file lasciata accesa, Discard della riga, menu e domanda di Stage dell'annidato senza commit. Contro-revisione (subagente): 4 da correggere (gitlink riconosciuto solo da `.gitmodules`, `-dirty` e percorsi quotati nella guardia, `..` che aggirava il controllo di fiducia, cache non tolte al cambio di scheda) e 2 cosmetici, tutti corretti. Aperti: un repository embedded (gitlink senza `.gitmodules`) a un altro commit non è nella lista delle modifiche, che `git status` invece mostra (` M emb`; codice di prima, da roadmap); B20 copre modifiche tracciate e operazione in corso, non i commit su nessun branch né un sottomodulo `ignore=dirty` (lì resta la domanda e poi il messaggio che non lo rimette, come prima); il menu di un annidato è grigio solo dopo la lettura del suo pannello (il clic destro la avvia); W su Windows (sezione 13) per il pannello e il menu |
| 9 | M10, M11, M12, M13, M14, M15, M16, M17, B12, B13, B14, B15 | **Anteprima Markdown**: symlink e file non regolari; un solo passo indietro per clic; `Alt+←` fino al diff; *Next File* alla stessa revisione; tag HTML oltre il limite senza effetto; dimensioni degli SVG limitate; `alt` tagliato; occhio di un file cancellato; spunta nel menu | fatta (26/11): M10 — `ctrlgit_core::contained`: `regular_file_within` risolve i symlink a mano, un componente alla volta (`symlink_metadata`, `read_link`), e controlla ogni destinazione assoluta contro la radice (com'è scritta o canonica) senza mai toccarne una fuori (niente SMB su Windows, W2); `read_regular_file_within` legge con `take(max + 1)`; usato per le immagini della working tree, per il probe dei link `.md` e (dalla contro-revisione) per il documento Markdown stesso in `load_editor_file`; un symlink a un file dentro il repository resta visibile (scelta di Matteo). M11 — una sola fonte, `pointer.button_pressed(Extra1)` (`shortcuts::mouse_back_pressed`) in `graph_tab.rs` e `shortcuts.rs`; `mouse_back_taken`: uscire da Settings non chiude anche il diff dietro; in un sottomodulo con un diff o un file aperto, indietro e `Alt+←` chiudono quello prima di tornare al padre. M12/M13 — `PreviewPlace.origin`, rimesso da `preview_go_back`; `preview_back` svuotato quando l'anteprima si apre da un diff. M14 — `step_file_view_to_committed` (`committed_version`, lettura su worker con `RevisionRead.mark`; un clic su un'altra riga durante la lettura vince). M15/B14 — oltre i 256 tag aperti un tag non vuoto non ha effetto (prima del `match`). M16/B15 — `images::bounded_size` (16 384 punti per lato, stesso rapporto, finito) in `decode` e in `render::image_size`; SVG non oltre `max_texture_side` (conta solo headless: l'app chiede ≥ 8192). M17 — `alt` tagliato a 64 KB in `parse::image` (`cut_to`), URL dei tooltip tagliati come un blocco. B12 — l'occhio mostra la versione di `HEAD`; rifiutato con il motivo se il file è anche in stage con una modifica (la versione cancellata non è in un commit). B13 — `CheckBox` con `.shortcut()` e spunta da `markdown_preview_visible()`; la riga d'origine resta segnata (`mark_origin_row`, con `diff_request_id` avanzato e il refresh che non rilegge il diff sopra la vista file); Esc, Spazio e la chiusura trattano la riga solo segnata come vista file (`diff_or_conflict_on_screen`, `close_file_view`). Test (falliscono tutti col codice di `4e23338` rimesso, passano dopo): core `contained_reads` (3) e `contained::tests` (3); e2e `markdown.rs`: `e2e_alt_left_goes_back_to_the_diff_after_the_links_followed`, `e2e_alt_left_after_a_link_goes_back_to_the_working_trees_diff`, `e2e_alt_left_from_a_diffs_preview_ignores_an_older_way_back`, `e2e_the_mouse_back_button_goes_back_to_the_diff`, `e2e_one_mouse_back_click_goes_back_one_link`, `e2e_one_mouse_back_click_out_of_settings_keeps_the_diff`, `e2e_next_file_from_a_commits_preview_shows_the_commits_version`, `e2e_the_eye_of_a_deleted_markdown_files_diff_shows_the_version_deleted`, `e2e_the_view_menu_ticks_the_markdown_preview_and_its_row_stays_marked`, `e2e_an_image_symlinked_out_of_the_repository_is_not_read`, `e2e_a_link_to_a_markdown_file_symlinked_out_of_the_repository_is_not_opened`, `e2e_an_svg_declaring_a_huge_height_keeps_the_view_finite`, `e2e_a_huge_alt_text_is_cut_like_a_block`; `markdown_limits.rs`: `unclosed_html_links_do_not_make_reading_quadratic`, `html_tags_past_the_cap_do_not_style_the_rest_of_the_document`; unitari `an_svgs_own_size_and_its_texture_are_bounded`, `an_image_is_sized_as_a_browser_sizes_an_img` (esteso); `e2e_the_eyes_way_back_follows_what_changed_meanwhile` corretto (dava per giusta la versione della working tree). Dalla contro-revisione (Opus, 4 punti confermati, tutti corretti) 8 test in più: Esc e Spazio sull'anteprima di un diff, chiusura e refresh, clic su una riga durante un passo, documento symlink fuori, eliminazione in stage, indietro in un sottomodulo, passo su un file cancellato dal commit. Finestra vera su Xvfb: spunta e scorciatoia su una riga in *View*, riga d'origine segnata, immagine linkata dentro mostrata e fuori no, un clic del tasto indietro = un passo (guida → README → diff). Benchmark `bench_markdown` in release sul `CHANGELOG.md`, `4e23338` e dopo alternati, tre lanci: idle 0,33–0,34 / 0,33–0,34 ms, scroll 0,62–0,63 / 0,62–0,63 ms, salto a un titolo 0,35 / 0,35–0,36 ms, apertura 17–18 / 17–19 ms, heap 24,1–24,2 / 24,1 MB: invariati. Verify: fmt, clippy Linux, macOS e Windows puliti; suite `--workspace` 2252 passati, 0 falliti, 24 ignorati (`main` a `4e23338`: 2222). La voce della roadmap "un SVG costruito apposta può ancora chiudere l'app" non è toccata da M16 (riguarda annidamenti e catene di riferimenti di usvg): resta aperta. Fuori fase, da mettere in roadmap: la vista file legge ancora seguendo i symlink i file non Markdown della working tree, e il diff di un'immagine symlink della working tree (`repo.rs`, `read_file_raw_bytes`) segue il link |
| 10 | D1–D14 | **Documentazione**: `ARCHITECTURE.md`, `README.md`, `USER_GUIDE.md`, `CHANGELOG.md`, promemoria delle scorciatoie, riga di `docs/reviews/README.md`, voce della roadmap sulla lettura in process | fatta (26/11): D1–D14 ricontrollati sul codice dopo le fasi 1–9. D1–D3 — gli alberi di `ARCHITECTURE.md` hanno ogni file di `ctrlgit-core/src` (`git/`, `ops/`) e di `ctrlgit-ui/src` (`app/`, `inspector/`), anche quelli nuovi delle fasi (`git/inproc_walk.rs`) e i più vecchi che mancavano (`account_credentials.rs`, `commit_message.rs`); il paragrafo dell'anteprima Markdown dice le letture di `contained`, `bounded_size`, i 256 tag e il taglio dell'`alt` (fase 9). D4 — `core.hooksPath=<a folder with no hooks>`. D5 — *Force Push branch…* nel menu di un ramo con upstream (la riga del CHANGELOG nominava già il menu *Repository*, giusta). D6 — tasto, clic o rotella, che non arrivano sotto, in CHANGELOG, guida, promemoria e README. D7–D9 — promemoria `SHORTCUTS`, tabella del README e guida uguali ad `app/shortcuts.rs` e `graph_tab.rs`: `Shift`+rotella sulle corsie, salto dell'animazione, `Alt+←` come il tasto indietro fuori dalle Impostazioni (dove solo il mouse esce), indietro fino al diff da cui si è aperta l'anteprima, `Delete`/`Backspace` nell'editor del rebase. D10 — *Never-Automatic Force Push* del README riscritto (*Replace the Remote Branch*, *Push Rejected*, *Integrate and Replace*, *Force Push ↑N*) con il rimando alla guida, sezione 7. D11 — `placement.rs`, `windows_window.rs`, `splash/`. D12 — *Cloud & Forge Integrations* nella guida, nel messaggio della finestra Init (`init_repo.rs`, l'unico testo dell'app) e in tre commenti. D13 — riga di `REVISIONE_VISTA_GIT_2026-11-20.md` conclusa il 21/11. D14 — voce aperta della roadmap sulla lettura in-process due volte più lenta di `git status` su Windows. CHANGELOG: le voci *Fixed* che correggevano funzioni mai rilasciate (controllate con `git tag --contains` contro v0.24.1) fuse nella loro *Added*/*Changed* e tolte: *Undo Stash Apply* (A5, A6, B3), drop con file in conflitto (M7), retry sul solo branch rifiutato (A7), nota per repository (M4, M5, B10, B11), commit annullato (M6), parte di B4 (resta in *Fixed* solo *Continue without hooks* e *Skip hooks when replaying commits*, rilasciati), lettura del pannello dell'annidato (C1; in *Fixed* resta *Add Submodule…* e *Stage as Embedded* di un annidato non fidato, rilasciati), *Push Anyway*/*Push Submodules First* (B24), conferma del force push (M3), commit del collega riscritto (M2), *Integrate and Replace* con i pick vuoti (M1; la voce diceva ancora di saltarli), *Sync URL* letterale, il doppio *Discard Submodule Changes…* e la nota dell'hook a metà pannello; la voce del tasto indietro non ripete più quella dell'occhio. Restano in *Fixed* B1 (il conteggio `tip --not <ramo>` c'era già in v0.24.1) e M27 (↑ in process rilasciato). Verify: fmt pulito; clippy Linux, macOS e Windows `-D warnings` puliti; suite `--workspace` 2285 passati, 0 falliti, 24 ignorati; sul testo finale test di `settings::` (33), `keys::` (2) e `e2e_tests::palette` (17) verdi. Contro-revisione (Sonnet): 1 punto dato da correggere (B1 mai rilasciato) respinto con v0.24.1 alla mano; 5 note accolte (*Submodule Commits Not Pushed* tolto da una voce *Fixed*, "as *Sync URL* already did" tolto, `Alt+←` nelle Impostazioni detto meglio, tre commenti, "offers no *Commit without hooks*" rimesso). Aperti, per la fase 12: in un sottomodulo `Alt+←` con le Impostazioni aperte apre il padre (il tasto indietro del mouse esce dalle Impostazioni); il suggerimento in fondo all'editor del rebase dice ancora solo "D / Delete Drop" |
| 11 | sezione 13 | **Verifiche su Windows**, alla fine, come nelle review precedenti | non fatta: per scelta di Matteo (26/11) la review si chiude e W1–W8 sono una voce della sezione 2 della roadmap (*Windows, passata della review 2026-11-25*), con il rimando alla sezione 13 |
| 12 | tutto ciò che non è "fatto" | **Chiusura**: ogni punto non fatto, rimandato o non provato (le righe "Non provato" e "Parziale" della sezione 13, la sezione 11, le voci ricontrollate e ancora aperte della sezione 4) va nella sezione giusta di `docs/ROADMAP.md` con il riferimento a questa review, o nel piano aperto della sua area; i test esplorativi non presi da nessuna fase restano in `docs/reviews/CODE_REVIEW_2026-11-25_tests/`; la riga di questa review in `docs/reviews/README.md` dice cosa è stato spostato e che è chiusa | fatta (26/11): in `docs/ROADMAP.md`, con il riferimento a questa review: sezione 1 — la vista File che segue i symlink (Alto, contro-revisione dell'unione 7–9), il repository embedded a un altro commit che manca dalla lista (fase 8, con la correzione attesa), i punti aperti dei sottomoduli (fasi 1, 3, 8), di stash, autostash e hook (fasi 1, 4, 5, 6), di tastiera e menu (Esc durante la lettura di un file di un commit, `Alt+←` nelle Impostazioni di un sottomodulo, il suggerimento dell'editor del rebase, i menu dei rami troncati), il costo residuo dello zoom nella barra di stato (M29); aggiornate le voci già lì della sezione 4 qui (discard di una cartella non tracciata, *Move Submodule*, *Push Submodules First*, *Stage all* con M25, scansioni con `submodule_digest`, punti minori dei sottomoduli con B16 fatto, *Create Pull Request*, *Force Push ↑N* con un `pushRemote`); sezione 2 — la passata Windows (W1–W8, con i punti Windows delle fasi 4 e 8 che la sezione 13 non ha, e macOS mai provato a run time), i casi non provati delle sezioni 6 e 11, `hook.<evento>.enabled` con Git 2.54–2.55, l'antivirus aziendale per M25; sezione 3 — fiducia e config condivisa (`includeIf`, hook da config di un annidato), Undo di un drop senza reflog, nomi non UTF-8 degli annidati nell'export, l'SVG costruito apposta ricontrollato; sezione 4 — i test instabili per tempi (`e2e_settings_say_when_the_keychain_cannot_keep_a_token` anche su `a8da834`), `exercise_window`. D14 (lettura in-process) è entrata con la fase 10. B2 è fatto (fase 5); M25 per i discard (fase 3). Test esplorativi: il README di `CODE_REVIEW_2026-11-25_tests/` dice dove è andato ognuno; restano quattro che falliscono per voci aperte della roadmap (i loro test di regressione) e quelli che registravano comportamenti tenuti. Contro-revisione (Sonnet): nulla di aperto perso, nessuna voce doppia; corretti quattro percorsi di test con un doppio backtick, la voce *Move Submodule* non aggiornata, un e2e detto riprodotto che non è nella suite, i punti Windows delle fasi 4 e 8 senza un W, macOS, il rimando tra le due voci sulla scala di Windows |

Ordine consigliato: 1 e 2 prima di una release (esecuzione di codice, cancellazioni fuori dal
repository, il lavoro di un collega cancellato sul remote); poi 3, 4, 5 e 6 (lavoro perso o
risultati sbagliati senza avviso); 7, 8 e 9 quando serve; 10 con l'ultima fase di codice.

## 13. Da verificare su Windows

Fase 11: Matteo passa tutto sul PC Windows alla fine delle fasi 1–10. Ogni prova nella finestra
con la skill `run-app`, `CTRLGIT_CONFIG_DIR` su una cartella di prova e un repository usa e getta;
un'istanza si ferma solo per PID dopo aver controllato che il percorso sia `target\debug`.

| # | Fase | Cosa provare | Perché solo lì | Esito |
| :--- | :--- | :--- | :--- | :--- |
| W1 | 1 | C3: un `.gitmodules` con `[submodule "C:\\Users\\Public\\ctrlgit-probe"]` (e `D:/x`) su una cartella di prova; *Delete Submodule…* con *Also delete its clone*: rifiutato, nulla fuori dal repository toccato | `Path::join` con un'unità | Fatta 26/11/2026 (suite su Windows 11): rifiutato, nulla fuori toccato |
| W2 | 9 | M10: un'immagine del README che è un symlink (`core.symlinks=true`, modalità sviluppatore) verso `\\host\share\x.png` e verso un file fuori dal repository: non letta, nessuna connessione SMB | symlink e UNC su Windows | Fatta 26/11/2026: e2e `windows_pass.rs` con `\\192.0.2.1\share` e un file fuori: non letta, nessuna connessione |
| W3 | 3 | M25 e la voce *Stage all* della roadmap: un repository con circa 600 sottomoduli dal percorso lungo; *Discard all*, *Stage all*, il push: nessun "command line too long" | limite di 32 767 caratteri di `CreateProcess` | Fatta 26/11/2026 per il push (prima saltava il controllo: os error 206, corretto con `command_line_runs`) e *Discard all*; *Stage all* falliva (os error 206), corretto all'unione con la fase 7 (pathspec su standard input), da riprovare su Windows |
| W4 | — | La finestra a scala 125% e 150%: nitida dopo l'avvio (`placement::fitted_size` cambia e rimette il `DPI_AWARENESS_CONTEXT` del thread prima che winit renda il processo DPI-aware: Dedotto) | DPI di Windows | Non provata: serve un desktop vero (in roadmap) |
| W5 | 6, 7 | A8 con *File in Use*: un checkout con l'autostash fermato su un file aperto in un altro programma, *Cancel*, *Put Back* e *Finish*; con *File in Use* aperto, `Delete` nel grafo non apre *Drop Commits* (M18) | `GIT_ASK_YESNO` di Git for Windows | Fatta 26/11/2026 headless con `ctrlgit.exe` vero come `GIT_ASK_YESNO`: Retry, Skip, Cancel, *Put Back*, *Finish*, `Delete` nel grafo. Trovato: dopo *Cancel* il dialogo resta aperto (in roadmap) |
| W6 | 5 | A7 e la nota dell'hook con un hook `sh` scritto con CRLF e con husky: retry solo sul branch rifiutato, nota e pannello dopo un cambio di scheda | la shell di Git for Windows | Fatta 26/11/2026: e2e con un hook `sh` in CRLF e con husky 9 |
| W7 | 9 | M11 con un mouse vero: un clic sul tasto indietro fa un passo solo (anteprima → diff, link → link) | il tasto X1 vero | Non provata: serve un mouse vero (in roadmap) |
| W8 | tutte | La skill `verify` intera sul branch: fmt, clippy, `cargo test --workspace --locked --no-fail-fast` (numeri, e ogni test fallito con il suo messaggio, senza rilanciarlo fino al verde) | la suite non è mai stata lanciata su Windows in questa review | Fatta 26/11/2026: fmt e clippy puliti; 2302 passati, 1 fallito (corsa sul flag `inproc` dei test, non di Windows, in roadmap), 25 ignorati, 11 min 40 s |

Fatta il 26/11/2026 su Windows 11 via SSH, dopo la chiusura della review (piano dopo la review, in parallelo alla fase 7): corretti `contained` (maiuscole, nomi 8.3, `subst`, percorsi con `:`), i comandi oltre la riga di comando del controllo prima del push e tre fixture con `core.autocrlf` di sistema. Restano W4, W7, *Stage all* da riprovare e *Undo Stash Apply* misurato con l'antivirus: voce *Windows, passata della review 2026-11-25* nella sezione 2 di `docs/ROADMAP.md`.
