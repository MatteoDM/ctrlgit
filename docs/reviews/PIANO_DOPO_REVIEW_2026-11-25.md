# Piano: i punti aperti della review del 25/11/2026, prima della release

Stato: **in corso**. Scelto da Matteo il 26/11/2026 ("Sì, tutti i gruppi"), dopo la chiusura di
[`CODE_REVIEW_2026-11-25.md`](CODE_REVIEW_2026-11-25.md) a `5e2ef14`.

## Perché

La review del 25/11 è chiusa secondo il suo metodo: critici e alti corretti e provati su Linux,
ogni punto aperto in [`docs/ROADMAP.md`](../ROADMAP.md). Ma tra le voci aperte ci sono difetti veri
(un file in conflitto che è un link a `/dev/zero` riempie la memoria, un cambiamento di un
repository embedded nascosto, un push di sottomoduli che non scende di livello), punti piccoli
rimasti dalle fasi, e casi mai provati. Matteo vuole risolverli prima della release, tranne la
passata su Windows (fase 11 della review, voce della roadmap) e ciò che serve hardware o account
che qui non ci sono (macOS a run time, antivirus aziendale, account veri, GPU vera).

## Regole

- Una fase, un commit, nel suo worktree, partito da `main`; il commit solo con l'OK di Matteo,
  nessun push. Le fasi della stessa ondata girano in parallelo e toccano file diversi; la sessione
  regista le unisce, rilancia `verify` sul codice unito e fa una contro-revisione dell'unione.
- Ogni correzione ha un test che fallisce sul codice di prima e passa dopo (verificato rimettendo
  il codice di prima); ogni fase ha la sua contro-revisione con un subagente indipendente.
- Le skill: `verify` sempre; `git-semantics`, `write-tests`, `add-git-operation`, `performance`
  dove servono (nessun processo git o accesso al disco per frame; numeri prima e dopo su un
  percorso caldo).
- Ogni voce chiusa esce da `docs/ROADMAP.md` (o vi resta la parte non fatta, con il motivo);
  `CHANGELOG.md` `[Unreleased]` solo per ciò che corregge una funzione già rilasciata (v0.24.1),
  altrimenti si aggiorna la voce *Added*/*Changed* della funzione.

## Fasi

| Fase | Ondata | Cosa | File principali | Stato |
| :--- | :--- | :--- | :--- | :--- |
| 1 | 1 | **Conflitti e symlink** (Medio): *Mark Resolved*, il controllo dei marcatori e la lettura dopo lo strumento esterno non seguono un link fuori dal repository e non leggono senza limite (voce "Le azioni sui conflitti leggono i file della working tree seguendo i symlink") | `ops/conflict.rs`, `mergetool.rs`, `contained.rs` | da fare |
| 2 | 1 | **Repository embedded nella lista** (Medio-basso): un gitlink senza `.gitmodules` a un altro commit compare tra le modifiche come in `git status`, e *Stage all* non lo prende senza che sia stato mostrato (voce "Un repository embedded a un altro commit non compare tra le modifiche") | `git/inproc_state.rs`, `repo.rs`, `e2e_tests/changes.rs` | da fare |
| 3 | 1 | ***Push Submodules First* scende di livello**: prima di spingere un sottomodulo controlla i suoi sottomoduli, come `git push --recurse-submodules=on-demand` (voce omonima; test `flows_push_push_submodules_first_checks_the_level_below`) | `ops/submodule_push.rs`, `app/submodule_push.rs` | da fare |
| 4 | 1 | **Discard con un repository più in profondità**: Discard e *Discard all* dicono quali repository git ha lasciato, la conferma di *Discard all* li nomina prima (voce omonima; test `discarding_an_untracked_folder_with_a_repository_deeper_inside_says_what_stayed`) | `ops/index.rs`, la conferma in `app/prompt_modal.rs` | da fare |
| 5 | 1 | **Punti piccoli dei sottomoduli** (voci "Punti aperti dei sottomoduli della review 2026-11-25", *Move Submodule*, "Punti minori della contro-revisione del 24/11/2026"): sezione di un nome con `]`, `submodule.<nome>.gitdir`, sezione di un sottomodulo mai clonato, cartelle lasciate da *Move Submodule*, `with_nested_work` e `showUntrackedFiles=no` (test `a_submodule_hiding_untracked_files_hides_them_in_its_nested_submodules_too`), un repository non tracciato contato in `collect_uncommitted`, B20 per i commit su nessun branch e `ignore=dirty` | `ops/submodule.rs`, `git/submodule_url.rs`, `app.rs` (B20) | da fare |
| 6 | 1 | **Punti piccoli di stash, autostash, hook e PR** (voce "Punti aperti di stash, autostash e hook", *Create Pull Request*): *Undo Stash Apply* con un file aggiunto e poi cancellato e con una cartella vuota, il Cestino che rifiuta, l'autostash preso per id e non per messaggio, le due note di *Finish*, il rifiuto di `pre-rebase` su un'altra scheda, `hook.<nome>.event` locale con un comando globale nella domanda di fiducia, *Create Pull Request* aperta con le pull request spente (test `flows_shell_create_pull_request_window_closes_when_pull_requests_are_turned_off`) | `ops/stash.rs`, `ops/branch.rs`, `app/half_done.rs`, `app/hooks.rs`, `trust.rs`, la finestra delle PR | fatta (26/11/2026): (1) *Undo Stash Apply* toglie dall'indice un file aggiunto dallo stash e cancellato dopo l'apply (non in HEAD, voce dell'indice ancora dell'apply), come `git reset --merge HEAD` (provato con git 2.56); (2) il record dell'apply (versione `ctrlgit-stash-applied 3`, la 2 ancora letta) tiene le cartelle sopra i file dello stash che non c'erano prima (`missing_folders`, una lettura del disco per cartella mancante, solo all'apply), l'undo le toglie dalla più profonda se vuote, mai attraverso un link; (3) `trash_before_restoring` dice "Nothing was undone/restored", che nulla è cambiato e perché, o quali file il Cestino aveva già preso; (4) l'autostash è nominato `'<messaggio>' (<id corto>)` (come "Created autostash" di git), ritrovato per id e messaggio (`AutostashName`, `autostash_id`), tolto per id (`pop_autostash_of`, un `stash list` in più), e un autostash sparito è detto tale; (5) una fermata di un hook arrivata con un'altra scheda mostrata (job o azione git) resta nel `RepoView` (`UnreadHookStop`) e al ritorno diventa la nota sopra il grafo, o quella del pannello con un'operazione in corso, con il retry se è ancora possibile; (6) scelta di Matteo: un `hook.<nome>.event` locale che attiva un `hook.<nome>.command` globale o di sistema è contato (`hooks_set_off_here`, anche per gli annidati), con l'azzeramento di un `event` vuoto e `enabled=false` come git; (7) scelta di Matteo: spegnere le PR chiude *Create Pull Request* e lo dice (testo tenuto; richiesta già partita detta come tale). Test rossi sul comportamento di prima e verdi dopo (verificato rimettendolo): core `undo_stash_apply_takes_back_a_file_it_added_that_was_deleted_since`, `undo_stash_apply_removes_the_empty_folders_the_stash_created_and_only_those`, `undo_stash_apply_refused_by_the_bin_says_nothing_was_undone`, `an_autostash_dropped_by_hand_is_never_taken_for_an_older_one_with_its_message`, `an_autostash_kept_is_named_by_its_id_beside_one_with_the_same_message`, `a_hook_event_set_here_for_the_users_global_command_is_listed`, `ops::nested::tests::only_what_a_status_read_runs_counts` (esteso); e2e `e2e_create_pull_request_window_closes_when_pull_requests_are_turned_off` (dal test esplorativo), `e2e_a_rebase_refused_while_another_repository_is_shown_is_said_on_the_return`, `e2e_put_back_never_applies_an_older_stash_with_the_autostashs_message`; dalla contro-revisione: `undo_stash_apply_never_removes_a_folder_through_a_link`, `a_stash_apply_remembered_by_the_version_before_is_still_undone`, `an_autostash_dropped_during_the_checkout_is_said_gone`, e2e `e2e_a_pull_refused_while_another_repository_is_shown_is_said_on_the_return`, unitario `trust::tests::a_hook_event_set_here_for_a_command_set_elsewhere_counts`. Suite `--workspace` su omarchy (carico 16–20, le altre fasi in parallelo): 2304 passati, 2 falliti, 24 ignorati; i due falliti sono i noti instabili sotto carico `e2e_conflicts_go_to_the_ai_only_after_confirming_and_come_back_as_a_proposal` (da solo 5 su 6) e `e2e_what_may_be_a_secret_goes_to_the_ai_only_once_agreed_to` (verde da solo), flussi AI non toccati. fmt e clippy Linux, Windows e macOS puliti. Contro-revisione (subagente): 2 da correggere (cartella tolta attraverso un link in un livello sopra; test del record v2 e del percorso delle azioni git della nota), 8 note (`event` vuoto e `enabled=false`, autostash sparito detto "kept", nome calcolato solo se serve, commento di `removed`, separatore del messaggio da Settings, guida sul retry): tutte corrette. Prestazioni: `missing_folders` prima di ogni apply/pop (una lettura del disco per cartella mancante, si ferma alla prima che c'è, al più 2 000 file); l'autostash costa un `git stash list` in più (non per frame). Aperti: nessuno; W su Windows (Cestino e link) con la passata della sezione 13 |
| 7 | 2 | **I casi mai provati** (voci "Casi non provati della review 2026-11-25" e "`hook.<evento>.enabled=false` con Git 2.54 e 2.55"): un test per ciascuno, una correzione dove si rompe. Git 2.54 e 2.55 compilati in una cartella di prova; annullare un `submodule update`; un push interrotto dalla rete (un remote che chiude la connessione); `git am` con "No changes"; un `pushurl` diverso dall'URL; un sottomodulo non estratto con la cartella in `.git/modules` prima del push; drop e *Integrate and Replace* su commit che toccano gitlink; hook con LFS e il controllo dei sottomoduli; *Sync URL* dal vivo; il drop del commit radice su una storia grande (misurato) | dove si rompe | da fare |
| 8 | 3 | **Review mirata** del codice cambiato da `78a153f` (fasi della review, questo piano): Matteo la avvia scrivendo `/revisione-completa` con l'ambito "dal 78a153f" (la skill parte solo così, `CLAUDE.md`) | — | da fare |
| 9 | 3 | **Correzioni della review mirata**: il suo piano | — | da fare |
| 10 | 3 | **Chiusura**: la roadmap aggiornata, la riga in `docs/reviews/README.md`, poi la release (`/release`) | `docs/ROADMAP.md` | da fare |

Fuori dal piano, nella roadmap: la passata su Windows (W1–W8, e `contained` con maiuscole diverse,
nomi 8.3 e unità `subst`), macOS a run time, l'antivirus aziendale, gli account veri, la GPU vera,
la finestra unica, il corsivo vero, i menu dei rami troncati, i 3–4 µs per frame dello zoom (M29).

## Decisioni prese

- 26/11/2026: tutti i gruppi (Matteo). La review mirata la avvia Matteo con `/revisione-completa`.
