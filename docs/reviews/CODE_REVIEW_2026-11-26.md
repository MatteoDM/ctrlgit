# Review mirata del codice dal 78a153f (2026-11-26)

Review del codice scritto dopo l'inizio della quinta review completa: `78a153f..7c1bde4` su `main`
(le correzioni della review del 25/11, il piano dopo la review con le fasi 1–7, la passata Windows e
le unioni). È la fase 8 di [`PIANO_DOPO_REVIEW_2026-11-25.md`](PIANO_DOPO_REVIEW_2026-11-25.md).
Stesso metodo, stesse gravità e stessi stati di verifica di `CODE_REVIEW_2026-11-25.md`; i
controlli sono quelli della skill `revisione-completa`, nella misura scelta da Matteo il 26/11/2026
("Completa": circa 10 subagenti, 2,5–3,5 milioni di token).

Stato: **concluso il 27/11/2026**. Fasi 1–8 del piano fatte, più la 5b (l'unione dell'ondata 1),
con i passi 1 e 3 della ristrutturazione nelle fasi 2 e 4 (sezione 12); i punti rimasti aperti e i
passi 2 e 4 della ristrutturazione sono in `docs/ROADMAP.md`.

## Perché

Dopo `78a153f` sono arrivati 42 commit, tutti di correzione, nessuna release: circa 10.000 righe
di codice in 84 file e 13.900 di test in 55. Ogni fase ha avuto la sua contro-revisione, ma
ciascuna guardava solo la propria fase, e le contro-revisioni hanno continuato a trovare punti fino
all'ultima unione (3 nella fase 7, 2 nell'unione della fase 7 con la passata Windows, 3 difetti
vecchi nelle sue correzioni). Il codice più cambiato è quello dove un errore perde dati: i discard
(`ops/index.rs`, +1.150 righe), i sottomoduli (`ops/submodule.rs`, +840), lo stash (`ops/stash.rs`,
+550), le letture del working tree attraverso i link (`contained.rs`, +730). Dopo viene la release
0.25.0.

I blocchi:

- **discard e repository annidati**: Discard, *Discard All Unstaged* e *Discard all* che nominano
  i repository tenuti, gli embedded, i repository rotti tenuti fuori da `git clean` e dal Cestino, il
  conteggio di ciò che è andato ("Nothing was discarded"), *Stage all* e Stage con le esclusioni
  (`ops/index.rs`, `ops/nested.rs`, `ops/restore.rs`);
- **sottomoduli e push**: *Delete Submodule…*, *Move Submodule*, `submodule.<nome>.gitdir`,
  `submodule update` annullato, *Discard Submodule Changes*, *Push Submodules First* sui livelli
  sotto, il controllo prima del push oltre la riga di comando, il controllo dei sottomoduli ogni 5
  secondi, `pushurl` (`ops/submodule.rs`, `ops/submodule_push.rs`, `git/parse.rs`, `ops/remote.rs`,
  `repo.rs`, il pannello e il menu dei sottomoduli e degli annidati);
- **stash, hook e operazioni a metà**: *Undo Stash Apply* (file cancellati dopo, cartelle create,
  record v3), autostash per id, note degli hook tenute per scheda, *Continue without hooks* con Git
  2.54, `hook.<nome>.event` nella fiducia, `git am` già applicato, checkout annullato
  (`ops/stash.rs`, `ops/undo.rs`, `ops/branch.rs`, `ops/patch.rs`, `ops/operation.rs`,
  `git/exec.rs`, `trust.rs`, `app/hooks.rs`, `app/half_done.rs`);
- **conflitti, link e letture del working tree**: le azioni dei conflitti che non leggono un file
  attraverso un link, un device o per intero, `contained` su Windows (maiuscole, nomi 8.3, `subst`,
  percorsi con `:`), le letture dei file della working tree solo dentro il repository
  (`contained.rs`, `ops/conflict.rs`, `mergetool.rs`, `git/inproc_walk.rs`);
- **interfaccia**: tasti di dialoghi e menu, finestra stretta, barra delle schede, anteprima
  Markdown (link, un passo indietro per clic, `Alt+Left`), *Create Pull Request* con le PR spente
  (`app/prompt_modal.rs`, `app/repo_tab_bar.rs`, `markdown/`, `app/markdown_view.rs`).

## Ambito

`git diff 78a153f..7c1bde4`: 173 file, +33.596 / −2.009 righe in `crates` e `apps`; codice 84 file,
+9.994 / −1.699; test 55 file, +13.873 / −127. Nessuna dipendenza nuova (`Cargo.lock` invariato, una
riga in `crates/ctrlgit-ui/Cargo.toml`). Il resto dell'app è stato rivisto cinque volte e si guarda
solo dove il codice nuovo ci passa.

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
  `docs/reviews/CODE_REVIEW_2026-11-26_tests/`.
- Quando l'effetto di una chiamata a egui, eframe, gix o un'altra dipendenza decide il risultato,
  si legge il suo sorgente alla versione di `Cargo.lock`.
- La tabella *Escaped bugs* della skill è una lista di controllo per ogni revisore.

| Controllo | Come | Modello |
| :--- | :--- | :--- |
| Baseline | skill `verify` completa (fmt, clippy Linux, `aarch64-apple-darwin` e `x86_64-pc-windows-msvc`, suite intera) su Linux nativo (`omarchy`, questa macchina); la suite su Windows di `b870f4f` dalla sessione Windows | — |
| Prestazioni | skill `performance`: `scripts/bench_repos.py` e i `bench_*` in release, a macchina ferma dopo i revisori, contro `78a153f` misurato di nuovo | — |
| Correttezza | 4 subagenti per area, solo punti verificati con file, riga e scenario che fallisce | Opus, effort high |
| Percorsi dell'utente | 2 subagenti che *usano* le finestre e i pannelli cambiati: test e2e headless su tutta l'app, o la finestra vera su Xvfb | Opus |
| Semantica git e completezza | skill `git-semantics` su ogni azione cambiata che esegue git; skill `feature-completeness` e i suoi test | Opus |
| Sicurezza | `/security-review` su fiducia, hook dalla config, `contained`, ambiente dei processi git, percorsi dei sottomoduli | Opus |
| Documentazione | `README.md`, `docs/USER_GUIDE.md`, `docs/ARCHITECTURE.md`, `CHANGELOG.md` contro il codice | Sonnet |
| Passata avversaria | per ultima: un subagente su un altro modello con la lista di tutti i punti, che cerca solo ciò che manca | Fable 5.2 |

Aree della correttezza:

1. **Discard, stage e repository annidati** (perdita di dati): `ops/index.rs` (i discard,
   `clean_batches`, `broken_repositories`, `split_tracked`, `stage_*_keeping`,
   `git_exec_pathspecs`), `ops/nested.rs`, `ops/restore.rs`, il Cestino; `app/working_changes.rs`,
   `app/prompt_modal.rs` (la conferma di *Discard all*), `app/messages.rs`, `app/action_check.rs`.
2. **Sottomoduli e push**: `ops/submodule.rs`, `ops/submodule_push.rs`, `git/parse.rs`,
   `git/gitdir.rs`, `git/inproc_push.rs`, `ops/remote.rs`, `repo.rs`; `app/submodules.rs`,
   `app/nested_repos.rs`, `app/submodule_push.rs`, `app/push_refusal.rs`, `app/top_bar.rs`.
3. **Stash, hook e operazioni a metà**: `ops/stash.rs`, `ops/undo.rs`, `ops/branch.rs`,
   `ops/operation.rs`, `ops/patch.rs`, `interactive_rebase.rs`, `hooks.rs`, `trust.rs`,
   `git/exec.rs`, `git/left_locks.rs`; `app/hooks.rs`, `app/half_done.rs`,
   `inspector/operation_panel.rs`, `rebase_editor.rs`, `app/create_pull_request.rs`.
4. **Conflitti, link, letture e interfaccia**: `contained.rs`, `ops/conflict.rs`, `mergetool.rs`,
   `git/inproc_walk.rs`, `git/inproc.rs`, `git/inproc_state.rs`; `app/conflicts.rs`,
   `app/conflict_preview.rs`, `inspector/conflict_merge/`, `markdown/`, `app/markdown_view.rs`,
   `inspector/code_editor.rs`, `app/repo_tab_bar.rs`, `app/shortcuts.rs`, `popup.rs`,
   `modals/command_palette.rs`.

Percorsi dell'utente:

- A. **Discard, stage, sottomoduli e annidati**: Discard, *Discard All Unstaged* e *Discard all*
  del grafo con repository annidati, embedded e rotti, sottomoduli spostati e nascosti; *Discard
  Submodule Changes…*, *Delete* e *Move Submodule*, *Stage all*, *Push Submodules First*, un
  `submodule update` annullato, *Sync URL*; il pannello e il menu dei sottomoduli e degli annidati.
- B. **Stash, hook, conflitti, Markdown e schede**: *Undo Stash Apply*, il checkout con l'autostash
  annullato, *Put Back* e *Finish*; un hook che ferma un'operazione con un'altra scheda aperta e il
  ritorno, *Continue without hooks*; *Apply Patch* già applicata; i conflitti con link; l'anteprima
  Markdown con link e tasti indietro; la barra delle schede stretta; *Create Pull Request* con le PR
  spente.

## Punti aperti delle review precedenti

Letti il piano dopo la review (righe 1–7 fatte, 8 è questa, 9 e 10 da fare) e la sezione 13 della
review del 25/11 (W1, W2, W3, W5, W6, W8 fatte il 26/11; W4, W7, *Stage all* da riprovare e *Undo
Stash Apply* misurato con l'antivirus restano nella voce *Windows, passata della review 2026-11-25*
della roadmap). Ogni punto non fatto delle due è nella roadmap.

Voci della roadmap che nominano quella review o il piano dopo la review e cadono nell'ambito, da
ricontrollare sul codice nuovo:

- area 1: *Repository embedded: quel che resta dopo la fase 2*; *Discard all changes* e i file in
  stage di un repository rotto; un repository rotto sotto una cartella dal nome non UTF-8; *Discard
  all* con un HEAD senza file; più di qualche centinaio di repository rotti sotto un percorso; le
  scansioni O(modifiche × sottomoduli) a ogni refresh;
- area 2: il controllo prima del push che legge `.gitmodules` dalla working tree; il controllo in un
  clone shallow del padre; il menu di un annidato non fidato; il punto minore di `read_submodules`;
  un push HTTP che cade con "Everything up-to-date";
- area 3: il rifiuto di un hook impostato nelle impostazioni non riconosciuto; una domanda di git
  aperta dopo *Cancel*; fiducia e config condivisa; undo di un drop e rami senza reflog;
- area 4: *Open in <tool>* per un link in conflitto; marcatori di conflitto non visti in casi
  limite; il difftool con molti file; il rifiuto di un percorso con `:`; il menu dei rami troncato.

## Fasi e stato

| Fase | Stato |
| :--- | :--- |
| 0. Baseline automatica | fatta: fmt e clippy puliti sulle tre piattaforme, suite 2370 passati, 0 falliti, 27 ignorati su Linux; Windows (`b870f4f`) 2317 passati, 2 falliti (sezione 1) |
| 1. Correttezza per aree | fatta: 4 subagenti (Opus, effort high); C4, A1, A2, M1–M5 e 13 bassi |
| 2. Percorsi dell'utente | fatta: 2 subagenti, 32 test e2e, 14 falliti (sezione 5) |
| 3. Semantica git e completezza | fatta: C5, C6 e 4 bassi; i test di completezza 34 su 34 |
| 4. Sicurezza | fatta: 3 critici (C1, C2, C3) |
| 5. Documentazione | fatta (Sonnet): 6 bassi (sezione 10) |
| 6. Prestazioni | fatta, a macchina ferma (sezione 9): niente peggiorato in modo ripetibile; barra delle schede più veloce; *Discard all* con due processi git in più |
| 7. Passata avversaria | fatta (Fable 5.2): A3 e M11 (sezione 6) |
| 8. Stesura e piano di correzione | fatta (sezioni 2–4 e 12); nessuna correzione prima della risposta di Matteo |

## 1. Baseline

Su Linux nativo (`omarchy`, 6 core, Rust 1.99.1 di Arch), al commit `7c1bde4`, uguale a
`origin/main`; questa macchina è quella della suite nativa Linux, quindi non serve una sessione a
parte:

- `cargo fmt --all --check`: pulito.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: nessun avviso.
- clippy per `aarch64-apple-darwin` e per `x86_64-pc-windows-msvc` (`ctrlgit-core` e
  `ctrlgit-ui`, toolchain rustup 1.99.1 in `~/.cache/ctrlgit-cross`): nessun avviso.
- `cargo test --workspace --locked --no-fail-fast`: **2370 passati, 0 falliti, 27 ignorati**, in
  307 secondi (compilazione compresa), 94 binari (review del 25/11, al suo inizio: 2132 passati,
  24 ignorati).

Su Windows 11 (sessione Windows via SSH, 26/11/2026), a `b870f4f`: 2317 passati, 2 falliti, 27
ignorati, 12 minuti. I due falliti: `a_cancelled_submodule_update_leaves_the_submodule_at_its_commit_and_no_lock`
(fixture con il `core.autocrlf=true` di sistema, corretto in `7c1bde4`) e
`an_embedded_repository_at_another_commit_is_listed_as_git_status_lists_it` (la corsa sul flag
`inproc` dei test, in roadmap). Su macOS la suite non è stata lanciata.

## 2. Riepilogo dei punti

Stato: **Riprodotto** · **Verificato sul codice** · **Dedotto** · **Non verificato**. Ogni punto
riportato da un subagente è stato riletto sul codice da chi scrive e ogni test esplorativo
rilanciato in una copia a `7c1bde4` (`~/.cache/ctrlgit-review/verify/src`), con lo stesso esito
del subagente: 37 test del core (due da lanciare con Git 2.54) e 38 e2e, di cui 47 falliscono,
uno o due per punto, e gli altri dicono cosa regge (sezione 7).
I punti in codice più vecchio di `78a153f` sono qui perché il codice nuovo ci passa o perché
stanno nel perimetro dato al revisore (la fiducia, i discard): dove è così è scritto
*preesistente*.

### Critici

| # | Punto | Dove | Stato |
| :--- | :--- | :--- | :--- |
| C1 | Un `pushurl` che inizia con uno spazio (`" --upload-pack=touch pwned"`) esegue un comando quando CtrlGit spiega un push rifiutato: `other_push_url` fa `trim` e passa il valore a `git fetch` senza `--`; la fiducia non dice nulla | `ops/remote.rs:1039-1058`, `:1076-1082` (fase 7, non rilasciato) | Riprodotto |
| C2 | Un `credential.helper` scritto come nome semplice (`x; touch pwned`) passa la fiducia, ma git lo esegue con la shell (`git credential-x; touch pwned`) al primo 401 di un fetch o di un push, anche automatico | `trust.rs:421` (preesistente, in v0.24.0) | Riprodotto |
| C3 | `core.worktree = ../../../home` nella config del repository: nessuna domanda; il checkout scrive i file del ramo (un `.bash_profile`) nell'altra cartella e *Discard all* ci cancella i file; con il Cestino, `trash_before_discarding` sposta il file della cartella aperta, non quello che git cancella | `trust.rs` (`runs_a_command`, `collect_commands`), `git/discover.rs:96-108` (preesistente) | Riprodotto |
| C4 | Un file *Assume Unchanged* (voce del menu del file) perde le modifiche locali con *Discard All Unstaged* e con *Discard all* del grafo: `restore -- .` e `checkout -- .` lo riscrivono, la lista e il Cestino non lo vedono (`git diff` lo salta). Con *Skip Worktree* non succede | `ops/index.rs:1188-1203`, `:1659`, `:1166`, `:1598` (preesistente, b87ded3, in v0.24.0) | Riprodotto, anche con git da solo |
| C5 | Il checkout con l'autostash (acceso di default) cancella il `.git` di un repository rotto in una cartella non tracciata: `stash push --include-untracked` pulisce la cartella e il pop non lo riporta. I discard lo proteggono, l'autostash no | `ops/branch.rs:309-312` | Riprodotto (caso raro) |
| C6 | *Put Back* di *Checkout Cancelled* cancella il `.git` di un repository rotto in una cartella creata dal checkout: `git clean -fd` senza `keep_out` | `ops/index.rs:436-450` (`put_back_half_done`) | Riprodotto (caso raro) |

### Alti

| # | Punto | Dove | Stato |
| :--- | :--- | :--- | :--- |
| A1 | *Delete Submodule…* con *Also delete its clone* cancella il clone di un altro sottomodulo: con i nomi `a` e `a/b` e solo `a/b` inizializzato, per `a` offre ".git/modules/a" e la cancellazione toglie il clone di `a/b` con i commit che solo lui aveva (nel Cestino se acceso, se no perso); anche `a/modules/b` | `ops/submodule.rs:998-1053`, `:1188-1200` | Riprodotto |
| A2 | Un sottomodulo illeggibile (il suo `.git` punta a un clone che non c'è più, lo stato che A1 lascia) fa cadere tutto il controllo prima del push, e il push del padre parte senza domanda anche per un altro sottomodulo con un commit su nessun remote; `git push --recurse-submodules=check` salta quello illeggibile e rifiuta per l'altro | `ops/submodule_push.rs:147`, `app/submodule_push.rs:220-226` | Riprodotto |
| A3 | La cartella scelta con *Ctrl+O* (il selettore del sistema non è modale) arriva sotto un dialogo aperto e apre l'altro repository, se CtrlGit lo conosce già; il dialogo resta e agisce su quello: *Delete Submodule…* letto su A cancella il sottomodulo di B con il suo lavoro non committato. Le cartelle trascinate sono già fermate ("Close the dialog first") | `app/messages.rs:1092-1103`, `app/repo_tabs.rs:677-689`, `:408-411`, `:461-466` | Riprodotto (e2e, passata avversaria) |

### Medi

| # | Punto | Dove | Stato |
| :--- | :--- | :--- | :--- |
| M1 | Un repository bare (`git init --bare`, un remote locale) in una cartella non tracciata è cancellato con la sua storia da *Discard all*, che risponde `Ok`: git fa lo stesso, ma la regola decisa da Matteo il 26/11 è che CtrlGit non cancella repository. **Decisione per Matteo** | `ops/index.rs:846` (`broken_repositories`, `repositories_left`) | Riprodotto |
| M2 | Con Git 2.54 un hook della config con `=` nel nome gira "senza hook": `-c hook.a=b.enabled=false` è letto come chiave `hook.a` | `git/exec.rs:1604`, `:1025` | Riprodotto con Git 2.54 |
| M3 | Con Git 2.54 l'hook della config di un sottomodulo gira nel push "senza hook" del padre con `push.recurseSubmodules=on-demand`: i nomi da spegnere sono letti solo dalla config del padre | `git/exec.rs:1570-1611` | Riprodotto con Git 2.54 |
| M4 | L'autostash ripreso dice che le modifiche "could not be applied again" quando quelle dei file tracciati sono tornate e solo un non tracciato è stato rifiutato; *Finish* su un ramo che ha cambiato lo stesso file dice `NotApplied`. Nulla si perde | `ops/branch.rs:354`, `:366`, `:376`, `:496-509`; `app/half_done.rs:201` | Riprodotto |
| M5 | La lettura dello stato in process si blocca per sempre su un repository embedded il cui `.git` è una FIFO (e leggerebbe un link a `/dev/zero` fino a esaurire la memoria, Dedotto): `read_to_string(&dot_git)`. `git status` risponde subito. Serve una FIFO fatta in locale | `git/inproc.rs:1911` (da `undeclared_gitlinks_moved`, `:1853`) | Riprodotto |
| M6 | *Apply Patch* (modalità di default, *3-Way* acceso) di una patch già applicata dice "Applied patch … cleanly. It is staged" e non cambia nulla; *Test Patch Cleanliness* dice che si applica con il 3-way | `ops/patch.rs:1033`, `:975` | Riprodotto (e2e) |
| M7 | Dopo *Finish Checking Out* o *Put Back* con l'autostash in conflitto il messaggio vero (checkout fatto, stash tenuto con il suo id) diventa "Stopped on 1 conflicted file: … then continue, or abort", che è sbagliato (nessuna operazione in corso) e perde l'id dello stash | `app/messages.rs:413` → `app/conflicts.rs:870-907`; `app/half_done.rs:104`, `:114`, `:193`, `:201` | Riprodotto (e2e) |
| M8 | *Discard Submodule Changes…* e *Delete Submodule…*: Enter e Spazio non fanno nulla una volta arrivata la lettura, perché il fuoco era sul Cancel di "Reading…", che sparisce | `app/prompt_modal.rs:1562`; `app/submodules.rs:921`, `:1127`, `:1037`, `:1199` | Riprodotto (e2e) |
| M9 | *Discard Submodule Changes…* fatto a metà: i file sono scartati, poi `submodule update --checkout` fallisce su un non tracciato in mezzo (la casella che lo cancellerebbe è spenta di default) e lo stato dice solo "failed", non che i file sono già andati; il consiglio dopo un `submodule update` annullato porta proprio qui | `ops/submodule.rs:620-631`; `app/submodules.rs:978`; `app/action_check.rs:316`, `:600` | Riprodotto (e2e) |
| M10 | La conferma di *Discard Changes* con tutte le note (annidato, sottomodulo a un altro commit, lavoro dentro, 16 percorsi) esce dallo schermo alla finestra minima (727×545: da y=−18 a y=563): niente `ScrollArea` | `app/prompt_modal.rs:1618-1645`, `:594` | Riprodotto (e2e) |
| M11 | Una domanda letta su un thread e chiesta due volte (Canc due volte per *Drop Commits*, doppio clic su *Undo Stash Apply…*) ricompare dopo la risposta: `apply_answer` toglie il dialogo prima di eseguire la risposta, quindi i controlli "answer the dialog open first" non scattano mai. Le azioni rivalidano e rifiutano; il discard letto prima, con la conferma spenta, parte anche con un dialogo aperto nel frattempo | `app/shortcuts.rs:34-41`, `app/click_reads.rs:46`; `app/conflicts.rs:804-809`, `app.rs:2303-2308`, `:2482`, `:3227-3232` | Riprodotto (e2e, passata avversaria) |

### Bassi

| # | Punto | Dove | Stato |
| :--- | :--- | :--- | :--- |
| B1 | Il Cestino che rifiuta a metà fa dire "Discard stopped before git ran" anche se dei file sono già nel Cestino (`trash_before_restoring` invece li nomina) | `ops/index.rs:1423-1429` | Riprodotto |
| B2 | `broken_repositories` entra nelle cartelle ignorate: nomina un repository rotto in `node_modules/` che `clean` non avrebbe toccato, e legge ogni cartella ignorata (10 000 cartelle: 93 ms su Linux, Windows con l'antivirus da misurare) | `ops/index.rs:852-863` | Riprodotto |
| B3 | "Discarded the other changes (in the Trash)" anche quando nel Cestino non è andato nulla | `ops/index.rs:1039-1046`, `ops/nested.rs:513`, `ops/submodule.rs:837` | Riprodotto |
| B4 | *Discard all* di un file ignorato messo in stage con `add -f`: con il Cestino spento resta sul disco (e il messaggio dice tutto scartato), con il Cestino acceso va nel Cestino; `git reset --hard` lo cancella | `ops/index.rs:1607` | Riprodotto |
| B5 | Undo e Redo del drop del commit radice non riportano i rami impilati e dicono "Undid the drop": `merge-base` tra le due storie fallisce | `ops/undo.rs` (`branches_moved_along`) | Riprodotto |
| B6 | *Delete Submodule…* di un sottomodulo con il `.git` come cartella dice "no clone", ma `deinit -f` sposta la storia in `.git/modules/<nome>`, che non viene mai offerta e fa inciampare un `submodule add` dello stesso nome | `app/submodules.rs:1176-1183`, `ops/submodule.rs:1143-1150` | Riprodotto |
| B7 | *Retry without pre-rebase* e *Retry without any hooks* non sono nella palette, dove *Continue Without Hooks* dice "No merge, rebase… in progress" | `app/hooks.rs:807-833`, `modals/command_palette.rs:970` | Verificato sul codice |
| B8 | *Delete Submodule…* e il *Path* di *Edit Submodule…* dicono solo dopo il clic che `.gitmodules` ha modifiche non in stage (la lista lo sa già) | `ops/submodule.rs:1155-1164`, `app/submodules.rs:76-93` | Verificato sul codice |
| B9 | Con `extensions.submodulePathConfig` un sottomodulo senza `submodule.<nome>.gitdir` (mai inizializzato, o dopo `deinit`) ha un avviso giallo falso e il suo clone, che git riusa, non si può cancellare | `ops/submodule.rs:1062-1086` | Riprodotto |
| B10 | *Delete Submodule…* in un worktree, di un sottomodulo spostato su quel ramo, toglie le impostazioni a quello estratto nella checkout principale (si cerca per percorso, non per nome); si recupera con *Initialize* | `ops/submodule.rs:1185`, `:1206-1225` | Riprodotto |
| B11 | Prestazioni, non misurate: `working_digest` legge i ref di un sottomodulo spostato due volte per tick; `has_no_commit_yet` fa circa 5 accessi al disco per annidato a ogni refresh (prima 1) e legge `packed-refs` fino al ramo | `repo.rs:303-310`, `git/gitdir.rs:217-253` | Verificato sul codice |
| B12 | La fiducia non elenca un hook globale spento (`enabled=false`) che il repository riaccende con `hook.<nome>.enabled=true` | `trust.rs:303-360` | Riprodotto |
| B13 | Nel merge tool di un sottomodulo il tasto indietro del mouse e `Alt+←` aprono subito il padre invece di chiudere il merge tool | `app/shortcuts.rs:433`, `app/conflicts.rs:848`, `app/graph_tab.rs:451` | Riprodotto (e2e) |
| B14 | La lettura del file di un link dell'anteprima, arrivata dopo il clic su un'altra riga, toglie il diff cliccato | `app/markdown_view.rs:180` | Riprodotto (e2e) |
| B15 | `contained` riapre il file per percorso dopo il controllo: un processo locale che scambia una parte con un link o una FIFO in quell'istante lo fa seguire o bloccare | `contained.rs:143-144` | Verificato sul codice |
| B16 | Su macOS un link assoluto dentro il repository scritto con altre maiuscole (o NFC contro NFD) è rifiutato come "fuori" | `contained.rs:184-199` | Verificato sul codice |
| B17 | Due stash con lo stesso messaggio (un autostash vecchio e uno nuovo) non si distinguono nella barra laterale, né nella riga né nel tooltip, mentre lo stato nomina l'id | `sidebar/mod.rs:4037`, `:4069` | Riprodotto (e2e) |
| B18 | Con un dialogo aperto (*Undo Stash Apply*, un form con testo), chiudere la finestra apre *Quit CtrlGit?* al suo posto e *Stay* lo perde (preesistente, il codice nuovo ci passa) | `app/repo_tabs.rs:330` | Riprodotto (e2e) |
| B19 | Con `ignore = dirty`, le domande di *Discard all* promettono che il sottomodulo con lavoro dentro torna al commit registrato; resta dov'è (il messaggio dopo lo dice giusto) | `app/prompt_modal.rs:661-662` | Riprodotto (e2e) |
| B20 | La domanda di *Stage all* offre *Stage as Embedded Repository* acceso per un annidato non fidato, poi lo rifiuta dopo il clic | `app/working_changes.rs:98-115`, `app/prompt_modal.rs:1990`, `:2045` | Riprodotto (e2e) |
| B21 | Il *Path* di *Edit Submodule…*: `/abs/lib` è salvato come `abs/lib`; un percorso occupato ha *Save* acceso e il rifiuto arriva a dialogo chiuso, con "Error:" ripetuto | `app/submodules.rs:173-175`, `:60` | Riprodotto (e2e) |
| B22 | Lo stato dello spostamento dice "Submodule 'third/lib': moved to 'third/lib'" | `app/submodules.rs:119` | Riprodotto (e2e) |
| B23 | Le righe di un gitlink (embedded o sottomodulo a un altro commit senza lavoro) offrono le voci dei file: *Quick Stash File* fallisce ("did not create a stash"), *Edit in CtrlGit* e *Edit File* non fanno nulla | `inspector/mod.rs:1788-1800`, `inspector/file_tree.rs:1328` | Riprodotto (e2e) |
| B24 | La domanda di *Discard Changes* dice insieme "this discard will be refused" e "Submodule … goes back…" | `app/prompt_modal.rs:594-608` | Riprodotto (e2e) |
| B25 | Fuori ambito, visto passando: la vista di un file della working tree legge per intero un file enorme sul thread dell'interfaccia (`get_file_bytes` con `u64::MAX`); `Ctrl+Z`, `Ctrl+H` e `Ctrl+,` non si fermano dietro un dialogo | `load_editor_file` | Verificato sul codice |

Documentazione: D1–D6 nella sezione 10.

## 3. Critici e alti, nel dettaglio

### C1. Un `pushurl` con uno spazio davanti esegue un comando

- **Dove**: `crates/ctrlgit-core/src/ops/remote.rs:1039-1058` (`fetch_push_target`), `:1076-1082`
  (`other_push_url`). Codice nuovo della fase 7 del piano dopo la review.
- **Cosa succede**: un repository preparato ha `remote.origin.pushurl = " --upload-pack=touch pwned"`
  (con lo spazio davanti, fra virgolette) e una cartella con quel nome che fa da remote bare, con
  `main` più avanti. Per git il valore è un percorso locale (il controllo "strange pathname" guarda
  solo un `-` come primo carattere). Il push è rifiutato con *fetch first*; `push_refusal::explain`
  chiama `fetch_push_target`, che toglie gli spazi alla risposta di `git remote get-url --push` e la
  passa a `git fetch` senza `--`: `git fetch … --upload-pack=touch pwned +refs/heads/main:…`, e git
  esegue il comando. `commands_run_by` è vuoto: nessuna domanda di fiducia. Basta un *Push*.
- **Riproduzione**: `sec_a_push_url_with_a_leading_space_runs_a_command_when_a_refused_push_is_explained`.
- **Correzione proposta**: non fare `trim` (togliere solo il fine riga); `--end-of-options` prima
  della sorgente, o `not_an_option` sull'URL; nella fiducia contare `remote.*.url`, `pushurl`,
  `url.*.insteadOf` e `pushInsteadOf` il cui valore, tolti gli spazi, inizia con `-`.

### C2. Un `credential.helper` senza `!` né `/` esegue comandi della shell

- **Dove**: `crates/ctrlgit-core/src/trust.rs:421` (ramo `("credential", _, "helper")` di
  `runs_a_command`). Preesistente (2908fb2, in v0.24.0).
- **Cosa succede**: la fiducia tiene per innocuo un helper scritto come nome semplice, che git
  cerca come `git credential-<nome>`. Ma git esegue la riga dell'helper con la shell
  (`credential.c`, `run_credential_helper`, `use_shell = 1`): `credential.helper = "x; touch pwned"`
  esegue `touch pwned` appena un server risponde 401, in un fetch (anche quello automatico) o in un
  push. Nella prova un server HTTP locale risponde sempre 401: dopo `ops::fetch` il file c'è, e
  `commands_run_by` è vuoto.
- **Riproduzione**: `sec_a_credential_helper_without_a_path_runs_shell_commands_without_the_question`.
- **Correzione proposta**: contare come comando ogni helper che non è soltanto
  `[A-Za-z0-9._-]+`; anche le opzioni di `store` e `cache` che scrivono le credenziali in un file
  scelto dal repository.

### C3. `core.worktree` porta checkout e discard fuori dalla cartella aperta

- **Dove**: `crates/ctrlgit-core/src/trust.rs` (`runs_a_command`, `collect_commands` non guardano
  `core.worktree`); `crates/ctrlgit-core/src/git/discover.rs:96-108` (`find_repo_root` prende la
  cartella del `.git`, git lavora nella `core.worktree`). Preesistente.
- **Cosa succede**: `core.worktree = ../../../home` nel `.git/config` dell'archivio; nessuna domanda.
  `ops::checkout(root, "feature")` scrive nella cartella "home" il `.bash_profile` del ramo
  (eseguito al prossimo login), e `ops::discard_all` cancella `home/thesis.txt`. Con il Cestino
  acceso, `trash_before_discarding` sposta `root.join(path)`, cioè un file della cartella aperta,
  non quello che git cancella (Verificato sul codice).
- **Riproduzione**: `sec_a_working_tree_set_elsewhere_is_written_and_cleaned_without_the_question`.
- **Correzione proposta**: una `core.worktree` (della config locale o del worktree) che non porta
  alla cartella aperta (canonica) fa comparire la domanda di fiducia, o il repository è rifiutato;
  in alternativa ogni processo git parte con `GIT_WORK_TREE` uguale alla cartella aperta.

### C4. Un file *Assume Unchanged* perde le modifiche con *Discard All Unstaged* e *Discard all*

- **Dove**: `crates/ctrlgit-core/src/ops/index.rs:1188-1203` (`git restore --worktree
  --ignore-unmerged -- .` in `discard_unstaged_changes`), `:1659` (`git checkout
  --no-recurse-submodules -- .` in `discard_changes_in`); il Cestino legge `changed_files`
  (`:1166`, `:1598`, `git diff`), che salta i file *assume-unchanged*. Preesistente (b87ded3,
  14/11, in v0.24.0).
- **Cosa succede**: l'utente segna `local.cfg` con *Assume Unchanged* dal menu del file
  (`app/graph_tab.rs:201`) e lo modifica: `git status` non lo elenca. Poi scarta un altro file con
  *Discard All Unstaged* o *Discard all*: `restore -- .` e `checkout -- .` riscrivono anche
  `local.cfg` (git confronta con `CE_MATCH_IGNORE_VALID`). Le modifiche sono perse senza avviso e
  senza Cestino. Con *Skip Worktree* il file resta. VS Code e GitHub Desktop scartano solo i
  percorsi elencati.
- **Riproduzione**: `a1_discard_all_unstaged_keeps_an_assume_unchanged_file`,
  `a1_discard_all_keeps_an_assume_unchanged_file`; e con git da solo (`update-index
  --assume-unchanged`, poi `restore --worktree -- .` e `checkout -- .`: il file torna quello del
  commit).
- **Correzione proposta**: leggere i file *assume-unchanged* (`ls-files -v`, tag minuscoli, o
  `inproc::locally_ignored_files`) e toglierli da `restore` e `checkout` con
  `:(exclude,literal)…` (attraverso `git_exec_pathspecs`); oppure nominarli nella conferma.

### C5. Il checkout con l'autostash cancella un repository rotto

- **Dove**: `crates/ctrlgit-core/src/ops/branch.rs:309-312` (`checkout_with_autostash`, `git stash
  push --include-untracked`); l'autostash è acceso di default (`ctrlgit.checkout.autostash`,
  `config.rs:549`).
- **Cosa succede**: modifiche locali che git rifiuta di sovrascrivere, e `vendor/copy/.git` rotto
  (oggetti, niente `HEAD`). `stash -u` salva solo i non tracciati che git elenca (del `.git` nulla)
  e pulisce le cartelle: il `.git` va via con i suoi oggetti, e il pop non lo riporta (verificato
  anche con git da solo). Una cartella con solo il `.git` rotto non compare in `git status` ed è
  cancellata lo stesso. L'autostash di git (`rebase --autostash`, `merge --autostash`) non tocca i
  non tracciati; i discard di CtrlGit dal 26/11 tengono queste cartelle.
- **Riproduzione**: `a_checkout_with_autostash_keeps_a_broken_repository_in_an_untracked_folder`.
- **Correzione proposta**: passare a `stash push -u` le esclusioni delle cartelle rotte (`-- .
  ':(exclude,literal)vendor/copy'`, provato dal revisore: la cartella resta, il resto torna con il
  pop), o rifiutare l'autostash dicendo perché. *Stash Changes…* con i non tracciati fa lo stesso,
  ma è la scelta esplicita dell'utente e git fa uguale: citato soltanto.

### C6. *Put Back* cancella un repository rotto

- **Dove**: `crates/ctrlgit-core/src/ops/index.rs:436-450` (`put_back_half_done`, `git clean -fd`
  delle cartelle create, senza `keep_out`).
- **Cosa succede**: prima del checkout c'era `new/copy/.git` rotto, che `git status` non mostra. Il
  checkout annullato scrive `new/a.txt`; ogni file che git elenca in `new/` è quello del target,
  quindi il controllo passa, e `git clean -fd -- new/` cancella il `.git` con i suoi oggetti.
- **Riproduzione**: `put_back_keeps_a_broken_repository_in_a_folder_the_checkout_created`.
- **Correzione proposta**: `broken_repositories` e `clean_batches` anche qui (con `-e /new/copy/`
  la cartella resta).

### A1. *Delete Submodule…* cancella il clone di un altro sottomodulo

- **Dove**: `crates/ctrlgit-core/src/ops/submodule.rs:998-1053` (`submodule_clone_dir`, il ramo
  senza `extensions.submodulePathConfig`); la cancellazione in `delete_submodule`, `:1188-1200`.
- **Cosa succede**: `.git/modules/<nome>` è accettata se è una cartella, non un link e dentro
  `modules`, senza controllare che sia una Git directory né che dentro ci sia il clone di un altro.
  Con i nomi annidati `a` e `a/b` (una storia che ha tolto `a/b`, git ne tiene il clone, e poi
  aggiunto `a`; o i due insieme), con solo `a/b` inizializzato il suo clone è in
  `.git/modules/a/b`. Per `a`, mai clonato, il dialogo dice "Its clone in .git/modules/a is kept" e
  offre la casella: spuntata, toglie `.git/modules/a` con il clone di `a/b` e i commit che solo lui
  aveva (con il Cestino, di default acceso, vanno lì; senza, sono persi). Stessa classe per un nome
  come `a/modules/b`.
- **Riproduzione**: `deleting_the_clone_of_a_submodule_never_deletes_another_submodules_clone`.
- **Correzione proposta**: in `submodule_clone_dir` e `configured_clone_inside`, `Ok(None)` se la
  cartella non è una Git directory (`HEAD`, `objects/`, `refs/`); rifiutare quando una parte sopra
  di essa, sotto `modules`, è già una Git directory (`validate_submodule_git_dir` di git), o quando
  dentro c'è il clone di un altro nome dichiarato.

### A2. Un sottomodulo illeggibile fa partire il push senza controllo

- **Dove**: `crates/ctrlgit-core/src/ops/submodule_push.rs:147` (`submodule_commits(&sub,
  &commits)?` in `unpushed_at`); `crates/ctrlgit-ui/src/app/submodule_push.rs:220-226`
  (`before_push` spinge come se il controllo non ci fosse).
- **Cosa succede**: un sottomodulo il cui `.git` punta a un clone che non c'è più (proprio lo
  stato che lascia A1): `git for-each-ref` lì fallisce, il `?` fa fallire tutto
  `unpushed_submodules` e il push del padre parte senza domanda, anche se un altro sottomodulo ha
  un commit su nessun remote. `git push --recurse-submodules=check` nello stesso stato salta
  quello illeggibile e rifiuta per l'altro (il test lo verifica).
- **Riproduzione**: `a_submodule_that_cant_be_read_does_not_stop_the_check_of_the_others`.
- **Correzione proposta**: un sottomodulo illeggibile si salta con un `log::warn` come fa git, o si
  nomina nella domanda come "non controllato"; mai far cadere il controllo intero.

### A3. La cartella di *Ctrl+O* arriva sotto un dialogo e il dialogo agisce sull'altro repository

- **Dove**: `crates/ctrlgit-ui/src/app/messages.rs:1092-1103` (il ciclo su `folder_pick_rx` chiama
  `open_picked_folder` senza guardare `something_on_top`); `app/repo_tabs.rs:677-689` (al cambio di
  repository si chiudono solo `DestructiveConfirm`, `ForcePushConfirm`, `ReplaceRemote`,
  `PushRejected`); `:408-411` (`take_trust_check` aspetta solo `prompt_modal`); `:461-466` (le
  cartelle trascinate sono già fermate).
- **Cosa succede**: *Ctrl+O* apre il selettore di cartelle del sistema su un thread (`dialog.rs:75`),
  e la finestra di CtrlGit resta usabile. Si apre *Delete Submodule…* di `deps/lib` nel repository
  A; il dialogo legge A e non trova lavoro da perdere. Nel selettore si sceglie B, che CtrlGit
  conosce già (fidato, o con una scheda): B si apre sotto il dialogo, che resta, e *Delete
  Submodule* gira su `self.repo_root`, cioè B. Nella prova B ha lavoro non committato in
  `deps/lib/lib.txt`: "Deleted submodule 'deps/lib'", e il file non c'è più.
- **Riproduzione**: `adv_a_folder_picked_under_a_dialog_does_not_hand_it_another_repository`.
- **Correzione proposta**: con un dialogo aperto, tenere la scelta finché si chiude (o rifiutarla
  con la frase delle cartelle trascinate); al cambio di repository chiudere o mettere da parte ogni
  dialogo che parla del repository lasciato; `take_trust_check` che aspetta `something_on_top`. La
  correzione di fondo è il passo 3 della ristrutturazione (sezione 12): ogni dialogo porta la radice
  di cui parla.

## 4. Medi e bassi: correzioni proposte

- **M1**: decidere se un repository bare in una cartella non tracciata si tiene come i repository
  rotti; se sì, riconoscerlo nella visita (`HEAD` valido, `objects/`, `refs/`, come
  `is_git_directory`). Test `probe_a_bare_repository_in_an_untracked_folder`.
- **M2**: passare gli interruttori `hook.<nome>.enabled=false` nell'ambiente
  (`GIT_CONFIG_KEY_n`/`GIT_CONFIG_VALUE_n`, c'è già `askpass::add_config_entry`), che accetta `=`
  nella chiave (verificato con Git 2.54). Test
  `area3_a_config_hook_named_with_an_equals_sign_stays_off_without_hooks` (con `CTRLGIT_TEST_GIT`).
- **M3**: con Git 2.54 e un comando che scende nei sottomoduli (push con recurse, `submodule
  update`), leggere anche gli `hook.*.event` dei sottomoduli attivi, solo per un comando senza hook;
  o dirlo prima. Test `area3_a_submodules_config_hook_stays_off_in_a_push_without_hooks`.
- **M4**: `UntrackedKept` anche in `checkout_with_autostash`; decidere "applicato" dai file che
  erano puliti prima del pop e non lo sono dopo, non dal confronto con l'albero dello stash. Test
  `area3_a_checkout_with_autostash_says_the_tracked_changes_came_back`,
  `area3_finish_says_the_tracked_changes_came_back_on_a_branch_that_changed_them_too`.
- **M5**: `symlink_metadata` e `is_file()` su `.git` prima di leggerlo (come `read_gitfile_gently`
  di git), letture limitate per `.git`, `commondir` e `config`. Test
  `area4_status_with_an_embedded_repository_whose_git_is_a_fifo_answers`.
- **M6**: quando l'apply diretto fallisce, `git apply --reverse --check`: se riesce, "le modifiche
  della patch ci sono già: niente applicato", in `apply_patch` e in `check_patch`. Test
  `flowb_apply_patch_already_applied_says_nothing_changed`.
- **M7**: i messaggi dei job di `half_done` (e ogni frase di CtrlGit sui conflitti di uno stash)
  restano come sono, senza `conflict_stop_message` (un marcatore come `INTEGRATE_STOPPED`, o un
  `JobFollowUp`). È la stessa classe del punto 12 della fase 7, che copriva Stage, Unstage e
  Discard. Test `flowb_finish_after_a_cancel_whose_autostash_conflicts_is_undone`.
- **M8**: chiedere il fuoco per il Cancel finale nel primo frame con la risposta. Test
  `e2e_flowa_enter_cancels_the_submodule_dialogs_once_read`.
- **M9**: prima di toccare un file, i non tracciati che il checkout sovrascriverebbe
  (`read-tree -n -m -u`, o `ls-tree` del commit): rifiutare dicendolo, o accendere la casella con
  il perché; un errore dopo diventa `PartlyDone` con ciò che è già andato. Test
  `e2e_flowa_discard_submodule_changes_stopped_by_an_untracked_file_in_the_way`,
  `e2e_flowa_a_cancelled_submodule_update_is_put_right_from_the_app`.
- **M10**: una `ScrollArea` con `max_height` attorno al testo e alle note, i bottoni fuori. Test
  `e2e_flowa_discard_questions_with_every_note_fit_a_small_window`.
- **M11**: la risposta sa se c'era un dialogo (un flag di `apply_answer`, letto al posto di
  `app.prompt_modal`); nessuna seconda lettura dello stesso tipo mentre la prima è in corso (come
  `discard_submodules_read`); `offer_modal` scarta una domanda dello stesso tipo già a schermo o in
  coda; `focus_now` legato all'istanza del dialogo, non al titolo. Test
  `adv_delete_pressed_twice_asks_to_drop_once`, `adv_undo_stash_apply_double_clicked_asks_once`.
- **B1**: lo stesso controllo `taken` di `trash_before_restoring`. Test
  `bin_refusing_halfway_says_which_files_it_took`.
- **B2**: visitare solo ciò che `clean` vede (`ls-files --others --exclude-standard --directory`
  per cartella) o saltare le ignorate. Test `probe_cost_of_the_walk_through_an_ignored_folder`.
- **B3**: "(in the Trash)" solo se il Cestino ha preso qualcosa. Test
  `probe_partly_done_says_in_the_bin_when_nothing_went_there`.
- **B4**: calcolare `added` anche con `.` e passarlo al `clean -f -x`. Test
  `probe_discard_all_of_a_staged_ignored_file_bin_off`.
- **B5**: senza merge base, candidati i rami il cui ultimo reflog è del drop entro
  `SAME_MOVE_SECONDS` e il cui valore precedente è in `before`. Test
  `undo_of_a_drop_of_the_root_commit_puts_the_stacked_branch_back_too`.
- **B6**: dire che la storia va in `.git/modules/<nome>` come fa git e offrire di cancellarla. Test
  `deleting_a_submodule_with_its_git_folder_inside_keeps_its_history_in_the_git_directory`.
- **B7**: un comando *Git: Retry Without Hooks* quando la nota ha un retry.
- **B8**: una nota nel dialogo, con *Stage .gitmodules* accanto.
- **B9**: senza impostazione, `Ok(None)` invece dell'avviso, o il nome codificato come git
  (`modules/lib%2fa`) con gli stessi controlli. Test
  `a_deinitialized_submodule_with_clone_paths_still_has_its_clone`.
- **B10**: decidere per nome (il `core.worktree` del clone, o le `.gitmodules` degli altri
  worktree). Test `deleting_a_moved_submodule_in_a_worktree_keeps_the_main_checkouts_settings`.
- **B11**: per le righe gitlink dichiarate, il valore di `submodule_digest`; misurare
  `has_no_commit_yet` su Windows con l'antivirus.
- **B12**: prendere i nomi anche dagli `hook.<nome>.enabled=true` locali sopra un `false` globale.
  Test `area3_a_users_hook_turned_on_by_the_repository_is_listed`.
- **B13**: contare `conflict_editor` in `view_to_close` e chiudere il merge tool con i tasti
  indietro (passando da `unsaved_work`). Test
  `area4_back_in_a_submodules_merge_tool_closes_it_before_going_to_the_parent`,
  `area4_alt_left_in_a_submodules_merge_tool_closes_it_before_going_to_the_parent`.
- **B14**: azzerare `editor_revision_read` al clic su una riga, o ricordare il `diff_request_id`.
  Test `area4_a_row_clicked_while_a_links_file_is_read_keeps_its_diff`.
- **B15**: su Unix aprire con `O_NONBLOCK | O_NOFOLLOW` e poi `fstat`.
- **B16**: su macOS il confronto senza maiuscole di Windows, o scriverlo nella guida.
- **B17**: l'id corto nella riga quando due stash hanno lo stesso messaggio, e nel tooltip. Test
  `flowb_an_autostash_with_the_message_of_another_stash_is_told_apart`.
- **B18**: mettere da parte il dialogo aperto prima di *Quit CtrlGit?* e ridarlo su *Stay*. Test
  `flowb_stay_on_quit_keeps_the_dialog_that_was_open`.
- **B19**: `changes == None` vuol dire "non letto": dirlo ("unless it has uncommitted changes") o
  leggere prima. Test `e2e_flowa_discards_keep_the_work_of_an_ignore_dirty_submodule`.
- **B20**: passare alla domanda la fiducia già letta e spegnere la voce con il motivo. Test
  `e2e_flowa_an_untrusted_nested_repository_through_every_action`.
- **B21**, **B22**: `is_absolute` prima del trim; il percorso occupato detto nel dialogo (una
  lettura quando cambia il testo); "Submodule '{da}' moved to '{a}'". Test
  `e2e_flowa_edit_submodule_path_checks`.
- **B23**: il menu del sottomodulo per le righe gitlink, le voci dei file spente. Test
  `e2e_flowa_file_menu_entries_on_gitlink_rows`.
- **B24**: quando la discard sarà rifiutata, nessun'altra nota. Test
  `e2e_flowa_a_refused_discard_promises_nothing_else`.
- **B25**: in roadmap.

### Voci della roadmap ricontrollate sul codice nuovo

Tutte **ancora così**, salvo dove è scritto:

- *Repository embedded: quel che resta dopo la fase 2*: ancora così per la conferma, che nomina
  solo le righe `?` con `/` (`prompt_modal.rs:780`); **corretto** il sotto-punto "`discard_files`
  verso HEAD di un embedded in stage dice Nothing was discarded" (ora "Discarded the other
  changes, but 'emb' is an embedded repository…", test
  `roadmap_discard_files_of_a_staged_embedded_repository`).
- *Discard all changes* e i file in stage di un repository rotto; un repository rotto sotto una
  cartella dal nome non UTF-8; *Discard all* con un HEAD senza file: riprodotti di nuovo
  (`roadmap_*` in `flows_area1.rs`).
- Più di qualche centinaio di repository rotti sotto un percorso; scansioni O(modifiche ×
  sottomoduli) a ogni refresh (non peggiorate).
- Il controllo prima del push che legge `.gitmodules` dalla working tree (anche ai livelli sotto);
  il controllo in un clone shallow del padre (il caso normale funziona come git:
  `a_shallow_parent_is_checked_as_git_checks_it`; A2 è un altro modo in cui un errore fa partire il
  push senza controllo); il menu di un annidato non fidato; `read_submodules`; il push HTTP che
  cade con "Everything up-to-date".
- Il rifiuto di un hook impostato nelle impostazioni non riconosciuto (in più la palette dice
  "This repository runs no hooks", `command_palette.rs:976`, e nasconde *Continue Without Hooks*);
  una domanda di git aperta dopo *Cancel*; fiducia e config condivisa; undo di un drop e rami senza
  reflog.
- *Open in <tool>* per un link in conflitto; marcatori di conflitto non visti in casi limite; il
  difftool con molti file; il rifiuto di un percorso con `:`; il menu dei rami troncato.

## 5. Percorsi dell'utente

Due revisori hanno guidato tutta l'app con test e2e headless (32 test): la finestra vera non è
servita, quello che hanno trovato si vede in headless.

- **A (discard, stage, sottomoduli e annidati)**: 17 test, 9 falliscono (M8, M9, M10, B19–B24).
  Reggono: *Discard all* del grafo dal menu della riga WIP con annidato, embedded e repository
  rotto (la domanda li nomina; Cancel, Esc ed Enter non toccano nulla; confermata tiene tutti e
  tre); *Discard All Unstaged* ripetuto ("Nothing was discarded" la seconda volta); un
  sottomodulo `ignore=all` mai messo in stage da nessuna delle tre strade; *Move* e poi *Delete*
  con il clone; *Discard Submodule Changes* con Esc durante la lettura, `exercise_window`,
  `Ctrl+Tab` e cambio di scheda; *Push Submodules First* rifiutato, irraggiungibile e annullato (il
  padre mai spinto); *Sync URL* e *Edit Submodule* con input sbagliati; menu e pannelli degli
  annidati senza commit; il filtro di un annidato non fidato mai eseguito.
- **B (stash, hook, conflitti, Markdown e schede)**: 15 test, 5 falliscono (M6, M7, B17, B18 e
  l'hook dalla config, in roadmap). Reggono: *Undo Stash Apply* con file cancellati, aggiunti e
  modificati, e Invio che tiene tutto; il checkout annullato detto dopo un cambio di scheda; Esc su
  *Checkout Cancelled*; `git am` di patch già applicate; conflitti con link (link contro link,
  file contro link); un pull con rebase fermato da un hook in un'altra scheda e *Continue without
  hooks*; un push rifiutato in una scheda del menu delle schede nascoste; l'anteprima Markdown con
  un'immagine dentro un link, il tasto indietro e `Alt+←`, il link a un sorgente e l'occhio.

## 6. Passata avversaria

Un subagente su Fable 5.2, per ultimo, con il registro di tutti i punti degli altri nove: doveva
trovare solo ciò che mancava, mirando alla semantica di egui, allo stato nel tempo, alle
interazioni tra funzioni cambiate in fasi diverse e alla tastiera. Due punti nuovi, riprodotti con
tre test e2e su tutta l'app (`flows_adv.rs`): **A3** (la cartella di *Ctrl+O* sotto un dialogo) e
**M11** (la domanda letta su un thread chiesta due volte). Limiti verificati di A3: un repository
mai visto non passa (la fiducia aspetta che il dialogo si chiuda), il sottomodulo aperto dopo
l'inizializzazione nemmeno; `Ctrl+Tab`, il tasto indietro, la palette e il trascinamento sono già
fermati. Letti sul codice e non provati: gli altri dialoghi che restano sopra il repository nuovo
(*Deinit*, *Delete All Branches/Tags*, *Clean Up Branches*, *Delete Remote Branch/Tag*, *Abort*,
*Checkout Cancelled*, dove *Finish* fa il checkout del nome nel repository nuovo).

Reggono (letti sul codice, uno provato con git): i dialoghi sovrapposti e i tasti (`dialog_on_top`,
askpass prima delle scorciatoie), le risposte di un altro repository scartate da `read_then`,
`pending_modal` svuotato al cambio di repository, `without_hooks` per thread, il Cestino che non
sposta mai la cartella di un sottomodulo, `--no-recurse-submodules` in ogni restore, checkout e
clean dei discard, di *Put Back* e di *Undo Stash Apply*.

## 7. I test di questa review

I test esplorativi sono in `docs/reviews/CODE_REVIEW_2026-11-26_tests/` (`core/` ed `e2e/`):
`flows_sec.rs`, `flows_area1.rs`, `flows_area2.rs`, `flows_area3.rs`, `flows_area4.rs` e
`flows_gitsem.rs` del core (un binario ciascuno: `cargo test -p ctrlgit-core --test flows_<x>`),
`flows_area4.rs`, `flows_flowa.rs`, `flows_flowb.rs` e `flows_adv.rs` e2e (dichiarati in `e2e_tests/mod.rs` come
`#[cfg(flows_<x>)] mod flows_<x>;`, compilati con `--cfg flows_<x>`). Ogni fase di correzione
prende il test del suo punto come test di regressione.

## 8. Finestra vera

Non usata: i percorsi dell'utente hanno visto tutto in headless, e le misure dei dialoghi alla
finestra minima (M10) vengono dai test e2e.

## 9. Prestazioni

Benchmark in release su questa macchina, a macchina ferma (dopo tutti i revisori, carico 1–4),
`78a153f` (sorgenti estratti con `git archive`) e `7c1bde4` (un worktree), ognuno con la sua
cartella target e i crate ricompilati dai suoi sorgenti (controllato nel log: la prima build
aveva preso i binari della checkout principale, trappola nota), alternati, tre lanci ciascuno.
Repository generati da `scripts/bench_repos.py` (`history`, `compare`, `conflicts`, `sparse`, e
`compare` con 25 000 file per il discard), configurazione isolata; l'anteprima Markdown sul
`CHANGELOG.md` di `78a153f` per tutti e due. Minimo e massimo dei tre lanci.

| Misura | `78a153f` | `7c1bde4` | |
| :--- | :--- | :--- | :--- |
| refresh incrementale (tick idle) / status (`bench_workflows`) | 71,0–71,9 / 60,6–61,8 ms | 71,6–77,0 / 61,1–65,1 ms | invariati (un lancio a 77, con il carico a 4) |
| liste, commit larghi e diff da 100k righe: idle / scroll (`bench_workflows`) | 0,87–1,65 ms | 0,87–1,60 ms | invariati |
| memoria alla fine di `bench_workflows` | 33,1–34,4 MB | 33,3–34,2 MB | invariata |
| status di un checkout sparse (`bench_status`) | 24,6–25,2 ms, 0 processi | 24,5–24,9 ms, 0 processi | invariato |
| grafo da 30 000 commit: idle / scroll / fino alla fine | 0,94–1,02 / 1,13–1,35 ms / 514–528 ms | 0,94–1,00 / 1,13–1,17 ms / 507–527 ms | invariati |
| grafo: heap alla fine | 41,7 MB | 41,7 MB | invariato |
| sidebar (`bench_sidebar`): frame con le sezioni aperte | 0,96–1,01 ms | 0,97–0,99 ms | invariato |
| Compare, 5 000 file: scroll / salto fino alla diff / tutti i file | 0,69–0,70 / 4,70–4,88 / 1,30–1,31 ms | 0,69–0,70 / 4,66–4,75 / 1,28–1,32 ms | invariati |
| conflitto da 20 000 righe: idle / scroll dell'output / scegli e vai al successivo | 2,83–2,87 / 3,18–3,21 / 28,7–28,9 ms | 2,84–3,11 / 3,21–3,48 / 28,8–29,4 ms | invariati salvo un lancio (+8%, lo stesso giro con il carico a 4) |
| anteprima Markdown del `CHANGELOG.md`: idle / scroll / salto a un titolo | 0,34 / 0,62–0,63 / 0,35–0,36 ms | 0,34–0,36 / 0,62 / 0,36–0,38 ms | invariati |
| barra delle schede: 3 / 40 / 100 schede (`bench_repo_tab_bar`) | 15–16 / 35–36 / 54–55 µs | 15–16 / 26–27 / 28–29 µs | **−28% / −47%** (fase 7 della review del 25/11) |
| tick idle con lo stato dei sottomoduli letto (`bench_submodules`, 6 da 5 000 file) | 51,2–57,2 ms, 0 processi | 56,0–58,5 ms, 0 processi | +2–9%, dentro la dispersione di `78a153f`: da riguardare con B11 |
| *Discard all*, 20 000 file cambiati e 5 000 nuovi, Cestino acceso (`bench_discard`) | 4,20–4,41 s, **7 processi git** | 4,14–4,35 s, **9 processi git** | tempo invariato su Linux; due processi in più (la ricerca dei repository rotti e `ls-files --stage`) |

Tutti i frame restano sotto il budget di 4 ms. Niente è peggiorato in modo ripetibile. Due cose
da tenere d'occhio, che su Linux non si vedono: i due processi git in più di *Discard all* (su
Windows con l'antivirus ognuno costa decine di millisecondi) e la visita di `broken_repositories`
nelle cartelle non tracciate e ignorate (B2: 93 ms per 10 000 cartelle su Linux); il passo 1 della
ristrutturazione (sezione 12) li riunisce in una lettura sola.

## 10. Documentazione

Un revisore (Sonnet) ha confrontato `README.md`, `docs/USER_GUIDE.md`, `docs/ARCHITECTURE.md` e
`CHANGELOG.md` con il codice cambiato; ricontrollati da chi scrive. Tutti bassi:

| # | Dove | Cosa | Correzione |
| :--- | :--- | :--- | :--- |
| D1 | `docs/ARCHITECTURE.md:266` | "Settings → Integrations": la pagina è "Cloud & Forge Integrations" (`settings/mod.rs:91`) | il nome della pagina |
| D2 | `CHANGELOG.md:364` | "Move Submodule…" è un menu che non esiste: è il *Path* di *Edit Submodule* (`app/submodules.rs:89`) | "Changing a submodule's Path (Edit Submodule) leaves…" |
| D3 | `CHANGELOG.md:321` | *Also delete its untracked files*: la casella è "Also delete its N untracked file(s) and folder(s)" (`app/submodules.rs:989`) | il testo della casella |
| D4 | `CHANGELOG.md`, *Fixed* | voci su funzioni solo in `[Unreleased]` (*Submodule Commits Not Pushed*, *Replace the Remote Branch*, il conteggio del rifiuto di *Force with Lease*) scritte come correzioni | fonderle nella voce *Added* |
| D5 | `CHANGELOG.md` (circa :560) | una riga vuota tra due voci della lista | toglierla |
| D6 | `README.md:220`, `:223`, `:245` | tre righe per gli stessi tasti (`Alt+←`, tasto indietro), con nomi diversi da quelli del pannello *Shortcuts* (`settings/shortcuts.rs:157`, `:163`) | i nomi del pannello, o una riga sola |

Giusti: il default dei 5 secondi dei sottomoduli, tutte le frasi citate in corsivo (cercate nel
codice), le costanti (limiti del Markdown, di Mermaid e degli SVG, attese di *Cancel*, tetto di
*Undo Stash Apply*), le scorciatoie, i moduli nuovi in `ARCHITECTURE.md`, i nomi dei menu.

## 11. Cosa non si è potuto controllare

- macOS a run time (solo clippy): B16 è dedotto dal codice.
- Windows con l'antivirus aziendale: i costi di B2 e B11.
- La finestra vera su Windows (W4, W7 della review del 25/11, in roadmap).
- Account e servizi veri: nessun punto di questa review li tocca.

## 12. Piano di correzione

### Lettura d'insieme: perché ogni review trova ancora qualcosa

Matteo ha chiesto (27/11) se il ripetersi delle review con punti nuovi non sia un problema
strutturale. In parte sì, e i punti di questa review dicono quale parte:

- **Le protezioni sono sparse per strada.** Dei 6 critici, tre sono in codice di prima (C2, C3, C4:
  la fiducia e i discard, visti per intero solo ora); due sono la regola dei repository rotti, data
  dalla fase 7 ai discard e non all'autostash e a *Put Back* (C5, C6); uno solo è un errore nuovo
  (C1). La working tree la cambiano sei `git clean`, `restore -- .`, `checkout -- .`, `stash -u`,
  *Put Back*, il Cestino e `deinit`, e ognuno tiene per conto suo annidati, embedded, rotti, bare,
  *assume-unchanged*, ignorati e sottomoduli: ogni protezione nuova lascia fuori una strada.
- **La passata avversaria lo conferma fuori dai discard.** A3 e M11 sono la stessa forma nei
  dialoghi: al cambio di repository si chiudono quattro tipi di dialogo, le cartelle trascinate
  sono fermate e quelle di *Ctrl+O* no, e i controlli "answer the dialog open first" non
  scattano mai perché il dialogo è tolto prima. Le protezioni sono per tipo e per strada, non legate
  al repository di cui il dialogo parla.
- **La fiducia è una lista nera**: `credential.helper`, `core.worktree` e `pushurl` si aggiungono
  a `filter.*` e `pushRemote` delle review precedenti. Una lista di chiavi pericolose non si chiude.
- **Il processo aggiunge il resto**: fasi in parallelo sugli stessi file del core, unite dopo,
  con contro-revisioni che guardano una fase sola (le due unioni del 26/11 hanno prodotto due
  difetti nuovi), e l'area dei sottomoduli e degli annidati cresciuta caso per caso.

La ristrutturazione che toglie la causa è la prima voce della sezione 1, *Alta priorità*, di
`docs/ROADMAP.md`, in quattro passi: un solo modulo per ciò che cancella o riscrive la working
tree, fiducia a lista bianca con `--end-of-options`, dialoghi legati al loro repository, test di
invarianti generati; e un freno alle funzioni nuove su sottomoduli e annidati finché non ci sono.
Per scelta di Matteo (27/11) i passi 1 e 3 si fanno prima della release, come fasi 2 e 4 di questo
piano: correggere C4, C5, C6 e M1, o A3 e M11, strada per strada sarebbe ripetere lo schema e
buttare quel lavoro dopo. I passi 2 e 4 restano nella roadmap, dopo la release.

### Decisioni prese

- 27/11/2026: tutte le fasi 1–8 prima della release 0.25.0, come per il piano dopo la review
  ("fai tutto… non tralasciare niente", Matteo, 26/11).
- 27/11/2026: M1 è deciso dalla scelta del 26/11 sui repository rotti ("tenerla e nominarla":
  CtrlGit non cancella repository): un repository bare in una cartella non tracciata resta fuori
  da `git clean` e dal Cestino, ed è nominato.
- 27/11/2026: i passi 1 e 3 della ristrutturazione ora, come fasi 2 e 4; i passi 2 e 4 dopo la
  release (Matteo, "Passi 1 e 3 ora").
- 27/11/2026: due ondate, perché le fasi in parallelo non toccano gli stessi file del core: ondata
  1 le fasi 1, 2, 3, 4 e 6; ondata 2 la fase 5 (tocca `git/exec.rs` come la 1 e `ops/branch.rs`
  come la 2) e la 7; poi la 8.
- 27/11/2026: M9, *Discard Submodule Changes*: la casella *Also delete its … untracked* non si
  accende mai da sola; con un non tracciato in mezzo al checkout del commit registrato il dialogo
  lo nomina e il bottone resta spento con il perché finché l'utente non la accende (Matteo,
  "Spenta, bottone spento").

### Fasi

Una fase, un commit. I test esplorativi del punto diventano i test di regressione della fase;
ogni fase ha la sua contro-revisione. Nessuna correzione prima della risposta di Matteo. Le fasi
non toccano in parallelo gli stessi file del core.

| Fase | Punti | Cosa | Stato |
| :--- | :--- | :--- | :--- |
| 1 | C1, C2, C3, B12 | **Fiducia ed esecuzione di comandi**: nessun `trim` sugli URL e `--end-of-options` prima di ogni argomento che viene dalla config; `credential.helper` che non è un nome semplice conta come comando; `core.worktree` che non porta alla cartella aperta chiede la fiducia (o `GIT_WORK_TREE` fisso); un hook globale riacceso dal repository è elencato | **fatta (27/11/2026)**: C1 `fetch_push_target` passa l'URL di push come git lo dà (solo il fine riga tolto) dopo `--end-of-options` (provato con Git 2.54, 2.55, 2.56), e la fiducia elenca `remote.*.url`/`pushurl` e `url.*.insteadOf`/`pushInsteadOf` (valore o base) che, tolti gli spazi, iniziano con `-`; C2 un `credential.helper` conta se non è un nome semplice (`[A-Za-z0-9._-]+` com'è scritto; solo `cache --timeout=<n>` passa, `store --file`/`cache --socket` contano), e contano gli `alias.credential-*`, `alias.remote-*`, `alias.lfs` del repository (git li esegue quando il programma manca); C3 ogni `core.worktree` proprio (anche sotto un include, che git non legge; per un worktree collegato solo il suo `config.worktree`) che non porta alla cartella aperta è elencato con la cartella a cui porta; B12 elencato l'hook dell'utente riacceso dal repository con `hook.<nome>.enabled` e, con Git 2.56, con `hook.<evento>.enabled`, i booleani letti come git (`0x0`, `0k`, vuoto, chiave da sola). La domanda mostra chiave e valore come per le altre chiavi. Test: `sec_a_push_url_with_a_leading_space_…` (`test_push_ops.rs`), `sec_a_credential_helper_without_a_path_…`, `sec_a_working_tree_set_elsewhere_…`, `area3_a_users_hook_turned_on_by_the_repository_is_listed`, `a_linked_worktree_of_a_submodule_is_not_said_to_work_elsewhere` (`repo_trust.rs`) e 3 unitari in `trust.rs`; rossi su `d0781d5`, i casi della contro-revisione rossi sulla prima correzione, tutti verdi dopo. `verify`: fmt e clippy puliti su Linux, `aarch64-apple-darwin`, `x86_64-pc-windows-msvc`; suite 2376 passati, 2 falliti, 27 ignorati in 538 s (carico 18 su 6 core: `fd_long_name_dialogs_at_the_narrowest_window` e `e2e_a_nested_repository_with_no_commit_has_its_menu_off_before_its_panel_is_read`, e2e fuori da questa fase, verdi rilanciati da soli). Contro-revisione (subagente, due passate): l'include di `core.worktree`, il falso positivo del worktree collegato di un sottomodulo, l'alias dell'helper, l'interruttore per evento di Git 2.56 e i booleani di git, tutti corretti con un test; nessuna regressione nella seconda passata. Aperti, poi corretti nella fase 5b salvo l'ultimo: con la fiducia data, `trash_before_discarding` (`ops/index.rs`, fase 2) sposta ancora `root/<file>` e non il file della `core.worktree` che git cancella; `source_runs_on_status` (`ops/nested.rs`) non conta un `hook.<nome>.enabled` come hook che gira sullo status di un annidato; il titolo della domanda (`app/prompt_modal.rs`) dice "run these commands" anche per `core.worktree`; `--end-of-options` dappertutto resta il passo 2 della ristrutturazione |
| 2 | C4, C5, C6, M1, B1, B2, B3, B4 | **Un solo modulo per ciò che cancella o riscrive la working tree** (passo 1 della ristrutturazione, scelta di Matteo del 27/11): `clean`, `restore -- .`, `checkout -- .`, `stash push -u`, *Put Back*, *Undo Stash Apply* e il Cestino passano da un modulo che riceve cosa si vuole scartare, calcola cosa andrebbe perso e tiene in un posto annidati, embedded, rotti e bare (M1: tenuti e nominati), file *assume-unchanged*, ignorati, sottomoduli e worktree; conferma e messaggio dalla stessa lettura; un divieto in `clippy.toml` (o un test che cerca le chiamate) fuori dal modulo; un primo test di invarianti sui casi di questa review; il Cestino che rifiuta a metà, "(in the Trash)" solo se vero, la visita senza le cartelle ignorate, il file ignorato in stage | **fatta (27/11/2026)**: il modulo è `ops/working_tree_guard.rs` (un `Guard` per azione); ci passano i discard di `ops/index.rs`, *Put Back*, l'autostash, *Undo Stash Apply*, `ops/restore.rs` e il Cestino. C4: i file *assume-unchanged* esclusi da `restore`/`checkout` di una cartella o di `.` (letti prima del `reset`); C5: l'autostash rifiutato, con il motivo, se ci sono repository rotti o bare in una cartella non tracciata o file *assume-unchanged* con modifiche; C6 e M1: rotti e bare tenuti fuori da `clean` e dal Cestino e nominati, anche dati file per file e con i file in stage; B1: il Cestino nomina ciò che ha preso; B2: la visita salta le cartelle ignorate (in process con gix, o un `ls-files --ignored`); B3: "(in the Trash)" solo se vero; B4: `clean -f -x` dei file aggiunti anche con `.`. Divieto: `tests/working_tree_rewrites.rs`; invarianti: `tests/discard_invariants.rs`; regressione: `tests/discard_protections.rs` (21 test, 20 rossi su `d0781d5`). Contro-revisione: 6 perdite trovate e corrette (file di un bare dati come righe, *assume-unchanged* con modifica in stage, nomi strani nell'autostash, cartelle non UTF-8, il Cestino attraverso un link, file in stage di un rotto in una cartella). Aperti: `ops/submodule.rs` in eccezione (fase 3; `discard_submodule_changes` non nomina i repository tenuti); la conferma legge ancora la lista; vedi la roadmap |
| 3 | A1, A2, M9, B6, B8, B9, B10, B21, B22 | **Sottomoduli**: il clone di un sottomodulo solo se è una Git directory e non contiene quello di un altro; un sottomodulo illeggibile saltato e nominato, mai il controllo intero; *Discard Submodule Changes* che controlla prima i non tracciati in mezzo e dice ciò che ha fatto; la storia di un `.git` interno; prerequisiti di `.gitmodules` detti prima; `submodulePathConfig`; per nome nei worktree; il *Path* di *Edit Submodule* | fatta (27/11/2026): un clone è tale solo se è una Git directory, rifiutato dentro un altro clone o se ne contiene uno (nomi del `.gitmodules` e della config); senza `submodule.<nome>.gitdir` la cartella che git riprende (`lib%2fa`, codifica verificata con git 2.56); il `.git` interno detto e cancellabile dopo il `deinit`; impostazioni tenute per nome negli altri worktree; il sottomodulo illeggibile saltato e nominato *not checked*, il controllo fallito chiede invece di spingere; i non tracciati in mezzo trovati prima (`diff --raw --diff-filter=A`), nominati nel dialogo, la casella che non si accende mai da sola e il bottone spento con il perché finché non la si accende (decisione di Matteo del 27/11: "Spenta, bottone spento"), rifiuto prima di toccare file, `PartlyDone` dopo; *Stage .gitmodules* nei dialoghi; il *Path* assoluto rifiutato, quello occupato detto, "moved to" giusto; B3 con `put_back_discarded_submodules_in` (la chiamata da `ops/index.rs` è della fase 2). 14 test nuovi, 11 provati rossi sul codice di prima (gli altri usano funzioni nuove), tutti verdi dopo |
| 4 | A3, M11, M8, M10, B13, B14, B18, B19, B20, B23, B24, B7 | **Dialoghi legati al loro repository** (passo 3 della ristrutturazione, scelta di Matteo del 27/11): ogni `prompt_modal` porta la radice di cui parla e le sue azioni girano su quella; un cambio di repository (scheda, *Ctrl+O*, trascinamento, sottomodulo aperto) mette da parte o chiude ogni dialogo dell'altro; la risposta letta su un thread sa se c'era un dialogo; e in più: il fuoco del Cancel dopo la lettura; la conferma che scorre alla finestra minima; il merge tool e i tasti indietro; la lettura di un link superata da un clic; *Quit CtrlGit?* che non perde il dialogo; le note che promettono il vero; le voci dei file sui gitlink; *Retry Without Hooks* nella palette | fatta (27/11/2026): i dialoghi portano la radice in cui si aprono, un cambio di repository chiude quello dell'altro e il suo `DialogRun` non gira altrove, *Ctrl+O*, `JobFollowUp::OpenRepository` e la fiducia aspettano il dialogo (A3); `answer_under_dialog` e `dialog_open`, `read_once_then`, `offer_modal` che scarta la domanda uguale, il fuoco per istanza (M11); il fuoco dopo la lettura (M8); la conferma che scorre (M10); i tasti indietro che chiudono il merge tool (B13); la lettura di un link superata da un clic (B14); `show_dialog_over` per *Quit CtrlGit?* (B18); le note che promettono il vero (B19, B24); *Stage as Embedded* spento per un annidato non fidato (B20); le voci dei file spente sui gitlink (B23); *Git: Retry Without Hooks* (B7). Test in `e2e_tests/dialogs.rs`, `changes.rs`, `conflicts.rs`, `markdown.rs`, `hooks.rs`. La contro-revisione non ha trovato strade per far agire un dialogo sul repository sbagliato; ha trovato *Quit CtrlGit?* premuto due volte, la risposta di *Test Patch* e dei selettori persa sotto *Quit*, le domande in coda scartate senza dirlo (corretti, con test). Quel che resta del passo 3 è nella roadmap |
| 5 | M2, M3, M4, M6, M7, B5, B17 | **Hook, stash e patch**: gli interruttori degli hook di Git 2.54 nell'ambiente e anche per i sottomoduli; l'autostash ripreso detto giusto; *Apply Patch* di una patch già applicata; i messaggi di *Finish* e *Put Back* tenuti come sono; Undo del drop della radice con i rami impilati; l'id di stash con lo stesso messaggio | fatta (27/11/2026): **M2** con Git 2.54 gli interruttori `hook.<nome>.enabled=false` vanno nell'ambiente (`askpass::add_config_entry`, dopo gli `envs` del chiamante), anche per i comandi costruiti a mano con `no_hooks_args` (riconosciuti dal `core.hooksPath` di `no_hooks_dir`); **M3** per push, `submodule`, fetch, pull o con `submodule.recurse` acceso anche i nomi dei sottomoduli estratti, a ogni livello (una `git config --get-regexp` per repository, solo con 2.54 e senza hook, tenuta 10 s); **M4** `checkout_with_autostash` dice *UntrackedKept* anche lui, e "applicato" si decide dai file dello stash puliti prima del pop e cambiati dopo, o tutti come nello stash (diff limitati ai file dello stash, `--ignore-submodules=dirty`); **M6** `git apply --reverse --check` dove la patch andrebbe (working tree, `--index`, `--cached` per *Apply as Commit*; come commit "Nothing to commit" solo se anche `apply --check --3way --cached` passa, senza 3-way l'errore dice che `git am` si fermerebbe); **M7** `conflict_stop_message` lascia com'è un messaggio che nomina un autostash tenuto (`AutostashName::named_in`), e i conflitti di *Finish*/*Put Back* lo nominano con l'id; **B5** senza merge base i candidati sono i rami `--no-merged <before>` (anche quello che `--update-refs` lascia sul commit vuoto della radice riscritta); **B17** l'id corto a destra della riga quando due stash hanno lo stesso titolo, sempre nel tooltip. Test: `area3_a_config_hook_named_with_an_equals_sign_…`, `area3_a_submodules_config_hook_…` (`config_hooks_git_versions.rs`, con `CTRLGIT_TEST_GIT`, ora uno alla volta: il test di prima rimetteva il git di sistema in parallelo), `area3_a_checkout_with_autostash_…` (`test_stash_ops.rs`), `area3_finish_says_…` e `an_autostash_whose_change_the_branch_already_has_is_said_applied` (`cancelled_checkout.rs`), `undo_of_a_drop_of_the_root_commit_…` (`drop_commits.rs`), `a_patch_already_applied_is_said_so_where_it_would_be_applied` e `a_series_already_in_the_branch_…` (`patch_files.rs`), e2e `flowb_apply_patch_already_applied_…` (`changes.rs`), `flowb_finish_after_a_cancel_…` (`jobs.rs`), `flowb_an_autostash_with_the_message_…` (`stash.rs`); gli 8 del piano rossi su `aaffca0`, i 3 della contro-revisione rossi sulla correzione prima, tutti verdi dopo (quelli degli hook con Git 2.54, 2.55 e 2.56). `verify`: fmt e clippy puliti su Linux, `aarch64-apple-darwin`, `x86_64-pc-windows-msvc`; suite 2451 passati, 0 falliti, 30 ignorati in 300 s. Contro-revisione (subagente, due passate): la patch controllata nella modalità sbagliata, una lettura di tutta la working tree prima di ogni pop, i sottomoduli letti per ogni comando senza hook, il ramo che ha già la stessa modifica, *Test Patch* come commit di una serie o senza le versioni di partenza, la lunghezza dei pathspec e i nomi non UTF-8: corretti, i primi con un test. Aperti: con Git 2.54 un fetch che entra nel clone di un sottomodulo non estratto non ne spegne gli hook per nome; Undo/Redo del drop della radice legge il reflog di ogni ramo fuori dalla storia di prima (un processo per ramo, solo in quel caso); l'id della barra laterale è di 7 caratteri, quello dello stato segue `core.abbrev` (ne è l'inizio); *Finish* con lo stash in conflitto resta un errore e non aggiorna i sottomoduli dopo il checkout (come prima) |
| 5b | U1–U5 e i resti delle fasi 1–4 e 6 | **L'unione dell'ondata 1** (contro-revisione dell'unione del 27/11, test `core/flows_crmerge.rs`): **U1** un `commondir` che c'è ma non si legge (oltre 1 MiB, non UTF-8) fa contare la fiducia come non letta, non come nessun hook (`git/gitdir.rs:74-85`, `trust.rs:155-170`: oggi un hook di `post-index-change` gira con `git status` senza domanda); **U2** `git_keeps_as_a_repository` d'accordo con git sul `.git` oltre 1 MiB (`ops/working_tree_guard.rs:637`: con il Cestino spento *Discard all* cancella la cartella); **U3** *Discard Submodule Changes* usa `kept_out` e `binned` di `DiscardedIn` e nomina ciò che il guard ha tenuto (`ops/submodule.rs:809`); **U4** "(in the Trash)" nei messaggi `Ok` solo se il Cestino ha preso qualcosa (`app/prompt_modal.rs:1151`, `:1197-1211`); **U5** il divieto di `tests/working_tree_rewrites.rs`: `deinit` e il Cestino di `ops/submodule.rs` dentro il guard, `submodule update --checkout` visto, eccezioni contate; la conferma di *Delete Submodule* conta ignorati e *assume-unchanged*. Resti: il Cestino con `core.worktree` e `hook.<nome>.enabled` in `source_runs_on_status` (fase 1); il titolo della domanda di fiducia per `core.worktree`; `ops/diff.rs:114-122` e il Save di `inspector/code_editor.rs:421-444` attraverso `open_regular_file_within` (fase 6); un sottomodulo illeggibile al secondo livello in *Push Submodules First* e il costo di `gitmodules_unstaged` (fase 3) | **fatta (27/11/2026)**: **U1** `gitdir::common_dir_unread` (un `stat`, mai un'apertura che aspetta): un `commondir` che c'è e non si legge fa elencare `hooks (could not be read…)`, e `source_runs_on_status` conta `hooks` come non letto; **U2** `git_keeps_as_a_repository` come `is_nonbare_repository_dir`/`read_gitfile_gently` di git (oltre 1 MiB, FIFO, link che non porta a nulla: git cancella, il guard tiene e nomina; apertura o lettura fallita: git tiene), `git_directory` con la risposta "non si sa" per un `commondir` non letto (tenuto nel dubbio), `HEAD` letto 255 byte senza aspettare, `is_a_linked_worktree` con `read_small_text`; **U3** *Discard Submodule Changes* raccoglie `kept_out` e `binned` di ogni `DiscardedIn`, nomina i repository tenuti (percorso dal padre) e dice il Cestino; **U4** `ops::Discarded { binned }` restituito da `discard_unstaged_files`, `discard_unstaged_changes`, `discard_all`, `discard_submodule_changes`: la UI dice "(in the Trash)" solo se vero; **U5** `deinit`, il Cestino del clone e `submodule update --checkout` in `ops/working_tree_guard.rs` (`deinit_submodule`, `bin_submodule_clone`, `put_submodules_back`), il divieto vede `--checkout`, nessuna eccezione senza conteggio; `submodule_uncommitted` restituisce `SubmoduleWorkLost` con ignorati e *assume-unchanged* con modifiche (anche dei sottomoduli annidati), detti nella conferma; *Deinitialize* dice che li cancella anche senza *Force*. Resti: il Cestino si rifiuta quando `git rev-parse --show-toplevel` non è la cartella aperta (un processo solo quando c'è qualcosa da spostare); `hook.<nome>.enabled` conta in `source_runs_on_status`; la domanda di fiducia dice "make Git work on the files of another folder" per `core.worktree`; `change_diff_size` legge dal file aperto da `open_regular_file_within`, il Save scrive attraverso `contained::open_regular_file_within_to_write` (nuova, `O_NOFOLLOW`/`O_NONBLOCK`, `fstat`, stesso dev/inode del walk; file nuovo con `create_new`); un sottomodulo illeggibile sotto un altro è saltato e nominato come al primo livello; `gitmodules_unstaged` misurato (1 000 righe 0,5 µs, 100 000 righe 0,19 ms, 1 000 000 righe 3,6 ms per frame) e tenuto in `SubmoduleEditor` per lista (indirizzo e lunghezza), riletto solo dopo un refresh. Test: in `repo_trust.rs`, `discard_protections.rs`, `submodule_management.rs`, `submodule_push.rs`, `working_tree_rewrites.rs`, `ops/nested.rs`, `e2e_tests/changes.rs`, `app/submodules.rs`, `app/prompt_modal.rs`, `inspector/code_editor.rs`; ognuno provato rosso rimettendo il codice di prima (U1, U2, U3, U4, U5 sui sorgenti di `aaffca0`, il Cestino con `core.worktree`, `hook.<nome>.enabled`, il secondo livello del push, e i casi della contro-revisione), verdi dopo; senza prova rossa solo ciò che usa funzioni nuove (`SubmoduleWorkLost`, `trust_question`, `work_lost_words`). Contro-revisione (subagente, due passate, git 2.56 vero): trovati e corretti con un test un `.git` cartella illeggibile preso per un file che git tiene (su Windows ogni cartella), un `HEAD` `ref:\f…` che git non prende, la storia di un sottomodulo annidato con il `.git` cartella cancellata da `deinit -f` (ora `absorbgitdirs` prima), un `commondir` o un file `.git` con uno spazio in fondo (hook e fsmonitor di un'altra cartella), la verifica di fiducia e `git clean` fermi per sempre su un `commondir` FIFO (ora nessun git parte, e il discard si rifiuta), il messaggio del Save che falliva; nessuna regressione nella seconda passata. `verify`: fmt pulito, clippy pulito su Linux, `aarch64-apple-darwin`, `x86_64-pc-windows-msvc`; suite 2461 passati, 0 falliti, 28 ignorati in 302 s (carico 3–7; un primo giro con carico 12–17 aveva 2 e2e di tempi fuori fase, verdi rilanciati da soli). Aperti: con *Also delete its clone* e il Cestino spento, la storia di un annidato con il `.git` cartella, spostata nel clone da `absorbgitdirs`, va con il clone (come i cloni annidati normali; prima andava comunque con `deinit -f`); *Deinitialize* con *Force* non dice cosa perde (un repository incorporato non tracciato dentro va con la sua storia, come con git); l'anteprima di *Discard Submodule Changes* elenca i file di un repository rotto che poi tiene (la conferma legge ancora la lista); `git/inproc.rs:1921` legge ancora il `gitdir:` di un annidato con `trim` (file non di questa fase) |
| 6 | M5, B11, B15, B16 | **Letture**: `.git` letto solo se è un file regolare e con un limite; apertura senza seguire link; il confronto senza maiuscole su macOS (o scritto); i costi di `working_digest` e `has_no_commit_yet` misurati | fatta (27/11/2026): **M5** `contained::read_small_file`/`open_regular` (apertura con `O_NONBLOCK`, `fstat`, solo file regolari, 1 MiB come `read_gitfile_gently`) per `.git`, `commondir`, `HEAD` e `config` in `git_reads_what_gix_does_not`, e anche in `resolve_git_dirs`, `history_fingerprint`, `read_head_branch`, `has_no_commit_yet` (`packed-refs`) e `detect_operation` (`sequencer/todo`): un sottomodulo con il `.git` FIFO bloccava ogni refresh (in v0.24.1, riga in *Fixed*); **B15** apertura `O_NOFOLLOW` (Windows `FILE_FLAG_OPEN_REPARSE_POINT`, riaperto per i reparse point che non sono link con lo stesso volume e indice), `O_NONBLOCK` tolto dopo il `fstat`, dev/inode confrontati con il walk e un secondo walk; **B16** su macOS il confronto per componenti in NFC e senza maiuscole (test della funzione su Linux, test con link veri solo macOS, clippy `aarch64-apple-darwin`); **B11** `working_digest` non rilegge la storia dei sottomoduli dichiarati (2 accessi invece di 4 per riga), `has_no_commit_yet` 3 accessi per annidato invece di 5 (+1 del `.git`); tick che cambia con 6 sottomoduli spostati e 20 annidati (benchmark nuovo in `bench_submodules`) 3,06–5,21 → 2,65–3,28 ms, il resto invariato nel rumore (carico 6–13). Test: `tests/git_files_not_waited_on.rs` e unitari in `contained`, `gitdir`, `repo`, rossi prima (per timeout) e verdi dopo. Restano: su Windows una cartella del percorso scambiata con un link tra walk e apertura; le aperture per percorso dopo `metadata_within` in `ops/diff.rs:114-122` e il Save in `code_editor.rs:421-444` (file non di questa fase: corretti nella fase 5b) |
| 7 | D1–D6 | **Documentazione** | fatta (27/11/2026): D1 il nome della pagina in `ARCHITECTURE.md`; D2 la voce di *Move Submodule…* diventa il *Path* di *Edit Submodule…*; D3 il testo della casella; D4 le tre voci di *Fixed* su funzioni non rilasciate fuse nelle loro voci (*Replace the Remote Branch*, il conteggio del rifiuto) o tolte di quella parte; D5 la riga vuota; D6 i nomi delle righe del README come il pannello *Shortcuts* (*Return to the Main Repository*, *Back to Graph*); la riga *Back Along the Preview's Links* resta, perché il pannello ce l'ha (il revisore la credeva doppia) |
| 9 | R1–R14 (sezione 13) | **Controllo prima della release** (scelta di Matteo del 27/11: correggere tutto prima): 9a il core, R1–R10 nel modulo delle cancellazioni (un file diventato cartella e il contrario con la regola di *Undo Stash Apply*, il Cestino e git che fallisce dopo, i bare danneggiati e quelli committati, i nomi non UTF-8, le cartelle tracciate con un `.git`, la lunghezza degli `-e`); 9b la UI, R11–R14 (il menu del trascinamento di un ramo e ogni menu dell'app nel modello dei dialoghi, le letture in corso per repository, il file scelto nel selettore per il suo dialogo, le domande in attesa alla chiusura di una scheda) | **9a fatta (27/11/2026)**: R1–R10 nel modulo (`InTheWay`, `Guard::before_discarding`, `Guard::before_a_restore`, `Guard::finish`; la regola di *Undo Stash Apply* ora è `in_the_way`), 16 test di regressione (rossi prima, verdi dopo) in `discard_in_the_way.rs`, `discard_protections.rs`, `ops/tests.rs`, e i casi in `discard_invariants.rs`; la contro-revisione (25 prove con git vero, ora `discard_in_the_way_probes.rs`) ha trovato 9 punti, corretti (un file al posto di un sottomodulo, nomi non UTF-8 nella cartella in mezzo, l'autostash su un file ignorato, cartella e suoi file dati insieme al Cestino, un conflitto lasciato da `--ignore-unmerged`, un file in stage dove git ha una cartella, cartelle di sole cartelle vuote, i non tracciati di una cartella tracciata prima del primo commit). fatta (27/11/2026): **9b** R11 il menu del trascinamento porta la radice, conta in `dialog_on_top` (`Ctrl+Tab`, *Ctrl+O*, `Alt+←`, la palette, le cartelle trascinate, la fiducia e i job aspettano; `Esc` lo chiude da solo), un suo `Run` di un'altra radice è scartato; `close_what_is_about_the_repository_left` (da `open_repository_now` e dove un repository lascia lo schermo senza un altro dopo) chiude dialoghi, quel menu, la palette e la sua scelta, *Create Pull Request*, *Search Code*, *Range-Diff*, *Sparse Checkout* e i popup di egui, nominandoli; *Save This Version As…* porta la radice; R12 `reads_in_flight` per `(radice, nome)`; R13 `DialogPickers` dice quale selettore un dialogo ha aperto, la scelta va solo al dialogo con quella radice e quel numero (a schermo o messo da parte, che tiene il suo numero in `pending_modal`), detta non usata se è chiuso; il selettore della cartella di clone e di Settings per chi l'ha aperto; R14 le domande del repository lasciato nominate prima di svuotare `repo_root` (chiusura della scheda con la successiva da verificare, ultima scheda tolta), e `show_pending_modal` nomina quelle che scarta. Contro-revisione (subagente): il selettore del template e della chiave di firma di Settings per il repository lasciato (riempiva il campo del successivo e *Apply Template to Current Repository* lo scriveva lì), i bottoni *Apply … to Current Repository* con i valori del repository lasciato mentre il nuovo si legge, il messaggio delle domande chiuse togliendo l'ultima scheda che ricompariva più tardi, un Esc che chiudeva il menu e *Search Code* insieme, *Create Pull Request* con la richiesta partita detta "unanswered", il numero dei dialoghi che tornava indietro: corretti, i primi quattro con un test rosso prima e verde dopo. Test in `e2e_tests/dialogs.rs` (12). Vedi la sezione 13 |
| 8 | tutto ciò che non è "fatto" | **Chiusura**: ogni punto non fatto o rimandato (B25, le voci della sezione 4 ancora aperte, la sezione 11) va nella sezione giusta di `docs/ROADMAP.md` con il riferimento a questa review; i test esplorativi non presi da nessuna fase restano in `docs/reviews/CODE_REVIEW_2026-11-26_tests/`; la riga di questa review in `docs/reviews/README.md`; poi la verifica su Windows sul `main` finale e `/release` | fatta (27/11/2026): gli aperti delle fasi in `docs/ROADMAP.md` (la voce della ristrutturazione, *Punti aperti delle correzioni della review 2026-11-26* in *Bassa priorità*, *Windows e macOS, le correzioni della review 2026-11-26* nella sezione 2; la voce degli embedded aggiornata); i test esplorativi presi dalle fasi come test di regressione, i file restano in `docs/reviews/CODE_REVIEW_2026-11-26_tests/`; la riga in `docs/reviews/README.md`. Restano la verifica su Windows sul `main` finale e `/release` |

Ordine (decisioni del 27/11): ondata 1 le fasi 1, 2, 3, 4 e 6 in parallelo (file diversi);
ondata 2 la 5 e la 5b (file diversi), poi la 7; poi la 8, la verifica su Windows sul `main` finale e `/release`. Ondata 1 unita in `main` il 27/11 (`2969b9c`, `7571afa`, `bb88f8b`, `4df0ce1`, `4d6c74d`): suite 2442 passati, 0 falliti, 28 ignorati; fmt e clippy puliti sulle tre piattaforme; la contro-revisione dell'unione ha dato la fase 5b.

## 13. Controllo prima della release (27/11/2026)

Chiesto da Matteo dopo la chiusura ("ok vai"), mentre si aspetta la verifica su Windows: due
subagenti (Opus, effort high) sui due pezzi nuovi che nessuno aveva guardato per intero, il modulo
delle cancellazioni (`ops/working_tree_guard.rs`, fase 2 e 5b) e il modello dei dialoghi (fase 4),
a `97d3a49`. Tutti i test rilanciati da chi scrive, con lo stesso esito; i file in
`CODE_REVIEW_2026-11-26_tests/` (`core/flows_gateguard.rs`, `e2e/flows_gatedialog.rs`).

| # | Gravità | Punto | Dove | Stato |
| :--- | :--- | :--- | :--- | :--- |
| R1 | Critico | Un file tracciato diventato cartella (con file e un repository dentro): `git status` dice solo ` D a`, e Discard, *Discard all*, *Restore* e l'autostash la cancellano intera, repository compreso, anche con il Cestino acceso, dicendo che è andato tutto bene (git `restore` e `checkout` fanno `remove_subtree`; preesistente) | `ops/working_tree_guard.rs:238-287` (`Guard::restore`), `:1557`, `:1727`; `ops/index.rs:589`, `:875`; `ops/restore.rs:125`; `ops/branch.rs:312-315`. La regola giusta c'è già solo in *Undo Stash Apply* (`ops/stash.rs:712-735`) | **Corretto (9a)**: un repository dentro resta sempre, nominato (*Restore* e l'autostash rifiutati); il resto nel Cestino per intero e nominato, con il Cestino spento resta e nominato |
| R2 | Alto | Il contrario: un file dell'utente al posto di una cartella tracciata (`?? d`) sparisce senza Cestino quando si scarta ` D d/x`; la conferma di *Restore* non lo nomina | `ops/working_tree_guard.rs:211-238`, `ops/restore.rs:39-77` | **Corretto (9a)**: nel Cestino e nominato, o resta e nominato con il Cestino spento; `uncommitted_paths` lo nomina |
| R3 | Medio | Il Cestino prende i file, poi git fallisce (un `index.lock` rimasto) e il messaggio è solo l'errore di git: i file sono spariti e non si dice che sono nel Cestino | `ops/index.rs:583-589`, `:872-875`; `ops/working_tree_guard.rs:1520-1542`; `ops/restore.rs:124-125` | **Corretto (9a)**: `index.lock`/`HEAD.lock` controllati prima del Cestino; dopo, ogni errore è `PartlyDone` con il Cestino nominato (`Guard::finish`) |
| R4 | Alto | Un repository bare danneggiato (senza `HEAD`, o con `refs/` vuota persa da una copia) in una cartella non tracciata è cancellato da `git clean`; uno non bare nello stesso stato è tenuto | `ops/working_tree_guard.rs:560`, `:742-783` | **Corretto (9a)**: `is_bare_to_keep` (`objects/` con `pack/` o oggetti, più `HEAD`, `refs/` o `packed-refs`) |
| R5 | Medio | Un repository bare committato come file (le fixture di libgit2) blocca il Discard di un suo file con un messaggio doppiamente falso ("Discarded the other changes, but '…' stayed … which git clean would delete"); regressione del modulo | `ops/working_tree_guard.rs:150-179` | **Corretto (9a)**: un bare il cui `HEAD` è nel commit `HEAD` (un `cat-file`) non è tenuto; il messaggio dice "which git would delete" |
| R6 | Medio | Un file *Assume Unchanged* con un nome non UTF-8 (Linux) è sovrascritto da *Discard all*: l'esclusione letta con `from_utf8_lossy` non corrisponde a nulla | `ops/working_tree_guard.rs:422` | **Corretto (9a)**: rifiutato prima di toccare un file (`refuse_assumed_not_utf8`) |
| R7 | Basso | Un nome non UTF-8 è rifiutato dopo il restore degli altri file, con un errore come se nulla fosse successo | `ops/working_tree_guard.rs:963` | **Corretto (9a)**: nomi rifiutati prima del Cestino e del restore, anche quelli che il Cestino riceverebbe |
| R8 | Basso | `discard_unstaged_files` di un file in conflitto con il Cestino: il Cestino lo prende, poi git rifiuta (non raggiungibile dalla UI) | `ops/index.rs` | **Corretto (9a)**: con il Cestino acceso il conflitto si legge dallo stesso `git diff` e il discard è rifiutato prima |
| R9 | Basso | Una cartella tracciata con un `.git` dentro è presa per un gitlink: il restore parte senza esclusioni e un *Assume Unchanged* lì dentro è sovrascritto (solo dall'API) | `ops/working_tree_guard.rs:373-380` | **Corretto (9a)**: il gitlink si chiede all'indice (`Guard::covers_others`, un `ls-files` solo per una cartella con `.git`) |
| R10 | Basso | `clean_batches` stima male la lunghezza degli `-e` con caratteri da escape, e `.` con le sue esclusioni passa oltre il budget (Windows, centinaia di repository tenuti) | `ops/working_tree_guard.rs:913` | **Corretto (9a)**: il costo è quello vero degli escape; `clean` non legge esclusioni da file né pathspec da standard input (provato), quindi un percorso che non ci sta è rifiutato prima |
| R11 | Critico | Il menu che compare trascinando un ramo su un altro (`branch_drop_menu`, un'`Area` dell'app, non un dialogo) resta aperto dopo `Ctrl+Tab`, *Ctrl+O* o `Alt+←`, e la sua azione (fast-forward, merge, rebase, push, force push) gira sul repository mostrato dopo: nella prova il `main` di B è stato spostato da un menu aperto in A (preesistente; il modello dei dialoghi non copre i menu dell'app) | `app/actions.rs:701-708`, `app.rs:5302`, `app/shortcuts.rs:122-154`, `app/repo_tabs.rs:692-727`, `branch_menu.rs:1073` | **Corretto (fase 9b)**: menu nel modello dei dialoghi (`dialog_on_top`, chiuso e nominato al cambio, `Run` di un'altra radice scartato); lo stesso per la palette (senza fondo: un clic su un'altra scheda la lasciava aperta con la scelta del repository lasciato), le finestre e *Save This Version As…*. Test `e2e_the_branch_drop_menu_holds_back_ctrl_tab`, `e2e_a_folder_picked_under_the_branch_drop_menu_waits_for_it`, `e2e_a_switch_closes_the_branch_drop_menu_and_its_action_runs_nowhere_else`, `e2e_the_palettes_pick_closes_when_another_repository_is_shown` |
| R12 | Basso | Una lettura in corso (`reads_in_flight`) non è legata al repository: lo stesso clic nel repository successivo è rifiutato con "Still reading…" e poi non chiede nulla | `app/click_reads.rs:55-59` | **Corretto (fase 9b)**: chiave `(radice, nome)`. Test `e2e_a_read_in_flight_does_not_refuse_the_same_click_in_the_next_repository` |
| R13 | Basso | Il file scelto nel selettore di sistema per un dialogo di A riempie il dialogo aperto dopo in B (*Export Patch*: sovrascriverebbe quel file) | `app/messages.rs:1123-1150`, `:1184-1225` | **Corretto (fase 9b)**: chi ha aperto il selettore è registrato (`file_pick_asker`, `folder_pick_asker`), la scelta va solo a quel dialogo (radice e numero). Test `e2e_a_file_picked_for_a_dialog_of_another_repository_fills_nothing_else`, `e2e_a_file_picked_reaches_its_dialog_set_aside_under_quit` |
| R14 | Basso | Chiudere la scheda attiva quando la successiva non è ancora verificata perde in silenzio le domande in attesa | `app/repo_tabs.rs:614`, `:104`, `:144`; `app/shortcuts.rs:82-88` | **Corretto (fase 9b)**: nominate prima di svuotare `repo_root`, anche togliendo l'ultima scheda. Test `e2e_closing_a_tab_names_the_questions_it_drops` |

Reggono, provati: un repository annidato valido nell'autostash; un `.gitignore` link; gli escape di
`keep_out`; `:(literal)` in tutti i chiamanti; i link nelle cartelle sopra un file del Cestino;
skip-worktree; `deinit` e *Delete Submodule* annunciati. Nei dialoghi: `bind_dialog` su ogni
strada che cambia `repo_root`, `DialogRun` scartato, le risposte dai thread, `offer_modal`,
*Stay*, il fuoco per istanza, Esc che chiude sempre (egui 0.37 letto per `set_modal_layer`).

Lettura: R1 e R11 sono preesistenti, ma sono la stessa forma della lettura d'insieme (sezione 12):
la regola giusta esiste in un posto (*Undo Stash Apply*, i `PromptModal`) e manca in un altro (il
modulo delle cancellazioni per i file diventati cartelle, i menu dell'app per il cambio di
repository).

Verifica su Windows 11 di `97d3a49` (27/11/2026, sessione Windows, Git 2.56.0.windows.4): fmt e
clippy puliti; suite 2398 passati, 3 test falliti, 30 ignorati, 24 minuti. Nessun errore del
prodotto: la corsa sul flag `inproc` dei test (in roadmap) e due difetti di test, corretti dalla
regista (`deleting_the_clone_of_a_submodule_never_deletes_another_submodules_clone` scriveva in
`.gitmodules` un percorso con `\`; `e2e_create_pull_request_window_closes_when_pull_requests_are_turned_off`
non aspettava il refresh). I file mai girati su Windows passano (`working_tree_rewrites`,
`discard_protections`, `discard_invariants`, `discard_nested_repositories`, `discard_to_trash`,
`contained_windows` con giunzioni, `subst` e nomi 8.3, le esclusioni su standard input con 600
sottomoduli, `repo_trust`), e `core.worktree` con maiuscole, `/`, `\\?\`, 8.3 e `subst` non è preso
per un'altra cartella (sonda). Git 2.54 non c'è: i test che lo chiedono sono saltati.
*Discard all*: 25,5 s e 10 processi git per 20 000 file (in roadmap). R1–R14 sono successivi a
questa verifica: il `main` finale va verificato di nuovo.

Unione della fase 9 (27/11/2026, `97780cd`, `e5a40ae`): suite 2521 passati, 0 falliti. La
contro-revisione dell'unione ha trovato tre punti, corretti dalla regista con test rossi prima e
verdi dopo (`e2e_tests/restore.rs`): un *Restore* rifiutato o fermato dopo il Cestino, finito come
messaggio, non era detto dopo un cambio di repository (ora è un errore, e un rifiuto su un file in
conflitto non è preso per uno stop sui conflitti); la conferma e il messaggio di *Restore*
nominano ciò che sostituiscono oltre al file (una cartella dove il file torna, un file dove torna
la sua cartella), anche quando la lista mostra già il file; *Discard Submodule Changes* nomina ciò
che il Cestino ha preso. Seconda passata della contro-revisione senza punti; suite 2526 passati,
0 falliti; fmt e clippy puliti sulle tre piattaforme.

Verifica su Windows 11 di `5a11300` (27/11/2026): fmt e clippy puliti; suite 2445 passati, 4 test
falliti, 30 ignorati, 26 minuti. Nessun errore del prodotto: due sonde della fase 9a con nomi che
Windows non ammette (`*`, `?`, `:`, spazio finale), la corsa sul flag `inproc` dei test, e un test
di *Restore* che si aspettava "Trash" dove Windows dice "Recycle Bin"; corretti dalla regista (nomi
per piattaforma, il lucchetto `IN_PROCESS_SWITCH`, `bin_name()`). I file cambiati dalla fase 9
passano; il Cestino prima di un git che fallisce, provato con una sonda (l'indice tenuto aperto),
dà `PartlyDone` con i file nel Cestino. *Discard all*: 25,57 s e 10 processi git, come a `97d3a49`.

