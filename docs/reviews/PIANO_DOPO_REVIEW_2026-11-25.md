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
| 5 | 1 | **Punti piccoli dei sottomoduli** (voci "Punti aperti dei sottomoduli della review 2026-11-25", *Move Submodule*, "Punti minori della contro-revisione del 24/11/2026"): sezione di un nome con `]`, `submodule.<nome>.gitdir`, sezione di un sottomodulo mai clonato, cartelle lasciate da *Move Submodule*, `with_nested_work` e `showUntrackedFiles=no` (test `a_submodule_hiding_untracked_files_hides_them_in_its_nested_submodules_too`), un repository non tracciato contato in `collect_uncommitted`, B20 per i commit su nessun branch e `ignore=dirty` | `ops/submodule.rs`, `git/submodule_url.rs`, `app.rs` (B20) | fatta (26/11): *Delete Submodule…* toglie le chiavi del sottomodulo da `.gitmodules` (in stage) e `.git/config` una per una (`remove_submodule_settings`, `git config --unset-all`: vale per `lib[1]` e `x]y`), anche di uno mai estratto, tranne in `.git/config` quando un altro worktree lo ha estratto (la config è condivisa); rifiuta prima di tutto con `.gitmodules` modificato e non in stage (`git rm` si fermava dopo il `deinit -f`); `submodule_clone_dir` segue `submodule.<nome>.gitdir` con `extensions.submodulePathConfig` (letto dalla config del repository, `--type=bool`), relativo alla cima della working tree come git, solo dentro `git_dir/modules` di quel worktree; *Move Submodule* toglie le cartelle create se `git mv` rifiuta (solo vuote); `with_nested_work` segue lo `showUntrackedFiles=no` del sottomodulo per i suoi annidati (lettura in process nel tick); `collect_uncommitted` mette i repository propri dentro il sottomodulo (non tracciati, o aggiunti al suo indice) in `kept_repositories`, non tra i non tracciati: dialogo e fine del discard li nominano (`PartlyDone`), *Delete* li conta ancora; B20: la riga di un sottomodulo spostato di cui la lista non sa il lavoro (`ignore=dirty`, HEAD staccato avanti) è letta su un thread (`why_a_discard_keeps_submodule`, una alla volta, messaggio mentre legge, risposta scartata sopra un altro dialogo) e apre *Discard Submodule Changes…* se il discard la lascerebbe; B21 (scelta di Matteo: dal refresh): `WorkingState::nested_without_commit` da `gitdir::has_no_commit_yet` (HEAD, ref sciolto, `packed-refs`; reftable "non so"), menu e pannello grigi dal primo frame, letture del pannello tenute per percorso (`nested_reads`); costo misurato sotto carico ~25: 32 µs per annidato contro 2,7 µs della sola sonda, solo a status cambiato. Test rossi su `e353fe4` (logica rimessa) e verdi dopo: `deleting_a_submodule_named_with_a_bracket_takes_its_settings_out`, `deleting_a_submodule_never_checked_out_takes_its_settings_out`, `deleting_a_submodule_follows_the_clone_folder_git_records`, `a_move_git_refuses_leaves_no_folder_it_made`, `a_submodule_hiding_untracked_files_hides_them_in_its_nested_submodules_too` (dal test esplorativo), `an_untracked_repository_inside_a_submodule_is_said_to_stay`, `a_repository_added_to_a_submodules_index_is_said_to_stay_after_the_discard`, `deleting_a_submodule_with_gitmodules_changes_not_staged_is_refused_first`, `a_nested_submodule_path_leaving_the_submodule_is_never_followed` (aggiornato), e2e `e2e_discard_on_a_moved_submodule_the_list_cannot_judge_opens_its_discard`, `e2e_a_nested_repository_with_no_commit_has_its_menu_off_before_its_panel_is_read`; guardie `deleting_a_submodule_in_a_worktree_keeps_the_settings_another_one_uses`, `the_refresh_finds_the_nested_repositories_without_a_commit`. Contro-revisione (subagente, git 2.56 vero): 5 da correggere (config condivisa tra worktree, clone del checkout principale da un worktree, lettura di B20 senza messaggio e sopra un altro dialogo, costo non misurato, voce della fiducia persa dalla roadmap) e un difetto vecchio (`.gitmodules` non in stage), più note (estensione da altri livelli, `.gitmodules` link, testo, righe lunghe): corretti; seconda passata: un nit (lettura di B20 rimasta "in corso" se il thread si ferma: ora vale solo con `reads_pending > 0`), corretto. Verify: fmt pulito; clippy Linux, macOS e Windows `-D warnings` puliti; suite `--workspace` (carico 5–10) 2303 passati, 1 fallito, 24 ignorati: `fd_long_name_dialogs_at_the_narrowest_window` (*Delete Remote Tag*, codice non toccato), verde da solo; dopo il nit rilanciati gli e2e dei sottomoduli (verdi) e clippy. Aperti: il punto 10 (cache di `read_submodules`, opzionale) e il menu di un annidato non fidato (grigio solo dopo la lettura del pannello), in roadmap. |
| 6 | 1 | **Punti piccoli di stash, autostash, hook e PR** (voce "Punti aperti di stash, autostash e hook", *Create Pull Request*): *Undo Stash Apply* con un file aggiunto e poi cancellato e con una cartella vuota, il Cestino che rifiuta, l'autostash preso per id e non per messaggio, le due note di *Finish*, il rifiuto di `pre-rebase` su un'altra scheda, `hook.<nome>.event` locale con un comando globale nella domanda di fiducia, *Create Pull Request* aperta con le pull request spente (test `flows_shell_create_pull_request_window_closes_when_pull_requests_are_turned_off`) | `ops/stash.rs`, `ops/branch.rs`, `app/half_done.rs`, `app/hooks.rs`, `trust.rs`, la finestra delle PR | da fare |
| 7 | 2 | **I casi mai provati** (voci "Casi non provati della review 2026-11-25" e "`hook.<evento>.enabled=false` con Git 2.54 e 2.55"): un test per ciascuno, una correzione dove si rompe. Git 2.54 e 2.55 compilati in una cartella di prova; annullare un `submodule update`; un push interrotto dalla rete (un remote che chiude la connessione); `git am` con "No changes"; un `pushurl` diverso dall'URL; un sottomodulo non estratto con la cartella in `.git/modules` prima del push; drop e *Integrate and Replace* su commit che toccano gitlink; hook con LFS e il controllo dei sottomoduli; *Sync URL* dal vivo; il drop del commit radice su una storia grande (misurato) | dove si rompe | da fare |
| 8 | 3 | **Review mirata** del codice cambiato da `78a153f` (fasi della review, questo piano): Matteo la avvia scrivendo `/revisione-completa` con l'ambito "dal 78a153f" (la skill parte solo così, `CLAUDE.md`) | — | da fare |
| 9 | 3 | **Correzioni della review mirata**: il suo piano | — | da fare |
| 10 | 3 | **Chiusura**: la roadmap aggiornata, la riga in `docs/reviews/README.md`, poi la release (`/release`) | `docs/ROADMAP.md` | da fare |

Fuori dal piano, nella roadmap: la passata su Windows (W1–W8, e `contained` con maiuscole diverse,
nomi 8.3 e unità `subst`), macOS a run time, l'antivirus aziendale, gli account veri, la GPU vera,
la finestra unica, il corsivo vero, i menu dei rami troncati, i 3–4 µs per frame dello zoom (M29).

## Decisioni prese

- 26/11/2026: tutti i gruppi (Matteo). La review mirata la avvia Matteo con `/revisione-completa`.
