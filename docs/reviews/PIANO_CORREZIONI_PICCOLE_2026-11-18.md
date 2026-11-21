# Piano: correzioni piccole e test instabili (2026-11-18)

Stato: **in corso**, fasi 1 e 2 fatte (scritto il 18 novembre 2026). Doveva partire dopo la release che chiude la
review del 2026-11-18; Matteo ha deciso il 21/11/2026 di partire subito. Una fase = un commit su `main`.

| Fase | Contenuto | Stato |
|------|-----------|-------|
| 1 | Core: sicurezza e risorse (punti 1–4) | *fatta: 21/11/2026, i quattro punti riprodotti e corretti (il 2 da provare su Linux nella fase 4); `verify` su Windows: suite intera 1837 passati, 0 falliti, 20 ignorati (77 binari), clippy `-D warnings` pulito per Windows e macOS, `cargo fmt --check` pulito; branch `claude/correzioni-piccole-fase1-e63ae2`* |
| 2 | Interfaccia (punti 5–9, più i testi con spazi in mezzo) | *fatta: 21/11/2026, i cinque punti riprodotti e corretti, più la voce della roadmap «Testi con decine di spazi in mezzo» (sei testi); `verify` su Windows: suite intera 1849 passati, 1 fallito (`e2e_compare_keeps_the_change_stepped_to_through_the_whole_file`, il punto 12; da solo passa), 20 ignorati (79 binari), clippy `-D warnings` pulito per Windows e macOS, `cargo fmt --check` pulito; branch `claude/correzioni-piccole-fase2-301d8d`* |
| 3 | Test instabili e test che dipendono dalla macchina (punti 10–18) | da fare |
| 4 | Suite Linux su omarchy e chiusura | da fare |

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
| 2 | **Portachiavi che non risponde**: su Linux senza Secret Service *Create Pull Request* resta su "Reading the commits and the account…" e PULL REQUESTS non risponde mai (`ctrlgit-read-pu`, `ctrlgit-pull-re`, `ctrlgit-ci-stat` aspettano `ctrlgit-secrets`). Un limite di tempo sulla lettura, poi "senza token", detto nella riga di stato (review 2026-11-18, fase 10) | `ctrlgit-core/src/secrets.rs` (thread a :122, `secret` a :302) | **fatto** (da provare su Linux nella fase 4): `secrets.rs` aveva già il limite di 5 s; l'attesa senza fine era la lettura diretta della password salvata in `forge.rs` (`get_saved_forge_token` → `SystemKeychain`). Riprodotto con un portachiavi finto che non risponde (nessuna risposta in 10 s). Ora ogni chiamata a `SystemKeychain` passa da `BoundedKeychain` (`credential_cache.rs`): 5 s su un thread `ctrlgit-keychain`, poi il portachiavi è abbandonato fino alla chiusura (le chiamate dopo falliscono subito, nessun thread in più); riga di stato una volta (`say_keychain_given_up` in `app.rs`) e *Settings* tramite `secrets::status`. Test `a_keychain_that_does_not_answer_leaves_the_token_out_in_bounded_time` (forge), `a_keychain_that_does_not_answer_is_given_up_on_for_the_session` (credential_cache), `e2e_a_keychain_that_does_not_answer_is_said_once_and_in_settings` |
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
| 10 | `Driver::open` usa la configurazione di default: l'editor `code` (con VS Code installato la barra ha *Editor* e va a capo a 800 px) e gli avatar (forse `curl` verso Gravatar con gli indirizzi `@example.invalid`). Una configurazione dei test con editor e avatar fissati; cercare gli altri test che ne dipendevano | da fare |
| 11 | `e2e_repository_management_connects_a_server_and_lists_its_groups`: timeout di `wait_until` (30 s) sotto carico, da solo 10 s | da fare |
| 12 | `e2e_compare_keeps_the_change_stepped_to_through_the_whole_file`: dipende dai tempi dei frame sotto carico (fallito di nuovo nella suite della fase 2, 21/11/2026: "the change stepped to is in view with the whole file"; da solo passa) | da fare |
| 13 | `e2e_every_background_answer_waits_for_the_dialog_on_screen` (una volta su cinque suite, dopo 30 s) e `e2e_a_branch_tracking_the_main_line_is_published_under_its_own_name` (sotto carico); `e2e_commit_signing_is_set_up_in_settings_and_followed_by_the_commit_box` (fallito nella suite della release v0.23.0, da solo passa): aspetta solo `identity.sign_commits`, che dalla fase 10 della review (B15) diventa vero già con lo switch, prima che *Apply Signing* scriva formato e chiave; deve aspettare anche `signing_format == "ssh"` e la chiave | da fare |
| 14 | `inproc_setting`: in un giro su tre, sotto carico, la lista dei ref passa a `git for-each-ref`; il test dice il motivo nel messaggio | da fare |
| 15 | `adversarial_markdown_is_read_in_bounded_time`, caso "unterminated fence": 5,4 s con la suite intera su Windows (limite 5 s). Misurare il parser senza linguaggio, o un limite suo per quel caso | da fare |
| 16 | `a_passphrase_in_the_keychain_is_checked_before_it_is_saved_and_when_it_is_read_back` fallisce quando il percorso della chiave passa i 100 byte: una cartella dal nome più corto e una guardia che la cancella anche se il test fallisce | da fare |
| 17 | `e2e_markdown_preview_switches_and_follows_links_at_the_same_revision` (fallito nella suite della v0.23.0 rifatta il 2026-11-19, da solo passa 3 su 3): dopo il click su *the guide* controlla `Installation` subito dopo `settle()`, ma la guida si legge su un thread come il README di W8; deve aspettare il titolo con la stessa scadenza | da fare |
| 18 | `status_choice::a_sparse_index_status_is_read_by_the_faster_reader_and_is_always_gits` (fallito nella suite di `pr-off-epoch`, 21/11/2026): il log globale dei comandi git contiene la voce di un altro test dello stesso binario (`…_stale_untracked_cache`), quindi è una corsa tra test sul log condiviso. Un log per test, o il filtro sulla cartella del repository del test | da fare |

### Fase 4: Linux e chiusura

- Push (su richiesta di Matteo), poi la suite nativa su omarchy (sessione con il preset `omarchy_headless`):
  il punto 2 va provato lì, con una sessione D-Bus senza Secret Service, come l'ha visto la review.
- Le voci fatte tolte da `docs/ROADMAP.md`, quelle non fatte lasciate con il motivo; la riga di
  `docs/reviews/README.md`; lo stato di questo piano *concluso il <data>*.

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
  l'editor e `find.addExtraSpaceOnTop` di VS Code: nessun calcolo di scroll cambia; nel merge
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

## Decisioni prese per la fase 4
