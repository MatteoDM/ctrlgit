# Review mirata del codice dalla v0.26.0 (2026-12-01)

Review del codice non ancora rilasciato: `v0.26.0..185446d` su `main` (uguale a `origin/main`), cioè
le fasi 1–4 di [`PIANO_RISTRUTTURAZIONE_PASSI_2_4.md`](PIANO_RISTRUTTURAZIONE_PASSI_2_4.md) e il
commit del piano. È la fase 5 di quel piano (la chiusura). Stesso metodo, stesse gravità e stessi
stati di verifica di `CODE_REVIEW_2026-11-26.md`; i controlli sono quelli della skill
`revisione-completa`, nella misura scelta da Matteo il 01/12/2026 ("Da v0.26.0": 5–6 subagenti,
circa 1,5–2,5 milioni di token).

Stato: **conclusa il 01/12/2026**: fasi 1–6 e 4b fatte e unite in `main` (Matteo ha scelto *Fasi 1–5, poi chiusura*); ciò che resta è in [`docs/ROADMAP.md`](../ROADMAP.md).

## Perché ora

Le quattro fasi sono unite in `main` e il codice non cambia più sotto la review. Ogni fase ha avuto
le sue contro-revisioni, ma ciascuna guardava solo sé stessa: nessuno ha ancora guardato insieme la
tabella delle chiavi, `safe.bareRepository`, l'anteprima del guard con la conferma asincrona e le
correzioni della fase 4 (la lista in processo con le cartelle *Skip Worktree*, il Cestino di
*Discard Submodule Changes*). Dopo viene la release.

## Ambito

`git diff v0.26.0..185446d`: 49 file, +12.024 / −700 righe; Rust 39 file, +10.945 / −674. Nessuna
dipendenza nuova. Il codice di produzione cambiato:

- **fiducia ed esecuzione di comandi**: `trust_keys.rs` (nuovo, 1.900 righe), `trust.rs`,
  `git/parse.rs` (`remotes_defined`), `git/exec.rs` (`safe.bareRepository`,
  `refusing_bare_repositories`), `launch_env.rs` e `apps/ctrlgit/src/main.rs` (l'ambiente pulito
  all'avvio);
- **guard, anteprima e discard**: `ops/working_tree_guard.rs` (+1.178), `ops/working_tree_preview.rs`
  (nuovo), `ops/index.rs`, `ops/restore.rs`, `ops/stash.rs`, `ops/submodule.rs`, `ops/nested.rs`;
- **lista in processo**: `git/inproc.rs` (classi 10 e 11 della fase 3);
- **interfaccia**: `app/prompt_modal.rs` (la conferma che legge in background, `GuardRead`),
  `app.rs`, `app/submodules.rs`, `app/restore_file.rs`.

I test nuovi (`discard_invariants_generated.rs`, `random_repos.rs`, `working_tree_preview.rs`,
`hidden_bare_repository.rs`, `repo_trust.rs`, `trust_keys_cover_git.rs`,
`repository_environment.rs`, `bench_discard.rs`) si guardano per ciò che dicono di provare, non
riga per riga.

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
  `docs/reviews/CODE_REVIEW_2026-12-01_tests/`.
- Quando l'effetto di una chiamata a egui, eframe, gix o un'altra dipendenza decide il risultato,
  si legge il suo sorgente alla versione di `Cargo.lock`.
- La tabella *Escaped bugs* della skill è una lista di controllo per ogni revisore.

| Controllo | Come | Modello |
| :--- | :--- | :--- |
| Baseline | skill `verify` completa (fmt, clippy Linux, `aarch64-apple-darwin` e `x86_64-pc-windows-msvc`, suite intera) su Linux nativo (`omarchy`, questa macchina) | — |
| Correttezza e sicurezza, area 1 | fiducia, tabella delle chiavi, ambiente, `safe.bareRepository`; anche il passaggio di `/security-review` | Opus, effort high |
| Correttezza e semantica git, area 2 | guard, anteprima, discard, restore, stash, sottomoduli, annidati, lista in processo; skill `git-semantics` | Opus, effort high |
| Percorsi dell'utente | un subagente che *usa* la conferma dei discard (tutte le sue strade), *Discard Submodule Changes* e *Restore*: test e2e headless e la finestra vera su Xvfb | Opus |
| Completezza | skill `feature-completeness` e i suoi test: nessuna azione nuova in questo ambito, solo conferme cambiate | — |
| Prestazioni | skill `performance`: `bench_status`, `bench_discard` e gli altri `bench_*` in release, a macchina ferma dopo i revisori, contro `v0.26.0` | — |
| Documentazione | `README.md`, `docs/USER_GUIDE.md`, `docs/ARCHITECTURE.md`, `CHANGELOG.md` contro il codice | Sonnet |
| Passata avversaria | per ultima: un subagente su un altro modello con la lista di tutti i punti, che cerca solo ciò che manca | Fable 5.2 |

## Punti aperti delle review precedenti

La review del 26/11 è chiusa: i suoi punti non fatti, la sezione 11 e le verifiche su Windows e
macOS sono nella roadmap (*Ristrutturazione: le protezioni in un punto solo*, le voci *Windows, …*
e *macOS, …* di *Verifiche*). Nel piano della ristrutturazione restano due liste che la chiusura di
questa review deve portare nella roadmap, perché oggi sono solo lì:

- *Da provare su Windows (nella lista della fase 5)*: `trust_keys_cover_git` con Git for Windows,
  `hidden_bare_repository.rs` e il remote locale di `repo_trust.rs`, un remote locale scritto in
  un'altra forma assoluta (unità mappata, UNC, nomi 8.3), il generatore con Git for Windows (tempo,
  link, `core.autocrlf`, `submodule add` con `C:\…`, pulizia delle cartelle) e su macOS;
- la latenza della conferma dei discard e il controllo del `.git` per ogni processo git, mai
  misurati su Windows.

Voci della roadmap che nominano il piano e cadono nell'ambito, da ricontrollare sul codice nuovo:

- area 1: *Resta dopo l'unione* del passo 2 (l'avvio su una cartella che non è la radice di un
  repository salta il controllo di fiducia); i *Punti aperti trovati dalla fase 1* del piano
  (`hosting/gcm.rs` e `ops/clone.rs` fuori da `git_command`; le righe con `*` che non eseguono);
- area 2: *Classi del generatore di invarianti non prese dalla fase 4* (1, 3, 4, 5, 6, 8, 9, 12) e
  *Trovati dalla fase 4* (il restore che non chiede per un file *Skip Worktree* o *Assume
  Unchanged*; un link *Assume Unchanged*; il commit registrato non scaricato; il repository
  annidato ignorato che *Discard Submodule Changes* fa cancellare; `sparse.expectFilesOutsideOfPatterns`).

## Fasi e stato

| Fase | Stato |
| :--- | :--- |
| 0. Baseline automatica | fatta: fmt e clippy puliti sulle tre piattaforme, suite 2590 passati, 0 falliti, 33 ignorati su Linux (sezione 1) |
| 1. Correttezza e sicurezza per aree | fatta: 2 subagenti (Opus, effort high); area 1 cinque punti (due critici), area 2 quattro |
| 2. Percorsi dell'utente | fatta: 1 subagente, 14 test e2e, 4 falliti, e la finestra vera su Xvfb (sezione 5) |
| 3. Semantica git e completezza | fatta, dentro l'area 2: nessuna azione nuova, quindi i test di completezza della baseline bastano |
| 4. Prestazioni | fatta, a macchina ferma dopo i revisori (sezione 9): niente peggiorato oltre il rumore; *Discard all* con due processi git in meno |
| 5. Documentazione | fatta (Sonnet): 3 bassi, più 2 frasi del CHANGELOG dagli altri revisori |
| 6. Passata avversaria | fatta (Fable 5.2): un critico, un medio, due bassi (sezione 6) |
| 7. Stesura e piano di correzione | fatta (sezioni 2–4 e 12); nessuna correzione prima della risposta di Matteo |

## 1. Baseline

Su Linux nativo (`omarchy`, questa macchina, Rust 1.99.1 di Arch), al commit `185446d`, uguale a
`origin/main` (push del 01/12/2026, scelta di Matteo); questa macchina è quella della suite nativa
Linux, quindi non serve una sessione a parte:

- `cargo fmt --all --check`: pulito.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: nessun avviso.
- clippy per `x86_64-pc-windows-msvc` e `aarch64-apple-darwin` (`ctrlgit-core` e `ctrlgit-ui`,
  toolchain rustup 1.99.1 in `~/.cache/ctrlgit-cross`): nessun avviso.
- `cargo test --workspace --locked --no-fail-fast`: **2590 passati, 0 falliti, 33 ignorati**, in
  334 secondi (compilazione compresa), 108 binari (review del 26/11, al suo inizio: 2370 passati,
  27 ignorati). Gli ignorati in più sono il generatore di invarianti (`#[ignore]`, scelta di Matteo
  del 01/12) e i benchmark nuovi.

Windows e macOS: la suite non è stata lanciata (sezione *Cosa non si è potuto controllare*).

## 2. Riepilogo dei punti

Ogni punto è stato riprodotto di nuovo da chi scrive (i test dei revisori rilanciati, sezione 7) o
controllato sul codice. La colonna *Da quando* dice se il difetto c'era già nella v0.26.0: per la
fiducia, gli stessi test sono stati compilati e lanciati sul sorgente della v0.26.0 (`git archive`)
e passano anche lì, cioè il difetto c'era.

### Critici

| # | Punto | Dove | Da quando | Stato |
| :--- | :--- | :--- | :--- | :--- |
| C1 | Una cartella con i file di un repository bare e un `.git` vuoto, o che git non accetta, o un link `.git` che non porta a niente, si apre senza *Trust This Repository?*; git usa la config del bare (o del repository sopra) e ne esegue i comandi; `safe.bareRepository` non scatta perché un `.git` esiste | `trust.rs:128-136`, `git/exec.rs:1813`, `:1823` | v0.26.0 per il controllo; la difesa della fase 1 non lo copre | Riprodotto (core e finestra vera) |
| C2 | Sottomoduli che il controllo di fiducia non legge ma in cui il fetch automatico entra ed esegue hook e config: un gitlink senza voce in `.gitmodules` con `fetch.recurseSubmodules=true`; la Git directory di un sottomodulo non estratto (`.git/modules/<nome>`) con un `submodule.<nome>.url` locale | `trust.rs:412`, `:233` | v0.26.0 | Riprodotto |
| C3 | *Discard Submodule Changes* riscrive un file ignorato dell'utente dove il commit registrato ha un file, e la domanda non lo nomina: a Cestino spento è perso, a Cestino acceso va nel Cestino senza che la domanda lo dica; il CHANGELOG promette che la domanda lo nomina | `app/submodules.rs:1035-1200`, `ops/submodule.rs:254` (`SubmoduleDiscardPreview`), `:1206-1225` | v0.26.0; la fase 4 lo ha messo solo nell'anteprima del core, che nessuna finestra mostra | Riprodotto (core ed e2e) |
| C4 | Un sottomodulo non estratto con file dell'utente nella sua cartella (nessuna lista li mostra): *Delete This Submodule…* dice solo che la cartella va, e `git rm -f` cancella i file, senza Cestino; `deinit -f` lo stesso, con un'anteprima vuota | `ops/submodule.rs:836`, `:1266`, `:2183`; `sidebar/mod.rs:4462` | *Delete*: v0.26.0 (la stessa uscita anticipata in `submodule_uncommitted`, verificato sul codice della v0.26.0); l'anteprima di `deinit`: fase 2 | Riprodotto |

### Alti

| # | Punto | Dove | Da quando | Stato |
| :--- | :--- | :--- | :--- | :--- |
| A1 | Con `help.autocorrect` acceso nella config **globale** dell'utente, un remote con un helper che non esiste (`foo::bar`) fa eseguire a git un alias del repository (`alias.xemote-foo`) al fetch, senza domanda | `trust_keys.rs:480`, `:1645` | v0.26.0 | Riprodotto |
| A2 | *Discard Submodule Changes* con un repository rotto tenuto fra i non tracciati: l'HEAD torna, un file va nel Cestino, e la barra di stato dice solo *Discard in submodule '…' failed: '…/broken/' stayed* | `ops/submodule.rs:1036-1061` | fase 2 | Riprodotto (e2e) |

### Medi

| # | Punto | Dove | Da quando | Stato |
| :--- | :--- | :--- | :--- | :--- |
| M1 | Restore di un file *Skip Worktree* da una revisione che ha il file uguale all'indice: il guard lo mette nel Cestino, poi `git restore` fallisce (*did not match any file(s) known to git*): il file manca dalla cartella, l'indice lo tiene marcato e nessuna lista lo mostra | `ops/working_tree_guard.rs:897`, `:1152` | **fase 4** (classe 7 incontra la classe 4) | Riprodotto |
| M2 | Un `core.hooksPath` globale relativo (`.githooks`) fa eseguire gli hook che il repository ha committato; il controllo li prende per hook dell'utente | `trust.rs:185-187` | v0.26.0 | Riprodotto |
| M3 | `legacy_remote_files` legge con `std::fs::read`: una FIFO in `.git/branches/` blocca per sempre il controllo di fiducia (il repository non si apre e la domanda non arriva), un link a `/dev/zero` legge senza fine; la stessa classe in `hooks_in` e `has_settings` (M5 della review del 26/11, che ha `contained::read_small_file`) | `trust.rs:361` | **fase 1** (`hooks_in`, `has_settings`: v0.26.0) | Riprodotto (FIFO) |
| M4 | Il discard dei soli file di un repository bare o rotto che la lista mostra (`remote.git/hooks/*.sample`): la nota dice che il repository resta, il pulsante è acceso, poi *Discard failed: Nothing was discarded*; per un repository annidato il pulsante resta spento con il rifiuto | `ops/index.rs:1015-1040`, `:1072`; `app/prompt_modal.rs:2017-2020` | fase 2 | Riprodotto (e2e e finestra vera) |
| M5 | Con `core.ignoreCase=true` (Windows, macOS) la lista in processo attraversa un link messo dove c'era la cartella di un file *Assume Unchanged*, anche verso una cartella fuori dal repository (gix-dir 0.32 non fa `lstat` con `ASSUME_VALID`); git mostra `?? cfg` | `git/inproc.rs:1927`; `gix-dir-0.32.0/src/walk/classify.rs:385-404` | v0.26.0 | Riprodotto (con `core.ignoreCase` su Linux) |
| M6 | I nomi degli hook si confrontano distinguendo le maiuscole: su NTFS e APFS git esegue `.git/hooks/POST-INDEX-CHANGE`, che il controllo non elenca | `trust.rs` (`is_hook_name`) | v0.26.0 | Verificato sul codice |

### Bassi

| # | Punto | Dove | Da quando | Stato |
| :--- | :--- | :--- | :--- | :--- |
| B1 | Due nomi non UTF-8 che si leggono uguali (lossy) passano la rilettura dopo la domanda: *Discard all* a Cestino spento cancella anche il secondo, salvato dopo e mai nominato (Linux) | `ops/working_tree_preview.rs:100`, `ops/working_tree_guard.rs:384`, `:2145` | fase 2 | Riprodotto |
| B2 | Il Cestino spento fra la domanda e l'azione: la domanda diceva *to the Trash*, i file sono persi (`check_still` confronta solo `lost`) | `ops/working_tree_preview.rs:138` | fase 2 | Riprodotto (core); dalla finestra improbabile |
| B3 | Un file *Assume Unchanged* diventato cartella: i non tracciati dentro non hanno riga nella lista in processo (`git status` li mostra) | `git/inproc.rs`; `classify.rs:365-383` | v0.26.0 | Riprodotto |
| B4 | *Discard all the unstaged changes (24 file(s))* conta anche i 18 file di un repository bare che il discard tiene | `app/prompt_modal.rs:1047-1054` | fase 2 | Riprodotto (finestra vera) |
| B5 | La risposta dell'anteprima di *Discard Submodule Changes* è legata al percorso, non al dialogo: un dialogo riaperto può mostrare la lettura vecchia (l'azione la confronta e rifiuta) | `app/submodules.rs:304-306`, `:395-398` | prima della v0.26.0 | Verificato sul codice |
| B6 | Il CHANGELOG cita *a discard of its folder back to the last commit*, che nessuna finestra offre (`discard_files*` non ha chiamanti nella UI) | `CHANGELOG.md:37` | fase 2 | Verificato sul codice |

Documentazione: D1–D3 (sezione 10).

## 3. Critici e alti, nel dettaglio

### C1. Un `.git` vuoto o rotto fa aprire senza domanda un repository bare, o quello sopra

- **Cosa succede**: X ha i file di un repository bare (`HEAD`, `objects`, `refs`, `config`) e una
  cartella `.git` vuota. Il controllo lancia `git --git-dir=X/.git config --list`, che esce con 0
  e non elenca niente di locale; `has_own_settings` cerca `X/.git/config`, che non c'è: nessuna
  domanda. git, lanciato in X senza `--git-dir`, salta un `.git` che non è una Git directory e
  prende X come repository bare, quindi ne esegue la config. `has_dot_git` guarda solo se un
  `.git` esiste, quindi `safe.bareRepository=explicit` non è passato. Varianti: un link `.git` che
  non porta a niente (`trust_key` dà `None`: nessuna domanda all'avvio, e il `-c` manca di nuovo;
  il CHANGELOG dice che una cartella bare data all'avvio fallisce con *cannot use bare
  repository*); un `.git` vuoto dentro un repository P non fidato: git sale a P e ne esegue la
  config, e X si apre per la via normale (Apri, trascinamento, recenti).
- **Riproduzione**: `flows_trust1201.rs`, `f1_an_empty_dot_git_folder_opens_a_bare_repository_without_the_question`,
  `f1b_an_empty_dot_git_folder_sends_git_to_the_repository_above`, `f1c_a_dangling_dot_git_link_skips_safe_bare_repository`.
  Il revisore lo ha provato anche nella finestra vera: nessuna domanda, `git log … %G?` ha eseguito
  due volte il `gpg.program` di X, il fetch all'apertura il suo `core.sshCommand`.
- **Correzione proposta**: nel controllo, un `.git` vale solo se è quello che git prende (una
  cartella con `HEAD`, `objects/` e `refs/`, o `commondir`; o un file `gitdir:` che porta a una
  Git directory); altrimenti *could not be read*, che chiede. Lo stesso criterio in `has_dot_git`
  (tre sonde, nessun processo). Per il repository sopra: `GIT_CEILING_DIRECTORIES` al genitore
  della radice aperta, o il controllo sulla radice che git trova.
- **Test di regressione**: i tre test, rovesciati.

### C2. Sottomoduli che il controllo non legge, ma in cui il fetch entra

- **Cosa succede**: `submodule_paths` legge solo `.gitmodules`, e il controllo guarda solo i
  sottomoduli con un `.git` nel working tree. (a) Un gitlink nell'indice senza voce in
  `.gitmodules` e `fetch.recurseSubmodules=true` nella config locale (una chiave che da sola non
  esegue niente): `git fetch --all` entra in `vendor` e ne esegue hook e config. (b) La Git
  directory di un sottomodulo non estratto (`.git/modules/<nome>`, con un hook) e un
  `submodule.<nome>.url` locale: quando un commit scaricato cambia il gitlink, git ≥ 2.36 fa il
  fetch *on demand* lì dentro. In tutti e due i casi nessuna domanda, e il fetch automatico
  all'apertura basta.
- **Riproduzione**: `f2_a_gitlink_without_gitmodules_is_fetched_into_unchecked`,
  `f2b_an_unpopulated_submodule_git_folder_is_fetched_into_unchecked` (`ops::fetch_in_background`).
- **Correzione proposta**: leggere anche ogni gitlink dell'indice la cui cartella ha un `.git` e
  ogni Git directory sotto `<common dir>/modules/**`, con config e hook.

### C3. *Discard Submodule Changes* riscrive un file ignorato senza dirlo

- **Cosa succede**: il dialogo si costruisce da `SubmoduleDiscardPreview`, che non ha un campo per
  i file ignorati che il ritorno al commit registrato riscrive o cancella; li calcola solo
  l'anteprima del guard (`WorkingTreePreview::DiscardSubmodule`), che nessuna finestra mostra. Un
  sottomodulo senza modifiche, a un altro commit, con un `cfg` ignorato dove il commit registrato
  ha un file: la domanda dice solo *Its HEAD goes from … back to …*. A Cestino spento `cfg`
  diventa la versione del commit e il contenuto dell'utente è perso; a Cestino acceso va nel
  Cestino e lo dice solo la barra di stato, dopo. A Cestino spento, per un file ignorato dentro una
  cartella dove il commit ha un file, anche l'anteprima del core lo manca (`lost` ha `sub/a` senza
  `/`).
- **Riproduzione**: e2e `flows1201_discard_submodule_bin_off_names_the_ignored_file_it_writes_over`,
  `flows1201_discard_submodule_bin_on_names_the_ignored_file_it_writes_over`; core
  `finding_the_submodule_dialogs_preview_has_no_word_of_the_ignored_file_binned`,
  `finding_discard_submodule_bin_off_does_not_name_ignored_files_of_a_folder_replaced`.
- **Correzione proposta**: leggere i file riscritti sempre (non solo a Cestino acceso) nel thread
  dell'anteprima, in un campo nuovo di `SubmoduleDiscardPreview`; il dialogo li nomina (*go to the
  Trash* o *are deleted*), e `discards_as` confronta anche quel campo.

### C4. Un sottomodulo non estratto è dato per vuoto

- **Cosa succede**: in un clone senza `--recurse-submodules` la cartella del gitlink è vuota; se
  l'utente ci mette dei file (sorgenti copiati, l'uscita di una build), nessuna lista li mostra.
  *Delete This Submodule…* (sempre acceso, anche dalla palette): `submodule_uncommitted` risponde
  "niente" senza guardare la cartella, il dialogo dice *Its folder is deleted*, `git rm -f`
  cancella tutto, niente nel Cestino nemmeno a Cestino acceso. La guida promette *Uncommitted work
  inside is named before*. `deinit -f`: anteprima vuota, cartella svuotata; senza `-f` git
  rifiuta e l'anteprima non lo prevede.
- **Riproduzione**: `flows_adv1201.rs`, `finding_delete_submodule_not_checked_out_deletes_the_files_in_its_folder_unnamed`,
  `finding_deinit_force_of_a_submodule_not_checked_out_deletes_the_files_in_its_folder`,
  `finding_deinit_of_a_submodule_not_checked_out_is_refused_by_git_not_by_the_preview`.
- **Correzione proposta**: senza `.git`, guardare la cartella; se tiene qualcosa, nominarla, contarla
  in `SubmoduleWorkLost`, dirla nel dialogo e metterla nel Cestino prima di `git rm -f` (a Cestino
  spento, nominarla come persa). Aggiungere la forma al generatore.

### A1. `help.autocorrect` dell'utente esegue un alias del repository

- **Cosa succede**: `help.autoCorrect` conta solo se è nella config locale. Con
  `help.autocorrect=1` (o `immediate`) nella config globale, un remote `foo::bar` (helper che non
  esiste, non contato) e `alias.xemote-foo = !cmd` nel repository: al fetch git corregge verso
  l'alias e lo esegue.
- **Riproduzione**: `f3_the_users_autocorrect_runs_an_alias_of_the_repository`.
- **Correzione proposta**: se il valore effettivo di `help.autocorrect`, in qualunque scope, esegue
  il suggerimento, contare ogni `alias.*` locale.

### A2. *Discard Submodule Changes* dice "failed" dopo aver fatto tutto

- **Cosa succede**: con un repository rotto fra i non tracciati del sottomodulo (il dialogo dice
  che lo tiene), `discarded_in` è vuoto e `done` resta vuoto: si perdono lo spostamento dell'HEAD e
  ciò che è andato nel Cestino, e il risultato `PartlyDone` è mostrato come *Discard in submodule
  '…' failed: '…/vendor/broken/' stayed*.
- **Riproduzione**: `flows1201_discard_submodule_with_a_broken_repository_says_what_it_did`.
- **Correzione proposta**: `done` dice l'HEAD tornato e cosa è nel Cestino; un repository tenuto
  che il discard non doveva toccare non fa del risultato un errore.

## 4. Medi e bassi: correzioni proposte

- **M1**: per i file *Skip Worktree* dati per nome, `--ignore-skip-worktree-bits` al restore (provato
  con git 2.56: scrive il file e tiene il segno), o un rifiuto nell'anteprima quando la revisione ha
  lo stesso blob dell'indice. Test `finding_a_restore_bins_a_skip_worktree_file_git_then_refuses`.
  Il filtro della classe 4 nel generatore lo nascondeva (semi `0x7C02`, `0x7D13`).
- **M2**: se l'ultimo `core.hooksPath` non è locale ed è relativo, elencare gli hook in
  `<working tree>/<valore>`. Test `f4_a_relative_global_hooks_path_runs_the_repositorys_tracked_hooks`.
- **M3**: `contained::read_small_file` in `legacy_remote_files`, `hooks_in`, `has_settings`; un file
  che non si legge conta (*could not be read*). Test `f5_a_fifo_in_git_branches_blocks_the_trust_check`
  (e `f5b_…`, `#[ignore]`, sotto `prlimit`).
- **M4**: quando l'anteprima non perde niente e tiene ogni percorso dato, il risultato è un
  `refusal` con la frase del guard, come per un annidato. Test
  `flows1201_a_discard_of_only_a_kept_repositorys_files_is_refused_in_the_question`.
- **M5**, **B3**: con voci `ASSUME_VALID`, controllare che le cartelle sopra siano cartelle vere e
  che il file marcato non sia una cartella su disco (come `entries_to_walk_skip_worktree_folders`),
  altrimenti la lettura va a git. Test `finding_the_list_walks_through_a_link_where_an_assumed_files_folder_was`,
  `finding_the_list_hides_the_files_of_a_folder_where_an_assumed_file_was`.
- **M6**: confronto dei nomi degli hook senza maiuscole su Windows e macOS, come `same_path`.
- **B1**: a Cestino spento rifiutare *Discard all* quando un nome che il clean toglierebbe non è
  UTF-8, come `refuse_binned_names_not_utf8` fa a Cestino acceso. Test
  `finding_a_second_non_utf8_name_saved_after_the_question_passes_the_check`.
- **B2**: `check_still` rifiuta se la domanda prometteva il Cestino e ora è spento (o l'azione usa
  il Cestino come lo diceva la domanda). Test `finding_the_bin_turned_off_after_the_question_deletes_for_good`.
- **B4**: a lettura arrivata contare ciò che il discard toglie, o *N file(s), M of them in
  repositories that stay*.
- **B5**: un numero di dialogo nell'id, come `guard_read_id`.
- **B6**: togliere l'inciso dal CHANGELOG.

### Voci della roadmap ricontrollate sul codice nuovo

- *Resta dopo l'unione* (l'avvio su una cartella che non è la radice di un repository): resta; C1
  ne è un parente (la radice che git trova non è quella controllata).
- *Punti aperti trovati dalla fase 1* (`hosting/gcm.rs`, `ops/clone.rs` fuori da `git_command`; le
  righe `*` che non eseguono): restano, nessuna conseguenza nuova trovata.
- *Classi del generatore non prese dalla fase 4*: 1 800 casi nuovi (`0x7C01`–`0x7C03`,
  `0x7D11`–`0x7D13`) verdi con i soli filtri noti (classe 1: 19 violazioni, 9: 10, 4: 2, 3: 2); il
  filtro della classe 4 nasconde M1.
- *Trovati dalla fase 4*: il restore senza domanda per i file marcati resta (M1 ne è una
  conseguenza); il repository annidato ignorato e il commit non scaricato restano domande per
  Matteo; C3 è il resto di quanto la fase 4 credeva chiuso.

## 5. Percorsi dell'utente

Un subagente (Opus) ha usato la conferma dei discard, *Discard Submodule Changes* e *Restore*: 14
test e2e (`flows_discard1201.rs`), 10 verdi e 4 falliti (C3 due volte, A2, M4), e la finestra vera
su Xvfb con una build debug, un repository usa e getta e `CTRLGIT_CONFIG_DIR` separato (B4).
Hanno retto:

- la lettura in corso: la rotella e *Checking what else the discard reaches…*, il pulsante spento
  (anche al clic nella finestra vera), Esc che chiude subito, Invio su Cancel, Tab che resta su
  Cancel; a lettura arrivata il fuoco su Cancel, Tab al pulsante, Invio che esegue;
- una risposta tardiva non arriva mai al dialogo dopo (id diversi, memoria di egui pulita); un
  cambio di repository durante la lettura chiude la domanda (*Closed 'Discard All Changes'
  unanswered*) e la risposta non arriva all'altro repository né a un dialogo riaperto;
- un dialogo messo da parte da *Quit?* torna letto con *Stay*;
- un file scritto fra la domanda e il clic ferma tutto con *changed since the question* e il suo
  nome, senza cambiare niente; una modifica nuova di un file già nominato non ferma;
- 4 000 file modificati e 2 000 non tracciati (debug): dialogo in 33 ms, frame peggiore 3,7 ms
  durante la lettura, lettura 118 ms, discard confermato 340 ms; nota limitata, dialogo dentro lo
  schermo a 800×500, 1024×640 e 1440×900;
- repository annidati, rotti, bare, file *Skip Worktree* e *Assume Unchanged*, un ignorato in una
  cartella non tracciata: tutti nominati, su disco resta ciò che è stato detto;
- un rifiuto e una lettura fallita (*Could not check what the discard would do…*) tengono il
  pulsante spento; `status.showUntrackedFiles=no`: la nota nomina i non tracciati nascosti.

## 6. Passata avversaria

Fable 5.2, con la lista di tutti i punti delle altre passate, ha cercato solo ciò che mancava: 11
test (`flows_adv1201.rs`). Nuovi: C4, M5, B2, B3. Ha retto: le classi 10 e 11 con
`core.ignoreCase=true` (l'altro ramo di gitoxide) e con forme strane delle cartelle *Skip
Worktree*; un repository incorporato con un filtro proprio non lo esegue alla prima lettura (la
portata di C2 non arriva all'apertura); `GuardRead` sul codice (risposta tardiva, dialogo messo
da parte, cambio di scheda, mouse premuto prima che il pulsante si accenda); *Skip Worktree*
con lo sparse checkout; `safe.bareRepository` nelle cartelle temporanee e nelle Git directory
dentro `.git/`; il guard non lancia git dentro annidati, rotti o bare; `action_check` dopo la
classe 10.

## 7. I test di questa review

Tutti rilanciati da chi scrive, con lo stesso esito dei revisori:

In `docs/reviews/CODE_REVIEW_2026-12-01_tests/` (il suo `README.md` dice come lanciarli):

- `core/flows_trust1201.rs`: 8 passati, 1 ignorato (`f5b`, sotto `prlimit`);
  i `f1`–`f4` passano anche sul sorgente della v0.26.0. Da lanciare con `TMPDIR` in una cartella di
  prova, `GIT_CONFIG_GLOBAL` vuoto, `GIT_CONFIG_NOSYSTEM=1`, `--test-threads=1`.
- `core/flows_guard1201.rs`: 7 passati.
- `core/flows_adv1201.rs`: 11 passati (`--test-threads=1`).
- `e2e/flows_discard1201.rs` (`--cfg flows_discard1201`): 10
  passati, 4 falliti.

I test `finding_*` e `f*` affermano il difetto com'è oggi (passano finché c'è), quelli `held_*`
ciò che regge; quelli e2e affermano il comportamento giusto (falliscono finché c'è il difetto).
Ogni fase di correzione prende il test del suo punto, rovesciato, come test di regressione.

## 8. Finestra vera

Su Xvfb, build debug, `CTRLGIT_CONFIG_DIR` separato, istanza fermata per PID: la conferma dei
discard durante la lettura e a lettura arrivata (B4, M4), e C1 (nessuna domanda, `gpg.program` e
`core.sshCommand` eseguiti all'apertura). Schermate nel scratchpad della sessione, non conservate.

**Dopo la chiusura (01/12/2026), su richiesta di Matteo**: ogni cambiamento visibile dalla v0.26.0
provato nella finestra vera di `main` `da18d67` (Xvfb, quattro gruppi in parallelo: discard, lista
dei cambiamenti, sottomoduli, fiducia e restore; HOME, impostazioni e Cestino separati; disco e
Cestino controllati dopo ogni azione). 34 punti confermati, sette difetti veri, corretti in due
sessioni parallele e verificati insieme (suite 2 646/0/33, clippy su Linux, Windows e macOS, due
contro-revisioni dell'unione): discard e restore in `577b0d7` (il segno *Assume Unchanged* perso
da *Discard all changes* con una modifica in stage; un `.env` con la cancellazione in stage riscritto
senza che la domanda lo nominasse; il restore che non diceva cosa aveva preso il Cestino; un
consiglio sbagliato nel rifiuto dei nomi non UTF-8), apertura e fiducia in `438761a` (`git config`
di CtrlGit senza `GIT_CEILING_DIRECTORIES`, che dopo il sì su un `.git` rotto leggeva la config del
repository sopra, compreso il comando del diff tool; un repository bare dato all'avvio aperto a metà;
un `.git` link verso il nulla, FIFO o file che non nomina niente senza la domanda; e due aggiramenti
della domanda già nella v0.26.0, `ctrlgit repo/.git` e il primo avvio da una sottocartella). La
seconda contro-revisione ha fatto togliere un riconoscimento degli argomenti di `git config` (per
risparmiare 13 µs saltava la sonda) che tre combinazioni di opzioni ingannavano. I difetti minori
visti a schermo sono nella roadmap, *Visti nella finestra vera il 01/12/2026*.

## 9. Prestazioni

Release, Linux (`omarchy`), a macchina ferma dopo i revisori; v0.26.0 (sorgente da `git archive`,
cartella target sua) e `185446d` alternati, tre coppie; i repository costruiti di nuovo
(`scripts/bench_repos.py sparse` e `history`, e `discard-25k`: 25 000 file in 250 cartelle).
`bench_status` dà la mediana di 15 letture.

| Misura | v0.26.0 | `185446d` |
| :--- | :--- | :--- |
| Stato della lista, `big-sparse` (100 000 file, cono) | 24,6 / 24,7 / 24,8 ms | 24,9 / 24,8 / 25,2 ms |
| Stato della lista, `big-history` (5 000 modifiche) | 60,8 / 59,7 / 59,5 ms | 62,4 / 60,6 / 61,5 ms |
| Processi git per lettura dello stato | 0 | 0 |
| `discard_all`, 20 000 modificati e 5 000 non tracciati, Cestino acceso | 1,07 / 1,08 / 1,07 s, 10 processi | 1,06 / 1,08 / 1,06 s, 8 processi |
| Dal clic alla domanda completa, *Discard all changes* (7 000 percorsi) | — (domanda senza lettura) | 69 / 69 / 100 ms, 4 processi |
| Dal clic alla domanda completa, *Discard all* della lista | — | 62 / 64 / 93 ms, 3 processi |
| Dal clic alla domanda completa, 20 file e una cartella (2 020 percorsi) | — | 19 ms, 3 processi |
| *Discard all changes* confermato (rilettura compresa) | — | 407 / 427 / 474 ms, 7 processi |

Lettura: la lista costa uguale su `big-sparse`; su `big-history` `185446d` è sempre un po' più
lento, 0,9–2,0 ms su 60 (1,5–3 %), sotto la soglia del 5 % della skill `performance` ma nella
stessa direzione in tutte e tre le coppie (la fase 4 aveva visto 58,7–59,6 → 58,6–60,3 ms contro
`fc77d85`, e lo aveva detto rumore): da riguardare se cresce. *Discard all* ha due processi git in
meno. La domanda letta in background costa 20–100 ms prima che il pulsante si accenda, a fronte di
nessun frame lento (sezione 5). Non misurati: Windows con l'antivirus (il controllo del `.git` per
ogni processo git e la latenza della domanda), sezione 11.

### Dopo le correzioni (chiusura, 01/12/2026)

Release, Linux, a macchina quasi ferma (carico 2–4), `185446d` contro `main` con le fasi 1–4 e 4b
(`3df6989`) e contro la correzione della chiusura (`#[cold]` su `without_assumed_paths`), alternati,
tre coppie. In questa corsa `big-history` fa 19 ms, non i 60 di sopra (altro stato della cache dei
file).

| Misura | `185446d` | `3df6989` | con `#[cold]` |
| :--- | :--- | :--- | :--- |
| Lista, `big-sparse` (100 000 file, cono, nessun file marcato) | 24,7–25,1 ms | 27,1–27,7 ms | 24,8–24,9 ms |
| Lista, `big-history` | 19,1–19,5 ms | 19,1–19,3 ms | 19,1–19,3 ms |
| Lista, `big-assumed` (3 000 file *Assume Unchanged*) | 18,9–19,4 ms | 20,8–21,8 ms | 21,3–21,5 ms |
| Lista, stesso con `core.ignoreCase` | 18,3–19,0 ms | 19,2–19,5 ms | 19,4–19,9 ms |
| Lista, `big-allassumed` (30 000 file marcati) | 18,0–18,1 ms | 20,6–20,7 ms | 20,5–20,7 ms |
| Processi git per lettura dello stato | 0 | 0 | 0 |
| `discard_all`, 20 000 + 5 000 | 1,10–1,19 s, 8 processi | 1,14–1,17 s, 8 processi | — |
| Dal clic alla domanda, *Discard all changes* | 68,7–72,8 ms, 4 processi | 69,2–71,9 ms, 4 processi | — |
| Dal clic alla domanda, *Discard all* della lista | 63,2–66,5 ms | 63,2–66,1 ms | — |
| Dal clic alla domanda, 20 file e una cartella | 19,6–20,9 ms | 19,5–20,1 ms | — |

Lettura: la fase 4 della review rendeva ogni lettura della lista più lenta del 10 % su `big-sparse`,
dove il suo codice non gira. Non era lavoro: la sola chiamata a `without_assumed_paths` cambiava la
compilazione del codice attorno al walk di gitoxide, come già per `index_to_walk`. Provato
rimettendo pezzo per pezzo: la copia condivisa dell'indice tenuta fino alla fine e la funzione
estratta non cambiano niente, `#[cold]` da solo riporta i 24,8 ms. Resta il costo vero della fase
4, solo nei repository con file *Assume Unchanged*: 1,5–2,5 ms (8–14 %) per la copia dell'indice e
il passaggio della classe 11, il prezzo di una lista uguale a quella di git (M5, B3). Le fasi 1–3
non toccano la lista; i discard sono uguali, nel rumore.

## 10. Documentazione

Il revisore (Sonnet) ha controllato CHANGELOG, guida, `ARCHITECTURE.md`, `DEVELOPMENT.md` e
`README.md` contro il codice: le stringhe citate esistono, i nomi di funzione e tipo di
`ARCHITECTURE.md` esistono, le variabili `CTRLGIT_INVARIANT_*` e i loro valori combaciano, niente
di visibile manca dal CHANGELOG. Punti, tutti bassi e verificati:

- **D1** `docs/USER_GUIDE.md:285`: *A file marked Assume Unchanged keeps its local changes through
  every discard*: vale anche per *Skip Worktree* (`ops/working_tree_guard.rs:496`).
- **D2** `docs/USER_GUIDE.md:281`: ***Discard** in the list's header*: il pulsante è *Discard all*
  (*Discard* in un pannello medio, *All* in uno stretto, `inspector/mod.rs:1533-1539`).
- **D3** `CHANGELOG.md`, *Security*: *removes them when it starts*: dopo i modi che git avvia
  (askpass), quando l'app apre la finestra (`apps/ctrlgit/src/main.rs:69-72`); effetto nullo per
  l'utente.

Dagli altri revisori, sul CHANGELOG: C3 (*The question now names them as going to the bin*, falso)
e B6.

## 11. Cosa non si è potuto controllare

- Windows e macOS a run time (solo clippy): M5 e M6 sono provati su Linux con `core.ignoreCase` o
  dedotti dal codice.
- Windows con l'antivirus: il costo del controllo del `.git` per ogni processo git e la latenza
  della domanda dei discard.
- La lista *Da provare su Windows* del piano della ristrutturazione (`trust_keys_cover_git` con
  Git for Windows, `hidden_bare_repository.rs`, un remote locale scritto con un'unità mappata, UNC
  o 8.3, il generatore con Git for Windows e su macOS): va nella roadmap alla chiusura.
- Account e servizi veri: nessun punto li tocca.

## 12. Piano di correzione

### Lettura d'insieme

Le fasi 1–4 non hanno peggiorato niente di misurabile e le loro promesse reggono quasi ovunque
(sezioni 5, 6 e 9). I due critici della fiducia (C1, C2) e C4 c'erano già nella v0.26.0: la
ristrutturazione non li ha introdotti, ma il primo è proprio ciò che `safe.bareRepository`
voleva chiudere, e la regola che ferma git (un `.git` che git accetta) esiste in git e manca nel
controllo. C3 è una correzione della fase 4 arrivata al core e non alla finestra: la stessa forma
della lettura d'insieme della review del 26/11 (la regola giusta in un posto, assente in un
altro). M1 è l'unica regressione: la correzione della classe 7 incontra la classe 4, che il filtro
del generatore nascondeva; i filtri vanno stretti a ciò che la classe è.

### Fasi

Una fase, un commit, ognuna con la sua contro-revisione; il test del punto, rovesciato, è il test
di regressione. Le fasi 1–4 toccano file diversi del core e possono andare in parallelo (ondata
1); la 5 e la 6 dopo l'unione.

| Fase | Punti | Cosa | File principali | Stato |
| :--- | :--- | :--- | :--- | :--- |
| 1 | C1, C2, A1, M2, M3, M6 | **Fiducia**: un `.git` conta solo se è quello che git prende, nel controllo e in `has_dot_git`, e il repository sopra non passa senza controllo; i gitlink senza `.gitmodules` e le Git directory in `modules/`; `help.autocorrect` effettivo; `core.hooksPath` globale relativo; `read_small_file` per i file di `.git` letti dal controllo; i nomi degli hook senza maiuscole su Windows e macOS | `trust.rs`, `trust_keys.rs`, `git/exec.rs` | **fatta**: `3a0db05`, unita in `c67fb95`; più 8 difetti delle sue due contro-revisioni |
| 2 | C3, C4, A2, B5 | **Sottomoduli**: la domanda di *Discard Submodule Changes* nomina i file ignorati che il ritorno riscrive (Cestino acceso o spento); un sottomodulo non estratto con file nella cartella è nominato da *Delete* e `deinit`, e va nel Cestino; il messaggio dice ciò che è successo anche con un repository tenuto; l'anteprima legata al dialogo | `ops/submodule.rs`, `app/submodules.rs`, `sidebar/mod.rs` | **fatta**: `e0f0e9d`, unita in `0a234e6` |
| 3 | M1, M4, B1, B2, B4 | **Discard e restore**: il restore di un file *Skip Worktree* non lo toglie se git poi rifiuta; il discard dei soli file di un repository tenuto è un rifiuto nella domanda; i nomi non UTF-8 a Cestino spento; il Cestino cambiato dopo la domanda; il conteggio della domanda; il filtro della classe 4 stretto | `ops/working_tree_guard.rs`, `ops/working_tree_preview.rs`, `ops/index.rs`, `ops/restore.rs`, `app/prompt_modal.rs`, `tests/discard_invariants_generated.rs` | **fatta**: `58afab9`, unita in `7b81492` |
| 4 | M5, B3 | **Lista in processo**: con file *Assume Unchanged*, le cartelle sopra devono essere cartelle vere e il file non una cartella, altrimenti la lettura va a git | `git/inproc.rs` | **fatta**: `a0a5b78`, unita in `7a16d20` |
| 4b | F1, F2 | **Interazioni fra le fasi** (contro-revisione dell'unione): la guardia usa la regola di git della fase 1 per un `.git` (un repository annidato con `objects` non attraversabile perdeva il `.git`) e la forma per un bare; i dialoghi dei sottomoduli usano il Cestino come l'hanno detto (B2 esteso) | `ops/working_tree_guard.rs`, `git/exec.rs`, `app/submodules.rs`, `app/prompt_modal.rs` | **fatta**: `cb368a9`, unita in `3df6989`; suite 2 633/0/33 |
| 5 | D1–D3, B6 | **Documentazione**: la guida e il CHANGELOG (ciò che le fasi 1–4 non hanno già scritto) | `docs/USER_GUIDE.md`, `CHANGELOG.md` | **fatta**: `5d30ce1`, unita in `e01a21a`; anche `ARCHITECTURE.md` (la conversione della fase 4) e il paragrafo della fase 3 diviso in sei voci |
| 6 | — | **Chiusura**: la lista *Da provare su Windows* del piano della ristrutturazione e i punti non fatti nella roadmap; il piano della ristrutturazione chiuso; la riga in `docs/reviews/README.md`; poi la verifica su Windows e la release (`/release`, avviata da Matteo) | `docs/ROADMAP.md`, `docs/reviews/` | **fatta**: la lista per Windows e macOS nella roadmap (sezione 2), i punti aperti delle fasi in *Punti aperti della review 2026-12-01*, il piano della ristrutturazione concluso, la riga in `docs/reviews/README.md`; le misure rifatte a macchina ferma nella sezione 9, con la regressione di `big-sparse` della fase 4 corretta (`0ad4c10`, `#[cold]`); restano la verifica su Windows e `/release`, che avvia Matteo |

### Domande per Matteo

Risposte del 01/12/2026: le fasi 1–5 (le 1–4 in parallelo), poi la chiusura; le due domande dei
sottomoduli restano nella roadmap (*Trovati dalla fase 4*), fuori dalla fase 2.

- Quali fasi fare prima della release, e se in parallelo (ondata 1: fasi 1–4).
- Fase 2: le due domande già aperte nella roadmap (*Trovati dalla fase 4*) stanno nello stesso
  codice: un repository annidato ignorato che *Discard Submodule Changes* fa cancellare a git (la
  proposta è rifiutare, come il restore), e il commit registrato non ancora scaricato. Dentro la
  fase o restano nella roadmap?
