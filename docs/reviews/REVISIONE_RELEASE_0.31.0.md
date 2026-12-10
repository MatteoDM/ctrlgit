# Revisione della release 0.31.0, 10/12/2026

Revisione mirata di ciò che entra nella 0.31.0 dopo la v0.30.1: il diff `v0.30.1..0ab572c6` su `main`, 108 file,
+9.508 / −538 righe, di cui 67 di codice (+6.956 / −411). Sono le fasi 1–4 di [`PIANO_0_31.md`](PIANO_0_31.md):
- il guard e le versioni di git (`681f5840`);
- il *Performance Report* (`3453579e`);
- lo scorrimento e i menu (`448c1592`);
- la misura di base (`841ad305`, solo test `#[ignore]`);
- i minori della 0.30.1 con il rebase di 800 e più commit e la finestra delle PR (`74bed8d4`).

È la fase 5 del piano, chiesta da Matteo prima di `/release`. Nessuna correzione al codice in questa revisione: le
decide la regia con Matteo.

## Riassunto

| Gravità | Quanti | Da v0.30.1 |
| :--- | ---: | :--- |
| **Bloccanti** | 0 | |
| **Importanti** | 2 | I1 è una regressione (con perdita di un file); I2 è una promessa nuova del CHANGELOG non mantenuta |
| **Minori** | 27 | regressioni piccole: i minori 1–6 (e il 10 con git più vecchio della 2.43) |

**Ciò che la release promette regge** nelle parti che contano di più: il rebase con 1.200–1.800 commit già nel ramo di
destinazione apre l'editor con i soli commit nuovi, uguali a `git rebase -i`, su Linux e nella finestra vera su
Windows; cherry-pick, revert, ricerca e stash di file scelti su `--stdin` danno lo stesso risultato di git (2.45.4 e
2.56.1); il *Performance Report* non ha scritto nulla nel repository in nessuno dei casi provati da solo (*Cancel* in
ogni passo, conflitti, rebase in corso, repository spostato, Windows); l'autostash legge include, `onbranch:` e
`mergeOptions` come git in 26 + 69 casi per ciascuna git; la riga delle estensioni sconosciute c'è in tutte le
conferme promesse.

- **I1.** Un `includeIf "hasconfig:remote.*.url:…"` nella configurazione globale (che accende `merge.autoStash` per i
  repository di lavoro) non è visto appena esiste anche un qualsiasi `includeIf "onbranch:"`: il checkout di un ramo
  remoto, il merge trascinato su un ramo non attivo e il checkout di una PR non chiedono, e git cancella il file che
  la domanda doveva nominare. **Regressione** della fase 4. **S**, correzione provata.
- **I2.** Il fetch automatico non è sospeso mentre il *Performance Report* misura: riscrive i rami remoti durante il
  report, che finisce dicendo "Nothing in the repository was changed", e i suoi processi entrano nei tempi. **S**, una
  riga, correzione provata.

Consiglio di correggere prima della release I1 e I2, e con loro le regressioni piccole che costano poco: i minori 1 e
2 (la stessa funzione, `stash_paths_fit`), il 3 (lo stesso file di I1, `checkout_fast_forwards`) e il 6 (un testo).
Il resto va in roadmap con il suo *Fatto quando*. Dettagli in *Consiglio*.

Suite su `0ab572c6`: Linux **3048 passati, 0 falliti, 41 ignorati**; Windows **2939 passati, 0 falliti, 42 ignorati**
(la prima suite Windows completa sul codice finale della fase 4); clippy `-D warnings` pulito su Linux, Windows e
macOS (incrociato); `cargo fmt --all --check` pulito. Lo script delle due git: **1668 test del core passati, 0
falliti** con 2.45.4 e con 2.56.1, generatore compreso.

## Metodo

- **Una build seme** di `0ab572c6` con la selezione dei revisori (`cargo test -p ctrlgit-core --no-run`, il binario
  di test della UI con `--cfg flows_x`, `cargo build -p ctrlgit`) in `~/.cache/ctrlgit-review/rr-0310-seed`, partita da
  una copia reflink del target della fase 4 (4 minuti); poi una copia reflink per ogni revisore. Il binario dell'app
  della seme è quello usato nei percorsi su Xvfb.
- **Cinque revisori indipendenti in parallelo**, ognuno nel suo worktree a `0ab572c6` con la sua cartella target, con
  test esplorativi confrontati con git vero 2.45.4 e 2.56.1 (alcuni casi anche 2.35.8, 2.39.5, 2.42.4):
  - **A**, le liste su `--stdin` e le altre righe di comando (fase 4);
  - **B**, l'autostash della configurazione (fase 4, minori 3, 4, 12 della 0.30.1);
  - **C**, il *Performance Report* (fase 2);
  - **D**, lo scorrimento, i menu e la finestra delle PR (fasi 2b e 4);
  - **E**, il guard e le versioni di git (fase 1), con lo script delle due git.
- **Due revisori nella finestra vera su Xvfb** (F, fasi 1–2b, display `:101`; G, fase 4, display `:102`), con
  `CTRLGIT_CONFIG_DIR` e `HOME` isolati e remoti `file://`, e **quattro prove sul nodo Windows** fatte dalla regia
  (`win.sh shot` e prove con Git for Windows via SSH). Elenco in *Percorsi nella finestra vera*.
- **Le due suite complete** su `0ab572c6`, clippy sui tre sistemi, `fmt --check`.
- **Contro-revisione**: un verificatore indipendente ha riprodotto da zero, con test e git propri, i cinque punti
  proposti come importanti, cercando di smontarli. Due reggono (I1, I2), tre scendono a minori (1, 2, 3). La regia ha
  poi provato sul nodo Windows la formula del verificatore per il minore 2.
- Il lavoro si è fermato per circa cinque ore e mezza (dalle 14 alle 19:40) per il limite delle API: i sette
  revisori sono ripresi da dove erano. F si è fermato una seconda volta (dalle 20:16 alle 00:35) ed è ripreso dal
  percorso 7. Non si è dovuto rifare nulla: suite, clippy e contro-revisione erano finite prima.
- I test esplorativi restano nei worktree dei revisori (`.claude/worktrees/agent-*/crates/…/flows_*`); script,
  tracce e screenshot in `~/.cache/ctrlgit-review/rr-0310-*`. Non sono nel repository.

## Bloccanti

Nessuno.

## Importanti

### I1. `hasconfig:` nella configurazione globale non è visto quando esiste un `onbranch:`

- **Dove:** `crates/ctrlgit-core/src/git/inproc.rs:545`, `on_branch_config` (chiamata da `unpooled_config`). Per
  leggere gli `onbranch:` del ramo su cui girerà il merge, rilegge ogni file di primo livello da solo con
  `gix::config::File::from_paths_metadata` e gli include seguiti: gix (gix-config 0.62.2, `from_bytes_owned` →
  `resolve` senza `search_config`) li risolve file per file, così un `includeIf "hasconfig:remote.*.url:…"` del
  `~/.gitconfig` cerca i remoti solo nel `~/.gitconfig`, che non ne ha. L'apertura normale di gix (il pool, che la
  0.30.1 usava) carica tutti i file senza include e poi chiama `resolve_includes` sull'insieme.
- **Git:** con 2.45.4 e 2.56.1 `hasconfig:remote.*.url` guarda i remoti di tutta la configurazione, `.git/config`
  compreso: `git config --get merge.autostash` dà `true` sia su `main` sia sul ramo del checkout. È l'uso tipico di
  `hasconfig:`: "per i repository di lavoro, nel globale".
- **Scenario:** nel `~/.gitconfig` `[includeIf "hasconfig:remote.*.url:**/up"] path = work.inc`, con `work.inc` che
  dice `merge.autoStash=true`; in un file qualsiasi un `includeIf "onbranch:release/**"` che non c'entra (una chiave di
  firma); `feat` segue `origin/feat` ed è indietro; un file tracciato `x` è diventato la cartella `x/` con l'ignorato
  `x/build.log` (lo stato di I1 della 0.30.0). Checkout di `origin/feat`: `checkout_autostashes` risponde falso, nessuna
  domanda, il `merge --ff-only` fa l'autostash e `x/build.log` sparisce senza Cestino. Senza l'include `onbranch:` la
  domanda c'è.
- **Stessa causa:** il merge trascinato su un ramo non attivo (`Autostashes::Merge { into: Some(b) }`) e il checkout di
  una PR (`merge_autostash_on(Some(head))`; per le PR l'OR con `merge_autostash_on(None)` copre in parte).
- **Verifica:** revisore B, core con 2.45.4 e 2.56.1 (`b_remote_checkout_with_hasconfig_and_an_onbranch_include`,
  `b_onbranch_of_the_branch_the_merge_runs_on`) ed e2e (`e2e_b_remote_checkout_hasconfig_global_and_an_onbranch_include`:
  nessuna domanda, `x/build.log` cancellato, "Checked out 'feature' and fast-forwarded it"); verificatore,
  `flows_v_hasconfig.rs`: le tre funzioni (`checkout_autostashes`, `merge_autostash_on(feat)`,
  `merge_autostashes(into feat)`) vere senza `onbranch:`, false con.
- **Regressione:** sì, della fase 4 (`unpooled_config`/`on_branch_config`). Combinazione rara, ma la domanda manca e
  il file si perde; rompe anche la promessa del CHANGELOG ("reads the git configuration as git does", `includeIf`).
- **Correzione:** in `on_branch_config` caricare i file con `includes::Options::no_follow()` e poi
  `file.resolve_includes(options)` una volta sul file unito, come fa l'apertura di gix. Provata dal verificatore: il
  suo test passa e passano i 19 test di `git_autostash`. Aggiungere il caso a
  `merge_autostash_in_an_included_file_or_an_onbranch_include_is_read_as_git_reads_it`. **S.**

### I2. Il fetch automatico gira mentre il *Performance Report* misura

- **Dove:** `crates/ctrlgit-ui/src/app/messages.rs:121` e `:136` sospendono il refresh periodico e quello del watcher
  se `perf_report.is_some()`; subito dopo `maybe_start_auto_fetch` (`messages.rs:139`, `refresh.rs:397`) non guarda il
  report. Alla fine del fetch `messages.rs:234` fa `refresh_incremental()` senza condizioni, e dopo un fetch riuscito
  parte `lfs_auto_prune` (`app.rs:2217`).
- **Git:** un `git fetch` vero: scrive `FETCH_HEAD`, `refs/remotes/*`, i loro reflog e gli oggetti.
- **Scenario:** un clone con l'origin avanti di un commit e il fetch automatico acceso (il predefinito, ogni 5
  minuti); *Help → Performance Report* quando manca poco all'intervallo. Il fetch parte a metà report:
  `refs/remotes/origin/main`, il suo reflog e `refs/remotes/origin/HEAD` riscritti, tre oggetti nuovi,
  `.git/ctrlgit/remote-tags` creato; il testo finisce con "Nothing in the repository was changed", e i frame e il
  refresh misurati contengono i processi del fetch (sul PC di lavoro, con l'antivirus, proprio il costo che il report
  dovrebbe isolare).
- **Quanto è probabile:** il report non parte mentre un fetch gira (`repo_busy`), ma nulla impedisce al fetch di
  partire dopo. Sul repository di 100.000 file del nodo Windows il report dura almeno un minuto e mezzo: con
  l'intervallo di 5 minuti circa 3 report su 10 si sovrappongono a un fetch.
- **Verifica:** revisore F nella finestra vera (`~/.cache/ctrlgit-review/rr-0310-f/traces/01-perfreport.log`, righe
  39–57: le dieci letture di `git status` cronometrate, poi `git fetch --all … --prune`, `git remote`,
  `git ls-remote --tags origin`, poi il guard del discard del report); revisore C, e2e `x_c_the_background_fetch_runs_while_the_report_measures` (`origin/main` da
  `988ff3e…` a `29c27c2…` durante il report); verificatore, e2e
  `flows_x_v_auto_fetch_runs_while_the_performance_report_measures` (il fetch gira per 8 frame dentro il report). Il
  test e2e del repository non lo vede: la sua fixture non ha remoti.
- **Regressione:** no, la funzione è nuova; è una promessa del CHANGELOG ("It changes nothing in the repository") non
  mantenuta.
- **Decisione:** le *Decisioni prese* della fase 2 dicono che il report sospende il refresh periodico e quello del
  watcher "perché le letture cronometrate non si sovrappongano"; il fetch non è nominato. È un completamento della
  decisione, non una riapertura.
- **Correzione:** `|| self.perf_report.is_some()` fra le condizioni di `maybe_start_auto_fetch`: il fetch rimandato
  parte appena il report finisce. Basta da sola (provata dal verificatore: il suo test passa). Un e2e con un remoto
  `file://` avanti e il fetch scaduto a report avviato. **S.**

## Minori

Per ognuno: dove, che cosa, verifica, regressione, correzione e taglia, *Fatto quando*. I minori 1–3 erano proposti
importanti e la contro-revisione li ha scesi.

### Regressioni piccole di questa release

1. **Lo stash di file scelti oltre `ARG_MAX` resta a metà su Linux e macOS.** `crates/ctrlgit-core/src/ops/stash.rs:47`
   e `:89-95`: `stash_paths_fit` è sempre vero fuori da Windows, i percorsi vanno a `git stash push` con
   `--pathspec-from-file` (`ops/index.rs:66`), e `builtin/stash.c` (2.56, righe 1783–1810) salva lo stash e poi passa
   i pathspec sulla riga di comando di `git add` e `git diff-index`. Con 26.000 file scelti (2,2 MB):
   `PartlyDone("The stash was saved, but git could not clean the working tree (fatal: cannot exec 'add': Argument
   list too long)…")`, uno stash e tutti i file ancora cambiati. Nulla si perde e il messaggio dice il vero. Nella
   0.30.1 la riga di `git stash push` falliva prima (E2BIG) fino a circa 18.000 file; fra 17.600 e quella soglia faceva
   già lo stesso `PartlyDone` (i figli ricevono `:(literal,prefix:0)`, 9 byte in più per percorso). Su macOS
   (`ARG_MAX` 1 MiB, ambiente compreso) da circa 9.000 file. Riprodotto da A (`flows_a_stash_paths::more_than_arg_max_on_linux`,
   2.56.1) e dal verificatore (`flows_v_stash_argmax.rs`, 2.56.0 e 2.45.4). Gli altri usi di `git_exec_pathspecs`
   (`add`, `restore`, `checkout` del guard) non passano i pathspec a processi figli. **Regressione** nel modo di
   fallire, oltre circa 18.000 file scelti a mano. Correzione: il controllo vale su ogni sistema, con un budget in
   byte sulla riga dei figli (Σ(spec + 18) ≤ circa 768 KiB, sicuro anche su macOS), e il messaggio senza "on Windows".
   **S.** *Fatto quando* su Linux uno stash di 26.000 file scelti è rifiutato con "Nothing was stashed", senza stash e
   con i file intatti (test core).
2. **Su Windows lo stash di file scelti è rifiutato prima del necessario.** `stash.rs:89-95` conta Σ(`:(literal)` +
   percorso + 3) ≤ `COMMAND_LINE_BUDGET` (24.000). La riga vera dei figli di git (`git add -- ':(literal,prefix:0)…'`,
   `git diff-index … --`; Git for Windows mette le virgolette solo con spazi, tab, `*`, `?`, `{` o `'`) è 55 + Σ(percorso
   + 20, + 2 con le virgolette). Provato sul nodo Windows con Git for Windows 2.56.1 e i percorsi su `--pathspec-from-file`
   come li manda la 0.31, percorsi da 90 caratteri: con 290 file git fa lo stash (riga dei figli 31.955; la 0.31
   rifiuta, conto 29.870); con 300 e 301 "cannot spawn git: Filename too long", stash salvato e file ancora cambiati.
   Con 250 percorsi da 99 caratteri (conto 28.000) git riesce, la 0.31 rifiuta. La 0.30.1 non arrivava davvero a
   32.600: oltre il limite dei figli faceva quel `PartlyDone`, che la fase 4 ha trovato e trasformato in un rifiuto
   prima di toccare nulla. Ora si perde il 7–23 % dei file stashabili, secondo la lunghezza dei percorsi (con 89
   caratteri: 300 nella 0.30.1, 235 nella 0.31). Il rifiuto è chiaro e arriva prima. Anche `docs/USER_GUIDE.md:345`
   ("past about 400 files of a deep folder") è impreciso: una cartella profonda è rifiutata da circa 200 file.
   **Regressione** nella fascia. Correzione: contare la riga dei figli, Σ(spec + 12) ≤ 32.000, e la guida con il
   numero vero. **S.** *Fatto quando* un test unitario di `stash_paths_fit` accetta 288 percorsi da 89 caratteri e
   rifiuta 301, e la guida dice il limite vero.
3. **Con "Git only" il checkout di un ramo remoto lancia 3 processi git in più prima del checkout, 5 con
   l'impostazione.** `crates/ctrlgit-core/src/ops/branch.rs:215-250`, `checkout_fast_forwards`: fino a tre
   `reference_exists` (`git show-ref --verify`, a `:7-15`) e due `git config` prima del checkout, anche senza
   impostazioni dell'autostash; il commento di `checkout_autostashes` dice "The configuration is read first", il
   codice legge prima i ref. Conti del verificatore (2.45.4 e 2.56.1), processi prima + nel checkout: `origin/lone`
   3 + 7 (0.30.1: 0 + 7), `origin/feature` 5 + 10 (0.30.1: 2 + 10); con le letture in processo, il default, 0 prima.
   Con `merge.autoStash` acceso G ha contato nella finestra 24 processi dal clic alla domanda (`mergeOptions` letto 3
   volte, `merge.autoStash` 2, `show-ref --verify` 9, compresi `refs/heads/refs/remotes/origin/feature` e
   `refs/remotes/refs/remotes/origin/feature`: il nome completo ripassato dalla risoluzione abbreviata): sul nodo
   Windows 1–2 s prima della domanda. Riprodotto da B (`b_processes_without_settings`, e2e
   `e2e_b_git_only_remote_checkout_processes_before_the_checkout`), G (percorso 11) e dal verificatore
   (`flows_v_checkout_processes.rs`). **Regressione**, solo con "Git only" o quando l'apertura in processo fallisce.
   Correzione: leggere prima la configurazione (`merge_autostash_on` sul nome locale ricavato dal nome remoto) e i ref
   solo con l'autostash acceso; il nome completo `refs/remotes/…` senza la risoluzione abbreviata. **S.** *Fatto
   quando* con "Git only" e senza impostazioni `origin/feature` costa quanto nella 0.30.1 e `origin/lone` al più 2
   processi in più (test che conta i processi), e con l'impostazione nessun `show-ref` su un nome già completo.
4. **Un passaggio "solo logica" di eframe fa scalare due volte gli eventi della rotella.** `crates/ctrlgit-ui/src/app.rs:5297-5326`
   (`raw_input_hook`); eframe 0.37 `native/run.rs:265-283` fa un passaggio `PassMode::LogicOnly` quando un
   `RedrawRequested` è in ritardo di 250 ms o la finestra è nascosta: `update_logic_only` chiama `prepare_raw_input`,
   il hook scala, nessun passaggio di egui consuma gli eventi, l'input resta in `pending_raw_input` e al frame dopo il
   hook li scala di nuovo. Un gesto di 20 pixel scorre 198 punti invece di 60, uno scatto a *Scroll Speed* 200% 400
   invece di 200. Riprodotto da D con un e2e che simula il percorso di eframe
   (`e2e_d_a_wheel_event_kept_by_a_logic_only_pass_is_scaled_once`); che il percorso venga preso dal vivo è solo letto.
   **Regressione** (la 0.30.1 non toccava la rotella), rara. Correzione: il hook ricorda quanti eventi ha scalato in
   un passaggio dopo cui `ui()` non è girata e salta quei primi N (eframe li mette sempre in testa). **S.** *Fatto
   quando* il test passa, con un commento in `scroll.rs` che cita `pending_raw_input`.
5. **Lo `Start` che `PixelGesture` aggiunge toglie la morbidezza allo scatto che arriva subito dopo.** `crates/ctrlgit-ui/src/scroll.rs:170-210`:
   dopo lo `Start` inserito egui resta `InTouch` fino a un `End` o 150 ms, e lì uno scatto (`Line`) arriva tutto nel
   primo frame (100 punti invece di 31,9). Succede con una rotella ad alta risoluzione su Wayland, che manda pixel
   senza `Start` e righe insieme, e su macOS con un mouse "smooth" (lì `InTouch` dura fino a 1 s). Sonda di D
   (`e2e_d_probe_a_notch_after_pixels_without_a_start_is_smoothed`); il comportamento delle rotelle vere è letto in
   winit. **Regressione** piccola, solo Wayland e macOS. Correzione: chiudere lo pseudo-gesto con un `End` nel frame in
   cui arriva un `Line`, o non aprirlo entro 150 ms da uno scatto. **S–M.** *Fatto quando* la sonda passa, oppure la
   voce di roadmap "Lo scorrimento: ciò che resta da provare" nomina il caso e Matteo lo valuta nella prova su Wayland.
6. **`'--autostash'` nella domanda si legge ancora come un trattino solo.** `crates/ctrlgit-ui/src/app/git_autostash.rs:410`:
   nel font proporzionale dell'app, al 100%, i due `-` stanno a 1 pixel e `'--autostash'` sembra `'–autostash'` anche
   tra virgolette (G, `~/.cache/ctrlgit-review/rr-0310-g/shots/07c-zoom.png`, `07c-zoom2.png`). Il testo è della fase
   4, che correggeva proprio questo (minore 16 della 0.30.1) con le virgolette: non basta. **Regressione** del
   rimedio, non del testo di prima. Correzione: l'opzione e la chiave di configurazione in monospace (`RichText::code`)
   dentro il messaggio. **S.** *Fatto quando* nel dialogo al 100% `--autostash` e `branch.main.mergeOptions` sono in
   monospace e uno screenshot mostra i due trattini separati.

### Autostash della configurazione

7. **Il *Rebase* trascinato su un ramo non attivo legge `rebase.autoStash` con l'`onbranch:` del ramo attivo.**
   `crates/ctrlgit-ui/src/app/actions.rs:774-783` (`DropAction::Rebase`): `Autostashes::Setting(Rebase)` legge
   `AutostashConfig::read(root, None)`, ma il job fa prima `check_out_first(branch)` e poi `git rebase`, che legge
   `rebase.autoStash` sul ramo appena estratto (2.45.4 e 2.56.1). Con `rebase.autoStash=true` solo in
   `includeIf "onbranch:topic"`, `main` attivo e `topic` trascinato su `side`: nessuna domanda, il rebase fa
   l'autostash e `x/build.log` si perde; l'inverso chiede senza motivo. Riprodotto da B
   (`b_dropped_rebase_of_another_branch_and_onbranch`). Non è una regressione (uguale alla 0.30.1); la correzione della
   fase 4 ("onbranch del ramo del merge") non ha coperto il rebase. Correzione: un `Autostashes::Setting` con il ramo,
   letto con `AutostashConfig::read(root, Some(branch))`. **S.** *Fatto quando* il trascinamento di un ramo non attivo
   chiede secondo l'`onbranch:` di quel ramo, con un test core e uno e2e.
8. **Nel worktree collegato `includeIf "gitdir:<principale>/.git/worktrees/<nome>"` non è visto.** gix (il pool e
   `unpooled_config`) valuta `gitdir:` sulla cartella git comune; git 2.45.4 e 2.56.1 sulla cartella del worktree. Con
   `merge.autoStash` in quell'include, un merge nel worktree fa l'autostash e CtrlGit non chiede. È lo specchio del
   minore 13 della 0.30.1 (`gitdir:<principale>/.git`, applicato da gix e non da git). Riprodotto da B
   (`b_linked_worktree_matrix`). Non è una regressione. Correzione: rivalutare le condizioni con la cartella git del
   worktree, come fa già `on_branch_config` con `repo.git_dir()`, o scriverlo nei *Limiti noti*. **S–M.** *Fatto
   quando* il caso chiede, oppure è nei *Limiti noti* accanto al minore 13.
9. **La domanda del checkout di un ramo remoto finisce con "then the checkout runs and puts your changes back".**
   `crates/ctrlgit-ui/src/app/git_autostash.rs`, `then` in `git_autostash_question`: l'apertura dice giustamente
   "After the checkout, before 'feature' is fast-forwarded…", la chiusura no. Per una PR che fa il fast-forward dopo il
   checkout (Azure DevOps, Bitbucket, la CLI) l'apertura dice ancora "Before the checkout". Solo lettura (B); gli e2e
   controllano solo l'inizio del testo. Non è una regressione. **S.** *Fatto quando* il testo nomina il fast-forward
   nei due casi e un test unitario controlla la frase intera.
10. **Finish Checking Out lascia uno stash con un file troncato da git e un messaggio impreciso.**
    `crates/ctrlgit-ui/src/app/half_done.rs:200-211` (`AutostashPopped::UntrackedKept`) e la logica che tiene i file
    "not the version of 'origin/feature'". Scenario di G: `feature` aggiunge 30.000 file, il ramo locale è indietro di
    un commit; checkout di `origin/feature`, *Cancel* dopo 0,25 s ("Checkout Cancelled", 12.458–14.228 file), *Finish
    Checking Out*. Il file che git stava scrivendo (`many/d028/f14227.txt`) resta troncato e non tracciato, CtrlGit non
    lo toglie perché è diverso dalla versione di `origin/feature`: il primo `git checkout` fallisce su di lui, `git stash
    push --include-untracked` lo porta via, `checkout` e `merge --ff-only` riescono, `git stash pop --index` fallisce
    sul file che il checkout ha riscritto. Alla fine `feature` è giusto, ma `stash@{0}: CtrlGit autostash before checking
    out 'origin/feature'` resta con il file troncato, la barra di stato dà un'informazione (la console ha due avvisi) e
    il messaggio dice "your untracked files … are kept in the stash" quando l'unico non tracciato dell'utente era già
    tornato. Succede anche senza nessuna impostazione dell'autostash (prova di controllo). Riprodotto da G
    (percorso 9, `09e`–`09k`, tracce `09-finish-checkout.log`, `09-control.log`). Non è una regressione (uguale alla
    0.30.1, letto con `git show`). Correzione: un file creato dal checkout interrotto e non fra le modifiche elencate
    prima è una scrittura a metà di git, e *Finish*/*Put Back* lo tolgono; se lo stash resta, il messaggio nomina solo i
    file che non sono tornati. **M.** *Fatto quando* dopo *Cancel* e *Finish Checking Out* sul repository di 30.000 file
    non resta nessuno stash, l'albero è quello di `origin/feature` con le sole modifiche dell'utente, e un e2e copre il
    file troncato.

### Le liste su `--stdin`

11. **Con git più vecchio della 2.43 l'ordine del cherry-pick si perde in silenzio** (domanda). `crates/ctrlgit-core/src/ops/replay.rs:516-517`
    (`in_graph_order`) mette `--not` nello standard input; il commento dice "git 2.42 and later". Con 2.39.5 `fatal:
    options not supported in --stdin mode`; con 2.42.4 `--not` è ignorato e `rev-list` percorre tutta la storia; da
    2.43 va. Un cherry-pick di 500 commit fatti nello stesso secondo con 2.39.5 li applica nell'ordine della selezione
    invece che dal più vecchio. Riprodotto da A (`flows_a_replay`). **Regressione** per git < 2.43. Il minimo provato
    è 2.45 (decisione di Matteo) e sotto c'è solo l'avviso; ma Debian 12 ha 2.39 e la prima fase della candidata alla
    1.0 è per lei. **Domanda per Matteo:** va bene un fallimento silenzioso sotto la 2.43 fino a quella fase? La
    correzione costa poco: la riga `^{base}^@` al posto di `--not\n{base}^@`, provata da A con 2.35.8, 2.39.5, 2.42.4,
    2.45.4 e 2.56.1. **S.** *Fatto quando* `flows_a_replay::cherry_pick_under_and_over…` passa con 2.39.5 e il
    commento non nomina più la 2.42.
12. **Una riga vuota nello standard input fa smettere git di leggere, senza errore.** `stdin_lines`
    (`interactive_rebase.rs`), usata da `replay.rs`, `repo.rs` e `cherry_pick_plan`: con 2.39.5–2.56.1 `log`,
    `rev-list` e `revert --stdin` si fermano alla prima riga vuota (`printf 'A\n\nB\n' | git revert --stdin` fa solo A
    ed esce con 0). Oggi nessuna lista ha elementi vuoti, salvo forse il ripiego di `in_graph_order`, che restituisce
    la lista com'è arrivata. Nella 0.30.1 un argomento vuoto dava un errore di git. Riprodotto con git (A). **S.**
    *Fatto quando* `stdin_lines` rifiuta o salta gli elementi vuoti o con `\n`, con un test unitario: una lista con `""`
    in mezzo dà errore o la lista intera, mai una parte.
13. **`octopus_merge_base` a lotti di 200 non dà lo stesso risultato di una sola chiamata.** `interactive_rebase.rs:691-709`:
    con un incrocio di merge e 201 punte una chiamata dà `X1`, i lotti `O` (riprodotto da A, 2.45.4 e 2.56.1). Il
    risultato è comunque un antenato comune di tutti: `in_graph_order` può solo percorrere più storia, e `drop_plan`
    rifiuta comunque un intervallo con merge. Correzione: il commento dice "un antenato comune, non sempre il più
    recente". **S.** *Fatto quando* il commento lo dice, o un test con l'incrocio controlla l'ordine del cherry-pick.
14. **Dopo un cherry-pick di 250 commit il pannello resta su "250 Commits Selected" di prima**, con l'intestazione
    tagliata ("250 Commits Selec…") e nessun messaggio di fine; `rev-list --no-walk=unsorted --min-parents=2 --stdin`
    gira due volte per azione (G, percorso 2, `02a`–`02q`). Da guardare con la revisione dell'interfaccia. **S.**
    *Fatto quando* dopo il cherry-pick la selezione passa ai commit nuovi (o si svuota) con un messaggio di fine, e la
    lettura dei merge gira una volta.

### *Performance Report*

15. **Negli errori resta il percorso del repository principale di un worktree collegato.** `crates/ctrlgit-core/src/perf_report.rs:193`
    (`scrub`) sostituisce la radice aperta, `HOME` e `USERPROFILE`; in un worktree collegato con l'indice illeggibile
    git (`fatal: /…/client-acme-main/.git/worktrees/wt/index: index file open failed`) e gix nominano la cartella del
    principale, che finisce due volte nel testo (nella home diventa `~/…/client-acme-main/…`). Su Windows il caso
    realistico è un indice tenuto aperto dall'antivirus. Riprodotto da C (`flows_c_a_linked_worktree_error_names_the_main_repository`).
    Non è una regressione. Correzione: anche la cartella git e quella comune in `scrub`, dette `<repository's git
    folder>`. **S.** *Fatto quando* il test core con il worktree collegato passa: nessun nome della cartella principale
    nel testo.
16. **Con l'indice sparso il verdetto dello stato confronta un lettore che il refresh forse non usa.** `perf_report.rs:155-165`
    scrive "status read by: the faster of the two, timed here (sparse index)", ma il verdetto (`:609`) è sempre in
    processo / `git status`: con gix più lento di `git status` dice *FAIL* anche se il refresh usa il più veloce. Solo
    lettura (C). **S.** *Fatto quando* un test unitario di `Report::text` con lo stato sparso e il lettore in processo
    più lento dà *pass*, o una nota accanto al verdetto spiega il confronto.

### Scorrimento e menu

17. **Con *Una schermata alla volta* di Windows uno scatto salta righe mai mostrate.** `crates/ctrlgit-ui/src/scroll.rs:118-126`:
    `MouseWheelUnit::Page` diventa in egui l'altezza della finestra, non della vista sotto il puntatore. Finestra di
    900 punti, grafo di 23 righe visibili: lo scatto scorre 900 punti e 7 righe non compaiono mai; in una lista corta di
    più. Esplora file scorre di una pagina della vista. La guida dice "the height of the window" (vero); il CHANGELOG
    dice "as Windows' own apps and the browsers do" (non per questo caso). Riprodotto da D
    (`e2e_d_one_screen_a_notch_skips_no_row_of_the_graph`). Non è una regressione (prima l'impostazione era ignorata).
    Correzione: la pagina della vista sotto il puntatore (per il grafo la pagina di PagGiù, `graph/canvas.rs:2796`;
    per le `ScrollArea` l'altezza dell'area), **M**; o il CHANGELOG senza la promessa, **S**. *Fatto quando* uno scatto
    con *Una schermata* nel grafo non salta righe, oppure il CHANGELOG non promette più "as Windows' own apps do" per
    quel caso.
18. **Il menu contestuale dei rami remoti e "Filter Graph by …" con un percorso lungo sono larghi quanto la
    finestra** (G, `11g-menu.png`, `09i-menu.png`, percorso 4). Regressione non verificata. **S.** *Fatto quando* il
    menu di `origin/feature` e quello di un file con un percorso di 150 caratteri non superano circa 420 punti, con il
    testo tagliato e intero al passaggio del mouse.
19. **Sospetto, non riprodotto: il terminale a schermo intero perde distanza.** `terminal.rs:869-886` manda al
    massimo 10 frecce per frame ma toglie da `scroll_rest` tutte le righe: con i pixel × 3 senza morbidezza
    (`InTouch`) un gesto veloce su Wayland oltre circa 53 pixel per frame in `less` o `vim` perde l'eccesso. La regola
    dei 10 c'era già; ora ci si arriva più facilmente. Solo lettura (D). **S.** *Fatto quando* un e2e del terminale in
    modalità schermo intero con un gesto di 200 pixel in un frame scorre tutte le righe, o la voce Wayland della
    roadmap lo nomina.

### Guard e versioni di git

20. **L'avviso dice che sotto la 2.43 le conferme sbagliano ciò che va perso; i test dicono sotto la 2.37**
    (domanda). `crates/ctrlgit-ui/src/app/git_check.rs:13-22` (`old_git_detail`, test a `:163`), `README.md`
    (*Prerequisites*), `docs/USER_GUIDE.md` (*Git check*), `CHANGELOG.md`: "with a git older than 2.43 also what a
    discard or a Hard Reset throws away". E ha lanciato i 15 file di test del guard e i 100 casi del generatore: verdi
    con 2.42.4 e 2.39.5; con 2.35.8 falliscono 4 test di `working_tree_preview` (sparse checkout) e il generatore
    (voce 3 della roadmap "Le git più vecchie della 2.45", "sotto la 2.37"). Sotto la 2.43 fallisce davvero il push con
    lease (voce 1), che l'avviso dice già. Allarma più del vero (Debian 12, 2.39). Non è una regressione. Il testo è
    della fase 1: **domanda per Matteo** se va ristretto. Correzione: "older than 2.37" per le conferme, nei quattro
    posti e nel test. **S.** *Fatto quando* avviso, README, guida e CHANGELOG nominano per le conferme la versione che i
    test dimostrano, e il test di `old_git_detail` la controlla.
21. ***Restore File / Restore Files* e *Undo Stash Apply* non hanno la riga delle estensioni sconosciute.**
    `crates/ctrlgit-ui/src/app/prompt_modal.rs:1512-1555` (Restore) e `:1608` (`undo_stash_apply_question`): il core
    aggiunge le estensioni a ogni anteprima (`working_tree_preview.rs:681`), ma `guarded_action` (`:385`) manda al guard
    solo discard e Hard Reset. Il CHANGELOG non le promette. Solo lettura (E). Non è una regressione. Correzione:
    `unknown_extensions(root)` letta sul thread che già legge il Restore (`restore_file.rs:61`) e il piano dell'Undo
    (`conflicts.rs:1057`), e `extensions_note` nella domanda; o una voce in roadmap accanto a quella dei sottomoduli.
    **S.** *Fatto quando* le due domande aggiungono la riga con un test, oppure la voce è in roadmap.
22. **La guida cita la riga delle estensioni con un testo diverso.** `docs/USER_GUIDE.md`, "A repository extension
    CtrlGit does not know": in corsivo "*…may throw away files this list does not name…*", il codice dice "this
    question does not name" (E, visto nel dialogo). **S.** *Fatto quando* la frase in corsivo della guida è quella del
    dialogo, parola per parola.
23. **Un repository che git rifiuta (versione 1 con un'estensione che nessuna git conosce) si apre con una domanda di
    fiducia che non dice perché.** `trust.rs:492-502` (scelta voluta, C1 del 25/11): *Trust This Repository?* elenca
    "settings (could not be read)" fra ciò che gira, senza dire che git rifiuta il repository per `extensions.x`
    (2.45.4 e 2.56.1: `fatal: unknown repository extension found`). Riprodotto da E
    (`e2e_flows_e_opening_a_git_refused_repository`). Non è una regressione. **S.** *Fatto quando* la domanda di quel
    repository dice che git lo rifiuta e quale estensione lo causa.
24. **`scripts/test-guard-with-git.sh` risolve una cartella relativa dalla radice del repository, non da dove lo si
    lancia** (`cd "$(dirname "$0")/.."` prima di `[[ -d "$wanted" ]]`). Con un percorso assoluto, l'esempio di
    `docs/DEVELOPMENT.md`, va. Solo lettura (E). **S.** *Fatto quando* `scripts/test-guard-with-git.sh ./bin` lanciato
    fuori dalla radice prende quella `./bin`.


### Dalla finestra vera, fasi 1–2b

25. **Il report scrive "stage 100 ms … limit 100 ms: FAIL".** `crates/ctrlgit-core/src/perf_report.rs:504-511` (`ms`,
    da 10 ms in su senza decimali) e `:690` (`worst <= CLICK_LIMIT`): 100,4 ms si scrive "100 ms" ed è *FAIL*, 99,6 ms
    si scrive "100 ms" ed è *pass*. Visto da F nella finestra e negli appunti (`traces/01-clipboard.txt`). Non è una
    regressione. **S.** *Fatto quando* nessun valore oltre il limite si scrive uguale al limite (test unitario con
    100,4 e 99,6 ms).
26. **Il messaggio del report fermato da un cambio di scheda dice "unanswered" ed è tagliato.**
    `crates/ctrlgit-ui/src/app/repo_windows.rs:132` e `:167`: "Closed the Performance Report unanswered: about small",
    nella barra di stato "Closed the Performance Report u…" anche con 400 punti liberi accanto. Il report si ferma
    bene e la vista torna com'era (F, percorso 3). Non è una regressione. **S.** *Fatto quando* il report fermato ha una
    frase sua ("Performance Report stopped: another repository was shown") e la si legge intera.
27. **Sospetto: le liste scorrono il 15 % meno del grafo per scatto.** Su Xvfb, zoom e velocità al 100%: grafo, diff e
    Impostazioni 200 punti per scatto (doppio su Xvfb), la lista *Unstaged* dell'ispettore con 121 file circa 169, in
    due giri. Causa non trovata, forse Xvfb e llvmpipe (F, percorso 6). **S** da misurare. *Fatto quando* misurato sul
    nodo Windows (120 file non tracciati, uno scatto sul grafo e uno sulla lista): se la lista scorre meno di 100 punti
    per scatto si corregge, altrimenti si scrive che è solo Xvfb.

Il minore 23 (la domanda di fiducia di un repository che git rifiuta) l'ha visto anche F nella finestra: dopo *Trust
and Open* il repository si legge in processo ma ogni azione git fallisce.

**Domanda per Matteo, non un difetto:** con le git uscite la riga delle estensioni sconosciute non compare mai nella
finestra: con `repositoryformatversion=1` e un'estensione sconosciuta git 2.56.1 rifiuta il repository, e discard,
*Discard All* e Hard Reset si rifiutano con l'errore di git (sicuro; F, percorso 9). La riga serve solo con una git più
nuova di CtrlGit, ed è coperta dai test (core con `as_if_unknown`, e2e con un'anteprima finta). Basta così, o serve un
test con una git finta?

## Contro-revisione

Un verificatore indipendente ha riprodotto da zero, con test e git propri (2.56.0 di sistema, 2.45.4 e 2.56.1), i
cinque punti proposti come importanti, senza i test dei revisori:

| Punto proposto | Verdetto | Perché |
| :--- | :--- | :--- |
| B-I1, `hasconfig:` + `onbranch:` | **regge, I1** | riprodotto; causa in gix-config confermata; correzione provata |
| C-I1, fetch durante il report | **regge, I2** | riprodotto in un e2e suo; circa 3 report su 10 sul repository grande; correzione di una riga provata |
| A-I1, stash oltre `ARG_MAX` | scende, **minore 1** | la 0.30.1 faceva già lo stesso `PartlyDone` in una fascia; nulla si perde |
| A-I2, budget dello stash su Windows | scende, **minore 2** | la 0.30.1 oltre il limite dei figli faceva `PartlyDone`; si perde il 7–23 % della fascia, con un rifiuto chiaro (formula provata dalla regia sul nodo Windows) |
| B-I2, processi con "Git only" | scende, **minore 3** | +3 processi su 10–15, in una modalità non predefinita, al clic |

## Percorsi nella finestra vera

**Su Windows** (regia; build debug di `0ab572c6` sul nodo, Git for Windows 2.56.1, Defender con la protezione in tempo
reale spenta):
- **W1** (`target/win-shots/20261210-141413-13405`, repository `target/bench/rebase-onto` del nodo: 5.917 file, 1.800
  commit già in `landed`): tre e tredici scatti della rotella sul grafo; *Interactive Rebase Current Branch onto…
  landed*: l'editor si apre con i soli commit nuovi (dallo `step 1549` in giù), la traccia ha `log --no-walk=unsorted
  … --stdin` e righe corte (nella 0.30.1 falliva da 800 commit); *Escape*; *Help: Performance Report* fino alla fine:
  ogni riga *pass*, nessun percorso nel testo. Stato del repository prima e dopo identico (HEAD, rami, indice con
  impronta e data, file di `.git`, stash).
- **W2** (`target/win-shots/20261210-194024-252876`, repository usa e getta di 400 commit con due file modificati e un
  non tracciato): menu *File* con una sola *Open Repository…* (`Ctrl+O`), menu *Help* (*Keyboard Shortcuts*,
  *Performance Report*, *Check for Updates*); il report con le modifiche (stage e discard su un file cambiato, guard
  152 ms, tutto *pass*, nessun percorso; nella traccia nessun comando git che scrive); la palette *Scroll Speed* apre
  *Appearance*; la pagina delle scorciatoie.
- **W3** (SSH, Git for Windows 2.56.1): lo stash di 250 file scelti da 99 caratteri con la riga della 0.30.1 riesce
  (la 0.31 lo rifiuta); con `--pathspec-from-file`, come la 0.31, 290 file da 90 caratteri riescono e 300 e 301
  lasciano lo stash a metà (*Filename too long*). Base del minore 2.

**Su Linux, fasi 1–2b** (F, Xvfb `:101`, e `:104` per la barra stretta; screenshot e tracce in
`~/.cache/ctrlgit-review/rr-0310-f/`):

| # | Che cosa | Esito |
| ---: | :--- | :--- |
| 1 | *Help → Performance Report* su un repository con modifiche, un non tracciato e un ramo dal nome riconoscibile | regge (minore 25): testo uguale nella finestra e negli appunti, nessun percorso, nome utente, file o ramo; impronta del repository, `.git` compreso, uguale; nella traccia solo letture |
| 2 | *Cancel* durante il discard (due volte) e durante il refresh dopo, poi uno stage vero | regge: impronta uguale, "Performance Report cancelled", lo stage vero funziona |
| 2b | Il fetch automatico durante il report | **I2** |
| 3 | Cambio di scheda a metà report, la palette *Help: Performance Report* | regge (minore 26) |
| 4 | 60 s fermo, senza e dopo un report | regge: 0 processi git; le letture del refresh periodico uguali prima e dopo |
| 5 | *Scroll Speed* a 200% salvata; 999, 7, −5, 0,1234, `"abc"`, `null` nel campo e nel `config.json` | regge: tenuta nei limiti o riparata (`config.json.bak`), nessun crash |
| 6 | La rotella su grafo, lista, diff; `Shift`, `Ctrl`; zoom 100/150%, velocità 50/100/200% | regge (minore 27): lo zoom non accorcia, la velocità moltiplica; `Shift` scorre di lato; `Ctrl` non scorre (come dice la guida; il piano dice "zoom": testo impreciso del piano) |
| 7 | Menu *File* e *Help*, `Ctrl+O` e `Ctrl+T` con il selettore vero, barra stretta | regge: una sola *Open Repository…*; *Help* dentro *File* con la barra stretta |
| 8 | Pagina delle scorciatoie, larga e stretta | regge |
| 9 | Estensioni sconosciute: versione 1 e 0, `worktreeConfig` | regge (minore 23 e la domanda sopra) |
| 10 | L'avviso con 2.44.4, 2.39.5 e 2.45.4, e uno stage | regge |


**Su Linux, fase 4** (G, Xvfb `:102`, 11 percorsi e due di controllo, 111 screenshot in
`~/.cache/ctrlgit-review/rr-0310-g/shots/`, tracce in `traces/`):

| # | Che cosa | Esito |
| ---: | :--- | :--- |
| 1 | *Interactive Rebase* su un ramo con 1.200 dei suoi commit già applicati | regge: 30 commit nuovi, uguali a `GIT_SEQUENCE_EDITOR=cat git rebase -i`; righe su stdin (la più lunga 256 caratteri); albero e soggetti come git |
| 2 | Cherry-pick di 250, revert di 250, 650 e 3 | regge (minore 14): `cat-file --batch-check`, stdin oltre il budget, alberi e ordine come git |
| 3 | Ricerca e rami nascosti | regge, in processo e "Git only" (revisioni su stdin) |
| 4 | Stash di 3, 341 e 400 file scelti, nomi con spazi e non ASCII; *Pop*, *Apply* | regge (minore 18) |
| 5 | `merge.autoStash` in un file incluso dopo l'apertura: domanda, *Cancel*, *Stash Anyway* | regge: *Cancel* senza processi git, *Stash Anyway* mette `x/build.log` nel Cestino; git vero lo perde |
| 6 | `includeIf "onbranch:feature"`, anche dopo un cambio di ramo da terminale | regge |
| 7 | `mergeOptions` `'--autostash'`, `--autost`, `--autost --no-autostash` | regge (minore 6) |
| 8 | Checkout di un ramo remoto dopo un `feature` creato da terminale | regge: chiede con l'impostazione; senza, traccia uguale alla 0.30.1 |
| 9 | *Finish Checking Out* dopo un checkout fermato | chiede prima del fast-forward; minore 10 |
| 10 | Pull con `merge.autoStash`/`pull.autoStash` e *Pull with autostash* spento | regge: la domanda nomina l'impostazione; con `pull.autoStash=false` non chiede, come git |
| 11 | "Git only": 5 e 8 rifatti, processi contati | stesso comportamento; minore 3 |

Nessun testo dei dialoghi tagliato, nessun blocco della finestra, nessun panic.

## Cosa non è stato coperto

- **Windows:**
  - *Una schermata alla volta* e le righe per scatto diverse da 3 (minore 17): cambiare l'impostazione del mouse sul
    nodo spetta a Matteo;
  - un touchpad di precisione con la scala di sistema al 150%;
  - Defender con la protezione in tempo reale accesa nella riga *Antivirus* del report;
  - il report in un worktree collegato con l'indice bloccato (minore 15);
  - il costo di `unpooled_config` con l'antivirus su 100.000 file;
  - un `.git\config` con CRLF, versione 1 e un'estensione sconosciuta.
- Rotelle e trackpad veri su Wayland e macOS, e il passaggio "solo logica" di eframe dal vivo (minori 4 e 5).
- macOS in generale (il minore 1 con `ARG_MAX` di 1 MiB è un calcolo).
- Il checkout di una PR con un forge vero e con la CLI (`gh`, `glab`).
- `GIT_CONFIG_PARAMETERS`/`GIT_CONFIG_COUNT`, gli include nel file di sistema, `include.path` con `%(prefix)`.
- Un'estensione che una git rilasciata conosce e CtrlGit no: non esiste ancora; coperta con un'anteprima finta.
- Il confronto diretto con un binario 0.30.1: le regressioni sono dedotte dal codice (`git show v0.30.1:…`) e dalle
  tracce.

## Consiglio

Prima di `/release`:
- **I1** (S): `on_branch_config` con `no_follow` e `resolve_includes`; è una regressione con perdita di un file.
- **I2** (S): una condizione in `maybe_start_auto_fetch`; è la promessa principale del report.
- **Minori 1 e 2** (S, insieme): la stessa funzione `stash_paths_fit`, un budget giusto per sistema; due regressioni.
- **Minore 3** (S): lo stesso file di I1 (`checkout_fast_forwards`), una regressione con "Git only".
- **Minore 6** (S): un testo che la fase 4 voleva correggere e non ha corretto.

Le cinque correzioni sono piccole, in tre file del core e due della UI; con loro una contro-revisione e le due suite.
I minori 4 e 5 sono regressioni rare dello scorrimento: si possono correggere insieme (S–M) o lasciare alla prova su
Wayland, con una riga nei *Limiti noti* per il 4. Le domande per Matteo sono i minori 11 e 20. Gli altri minori vanno
in roadmap con il loro *Fatto quando*.

