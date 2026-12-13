# Revisione mirata della 0.32, 13/12/2026

Revisione mirata di ciò che entra nella 0.32.0 dopo la v0.31.0: il diff `v0.31.0..a254e7ae` su `main`, 145 file,
+7.932 / −1.219 righe, di cui 70 di codice (+5.857 / −893). Sono le fasi 1–7 di [`PIANO_0_32.md`](PIANO_0_32.md):
- la lettura dello stato su più thread (fase 1, `8b6ae333`);
- il *Performance Report* (fase 2, `1e1546c8`);
- il trascinamento dei rami (fase 3, `c001b46d`);
- lo stato aperto/chiuso degli alberi (fase 4, `3e62043f`);
- la fermata e lo scorrimento dello strumento di merge (fase 5, `4cdb5ab0`);
- lo strumento di merge a tutta finestra (fase 5b, `e20b1f09`);
- la specifica (fase 6, `8dba8ab4`, solo documenti);
- le git dalla 2.39 (fase 7, `a254e7ae`).

È la fase 8 del piano, chiesta da Matteo prima di `/release`. Nessuna correzione al codice in questa revisione: le
sceglie Matteo (fase 8b).

## Come è stata fatta

- **Cinque lettori in parallelo** sul codice, uno per gruppo di fasi, ciascuno con test esplorativi (core ed e2e
  headless) e il git vero (2.39.5, 2.42.4, 2.43.7, 2.45.4, 2.56.1):
  - A: fase 1 e le letture della fase 7;
  - B: fase 7, con un inventario di circa 650 coppie comando/opzione contro la documentazione della 2.39.5;
  - C: fase 3, 45 coppie di trascinamento dalla sidebar con la git di sistema e con la 2.39.5;
  - D: fasi 5 e 5b;
  - E: fasi 4 e 2.
- **Due agenti nella finestra vera** su Xvfb (`:101`, `:102`): 25 percorsi su Linux, più 2 su Windows con
  `win.sh shot` (lo strumento a tutta finestra su un merge fermo, il *Performance Report*).
- **Due contro-revisioni indipendenti** dei nove punti importanti: tutti riprodotti di nuovo, con test che falliscono
  sul codice di oggi; tre correzioni piccole provate in un prototipo (225 test e2e vicini passati).
- **Suite complete**: non lanciate. Il codice non è cambiato dopo la suite verde della fase 7 (Linux 3112 passati,
  Windows 3003 passati, 0 falliti; memoria `no-redundant-full-suites`). I lettori hanno fatto girare con la 2.39.5
  circa 770 test e2e (5 falliti: I4, I8 e i due del minore 26) e i test core dei moduli toccati con 2.39.5, 2.43.7 e
  2.56.1 (132 passati ciascuna).
- La quota è finita a metà (limite di 5 ore): i lettori hanno chiuso con un tetto di chiamate, e ciò che non hanno
  fatto è in *Non controllato*.

## Riassunto

| Gravità | Quanti | Da v0.31.0 |
| :--- | ---: | :--- |
| **Blocchi** | 0 | |
| **Importanti** | 9 | regressioni: I2 e I3 (fase 7), I5 (fase 5); in parte I1 (fase 3) |
| **Minori** | 29 | |

**Ciò che la release promette regge** nelle parti che contano di più:
- **lo stato letto su più thread** è uguale byte per byte a `git status` (2.56.1 e 2.39.5) in 17 test e 28 confronti
  (regole di ignore, sottomoduli, worktree, sparse, symlink, nomi strani, file che nascono e spariscono, una CPU
  sola, il passaggio delle cartelle forzato a ogni cartella), senza processi git in più;
- **il trascinamento** dà i menu della tabella approvata in 45 coppie con la storia intera, anche con la 2.39.5;
- **la fermata** apre la vista da *Files* e dalle impostazioni, con il primo file a tutta finestra; `Esc`, l'ultimo
  file risolto e **Abort** riportano i pannelli;
- **il cancellato/modificato** fa con i tre pulsanti ciò che fa git, in merge e in rebase, nei due versi;
- **la vecchia `hideSidebar`** è letta come `fillWindow`;
- **il *Performance Report*** non ha cambiato il repository in nessun caso provato, anche in un merge in conflitto;
- **la git 2.39.5** non riceve opzioni che non conosce fuori dai rami per versione; push con lease, stash e anteprima
  del conflitto funzionano nella finestra vera.

I nove importanti:
- **I1.** Due rami divergenti su una storia più lunga della pagina caricata (1000 commit) ricevono il menu del
  trascinamento "storia non caricata": *Fast-forward* e *Push* che falliscono, niente nota "have diverged". È il caso
  normale di un repository vero. In parte regressione (fase 3). **M**.
- **I2.** Il passo di rebase rimesso nel todo da un hook non è più riconosciuto dopo un `git rebase --continue` fallito
  dal terminale, con git 2.43–2.55: ogni *Continue* fallisce. **Regressione** della fase 7. **M**, insieme a I3 e I4.
- **I3.** Lo stesso passo, quando l'utente corregge e mette in stage un file che il commit aggiunge: *Continue*
  fallisce con git 2.39–2.55. **Regressione** della fase 7.
- **I4.** *Skip commit* su un passo fermato da un hook ripesca lo stesso commit all'infinito con git sotto la 2.56.
  Non regressione, ma contro "tested with Git 2.39 and later". **S** dopo I2.
- **I5.** *Skip commit* con lo strumento di merge aperto: la fermata dopo non apre più il suo file. **Regressione**
  della fase 5. **S**.
- **I6.** La scheda *Files* resta vuota ("No files found") tornando su un repository dopo averne visitato uno fermo
  su un conflitto (strumento a tutta finestra) o con la sidebar nascosta. Contro la promessa del `CHANGELOG`. **S**.
- **I7.** Il *Fast-forward* di un ramo non attivo con `submodule.recurse=true` fa il fetch di rete di ogni
  sottomodulo e dice "failed" a ramo già spostato. **S**.
- **I8.** *Edit Submodule* con git 2.39–2.42 scrive una sezione orfana in `.gitmodules` quando il nome del
  sottomodulo non è il suo percorso, e l'URL o il ramo non cambiano. **S/M**.
- **I9.** *Rebase 'b' onto 'x'* di un ramo non attivo con modifiche nel working tree fa il checkout di `b` e poi il
  rebase è rifiutato: l'utente resta su `b` senza saperlo; git rifiuta senza cambiare ramo. **S**.

## Consiglio

Le correzioni sono più di poche: **una fase 8b** con i nove importanti, tutti piccoli o medi e tre già provati in un
prototipo, più i minori che costano poco e toccano ciò che la release promette:
- minore 7 (le parole del cancellato/modificato nella barra di stato e nella palette);
- minori 25 e 26 (la scheda che dice "before 2.43", i due test UI che danno per scontata una git nuova);
- minore 1 (la fermata su `edit` presentata come un conflitto, ora che il pannello si apre da solo).

Il resto va in `docs/ROADMAP.md` con il suo *Fatto quando*. Per le note di rilascio, sotto `### Known issues`, se
non entrano nella 8b: il minore 20 (il push semplice dal menu del trascinamento rifiutato mostra solo l'errore di
git) e il residuo di I1 (rami divergenti con un tip oltre la pagina caricata).

---

## Importanti

### I1. Rami divergenti su una storia più lunga della pagina caricata

- **Dove**: `crates/ctrlgit-ui/src/branch_menu.rs:1041-1051` (`Relation::Unknown` quando una delle due risposte è
  `None`), `AncestryWalk::go_on` `:303-336`. La pagina di partenza è di 1000 commit (`config.rs:1449`).
- **Git**: `git push origin refs/heads/div:refs/heads/div` di rami divergenti è rifiutato (*non-fast-forward*), con
  2.56.1 e 2.39.5.
- **Percorso**: un repository con più commit della pagina (nei test 400 commit e `initial_load_commits: 100`); `div`
  e `origin/div` divergono di un commit ciascuno, **tutti e due nelle prime righe, con la base un commit sotto**.
  Trascinare `div` su `origin/div`.
- **Che cosa succede**: un "non è antenato" chiede di camminare fino alle radici, che con la storia troncata non si
  raggiungono: la risposta è sempre "non so". Il menu offre *Fast-forward 'div' to 'origin/div'*, *Merge*, *Rebase*,
  *Push 'div' to 'origin/div'*, *Interactive Rebase…*, *Force Push (with lease)*, *Compare*, *Create Pull Request…*,
  senza la nota "have diverged". *Fast-forward* è rifiutato dal controllo di CtrlGit ("'div' has commits that
  'origin/div' does not contain"); *Push* parte e il remoto lo rifiuta dopo un giro di rete. Due rami locali
  divergenti ricevono i due *Fast-forward*.
- **Che cosa dovrebbe succedere**: il menu dei divergenti della tabella approvata.
- **Verifica**: riprodotto dal lettore C (`flows_x_c__history_longer_than_the_page`) e dalla contro-revisione X
  (`x__c_i1_diverged_tips_at_the_top_of_a_history_longer_than_the_page`).
- **Regressione**: in parte. La 0.31.0 trattava il "non so" come divergente (nota "have diverged", *Fast-forward* solo
  se certo), ma offriva già il *Push* rifiutato. La promessa "nessun push che git rifiuta" è nuova.
- **Domanda**: [`RICERCA_TRASCINAMENTO_0.32.md`](RICERCA_TRASCINAMENTO_0.32.md) riga 79 scrive "storia non caricata:
  tutto… git rifiuta ciò che non può fare". Su un repository vero non è un caso raro ma quello di quasi ogni coppia
  divergente.
- **Correzione proposta (M, nessun processo git)**: una prova sulle righe già caricate: `a` non è antenato di `b` se
  il cammino da `b` non lo incontra e ogni commit oltre la pagina che quel cammino raggiunge è raggiunto anche da `a`.
  Un prototipo di circa 40 righe (`not_ancestor_within`, `~/.cache/ctrlgit-review/rr-0320-x/correzioni-prototipo.patch`)
  dà, con la pagina a 100, gli stessi menu della storia intera; va messo dentro `GraphAncestry` sull'indice del grafo
  (agganciato in `drop_menu_offers` rompe il test unitario
  `branch_drag_and_drop__an_unknown_history_offers_both_fast_forwards_and_the_merge`, che finge una storia ignota).
  Il residuo (un tip oltre la pagina, un ramo che ha fuso storia vecchia) resta "non so": per quello
  `git rev-list --left-right --count a...b` su un thread all'apertura del menu, come `on_head_for_menu`
  (`graph/canvas.rs:1980`), anche dopo la release.

### I2. Il passo rimesso nel todo non è riconosciuto dopo un `--continue` dal terminale (git 2.43–2.55)

- **Dove**: `crates/ctrlgit-core/src/ops/operation.rs:730` `stop_rescheduled_rebase_step`, `:848`
  `step_both_done_and_to_do` (`done + todo > end`).
- **Git**: un hook (`prepare-commit-msg`, `pre-commit`) o una firma fallita (`commit.gpgsign`) rifiuta il commit di un
  pick; git rimette il pick in cima al todo. Ogni `git rebase --continue`, anche quello che fallisce, riscrive
  `rebase-merge/end` come `done + todo`: con 2.43.7 e 2.45.4 `end` passa da 2 a 3.
- **Percorso**: un rebase di due commit con un hook che rifiuta il primo pick; nel terminale `git rebase --continue`
  (fallisce: "you have staged changes"); togliere l'hook; **Continue** in CtrlGit.
- **Che cosa succede**: con 2.43.7 e 2.45.4 `done + todo == end`, il passo non è riconosciuto, CtrlGit mostra il
  rifiuto di git e ogni *Continue* fallisce allo stesso modo. Si esce solo con *Abort*.
- **Che cosa dovrebbe succedere**: il rebase finisce, come con 2.56.1. Con 2.39.5 il risultato è giusto.
- **Verifica**: test core `flows_b_s2_terminal_continue_first` (lettore B) e `flows_y_resched` S2 (contro-revisione
  Y): falliscono con 2.43.7 e 2.45.4, passano con 2.39.5 e 2.56.1.
- **Regressione**: sì, della fase 7, provata emulando sullo stesso stato la regola della 0.31.0 (niente `message` né
  `stopped-sha`, `author-script`, primo todo = pick di `REBASE_HEAD`, qualcosa in stage): riconosce il passo e il
  rebase finisce con 2.43.7 e 2.45.4. Scenario realistico: 2.43–2.55 sono le git di Ubuntu 24.04 e di molte
  installazioni Windows, e `git rebase --continue` nel terminale è la reazione naturale.
- **Correzione proposta (M, circa 70 righe, una strada per ogni git, R9.8)**: riconoscere il passo da
  `CHERRY_PICK_HEAD`, che git scrive solo quando il merge del pick è girato ("if the merge did not even start, then
  we don't want to write it at all", `sequencer.c`) e toglie a una fermata per conflitto. Verificato con 2.39.5,
  2.43.7, 2.45.4 e 2.56.1: uguale a `REBASE_HEAD` dopo un hook o una firma rifiutati, anche dopo un `git add` o un
  `--continue` fallito; assente per un pick che git non ha potuto avviare, per un conflitto risolto seguito da un
  altro pick dello stesso commit, per uno squash rifiutato. Regola: con `author-script`, senza `amend` e con la prima
  riga del todo uguale al pick di `REBASE_HEAD`:
  1. `CHERRY_PICK_HEAD` = `REBASE_HEAD`, più (`stopped-sha` assente oppure `done + todo > end`), più, per *Continue*,
     qualcosa in stage;
  2. altrimenti la regola di oggi.

  La candidata (`~/.cache/ctrlgit-review/rr-0320-y/candidate-operation.diff`) fa passare S1–S6 con 2.42.4, 2.43.7,
  2.45.4 e 2.56.1 e i 2 test di `rebase_rescheduled_step.rs` con tutte le git: il caso chiuso dalla contro-revisione
  della fase 7 non si riapre. Resta S6 con 2.39.5 (`--continue` dal terminale più la correzione di un file aggiunto),
  come oggi: minore 29. Sul percorso comune costa `rev-parse` + `diff --cached --quiet`, contro i 4–5 processi di oggi.

### I3. Lo stesso passo, con un file aggiunto corretto e messo in stage (git 2.39–2.55)

- **Dove**: `operation.rs:794` `its_changes_are_staged` (i file che il commit aggiunge devono essere identici).
- **Percorso**: il commit A aggiunge `a`; l'hook lo rifiuta; l'utente modifica `a`, `git add a`, **Continue**.
- **Che cosa succede**: con 2.43.7 e 2.45.4 "you have staged changes in your working tree" a ogni *Continue*; con
  2.39.5 git committa e ripesca A, che va in conflitto `AA a`.
- **Che cosa dovrebbe succedere**: il commit con la correzione, come con 2.56.1.
- **Verifica**: `flows_b_s4_user_fixes_and_stages` e `flows_y_resched` S4: falliscono con 2.39.5, 2.43.7 e 2.45.4.
- **Regressione**: sì, della fase 7 (la 0.31.0 chiedeva solo qualcosa in stage); la condizione viene dalla
  contro-revisione della fase 7, a difesa del pick che git non ha potuto avviare.
- **Correzione**: quella di I2, che distingue i due casi con `CHERRY_PICK_HEAD` invece che con i file.

### I4. *Skip commit* su un passo fermato da un hook non salta niente (git sotto la 2.56)

- **Dove**: `operation.rs:1110` `skip_operation`; il pannello *Rebase Stopped by a Hook* in
  `crates/ctrlgit-ui/src/app/hooks.rs`.
- **Git**: con 2.39.5, 2.42.4, 2.43.7, 2.44.4 e 2.45.4 il pick rifiutato è in cima al todo e `git rebase --skip` lo
  ripesca: l'hook lo ferma di nuovo, all'infinito. Con 2.56.0 e 2.56.1 passa al commit dopo (`sequencer.c`,
  `do_pick_commit`, "we don't want reschedule the last command because the picking the commit was successful"; le
  git 2.46–2.55 non sono provate).
- **Percorso**: `topic` con A e B, `main` avanti di un commit, un hook `prepare-commit-msg` che rifiuta A; *Rebase
  onto main*; nel pannello *Skip commit A* → *Skip commit*.
- **Che cosa succede**: il pannello resta su A a ogni *Skip*. **Dovrebbe** passare a B.
- **Verifica**: `e2e_tests::hooks::e2e_a_skipped_commit_takes_its_hook_note_along` fallisce con 2.39.5, 2.43.7 e
  2.45.4; `flows_y_s5_skip_goes_to_the_next_commit` lo stesso.
- **Regressione**: no (`skip_operation` è quella della 0.31.0, che raccomandava la 2.45, anch'essa in loop), ma è
  contro la promessa della 0.32.
- **Correzione (S)**: prima di `--skip`, togliere dal todo la riga **riconosciuta come rimessa** dalla funzione di I2.
  Toglierla senza condizione, come proponeva il lettore, con la 2.56 farebbe perdere B (provato). La candidata di I2
  lo fa già.

### I5. *Skip commit* con lo strumento di merge aperto: la fermata dopo non apre il suo file

- **Dove**: `crates/ctrlgit-ui/src/app/conflicts.rs:1036-1050` (`open_first_conflict_now` segna
  `stop_shown_at_once` prima del controllo "lo strumento è già aperto"), `:1091-1096`
  (`maybe_auto_open_conflict_view`), `app/refresh.rs:455`.
- **Percorso**: `topic` ha due commit, il primo in conflitto con `main` su `f.txt`, il secondo su `h.txt`. *Rebase
  onto main* → lo strumento si apre su `f.txt`. Senza chiuderlo, *Skip commit* → conferma.
- **Che cosa succede**: lo strumento si chiude e non si apre su `h.txt`; resta il pannello con "Stopped on 1
  conflicted file". Con la tutta finestra l'utente passa dallo strumento a pieno schermo al grafo.
- **Che cosa dovrebbe succedere**: lo strumento su `h.txt`, come nella 0.31.0 e come promette il `CHANGELOG`.
- **Verifica**: `d__skip_with_the_tool_open_opens_the_next_stop` (lettore D) e
  `x__d_i1_skip_with_the_tool_open_opens_the_next_stop` (contro-revisione X), con `fillWindow` accesa e spenta.
- **Regressione**: sì, della fase 5: nella 0.31.0 la lettura passava sempre da `show_operation_panel`, che apriva
  `conflicts[0]` quando il file aperto non era più valido. La stessa classe: ogni fermata nuova con lo strumento aperto
  su un file che non è fra i nuovi conflitti.
- **Correzione (S, circa 8 righe, provata)**: in `open_first_conflict_now` uscire solo se lo strumento è aperto su un
  file che è fra i conflitti; altrimenti aprire il primo. `hooks::e2e_a_skip_that_stops_on_the_same_file_shows_its_new_conflict`
  continua a passare.

### I6. La scheda *Files* vuota tornando su un repository

- **Dove**: `crates/ctrlgit-ui/src/app/repo_tabs.rs:868` svuota `repo_files` e `cached_tree` senza rimettere
  `files_loaded = false`; `sidebar/mod.rs:1907-1918` lo rimette solo se la sidebar è disegnata e il repository è un
  altro da `last_repo_root`.
- **Percorso**: repository A con la scheda *Files* caricata; aprire B, fermo su un conflitto (lo strumento si apre a
  tutta finestra e la sidebar non è mai disegnata con B); tornare ad A. Oppure: A con *Files*, `Ctrl+B`, B, A,
  `Ctrl+B`.
- **Che cosa succede**: "No files found", al primo giro, senza spinner; `F5` non la ripristina, solo *Reload Files* o
  un altro cambio di repository con la sidebar visibile.
- **Che cosa dovrebbe succedere**: l'albero come era stato lasciato ("Coming back to a repository finds its Files tree
  as it was left", `CHANGELOG`).
- **Verifica**: `flows_x_e__files_tab_after_a_round_trip_with_the_sidebar_hidden` (lettore E),
  `x__e_i1_files_after_visiting_a_repository_whose_merge_tool_fills_the_window` e
  `x__e_i1_files_after_a_round_trip_with_the_sidebar_hidden` (contro-revisione X).
- **Regressione**: il meccanismo è quello della 0.31.0 (che aveva già `hideSidebar` acceso), non eseguita; la promessa
  è nuova.
- **Correzione (S, 2 righe, provata)**: accanto a `repo_files.clear()` anche `files_loaded = false;
  files_loading = None;`.

### I7. *Fast-forward* di un ramo non attivo con la ricorsione nei sottomoduli

- **Dove**: `crates/ctrlgit-core/src/ops/branch.rs:370-378` (`git fetch --no-write-fetch-head . <sha>:refs/heads/<b>`);
  unico chiamante `crates/ctrlgit-ui/src/app/actions.rs:735`.
- **Git**: con `submodule.recurse=true` o `fetch.recurseSubmodules=true` quel fetch entra in ogni sottomodulo e va in
  rete (2.39.5, 2.42.4, 2.43.7, 2.45.4, 2.56.1); se un remoto non risponde esce con 1, a ramo già spostato. Con il
  valore di default (`on-demand`) no.
- **Percorso**: un repository con un sottomodulo, `git config submodule.recurse true`, il remoto del sottomodulo
  irraggiungibile; `old` indietro rispetto a `main`; trascinare `old` su `main` → *Fast-forward 'old' to 'main'*.
- **Che cosa succede**: "Fast-forward failed: Git error: … Fetching submodule sub / fatal: … Could not read from remote
  repository", ma `old` è spostato. Con la rete, un'azione locale fa un fetch di ogni sottomodulo.
- **Che cosa dovrebbe succedere**: nessun accesso alla rete, "Fast-forwarded 'old' to 'main'".
- **Verifica**: git vero (lettore C e contro-revisione Y) e `flows_x_c__fast_forward_with_submodule_recurse`, anche
  con 2.39.5.
- **Regressione**: no; la fase 3 rende il *Fast-forward* la voce principale di più coppie.
- **Correzione (S, provata con le cinque git)**: `--no-recurse-submodules`. Test
  `branch_fast_forward__does_not_fetch_submodules`. Nessun altro fetch locale nel codice.

### I8. *Edit Submodule* con git 2.39–2.42 e un nome diverso dal percorso

- **Dove**: `crates/ctrlgit-core/src/ops/submodule.rs:440` (`submodule set-url -- <path>`), `:453` e `:457`
  (`set-branch`).
- **Git**: 2.39.5 e 2.42.4 prendono il percorso per il nome (`xstrfmt("submodule.%s.url", path)`); dalla 2.43 il nome
  è cercato dal percorso.
- **Percorso**: sottomodulo `deps/lib`; `git mv deps/lib third_party/lib` (o un sottomodulo aggiunto con `--name`);
  in CtrlGit *Edit Submodule* cambiando URL o ramo.
- **Che cosa succede**: `.gitmodules` ha `[submodule "deps/lib"]` con l'URL vecchio e una sezione nuova
  `[submodule "third_party/lib"]` senza `path`; né `.git/config` né il remoto del sottomodulo cambiano; CtrlGit dice
  "Saved".
- **Che cosa dovrebbe succedere**: una sezione sola `deps/lib` con URL e ramo nuovi, come con 2.43.7 e 2.56.1.
- **Verifica**: git vero con quattro versioni; `e2e_tests::submodules::e2e_edit_submodule_saves_its_url_branch_and_path`
  fallisce con 2.39.5.
- **Regressione**: no nel codice; la 2.39 è promessa solo da questa versione.
- **Correzione (S/M, provata con le cinque git, R9.8)**: `git config --file .gitmodules submodule.<nome>.url` /
  `.branch` col nome che la UI ha già (come `delete_submodule`), poi `git submodule sync -- <path>` dopo l'URL;
  `--unset` per il ramo di default, ignorando l'uscita 5. Test `submodule_edit__writes_the_section_of_a_moved_submodule`
  nella matrice delle git vecchie.

### I9. *Rebase* di un ramo non attivo con modifiche nel working tree

- **Dove**: `crates/ctrlgit-ui/src/app/actions.rs:774-799` (`check_out_first`, poi `rebase`).
- **Git**: `git rebase other topic` con un file modificato: "cannot rebase: You have unstaged changes", exit 1, resta
  su `main` (2.39.5 e 2.56.0).
- **Percorso**: su `main` con un file tracciato modificato; `topic` e `other` divergono; trascinare `topic` su `other`
  → *Rebase 'topic' onto 'other'*.
- **Che cosa succede**: `git checkout topic` riesce e porta con sé la modifica, poi `git rebase --update-refs other` è
  rifiutato; lo stato dice "Rebase failed: … unstaged changes" e il ramo attivo è `topic`, senza che niente lo dica.
- **Verifica**: `flows_x_c__rebase_of_another_branch_with_changes`, `x__c_i3_rebase_of_a_branch_not_checked_out_with_changes`.
- **Regressione**: no.
- **Correzione (S, provata)**: `rebase(root, &onto, Some(branch))`, cioè `git rebase --update-refs other topic` come
  git, che il core sa già fare (`ops/replay.rs:173`): un processo in meno. Da guardare: con questa forma
  `check_out_first` (hook `post-checkout` fallito) e `acts_on_what_is_checked_out_now` non si applicano più;
  `hooks::e2e_a_drop_refused_by_pre_rebase_is_retried_without_hooks` passa. Con `rebase.autoStash=true` riesce prima e
  dopo, come git.

---

## Minori

Ognuno con il suo *Fatto quando*. Taglia **S** dove non è detto altro. Nessuno è una regressione dalla 0.31.0, salvo
dove è scritto.

**La fermata e lo strumento di merge (fasi 5 e 5b)**
1. **Una fermata su `edit` o `break` senza conflitti è detta con parole da conflitto**: titolo *Rebase Conflicts*,
   *Conflicted Files (0)*, "All conflicts resolved", la barra "all conflicts resolved". Da quando il pannello si apre
   da solo si vede di più. *Fatto quando* una fermata su `edit`/`break` non mostra la parola "conflict" né nel pannello
   né nella barra.
2. **"Added by us / added by them" detto come cancellato/modificato** (`inspector/conflict_merge/state.rs:195-205`,
   `deleted_side` non guarda la base): un rename/rename (1→2) dà `AU b.txt`, e lo strumento dice "deleted on one side
   and changed on the other", con un lato che "deleted it". I pulsanti fanno la cosa giusta. Testo nuovo della 5b.
   *Fatto quando* per `AU`/`UA` lo strumento dice "added on one side only" con *Keep the file* e *Delete the file*,
   con un test.
3. **Un file binario cancellato/modificato non ha i pulsanti espliciti** (`state.rs:24-26`): mostra *Use current
   version* / *Use incoming version*, e il primo cancella il file senza dirlo. *Fatto quando* un binario
   cancellato/modificato mostra chi ha cancellato e *Delete the file*, oppure la scheda e il `CHANGELOG` dicono "text
   file".
4. **I pulsanti del cancellato/modificato lanciano processi in più**: *Delete the file* fa `rev-parse --show-toplevel`
   più `git rm -f`; *Keep modified version* in rebase fa `hash-object`, `checkout --ours` e `add`. *Fatto quando*
   *Delete the file* lancia 1 processo e *Keep modified version* al più 2.
5. **Con lo scorrimento laterale il testo tocca il numero di riga** nell'*Output* ("11 22 main_word_023"). *Fatto
   quando* c'è un margine o una linea fra numeri e testo.
6. **A 1000x700, con il pannello destro riportato, l'intestazione dell'*Output* va su due righe e lascia una fascia
   vuota** di circa 30 px sopra il testo. *Fatto quando* la fascia vuota non c'è.
7. **Le parole del cancellato/modificato nella barra di stato e nella palette** (`app/actions.rs:1927-1942`): dopo
   **Keep modified version** la barra dice "Used current version for '…'", anche quando la versione tenuta è quella in
   arrivo; la palette *Use Current Version of Conflict* su un file cancellato dal lato corrente lo cancella dicendo
   "Used current version". Nuovo della 0.32 (prima i comandi non erano offerti per questi file). *Fatto quando*
   pulsante e palette danno lo stesso messaggio con le parole del pulsante (la mappa di `graph_tab.rs:513-522`).

**Lo stato aperto/chiuso (fase 4)**
8. **Chiudere la scheda attiva non butta la vista del repository** (`repo_tabs.rs:154` poi `repo_view.rs:142`):
   riaperto nella stessa sessione, il repository ritrova cartelle aperte, cartelle di rami chiuse e il messaggio di
   commit; chiudendo una scheda non attiva no. Una voce di `repo_views` per ogni repository chiuso da attivo, mai
   tolta. Vedi la domanda D5. *Fatto quando* scheda attiva e non attiva chiuse si comportano allo stesso modo, con un
   test, e il commento di `repo_view.rs:373` è vero.
9. **Un click su una cartella di rami mentre il filtro dei ref è attivo non si vede ma cambia lo stato**
   (`sidebar/mod.rs:850-862`): svuotato il filtro la cartella è chiusa. *Fatto quando* mentre si filtra il click non
   salva, o chiude davvero per la durata del filtro come in *Files*, con un test.
10. **Il tooltip della riga si disegna sopra il menu del trascinamento** per circa un secondo dopo il rilascio,
    finché il puntatore non si muove. *Fatto quando* uno screenshot subito dopo il rilascio mostra il menu senza
    tooltip.

**Il *Performance Report* (fase 2)**
11. **L'altezza della finestra** (`app/perf_report.rs:1203`, `(screen.height() - 180).clamp(80, 440)`): a 1080p la
    tabella si ferma a 440 punti e il contesto finisce sulla riga *Antivirus*, il resto (*Repository*, *How it was
    measured*, le note) solo scorrendo, senza barra visibile (Windows, `win.sh shot`); alla finestra minima con lo
    zoom al 180 % (404×252 punti) la finestra esce dallo schermo in alto. *Fatto quando* a 1080p il rapporto di un
    repository piccolo si legge intero o la barra si vede, e un test con 404×252 tiene la finestra nello schermo
    (`assert_window_on_screen`).
12. **Su Windows `scrub` può non togliere un percorso scritto da gix tra virgolette** (`ctrlgit-core/src/perf_report.rs:230-290`):
    la forma `"C:\\Users\\…"` con le barre raddoppiate (formato Debug) non è fra quelle sostituite, e il testo copiato
    nominerebbe repository e home. Sospetto: provato solo su Linux. *Fatto quando* un test unitario con
    `"C:\\\\Users\\\\x\\\\repo"` dà `<repository>`.
13. **Ai bordi del *near* valore scritto ed esito non concordano**: 44,96 ms si scrive "45 ms … pass", 45,0 ms "45 ms …
    near" (soglia 50). *Fatto quando* è deciso se importa e, se sì, un test come quello del minore 25 della 0.31 per il
    bordo del 90 %.
14. **`Verdict::of(NaN, limite)` dà *pass*.** Oggi nessuna misura può essere NaN. *Fatto quando* NaN dà nessun esito o
    *FAIL*, con un test.

**La lettura dello stato (fase 1)**
15. **Con molti sottomoduli piccoli il refresh parte molti più thread** (`git/untracked_walk.rs:190-196`, un thread per
    processore fino a 16 per ogni lettura, anche su un indice di 10 file): con 60 sottomoduli il picco va da 440–520 a
    670–770 thread, e la lettura sembrava più lenta (152–196 ms contro 124–135 della strada della 0.31.0, misurato a
    macchina carica). Regressione nel numero di thread. *Fatto quando* uno stato su un indice sotto la soglia di
    divisione non parte thread di ricerca (test che li conta), e la misura a macchina scarica o sul nodo Windows non
    mostra differenza con la 0.31.0.
16. **Il commento del modulo dice una priorità che il codice non imposta** (`untracked_walk.rs:19-22`, la variante
    scartata). *Fatto quando* il commento dice priorità normale e il suo costo, e rimanda alla voce di roadmap.
17. **Il log del ripiego su git perde la causa** (`untracked_walk.rs:316-328`): con una cartella illeggibile arriva
    "Interrupted" di un altro thread. *Fatto quando* il log nomina la cartella.

**Il trascinamento (fase 3)**
18. **Il rifiuto del force push con lease si legge tagliato nella barra di stato**, preceduto da "Git error:" benché
    venga da CtrlGit. *Fatto quando* a 1280 px la barra, o un avviso, dice che c'è un commit di qualcun altro e che
    niente è stato mandato.
19. **Con un'operazione ferma il menu offre ancora *Merge* e *Rebase***: il checkout è rifiutato senza danni. *Fatto
    quando* con un'operazione in corso le voci che fanno checkout, merge o rebase non sono offerte e la nota dice
    perché, con un test su `drop_menu_for`.
20. **Il push semplice dal menu rifiutato perché il remoto si è mosso mostra solo l'errore di git**
    (`app/submodule_push.rs:462-495`: `PushRequest::Branch` non passa da `push_refusal.rs`). **M**. *Fatto quando* quel
    rifiuto apre la stessa spiegazione del push della barra, o dice in una frase di fare fetch e riprovare, con un e2e.
21. **Un ramo con l'upstream sparito, lasciato sulla riga del remoto, offre *Push … and set upstream*** benché lo
    tracci già (`branch_menu.rs:1024-1025`). *Fatto quando* quella voce manca se `branch.<b>.merge` è già quel ramo,
    con un test.
22. **Nessun comando di palette per il fast-forward di un ramo non attivo al suo upstream**, il gesto principale del
    trascinamento. **M**. *Fatto quando* c'è *Git: Fast-forward Branch to Its Upstream…* o una decisione scritta che
    non serve.
23. **Il *Merge* di un ramo non attivo rifiutato** ("local changes would be overwritten") lascia attivo il ramo di
    destinazione e il messaggio non lo dice. *Fatto quando* il messaggio dice quale ramo è ora attivo.

**Le git dalla 2.39 (fase 7)**
24. **Dettagli di un tag di un tag con git sotto la 2.44** (`ops/tag.rs:37`, `%(*objectname)`): mostra l'id del tag
    interno. Solo visualizzazione. *Fatto quando* `read_tag_detail` usa `<tag>^{commit}` o la correzione di
    `refs_with_git`, con un test nella matrice.
25. **La scheda dice "before 2.43" per il controllo del passo rimesso** (`docs/spec/features/operation.md:150`), il
    codice lo fa con ogni git. *Fatto quando* la scheda dice ciò che fa il codice dopo I2–I4, e `check.sh` dice *no
    problems*.
26. **Due test UI danno per scontata una git nuova**: `e2e_conflicts_are_previewed_before_a_merge_and_the_merge_runs_from_there`
    (sotto la 2.45 il replay non c'è) e `e2e_integrate_and_replace_stopped_by_prepare_commit_msg_is_said_in_the_panel`
    (una riga `fatal: cherry-pick failed` in più con le git vecchie). *Fatto quando* passano con 2.39.5 e 2.56.1.
27. **I test UI non sono nella matrice delle git vecchie**: `scripts/test-guard-with-git.sh` fa girare solo
    `ctrlgit-core`; con la 2.39.5 falliscono 5 test UI su circa 770, e due sono I4 e I8. *Fatto quando* lo script fa
    girare anche `ctrlgit-ui` con la git minima, o Matteo decide che non serve.
28. **Un ramo per versione senza costante** (`git/exec.rs:1750`, `== (2, 54)`). *Fatto quando* ha la sua costante
    commentata come chiede R9.8.
29. **Residuo di I2 con la 2.39**: `--continue` dal terminale più la correzione di un file aggiunto (S6) resta come
    oggi anche con la correzione proposta. *Fatto quando* è scritto nella scheda `operation` come limite, o
    corretto.

## Domande per Matteo (decisioni, non difetti)

- **D1 — R9.8** (dalla regia): la fase 7 ha tenuto `UPDATE_REFS_GIT` e `MERGE_TREE_GIT` (2.38) e `MAINTENANCE_GIT`
  (2.30), sotto il minimo 2.39; il lettore B ne aggiunge altri due dello stesso tipo: `ops/init.rs:288` (`git init -b`,
  sotto la 2.28, riconosciuto dal messaggio) e lo stash dei soli file in stage (2.35, dall'errore di git). Il punto 3
  della R9.8 dice di togliere i rami sotto il minimo. Proposta: aggiungere "un controllo sotto il minimo resta quando
  serve solo a dire che cosa manca (D17), invece di un errore di git".
- **D2 — "storia non caricata: tutto"** (I1): la riga della ricerca approvata copre in pratica ogni coppia divergente
  di un repository vero. La correzione di I1 la restringe ai rami con un tip oltre la pagina.
- **D3 — Ritorno su una scheda ferma su un conflitto**: lo strumento si riapre a tutta finestra a ogni ritorno, anche
  se l'utente l'aveva chiuso con `Esc` (come nella 0.31.0, ma ora prende la finestra). "Chiusa resta chiusa" vale
  anche fra schede?
- **D4 — Il *Force Push* assente quando il locale è solo indietro**: dopo `git reset --hard HEAD~2` su un ramo già
  pubblicato il lease passerebbe (il tip remoto è nel reflog); nella 0.31.0 il gesto dal trascinamento c'era, ora
  resta solo *Force Push ↑N* della barra per il ramo attivo. Va bene così?
- **D5 — Un repository chiuso e riaperto nella stessa sessione** (minore 8): riparte dai valori di partenza, o ritrova
  lo stato (allora anche quello di una scheda non attiva)?
- **D6 — `exec` che fallisce in un rebase avviato dal terminale**: git si ferma, ma la finestra resta dov'è (lo stato
  è lo stesso di un `exec` che gira ancora; CtrlGit non offre `exec` nel suo editor). Si lascia così?
- **D7 — Un ramo che traccia un remoto con un altro nome**, lasciato sulla riga del remoto, offre di pubblicare il
  ramo col suo nome (come `git push origin renamed`), non il suo upstream. Va bene?

## Percorsi nella finestra vera

Binario di debug da `a254e7ae`; schermate e tracce in `~/.cache/ctrlgit-review/rr-0320-f/` e `rr-0320-g/` (fuori dal
repository).

| N | Che cosa | Esito |
| :--- | :--- | :--- |
| 1 | Sidebar: `main` corrente, indietro di 2, su `origin/main` | regge: *Fast-forward*, `git merge --ff-only`, working tree aggiornato (minore 10) |
| 2 | Sidebar: un ramo avanti di 1 sul suo remoto | regge: *Push*, il bare ha il commit |
| 3 | Grafo: rami divergenti, commit remoto di un altro | regge: **Confirm Force Push**, il lease rifiuta e nessun push parte (minore 18) |
| 4 | Un ramo su sé stesso | regge: nessun menu |
| 5 | Un ramo checked out in un altro worktree | regge: solo *Compare* e la nota |
| 6 | Force push con lease dopo un amend | regge: `--force-with-lease=refs/heads/div:<sha>`, remoto uguale |
| 7 | *Files* chiuso all'avvio, cartelle aperte, cambio scheda e ritorno | regge |
| 8 | Filtro, *Reload Files*, sezione LOCAL chiusa, riavvio | regge |
| 9 | *Performance Report*: tabella, *Copy*, appunti, repository invariato | regge |
| 10 | Stato: 185 non tracciati, ignorati, repository annidati | regge: uguale a `git status`, nessun processo git |
| 11 | Finestra 1000x700: un ramo indietro su `main` | regge: `git fetch . <sha>:refs/heads/…`, HEAD intatto |
| 12 | Merge dall'app aperto dalla scheda *Files* | regge: grafo, strumento a tutta finestra sul primo file |
| 13 | `Ctrl+B`, `Ctrl+Shift+B`, `Esc` a tutta finestra | regge |
| 14 | **Resolve Conflicts (5)** e l'ultimo file risolto | regge: un `git add` per file, pannelli tornati, **Commit and Merge** |
| 15 | Scorrimento laterale con righe lunghe | regge (minore 5) |
| 16 | Finestra 1000x700 con lo strumento | regge (minore 6) |
| 17 | Merge dall'app con le impostazioni aperte | regge |
| 18 | **Abort** a tutta finestra | regge: *Keep operation* predefinito, `git merge --abort` |
| 19 | Cancellato/modificato in merge, fermata da terminale | regge: indice e cartella come `git add` + `git rm` (minori 4, 7) |
| 20 | Cancellato/modificato in rebase dall'app | regge: lati detti giusti (minore 4) |
| 21 | Configurazione 0.31 con `hideSidebar: false` più `git merge` da terminale | regge: salvata come `fillWindow: false` |
| 22 | Rebase interattivo fermo su `edit`, da terminale | regge (minore 1) |
| 23 | git 2.39.5: avviso e anteprima del conflitto | regge: nessun avviso, l'anteprima elenca i 5 file |
| 24 | git 2.39.5: push con lease dopo un amend | regge |
| 25 | git 2.39.5: stash, pop, stage, commit | regge |
| W1 | Windows: merge fermo all'apertura, `Ctrl+B`, `Esc` | regge |
| W2 | Windows: *Performance Report* dalla palette | regge (minore 11) |

## Non controllato

- **Windows**: solo i due percorsi qui sopra. Da provare lì: I5 e I7 dopo la correzione; il minore 15 (60 sottomoduli)
  in release; il minore 12; uno stato con un percorso oltre 260 caratteri e una cartella tracciata di 64 file o più;
  `core.ignorecase=true` con una cartella rinominata nelle maiuscole.
- **La 0.31.0 in esecuzione**: le regressioni sono provate per lettura del codice o per emulazione della sua regola.
- **Le git 2.46–2.55**: nessun binario; il confine di I4 è fra 2.45.4 e 2.56.0.
- **La finestra vera**: la fermata in un'altra scheda, ✕ dello strumento, il rebase interattivo con un drop con la
  2.39.5, il *Performance Report* in tema chiaro e a 1280x720, il trascinamento con il ramo corrente sporco e da remoto
  su locale, lo stato aperto/chiuso dei *Changes* fra repository.
- **Fermate non provate**: pull con conflitti, `am`, cherry-pick e revert in un'altra scheda, la chiusura della scheda
  a tutta finestra, l'editor del rebase interattivo aperto mentre arriva una fermata da terminale.
- **Prestazioni**: misure a macchina scarica e in release (le misure del minore 15 e del benchmark sono di debug sotto
  carico); costo per frame dello strumento su file grandi; *Files* con 100.000 file prima/dopo la fase 4.
- **Circa 630 test UI** con la 2.39.5, e i gruppi UI larghi con la 2.43.7.

## Test esplorativi

Restano fuori dal repository, nei worktree dei lettori (`.claude/worktrees/agent-*`) e in `~/.cache/ctrlgit-review/rr-0320-*/`:
- A: `crates/ctrlgit-core/tests/flows_a_untracked.rs` (agent-aa2b41a2…);
- B: `crates/ctrlgit-core/tests/flows_b_resched.rs` (agent-a176a340…), script `rr-0320-b/scripts/probe1–4.sh`;
- C: `crates/ctrlgit-ui/src/app/e2e_tests/flows_x_c.rs` (agent-a4280161…), `rr-0320-c/work/sh/ff.sh`, `ff2.sh`, `rb.sh`;
- D: `e2e_tests/flows_x_d.rs` e `conflict_merge/tests/flows_x_d.rs` (agent-aac48337…);
- E: `e2e_tests/flows_x_e.rs`, `crates/ctrlgit-core/tests/flows_e_perf.rs` (agent-a804a103…);
- X: `e2e_tests/flows_x_x.rs` (agent-aa33ed09…), prototipo `rr-0320-x/correzioni-prototipo.patch`;
- Y: `crates/ctrlgit-core/tests/flows_y_resched.rs` (agent-a7b437b0…), candidata `rr-0320-y/candidate-operation.diff`.

---

## Correzioni della fase 8b, 13/12/2026

Matteo ha scelto la fase 8b come proposta: i nove importanti e i minori 1, 7, 25 e 26; gli altri minori e le domande
D3–D7 sono in `docs/ROADMAP.md` (*Dalla revisione mirata della 0.32*), il residuo di I1 e il minore 20 nei *Known
issues* della 0.32.0. Tre agenti in parallelo, ognuno con un test che fallisce sul codice di prima:
- **I2, I3, I4**: il passo rimesso si riconosce da `CHERRY_PICK_HEAD` = `REBASE_HEAD`, con un prefiltro sui file che
  non avvia processi a una fermata per conflitto; lo *Skip* toglie la riga solo se è quel passo. 11 test in
  `rebase_rescheduled_step.rs`, verdi con 2.39.5, 2.42.4, 2.43.7, 2.45.4, 2.56.1.
- **I7**: `--no-recurse-submodules`. **I8**: `submodule.<nome>.url`/`.branch` in `.gitmodules`, poi `git submodule
  sync`.
- **I5**, **I6**, **minore 1** (*Rebase Stopped at <commit>*), **minore 7** (*Kept the modified version of …*),
  **minore 26** (il pannello toglie `fatal: cherry-pick failed`; il test dell'anteprima legge la versione).
- **I1**: una prova di non-ascendenza sulle righe caricate (`not_ancestor_past`), con una cache limitata e spenta
  con il filtro per percorso (genitori riscritti). **I9**: `git rebase --update-refs <onto> <branch>` senza checkout
  prima.

**La contro-revisione delle correzioni** (Opus) ha trovato due regressioni introdotte dalla 8b, corrette e
ricontrollate:
- con git 2.39 il passo rimesso di un commit che non è il primo non era riconosciuto (git 2.39 aggiunge a `done` anche
  il comando prima): ora si cerca fra le ultime due righe di `done`, con 3 test in più;
- I9 faceva partire un rebase che si fermava a metà su un file non tracciato che il ramo aggiunge (prima il checkout
  rifiutava pulito): ora un controllo prima del rebase (`git diff --diff-filter=A` più il disco e `check-ignore`)
  rifiuta nominando il file, anche sotto una cartella che è un file e con `status.showUntrackedFiles=no`.

Restano come limiti scritti nella scheda `operation` e nel minore 29: con la 2.39, un `--continue` dal terminale
seguito dalla correzione di un file aggiunto, e lo *Skip* dopo un `--continue` rifiutato nel terminale (come
`git rebase --skip`).
