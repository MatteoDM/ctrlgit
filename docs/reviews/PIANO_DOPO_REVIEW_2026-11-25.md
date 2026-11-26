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
| 1 | 1 | **Conflitti e symlink** (Medio): *Mark Resolved*, il controllo dei marcatori e la lettura dopo lo strumento esterno non seguono un link fuori dal repository e non leggono senza limite (voce "Le azioni sui conflitti leggono i file della working tree seguendo i symlink") | `ops/conflict.rs`, `mergetool.rs`, `contained.rs` | fatta (26/11/2026): un link in conflitto si segna risolto come link senza leggerlo (anche un link a niente, prima tolto con `git rm`), una FIFO è rifiutata; i marcatori si cercano in una lettura a pezzi, una volta sola, con `contained` e fino a 1 GB (oltre git non unisce per righe); lo strumento esterno è rifiutato su un conflitto di link (come `git mergetool`, scelta di Matteo: si sceglie un lato); l'editor dei conflitti e il suo salvataggio leggono al massimo 50 MB; il pulsante *Open in <tool>* dell'editor è spento per un link. Test in `tests/conflict_links.rs`, `test_conflict_ops.rs`, e2e `e2e_a_conflicted_symbolic_link_is_not_opened_in_the_merge_tool`. Restano in roadmap: menu e palette che lo dicono solo dopo il clic (servono i modi in `FileChange`, file della fase 2) e i casi limite UTF-16 e `autocrlf` oltre 1 GB |
| 2 | 1 | **Repository embedded nella lista** (Medio-basso): un gitlink senza `.gitmodules` a un altro commit compare tra le modifiche come in `git status`, e *Stage all* non lo prende senza che sia stato mostrato (voce "Un repository embedded a un altro commit non compare tra le modifiche") | `git/inproc_state.rs`, `repo.rs`, `e2e_tests/changes.rs` | da fare |
| 3 | 1 | ***Push Submodules First* scende di livello**: prima di spingere un sottomodulo controlla i suoi sottomoduli, come `git push --recurse-submodules=on-demand` (voce omonima; test `flows_push_push_submodules_first_checks_the_level_below`) | `ops/submodule_push.rs`, `app/submodule_push.rs` | fatta (26/11/2026): `unpushed_submodules` controlla ogni sottomodulo da spingere contro i suoi sottomoduli fino all'ultimo livello e li elenca prima (`lib/inner` prima di `lib`; il dialogo dice da chi è registrato), `push_submodules` riguarda il livello sotto prima di ogni push e lo spinge per primo. Provato con git 2.56: `on-demand` scende sotto un sottomodulo solo se la sua config lo dice (`only-is-on-demand`), quindi da solo pubblica `lib` senza `inner`; scelta di Matteo: dove il sottomodulo imposta `push.recurseSubmodules`/`submodule.recurse` decide il `git push` lanciato lì, altrimenti CtrlGit scende. Test `push_submodules_first_checks_the_level_below` (+6 core, 1 e2e, 1 unitario) |
| 4 | 1 | **Discard con un repository più in profondità**: Discard e *Discard all* dicono quali repository git ha lasciato, la conferma di *Discard all* li nomina prima (voce omonima; test `discarding_an_untracked_folder_with_a_repository_deeper_inside_says_what_stayed`) | `ops/index.rs`, la conferma in `app/prompt_modal.rs` | fatta (26/11/2026): dopo il `clean` uno `stat` per percorso e, per una cartella rimasta, un `git ls-files --others` nominano i repository tenuti (`PartlyDone`; *Nothing discarded* se non c'era altro; un worktree come tale) in Discard, *Discard All Unstaged* e *Discard all*, anche con `showUntrackedFiles=no`; la conferma li nomina dalla lista come prima (scelta di Matteo: solo nominarli, nessuna lettura all'apertura; `git clean -nd` non li elenca tutti); test in `discard_nested_repositories.rs` e `e2e_discard_all_names_a_repository_the_list_did_not_show`; tre punti rimasti in roadmap (discard di un sottomodulo, repository rotto, stop sui conflitti) |
| 5 | 1 | **Punti piccoli dei sottomoduli** (voci "Punti aperti dei sottomoduli della review 2026-11-25", *Move Submodule*, "Punti minori della contro-revisione del 24/11/2026"): sezione di un nome con `]`, `submodule.<nome>.gitdir`, sezione di un sottomodulo mai clonato, cartelle lasciate da *Move Submodule*, `with_nested_work` e `showUntrackedFiles=no` (test `a_submodule_hiding_untracked_files_hides_them_in_its_nested_submodules_too`), un repository non tracciato contato in `collect_uncommitted`, B20 per i commit su nessun branch e `ignore=dirty` | `ops/submodule.rs`, `git/submodule_url.rs`, `app.rs` (B20) | da fare |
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
