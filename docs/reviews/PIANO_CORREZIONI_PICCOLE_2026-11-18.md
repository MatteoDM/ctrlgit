# Piano: correzioni piccole e test instabili (2026-11-18)

Stato: **concluso il 21/11/2026**, tutte e quattro le fasi fatte (scritto il 18 novembre 2026). Doveva partire dopo la release che chiude la
review del 2026-11-18; Matteo ha deciso il 21/11/2026 di partire subito. Una fase = un commit su `main`.

| Fase | Contenuto | Stato |
|------|-----------|-------|
| 1 | Core: sicurezza e risorse (punti 1–4) | *fatta: 21/11/2026, i quattro punti riprodotti e corretti (il 2 da provare su Linux nella fase 4); `verify` su Windows: suite intera 1837 passati, 0 falliti, 20 ignorati (77 binari), clippy `-D warnings` pulito per Windows e macOS, `cargo fmt --check` pulito; branch `claude/correzioni-piccole-fase1-e63ae2`* |
| 2 | Interfaccia (punti 5–9, più i testi con spazi in mezzo) | *fatta: 21/11/2026, i cinque punti riprodotti e corretti, più la voce della roadmap «Testi con decine di spazi in mezzo» (sei testi); `verify` su Windows: suite intera 1849 passati, 1 fallito (`e2e_compare_keeps_the_change_stepped_to_through_the_whole_file`, il punto 12; da solo passa), 20 ignorati (79 binari), clippy `-D warnings` pulito per Windows e macOS, `cargo fmt --check` pulito; branch `claude/correzioni-piccole-fase2-301d8d`* |
| 3 | Test instabili e test che dipendono dalla macchina (punti 10–18) | *fatta: 21/11/2026, sette punti riprodotti e corretti nella causa (10, 11, 12, 15, 16, 17, 18; del 13 due test su tre), uno annotato senza causa trovata (14) e uno non riprodotto (il terzo test del 13, probabilmente già B20); ogni correzione provata con lo stesso carico che la rompeva (0 fallimenti in 36–60 giri). Suite intera su Windows quattro volte: tre di fila 1851 passati, 0 falliti, 20 ignorati (78 binari; 825–879 s), e una con una `cargo build --release` della cartella principale (260 s) e 8 thread di carico per tutto il giro: 1851, 0, 20 (1196 s); clippy `-D warnings` pulito per Windows e macOS, `cargo fmt --check` pulito; branch `claude/correzioni-piccole-fase3-f7893b`* |
| 4 | Suite Linux su omarchy e chiusura | *fatta: 21/11/2026 su omarchy, `main` a `a585f56`; `verify` nativo Linux: `cargo check` pulito, suite intera 1882 passati, 0 falliti, 19 ignorati (77 binari; 248 s compresa la compilazione; `inproc_setting` del punto 14 passato), clippy `-D warnings` pulito, `cargo fmt --check` pulito. Punto 2 confermato dal vivo (app vera su Xvfb in una sessione D-Bus senza Secret Service che risponda): dopo 5,0 s si va avanti, PULL REQUESTS e *Create Pull Request* rispondono, *Settings* lo dice; trovati due resti (finestra nera per 5 s all'avvio, messaggio coperto subito da "Repository refreshed"), nella roadmap. Roadmap e `reviews/README.md` aggiornati* |

## Perché

Dopo la quarta review la roadmap (`docs/ROADMAP.md`) ha molte voci piccole e certe, sparse tra sezione 1 e
sezione 4: difetti già riprodotti o letti nel codice, con la correzione quasi scritta. Matteo ha scelto il
18/11/2026 di farle prima delle funzionalità medie (una sola finestra, storia molto lunga), insieme ai test
instabili, perché ogni `verify` rosso per caso costa tempo a tutte le fasi dopo.

## Come si lavora

1. Una fase alla volta, nell'ordine. Per ogni punto **prima si riproduce** (un test che fallisce sul codice di
   adesso, o l'app di prova con la skill `run-app`, `CTRLGIT_CONFIG_DIR` in una cartella scratch e un repository
   usa e getta); un punto che non si riproduce si annota nella sua riga e non si tocca.
2. Skill: `verify` sempre, con i numeri; `write-tests` per i test di regressione; `git-semantics` per i punti 1 e
   3; `performance` per ciò che gira a ogni frame (punti 5 e 9); `feature-completeness` per il punto 8.
3. `CHANGELOG.md` sotto `## [Unreleased]` e i documenti utente (`docs/USER_GUIDE.md`) nello stesso commit, per
   ciò che l'utente vede. La voce chiusa si toglie da `docs/ROADMAP.md` nello stesso commit.
4. Commit solo quando Matteo lo chiede; niente push senza che lo chieda. Un test che fallisce si riporta, non si
   ritenta fino al verde.
5. Le fasi 1–3 girano su questo PC Windows (i punti 3 e 4 sono proprio di Windows); la fase 4 su omarchy, dopo
   il push.

## Punti

### Fase 1: core, sicurezza e risorse

| # | Punto | Dove | Stato |
| :-: | :--- | :--- | :--- |
| 1 | **Token come nome utente nell'URL** nella traccia della console: `without_url_password` nasconde `user:pass@` ma non `https://ghp_…@github.com/…` (review 2026-11-18, fuori ambito) | `ctrlgit-core/src/git/exec.rs:110` | **fatto**: riprodotto (il test falliva sul primo URL `ghp_…@`); `looks_like_token` nasconde la parte utente con un prefisso noto o di 32+ caratteri `[A-Za-z0-9_-]`, anche nella riga `[git] …` scritta su stdout. Test `a_token_given_as_the_user_of_a_url_is_not_shown_in_the_console` |
| 2 | **Portachiavi che non risponde**: su Linux senza Secret Service *Create Pull Request* resta su "Reading the commits and the account…" e PULL REQUESTS non risponde mai (`ctrlgit-read-pu`, `ctrlgit-pull-re`, `ctrlgit-ci-stat` aspettano `ctrlgit-secrets`). Un limite di tempo sulla lettura, poi "senza token", detto nella riga di stato (review 2026-11-18, fase 10) | `ctrlgit-core/src/secrets.rs` (thread a :122, `secret` a :302) | **fatto**, provato su Linux nella fase 4 (confermato, con due resti nella roadmap: vedi la sezione della fase 4): `secrets.rs` aveva già il limite di 5 s; l'attesa senza fine era la lettura diretta della password salvata in `forge.rs` (`get_saved_forge_token` → `SystemKeychain`). Riprodotto con un portachiavi finto che non risponde (nessuna risposta in 10 s). Ora ogni chiamata a `SystemKeychain` passa da `BoundedKeychain` (`credential_cache.rs`): 5 s su un thread `ctrlgit-keychain`, poi il portachiavi è abbandonato fino alla chiusura (le chiamate dopo falliscono subito, nessun thread in più); riga di stato una volta (`say_keychain_given_up` in `app.rs`) e *Settings* tramite `secrets::status`. Test `a_keychain_that_does_not_answer_leaves_the_token_out_in_bounded_time` (forge), `a_keychain_that_does_not_answer_is_given_up_on_for_the_session` (credential_cache), `e2e_a_keychain_that_does_not_answer_is_said_once_and_in_settings` |
| 3 | **Diff tool di git che è un file batch**: un `difftool.<nome>.path` o `.cmd` che punta a un `.bat`/`.cmd` parte dalla shell di git senza virgolette per `cmd.exe`, quindi un nome di file con `&` diventa un comando. W1 ha corretto solo gli strumenti di *Settings* (launcher `ctrlgit --launch-diff-tool`) (review 2026-11-18, fase 12) | `ctrlgit-core/src/difftool.rs` (`DiffTool::Git` a :255 e :400) | **fatto**: riprodotto su Windows (`difftool.<nome>.cmd` su un `.bat`, file `x&evil&.txt`: l'`evil.bat` del repository è partito). Nota: con `NoDefaultCurrentDirectoryInExePath=1` nell'ambiente (come nelle sessioni di Claude Code) `cmd.exe` non cerca nella cartella corrente e il comando iniettato non si trova; il test toglie la variabile. Ora la stessa `git config` legge anche `difftool`/`mergetool.<nome>.cmd`/`.path` (nell'ordine di git) e su Windows un programma `.bat`/`.cmd` si rifiuta con il motivo e *Settings → External Tools*. Test `crates/ctrlgit-core/tests/diff_tool_batch.rs` (`a_batch_file_git_is_set_to_compare_with_is_refused_and_runs_nothing`) |
| 4 | **`ctrlgit-no-hooks-*` in `%TEMP%`**: su Windows `no_hooks_dir()` crea una cartella vuota per processo e non la toglie (una per sessione dell'app, due per suite) (review 2026-11-18, fase 12) | `ctrlgit-core/src/git/exec.rs:1292` | **fatto**: riprodotto (la cartella di un processo finito restava; su questo PC ce n'erano 125). La cartella si toglie all'uscita (`remove_no_hooks_dir` in `on_exit`); quelle vuote dei processi finiti si tolgono quando un processo crea la sua (non a ogni avvio: chi non salta mai gli hook non legge `%TEMP%`), mai quella di un processo vivo o non vuota (`remove_dir`). Una lettura di `%TEMP%` per processo: 6161 voci, ~8 ms, sul thread del git. Dopo: 3 cartelle, di processi vivi. Test `crates/ctrlgit-core/tests/no_hooks_dir.rs` (`the_no_hooks_folders_of_processes_gone_are_removed`) |

### Fase 2: interfaccia

| # | Punto | Dove | Stato |
| :-: | :--- | :--- | :--- |
| 5 | **Sonde che falliscono contate come errori**: aprire *Settings → Cloud & Forge Integrations* lancia `git credential-manager --version`, e il suo fallimento atteso accende "⚠ 1" sul pulsante *Git Console* (review 2026-11-18, fuori ambito) | `ctrlgit-core/src/hosting/gcm.rs`, il contatore degli errori della console | **fatto**: riprodotto (la voce `git credential-ctrlgit-test-missing --version` aveva `success: false`, exit 1, e contava). Era l'unica sonda che passa dal log della console (le altre versioni, `check_git_installation`, non ci passano). `run_git_as` con `Logged::Question` registra l'uscita della domanda come risposta, come già `is_negative_answer` per `config --get`: la voce resta nella console, non conta nel ⚠; non partire o un timeout restano errori. Test `e2e_the_check_for_git_credential_manager_is_no_error_in_the_console` |
| 6 | **Conferma di *Reset (Defaults)*** che resta aperta uscendo da *Settings* con `Esc` e si ritrova al ritorno (review 2026-11-18, fase 12) | `ctrlgit-ui/src/settings/mod.rs` (`confirm_reset`, :337 e :819) | **fatto**: riprodotto (dopo `Esc` e `Ctrl+,` la domanda era ancora lì). La domanda si chiude in ogni frame in cui *Settings* non è la scheda attiva (`app.rs`, accanto a `receive_ssh_answers`): vale per `Esc`, `Ctrl+,`, il pulsante indietro del mouse, un'altra scheda. Test `e2e_leaving_settings_closes_the_question_of_reset_defaults` |
| 7 | **Conteggio di *Restore Folder*** con un rename: il menu dice 3 file, la conferma 4 (review 2026-11-16, B38) | `ctrlgit-ui/src/app/compare_view.rs:2379` | **fatto**: riprodotto (menu "3 files", conferma "Bring 4 files back … dir/renamed.txt, dir/old.txt"). Come dice la review (B38) si contano i file: `restore_files_version` riceve i `FileChange` del confronto e `DestructiveAction::RestoreFiles` porta anche `names`, un nome per file e il rename come `old → new`; si ripristinano ancora i due percorsi. Un solo file rinominato: "Bring 'old → new' back as …". Test `e2e_restoring_a_folder_with_a_rename_counts_it_once` |
| 8 | ***Edit: Find* nella palette**: la ricerca nel file mostrato (diff, editor, blame), con il quando-si-può e la scorciatoia dalla fonte unica (review 2026-11-18, B6) | `ctrlgit-ui/src/modals/command_palette.rs` | **fatto**: riprodotto (nessun comando: il test non compilava). *Edit: Find in the File Shown* (`PaletteCommand::FindInFile`) chiama `open_find_in_view`, lo stesso codice di `Ctrl+F` (estratto da `shortcuts.rs`, con `find_in_view_target`); `Shortcut::Find` dalla fonte unica; non disponibile senza file, diff, editor o merge tool sullo schermo (`PaletteContext::find_in_view`, dallo stato dell'app: il file dell'editor disegnato si legge una volta all'inizio del frame in `shown_editor`). Test `e2e_the_palette_finds_in_the_file_shown_or_says_there_is_none` |
| 9 | **Barra di ricerca nelle viste in sola lettura**: in diff, blame e merge tool un'occorrenza sulla prima riga, in una vista stretta, resta sotto la barra; lo spazio sopra la prima riga c'è solo nell'editor (M25) (review 2026-11-18, fase 10) | la barra di ricerca condivisa e il reveal di diff, blame e merge tool | **fatto**: riprodotto in diff, vista del file e pannello A del merge tool (riga 1 sotto la barra: diff e vista del file a 800×500, il merge tool a 1440×900). Con la barra aperta il testo parte sotto una fascia alta quanto la barra (`find_bar_strip` e `below_find_bar` in `code_view.rs`), dipinta col fondo del codice; nel merge tool la fascia è sopra A e B insieme (le righe restano affiancate), quando la barra è su uno dei due. Nessun calcolo di scroll cambia; a ogni frame una lettura della memoria di egui e un rettangolo. L'Output del merge tool (modificabile) non è toccato. Test `e2e_a_match_on_the_first_line_of_a_diff_or_a_file_is_not_under_the_find_bar`, `e2e_a_match_on_the_first_line_of_a_merge_pane_is_not_under_the_find_bar` |
| + | **Testi con decine di spazi in mezzo** (roadmap, sezione 1, aggiunto da Matteo il 21/11/2026): una continuazione `\` di fine riga persa | `git/status_choice.rs`, `app/prompt_modal.rs`, `modals/clone_repo.rs` | **fatto**: uno scanner delle stringhe Rust e la regex della roadmap trovano sei testi, i quattro noti più due tooltip del clone (`clone_repo.rs:867` e `:884`); il resto (output di git nei test, codice di esempio) è voluto. Spazi ridotti a uno, nessuno dopo `\n\n`. Test-guardia `crates/ctrlgit-core/tests/source_texts.rs` (`no_text_has_the_indentation_of_a_lost_line_continuation_in_it`) |

### Fase 3: test instabili e test che dipendono dalla macchina

Per ognuno: la causa, non un limite di tempo più largo, salvo dove la causa è proprio il limite (punto 15).
Prova: la suite intera **tre volte di fila** senza quel fallimento, più una con un carico in parallelo (per
esempio un `cargo build --release` di un'altra cartella).

| # | Punto | Stato |
| :-: | :--- | :--- |
| 10 | `Driver::open` usa la configurazione di default: l'editor `code` (con VS Code installato la barra ha *Editor* e va a capo a 800 px) e gli avatar (forse `curl` verso Gravatar con gli indirizzi `@example.invalid`). Una configurazione dei test con editor e avatar fissati; cercare gli altri test che ne dipendevano | **fatto**: due dipendenze dalla macchina. Con VS Code installato (questo PC) la barra aveva *Editor*; senza, l'editor contava come presente finché la sua ricerca su un thread non rispondeva (`is_editor_available` dice "sì" finché non sa), quindi la barra cambiava dopo i primi frame, secondo la macchina e il carico. `test_config()` in `e2e_tests/mod.rs`: l'editor `no-such-editor-for-ctrlgit-tests` (`NO_EDITOR`, anche in `open_with_config` quando il test lascia quello di default), e `Driver::open` aspetta la fine della sua ricerca. Suite UI con l'editor fissato: 908 passati, 0 falliti, quindi nessun altro test dipendeva dall'editor (con VS Code installato passavano già tutti); i due che lo fissavano a mano usano `NO_EDITOR`. Avatar: nessun `curl` nei test, il fetcher `cfg(test)` di `avatars.rs` risponde "offline" a ogni richiesta (letto nel codice); lasciati come sono |
| 11 | `e2e_repository_management_connects_a_server_and_lists_its_groups`: timeout di `wait_until` (30 s) sotto carico, da solo 10 s | **fatto**: riprodotto (12 copie in parallelo e 16 thread di carico su 24 core: 21 su 36 scaduti su "the listings of the account"). Ogni pagina dell'API è un processo `curl` (circa 70 ms in debug qui, di cui `which` 4 ms) e il passo *Platform* faceva 110 richieste in fila: il server finto rispondeva 100 progetti a pagina anche alla domanda dei progetti archiviati (`archived=true`), cioè 50 pagine in più che non servivano. Ora risponde `[]` (nessun archiviato, come di solito): 36 su 36 con lo stesso carico. Il limite di 30 s non è cambiato |
| 12 | `e2e_compare_keeps_the_change_stepped_to_through_the_whole_file`: dipende dai tempi dei frame sotto carico (fallito di nuovo nella suite della fase 2, 21/11/2026: "the change stepped to is in view with the whole file"; da solo passa) | **fatto**: riprodotto (37 su 48 falliti sotto carico, stesso messaggio). *Show Full File* rilegge i diff di Compare su un thread (`CompareMessage::Diff`) che `settle` non aspetta, e il test contava 5 `settle`. Ora aspetta che il diff di `gamma.txt` sia arrivato (`compare_diff_cache`, `compare_diff_pending` vuoto) e la vista ferma (`settle_until_still`), anche prima del primo controllo: 48 su 48 |
| 13 | `e2e_every_background_answer_waits_for_the_dialog_on_screen` (una volta su cinque suite, dopo 30 s) e `e2e_a_branch_tracking_the_main_line_is_published_under_its_own_name` (sotto carico); `e2e_commit_signing_is_set_up_in_settings_and_followed_by_the_commit_box` (fallito nella suite della release v0.23.0, da solo passa): aspetta solo `identity.sign_commits`, che dalla fase 10 della review (B15) diventa vero già con lo switch, prima che *Apply Signing* scriva formato e chiave; deve aspettare anche `signing_format == "ssh"` e la chiave | **fatto** due su tre. `e2e_every_background_answer…`: riprodotto (18 falliti su 96 sotto carico, sempre su "the first answer's dialog"): le due letture sono due thread e la risposta "second" arriva a volte per prima; l'app apre i dialoghi nell'ordine d'arrivo (giusto), il test presumeva l'ordine di partenza. Ora segue l'ordine della coda e controlla che ci siano tutti e due: 48 su 48. Firma: riprodotto in modo deterministico (aspettando la rilettura dello switch prima di *Apply*, `gpg.format` non c'era ancora); l'attesa vuole anche `signing_format == "ssh"` e la chiave. `…tracking_the_main_line…`: **non riprodotto** (48 su 48 sotto carico, anche con il fetch automatico forzato proprio prima di *Publish and Create*); la causa probabile è già corretta da B20 della review 2026-11-18 (il `gh` vero che scriveva nella cartella del test dopo la fine; questo test ha un remote GitHub Enterprise). Non toccato |
| 14 | `inproc_setting`: in un giro su tre, sotto carico, la lista dei ref passa a `git for-each-ref`; il test dice il motivo nel messaggio | **annotato, non toccato**: non riprodotto (60 giri del binario sotto carico, più le suite). Letto il codice: tutti i test del binario si danno il turno (`SETTINGS`), e nessun thread che sopravvive a un test scrive nel log dopo (il `prefetch` del primo gira con le letture spente); la causa non si è trovata. Il messaggio dice già i fallback (`fallbacks()`): resta nella roadmap. **Visto di nuovo il 21/11/2026** (suite su `main` dopo il merge della fase 3, un'altra sessione che compilava in parallelo): fallito `turning_in_process_reads_off_sends_refresh_conflict_and_ref_reads_through_git` con `["for-each-ref"] ran in process`, e tutti i fallback dicono "the repository's configuration changed while it was opened" (`stash list`, `worktree list`, `config --get-regexp`, `rev-parse`, `for-each-ref`, `symbolic-ref`). Pista: una lettura in-process che parte con le letture spente, o il config del repository riscritto da un test vicino mentre il repository è aperto. Nella suite nativa Linux della fase 4 (omarchy, 21/11/2026) è passato |
| 15 | `adversarial_markdown_is_read_in_bounded_time`, caso "unterminated fence": 5,4 s con la suite intera su Windows (limite 5 s). Misurare il parser senza linguaggio, o un limite suo per quel caso | **fatto**: riprodotto (21 su 48 sotto carico, 5,5–6,6 s). Solo quel caso colora (syntect, lavoro lineare fino a `MAX_HIGHLIGHTED_BYTES`): 1,4 s da solo contro al massimo 0,2 s degli altri casi. Il recinto aperto senza linguaggio misura il parser (al massimo 20 ms sotto carico) nel limite comune di 5 s; lo stesso in Rust ha un limite suo di 20 s (al massimo 9,5 s con 36 thread su 24 core). Gli altri casi sotto lo stesso carico: al massimo 1,24 s |
| 16 | `a_passphrase_in_the_keychain_is_checked_before_it_is_saved_and_when_it_is_read_back` fallisce quando il percorso della chiave passa i 100 byte: una cartella dal nome più corto e una guardia che la cancella anche se il test fallisce | **fatto**: riprodotto con `TMP` di 113 caratteri: falliscono questo test, `a_kept_passphrase_answers_ssh_for_its_key_only_and_the_background_fetch_too` (stesso motivo) e `submodules_on_the_same_host_ask_the_password_once` ("Filename too long": i 260 caratteri di Windows nei pack dei sottomoduli annidati), e le loro cartelle restano. La cartella è ora `cgap<pid>_<n>` (era `cg_askpass_<nome>_<pid>_<nanosecondi>`, 45 caratteri) con una guardia `TempDir` che la cancella anche se il test fallisce, per tutti i test del file; `key_path` dice "run with a shorter TMP" quando il percorso della chiave passa comunque i 100 byte, invece di aspettare 60 s. Con `TMP` di 62 caratteri: 10 passati, nessuna cartella rimasta (con il nome vecchio il percorso della chiave era di 119 byte) |
| 17 | `e2e_markdown_preview_switches_and_follows_links_at_the_same_revision` (fallito nella suite della v0.23.0 rifatta il 2026-11-19, da solo passa 3 su 3): dopo il click su *the guide* controlla `Installation` subito dopo `settle()`, ma la guida si legge su un thread come il README di W8; deve aspettare il titolo con la stessa scadenza | **fatto**: riprodotto (47 su 48 falliti sotto carico, "the heading at the top"). `markdown_shown` aspetta che il documento sia letto (`Markdown::has_doc`, solo per i test) e la vista ferma, dopo il README alla revisione, la guida e il ritorno al README: 48 su 48 |
| 18 | `status_choice::a_sparse_index_status_is_read_by_the_faster_reader_and_is_always_gits` (fallito nella suite di `pr-off-epoch`, 21/11/2026): il log globale dei comandi git contiene la voce di un altro test dello stesso binario (`…_stale_untracked_cache`), quindi è una corsa tra test sul log condiviso. Un log per test, o il filtro sulla cartella del repository del test | **fatto**: riprodotto (15 falliti su 120 giri del binario sotto carico). Il controllo `get_git_command_log().len() == 1` contava il log di tutto il binario; ora conta solo le voci del repository del test dopo il segno (`runs(&dir, since, "")`): 60 su 60. Gli altri usi del log globale nei binari condivisi guardati: `speedups.rs` gira ogni test in un processo suo, gli altri filtrano per repository o sono benchmark; `inproc_setting` al punto 14 |

### Fase 4: Linux e chiusura

- Push (su richiesta di Matteo), poi la suite nativa su omarchy (sessione con il preset `omarchy_headless`):
  il punto 2 va provato lì, con una sessione D-Bus senza Secret Service, come l'ha visto la review.
- Le voci fatte tolte da `docs/ROADMAP.md`, quelle non fatte lasciate con il motivo; la riga di
  `docs/reviews/README.md`; lo stato di questo piano *concluso il <data>*.

**Fatto il 21/11/2026 su omarchy** (Arch, 6 core, Rust 1.99.1), `main` a `a585f56` preso da GitHub, checkout pulita.

- **Suite nativa Linux** (skill `verify`): `cargo check --workspace --all-targets --locked` pulito (23 s);
  `cargo test --workspace --locked --no-fail-fast` 1882 passati, 0 falliti, 19 ignorati in 77 binari (248 s,
  compresa la compilazione), con `inproc_setting` (punto 14) passato; `cargo clippy --workspace --all-targets
  --locked -- -D warnings` pulito; `cargo fmt --all --check` pulito. Nessun fallimento da confrontare con i punti.
- **La condizione della review, riprodotta**: in una sessione `dbus-run-session` nuova il bus attiva
  `org.freedesktop.secrets` (il file di servizio di `gnome-keyring`), ma il `gnome-keyring-daemon` avviato trova
  quello della sessione vera (`discover_other_daemon`) ed esce senza prendere il nome: la chiamata resta senza
  risposta (`busctl --user call org.freedesktop.secrets … OpenSession` scade dopo 28 s).
- **I test della fase 1 in quella sessione**: `a_keychain_that_does_not_answer_is_given_up_on_for_the_session`,
  `a_keychain_that_does_not_answer_leaves_the_token_out_in_bounded_time` e
  `e2e_a_keychain_that_does_not_answer_is_said_once_and_in_settings` passano (usano un portachiavi finto, quindi
  non toccano il bus: la prova vera è l'app).
- **L'app vera** (skill `run-app`, build debug): Xvfb `:97`, `CTRLGIT_CONFIG_DIR` in una cartella scratch, un
  repository usa e getta con `origin` su un server finto GitHub Enterprise in Python su `127.0.0.1:18765` (registrato
  in `custom_hosts`, senza token; push su un repository bare locale), tutto dentro `dbus-run-session`. Avvio
  15:31:27,35; alle 15:31:32,35 (5,0 s) il log dice "The system keychain did not answer in 5 s: CtrlGit goes on
  without it until it closes"; nello stesso secondo il server riceve la lista delle PR e gli stati della CI (senza
  token) e la sezione PULL REQUESTS mostra "(No pull requests)". *Create Pull Request* dal `+` della sezione si
  apre subito con titolo e base, e dice che serve un account per `127.0.0.1:18765` (nessun "Reading the commits
  and the account…" fermo). *Settings → Cloud & Forge Integrations*: "The system keychain can't be used (the
  keychain did not answer): kept in memory for this session only". Il messaggio della riga di stato è stato detto
  una volta (scheda *Messages* della console: una sola riga, alle 15:31:32). **Punto 2 confermato.**
- **Due resti, nella roadmap** (sezione 1, *Pull request e CI*, «Avvio con un portachiavi che non risponde»):
  1. la finestra resta nera per i 5 s: screenshot a 1,5, 3 e 4,5 s neri, a 6,5 s c'è; con un bus inesistente (il
     portachiavi fallisce subito) la finestra c'è già a 1,5 s. Uno stack preso con `gdb` durante l'attesa dice
     dove: `CtrlGitApp::new` → `config::load_config_checked` → `config::with_secrets` → `secrets::fill` →
     `SecretStore::ready` (`secrets.rs:157`), sul thread della UI prima del primo frame. È il `LOAD_TIMEOUT` che
     c'era già prima della fase 1: ora l'attesa ha un limite, ma all'avvio si vede;
  2. il messaggio della riga di stato è sostituito nello stesso secondo da "Repository refreshed", quindi sulla
     riga non si legge: resta nella console e in *Settings*.
  Non corretti qui: non sono fallimenti di test e la correzione (leggere i token dopo il primo frame) non è
  piccola; da decidere con Matteo.
- Artefatto della prova, non dell'app: il fetch automatico ha chiesto i ref al server finto, che all'inizio
  rispondeva `[]` a tutto, e ha potato i remote del repository usa e getta; il finto poi risponde 404 alle
  richieste git.

## Fuori dal piano

Restano nella roadmap: i test casuali nel container Linux, `exercise_window` con i controlli di AccessKit, la
copertura di `forge.rs` e `app.rs`, la finestra che non ridisegna dopo un `MoveWindow` enorme (non riprodotto con
dimensioni realistiche), il layout a 150% e *Conflict Preview* sotto la dimensione minima (servono le prove di
Windows a scala vera), i rami impilati detti prima del rebase (un processo git in più a ogni rebase), l'anteprima
Markdown (tabelle larghe, file grandi) e tutte le funzionalità.

## Da chiedere a Matteo

- **Punto 1**: quale parte utente nascondere. Proposta: i prefissi noti dei token (`ghp_`, `gho_`, `ghu_`,
  `ghs_`, `ghr_`, `github_pat_`, `glpat-`) e un nome utente lungo senza password; non `git@` né un nome normale,
  che servono a leggere la traccia.
- **Punto 2**: quanto aspettare il portachiavi prima di andare avanti senza token (proposta: 5 s), e se dirlo
  anche in *Settings*.
- **Punto 3**: far passare anche gli strumenti di git dal launcher (leggendo `difftool.<nome>.path`/`.cmd`), o
  rifiutare un file batch con il motivo e indicare *Settings*.
- **Punto 4**: togliere la cartella all'uscita e, all'avvio, quelle vuote dei processi che non ci sono più.
  Mai quella di un processo vivo: è la difesa contro hook messi lì da altri.

## Decisioni prese per la fase 1

Matteo, 21/11/2026 (si parte prima della release, per sua scelta), tutte le proposte del piano:

- **Punto 1**: nella traccia si nasconde la parte utente senza password quando inizia con un prefisso noto
  (`ghp_`, `gho_`, `ghu_`, `ghs_`, `ghr_`, `github_pat_`, `glpat-`) o è lunga (32 caratteri o più, solo lettere,
  cifre, `_` e `-`): `https://***@github.com/…`. `git@` e i nomi normali restano.
- **Punto 2**: 5 s, poi senza token per il resto della sessione; lo dice la riga di stato (una volta) e
  *Settings* ("The system keychain can't be used (the keychain did not answer)…", come per gli altri casi).
  Letto nel codice prima di chiedere: `secrets.rs` aveva già il limite di 5 s (`LOAD_TIMEOUT`); senza limite è
  la lettura diretta del portachiavi in `forge.rs` (`get_saved_forge_token`, la password salvata dall'helper
  delle credenziali), che parte dopo.
- **Punto 3**: uno strumento di git (`difftool.<nome>.path`/`.cmd`) che è un file batch si rifiuta, con il
  motivo e l'invito a scegliere lo stesso strumento in *Settings → External Tools* (che passa dal launcher).
- **Punto 4**: la cartella si toglie all'uscita; all'avvio si tolgono quelle vuote dei processi che non ci
  sono più, mai quella di un processo vivo.

## Decisioni prese per la fase 2

Matteo, 21/11/2026:

- **Voce aggiunta**: sì ai «Testi con decine di spazi in mezzo» della roadmap (sezione 1), come
  proposto: piccola e della stessa natura.
- **Punto 9**: con la barra aperta il testo delle viste in sola lettura parte sotto una fascia
  alta quanto la barra (scelta raccomandata), invece dello spazio solo sopra la riga 1 come
  l'editor e `find.addExtraSpaceOnTop` di Client K: nessun calcolo di scroll cambia; nel merge
  tool la fascia è sopra A e B insieme.

Decise dal piano o dalla review, non chieste:

- **Punto 5**: la sonda resta nella console (si vede cosa è stato chiesto), segnata come
  risposta come le domande di `is_negative_answer`; non conta nel ⚠.
- **Punto 6**: uscire da *Settings* in qualunque modo chiude la domanda; `Esc` non la chiude
  restando in *Settings* (il piano chiede che si chiuda uscendo).
- **Punto 7**: si contano i file del confronto (B38: «contare i file, non i path di un
  rename»), il rename nominato `old → new`.
- **Punto 8**: il titolo è *Edit: Find in the File Shown*, accanto a *View: Find in Graph*;
  tutti e due mostrano `Ctrl+F`, che apre l'uno o l'altro secondo ciò che è sullo schermo.

## Decisioni prese per la fase 3

21/11/2026, decise dal piano o dal codice, non chieste:

- **Come si riproduce**: N copie dello stesso test in parallelo (12 o 16) e 16–20 thread che
  tengono occupata la CPU, su 24 core; un punto è chiuso quando lo stesso carico dà 0 fallimenti
  (36–60 giri). Script `stress.py` nello scratchpad della sessione, non nel repository.
- **Punto 10**: l'editor dei test è uno che nessuna macchina ha (come su CI), non uno sempre
  presente: un click su *Editor* lo farebbe partire. Gli avatar restano come sono: sotto
  `cfg(test)` non vanno già in rete.
- **Punto 11**: si corregge il server finto, non il limite; il costo di un `curl` per pagina
  dell'API (50 processi per 5000 repository) è dell'app, non della fase: proposto a parte.
- **Punto 13**, `…tracking_the_main_line…`, e **punto 14**: non riprodotti e senza una causa
  trovata nel codice (per il primo è probabilmente già B20): annotati, non toccati.
- **Punto 15**: il limite suo per il colore (20 s), come il piano permette; il parser resta a 5 s.
- **Punto 16**: la cartella corta e la guardia valgono per tutti i test di `askpass.rs` (anche
  il test dei sottomoduli falliva con una `TMP` lunga).

## Decisioni prese per la fase 4

21/11/2026, decise dal piano, non chieste:

- **Punto 2**: confermato con l'app vera, quindi la voce della roadmap si toglie; i due resti trovati (finestra
  nera all'avvio, messaggio coperto) vanno nella roadmap come voce nuova invece di essere corretti qui: non sono
  fallimenti di test e la correzione non è piccola.
- **Punto 14**: resta nella roadmap con il motivo (causa non trovata); la suite Linux non l'ha visto fallire.
- Nessun push: il codice era già su GitHub; il commit della chiusura quando lo chiede Matteo.
