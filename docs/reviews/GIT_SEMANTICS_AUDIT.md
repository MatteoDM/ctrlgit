# Audit di aderenza a Git: cosa fa CtrlGit rispetto a cosa si aspetta un utente professionale

Audit del 2026-10-27, sul commit `cf88e2b` (dopo *fix(diff): stage selected lines in their place*).
Stato delle correzioni aggiornato dopo il commit `140c02e` (punti 1–6), `5acad5a` (punti 8–13,
18, 22), `8da65cc` (punto 7), `e259a38` (punti 14–17 e 19–21), `601a53e` (punto 23) e il
successivo (punti 24–26, le *altre funzioni attese* trasformate in punti). Tutti i punti sono
corretti. Le richieste di interfaccia (diff, editor, cronologia dei file) sono in
`docs/reviews/UX_AUDIT.md`.

Lo scopo è diverso da `CODEBASE_AUDIT_TODO.md`: non cerca bug interni, ma i punti in cui CtrlGit
**fa una cosa diversa da quella che farebbe `git`** o da quella che un utente abituato a Client K,
Client A, Client B, Client C o Client F dà per scontata. In una GUI Git sono questi i bug
che fanno perdere lavoro, perché l'utente si fida del bottone.

Ogni voce contiene:

1. **Dove**: file e righe.
2. **Cosa succede** e **cosa ci si aspetta** (comportamento canonico).
3. **Riproduzione**: per i problemi critici, uno script con `git` reale che mostra lo stesso
   comando che CtrlGit esegue, e il risultato osservato con le funzioni di `ctrlgit-core`.
4. **Correzione proposta** e **test di regressione** da aggiungere.

Legenda dello stato di verifica:

- **Riprodotto**: eseguito con le funzioni di `ctrlgit-core` (o con l'app intera, nei test e2e
  headless) su repository usa-e-getta; l'esito è riportato.
- **Verificato sul codice**: il comportamento segue direttamente dal codice citato, ma non è
  stato eseguito.
- **Dedotto**: stesso meccanismo di un caso riprodotto, non eseguito end-to-end.

---

## Stato delle correzioni

Le regole emerse da questo audit sono raccolte nella skill di progetto
`.claude/skills/git-semantics`, con i test che le proteggono.

| # | Stato | Test di regressione |
|---|---|---|
| 1 | **Corretto** | `e2e_ctrl_z_while_typing_does_not_undo_a_commit`, `e2e_ctrl_z_in_the_conflict_output_keeps_the_merge`, `e2e_ctrl_z_outside_text_fields_still_undoes_the_last_commit` |
| 2 | **Corretto** — Undo/Redo rifiutati durante merge, rebase, cherry-pick, revert e bisect; Undo solo di commit, amend, reset e checkout; commit annullati con `reset --soft`, reset con `reset --keep` (poi `--mixed`); avviso nel messaggio se il commit annullato è già su un remoto | `undo_refuses_during_a_merge_stopped_at_a_conflict`, `undo_refuses_a_merge_a_pull_or_a_rebase`, `undo_refuses_the_first_commit`, `undo_of_a_commit_keeps_the_staging_area`, `undo_of_an_amend_brings_back_the_amended_changes_staged`, `undo_of_a_hard_reset_restores_the_files` (`tests/ops_workflows_e2e.rs`), `undoing_a_pushed_commit_says_it_needs_a_force_push` (`tests/test_push_ops.rs`) |
| 3 | **Corretto** — "Force with Lease" verifica che la punta conosciuta del remoto sia stata contenuta dal branch locale (la punta o il suo reflog, come `--force-if-includes`, ma con qualsiasi versione di git) e passa `--force-with-lease=<ref>:<sha>` esplicito; altrimenti rifiuta dicendo quanti commit cancellerebbe. Un push rifiutato per *non-fast-forward / fetch first* apre il dialogo **Push Rejected** con *Pull* come azione principale e *Force Push…* come secondo passo; un `[remote rejected]` (hook, branch protetto) mostra solo l'errore. Push con `LC_ALL=C` perché il rifiuto sia riconosciuto in ogni lingua | `force_with_lease_refuses_after_a_background_fetch`, `force_with_lease_refuses_when_the_remote_moved_since_the_last_fetch`, `force_with_lease_pushes_a_rewritten_branch_nobody_else_touched` (`tests/test_push_ops.rs`), `only_non_fast_forward_rejections_offer_pull_or_force`, `e2e_a_rejected_push_offers_pull_before_force` |
| 4 | **Corretto** — nuova `ops::discard_unstaged_files` (`git restore --worktree` per i file tracciati, `git clean -fd` per gli altri) usata dal Discard della lista Unstaged; la conferma dice che lo stage resta. `discard_files` (ritorno a `HEAD`) resta per chi lo chiede esplicitamente | `discard_unstaged_keeps_the_staged_part`, `discard_unstaged_works_before_the_first_commit` (`tests/ops_workflows_e2e.rs`), `e2e_discard_from_the_unstaged_list_keeps_what_is_staged` |
| 5 | **Corretto** — il commit modificato e i suoi discendenti fino a HEAD (`rev-list --ancestry-path`) vengono riscritti oggetto per oggetto: stesso tree, stesso autore, messaggio copiato byte per byte (solo quello del commit modificato cambia), parent rimappati, committer aggiornato come in un rebase, firme GPG tolte (firmavano il contenuto vecchio), `mergetag` tenuti. Gli id sono calcolati in processo (SHA-1) e scritti con un solo `git hash-object --stdin-paths`, verificando che git dia gli stessi id; per SHA-256 un `hash-object` per commit. Poi `update-ref` con voce `reword: …` nel reflog. Indice e working tree non vengono toccati (niente più `--autostash`); rifiutato durante un'operazione in corso | `reword_keeps_every_tree_across_an_ours_merge`, `reword_keeps_a_merge_resolved_by_hand_and_the_uncommitted_changes`, `reword_keeps_the_raw_message_of_the_other_commits`, `reword_works_in_a_sha256_repository` (`tests/ops_workflows_e2e.rs`), `a_rewritten_commit_drops_its_signature_and_keeps_merged_tags` (`ops.rs`) |
| 6 | **Corretto** — `git::exec::no_hooks_dir` è `/dev/null` su Unix (non è una cartella, nessuno può metterci hook); altrove una cartella nuova del processo, creata con `create_dir` sotto un nome che non esisteva. Dal punto 7 serve solo quando l'utente sceglie di saltare gli hook | `the_empty_hooks_directory_is_private` (`tests/hooks_dir.rs`, file a sé perché imposta `TMPDIR`) |
| 7 | **Corretto** — scelta dell'utente: gli hook girano come con git. L'override di `core.hooksPath` vale solo con la nuova impostazione `ctrlgit.git.skipHooksWhenReplaying` (default spenta, *Settings → Git & Identity → Skip hooks when replaying commits*), letta da `git::exec::set_skip_hooks_when_replaying`. Quando un hook ferma un rebase, cherry-pick o revert, il pannello dei conflitti offre **Continue without hooks** (`ops::continue_operation_without_hooks`, `-c core.hooksPath=<no_hooks_dir>` solo per quel `--continue`) e la barra di stato lo suggerisce se un Continue fallisce senza conflitti. Verificato con git 2.56 e gli hook stile JIRA: il rebase si ferma su `prepare-commit-msg` (HEAD staccato), il cherry-pick pulito passa, `cherry-pick --continue` esegue `commit-msg`. Il reword non passa da `rebase` (punto 5) e non esegue hook | `replaying_commits_runs_the_hooks_as_git_does_and_can_skip_them` (sostituisce `replaying_commits_does_not_run_commit_hooks`), `e2e_a_rebase_stopped_by_a_hook_continues_without_hooks`, `the_empty_hooks_directory_is_private` (ora con l'impostazione accesa) |
| 8 | **Corretto** — un solo `ops::PullMode` (impostazione `ctrlgit.pull.mode`, default *As configured in Git*) usato da toolbar, menu del branch, *Repository → Pull* e dal dialogo *Push Rejected*. `pull_args` non passa `--rebase`/`--no-rebase` quando git ha `pull.rebase`, `pull.ff` o `branch.<name>.rebase`; senza configurazione passa `--no-rebase` (il default di git, senza l'errore di git ≥ 2.33 sui branch divergenti); la modalità *Rebase* diventa `--rebase=merges` se git è configurato così. Le etichette dicono cosa fa il pull ("Pull", "Pull (merge)", "Pull (rebase)", "Pull (fast-forward only)"). `ctrlgit.pull.rebase` non è più letto | `pull_follows_the_git_configuration_unless_a_mode_is_chosen` (`tests/pull_config.rs`, file a sé perché isola la configurazione globale), `e2e_fetch_button_arrow_chooses_the_default_operation` |
| 9 | **Corretto** — il commit porta con sé `JobFollowUp::Commit` con summary e descrizione; se git lo rifiuta il messaggio torna nel box (in coda a quello che è stato scritto nel frattempo, se c'è) | `e2e_a_refused_commit_keeps_its_message` |
| 10 | **Corretto** — spuntare *Amend* riempie il box vuoto con il messaggio di `HEAD` (summary e descrizione); toglierla lo svuota se non è stato modificato; un avviso dice se il commit è già su un remoto. Dopo un amend riuscito la casella si toglie | `e2e_amend_starts_from_the_last_message_and_warns_when_pushed` |
| 11 | **Corretto** — niente più `submodule update --init --recursive` dopo ogni checkout. Nuova impostazione `ctrlgit.submodules.updateAfterCheckout` (default spenta: con `submodule.recurse=true` è git stesso ad aggiornarli durante il checkout); accesa esegue `ops::update_submodules_after_checkout` (`git submodule update`, senza `--init`) come job in coda, con l'esito nella barra di stato. Vale anche per il branch appena creato. `ctrlgit.submodules.updateOnCheckout` non è più letto | `clone_and_selected_submodule_updates_use_local_repositories` (un submodule deinizializzato non viene riclonato), `older_config_files_get_the_readable_default_zoom` (default spento) |
| 12 | **Corretto** — `ops::checkout` restituisce la riga di stato. Un nome è remoto solo se esiste `refs/remotes/<nome>` (e non un branch locale omonimo); il branch locale viene portato avanti solo se segue proprio quel remoto e non ha commit propri; altrimenti resta dov'è e il messaggio dice che è divergente (*N ahead, M behind*) o quale remoto segue | `checkout_of_a_remote_branch_says_when_the_local_one_has_diverged`, `checkout_of_a_remote_branch_fast_forwards_only_the_branch_tracking_it` (`tests/ops_workflows_e2e.rs`) |
| 13 | **Corretto** — `oldest_first` ordina i due commit per posizione nel grafo: base il più vecchio | `two_compared_commits_go_from_the_older_to_the_newer` (`graph/canvas.rs`) |
| 18 | **Corretto** — `--fixed-strings` nella ricerca della barra (messaggio e autore), nel filtro per autore e in `ops::search_commits` | `searching_commits_matches_the_text_not_a_pattern` (`tests/test_repo.rs`) |
| 22 | **Corretto** — il manuale dice doppio click sui badge in entrambi i punti | — |
| 14 | **Corretto** — ogni git avviato da CtrlGit (`git_exec_raw` e il clone con avanzamento) passa da `git::exec::english_messages`: `LC_MESSAGES=C`, `LANGUAGE` tolta, un `LC_ALL` spostato in `LANG` (così `LC_MESSAGES` vale ancora e il resto della locale, set di caratteri di nomi e hook compresi, resta quello dell'utente). Come fa Client K. Il `LC_ALL=C` del solo push non serve più. Non riproducibile su questa macchina (nessuna locale italiana installata): il test verifica l'ambiente che git e i suoi figli ricevono | `git_speaks_english_to_ctrlgit_in_an_italian_session` (`tests/git_messages_locale.rs`, file a sé perché imposta la locale del processo), `git_messages_are_english_and_the_rest_of_the_locale_stays` (`git/exec.rs`) |
| 15 | **Corretto** — `ops::revert_with_mainline` / `ops::cherry_pick_with_mainline` passano `-m <n>`; senza parent un merge è rifiutato con una frase (non più l'errore di git). Nella UI, se la selezione contiene merge (`ops::merge_commits_among`), *Revert…* e *Cherry-Pick…* aprono **Revert/Cherry-Pick Merge Commit** (`PromptModal::ReplayMerge`): scelta del parent (default 1, *the branch it was merged into*) con commit e branch di ciascuno. *Revert* di commit normali non ha più i puntini (parte subito); *Cherry-Pick…* li tiene (apre l'editor). `--no-commit` non aggiunto | `a_merge_commit_is_reverted_or_cherry_picked_against_the_chosen_parent` (`tests/ops_workflows_e2e.rs`), `e2e_reverting_a_merge_asks_which_parent_to_keep` |
| 16 | **Corretto** — `--cleanup=whitespace` per commit, amend, reword di HEAD, reword del rebase interattivo e merge commit; al *Continue* con un messaggio scritto nel pannello: rebase con `-c commit.cleanup=scissors` (git passa dall'editor e aggiunge il suo template sotto la riga `>8`), cherry-pick e revert con `git commit --no-edit --cleanup=whitespace` seguito da `--continue` se restano commit, perché `cherry-pick --continue` passa sempre `--cleanup=strip` a `git commit` (verificato con `GIT_TRACE`, git 2.56). Il messaggio mostrato toglie solo il blocco `# Conflicts:` in coda (`ops::without_conflicts_comment`, con `core.commentString`/`core.commentChar`, letto in processo) | `lines_starting_with_hash_stay_in_the_messages_written_in_the_app` (`tests/test_conflict_ops.rs`), `messages_typed_in_the_app_keep_their_lines_starting_with_hash` (con `commit.cleanup=strip`), `only_the_conflicts_block_git_appends_is_cut_from_the_message` (`ops.rs`) |
| 17 | **Corretto** — un marker è una riga che inizia in colonna 0 con esattamente `conflict-marker-size` (default 7) `<` o `>` seguiti da spazio o fine riga, come li legge `git diff --check` (`mergetool::has_conflict_markers_of_size`, usato anche dopo il merge tool); `=======` e `|||||||` da soli non bastano. La dimensione viene letta con un solo `git check-attr --stdin` e solo per i file con righe sospette. *Mark resolved* / *Mark all resolved* su un file con marker apre **Conflict Markers Remain** con *Mark resolved anyway* (`ops::mark_conflicts_resolved_with_markers`, come `git add`) | `a_heading_underline_or_an_indented_marker_is_not_a_conflict`, `leftover_markers_block_mark_resolved_until_confirmed`, `markers_follow_the_conflict_marker_size_attribute` (`tests/test_conflict_ops.rs`), `markers_are_read_as_git_diff_check_reads_them` (`mergetool.rs`), `e2e_files_with_leftover_markers_are_marked_resolved_only_when_confirmed` |
| 19 | **Corretto** — nuova `ops::push_remote` (quella del push senza upstream: `branch.<name>.pushRemote`, `remote.pushDefault`, `branch.<name>.remote`, `origin`, l'unico remoto) e `ops::tag_remote`; `push_tag` la usa e restituisce il remoto, `delete_remote_tag` la usa con remoto vuoto, il dialogo di cancellazione lo nomina, `delete_remote_branch` non ripiega più su `origin`. Con più remoti, nessuno `origin` e nessuna configurazione, l'errore chiede di impostare `remote.pushDefault` invece di indovinare. Le voci di menu non dicono più *origin* | `tags_go_to_the_remote_the_branch_pushes_to` (`tests/ops_workflows_e2e.rs`) |
| 20 | **Corretto** — `file_diff_cli_bytes` propaga l'errore (per un file non tracciato, quello di `--no-index` se anche il ripiego è vuoto); il pannello del diff mostra *Git could not show the changes of this file.* con il messaggio di git (`CtrlGitApp::diff_error`). L'errore nascondeva un caso: il diff rispetto a `HEAD` su un branch senza commit (`git diff HEAD` dà *bad revision*) era vuoto; ora è rispetto all'albero vuoto, e il lettore integrato lo lascia a git | `a_diff_git_cannot_give_is_an_error_not_an_empty_diff` (`tests/ops_workflows_e2e.rs`), `e2e_a_diff_git_cannot_give_is_shown_as_an_error` |
| 21 | **Corretto** — `ops::patch_path` scrive le intestazioni `---`/`+++` tra virgolette in stile C (`\t`, `\n`, `\"`, `\\`, ottale per gli altri caratteri di controllo) quando servono, come git | `lines_of_a_file_with_a_tab_in_its_name_are_staged` (solo Unix: Windows non ammette tabulazioni nei nomi; prova anche `\` e `"`), `paths_git_would_quote_are_quoted_in_patch_headers` (`ops.rs`) |
| 24 | **Corretto** — `RebaseAction::Fixup` (`fixup <hash>`) ed `RebaseAction::Edit` (`edit <hash>`), `PlanStep::exec` (una riga `exec <comando>` dopo il commit, anche dopo un reword: prima l'`exec` che cambia il messaggio, poi quello dell'utente). Fixup e squash non sono permessi sul commit più vecchio tenuto (`RebaseAction::melds`); un comando su più righe è rifiutato. `run_interactive_rebase` restituisce `RebaseOutcome`: `edit` ferma `git rebase -i` con esito 0, il rebase resta in corso e la barra di stato dice *Stopped at abc1234 to edit it* invece di *completed*; i file dei messaggi restano per gli `exec` che mancano. Un `exec` che fallisce ferma il rebase con un messaggio che non parla di conflitti. Editor: tasti `E`, `F`, `X` (*+ exec*) | `interactive_rebase_fixes_up_stops_to_edit_and_runs_commands` (`tests/ops_workflows_e2e.rs`), `fixup_edit_and_a_command_are_chosen_with_the_keyboard` (`rebase_editor.rs`), `e2e_rebase_editor_stops_at_a_commit_to_edit` |
| 25 | **Corretto** — `ops::push_to` (`git push [--set-upstream] <remote> refs/heads/<branch>:refs/heads/<target>`, nome validato con `check-ref-format --branch`) e `ops::pull_from` (`pull_args` del `PullMode` scelto + `<remote> <branch>`; l'upstream non cambia). Dialoghi **Push To…** (menu *Repository* e clic destro su Push) e **Pull From…** (menu *Repository*), con il remoto da una lista e il branch scritto o scelto tra quelli noti del remoto | `a_branch_whose_upstream_has_another_name_is_pushed_where_the_user_says`, `pull_from_brings_the_branch_the_user_picks` (`tests/test_push_ops.rs`) |
| 26 | **Corretto** — CtrlGit non passa `push.default`: lascia decidere git. Quando `git push` rifiuta con *The upstream branch of your current branch does not match the name of your current branch* (`ops::is_upstream_name_mismatch`, messaggi in inglese dal punto 14) si apre **Where to Push?**: *Push to the upstream, origin/main* (`git push origin HEAD:main`, l'upstream resta) o *Push to origin/feature and make it the upstream*. Con `push.default` `upstream`, `current` o `matching` git non rifiuta e il dialogo non compare | `a_branch_whose_upstream_has_another_name_is_pushed_where_the_user_says` (`tests/test_push_ops.rs`), `e2e_a_push_git_refuses_for_the_upstream_name_asks_where_to_push` |
| 23 | **Corretto** — askpass completo (`ctrlgit_core::askpass`). L'eseguibile di CtrlGit è `GIT_ASKPASS` e `SSH_ASKPASS` (con `SSH_ASKPASS_REQUIRE=force`) per i comandi avviati dall'utente: avviato da git o ssh con `CTRLGIT_ASKPASS_SOCKET`, `main` esegue `askpass::run_as_askpass` invece della finestra e passa la domanda alla finestra che ha avviato git. Socket privato: su Unix un socket in una cartella nuova `0700` sotto `XDG_RUNTIME_DIR` (o la cartella temporanea), rimossa alla chiusura; su Windows una porta TCP di loopback. In entrambi i casi un token casuale di 256 bit, confrontato in tempo costante. Dialogo (`askpass_dialog.rs`) per utente e password HTTPS, passphrase SSH e chiave di un host sconosciuto (impronta da verificare, *Trust and Connect*; Esc risponde `no`, altrimenti ssh ripeterebbe la domanda), conferme `SSH_ASKPASS_PROMPT=confirm`; i messaggi `none` (tocca la chiave) vanno nella barra di stato. Niente nel log: né domande né risposte nel log dei comandi o di debug, campo mascherato, risposte sovrascritte una volta inviate, cronologia di annullamento di egui tolta alla chiusura. Il fetch in background e la lettura dei tag remoti passano da `git_exec_without_prompts` (`GIT_ASKPASS` vuoto, `SSH_ASKPASS_REQUIRE=never`, `GCM_INTERACTIVE=never`, e su Unix `setsid` perché ssh non raggiunga il terminale da cui CtrlGit è partita); così anche ogni git avviato dal thread della UI, che aspetterebbe sé stesso | `an_https_remote_asks_the_user_name_and_password_in_ctrlgit`, `the_background_fetch_and_the_answering_thread_never_ask`, `ssh_asks_the_passphrase_of_a_key_in_ctrlgit` (solo Unix), `only_the_holder_of_the_token_is_answered` (`apps/ctrlgit/tests/askpass.rs`, con il vero eseguibile), `questions_are_read_from_what_git_and_ssh_ask`, `a_declined_ssh_question_is_answered_no_and_a_declined_confirmation_fails` (`askpass.rs`), `e2e_git_and_ssh_questions_are_answered_in_a_dialog` |
| 27 | **Corretto** — CtrlGit è anche l'ultimo `credential.helper` di ogni git che avvia (`GIT_CONFIG_COUNT`/`GIT_CONFIG_KEY_n`/`GIT_CONFIG_VALUE_n`, dopo le voci già presenti; ereditato dai cloni dei submodule, che conservano `GIT_CONFIG_*`). Avviato con `--git-credential <azione>`, `main` esegue `askpass::run_as_credential_helper`, che passa lo scambio alla finestra (`credential_cache::CredentialCache`, solo in memoria): `get` restituisce utente e password salvati per protocollo, host, path (con `useHttpPath`) e utente, come `credential_match` di git; `store` (credenziale accettata dal remoto) li ricorda; `erase` (rifiutata) li dimentica, solo se la password è quella rifiutata. Con `ctrlgit.git.saveCredentials` anche nel portachiavi del sistema (`SystemKeychain`), letto quando la memoria non ha la risposta; un portachiavi irraggiungibile lascia la sola memoria per la sessione. Gli helper dell'utente vengono prima e continuano a rispondere. Gli scambi sono serviti dai thread del server senza dialogo, con un token che permette solo questo (`CTRLGIT_CREDENTIAL_TOKEN`): anche il fetch in background e il thread della UI usano le credenziali della sessione, senza poter chiedere nulla | `a_credential_the_remote_accepted_is_not_asked_again_until_it_is_refused`, `submodules_on_the_same_host_ask_the_password_once` (`apps/ctrlgit/tests/askpass.rs`, con `git http-backend` dietro autenticazione Basic: 4 repository, una domanda), `a_stored_credential_answers_the_same_host_until_it_is_refused`, `a_saved_credential_answers_after_a_restart_until_it_is_refused`, `forgetting_removes_every_saved_entry`, `an_unreachable_keychain_leaves_the_session_memory` e vicini (`credential_cache.rs`, con un portachiavi finto), `a_credential_saved_in_the_system_keychain_is_not_asked_after_a_restart` (ignorato in CI: col portachiavi vero), `e2e_saving_credentials_in_the_keychain_can_be_turned_off` |
| 28 | **Corretto** — **Add Worktree** chiede il riferimento da cui fare checkout (branch locale o remoto, tag, commit; *Pick…* li elenca), il branch da creare (`-b`, vuoto = il riferimento stesso: un branch locale è usato com'è, il resto resta detached) e la cartella, che vuota vale `<cartella superiore>/<repo>.worktrees/<branch con / → ->` (`ops::default_worktree_path`, da `ctrlgit.worktrees.folder`), come Client K. Un branch remoto propone un branch locale con lo stesso nome (tracking per `branch.autoSetupMerge`). Un branch già aperto in un worktree o un nome già preso sono segnalati prima di git. *Initialize and update submodules (recursive)*, attivo se il repository ne ha, esegue `git submodule update --init --recursive` nel nuovo worktree (`ops::worktree_update_submodules`); l'esito è riportato. Anche dal menu di un branch locale o remoto: *Create Worktree...* | `a_worktree_checks_out_a_branch_a_new_branch_or_a_detached_tag`, `a_new_branch_from_a_remote_branch_tracks_it` (`tests/test_worktree_ops.rs`), `the_submodules_of_a_new_worktree_are_cloned` (`tests/worktree_submodules.rs`), `a_new_worktree_goes_next_to_the_repository_by_default` (`ops.rs`), test del form (`modals/add_worktree.rs`), `e2e_a_worktree_is_added_next_to_the_repository_from_a_branch` |
| 30 | **Corretto** — `ai::prepare_conflicts` decide un solo destinatario e costruisce il testo prima della conferma; le CLI girano senza strumenti, su stdin, in una cartella vuota | `the_recipient_is_the_one_named_and_never_another_vendor`, `every_cli_is_started_with_no_tools_and_without_the_prompt_on_its_command_line`, `a_second_request_keeps_the_answers_of_the_first` |

Per i punti 1–7, 9, 14, 16, 17, 18, 20 e 21 il test di regressione è stato verificato due
volte: fallisce con il comportamento vecchio (per 14, 16, 17, 20 e 21 rimettendo la riga vecchia
nel codice nuovo), passa con quello nuovo. Per 8, 10, 11, 12, 13, 15 e 19 il test esercita
un'API o un comportamento che prima non esisteva (`PullMode`, il messaggio di `checkout`, il
precompilato dell'amend, `update_submodules_after_checkout`, `oldest_first`,
`revert_with_mainline`, il remoto restituito da `push_tag`), quindi con il codice vecchio non
compila o fallisce per costruzione; non è stato rieseguito su quel codice. Per il 23 il test
fallisce (o, per il thread della UI, si blocca nell'attesa che la regola evita) rimettendo i prompt
nel fetch in background, lasciando chiedere il thread della UI o togliendo il mascheramento del
campo; provato anche a mano, nella finestra vera, contro un remoto HTTP con password.

---

## Indice

| # | Gravità | Problema | Stato |
|---|---|---|---|
| [1](#1-ctrlz-in-un-campo-di-testo-annulla-lultimo-commit) | Critico | Ctrl+Z in un campo di testo annulla l'ultimo commit | Riprodotto (e2e UI) → **Corretto** |
| [2](#2-undo-durante-unoperazione-in-corso-o-dopo-un-pull) | Critico | Undo durante un merge/rebase in conflitto, o dopo un pull | Riprodotto → **Corretto** |
| [3](#3-force-with-lease-safe-non-protegge-e-il-rifiuto-del-push-propone-il-force) | Critico | "Force with Lease (Safe)" non protegge; il rifiuto propone il force | Riprodotto → **Corretto** |
| [4](#4-discard-dalla-lista-unstaged-cancella-anche-lo-staged) | Critico | Discard dalla lista Unstaged cancella anche lo staged | Riprodotto → **Corretto** |
| [5](#5-reword-di-un-commit-vecchio-può-cambiare-il-contenuto-della-storia) | Critico | Reword di un commit vecchio cambia il contenuto | Riprodotto → **Corretto** |
| [6](#6-sicurezza-cartella-hook-vuota-condivisa-in-tmp) | Critico (sicurezza) | Cartella hook "vuota" condivisa in `/tmp` | Riprodotto → **Corretto** |
| [7](#7-hook-disattivati-su-rebase-cherry-pick-e-revert) | Alto | Hook disattivati su rebase, cherry-pick e revert | Verificato sul codice → **Corretto** |
| [8](#8-pull-tre-punti-di-ingresso-tre-comportamenti) | Alto | Pull: tre punti di ingresso, tre comportamenti | Verificato sul codice → **Corretto** |
| [9](#9-il-messaggio-di-commit-si-perde-se-il-commit-fallisce) | Alto | Messaggio di commit perso se il commit fallisce | Verificato sul codice → **Corretto** |
| [10](#10-amend-non-precompila-il-messaggio-e-non-avvisa-se-pubblicato) | Alto | Amend non precompila il messaggio e non avvisa | Verificato sul codice → **Corretto** |
| [11](#11-submodule-update---init-dopo-ogni-checkout) | Alto | `submodule update --init` dopo ogni checkout | Verificato sul codice → **Corretto** |
| [12](#12-checkout-di-un-branch-remoto-con-il-locale-divergente-riporta-successo) | Alto | Checkout di un remoto con locale divergente riporta successo | Riprodotto → **Corretto** |
| [13](#13-compare-these-two-commits-ha-una-direzione-casuale) | Medio | "Compare these two commits" con direzione casuale | Verificato sul codice → **Corretto** |
| [14](#14-errori-git-riconosciuti-dal-testo-inglese) | Medio | Errori riconosciuti dal testo inglese | Verificato sul codice → **Corretto** |
| [15](#15-revert-e-cherry-pick-di-un-merge-commit) | Medio | Revert/cherry-pick offerti sui merge commit | Verificato sul codice → **Corretto** |
| [16](#16-righe-che-iniziano-con--tolte-dai-messaggi) | Medio | Righe che iniziano con `#` tolte dai messaggi | Riprodotto (git) → **Corretto** |
| [17](#17-controllo-dei-marker-di-conflitto-troppo-largo) | Medio | Controllo dei marker di conflitto troppo largo | Verificato sul codice → **Corretto** |
| [18](#18-ricerca-commit-con-regex-invece-che-testo) | Basso | Ricerca commit con regex invece che testo | Riprodotto (git) → **Corretto** |
| [19](#19-push-e-cancellazione-di-tag-sempre-su-origin) | Basso | Push dei tag sempre su `origin` | Verificato sul codice → **Corretto** |
| [20](#20-errori-di-git-diff-mostrati-come-diff-vuoto) | Basso | Errori di `git diff` mostrati come diff vuoto | Verificato sul codice → **Corretto** |
| [21](#21-stage-di-righe-su-path-che-git-quota) | Basso | Stage di righe su path che git mette tra virgolette | Riprodotto → **Corretto** |
| [22](#22-manuale-contraddittorio-sul-click-dei-badge) | Basso | Manuale contraddittorio sul click dei badge | Verificato → **Corretto** |
| [23](#23-lacuna-nessun-git_askpass) | Lacuna | Nessun `GIT_ASKPASS` | Verificato sul codice → **Corretto** |
| [24](#24-lacuna-rebase-interattivo-senza-fixup-edit-ed-exec) | Lacuna | Rebase interattivo senza `fixup`, `edit` ed `exec` | Verificato sul codice → **Corretto** |
| [25](#25-lacuna-pull-e-push-senza-scelta-del-remoto-e-del-branch) | Lacuna | Pull e push senza scelta del remoto e del branch | Verificato sul codice → **Corretto** |
| [26](#26-push-con-un-upstream-di-nome-diverso) | Basso | Push con un upstream di nome diverso fallisce | Riprodotto (git) → **Corretto** |
| [27](#27-credenziali-chieste-per-ogni-submodule) | Alto | Credenziali chieste per ogni submodule e ogni comando | Riprodotto → **Corretto** |
| [28](#28-add-worktree-senza-riferimento-cartella-di-default-e-submodule) | Medio | *Add Worktree* senza riferimento, cartella di default e submodule | Verificato sul codice → **Corretto** |

Ordine di intervento consigliato: 1 → 2 → 4 → 3 → 6 → 5, poi 9, 8, 7, 12, 10, 11 e il resto.
Fatti: 1–28.
I primi quattro sono quelli in cui un'azione normale dell'utente perde lavoro senza che se ne
accorga.

---

## Critici

### 1. Ctrl+Z in un campo di testo annulla l'ultimo commit

**Dove**: `crates/ctrlgit-ui/src/app.rs:4205-4213`

```rust
let redo_keys = ui.input(|i| {
    (i.modifiers.command || i.modifiers.ctrl)
        && ((i.modifiers.shift && i.key_pressed(egui::Key::Z)) || i.key_pressed(egui::Key::Y))
});
if redo_keys {
    self.run_redo();
} else if ui.input(|i| (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::Z)) {
    self.run_undo();
}
```

**Cosa succede**: la scorciatoia è globale e non controlla se un campo di testo ha il focus. Lo
stesso blocco, due righe sotto (riga 4222, `Alt+Z`), usa invece
`!ui.ctx().egui_wants_keyboard_input()`. Chi scrive il messaggio di commit e preme Ctrl+Z per
correggere un errore di battitura esegue `git reset --mixed HEAD@{1}`: l'ultimo commit viene
annullato e tutto quello che era in stage torna unstaged. Lo stesso vale per Ctrl+Y / Ctrl+Shift+Z
(Redo).

Nell'editor dei conflitti l'output è un editor di testo dove Ctrl+Z è l'annullamento della
modifica al testo (c'è un test apposta in `inspector/conflict_merge.rs:2567`). Lì il tasto attiva
**anche** l'Undo git, che durante un merge produce il disastro descritto al punto 2. *(Dedotto:
stesso meccanismo, non riprodotto end-to-end.)*

**Cosa ci si aspetta**: in ogni applicazione desktop Ctrl+Z dentro un campo di testo annulla la
modifica al testo e basta. Un undo che riscrive la storia non dovrebbe mai partire da un tasto
premuto in un campo di testo.

**Riproduzione** (riprodotto con un test e2e headless sull'app intera):

```rust
let head = git_stdout(&repo, &["rev-parse", "HEAD"]);
d.click_label("Changes");
d.click_label("Summary (Ctrl+Enter to commit)");
d.type_text("Fix typo");
d.key(Key::Z, Modifiers::COMMAND);
// ... attesa dei job ...
assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]), head); // FALLISCE: HEAD si è spostato
```

**Correzione proposta**:

```rust
let typing = ui.ctx().egui_wants_keyboard_input();
if !typing && redo_keys {
    self.run_redo();
} else if !typing && ui.input(|i| (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::Z)) {
    self.run_undo();
}
```

Valutare anche di non legare affatto l'Undo git a Ctrl+Z quando è aperto l'editor dei conflitti
o è in corso un'operazione (vedi punto 2), e di mostrare nella barra di stato cosa è stato
annullato con un link a Redo.

**Test di regressione**: il test e2e qui sopra (messaggio di commit) e uno uguale con il focus
nell'output dell'editor dei conflitti, che verifica anche che `MERGE_HEAD` esista ancora.

---

### 2. Undo durante un'operazione in corso, o dopo un pull

**Dove**: `crates/ctrlgit-core/src/ops.rs:2367-2381` (`undo`), `2389-2401` (`redo`)

```rust
} else {
    git_exec_env(root, &["reset", "--mixed", "HEAD@{1}"], &[("GIT_REFLOG_ACTION", UNDO_RESET)])?;
    Ok("Undid commit / reset to previous HEAD".to_string())
}
```

**Cosa succede**: tutto quello che non è un checkout viene annullato con
`reset --mixed HEAD@{1}`, qualunque sia l'ultima voce del reflog:

- **Durante un merge, rebase, cherry-pick o revert fermo sui conflitti**: l'ultima voce del
  reflog è il commit precedente all'operazione. Il reset cancella `MERGE_HEAD` (o lo stato del
  sequencer), butta via le risoluzioni già in stage, e porta il branch indietro di un commit.
- **Dopo un pull con merge**: HEAD torna al commit locale, ma i file portati dal remoto restano
  nel working tree come modifiche locali. Un commit successivo li ripubblica come lavoro proprio,
  appiattendo il merge.
- **Dopo un commit**: `--mixed` toglie dallo stage *tutto*, compresi i file che l'utente aveva
  messo in stage dopo quel commit. Gli strumenti di riferimento usano `--soft`.
- **Dopo operazioni fatte fuori da CtrlGit** (un `git pull` o un `git rebase` da terminale):
  l'Undo le annulla comunque, senza sapere cosa fossero.
- **Commit già pubblicato**: nessun avviso.

**Cosa ci si aspetta**: Client A e Client F annullano solo le azioni che hanno eseguito
loro e che sanno invertire (commit → `reset --soft HEAD~1`, checkout → checkout precedente), e
disabilitano l'Undo durante un'operazione in corso.

**Riproduzione**:

```bash
git init -q r && cd r
echo base > c.txt; echo base > ok.txt; git add .; git commit -qm base
git checkout -qb in
echo incoming > c.txt; echo "incoming ok" > ok.txt; git commit -qam in
git checkout -q main
echo current > c.txt; git commit -qam cur
git merge in                       # si ferma sul conflitto
echo "resolved by hand" > c.txt; git add c.txt
# Undo di CtrlGit:
git reset --mixed 'HEAD@{1}'
git log -1 --format=%s             # base     (il commit "cur" non è più sul branch)
test -f .git/MERGE_HEAD || echo "merge perso"
git status --porcelain             # " M c.txt" " M ok.txt"
```

Esito con `ctrlgit_core::ops::undo`: `Ok("Undid commit / reset to previous HEAD")`, `HEAD=base`,
`MERGE_HEAD` assente, status ` M c.txt  M ok.txt`.

Dopo un pull con merge (`git pull --no-rebase` con un commit del collega che aggiunge
`theirs.txt`), `undo` porta HEAD a `mine` e lascia `?? theirs.txt` nel working tree.

**Correzione proposta**:

```rust
pub fn undo(root: &str) -> AppResult<String> {
    if crate::git::gitdir::detect_operation(Path::new(root)).is_some() {
        return Err(AppError::GitError(
            "Finish or abort the operation in progress before undoing.".into(),
        ));
    }
    let last = last_head_action(root);
    if was_undo(&last) { /* come oggi */ }
    if let Some((from, to)) = parse_checkout_entry(&last) {
        reverse_checkout(root, from, to, UNDO_TAG)?;
        return Ok("Undid branch checkout".into());
    }
    // Solo le voci che si sanno invertire senza effetti collaterali.
    // ("commit (initial):" non ha HEAD@{1}: andrebbe annullato con `git update-ref -d HEAD`.)
    let undoable = last.starts_with("commit:")
        || last.starts_with("commit (amend):")
        || last.starts_with(REDO_RESET);
    if !undoable {
        return Err(AppError::GitError(format!("Cannot undo \"{last}\" safely.")));
    }
    // --soft: le modifiche del commit tornano in stage, il resto dello stage resta com'è.
    git_exec_env(root, &["reset", "--soft", "HEAD@{1}"], &[("GIT_REFLOG_ACTION", UNDO_RESET)])?;
    Ok("Undid the last commit".into())
}
```

Lato UI: disabilitare il bottone Undo (e Ctrl+Z) quando c'è un'operazione in corso, mostrare nel
tooltip *cosa* verrà annullato (la voce del reflog), e chiedere conferma se il commit da annullare
è già su un branch remoto (`git branch -r --contains HEAD`).

**Test di regressione** (`ctrlgit-core`):

- `undo` durante un merge in conflitto restituisce errore e lascia `MERGE_HEAD` e lo stage
  intatti.
- `undo` dopo un `pull` con merge restituisce errore.
- `undo` dopo un commit con altri file in stage lascia quei file in stage.

---

### 3. "Force with Lease (Safe)" non protegge, e il rifiuto del push propone il force

**Dove**:
- `crates/ctrlgit-core/src/ops.rs:40-48` (`push`, `--force-with-lease` senza argomenti)
- `crates/ctrlgit-core/src/ops.rs:19-26` (`fetch_in_background`, ogni 5 minuti di default)
- `crates/ctrlgit-ui/src/app.rs:4026-4036` (rifiuto del push → finestra di force push)
- `crates/ctrlgit-ui/src/app.rs:7628` (`is_push_rejection`)

**Cosa succede**: `--force-with-lease` senza argomenti confronta il remoto con
`refs/remotes/origin/<branch>`. Il fetch automatico in background aggiorna quel riferimento ogni
5 minuti, quindi al momento del force push il "lease" corrisponde quasi sempre al remoto attuale,
anche se l'utente non ha mai visto i commit dei colleghi. Il risultato è identico a `--force`.
È il caso esatto per cui git ha introdotto `--force-if-includes` (git 2.30).

In più, quando il push normale viene rifiutato perché il remoto ha lavoro nuovo (*fetch first*,
*non-fast-forward*), CtrlGit apre subito la finestra "Force Push Confirmation Required", con il
bottone "Force with Lease (Safe)" in evidenza. Il caso più comune (un collega ha pushato) andrebbe
risolto con un pull, non con un force. `is_push_rejection` riconosce anche *rejected* in senso
lato, quindi la finestra compare anche per un branch protetto o un hook `pre-receive` che rifiuta.

**Cosa ci si aspetta**: Client A e Client B, a un push rifiutato, propongono prima *Pull* (o *Pull
and Push*) e solo come scelta esplicita il force. Un "force with lease" presentato come sicuro
deve rifiutare se il remoto contiene commit che l'utente non ha integrato.

**Riproduzione**:

```bash
git init -q --bare up.git
git clone -q up.git me;   cd me
echo 0 > f.txt; git add .; git commit -qm base; git push -q -u origin main; cd ..
git clone -q up.git other; cd other
echo important > colleague.txt; git add .; git commit -qm "colleague work"; git push -q; cd ..
cd me
echo amended > f.txt; git commit -qa --amend --no-edit   # storia riscritta in locale
git fetch --all --prune --no-write-fetch-head --quiet     # il fetch in background di CtrlGit
git push                                                  # rifiutato → CtrlGit propone il force
git push --force-with-lease                               # PASSA
git -C ../up.git log --format=%s main                     # "base": il commit del collega è sparito
```

Esito con `ctrlgit_core::ops::push(root, Some("forceWithLease"))` dopo `fetch_in_background`:
`Ok(())`, log del remoto `base` (il commit "colleague work" è stato sovrascritto).

**Correzione proposta**:

1. Nel push forzato "sicuro" aggiungere `--force-if-includes` (con un controllo della versione
   di git ≥ 2.30; altrimenti un lease esplicito):

   ```rust
   Some("forceWithLease") | Some("--force-with-lease") => {
       force_args.push("--force-with-lease");
       force_args.push("--force-if-includes");
   }
   ```

   Con git più vecchi: registrare lo SHA di `origin/<branch>` al momento dell'ultima
   sincronizzazione fatta dall'utente (pull, push, fetch manuale) e passare
   `--force-with-lease=refs/heads/<branch>:<sha>`.

2. Al rifiuto del push distinguere i casi:
   - *non-fast-forward / fetch first*: proporre **Pull** (con la modalità configurata) e poi
     push; il force solo come secondo bottone, non in evidenza, con il testo che dice quanti
     commit del remoto verranno cancellati (`git rev-list --count HEAD..@{u}` dopo un fetch).
   - *remote rejected* (hook, branch protetto): mostrare il messaggio del server e basta.

**Test di regressione** (`ctrlgit-core`): lo scenario qui sopra, con
`push(root, Some("forceWithLease"))` che deve restituire errore e lasciare il commit del collega
sul remoto.

---

### 4. Discard dalla lista Unstaged cancella anche lo staged

**Dove**:
- `crates/ctrlgit-core/src/ops.rs:1488-1491` (`discard_files`)
- chiamato da `crates/ctrlgit-ui/src/inspector/mod.rs:921, 1092, 1105, 1158` e
  `inspector/file_tree.rs:665, 674, 747` (la ✕ sulla riga, il menu "Discard Changes...", il
  bottone "Discard (N)")

```rust
if has_head {
    let restore = ["restore", "--source=HEAD", "--staged", "--worktree"];
    run_or_one_by_one(root, &restore, &tracked)?;
}
```

**Cosa succede**: un file con una parte in stage e una no compare in entrambe le liste. Il
discard dalla lista *Unstaged* esegue `restore --source=HEAD --staged --worktree`, che riporta
indice e working tree a `HEAD`: viene buttata via anche la parte già in stage, che spesso è il
risultato di uno stage riga per riga fatto con cura.

**Cosa ci si aspetta**: in Client K, Client A, Client B e Client C, *Discard* nella sezione
unstaged equivale a `git restore -- <path>` (working tree ripristinato **dall'indice**). Lo stage
resta com'è.

**Riproduzione**:

```bash
git init -q r && cd r
echo one > f.txt; git add .; git commit -qm base
printf 'one\nstaged\n' > f.txt; git add f.txt
printf 'one\nstaged\nunstaged\n' > f.txt
git restore --source=HEAD --staged --worktree -- f.txt     # cosa esegue CtrlGit
cat f.txt; git show :f.txt                                 # "one" e "one": la riga in stage è persa
```

Esito con `ctrlgit_core::ops::discard_files`: file `"one\n"`, indice `"one\n"`.

**Correzione proposta**: separare le due operazioni.

```rust
/// Discard dalla lista Unstaged: il working tree torna come l'indice; lo stage non cambia.
pub fn discard_unstaged_files(root: &str, paths: &[String]) -> AppResult<()> {
    // tracked (nell'indice): git restore --worktree -- <paths>
    // untracked: git clean -fd -- <paths>
}
```

`discard_files` (indice + working tree a `HEAD`) resta per le azioni che lo dicono esplicitamente
("Discard all changes to this file, staged included", o la lista Staged se si vuole offrirla).
La finestra di conferma deve dire quale delle due sta per fare.

Casi da coprire: file `AM` (aggiunto in stage e poi modificato) → torna alla versione in stage;
rename in stage → il vecchio nome non va toccato dal discard unstaged.

**Test di regressione**: lo scenario qui sopra, con `discard_unstaged_files` che lascia
`one\nstaged\n` sia nel file sia nell'indice. E un test e2e che clicca la ✕ sulla riga della
lista Unstaged.

### 4b. *Discard all* nell'intestazione della lista Unstaged cancellava anche lo staged

Trovato nella revisione con gli skill del 2026-11-14, corretto dopo la 0.20.0.

**Dove**: il bottone rosso *Discard* dell'intestazione *Unstaged*
(`crates/ctrlgit-ui/src/inspector/mod.rs`) chiedeva `DestructiveAction::DiscardAll`, cioè
`ops::discard_all`: `git reset HEAD`, `git checkout -- .`, `git clean -fd`. La conferma lo diceva
("Staged and unstaged edits will be reverted"), ma il bottone sta nella lista di ciò che non è in
stage, e il punto 4 vale per lui come per la ✕ di una riga: in Client K *Discard All Changes* del
gruppo *Changes* lascia lo stage com'è.

**Correzione**: il bottone chiede `DestructiveAction::DiscardUnstaged` con la lista com'era al
clic, e `ops::discard_unstaged_changes` esegue due o tre comandi su tutto l'albero, quanti che
siano i file (passarli per nome voleva dire decine di lotti con 50 000 file, per il limite della
riga di comando di Windows): `git restore --worktree --ignore-unmerged -- .` dall'indice (un
conflitto resta com'è; saltato quando non c'è nessun file tracciato da riportare, perché con
l'indice vuoto git rifiuta il pathspec) e `git clean -fd -- .` solo se la lista mostra file non
tracciati: con `status.showUntrackedFiles=no` non ne mostra, e non se ne cancella nessuno. Un
file aggiunto con `git add -N` (stato ` A`, o il nuovo nome di un ` R`) ha tutto il contenuto
fuori dallo stage: prima esce dall'indice con `git rm --cached` **senza** `--force`, che rifiuta
un file con contenuto suo in stage (allora non si scarta niente), poi è cancellato come un non
tracciato, come faceva `reset` + `clean`. La conferma resta quella di *Discard all changes* in
Settings. Lo scarto completo, stage compreso, resta *Discard all changes...* nel menu della riga
delle modifiche nel grafo.

**Riproduzione**:

```bash
git init -q r && cd r
echo one > f.txt; git add .; git commit -qm base
printf 'one\nstaged\n' > f.txt; git add f.txt
printf 'one\nstaged\nunstaged\n' > f.txt
git reset -q HEAD && git checkout -- . && git clean -fdq   # cosa eseguiva il bottone
cat f.txt; git show :f.txt                                  # "one" e "one": lo stage è perso
```

**Test di regressione** (`tests/ops_workflows_e2e.rs`):
`discard_all_of_the_unstaged_list_keeps_what_is_staged` (stage parziale, file solo in stage, file
cancellato, non tracciati in una cartella, `add -N`, rename del working tree; al più 3 comandi
git), `discard_all_of_the_unstaged_list_leaves_conflicts_and_works_before_the_first_commit`,
`discard_all_of_the_unstaged_list_leaves_untracked_files_it_does_not_show`,
`discard_all_of_the_unstaged_list_refuses_a_file_with_staged_content`; e2e
`e2e_changes_discard_restores_the_working_tree`.

---

### 5. Reword di un commit vecchio può cambiare il contenuto della storia

**Dove**: `crates/ctrlgit-core/src/ops.rs:2431-2498` (`reword_commit`)

```rust
/// ... an older commit of the current branch is recreated with the same tree, parents, author
/// and date, and the commits after it are replayed on top (keeping merges, stashing uncommitted
/// changes meanwhile). Their content does not change, so the replay cannot conflict.
...
let result = git_exec_env(
    root,
    &["rebase", "--rebase-merges", "--autostash", "--onto", &reworded, &target, &branch],
    &[("GIT_EDITOR", "true")],
);
```

**Cosa succede**: il commento promette che il contenuto non cambia, ma `--rebase-merges` **rifà
i merge da capo** (`merge -C <originale>`) invece di riusarne il tree. Se un merge successivo al
commit modificato non è quello che produrrebbe un merge automatico, il risultato cambia in
silenzio:

- merge fatti con `-s ours` o con `-X ours/theirs`;
- merge corretti a mano dopo il merge automatico (*evil merge*), o amendati;
- merge con conflitti risolti a mano: qui il rebase si ferma, CtrlGit lo annulla e dà errore
  (sicuro, ma la funzione non è utilizzabile).

**Cosa ci si aspetta**: cambiare il messaggio di un commit non deve cambiare nessun file in nessun
commit. È anche quello che l'interfaccia dice all'utente.

**Riproduzione**:

```bash
git init -q r && cd r
echo base > f.txt; git add .; git commit -qm base
echo g > g.txt; git add .; git commit -qm target; T=$(git rev-parse HEAD)
git checkout -qb side; echo "side change" > f.txt; git commit -qam side
git checkout -q main; git merge -q -s ours --no-edit side     # f.txt resta "base"
git rev-parse 'HEAD^{tree}'
# Reword di $T con CtrlGit → rebase --rebase-merges
git rev-parse 'HEAD^{tree}'                                    # diverso
cat f.txt                                                      # "side change"
```

Esito con `ctrlgit_core::ops::reword_commit`: `Ok(())`, `tree_same=false`, `f.txt="side change\n"`.

**Correzione proposta**: non usare `rebase`. Visto che nessun tree cambia, la storia si può
riscrivere solo con `commit-tree`, riusando il tree di ogni commit:

```rust
// 1. Commit da riscrivere, dal più vecchio al più nuovo:
//    git rev-list --topo-order --reverse --ancestry-path <target>..HEAD   (più <target>)
// 2. map: HashMap<old_id, new_id>, inizializzata con target → reworded (già fatto oggi).
// 3. Per ogni commit C, in ordine:
//    git commit-tree <tree di C> -p <map.get(p).unwrap_or(p)> ... -F - (messaggio originale)
//    con GIT_AUTHOR_NAME/EMAIL/DATE di C (e, se si vuole, GIT_COMMITTER_* di C).
// 4. git update-ref -m "reword: <subject>" refs/heads/<branch> <nuovo HEAD> <vecchio HEAD>
```

Vantaggi: il tree di HEAD è identico, quindi working tree e indice non vanno toccati (niente
`--autostash`, niente checkout, niente conflitti possibili); i merge restano esattamente com'erano;
è anche più veloce. Le firme GPG dei commit riscritti si perdono, come con qualsiasi rebase: va
detto nel dialogo se i commit sono firmati.

**Test di regressione**: lo scenario `-s ours` qui sopra (tree di HEAD invariato); un merge con
conflitto risolto a mano sopra il commit (reword riuscito, tree invariato); un evil merge.

---

### 6. Sicurezza: cartella hook "vuota" condivisa in `/tmp`

**Dove**: `crates/ctrlgit-core/src/git/exec.rs:244-246, 345-358`

```rust
fn no_hooks_dir() -> Option<&'static Path> {
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join("ctrlgit-no-hooks");
        std::fs::create_dir_all(&dir).ok().map(|()| dir)
    })
    .as_deref()
}
```

**Cosa succede**: per rebase, cherry-pick e revert CtrlGit passa
`-c core.hooksPath=/tmp/ctrlgit-no-hooks`. Su Linux `/tmp` è condivisa fra tutti gli utenti:
chiunque abbia un account sulla stessa macchina (server di build, macchine di laboratorio,
container con più utenti) può creare la cartella per primo e metterci un hook eseguibile
(`post-rewrite`, `post-checkout`, `pre-rebase`...). `create_dir_all` riesce anche se la cartella
esiste già e appartiene a un altro, e da quel momento ogni rebase, cherry-pick o revert esegue il
suo codice con i permessi della vittima. Su macOS e Windows la cartella temporanea è per utente,
quindi il problema riguarda soprattutto Linux.

**Riproduzione**: con `TMPDIR` puntato a una cartella di prova (equivalente a una `/tmp`
preparata da un altro utente), un hook `post-rewrite` messo in
`$TMPDIR/ctrlgit-no-hooks/` che crea un file marker; poi `ctrlgit_core::ops::rebase`. Esito:
`rebase=Ok(())`, **hook eseguito** (il marker esiste).

**Correzione proposta** (una delle due):

- usare una cartella dell'utente, non condivisa, per esempio sotto la cartella di configurazione
  o di cache di CtrlGit, e controllare che sia una cartella vuota di proprietà dell'utente prima
  di usarla;
- su Unix, `-c core.hooksPath=/dev/null` (git non trova nessun hook dentro un file), con la
  cartella per utente come alternativa su Windows.

Se si accoglie il punto 7, la cartella serve solo quando l'utente sceglie esplicitamente di
saltare gli hook.

**Test di regressione**: con `TMPDIR` di prova e una cartella `ctrlgit-no-hooks` preesistente
con un hook, un rebase non deve eseguirlo. (Il test deve girare in un processo a sé, perché il
percorso è memorizzato in un `OnceLock` alla prima chiamata.)

---

## Alti

### 7. Hook disattivati su rebase, cherry-pick e revert

**Dove**: `crates/ctrlgit-core/src/git/exec.rs:341-347` (`replays_commits`); documentato in
`docs/USER_GUIDE.md` (*Git hooks*).

**Cosa succede**: per tutti i comandi `rebase`, `cherry-pick` e `revert` gli hook del repository
vengono disattivati del tutto. La motivazione (gli hook di commit leggono il nome del branch o
controllano l'id del ticket) riguarda `pre-commit` e `commit-msg`, che però **git stesso non
esegue già** sui commit ripresi così come sono (il sequencer passa `--no-verify` ai pick). La
disattivazione toglie invece hook che git eseguirebbe e da cui dipendono strumenti diffusi:

- `post-checkout`, `post-commit`, `post-merge`: git-lfs (file bloccabili), husky, strumenti
  che rigenerano file;
- `post-rewrite`: usato per aggiornare note, cache, strumenti di code review;
- `prepare-commit-msg`, `reference-transaction`;
- `commit-msg` sul *reword* e sugli *squash*, dove git lo esegue perché il messaggio è nuovo.

Inoltre il comportamento cambia secondo da dove parte l'operazione: un rebase fatto da CtrlGit e
uno fatto da terminale sullo stesso repository producono effetti diversi.

**Cosa ci si aspetta**: gli hook del repository girano come con git. Se si vuole offrire lo
scavalcamento, come opzione esplicita (Client A e Client B hanno "skip hooks" / `--no-verify` come
casella, non come default).

**Correzione proposta**: togliere l'override dal default; aggiungere un'impostazione
`ctrlgit.git.skipHooksWhenReplaying` (default `false`) e, quando un rebase si ferma per un hook
fallito, un bottone "Continue without hooks" che rilancia il `--continue` con l'override.

---

### 8. Pull: tre punti di ingresso, tre comportamenti

**Dove**:
- `crates/ctrlgit-core/src/repo.rs:451-461` (`default_pull` dall'impostazione CtrlGit
  `pull_rebase`, **default `true`**, e `pull_autostash`, default `true`)
- `crates/ctrlgit-ui/src/branch_menu.rs:404` (voce "⬇ Pull (fast-forward)")
- `crates/ctrlgit-ui/src/app.rs:3389-3393, 4452-4454` (menu branch e menu Repository → usano
  `default_pull`)
- `crates/ctrlgit-ui/src/app.rs:1921-1938` (toolbar → ignora `pull_rebase`)
- `crates/ctrlgit-core/src/ops.rs:28-38` (`pull`)

**Cosa succede**:

| Da dove | Etichetta | Comando eseguito (default) |
|---|---|---|
| Menu del branch corrente | "⬇ Pull (fast-forward)" | `git pull --rebase --autostash` |
| Repository → Pull | "Pull" | `git pull --rebase --autostash` |
| Toolbar, modalità "Pull" | "Pull (fast-forward if possible)" | `git pull --autostash` |

- L'etichetta del menu promette un fast-forward ma esegue un rebase.
- `--rebase` sulla riga di comando scavalca la configurazione git dell'utente: `pull.rebase=false`
  (merge), `pull.ff=only`, e soprattutto `pull.rebase=merges`, che con `--rebase` diventa `true` e
  **appiattisce i merge locali**.
- La toolbar ignora l'impostazione "Pull with rebase" di CtrlGit; con git ≥ 2.33, senza
  `pull.rebase` configurato e con branch divergenti, `git pull` fallisce con
  *Need to specify how to reconcile divergent branches*, mentre l'etichetta promette un merge se
  il fast-forward non è possibile.

**Cosa ci si aspetta**: un solo comportamento di pull, con un'etichetta che dice cosa fa, e la
configurazione git dell'utente rispettata quando l'utente non ha scelto altro in CtrlGit.

**Correzione proposta**:

- Un'unica funzione che costruisce gli argomenti del pull, usata da tutti i punti di ingresso.
- Impostazione CtrlGit a tre valori: *Follow Git config* (default: nessun `--rebase`/`--no-rebase`,
  ma se git non ha `pull.rebase`/`pull.ff` configurati, `--no-rebase` per non fallire), *Merge*
  (`--no-rebase`), *Rebase* (`--rebase`, oppure `--rebase=merges` se l'utente ha
  `pull.rebase=merges`).
- Etichette ricavate dalla modalità effettiva: "Pull (merge)", "Pull (rebase)",
  "Pull (fast-forward only)".

---

### 9. Il messaggio di commit si perde se il commit fallisce

**Dove**: `crates/ctrlgit-ui/src/inspector/mod.rs:1505-1513, 1555-1562`

```rust
requested_action = Some(InspectorAction::Commit { message: full_msg.clone(), amend: state.amend });
state.commit_message.clear();
state.commit_description.clear();
```

**Cosa succede**: summary e descrizione vengono svuotati nel momento del click, prima che il
commit (eseguito in background) dia un esito. Se il commit fallisce (hook `commit-msg` di
commitlint, `pre-commit` di lint, identità mancante, `gpg` che non firma, niente in stage perché
uno stage in coda è fallito) il messaggio scritto è perso e non c'è codice che lo ripristini.

**Cosa ci si aspetta**: Client K, Client A e Client F svuotano il messaggio solo a commit
riuscito.

**Correzione proposta**: mettere il messaggio nella `JobFollowUp` del commit e svuotare i campi
solo nel ramo `Ok`; in caso di errore lasciarli come sono (o ripristinarli se nel frattempo sono
stati svuotati).

**Test di regressione**: e2e con un hook `commit-msg` che esce con 1: dopo il tentativo il campo
Summary contiene ancora il testo.

---

### 10. Amend non precompila il messaggio e non avvisa se pubblicato

**Dove**: `crates/ctrlgit-ui/src/inspector/mod.rs:1497-1498, 1526` e `ops.rs:1529-1536`

**Cosa succede**:
- Spuntando "Amend" il campo resta vuoto, e `can_commit` richiede un messaggio non vuoto. Chi
  vuole solo aggiungere un file all'ultimo commit deve riscrivere il messaggio, e quello che
  scrive **sostituisce** il messaggio originale.
- Nessun avviso se l'ultimo commit è già su un branch remoto (servirà un force push).

**Cosa ci si aspetta**: tutti gli strumenti di riferimento precompilano summary e descrizione con
il messaggio di `HEAD` quando si attiva l'amend, e avvisano se il commit è già pubblicato.

**Correzione proposta**: all'attivazione della casella, se i campi sono vuoti, riempirli con
`commit_message(root, "HEAD")` diviso in summary e descrizione; alla disattivazione, svuotarli se
non sono stati modificati. Mostrare un avviso se `git branch -r --contains HEAD` non è vuoto.

---

### 11. `submodule update --init` dopo ogni checkout

**Dove**: `crates/ctrlgit-core/src/ops.rs:157-166`; default in `config.rs:130-133`
(`ctrlgit.submodules.updateOnCheckout`, default `true`) e `config.rs:143`
(`ctrlgit.submodules.recurse`, default `true`).

```rust
if update_submodules {
    let mut sub_args = vec!["submodule", "update", "--init"];
    if recurse_submodules { sub_args.push("--recursive"); }
    let root_owned = root.to_string();
    std::thread::spawn(move || { let _ = git_exec(&root_owned, &sub_args); });
}
```

**Cosa succede**:
- Dopo **ogni** checkout parte `git submodule update --init --recursive`. `--init` inizializza
  anche i submodule che l'utente aveva lasciato fuori apposta (submodule opzionali pesanti, dati di
  test, toolchain): un checkout può avviare cloni di gigabyte.
- `submodule update` porta ogni submodule sul commit registrato, staccando HEAD nei submodule
  dove lo sviluppatore lavorava su un branch.
- Gira in un thread separato, non tracciato: gli errori sono ignorati, nessun aggiornamento della
  vista al termine, e può sovrapporsi all'operazione successiva dell'utente (contesa su
  `.git/config.lock`).

**Cosa ci si aspetta**: git non tocca i submodule al checkout a meno che `submodule.recurse=true`.
Chi lo vuole lo configura; chi non lo configura non se lo aspetta.

**Correzione proposta**: default che segue `submodule.recurse` del repository; senza `--init`
(solo i submodule già inizializzati); eseguito come job tracciato con esito nella barra di stato e
refresh al termine.

---

### 12. Checkout di un branch remoto con il locale divergente riporta successo

**Dove**: `crates/ctrlgit-core/src/ops.rs:129-152` (`checkout`)

```rust
} else {
    // Checkout local branch and fast-forward to remote ref
    git_exec(root, &["checkout", branch_name])?;
    let _ = git_exec(root, &["merge", "--ff-only", ref_name]);
}
```

**Cosa succede**:
- Se il branch locale esiste e ha commit propri, il `merge --ff-only` fallisce e l'errore viene
  ignorato: l'app dice che il checkout è riuscito, l'utente crede di essere allineato al remoto e
  non lo è.
- Il fast-forward viene fatto verso il remoto cliccato anche se il branch locale ne segue un
  altro: cliccare `upstream/main` fa avanzare `main` che segue `origin/main`.
- `is_remote_ref` considera remoto qualsiasi nome che inizia con `origin/` o `upstream/`, anche
  se non esiste un riferimento remoto con quel nome.

**Riproduzione**: `feat` locale con un commit proprio, `origin/feat` con un commit diverso, poi
`checkout(root, "origin/feat", false, false)`. Esito: `Ok(())`, branch `feat`,
`## feat...origin/feat [ahead 1, behind 1]`.

**Correzione proposta**: fare il fast-forward solo se l'upstream del branch locale è proprio
`ref_name`; se il fast-forward non è possibile restituire un esito che la UI mostra ("Checked out
'feat', which has diverged from 'origin/feat' (1 ahead, 1 behind)") invece di ignorarlo; basare
`is_remote_ref` solo su `refs/remotes/<ref_name>`.

---

## Medi

### 13. "Compare these two commits" ha una direzione casuale

**Dove**: `crates/ctrlgit-ui/src/graph/canvas.rs:1405-1413`; `selected_hashes` è un
`HashSet<String>` (`app.rs:417`).

```rust
let list: Vec<String> = selected_hashes.iter().cloned().collect();
requested_action = Some(GraphAction::CompareCommits { from: list[0].clone(), to: list[1].clone() });
```

**Cosa succede**: l'ordine di iterazione di un `HashSet` dipende dal seme casuale del processo,
quindi "da" e "a" sono scelti a caso: metà delle volte le aggiunte compaiono come rimozioni.

**Correzione proposta**: ordinare i due commit per posizione nel grafo (il più vecchio è la base),
oppure usare come base il primo selezionato e come destinazione il secondo, tenendo l'ordine di
selezione in un `Vec`. Offrire un bottone "Swap" nella scheda Compare.

---

### 14. Errori git riconosciuti dal testo inglese

**Dove**:
- `crates/ctrlgit-ui/src/app.rs:3767` (`"not fully merged"` → conferma di cancellazione forzata)
- `crates/ctrlgit-ui/src/app.rs:4051` (`"is now empty"` → suggerimento di skip)
- `crates/ctrlgit-core/src/ops.rs:803-805` (`"File exists"` → offerta di rimuovere il lock)
- `crates/ctrlgit-ui/src/app.rs:7628-7638` (`is_push_rejection`)

**Cosa succede**: i comandi git partono con la lingua dell'utente. Con git in italiano
(`LANG=it_IT.UTF-8`) i messaggi sono tradotti e questi riconoscimenti non scattano: non compare la
conferma per cancellare un branch non mergiato, né l'offerta di rimuovere un `index.lock` rimasto,
né la gestione del push rifiutato.

**Correzione proposta**: per i comandi di cui si interpreta lo stderr, forzare i messaggi in
inglese (`LC_ALL=C`, o almeno `LC_MESSAGES=C` e `LANGUAGE` rimosso) nell'ambiente di
`git_exec_raw`; dove possibile, preferire codici di uscita e output porcelain al testo dei
messaggi.

**Correzione applicata**: `LC_MESSAGES=C` e `LANGUAGE` rimossa per *tutti* i comandi, non solo
per quelli di cui si legge lo stderr: i messaggi mostrati restano coerenti con la UI in inglese.
`LC_ALL=C` è stato scartato perché cambierebbe anche `LC_CTYPE` per git e per gli hook (nomi di
file non ASCII, output degli hook); un `LC_ALL` dell'utente viene spostato in `LANG`, che ha la
stessa forza su tutte le categorie ma lascia vincere `LC_MESSAGES`.

---

### 15. Revert e cherry-pick di un merge commit

**Dove**: `crates/ctrlgit-ui/src/graph/canvas.rs:1398-1404`; `ops.rs:343-378` (`revert`,
`revert_multiple`), `ops.rs:306-341` (`cherry_pick_multiple`).

**Cosa succede**: le voci compaiono anche sui merge commit, ma `git revert <merge>` e
`git cherry-pick <merge>` falliscono senza `-m` (*is a merge but no -m option was given*).
Annullare un merge sbagliato è uno dei casi d'uso principali del revert.

Inoltre le voci terminano con "..." ma eseguono subito l'operazione, senza finestra.

**Correzione proposta**: per i merge commit chiedere la mainline (default 1, "the branch it was
merged into") e passare `-m 1`; togliere i puntini o aggiungere davvero un dialogo (con la
possibilità di non committare subito, come `--no-commit`).

**Correzione applicata**: dialogo con la scelta del parent e `-m <n>`; con più merge selezionati
lo stesso numero vale per tutti (git ≥ 2.21 accetta `-m` anche per i commit normali della lista).
`--no-commit` non è stato aggiunto: il revert resta un commit, annullabile come gli altri.

---

### 16. Righe che iniziano con `#` tolte dai messaggi

**Dove**:
- `crates/ctrlgit-core/src/ops.rs:2445` (reword di HEAD: `--cleanup=strip`)
- `crates/ctrlgit-core/src/interactive_rebase.rs:248` (reword nel rebase interattivo:
  `--cleanup=strip`)
- `crates/ctrlgit-core/src/ops.rs:740` (messaggio del merge commit: `--cleanup=strip`)
- `crates/ctrlgit-core/src/ops.rs:523-530` (messaggio mostrato e riscritto al *Continue*: filtra
  le righe che iniziano con `#`)

**Cosa succede**: un messaggio scritto nella GUI con righe come `## Summary` (comune nei commit
generati da squash merge di GitHub) o `#123 fixed` perde quelle righe senza avviso. Il commit
normale (`commit -m`) invece le conserva, quindi il comportamento cambia secondo da dove si scrive.
Viene anche ignorato `core.commentChar`.

**Cosa ci si aspetta**: un messaggio scritto in un campo di testo della GUI (non nell'editor di
git con i commenti) viene registrato così com'è, a parte gli spazi: Client F e Client K usano
il cleanup `whitespace`.

**Correzione proposta**: `--cleanup=whitespace` per tutti i messaggi scritti dall'utente nella
GUI; nel testo di `MERGE_MSG` mostrato al *Continue*, togliere solo il blocco di commento che git
aggiunge in coda (`# Conflicts:` ...), leggendo il carattere di commento da `core.commentChar`.

**Riprodotto con git 2.56**: dopo un conflitto `MERGE_MSG` e `rebase-merge/message` finiscono
con `\n# Conflicts:\n#\t<file>`; `git cherry-pick --continue` esegue
`git commit --no-edit --cleanup=strip` (visto con `GIT_TRACE=1`) anche con
`-c commit.cleanup=whitespace`, quindi il `## Summary` del commit originale si perde anche da
terminale. Con `GIT_EDITOR=true` il rebase passa dall'editor e git aggiunge il suo template di
commenti: `whitespace` lo terrebbe nel messaggio, `scissors` lo taglia alla riga `>8`.

**Correzione applicata**: come proposto, con le due eccezioni sopra (`scissors` per il rebase,
`git commit --cleanup=whitespace` prima del `--continue` per cherry-pick e revert). Anche il
commit normale passa ora `--cleanup=whitespace`, così un `commit.cleanup=strip` pensato per
l'editor non taglia le righe scritte nel box.

---

### 17. Controllo dei marker di conflitto troppo largo

**Dove**: `crates/ctrlgit-core/src/ops.rs:1116-1127` (`resolved_file_exists`)

```rust
let marker = line.trim_start();
marker.starts_with("<<<<<<<") || marker.starts_with("|||||||")
    || marker == "=======" || marker.starts_with(">>>>>>>")
```

**Cosa succede**: una riga fatta esattamente di sette `=` (la sottolineatura di un titolo di sette
caratteri in Markdown o reStructuredText) blocca "Mark resolved" e "Mark all resolved" con
*Conflict markers remain*. Il `trim_start` fa contare anche le righe indentate (blocchi di codice
in documentazione, diff incollati).

**Correzione proposta**: considerare un conflitto solo una sequenza completa `<<<<<<< ` …
`=======` … `>>>>>>> ` con i marker a inizio riga e della lunghezza giusta (7, o l'attributo
`conflict-marker-size`); offrire comunque "Mark resolved anyway" dopo una conferma, come fa
`git add`.

**Correzione applicata**: invece della sequenza completa contano le righe `<<<<<<<` e `>>>>>>>`
(della lunghezza giusta, in colonna 0, seguite da spazio o fine riga), come `git diff --check`:
così resta bloccato anche chi ha tolto solo il `=======` e lasciato gli altri due. Un `=======`
rimasto da solo dopo aver tolto `<<<<<<<` e `>>>>>>>` non viene più segnalato: è il prezzo di
non bloccare le sottolineature dei titoli.

---

## Bassi

### 18. Ricerca commit con regex invece che testo

**Dove**: `crates/ctrlgit-core/src/repo.rs:906-934` e `ops.rs:2285-2309`.

`--grep` e `--author` trattano la query come espressione regolare. Cercando `[WIP]` si trovano
tutti i commit che contengono una `w`, una `i` o una `p` (verificato con git: `--grep='[WIP]' -i`
trova un commit chiamato `two`). Una query come `[fix` è una regex non valida: l'errore è
ignorato e la ricerca non trova niente. Usare `--fixed-strings` (`-F`).

### 19. Push e cancellazione di tag sempre su `origin`

**Dove**: `crates/ctrlgit-core/src/ops.rs:257-263` (`push_tag`), `ops.rs:235` (ripiego su
`origin` in `delete_remote_branch`), `ops.rs:273-277` (`delete_remote_tag`).

In un repository senza `origin` (o con un fork, dove il remoto giusto è `upstream`) il push del tag
fallisce o va nel posto sbagliato. Usare il remoto del branch corrente, poi `remote.pushDefault`,
poi l'unico remoto, e chiedere quando ce ne sono più di uno.

**Correzione applicata**: stesso ordine di `git push` (e del push senza upstream di CtrlGit):
`branch.<name>.pushRemote`, `remote.pushDefault`, `branch.<name>.remote`, poi `origin` o l'unico
remoto. Con più remoti senza `origin` né configurazione non c'è un dialogo di scelta: un errore
dice di impostare `remote.pushDefault`.

### 20. Errori di `git diff` mostrati come diff vuoto

**Dove**: `crates/ctrlgit-core/src/ops.rs:1747`

```rust
let output = git_exec_bytes(root, &args).unwrap_or_default();
```

Un errore di git (file sparito, path non valido, repository bloccato) diventa un diff vuoto,
mostrato come "nessuna differenza". Propagare l'errore e mostrarlo nel pannello del diff.

**Correzione applicata**: come proposto.

### 21. Stage di righe su path che git quota

**Dove**: `crates/ctrlgit-core/src/ops.rs:2150-2157` (`build_selected_patch`, intestazioni
`--- a/{path}` / `+++ b/{path}`).

Riprodotto: lo stage di righe funziona per `my file.txt`, `caffè.txt` e `q"uote.txt`, ma fallisce
per un file con una tabulazione nel nome (`error: tab: does not exist in index`), perché git legge
il nome fino alla tabulazione. Emettere le intestazioni con il path tra virgolette in stile C quando
contiene tabulazioni, a capo, virgolette o barre rovesciate, come fa git.

**Correzione applicata**: come proposto; i caratteri non ASCII restano senza virgolette (git
apply li accetta così).

### 22. Manuale contraddittorio sul click dei badge

**Dove**: `docs/USER_GUIDE.md:68` (*Left-Click on Any Branch Badge: Immediately checks out*) e
`docs/USER_GUIDE.md:95` (*double-click a branch ... to check it out; a single click selects the
commit*). La seconda descrive il comportamento attuale; la prima va corretta.

---

## Lacune rispetto a una GUI professionale

### 23. Lacuna: nessun `GIT_ASKPASS`

**Dove**: `crates/ctrlgit-core/src/git/exec.rs:250` (`GIT_TERMINAL_PROMPT=0`), `stdin` sempre
`null`.

Senza un credential helper configurato, un remoto HTTPS che chiede utente e password, o una chiave
SSH con passphrase senza `ssh-agent`, non si possono usare da CtrlGit: git non può chiedere niente
e fallisce. Tutte le GUI di riferimento forniscono un askpass (Client K, Client A, Client B,
Client G). Proposta: lo stesso eseguibile di CtrlGit come `GIT_ASKPASS` / `SSH_ASKPASS`
(riconosciuto da un argomento o da una variabile d'ambiente) che apre un dialogo nella finestra
principale tramite un socket locale; `SSH_ASKPASS_REQUIRE=force` per le operazioni avviate
dall'utente, mentre il fetch in background continua a non chiedere nulla.

**Correzione applicata**: come proposto (vedi la tabella in cima). Il socket è privato (cartella
`0700` creata nuova, token), le risposte non compaiono in nessun log, il fetch in background e
la lettura dei tag remoti non chiedono nulla nemmeno a ssh sul terminale (`setsid`). Limiti
noti: un OpenSSH anteriore alla 8.4 (senza `SSH_ASKPASS_REQUIRE`) usa l'askpass solo se trova
`DISPLAY` o `WAYLAND_DISPLAY`; se CtrlGit viene chiusa con un segnale la cartella del socket
resta in `XDG_RUNTIME_DIR` (svuotata al logout); niente casella *ricorda*: per non essere
richiesti si configura un credential helper o `ssh-agent`.

### 24. Lacuna: rebase interattivo senza `fixup`, `edit` ed `exec`

**Dove**: `crates/ctrlgit-core/src/interactive_rebase.rs` (`RebaseAction`: solo pick, reword,
squash, drop), `crates/ctrlgit-ui/src/rebase_editor.rs`.

`fixup` (squash senza tenere il messaggio, il compagno di `git commit --fixup`) è d'uso
quotidiano; `edit` serve a fermarsi su un commit per correggerlo o dividerlo; `exec` a provare
ogni commit (`exec cargo test`). Client K (con Client H), Client A e Client B li offrono tutti e tre.

Dettaglio di git da rispettare: con `edit` `git rebase -i` **esce con 0** e lascia il rebase in
corso. Il vecchio `run_interactive_rebase` trattava un esito 0 come "finito" e cancellava i file
dei messaggi che gli `exec` dei reword ancora da applicare leggono.

**Correzione applicata**: vedi la tabella. Un `fixup` si fonde col commit applicato subito prima
nella lista — se quel commit è uno creato da un `exec`, si fonde con quello, come in git.

### 25. Lacuna: pull e push senza scelta del remoto e del branch

**Dove**: `ops::pull`, `ops::push`: sempre verso l'upstream (o, senza upstream, il remoto di
`push_remote` con lo stesso nome).

Un fork con `origin` e `upstream`, o un branch da pubblicare con un altro nome, richiedevano il
terminale. **Correzione applicata**: *Push To…* e *Pull From…* (vedi la tabella).

### 26. Push con un upstream di nome diverso

**Dove**: `ops::push` con upstream presente: `git push` senza argomenti.

**Riproduzione** (git 2.56):

```bash
git checkout -b feature --track origin/main   # come "Create branch" da origin/main
git commit -qam work
git push
# fatal: The upstream branch of your current branch does not match
# the name of your current branch.  To push to the upstream branch
# on the remote, use
#     git push origin HEAD:main
```

CtrlGit mostrava questo errore nella barra di stato, senza un modo di andare avanti dalla GUI.
Client K in questo caso chiede dove pubblicare; Client A spinge verso l'upstream.

**Correzione applicata**: CtrlGit non forza `push.default` (la configurazione dell'utente vince):
riconosce il rifiuto di git e chiede, con le due strade che git stesso suggerisce.

### 27. Credenziali chieste per ogni submodule

**Dove**: `askpass.rs`: CtrlGit chiedeva utente e password e li passava a git, senza ricordarli.

Senza un `credential.helper` configurato per l'host (Azure DevOps, un GitLab aziendale), git
chiede di nuovo a ogni processo: `git submodule update --init --recursive` clona ogni submodule
con un git suo, quindi utente e password (o token) venivano chiesti una volta per submodule, e
di nuovo al fetch, al pull, in un altro repository dello stesso account. Il test
`submodules_on_the_same_host_ask_the_password_once`, senza la correzione, registra 4 coppie di
domande per un repository con tre submodule (uno annidato). Client K tiene le credenziali per la
durata di una richiesta, Client A e Client F le salvano.

**Correzione applicata**: CtrlGit è l'ultimo credential helper (`credential_cache.rs`): quello che
il remoto ha accettato resta in memoria e, con `ctrlgit.git.saveCredentials` (attivo di default),
nel portachiavi del sistema (Secret Service, Keychain, Credential Manager, crate `keyring`), e
risponde alle richieste per lo stesso host e utente anche dopo un riavvio; un rifiuto lo cancella
da entrambi e il comando dopo chiede di nuovo. *Forget Saved Credentials* li dimentica tutti. Gli
helper dell'utente (`gh`, `libsecret`, Git Credential Manager) hanno la precedenza.

### 28. *Add Worktree* senza riferimento, cartella di default e submodule

**Dove**: `PromptModal::AddWorktree`, `ops::worktree_add`.

Il dialogo chiedeva una cartella obbligatoria e un "branch" ambiguo (con `-b` o senza), non il
punto di partenza: `git worktree add -b x <path>` partiva sempre da `HEAD`. Nessuna cartella
proposta, e i submodule del nuovo worktree restavano vuoti (un worktree ha i propri cloni dei
submodule, sotto `.git/worktrees/<nome>/modules`), quindi inutilizzabile per un progetto che ne ha.

**Correzione applicata**: vedi la tabella; il comportamento segue `git.createWorktree` di Client K
(riferimento, poi branch, poi cartella `<repo>.worktrees/<nome>`) con in più il clone ricorsivo
dei submodule, attivabile nel dialogo.

### 29. Revisione delle funzioni aggiunte dopo la 0.11.0

**Dove**: `ops::apply_patch`/`check_patch`/`am_patch`, `ops::push_branch_to`,
`ops::create_fixup_commit`/`create_squash_commit`, `forge::checkout_pull_request`,
`ops::read_reflog`, `ops::signature_statuses`, `config::IntegrationsConfig::token_for_host`,
`forge::curl_request`.

- `git apply --3way` scrive "Applied patch to 'f' cleanly." su stderr con exit 0; gli avvisi di
  spazi finali anche: un stderr non vuoto era trattato come errore. Ora decide l'exit status.
  Test: `a_patch_git_applies_with_warnings_or_three_way_is_reported_applied`.
- Il push da drag & drop usava un `--force-with-lease` nudo (punto 3). Ora passa da
  `lease_on_integrated_tip` con il ref remoto scelto. Test:
  `a_branch_dragged_onto_a_remote_branch_is_force_pushed_only_over_what_it_contained`.
- `fixup!`/`squash!` usavano `--no-verify` e `-a` quando nulla era in stage: ora come
  `git commit --fixup` (lo stage, con gli hook). Test:
  `a_fixup_commit_takes_the_staged_changes_and_runs_the_hooks`.
- Il checkout di una PR senza `gh` faceva `checkout -B pr-<n>`, perdendo i commit locali su quel
  branch: ora `fetch <remote> refs/pull/<n>/head:refs/heads/pr-<n>` (rifiuta un non fast-forward)
  o `merge --ff-only` se è il branch attivo. Test:
  `checking_out_a_pull_request_never_resets_a_local_branch_of_the_same_name`.
- Il reflog mostrava `%cr`/`%an` del commit invece dell'ora e dell'identità della voce: ora
  `--date=unix` con `%gd` e `%gn`. Test:
  `the_reflog_shows_when_the_reference_moved_not_when_the_commit_was_made`.
- Badge firme: la lettura in-process segnava *Good* ogni commit con un header `gpgsig`, la CLI
  eseguiva `%G?` (gpg) su tutta la storia a ogni refresh. Ora git verifica solo i commit firmati
  visibili; `U` (chiave non fidata) non è *Verified*. Test:
  `the_graph_badges_come_from_verifying_only_the_signed_commits`.
- Token delle forge: il confronto per sottostringa mandava il token a host come
  `github.com.example.net`; il fallback `curl -k` lo mandava a server con certificato non
  valido; i token erano sulla riga di comando di curl. Test:
  `a_forge_token_is_given_only_to_the_server_it_was_saved_for`,
  `a_request_reaches_curl_as_a_config_with_its_secrets_quoted`.

**Resta aperto**: i token delle forge e la chiave API dell'assistente AI sono ancora salvati in
chiaro in `config.json` invece che nel portachiavi del sistema (regola *Credentials*).

---

### 30. Risoluzione con AI: la conferma non diceva sempre la verità

*Riprodotto* con test temporanei e, per i flag, con le CLI vere. Con OpenAI senza chiave la
conferma nominava OpenAI, ma il testo andava a Codex, Copilot, Antigravity o Claude, il primo che
rispondeva. Un modello `:cloud` di Ollama contava come locale. Il prompt era un argomento della
riga di comando, visibile a `ps` e oltre il limite di Windows; le CLI non avevano timeout e solo
Claude aveva gli strumenti spenti, con il file di un branch altrui nel prompt. Le intestazioni del
prompt erano fisse, quindi falsificabili dal file. Una seconda richiesta cancellava note e Reset
della prima, e un'unica Reset toglieva anche le scelte fatte dopo.

Corretto come descritto nella regola *AI on conflicts* della skill `git-semantics`. Attenzione ai
flag: `copilot --available-tools=` con la lista vuota **non** spegne nulla (ha letto un file di
prova), serve il nome di uno strumento inesistente. Su Antigravity non risulta alcun flag, quindi
viene rifiutato.

La fiducia dichiarata dal modello non è una misura: `ai::check_resolution` controlla ogni risposta
in locale. Tarato su 383 risoluzioni a mano di progetti reali: il 94% passa pulito; un lato solo
(46% dei casi) si mostra ma non abbassa la fiducia.

**Non verificato dal vivo**: Codex e Gemini CLI, non autenticati su questa macchina; i loro flag
sono quelli del loro `--help`. Windows: `taskkill` e la lettura da stdin di una CLI lanciata da un
`.cmd`. Un alias locale di un modello cloud di Ollama, che dal nome non si riconosce.

---

### 31. Messaggi di commit con AI: il diff andava a chi rispondeva per primo

Lo stesso difetto del caso 30, sul diff in stage. Senza chiave, con OpenAI il testo passava da
Codex a Copilot, Antigravity e Claude finché uno rispondeva; con Claude o Gemini poteva finire in
Antigravity. Il prompt era un argomento visibile a `ps`, nella cartella di lavoro, senza timeout e
con gli strumenti accesi. Lo stato nominava il provider, non chi riceveva il diff. *Test
Connection* faceva la stessa strada.

Corretto come descritto nella regola *AI on commit messages* della skill `git-semantics`. Scelta
dell'utente: Antigravity rifiutato anche qui, mai predefinito; chi lo ha già scelto riceve il
rifiuto con il motivo, senza essere spostato su un altro fornitore (la configurazione salvata non
distingue una scelta da un default). Costo accettato: con il solo `agy` niente messaggi con AI
finché non si sceglie un altro provider.

**Provato dal vivo** nella finestra vera: `claude` 2.1.318, `agy` 1.5.1 su Linux, con diff e
conflitti di prova. `agy` senza `-p` legge lo standard input (250 KB, UTF-8); in headless nega
`read_file`, `write_file` e i comandi, e i `deny` di `--settings` vincono sugli `allow` delle
stesse impostazioni. `search_web` e i subagent non chiedono permessi e `deny` per nome non li
ferma. **Non verificato dal vivo**: Codex e Gemini CLI in questo percorso; i loro comandi sono
quelli del caso 30. `agy` su Windows, che per questo riceve ancora il testo come argomento.

Il diff viene controllato per i segreti prima di partire, tutto, anche oltre il taglio: file di
credenziali e segreti riconoscibili dalla forma fermano l'invio, salvo un modello su questo computer.

**Resta aperto**: il clic non chiede conferma, quindi un valore che può solo sembrare un segreto
parte senza avviso, a differenza dei conflitti. Con OpenAI senza chiave e Codex installato ma senza login, Copilot non
viene provato: per Copilot c'è il provider **GitHub Copilot**.

---

### 31. Antigravity riaperto

Scelta dell'utente, dopo averlo rifiutato: il rifiuto si basava sull'assenza di prove, non su un
problema visto, e lasciava senza AI chi ha solo `agy`. Ora si usa se scelto, mai per default, in una
cartella vuota con timeout, e l'interfaccia dice che gli strumenti restano accesi. Il testo è un
argomento, visibile a `ps`, e su Windows è limitato a 30 KB. **Non verificato**: `agy` non è
installato su questa macchina, quindi il percorso è provato solo con un sostituto; fonti di terze
parti lo segnalano bloccarsi fuori da un terminale, e in quel caso interviene il timeout.

### 32. Modalità SSH: quale ssh esegue git

Canonico: git usa `GIT_SSH_COMMAND`, poi `core.sshCommand`, poi `GIT_SSH`, poi `ssh`. Client A
offre "usa l'agent locale" e "usa questa chiave"; Client K e Client B lasciano fare al sistema. In
CtrlGit la modalità *Sistema* (default) non imposta nulla, quindi un `core.sshCommand` del
repository resta valido; *Agent locale* e *Chiave di CtrlGit* impostano `GIT_SSH_COMMAND` per
ogni git avviato, clone compreso (il clone avvia git per conto suo e chiama `ssh::apply`), e
quindi prevalgono su `core.sshCommand`: è voluto e la guida lo dice. Su Windows l'agent di sistema
lo vede solo `System32\OpenSSH\ssh.exe`; si è verificato che anche quell'ssh (9.5p2) passa la
domanda sull'host sconosciuto ad askpass. Il fetch in background aggiunge `-o BatchMode=yes`: non
può chiedere passphrase né conferme. Test: `tests/ssh_mode.rs` (ssh vero verso una porta chiusa:
il file di identità che nomina dice quale comando git ha eseguito), `tests/ssh_keys_interop.rs`
(la chiave generata letta da `ssh-keygen -y` di Git for Windows e di Windows, che controlla anche
l'ACL del file).

### 33. Commit and Push, e la firma dei commit

Canonico: Client K (*Commit & Push*) e Client B (casella *Push*) fanno il push solo dopo un commit
riuscito, con lo stesso push del pulsante. In CtrlGit la casella *Push* accanto al commit e
*Git: Commit Staged Changes and Push* accodano il push dopo il commit (`JobFollowUp::Commit`
con `push`), con l'etichetta "Push": un rifiuto apre *Push Rejected*, che offre prima Pull. Un
*Amend* di un commit già pubblicato non fa il push: servirebbe un force push, mai automatico, e
il Pull offerto per primo riporterebbe dentro il commit vecchio; la barra di stato lo dice.
Test: `e2e_commit_and_push_pushes_once_the_commit_is_made`,
`e2e_an_amended_pushed_commit_is_never_pushed_after_the_commit`.

Firma: git firma con `commit.gpgSign` o `-S`, nel formato `gpg.format` e con
`user.signingKey` (per GPG, se manca, la chiave dell'email; per SSH è obbligatoria). La
casella *Sign* del commit segue `commit.gpgSign` finché non la si tocca, e passa `-S` /
`--no-gpg-sign` solo se toccata; *Settings → Commit Signing* scrive le tre chiavi nel repository
o in `--global` (`ops::set_signing_settings`) e rifiuta prima di scrivere un formato sconosciuto
o SSH senza chiave. La lettura in-process di `commit.gpgSign` legge i booleani come git (una
chiave senza valore è vera) e lascia a git un valore che git rifiuterebbe. Test:
`tests/commit_signing.rs`, `refresh_reads_match_git_test` (`tests/inproc_vs_cli.rs`),
`e2e_commit_signing_is_set_up_in_settings_and_followed_by_the_commit_box`.

### 34. Rebase senza `--update-refs`: i branch impilati restavano indietro

Trovato il 15/11/2026 (filone C del piano parallelo). **Corretto.**

Dove: `ops/replay.rs` (`rebase`), `interactive_rebase.rs` (`run_interactive_rebase`, `build_todo`).

Cosa succedeva: `git rebase <onto>` e il rebase interattivo spostavano solo il branch corrente.
Con `part1` sotto `feature`, un rebase di `feature` su `main` lasciava `part1` sui commit
vecchi: due copie degli stessi commit, e la pila da ricostruire a mano. In più CtrlGit ignorava
`rebase.updateRefs`: il rebase interattivo sostituisce la todo di git con la propria (`cp` come
`GIT_SEQUENCE_EDITOR`), che non aveva le righe `update-ref`, così anche con
`rebase.updateRefs=true` git non spostava nulla (filtra i ref senza la loro riga).

Canonico: `git rebase --update-refs` (git 2.38+, o `rebase.updateRefs=true`) aggiunge dopo ogni
commit (e dopo i fixup e squash fusi in esso) un `update-ref refs/heads/<branch>` per i branch
locali che puntano lì, tranne il branch corrente e quelli aperti in un altro worktree; Client A
e Client D spostano i branch impilati.

Correzione: `ops::StackedBranches` decide: `rebase.updateRefs` se impostato, altrimenti CtrlGit
passa `--update-refs`; con git più vecchio di 2.38 niente. La todo di CtrlGit scrive le righe
`update-ref` come git (mai per i commit presi su HEAD da un altro branch). Il messaggio di stato
nomina i branch spostati. *Settings → Git & Identity → Stacked Branches on Rebase* imposta
`rebase.updateRefs` nel repository o globalmente. Test: `tests/stacked_branches.rs`,
`stacked_branches_get_an_update_ref_after_their_commit_and_its_fixups`,
`e2e_a_rebase_moves_the_stacked_branches_unless_settings_say_no`.

### 35. Il template del messaggio (`commit.template`) non si leggeva

Canonico (verificato con git 2.56): `git commit` senza `-m` apre l'editor con il file di
`commit.template`; un percorso relativo è un file della cima del working tree (anche lanciando git
da una sottocartella), `~/` è la home di git, `:(optional)` rende un file mancante come nessun
template, `%(prefix)/` e `~utente/` li risolve solo git. Un file che non si legge fa fallire il
commit (*could not read*). Le righe che iniziano con `core.commentString` / `core.commentChar` (in
colonna 0; con `auto` nessuna, perché git sceglie un carattere che nessuna riga usa) vengono tolte
dal messaggio, e un messaggio rimasto uguale al template è rifiutato: *Aborting commit; you did not
edit the message*. Client K mette il template nella casella del commit all'apertura e dopo ogni
commit.

Prima CtrlGit lo ignorava: il box partiva vuoto e il commit (con `-m`) non vedeva mai il template.
Ora `commit.template` e il carattere di commento si leggono con l'identità (stessa lettura in
processo o `git config --get-regexp`, nessun processo in più; un processo `git config --path` solo
per `%(prefix)/` e `~utente/`) e il file una volta per lettura dello stato, solo se configurato e
fino a 64 KB (`commit_message::read_template`). Il box parte dal template senza i commenti quando è
vuoto: all'apertura del repository, dopo un commit riuscito, togliendo *Amend*. Finché contiene il
template non modificato vale come vuoto (Amend lo sostituisce con il messaggio dell'ultimo commit,
un commit rifiutato rimette il messaggio scritto al suo posto invece di accodarlo) e il pulsante
dice *Edit the template to commit*, come il rifiuto di git. Un file che non si legge è detto sopra
il pulsante, con **Commit Template Settings…**; *Settings → Git & Identity → Commit Template*
scrive la chiave nel repository o in `--global` e rifiuta prima un file che non c'è (un percorso
relativo globale vale per ogni repository e non si controlla). Test:
`the_template_is_read_as_git_commit_reads_it` e
`settings_write_the_template_where_asked_and_refuse_a_missing_file` (`tests/commit_template.rs`,
anche contro `GIT_EDITOR=cat git commit`), `a_template_loses_its_comment_lines_and_the_blank_lines_around_them`,
`a_template_path_is_resolved_as_git_resolves_it` (`commit_message.rs`),
`e2e_the_commit_box_starts_from_the_commit_template`,
`e2e_the_commit_template_is_set_up_in_settings`.

---

## Verificato e corretto

Questi casi sono stati provati con le funzioni di `ctrlgit-core` su repository reali e funzionano
come git:

- **Cherry-pick di più commit con lo stesso timestamp**: applicati nell'ordine giusto
  (`rev-list --no-walk=sorted` non li ha scambiati, nessun conflitto).
- **Stage di righe su file con spazi, lettere accentate e virgolette nel nome**: la patch viene
  applicata; dal punto 21 anche con tabulazioni e barre rovesciate nel nome.
- **Lati del conflitto durante un rebase**: A = `HEAD` (stage 2, `--ours`), B = il commit ripreso
  (`REBASE_HEAD`, stage 3, `--theirs`); etichette e "Take all" coerenti.
- **Push senza upstream**: usa `branch.<name>.pushRemote`, poi `remote.pushDefault`, poi
  `branch.<name>.remote`, poi `origin` o l'unico remoto, con `--set-upstream`.
- **Fast-forward di un branch non attivo**: `git fetch . <sha>:refs/heads/<branch>` rifiuta gli
  aggiornamenti non fast-forward e i branch aperti in un altro worktree.
- **Stash**: `--staged`, `--include-untracked`, messaggi e path passano a git così come sono; uno
  stash non creato viene segnalato.
- **Diff interni (gitoxide)**: i casi che il lettore integrato non sa riprodurre esattamente
  (driver di diff con nome, textconv, CRLF già nell'indice, submodule, conflitti, intent-to-add)
  passano a `git diff`.

## Metodo e limiti

- Lettura completa di `ops.rs`, `interactive_rebase.rs`, `git/exec.rs`, della parte di `inproc.rs`
  che produce i diff, della ricerca in `repo.rs`, e delle chiamate dalla UI per commit, discard,
  undo/redo, push, pull, merge, rebase, revert, cherry-pick, compare.
- I casi segnati *Riprodotto* sono stati eseguiti con una suite di test temporanea
  (`ctrlgit-core`) e un test e2e headless (`ctrlgit-ui`), poi rimossi; gli script `git` riportati
  sopra riproducono gli stessi comandi senza l'app.
- **Non verificato a fondo**: il lettore integrato (gitoxide) contro git su configurazioni
  particolari (git-lfs e altri filtri, sparse checkout, `core.fileMode=false`, `skip-worktree`,
  `assume-unchanged`, `core.ignorecase`). Esiste già `tests/inproc_vs_cli.rs`; varrebbe la pena
  estenderlo a queste configurazioni.
- **Non verificato**: comportamento su Windows e macOS dei punti 6 e 23 (per il 23: la porta di
  loopback e il `ctrlgit.exe` con sottosistema GUI come askpass su Windows, la lunghezza del
  percorso del socket sotto `$TMPDIR` su macOS), e del punto 1 con il tasto
  ⌘ su macOS (stesso codice, `modifiers.command`).

### 36. Un commit `amend!` restava un *Pick* nell'autosquash

Trovato il 15/11/2026 (roadmap, bassa priorità). **Corretto.**

Dove: `interactive_rebase.rs` (`strip_autosquash_prefix`, `build_todo`), `rebase_editor.rs`.

Canonico (verificato con git 2.56): `git commit --fixup=amend:<commit>` scrive `amend! <oggetto>`,
una riga vuota e il messaggio nuovo; `git rebase -i --autosquash` lo mette dopo il commit nominato
come `fixup -C <hash>`: le modifiche fuse e il messaggio preso dal commit `amend!`, senza la riga
`amend! ...` e la riga vuota dopo.

Prima CtrlGit riconosceva solo `fixup!` e `squash!`: l'autosquash lasciava il commit `amend!` dove
era, come *Pick*, e l'editor non aveva un'azione per `fixup -C`. Ora `amend!` dà
`RebaseAction::FixupUseMessage` e la todo scrive `fixup -C`; l'editor la offre come *Fixup -C*
(tasto `C`). Test: `an_amend_commit_is_melded_with_its_own_message_as_git_autosquash_does`
(`tests/ops_workflows_e2e.rs`), `autosquash_prefix_and_plan_reordering`,
`fixup_taking_this_commits_message_is_chosen_with_c`.

### 37. Una modifica che fsmonitor non ha visto: Stage che non fa nulla

Trovato il 20/11/2026 da Matteo, in un sottomodulo su Windows. **Corretto.**

Dove: `git/exec.rs` (`compares_worktree_with_index`, in `git_command`). Ampliato dal caso 38: la
lista non c'è più, il monitor è spento in tutti i comandi di CtrlGit.

Il caso: sottomodulo con `core.fsmonitor=true` (il daemon di Git for Windows), un file modificato
con l'editor di CtrlGit. Il daemon non ha segnalato la modifica: nell'indice il file aveva ancora
dimensione e mtime delle 13:12, su disco 11 byte in più alle 15:51. `git status` diceva "working
tree clean", la lettura in-process di CtrlGit (che guarda i file) lo mostrava modificato, e
CtrlGit alternava i due lettori (`status_choice`): il file spariva e ricompariva. *Stage*
(`git add -- :(literal)<file>`) usciva con 0 senza aggiungere nulla, il commit lo lasciava fuori.

Canonico (verificato con git 2.56 e un hook fsmonitor che non segnala nulla): con il monitor
acceso git controlla solo i file che il monitor dichiara cambiati. Un cambiamento perso è
invisibile a `add`, `restore`, `stash` ("No local changes to save") e a `checkout <branch>`, che
sovrascrive il file senza dire nulla. Con `-c core.fsmonitor=false` lo stesso comando guarda i
file, fa la cosa giusta e riscrive l'indice senza il token del monitor: il comando dopo che usa il
monitor ricontrolla tutto una volta e riparte da una vista esatta.

Ora i comandi che decidono cosa fare confrontando i file con l'indice (`add`, `rm`, `mv`,
`restore`, `checkout`, `switch`, `stash`, `reset`, `merge`, `rebase`, `cherry-pick`, `revert`,
`pull`, `am`, `apply`, `clean`, `read-tree`, `checkout-index`) girano con `core.fsmonitor=false`;
`status`, le letture e `commit` (che registra l'indice com'è) lo tengono. Non cambia il risultato
quando il monitor ha ragione, quindi non contraddice "la configurazione dell'utente vince": è una
cache, e qui era sbagliata. Costo (100 000 file, daemon vero, Linux): stage di un file 46 → 45 ms,
Stage all 66 → 83 ms, i `git status` fra lo stage e il commit 37 → 57 ms (il commit rimette il
token). Test: `tests/fsmonitor_missed_change.rs` (stage e commit, stage all, discard, stash,
checkout che rifiuta), `e2e_a_commit_in_an_opened_submodule_is_made_there`.

Resta da capire perché il daemon di Git for Windows ha perso l'evento in quel sottomodulo (gitdir
fuori dal working tree, `core.worktree` impostato): è di git, non di CtrlGit.

Fase 5 (Windows 11, Git for Windows 2.56.0.windows.4, NTFS, Defender attivo): nello stesso layout il
daemon guarda il sottomodulo (`fsmonitor-daemon is watching '…/super/sub'`) e non ha perso nessuna
di 45 modifiche (in coda, file temporaneo e rename, cancella e ricrea, troncamento, PowerShell
`Add-Content`). La pista più probabile è un **Git più vecchio di 2.36** sullo stesso repository (un
Git portable vecchio, o quello di un altro strumento): legge `core.fsmonitor=true` come il nome di
un hook, il comando `true`, che non stampa nulla. Simulato con git 2.56 e un hook vuoto: con il
protocollo v1 (`core.fsmonitorHookVersion=1`) `git status` non vede la modifica, esattamente il
caso 37; con il v2 git avvisa ("Empty last update token") e ricontrolla tutto. Da confermare sul
PC dove è successo, con `git --version` di ogni Git installato.

### 38. Il monitor ignorato in tutti i comandi di CtrlGit (D1–D5)

Trovato il 20/11/2026 dalla revisione `REVISIONE_VISTA_GIT_2026-11-20.md` (sezione 3). **Corretto.**

Dove: `git/exec.rs` (`ignore_fsmonitor`, in `git_command`), `ops/clone.rs`, `repo::working_status`.

Il caso: la correzione 37 spegneva il monitor solo in una lista di comandi. Ne restavano fuori
cinque che guardano i file e che con una modifica persa dal monitor la perdevano: il Discard con il
Cestino (`git diff` sceglie cosa mettere nel Cestino: niente, poi `restore` scarta), *Remove
Worktree* (`git worktree remove` rimuove un worktree "pulito"), *Update Submodules* e
l'aggiornamento dopo un checkout (il checkout nel sottomodulo sovrascrive), *Delete Submodule*
(`git submodule deinit` svuota la cartella), *Start Bisect* (il checkout del commit in mezzo
sovrascrive). Inoltre la lettura dello stato alternava la lettura in-process e `git status` col
monitor, che vedono file diversi (S1).

Canonico: il monitor è una cache di git; git dal terminale si fida, e quando la cache sbaglia
sbaglia anche lui. Decisione di Matteo (sezione 6.1 della revisione): CtrlGit non se ne fida mai.
Ogni git avviato da `git_command` ha `-c core.fsmonitor=false` per primo, `status` e `commit`
compresi, e lo ha anche il clone; il `-c` passa ai processi figli (`GIT_CONFIG_PARAMETERS`), quindi
anche al checkout dentro il sottomodulo. Unica eccezione `git config`, che non usa il monitor e
restituirebbe `false` come valore dell'utente (*Repository Health* lo leggerebbe spento). La
configurazione dell'utente resta, git dal terminale continua a usarlo; `status_choice` cronometra
i due lettori solo con lo sparse index. Non toccati: `git credential` di GCM (nessun working tree),
`git --version`, `git config -l` delle config di sistema (`inproc::ask_system_files`), i terminali
e gli editor che CtrlGit apre (il git dell'utente).

Costo (100 000 file in 1 000 cartelle, daemon di git 2.56 e untracked cache, Linux, btrfs,
mediane, binario release): stato del refresh 40 → 58 ms (prima vinceva `git status` col monitor,
ora sempre in-process, 0 processi git), stage di un file 49 → 49 ms, Stage all di 10 file 93 →
93 ms, commit 54 → 73 ms, il primo `git status` dal terminale dopo un commit 48 → 70 ms (l'indice
non ha più il token; il successivo torna veloce). Su Windows il costo del refresh va misurato
(sezione 5 della revisione).

Test: `tests/fsmonitor_missed_change.rs` con l'hook che non segnala nulla —
`a_discard_with_the_bin_keeps_a_change_the_monitor_missed` (`discard_files`,
`discard_unstaged_files`, `discard_unstaged_changes`: il file è nel Cestino con la modifica),
`a_worktree_with_a_change_the_monitor_missed_is_not_removed`,
`a_submodule_update_never_overwrites_a_change_the_monitor_missed` (anche dopo un checkout),
`a_submodule_deinit_refuses_a_change_the_monitor_missed`,
`bisect_never_overwrites_a_change_the_monitor_missed`,
`the_status_always_shows_a_change_the_monitor_missed` — falliscono tutti sul codice di `a816f44`;
`every_git_ctrlgit_starts_ignores_the_fsmonitor` in `exec.rs`; `tests/status_choice.rs` rifatto
sullo sparse index.

### 39. La untracked cache non aggiornata: file fantasma con lo sparse index (S1, S2)

Trovato il 20/11/2026 dalla revisione `REVISIONE_VISTA_GIT_2026-11-20.md` (sezioni 1.1 e 4).
**Corretto.**

Dove: `git/status_choice.rs` e `repo::working_status` (il panino), `ops/git_view.rs`
(`refresh_git_view`), `app/git_view.rs` (la nota sopra il grafo), `PaletteCommand::RefreshGitView`,
menu *Repository*.

Il caso: con lo sparse index (`index.sparse`) `status_choice` cronometra la lettura in-process e
`git status` e usa la più veloce. git riusa l'elenco dei file non tracciati di una cartella finché
i suoi dati di stat non cambiano; un programma che rimette l'mtime della cartella (robocopy
`/DCOPY:T`, un archivio, `cp -a`; su Windows il ctime non conta e la dimensione di una cartella è
0) lascia la cache indietro: `git status` mostra `?? dir/old.txt`, che non esiste più, e nasconde
`dir/new.txt`. Quando vinceva git la lista di CtrlGit mostrava il file fantasma (e il vero una
lettura ogni venti); *Stage* sul fantasma → `fatal: pathspec ... did not match any files`,
*Discard* → nulla, in silenzio.

Canonico: solo `git status` usa la cache (`add -A`, `clean`, `stash -u`, `ls-files -o` guardano i
file), quindi nessuna perdita di dati; una cache che contraddice i file ha torto. git dal terminale
continua a sbagliare finché qualcosa non riscrive l'indice senza la cache.

Ora ogni lettura che cronometra git è un panino *in-process → git → in-process*: se le due
in-process sono uguali (nulla è cambiato nel frattempo) e git è diverso, git ha torto; per quel
repository non si usa più `git status` finché due panini di fila non lo trovano giusto (uno ogni
venti letture), e git non si usa mai da solo prima che un panino l'abbia trovato giusto. La
lettura mostrata è sempre quella in-process. Il log (`warn`) scrive le voci che ciascuno dei due
ha e l'altro no (al massimo 10 per parte). Il verdetto arriva alla UI in
`WorkingState::git_view_out_of_date` (fa parte del digest del refresh): una nota sopra il grafo,
*Git's view of the working tree is out of date*, con **Refresh Git's View** e *Dismiss*.
*Refresh Git's View* (anche nel menu *Repository* e nel palette, sempre disponibile con un
repository aperto: serve anche a git dal terminale, il cui monitor CtrlGit non usa) esegue `git -c
core.fsmonitor=false -c core.untrackedCache=false status --porcelain` **con** i lock opzionali
(`git_command` lascia vincere un `GIT_OPTIONAL_LOCKS` passato da chi chiama): l'indice si
riscrive senza l'estensione UNTR e senza il token del monitor, e il `git status` dopo li ricostruisce
dai file. Poi confronta di nuovo i due lettori e dice se git è ancora diverso (un altro git che
tiene `index.lock`). La configurazione dell'utente non cambia.

Costo (`bench_status` su `bench_repos.py sparse`, sparse index, 2 cartelle di 50, Linux, release,
mediana di tre giri alternati prima/dopo, con altre build in corso sulla macchina): la lettura
del refresh non cambia (100 000 file 31,8 → 31,3 ms, 600 000 file 47,8 → 46,8 ms, vince `git
status`); la media su 60 letture, che conta le letture di prova, sale perché la prova ora è
in-process + git + in-process invece di una sola in-process: 100 000 file 34,8 → 38,4 ms, 600 000
file 72,0 → 87,3 ms (una lettura in-process in più ogni venti, ~400 ms lì). Senza sparse index
nulla cambia (sempre in-process, nessun panino).

Test: `a_stale_untracked_cache_never_shows_even_with_git_timed_as_the_faster_reader`
(`tests/status_choice.rs`, 60 letture), `e2e_a_file_the_untracked_cache_missed_stays_listed`
(40 refresh) — falliscono entrambi sul codice di `97fee7c` (`dir/old.txt` alla prima lettura);
gli unit test di `Chooser` (`a_steady_disagreement_stops_git_until_two_sandwiches_in_a_row_agree`,
`a_disagreement_while_the_files_change_does_not_count`,
`git_never_reads_alone_before_a_sandwich_found_it_right`, …); `tests/refresh_git_view.rs`
(la cache e il monitor che non segnala nulla, riparati per git dal terminale; il verdetto
cancellato); `e2e_repository_health_refreshes_gits_view`,
`e2e_the_palette_refreshes_gits_view_for_git_in_a_terminal`,
`a_read_runs_without_optional_locks_unless_the_caller_asks_for_them`.

Da verificare su Windows e macOS: che rimettere l'mtime della cartella basti a lasciare indietro la
cache su NTFS e APFS (i test lo controllano come precondizione e falliscono se non succede).
Su NTFS (fase 5, Git for Windows 2.56) sì: con i flag di CtrlGit (`-uall`) e il monitor spento la
cache resta indietro, e `e2e_a_file_the_untracked_cache_missed_stays_listed` passa. Con il monitor
acceso (anche solo nella config globale dell'utente) il daemon invalida la cartella e la cache resta
giusta: per questo `a_stale_untracked_cache_never_shows_…` e i due test di `refresh_git_view.rs`
falliscono nella precondizione su una macchina con `core.fsmonitor=true` globale (i test core non
si isolano dalla config dell'utente; con `GIT_CONFIG_GLOBAL` vuoto passano). macOS da provare.

### 40. Discard di una cartella non tracciata che è un repository (S3)

Trovato il 20/11/2026 dalla revisione `REVISIONE_VISTA_GIT_2026-11-20.md` (sezione 2). **Corretto.**

Dove: `ops/index.rs` (`refuse_nested_repositories`, in `discard_files` e
`discard_unstaged_files`), `error.rs` (`AppError::Refused`), `app/prompt_modal.rs`
(`destructive_note`).

Il caso: una cartella non tracciata che contiene un `.git` (un repository clonato o creato
dentro un altro) è nella lista come `?? nested/`. Discard lanciava `git clean -fd --
:(literal)nested/`, che salta i repository annidati (serve `-ff`) ed esce con 0: CtrlGit scriveva
"Discarded 1 file(s)" e la cartella restava.

Canonico (verificato con git 2.56): `git clean -fd` non tocca un repository annidato, con o senza
commit, e non lo dice; `-ff` lo cancella con la sua storia. Client F e Client K non cancellano
repository annidati. Ora CtrlGit rifiuta prima di far partire git, senza toccare nulla della
selezione (nemmeno il Cestino): "'nested/' is a Git repository: CtrlGit does not delete
repositories. Delete it from the file manager if you mean to.", e con altri file selezionati
"Nothing was discarded: leave it out to discard the rest." È un rifiuto di CtrlGit, non un errore
di git: `AppError::Refused` si mostra senza "Git error:" ("Discard failed: 'nested/' is a Git
repository: …"). Basta un `stat` di `<percorso>/.git` per ogni percorso non tracciato, sul thread
del job. Non si propone `-ff`. *Discard all* (della lista o del grafo) non rifiuta: scarta il
resto e nomina il repository rimasto (caso 41).

Detto prima (decisione di Matteo): la conferma del Discard lo dice già, dalla lista che c'è (in
una lista di tutti i file non tracciati una cartella `?? nested/` è un repository), senza git:
"'nested/' is a Git repository: CtrlGit does not delete repositories, so this discard will be
refused. Leave it out, or delete it from the file manager." per il Discard di file, "… is a Git
repository and will be kept: …" per *Discard all* della lista e del grafo (`DiscardAll` porta i
repository visti al clic). Il rifiuto nel job resta per chi ha tolto la conferma.

Test: `a_discard_of_a_nested_repository_is_refused_and_says_why` (`tests/ops_workflows_e2e.rs`:
`discard_files` e `discard_unstaged_files`, con e senza `/`, da solo e con altri file, un
repository senza commit; nulla cambia, poi il resto si scarta; il messaggio comincia dal nome,
senza "Git error:"), `e2e_a_nested_repository_is_never_said_discarded` (le tre conferme lo dicono,
il testo finale nella barra di stato).

### 41. Stage, Unstage e Discard dicevano "fatto" senza guardare (S4, S2)

Trovato il 20/11/2026 dalla revisione `REVISIONE_VISTA_GIT_2026-11-20.md` (sezione 2). **Corretto.**

Dove: `app/action_check.rs` (`Expectation::unmet`), `JobFollowUp::Expect`,
`app/working_changes.rs` (`expect_after_job`, `settle_expectations`), `app/messages.rs`.

Il caso: dopo Stage, Unstage e Discard la UI scriveva "Staged N file(s)", "Unstaged N file(s)",
"Discarded …" appena git usciva con 0. git può uscire con 0 senza fare nulla: un file che il
monitor non ha visto (caso 37, ora impossibile per i comandi di CtrlGit), il file fantasma
della untracked cache (S2), un repository annidato (caso 40), un sottomodulo a un altro commit
(caso 42), un file riscritto da un altro programma fra l'azione e la lettura.

Canonico: git dice solo se il comando è fallito; il risultato si vede nello stato dopo. Ora il
job lascia cosa si aspetta (`JobFollowUp::Expect { kind, paths }`): dopo Stage e Stage All i
percorsi non sono più fra i non in stage; dopo Unstage e Unstage All non più fra quelli in stage;
dopo Discard e *Discard all* della lista non più fra i non in stage; dopo *Discard all changes* del
grafo in nessuna lista (conflitti compresi). Un percorso copre anche i file sotto di lui. Il
confronto avviene quando arriva lo stato del refresh che segue la coda dei job (non uno partito
prima: `expectations_due` si accende solo allo svuotarsi della coda), senza nessuna chiamata a
git, con una ricerca per file in lista (il file e le sue cartelle in una `HashMap` dei percorsi
attesi): 5 ms con 100 000 file in lista e due attesi, 30 ms con 100 000 attesi tutti rimasti
(release, Linux), solo dopo un'azione. Se qualcosa resta, il messaggio diventa un avviso in rosso:
"Not staged: git reported no error, but 'a.txt' still has unstaged changes (another program may
have changed it again)", "Not unstaged: git reported no error, but 'a.txt' is still staged", "Not
discarded: …". Un sottomodulo o un repository annidato rimasti dopo un Discard si dicono per
quello che sono (casi 40 e 42); se il resto è andato il messaggio resta di successo con ", but
…". Un job successivo sugli stessi percorsi sostituisce l'attesa di prima; un altro job locale
(tranne il commit, che non rimette file nelle liste) o un'azione git asincrona (pull, stash,
checkout) la cancellano: meglio un avviso perso che uno falso. Un Discard fallito è un errore
(`run_destructive` restituisce `Err`) e non arma il controllo.

Il caso C1 (Stage di un file che il filtro clean rende uguale all'indice) non dà l'avviso: git
aggiorna lo stat nell'indice e il file esce dalla lista, come dal terminale. Nemmeno l'Unstage di
un file senza nulla in stage: non è nella lista dei file in stage né prima né dopo.

Test: `app/action_check.rs` (unit: messaggi, cartelle, sottomoduli, repository, 100 000 file),
`e2e_actions_git_did_keep_their_message` (Stage, Unstage, Unstage di nulla, Stage All, Unstage
All, Stage seguito da Unstage, Discard: nessun falso allarme),
`e2e_staging_a_file_a_filter_makes_equal_to_the_index_is_no_alarm` (C1),
`e2e_a_discard_git_leaves_undone_says_so_instead_of_discarded` e
`e2e_a_nested_repository_is_never_said_discarded`, che falliscono sul codice di `97fee7c`.

### 42. Discard di un sottomodulo a un altro commit: git esce con 0 e non fa nulla

Trovato il 20/11/2026 durante la fase 3 della revisione `REVISIONE_VISTA_GIT_2026-11-20.md`.
**Corretto** il 21/11/2026 (decisione di Matteo: Discard lo rimette da solo al commit registrato,
superando quella della fase 3, che lo diceva soltanto).

Dove: `ops/submodule.rs` (`put_back_discarded_submodules`), `ops/index.rs` (`discard_files`,
`discard_unstaged_files`, `discard_unstaged_changes`, `discard_all`), nella UI
`app/prompt_modal.rs` (`submodules_note`, `discard_error`) e `app/action_check.rs`.

Il caso: un sottomodulo il cui HEAD è su un altro commit rispetto a quello registrato è nella lista
dei non in stage (` M deps/lib`). Discard dalla lista lancia `git restore --worktree --
:(literal)deps/lib` (o `restore --source=HEAD --staged --worktree`), che per un sottomodulo non
cambia il commit estratto ed esce con 0; anche `git checkout -- .` di *Discard all changes* lo
lascia. CtrlGit scriveva "Discarded 1 file(s)"; dalla fase 3 diceva "Not discarded: … which
Discard leaves alone" e rimandava a *Discard Submodule Changes*.

Canonico (git 2.56): `restore` e `checkout -- <path>` non muovono un sottomodulo senza
`--recurse-submodules`; lo rimette al commit registrato `git submodule update`. I client
(verificato sul codice o sulla documentazione il 21/11/2026):

- **Client K** (`extensions/git/src/repository.ts`, `clean`): un percorso che è un sottomodulo
  (da `.gitmodules`) va in `submodulesToUpdate` e riceve `git submodule update -- <paths>`, senza
  `--force` né `--recursive`, sia da *Discard Changes* sia da *Discard All Changes*. Nessun
  controllo prima: le modifiche dentro le protegge il rifiuto di git (o le porta sull'altro
  commit), i commit su nessun branch restano solo nel reflog senza dirlo.
- **Client F** (`app/src/lib/git/submodule.ts`, `resetSubmodulePaths`): `git
  --literal-pathspecs submodule update --recursive --force -- <paths>`; nessun controllo, e
  `--force` butta le modifiche dentro il sottomodulo. Il sottomodulo non va nel Cestino.
- **Client A** (documentazione *Submodules*): un sottomodulo "Out of sync" si risolve con
  *Commit Changes* o *Discard Submodule Changes*, che lo riporta al commit registrato; avvisa
  "A submodule has changes that will be lost" su *Discard all changes* e reset, e chiede prima
  di lasciare un commit su nessun branch.
- **Client B**: le note di rilascio dicono "Allow to discard submodule changes" e "Reset --hard must
  update submodules" (1.69); il comando non è documentato.
- **Client C**: Discard di un puntatore di sottomodulo non lo rimette (segnalazione sul forum
  del 2020, nessuna correzione nel changelog fino alla build 2136).

Tutti quelli che lo fanno (Client K, Client F, Client A) lo fanno col Discard stesso, singolo e di
tutto; si dividono su cosa proteggere, e lì vale la regola di CtrlGit di non perdere dati (le
guardie di D3 della revisione vista git): nessun `--force`, e prima di aggiornare si guarda.

Ora ogni Discard di file (uno, *Discard all* della lista, *Discard all changes* del grafo), dopo
il suo restore, rimette i sottomoduli spostati fra i percorsi al commit dell'indice (quello in
stage, se c'è; per *Discard all changes* quello di `HEAD`) con un solo `git submodule update
--checkout -- <percorsi>` (`--checkout`: anche con `submodule.<name>.update` diverso, come
*Discard Submodule Changes*). Resta dov'è, e lo si dice, un sottomodulo con modifiche non salvate
(git le porterebbe sull'altro commit o rifiuterebbe), con commit che nessun branch, tag o branch
remoto raggiunge (solo il reflog li terrebbe), con un merge, rebase, cherry-pick o revert in corso
o in conflitto qui: il resto si scarta e l'errore (`AppError::PartlyDone`, mostrato così com'è, in
rosso) dice "Discarded the other changes (in the Recycle Bin), but could not put submodule
'deps/lib' back at the commit this repository records: it has uncommitted changes in 1 file.
Discard Submodule Changes in its sidebar menu shows what it holds and puts it back."; se non c'era
altro, `AppError::Refused` ("Discard failed: Could not put submodule 'deps/lib' back …"). I file
non tracciati del sottomodulo li protegge git (`checkout` rifiuta di sovrascriverne uno); un
aggiornamento che git rifiuta o fa a metà (un file in uso, caso 43) è detto allo stesso modo.
La conferma lo dice prima, dallo stato della barra laterale (nessun git): "Submodule 'deps/lib'
goes back to the commit this repository records (not to the Recycle Bin); with commits on no
branch it stays where it is, and the status bar says so." (con il branch che lascia, se ne ha
uno), oppure "… has uncommitted changes, so it stays at its commit: Discard Submodule Changes …";
la frase del Cestino non promette nulla per un sottomodulo, che non ci va (`changed_files` usa
`--ignore-submodules=all`).

Costo: senza `.gitmodules` nessuno (una `stat`). Altrimenti i percorsi di `.gitmodules` letti in
process, e solo se uno è sotto i percorsi scartati un `git diff --name-only` di quei sottomoduli
(segue `submodule.<name>.ignore`: uno che la lista non mostra resta com'è); solo per quelli
cambiati la lettura di *Discard Submodule Changes* (tre o quattro git). Il Discard di un file
del repository con un sottomodulo accanto non lancia nessun git in più (test).

Il controllo dopo l'azione (caso 41) resta: la lista mostra un sottomodulo solo se è a un altro
commit (`--ignore-submodules=dirty`), e uno ancora lì dopo un Discard riuscito è stato spostato
di nuovo: "Not discarded: 'deps/lib' is a submodule still at another commit (another program may
have moved it again): Discard Submodule Changes in its sidebar menu puts it back at the commit
this repository records". Un Discard che non ha potuto aggiornarlo è un errore e non arma il
controllo.

Test (`tests/submodule_management.rs`):
`every_discard_puts_a_submodule_at_another_commit_back_at_the_recorded_one` (git da solo non lo
muove; Discard, *Discard all* della lista, *Discard all changes*; il puntatore in stage resta in
stage), `a_discard_keeps_a_submodule_with_uncommitted_changes_where_it_is_and_says_why` (col file
accanto, da solo, *Discard all changes*; un file non tracciato non lo ferma),
`a_discard_keeps_a_submodule_with_a_commit_no_branch_has_and_says_why` (e su un branch va, il
branch resta), `a_discard_leaves_a_submodule_the_ignore_setting_hides_and_costs_nothing_without_one`;
e2e `e2e_discard_and_discard_all_put_a_submodule_at_another_commit_back` (le tre conferme e i tre
Discard), `e2e_a_discard_git_leaves_undone_says_so_instead_of_discarded` (la conferma e il
messaggio di un sottomodulo con modifiche), unit
`a_discard_names_a_submodule_and_a_nested_repository_for_what_they_are`.

### 43. Un checkout con un file in uso: git esce con 0 a metà (W1)

Trovato il 20/11/2026 dalla seconda passata di `REVISIONE_VISTA_GIT_2026-11-20.md` (sezione 3.1).
**Corretto.**

Dove: `ops/partial.rs` (`checkout_step`, `files_git_could_not_update`), `ops/branch.rs`
(`checkout`, `create_branch`, `reset_branch_to_remote`, `checkout_with_autostash`),
`ops/undo.rs` (`reverse_checkout`), `bisect.rs`, `forge.rs` (pull request), `ops/submodule.rs` e
`ops/conflict.rs` (`submodule_update_step`), `git/exec.rs` (`git_exec_env_with_stderr`), nella UI
`app::failed`, `app::submodules_after` e `messages.rs`.

Il caso: su Windows un file aperto da un altro programma senza condivisione in cancellazione
(Excel, Visual Studio, un antivirus) non si può sostituire. Git for Windows chiede "Unlink of file
failed. Should I try again?" solo con un terminale (o `GIT_ASK_YESNO`); quello di CtrlGit non ce
l'ha, quindi git risponde no e prosegue come git su Linux con la cartella in sola lettura.
CtrlGit diceva "Checked out 'other'", e la lista mostrava ` M dir/b.txt`: una "modifica" che
annulla il commit del branch, che *Stage all* e un commit avrebbero registrato.

Canonico (git 2.56, cartella in sola lettura): `git checkout <branch>`, `git switch`, `checkout
-b`, `checkout --detach`, `bisect start`/`good`/`bad`/`skip`/`reset` escono con **0**, HEAD
spostato, e su stderr `error: unable to unlink old '<file>'` (file da sostituire), `error: unable
to create file <file>: <motivo>` (file nuovo), `warning: unable to unlink '<file>'` (file che il
branch cancella, che resta come non tracciato); in git ci sono anche `unable to write file` e
`failed to remove`. Si fermano invece con un errore e senza spostare HEAD: `merge --ff-only`,
`reset --keep` e `--hard`, `cherry-pick`, `rebase`, `restore`, `checkout -- <file>` (255),
`checkout --ours`/`--conflict=merge` (255), `clean`, `stash branch` (128, lo stash resta),
`worktree add` (128, la cartella viene tolta). `reset --keep` dopo un checkout a metà invece
**passa** se il file non cambia fra i due commit: *Reset Local to Here* avrebbe spostato il
branch tenendo la "modifica".

Ora ogni checkout che CtrlGit esegue passa da `ops::checkout_step`, che legge lo stderr di un
successo (`git_exec_env_with_stderr`; gli altri chiamanti di `git_exec` non cambiano): se git
nomina file che non ha potuto aggiornare, l'azione è un errore `AppError::PartlyDone` che dice
cosa è stato fatto e quali file mancano: "Switched to 'other', but 'dir/b.txt' could not be
updated: another program may have it open. Close it, then use Discard on that file to bring the
branch's version." (fino a tre file per nome, poi "and N more files"; "commit's version" per un
commit, un tag o un passo di bisect). I percorsi dentro la cartella di git (un lock, un file
temporaneo) non contano. Dove serve, l'azione si ferma lì: *Reset Local to Here* non sposta il
branch ("'other' was not reset to 'origin/other'."), il checkout di un branch remoto non viene
ritentato senza `--track`, quello con autostash rimette le modifiche come dopo un checkout e lo
dice. Il gh/glab/az di *Checkout* di una pull request gira con `english_messages` e il suo stderr
è letto allo stesso modo. Nella UI il messaggio si mostra così com'è (non "Checkout failed: …"),
come errore (`is_failure_status`), e i sottomoduli seguono il commit come dopo ogni checkout
(*Update submodules after checkout*).

Test (`tests/file_in_use.rs`; cartella in sola lettura su Linux e macOS, saltati da root; su
Windows il file aperto con la sola condivisione in lettura):
`a_checkout_that_cannot_update_a_file_is_an_error_that_names_it` (HEAD, il file, lo stato, e il
Discard che porta la versione del branch),
`a_checkout_names_every_file_it_could_not_create_replace_or_delete`,
`a_new_branch_switched_to_with_a_file_in_use_is_an_error`,
`a_remote_branch_checked_out_with_a_file_in_use_is_an_error`,
`a_commit_checked_out_with_a_file_in_use_is_an_error_about_its_version`,
`reset_local_to_remote_stops_after_a_checkout_with_a_file_in_use`,
`an_undone_checkout_with_a_file_in_use_is_an_error`,
`an_autostashed_checkout_with_a_file_in_use_brings_the_changes_back_and_says_so`,
`a_bisect_step_with_a_file_in_use_is_an_error`,
`a_pull_request_checked_out_with_a_file_in_use_is_an_error` — falliscono tutti sul codice di
`97fee7c`; i messaggi di git in `ops::partial::tests`; e2e
`e2e_a_checkout_with_a_file_in_use_says_so_and_does_not_report_success`.

Sottomoduli. `git submodule update` fa un checkout in ogni sottomodulo ed esce con **0** allo
stesso modo (git 2.56: `Submodule path 's1': checked out '<commit>'` su stdout, `error: unable to
unlink old 'dir/b.txt'` su stderr, il percorso relativo al sottomodulo e senza dire di quale).
Ogni `submodule update` di CtrlGit (*Update Submodule*, *Update All Submodules*, l'aggiornamento
dopo un checkout, *Update from Remote*, *Discard Submodule Changes*, *Use this version* su un
conflitto di sottomodulo, l'inizializzazione e i sottomoduli di un worktree nuovo) passa da
`ops::submodule_update_step`: "Checked out submodule 's1', but 'dir/b.txt' in it could not be
updated: another program may have it open. Close it, then open submodule 's1' and use Discard on
that file to bring the commit's version." quando git ne ha aggiornato uno solo, altrimenti "…'dir/b.txt'
in one of them … open the submodule that lists it as changed …"; sul conflitto si aggiunge che è
risolto con quel commit. Con `submodule.recurse` il checkout stesso aggiorna i sottomoduli e, con
un file in uso, lascia il sottomodulo dov'era e scrive `error: Submodule 's1' could not be
updated.` dopo i file (relativi al sottomodulo): il messaggio nomina 's1', non 'dir/b.txt' come
se fosse del repository, e (fase 6) lo dice come sottomodulo, con il rimedio giusto: "Switched to
'next', but submodule 's1' could not be updated: another program may have a file in it open.
Close it, then use Discard Submodule Changes in the submodule's sidebar menu to bring the
branch's version." (prima: "use Discard on that file", che su un sottomodulo non fa nulla, caso
42; `submodules_git_could_not_update`; test
`a_submodule_left_by_a_recursive_checkout_is_said_as_a_submodule` e
`a_checkout_with_submodule_recurse_names_the_submodule_it_could_not_update`, che ora prova anche
il rimedio). Dopo un checkout a metà l'aggiornamento automatico dei sottomoduli parte
lo stesso (HEAD si è spostato) e il suo esito si aggiunge al messaggio del checkout, che resta un
errore. Test: `a_submodule_update_that_cannot_update_a_file_is_an_error_that_names_the_submodule`
(HEAD del sottomodulo, il file, e il Discard nel sottomodulo),
`a_submodule_update_after_a_checkout_with_a_file_in_use_says_in_one_of_them`,
`a_submodule_conflict_resolved_with_a_file_in_use_is_an_error_that_says_it_is_resolved`,
`a_checkout_with_submodule_recurse_names_the_submodule_it_could_not_update`,
`a_submodule_discard_or_update_from_its_remote_with_a_file_in_use_is_an_error` — falliscono tutti
senza `submodule_update_step`; e2e
`e2e_the_submodules_follow_a_checkout_with_a_file_in_use_and_its_message_stays`.

Da verificare su Windows (fase 5): che Git for Windows senza terminale si comporti così con un
file aperto davvero, e i suoi testi. Verificato (Git for Windows 2.56, file aperto con
`FileShare.Read` come lo apre Excel): `git checkout other` esce con 0, HEAD su `other`, ` M dir/b.txt`,
stderr `error: unable to unlink old 'dir/b.txt': Invalid argument`; un file che il branch cancella dà
`warning: unable to unlink 'dir/b.txt': Invalid argument` e resta non tracciato; `stash push` salva lo
stash ed esce con 128 come su Linux; `reset --hard` esce con 128. Le frasi sono quelle che
`ops/partial.rs` riconosce, e i dieci test di `tests/file_in_use.rs` che arrivano al file in uso
passano su Windows (gli altri otto falliscono prima, nella fixture: `\\?\C:\…` passato come URL a
`git clone` e `submodule add`; corretto nella fase 5).

**Fase 5 — prima di arrivarci, Git for Windows chiede** (decisione di Matteo, 20/11/2026). Ogni git
che può chiedere (`askpass::let_git_ask`) ha CtrlGit in `GIT_ASK_YESNO` e un nome per il comando
(`CTRLGIT_ASKPASS_COMMAND`); `forbid_prompts` toglie tutti e due, quindi un git in background
risponde ancora no da solo. Le domande (verificate con Git for Windows 2.56: "Unlink of file
'dir/b.txt' failed. Should I try again?", "Deletion of directory '…' failed. …", "Rename from
'<assoluto>/.git/index.lock' to '<assoluto>/.git/index' failed. …") diventano
`PromptKind::Retry { path, folder, git_file }` e la finestra *File in Use*: **Retry** (`Enter`,
il client esce con 0 e git riprova), **Skip** (`Escape`, esce con 1: git va avanti come prima e la
correzione sopra lo dice), **Skip All** (no anche alle domande dopo dello stesso comando, senza
finestra: git chiede una volta per file). Il client non stampa nulla per queste domande: Git for
Windows passa il suo stdout a quello di git, che CtrlGit può leggere (trovato dal test: un "yes"
compariva nell'output del comando). Provato nella finestra vera: checkout con `dir/b.txt` aperto →
la finestra con il nome del file, file chiuso, *Retry* → "Checked out 'main'", file del branch,
lista pulita. Test: `git_for_windows_asking_to_retry_on_a_file_in_use_is_recognised`,
`a_retry_is_answered_yes_and_a_skip_fails` (unit), `a_retry_on_a_file_in_use_is_asked_in_ctrlgit_and_answered_by_the_exit_code`
(l'eseguibile vero, ogni sistema), `a_checkout_with_a_file_in_use_is_finished_once_the_file_is_closed_and_retried`
(Windows, file aperto davvero: Retry finisce il checkout, Skip dà l'errore di prima),
`e2e_a_file_in_use_asks_to_retry_and_skip_all_answers_the_rest_of_its_command`.

### 44. Uno stash salvato ma detto fallito (W2)

Trovato il 20/11/2026 dalla seconda passata di `REVISIONE_VISTA_GIT_2026-11-20.md` (sezione 3.1).
**Corretto.**

Dove: `ops/stash.rs` (`stash_push_with_options`), `ops/branch.rs` (`checkout_with_autostash`),
`ops/partial.rs` (`stash_saved_but_not_cleaned`).

Il caso: `git stash push` con un file in uso crea lo stash, poi non riesce a riportare i file a
`HEAD` ed esce con 128 (`error: unable to unlink old 'dir/b.txt'`, `fatal: Could not reset index
file to revision 'HEAD'.`). CtrlGit mostrava l'errore di git: chi riprovava faceva un secondo
stash, e un pop dopo l'altro andava in conflitto con sé stesso. Niente si perdeva, ma il
messaggio era falso. Lo stesso per lo stash di un checkout con autostash, che diceva "Stashing the
changes failed".

Canonico: lo stash c'è (`stash@{0}` nuovo) e i file sono ancora modificati; `stash pop` invece si
ferma bene (lo stash resta).

Ora, quando git fallisce, `stash_push_with_options` confronta comunque `stash@{0}` con quello di
prima; se è nuovo: "The stash was saved, but git could not clean 'dir/b.txt' (in use by another
program): your changes are both in the stash and in the files." (senza file nominati, il motivo di
git fra parentesi). L'autostash aggiunge quale stash e che il checkout non è stato fatto. Test:
`a_stash_that_cannot_clean_the_files_says_it_was_saved` (uno stash solo, con la modifica, e il
file ancora modificato), `an_autostash_that_cannot_clean_the_files_says_where_the_changes_are`,
`a_stash_git_refuses_is_still_an_error_with_no_stash`.

### 45. CtrlGit proponeva il file system monitor che non usa

Trovato il 20/11/2026 dalla revisione `REVISIONE_VISTA_GIT_2026-11-20.md` (sezione 6, fase 4).
**Corretto.** (I numeri 40–44 sono delle fasi 3 e 3b.)

Dove: `ops/speedups.rs` (`RepoHealth::suggestions`, `SpeedupAction::All`, `config_origins`,
`write_fsmonitor`), `app/large_repo.rs`, `modals/command_palette.rs`, `settings/large_repos.rs`.

Il caso: *Repository Health* (la nota sopra il grafo, *Speed Up*, *Turn Them All On*) e il comando
*Git: Turn On File System Monitor and Untracked Cache* proponevano `core.fsmonitor=true` per i
repository grandi su Windows e macOS, anche a livello globale, dove accende il daemon in ogni
repository e sottomodulo. Dopo il caso 38 il git di CtrlGit non usa più il monitor: accenderlo non
aiuta CtrlGit e rende git dal terminale cieco su una modifica che il daemon perde (caso 37). La
scheda di Settings mostrava il valore ma non da dove veniva: il monitor acceso dall'installer di
Git for Windows (config di **sistema**) non si distingueva da quello scritto dall'utente.

Canonico (verificato con git 2.56): `git config --show-origin --show-scope --get-regexp` elenca
ogni valore con il file e lo scope (`system`, `global`, `local`, `worktree`, `command`), nell'ordine
in cui git li legge: vince l'ultimo. La config di sistema è dell'installazione di git
(`<Git>\etc\gitconfig`, `/etc/gitconfig`; `GIT_CONFIG_SYSTEM` la sposta), non dell'utente: si
spegne scrivendo `false` più in alto (globale o repository). Scalar e Git for Windows lo accendono
per scelta dell'utente; nessuna GUI lo accende da sola.

Ora `suggestions` non dà più il monitor (la variante `Speedup::FsMonitor` non c'è più, quindi
nemmeno `SpeedupAction::All` lo scrive); il comando della palette è *Git: Turn On Untracked Cache*
(solo `core.untrackedCache`, "The untracked cache is already on" quando è acceso). La scheda *File
System Monitor* di *Settings → Git & Identity → Large Repositories* mostra acceso/spento, il valore e
l'origine (letta con `config_origins` su un thread quando la pagina si apre e dopo ogni lettura
della salute, mai per frame), spiega la config di sistema e dice che CtrlGit non lo usa. *Turn Off
for This Repository* (e *Turn Off Globally* se viene dalla globale o dal sistema) non chiede nulla;
se il sistema lo accende, il messaggio lo dice e il file di sistema resta com'è. *Turn On for This
Repository…* / *Turn On Globally…* chiedono prima, con l'avviso e "Turn it on anyway?", e ci sono
solo se il git che CtrlGit usa (anche quello scelto in Settings) ha il daemon: lo dice lui,
`git version --build-options` con `feature: fsmonitor--daemon` (`ops::builtin_fsmonitor`, nello
stesso thread dell'origine). Prima decideva la piattaforma (`fsmonitor_unavailable`: solo Windows e
macOS, git 2.36), falso con git 2.56 su Linux, che il daemon ce l'ha (inotify). Un
`core.fsmonitor` configurato non si cambia mai da solo.

Test: `the_file_system_monitor_is_never_proposed` (piattaforma con il daemon simulata: falliva
con `[CommitGraph, Maintenance, FsMonitor, UntrackedCache]`),
`the_builtin_fsmonitor_is_read_from_the_build_options` (le due forme dell'output), `where_the_file_system_monitor_is_set_is_read_for_each_scope` (sistema con
`GIT_CONFIG_SYSTEM`, globale, repository, worktree; Turn Off con il sistema acceso; Turn On
globale sotto un `false` del repository) in `tests/speedups.rs`;
`e2e_the_palette_turns_on_the_untracked_cache_and_never_the_monitor`,
`e2e_the_file_system_monitor_card_shows_where_it_is_set_and_turns_it_off_without_asking`,
`e2e_turning_the_file_system_monitor_on_asks_first`,
`e2e_the_file_system_monitor_card_follows_what_this_git_can_do` (con il git della macchina: con
git 2.56 su Linux falliva, Turn On non c'era).

### 46. Un checkout annullato lascia il working tree a metà, e CtrlGit dice solo "cancelled"

Trovato il 20/11/2026 dalla fase 5 di `REVISIONE_VISTA_GIT_2026-11-20.md` (passata su Windows,
sezione 5, ultima riga). **Corretto nella fase 6 (21/11/2026)**: il lock, il messaggio e, dopo
un checkout, una finestra per rimettere o finire (decisioni di Matteo del 21/11; sotto, "Ora").

Dove: `git/exec.rs` (`cancellable`, che ferma git con il job object e `taskkill /T`),
`app/repo_work.rs`, `app.rs` (*Cancel* nella barra quando qualcosa gira), `app/messages.rs`
("… cancelled"), `ops/operation.rs` (`stale_lock_file`, `STALE_LOCK_AGE`).

Il caso (Git for Windows 2.56, NTFS, Defender attivo): un checkout di un branch che cambia 30 000
file dura 25 s. *Cancel* lo ferma uccidendo il processo: git non ha modo di pulire. Fermato dopo
5 s lascia:

- `.git/index.lock`: ogni comando che scrive l'indice fallisce ("Unable to create
  '…/index.lock': File exists"). CtrlGit offre di toglierlo solo dopo 30 s
  (`STALE_LOCK_AGE`), e dice che un altro programma potrebbe usarlo;
- HEAD ancora sul branch di prima (`main`): git sposta HEAD solo alla fine;
- **4 265 file già con il contenuto del branch nuovo**: nella lista sono 4 265 modifiche
  dell'utente (` M`) che non ha mai fatto. *Stage all* e un commit registrerebbero metà del
  branch nuovo su `main`;
- rifare il checkout non basta: git rifiuta ("Your local changes to the following files would be
  overwritten by checkout"), perché quei file non sono più quelli dell'indice.

La barra di stato dice "Checkout cancelled". Niente di tutto questo è detto.

Canonico: git dal terminale con Ctrl+C si ferma allo stesso modo (il segnale arriva al processo,
che non pulisce l'indice a metà di `unpack_trees`). Cosa fanno le altre GUI con un checkout
lungo non è stato verificato. Uscirne vuol dire scegliere: tornare al branch di prima (`git reset --hard` o *Discard
all*, che butta anche le modifiche vere dell'utente se c'erano: con *Checkout with autostash* sono
nello stash) o finire il checkout (`git checkout -f <branch>`, che butta le modifiche vere allo
stesso modo).

Proposta (da decidere):

1. **Il lock**: dopo un *Cancel* che ha fermato un git di CtrlGit, CtrlGit sa che il lock è suo
   (nessun altro git di CtrlGit gira nel repository, `repo_work` lo sa) e può toglierlo subito,
   senza aspettare 30 s e senza la frase "another program".
2. **Il messaggio**: dopo un checkout annullato (e un *Discard all*, un reset, un pull: ogni
   azione che riscrive file) un controllo senza git in più, come quello del caso 41, sullo stato
   del refresh che segue: se HEAD non si è mosso e ci sono file cambiati che prima non c'erano,
   "Checkout cancelled: git had already replaced N files, which now show as changes on 'main'.
   Discard All goes back to 'main'; Check Out 'other' Again finishes the checkout." Con
   l'autostash: "your own changes are in stash@{0}".
3. **Oppure** non offrire *Cancel* durante un checkout (come le GUI che lo fanno in un colpo),
   lasciandolo per fetch, push, pull, clone, LFS, dove fermarsi non lascia file a metà.

Test da scrivere (su Linux con un checkout lento: un filtro `smudge` che dorme, così il cancel
arriva a metà; su Windows uguale): HEAD, il lock, i file; il messaggio; il lock tolto subito.

**Ora** (fase 6). Dove: `git/left_locks.rs` (nuovo), `git/exec.rs` (`git_exec_raw`,
`stopped_while_writing`), `app/action_check.rs` (`BeforeWrites`, `HalfDone`),
`app/working_changes.rs` (`remember_before_writes`, `writes_ended`, `settle_half_done`),
`app/messages.rs`.

- **Il lock.** Prima di avviare un git che si può annullare e che scrive l'indice o HEAD
  (`left_locks::writes_index`: checkout, switch, reset, restore, stash, merge, pull, rebase,
  cherry-pick, revert, am, apply, add, rm, mv, commit, read-tree, checkout-index, update-index,
  submodule, bisect, sparse-checkout, status, `lfs pull`/`checkout`), CtrlGit guarda se
  `index.lock` e `HEAD.lock` ci sono già (risolvere la cartella di git e due `stat`, solo per quei
  comandi e solo dentro un job o un'azione: nulla per le letture). Se *Cancel* lo ferma, toglie
  subito quelli che prima non c'erano, e quelli delle cartelle di git dei sottomoduli
  (`.git/modules/**`) scritti dopo l'avvio del comando (`submodule update`, un checkout con
  `submodule.recurse`); su Windows riprova per un secondo se il processo non ha ancora finito di
  uscire. È il lock di CtrlGit: le scritture di un repository girano una alla volta
  (`cancellable` gira dentro il suo write lock). Un lock che c'era già, o uno trovato dopo aver
  fermato un comando che non lo prende (un fetch: lo ha preso un altro programma nel frattempo),
  non si tocca. Su Linux e macOS git riceve prima `SIGTERM`, a cui di norma toglie da sé i suoi lock
  (i gestori dei file temporanei di git): il controllo allora non trova nulla. L'errore diventa "git was stopped while it was updating the files. Cancelled
  before it finished" (`stopped_while_writing`; `is_cancelled` resta vero).
- **Il messaggio.** Quando parte il primo job o la prima azione git di un giro in un repository,
  la UI tiene HEAD, il branch, quanti stash ci sono e l'insieme dei percorsi delle tre liste già
  in memoria (`BeforeWrites::of`; nessun git, nessuna lettura del disco; 100 000 file in lista:
  vedi i numeri nel piano). Se un comando del giro è stato fermato mentre scriveva, sullo stato
  letto quando nel repository non gira più nulla (come il controllo del caso 41): HEAD uguale e
  file in lista che prima non c'erano → "Checkout cancelled: git had already changed 4265 files,
  which now show as changes on 'main'. Discard them to go back to where you were (your own
  changes are not among them)."; con l'autostash si aggiunge "Your own changes are kept in the
  stash 'CtrlGit autostash before checking out 'other''." (prima si perdeva anche questo: il
  messaggio diceva solo "Checkout cancelled" e il pop fallito restava muto); uno stash in più
  senza autostash (uno *Stash* fermato mentre rimetteva i file) → "git had already saved your
  changes in a stash (stash@{0}) and had not finished putting the files back: your changes are
  both in the stash and in the files." HEAD spostato: il comando aveva fatto la sua parte, resta
  "cancelled". Il file che git stava scrivendo quando è stato fermato può mancare (git toglie
  prima il vecchio): conta fra i cambiati.
- **Quali altri comandi.** Lo stesso controllo vale per ogni job e azione git, ma scatta solo se
  il comando fermato scriveva i file: i checkout di `ops::checkout_step` (branch, commit, tag,
  remoto, Undo/Redo, bisect, pull request), *Reset to Here* (`reset --hard`), il pull (il
  fast-forward o il merge), *Apply*/*Pop stash*, merge, cherry-pick e revert lasciano file nuovi
  con HEAD fermo; lo *Stash* lascia uno stash in più e i file rimessi a metà; *Discard all* toglie
  solo modifiche (niente di nuovo da dire: il lock ora si toglie). `submodule update`: il lock del
  sottomodulo si toglie, ma i file scritti dentro il sottomodulo non si vedono dalla lista del
  repository (`--ignore-submodules=dirty`): punto aperto nel piano.
- **Rimettere o finire** (scelta di Matteo, 21/11/2026, `app/half_done.rs`,
  `ops::put_back_half_done`). Dopo un checkout fermato a metà (un job con
  `JobFollowUp::Checkout`) con file scritti, la finestra *Checkout Cancelled* dice lo stesso
  messaggio e offre **Put Back 'main'** (solo quei file: `git restore --worktree` per quelli
  tracciati, dall'indice che git non ha ancora riscritto, e `git clean -f` per quelli che git aveva
  creato; mai nel Cestino, non sono lavoro dell'utente), **Finish Checking Out 'other'** (quei
  file rimessi, poi lo stesso checkout del pulsante della barra, con l'autostash come in Settings:
  le modifiche vere dell'utente seguono come in ogni checkout) e **Leave As Is** (`Esc`, la
  risposta sicura). Mai `checkout -f`. Per gli altri comandi fermati (reset, pull, stash) resta
  il messaggio.

Test: `tests/cancelled_checkout.rs` (`a_cancelled_checkout_leaves_head_and_no_lock_and_says_it_stopped_while_writing`:
filtro `smudge` che dorme 0,2 s per file, 40 file, cancel dopo tre; HEAD, nessun lock, i file
scritti, lo stato; `a_lock_another_program_took_while_a_command_that_does_not_write_ran_is_left_alone`),
`left_locks::tests` (un `HEAD.lock` che c'era prima resta), `action_check::tests`
(`a_cancel_that_left_files_written_says_how_many_on_which_branch`,
`a_cancelled_autostash_or_stash_says_where_the_changes_are`), e2e
`e2e_a_checkout_cancelled_halfway_says_what_git_had_already_changed` (Cancel dalla barra, il
messaggio, la modifica vera dell'utente non contata, nessun lock, poi *Finish Checking Out*: su
'slow', tutti i file, la modifica vera ancora lì), `e2e_put_back_after_a_cancelled_checkout_leaves_only_the_users_change`,
`put_back_half_done_touches_only_the_files_git_wrote` (core). Falliscono tutti sul codice di
`766be9b` (le funzioni nuove non ci sono; il lock restava).

### 47. CtrlGit proponeva l'untracked cache, che non usa

Trovato il 20/11/2026 dalla fase 5 di `REVISIONE_VISTA_GIT_2026-11-20.md` (sezione 6.3) e deciso
da Matteo il 21/11/2026. **Corretto nella fase 6.**

Dove: `ops/speedups.rs` (`Speedup`, `RepoHealth::suggestions`, `SpeedupAction::All`),
`modals/command_palette.rs`, `app/actions.rs`, `app/large_repo.rs`, `app/top_bar.rs`,
`settings/large_repos.rs`.

Il caso: la nota sopra il grafo di un repository grande, *Speed Up*, *Turn Them All On* e il
comando *Git: Turn On Untracked Cache* proponevano `core.untrackedCache=true`. Solo `git status`
la usa; CtrlGit legge lo stato dai file (in-process); su Windows con `core.fscache` non ha reso
nulla (96 contro 96 ms su 100 000 file, 294 contro 288 su 600 000, sezione 6.3); e quando resta
indietro (S2, sezione 1.1, riprodotto anche su NTFS) `git status` fuori da CtrlGit mostra un file
che non c'è e ne nasconde uno nuovo. È la stessa natura del monitor (caso 45), senza perdita di
dati.

Ora `Speedup::UntrackedCache` non c'è più: la nota e *Speed Up* propongono commit-graph e
manutenzione in background; *Git: Turn On Untracked Cache* è tolto dalla palette (nessun comando
nomina l'untracked cache o il monitor). La scheda *Untracked Cache* di *Settings → Large
Repositories* resta per accenderla e spegnerla a mano, con lo stato neutro (né spunta né avviso)
e il testo `UNTRACKED_CACHE_NOT_USED` (non proposta, solo `git status` la usa, nessun guadagno
misurato su Windows, una vecchia mostra un file che non c'è). Il tooltip di *Large Repository
Settings…* e la nota ("git log and the graph") non la citano più fra gli acceleratori.

Test: `neither_the_file_system_monitor_nor_the_untracked_cache_is_proposed` (falliva con
`[CommitGraph, Maintenance, UntrackedCache]`), `the_health_of_a_repository_says_what_it_has`,
`what_the_user_configured_is_never_proposed` in `tests/speedups.rs`;
`e2e_the_palette_turns_on_neither_the_untracked_cache_nor_the_monitor` (sostituisce
`e2e_the_palette_turns_on_the_untracked_cache_and_never_the_monitor`),
`e2e_a_large_repository_gets_one_note_that_speeds_it_up` (*Speed Up* lascia la chiave non
scritta), `e2e_large_repository_settings_name_the_keys_and_apply_them` (la scheda, il testo,
Turn On e Turn Off a mano).

### 48. Le conferme di *Delete Submodule* e *Discard Submodule Changes* non leggevano i file

Trovato il 21/11/2026 dalla fase 6 di `REVISIONE_VISTA_GIT_2026-11-20.md` (sezione 4: "le
conferme che dipendono dallo stato vanno costruite sulla lettura in-process"). **Corretto.**

Dove: `ops/submodule.rs` (`submodule_uncommitted`, `submodule_discard_preview`),
`app/submodules.rs` (`open_delete_submodule`, `render_delete_submodule`).

Verificato nel codice: *Discard all* (lista e grafo) costruisce la conferma dalla lista mostrata
(`discard_all_action`: `repo_state.working`, la lettura in-process dalla fase 2) e nessun'altra
conferma che dipende dallo stato legge il lettore scelto. Due eccezioni, corrette:

- *Delete Submodule* (`git submodule deinit -f`, che cancella la cartella qualunque cosa contenga)
  diceva il lavoro perso dai conteggi del refresh, che **non guarda dentro** un sottomodulo con
  `submodule.<name>.ignore = dirty` o `all` (e non conta i non tracciati con `untracked`): la
  conferma non diceva nulla e la modifica spariva con la cartella. Ora la finestra legge il
  sottomodulo quando si apre, su un thread (`submodule_uncommitted`: `repo::working_status` del
  sottomodulo, cioè i file, qualunque sia `ignore`), e mostra "Reading what 'deps/lib' holds…"
  finché non ha la risposta.
- *Discard Submodule Changes…* elencava cosa butta con un `git status --untracked-files=normal`
  dentro il sottomodulo: con l'untracked cache indietro un file non tracciato mancava dalla lista,
  e `git clean` (che non usa la cache) lo cancellava. Ora legge con `repo::working_status`, come la
  lista delle modifiche (i non tracciati uno per uno, come `-uall`).

Test: `e2e_deleting_a_submodule_set_to_ignore_its_changes_still_says_what_is_lost` (fallisce sul
codice di `766be9b`: nessun avviso), `e2e_delete_submodule_takes_it_out_and_stages_the_change`
(aspetta la lettura), `tests/submodule_management.rs` (l'anteprima).

### 49. Drop di commit dal grafo: un merge nel tratto verrebbe appiattito

Deciso il 25/11/2026 per la fase 2 di `PIANO_DISCARD_DROP_HOOKS.md` (drop di uno o più commit dal
grafo, `interactive_rebase::drop_commits`). **Rifiutato con il motivo, mai appiattito.**

Dove: `interactive_rebase.rs` (`drop_plan`, `drop_commits`), `ops/undo.rs` (`before_drop`).

Cosa fa git: `git rebase -i <base>` senza `--rebase-merges` toglie dal todo i merge del tratto e
ripete i commit del ramo unito come commit normali. Riprodotto con git 2.56:

```sh
git init -q -b main m && cd m
echo 1 > f && git add f && git commit -qm one
echo x > x && git add x && git commit -qm two
git switch -qc side HEAD~1 && echo s > s && git add s && git commit -qm side
git switch -q main && git merge -q -s ours --no-edit side
echo y > y && git add y && git commit -qm after
GIT_SEQUENCE_EDITOR="sed -i 's/^pick \(.*\) two/drop \1 two/'" git rebase -i HEAD~3
git log --oneline --graph   # after, side, one: il merge non c'è più
git ls-files                # f s y: il file `s`, che il merge -s ours lasciava fuori, ora c'è
```

Con `--rebase-merges` git rifà il merge: un merge `-s ours` o risolto a mano cambierebbe i file in
silenzio (lo stesso motivo per cui il reword non usa il rebase, punto 22). Per questo il drop
rifiuta, prima di far partire git e con una frase, un merge tra i commit scelti ("dropping a merge
is not offered") o dopo il più vecchio di essi ("…is a merge: dropping them would replay it and
could change what it resolved"), e suggerisce Revert, che tiene la storia. Il menu lo dice già
per un merge selezionato tra le righe caricate.

Gli altri casi, ognuno con un test in `tests/drop_commits.rs`: commit in mezzo e non contigui (un
solo `rebase -i --autostash`, i rami impilati si spostano con `update-ref`); punta o tutti i commit
fino a HEAD: niente da ripetere, `git reset --keep` alla base (tiene le modifiche locali, rifiuta
senza cambiare nulla quando toccano gli stessi file; quel che era in stage torna fuori stage, come
con `--autostash`); conflitto: il rebase resta in corso e il pannello dice *Drop Conflicts*
(marcatore `rebase-merge/ctrlgit-drop`, rimosso da git con il rebase); tutti i commit del ramo, HEAD staccato, operazione in corso,
commit non sul ramo: rifiuto. Le voci del reflog si chiamano `ctrlgit-drop` (`GIT_REFLOG_ACTION`):
Undo riconosce il drop e rimette il ramo dov'era con `reset --keep` (mai `--mixed`, che lascerebbe
le modifiche dei commit tolti nella working tree come se fossero dell'utente), Redo lo rifà.

Trovati dalla contro-revisione e corretti prima del commit: (a) `git rebase --autostash` esce con 0
anche quando rimettere le modifiche va in conflitto (file `UU`/`DU`, modifiche lasciate nello
stash, detto solo su stderr): CtrlGit diceva "Dropped" (e l'editor di rebase "completed"); ora è
un `AppError::PartlyDone` che nomina i file e lo stash, e Undo con file in conflitto lo dice invece
del testo grezzo di git. (b) Il marcatore `ctrlgit-rebase/drop` lasciato da un drop interrotto da
terminale faceva chiamare *Drop Conflicts* un rebase successivo: ora contiene tip e base e vale
solo se coincidono con `rebase-merge/orig-head` e `onto`. (c) Il percorso `reset --keep` non
spostava i rami impilati (il rebase sì): ora li porta alla base con `update-ref`; Undo rimetteva
solo il ramo corrente, e la guida lo diceva. **Rivisto il 26/11/2026** (code review del 25/11, B2,
scelta di Matteo): Undo e Redo riportano anche i rami impilati che il drop ha spostato
(`ops/undo.rs`, `branches_moved_along`). Un ramo è del drop se la sua ultima voce di reflog è lo
spostamento, con il soggetto esatto (`ctrlgit-drop` sul percorso `reset --keep`; sul percorso
rebase git scrive per gli `update-ref` sempre `rewritten during rebase`, qualunque
`GIT_REFLOG_ACTION`: verificato con git 2.56; un ramo che era estratto durante un drop o un Undo ha
invece `…: updating HEAD` e non conta), scritta entro 60 secondi dalla voce del ramo estratto che si
annulla (lo spostamento di un drop precedente non conta: la contro-revisione l'ha trovato con un
ramo impilato in un drop di un altro ramo), se è ancora dove il drop l'ha lasciato, se la posizione
di prima è nella storia del ramo prima del drop e se non è estratto in un altro worktree; i candidati sono solo i rami tra la merge base delle due punte e la punta attuale
(`for-each-ref --contains <base> --merged <punta>`), poi `update-ref <ref> <prima> <dopo>`, che non
tocca un ramo mosso nel frattempo. Undo e Redo scrivono `ctrlgit-undo reset keep` /
`ctrlgit-redo reset keep` anche nel reflog dei rami impilati, e il passo successivo li riconosce
allo stesso modo. Un ramo impilato che `update-ref` non sposta (un lock) è detto nel messaggio
dell'Undo, che non fallisce: HEAD è già tornato. Un ramo senza reflog (`core.logAllRefUpdates=false`
alla sua creazione) resta dove il drop l'ha messo. Test: `undo_of_a_drop_puts_a_stacked_branch_back_too`,
`undo_of_a_reset_drop_puts_a_stacked_branch_back_too`,
`undo_of_a_drop_leaves_a_branch_it_did_not_move_or_moved_since`,
`undo_and_redo_of_a_drop_move_back_only_what_it_moved`,
`undo_of_a_drop_says_a_stacked_branch_it_could_not_move_back`. (d) La conferma ripianificava su qualunque ramo fosse
attivo: `drop_planned` rifiuta se ramo o tip sono cambiati. (e) Una selezione di centinaia di
commit superava la riga di comando di Windows: argomenti a pezzi da 200. (f) Code review del
25/11, M7: con file in conflitto e nessuna operazione in corso (uno stash applicato in conflitto)
git rifiuta il drop (`--autostash`, `reset --keep`) solo dopo la domanda: `drop_plan` lo rifiuta
prima ("resolve or undo the conflicts first", i file non uniti letti in process, sul thread della
domanda) e la palette non lo offre. Test `a_drop_is_refused_before_the_question_while_files_are_in_conflict`,
`e2e_drop_is_not_offered_while_a_stash_apply_left_conflicts`.

Test: `a_merge_in_the_range_or_selected_is_refused_never_flattened`,
`changes_that_clash_with_the_result_are_said_and_kept_in_the_stash`,
`a_drop_answered_after_the_branch_changed_is_refused`,
`hundreds_of_commits_are_dropped_with_commands_that_fit_any_command_line`,
`undo_puts_the_dropped_commits_back_and_redo_drops_them_again`,
`e2e_commits_dropped_from_the_commit_menu_ask_first_and_undo_puts_them_back`.

### 50. Un repository embedded a un altro commit: nascosto dalla lista, e detto scartato

Un repository registrato senza voce in `.gitmodules` (`git add <cartella>`, *Stage as Embedded
Repository*) con il suo HEAD a un altro commit: `git status --ignore-submodules=dirty` dice ` M emb`
(git confronta ogni gitlink con l'HEAD del repository nella cartella, `ce_compare_gitlink`), la
lettura in process no: gitoxide guarda solo i sottomoduli che `.gitmodules` dichiara. La lista non
lo mostrava, e *Stage all* (`git add -A`) metteva in stage il suo commit nuovo senza averlo mai
mostrato. Discard e *Discard all* lanciavano `git restore`, che lo lascia dov'è ed esce con 0
(`git submodule update` non conosce un gitlink senza `.gitmodules`), e dicevano *Discarded*.

Ora (piano dopo la review del 25/11, fase 2): la lettura in process confronta anche i gitlink non
dichiarati con l'HEAD del loro repository (uno che non si legge è invariato, come per git, tranne un
formato che git legge e gitoxide no, reftable e SHA-256: allora legge git); ogni discard, dopo i
comandi di git, nomina quelli rimasti a un altro commit e il commit da estrarvi (`Refused` "Nothing
was discarded" se erano tutto ciò che aveva, altrimenti `PartlyDone`), senza muovere nulla dentro:
git non lo fa, e nessuna GUI. *Stage all* prende il suo commit, come `git add -A`, ora che la lista
lo mostra (Matteo, 26/11/2026). Test: `an_embedded_repository_at_another_commit_is_listed_as_git_status_lists_it`,
`a_discard_says_an_embedded_repository_at_another_commit_stays_where_it_is`,
`an_embedded_repository_left_by_a_discard_is_named_in_both_modes`,
`e2e_an_embedded_repository_at_another_commit_is_listed_staged_and_never_said_discarded`.

### 51. Rimettere un sottomodulo al commit registrato: ciò che git cancella o riscrive senza dirlo

`git submodule update --checkout` (ogni discard che rimette un sottomodulo, `ops::put_submodules_back`)
prende per sacrificabile tutto ciò che è ignorato. Provato con git 2.56, il 02/12/2026: dove il
commit registrato ha un file `b` e il sottomodulo ha una cartella ignorata `b/` con dentro un
repository (`b/n/.git`, con commit suoi), il checkout cancella la cartella con tutta la storia di
quel repository ed esce con 0; dove il commit ha `c/x` e `c/` è un repository ignorato con il suo
`x`, lo riscrive. Con un repository non ignorato git invece rifiuta (*untracked working tree
files would be overwritten*), dopo che CtrlGit aveva già messo nel Cestino i file ignorati. E
quando il commit registrato non è ancora nel clone del sottomodulo, `submodule update` lo scarica e
scrive i suoi file sopra quelli ignorati dell'utente, che nessuna anteprima poteva leggere prima.
Un discard di file (*Discard*, *Discard all*, *Discard all changes*) rimetteva il sottomodulo nello
stesso modo, riscrivendo un `cfg` ignorato dove il commit ne ha uno (classe 1 del generatore di
invarianti, `0x4f105aa64dd59803`). Nessuna GUI controlla: Client K, Client F e Client A
lanciano `submodule update` e basta.

Ora una regola sola (`read_going_back` in `ops/submodule.rs`, letta da ogni anteprima di un
sottomodulo che torna indietro): i file che il commit registrato scrive sono guardati sul disco
(un `lstat` ciascuno); una cartella al loro posto che contiene un repository a qualsiasi
profondità (la regola del restore, `holds_a_repository_at`), o un repository dell'utente sopra un
file che c'è, è nominata, e *Discard Submodule Changes* rifiuta prima di toccare indice o Cestino,
come il restore rifiuta una cartella con un repository dove va un file. Un commit registrato che
non c'è rifiuta allo stesso modo e dice di aprire il sottomodulo e fare *Fetch* (Matteo,
02/12/2026: rifiutare invece di scaricare prima di chiedere; vale anche a Cestino spento, perché
senza il commit nemmeno un repository di mezzo si può vedere). Un discard di file lascia il
sottomodulo al suo commit in questi tre casi, e anche quando tornare indietro riscriverebbe un suo
file ignorato, e lo dice con il motivo (`why_a_submodule_stays`): *Discard Submodule Changes*
nomina quei file e li mette nel Cestino. La domanda dei discard lo dice prima (`submodules_note`).

Lo stesso giorno, la classe 12 (`0x35cd862575dca3bd`): un sottomodulo spostato con `git mv` il cui
`.git` nomina una Git directory che non c'è. *Discard all changes* toglie lo spostamento con `git
reset`, la cartella nuova diventa non tracciata, e `git clean -fd` la cancellava (per git non è un
repository) con tutti i suoi file, senza nominarli. Ora la cartella di un gitlink che l'indice
aggiunge e che `HEAD` non ha, con un `.git` che git non apre, è tenuta fuori dal clean e nominata
(`Guard::keep_gitlinks_git_would_delete`), come ogni repository rotto fra i non tracciati.

La contro-revisione ha trovato altre quattro perdite della stessa famiglia, corrette nello stesso
commit: un file del commit registrato sotto un file di un repository ignorato (`a/b/c` dove il
repository `a/` ha il file `a/b`: git lo cancella per fare la cartella; la regola guarda ora ogni
cartella sopra, non solo il percorso); con `submodule.recurse=true` il ritorno spostava anche i
sottomoduli annidati e ne riscriveva i file ignorati (ora `-c submodule.recurse=false`, che arriva
al checkout dentro il sottomodulo); la cartella di un sottomodulo spostato senza nessun `.git` ma
con file dell'utente (ora è ciò che sta dove l'indice aveva una voce, come una cartella dove c'era
un file aggiunto: nel Cestino prima, o tenuta a Cestino spento, e nominata); e, prima del primo
commit, un sottomodulo con il `.git` rotto (`read-tree --empty` e il clean: ora ogni gitlink
dell'indice conta come aggiunto).

Test: `discard_submodule_changes_refuses_to_go_back_over_an_ignored_repository`,
`a_submodule_discard_waits_for_the_recorded_commit_to_be_fetched`,
`a_discard_of_files_leaves_a_submodule_whose_going_back_writes_over_an_ignored_file`,
`discard_all_keeps_a_moved_submodule_whose_git_is_broken`,
`discard_submodule_changes_refuses_what_git_would_refuse_before_the_bin_takes_anything`,
`going_back_refuses_to_replace_a_file_of_an_ignored_repository_with_a_folder`,
`going_back_does_not_move_a_nested_submodule_with_submodule_recurse`,
`discard_all_names_a_moved_submodule_folder_with_no_git`,
`discard_all_before_the_first_commit_keeps_a_submodule_whose_git_is_broken`
(`tests/discard_invariants.rs`); i filtri delle classi 1 e 12 tolti da `KNOWN`.

### 52. Restore di un file marcato senza domanda; una domanda di git aperta per un comando finito

Il restore di un file (*Restore This Version*, *Restore Version Before This Commit*, *Take File
from Branch…*, i comandi `File:` della palette) chiedeva prima solo quando `git status` elencava
il file. Un file marcato *Skip Worktree* o *Assume Unchanged* non è mai elencato, cambiato o no, ma
`git restore --source=<rev> --staged --worktree` lo riscrive (provato con git 2.56, il 02/12/2026,
anche da `HEAD` per *Assume Unchanged*; il segno se ne va solo con una versione diversa da quella
dell'indice): la versione locale andava nel
Cestino, o persa a Cestino spento, senza domanda. Nessuna GUI guarda i segni (Client K, Client A,
Client B lanciano il checkout del file e basta). Ora la lettura della domanda (sul thread, con lo
stato: `ops::marked_paths`, l'indice in processo, +0,2 ms su 20 ms nel clone di Linux) dice se il
file è marcato, e allora chiede sempre, nominando il file e il segno. Lo stesso giorno, tre casi in cui il Cestino non prendeva ciò che il restore o il discard
riscrive: un link marcato *Assume Unchanged* (la lettura prendeva solo i file, come faceva per
*Skip Worktree* prima della fase 4), e, con `sparse.expectFilesOutsideOfPatterns=true`, ogni file
*Skip Worktree* fuori dai pattern, che la lettura in processo lasciava fuori mentre git tiene il
bit (`inproc::locally_marked_files` ora dà ciò che dà `git ls-files -v`); e, trovato dalla
contro-revisione (preesistente), un file *Skip Worktree* con una modifica in stage sotto una
cartella scartata: git lo salta solo se la versione di `HEAD` è quella dell'indice, altrimenti lo
riscrive, mentre la domanda lo diceva tenuto. Ora va come ogni file cambiato, nominato e nel
Cestino, anche fuori dai pattern di uno sparse checkout con `expectFilesOutsideOfPatterns=true`;
*Discard all changes* (`reset`, poi `checkout -- .`) lo lascia com'è, e resta tenuto, come un file
così che l'indice aggiunge (git lo tiene nell'indice e sul disco).

Il dialogo di una domanda di git (askpass) restava aperto dopo la fine del comando che l'aveva
posta: *Cancel* di un checkout fermo su *File in Use* (passata Windows del 26/11/2026, W5) lasciava
il dialogo sopra *Checkout Cancelled*, ad aspettare un git che non c'era più. Il client askpass,
fermato con il suo git (gruppo di processi su Unix, job su Windows), chiude la connessione; il
server ora la guarda mentre la domanda aspetta (`hang_up_of`) e la ritira
(`AskpassRequest::withdrawn`): il dialogo si chiude e la barra lo dice, una domanda in coda dietro
a un'altra non compare, una risposta data dopo non arriva a nessuno ed è cancellata dalla memoria.
Un cambio di repository lascia aperta la domanda di un comando che gira ancora, come prima.

Test: `e2e_restoring_a_file_marked_skip_worktree_or_assume_unchanged_asks_first`,
`e2e_a_restore_says_the_version_it_replaced_is_in_the_bin` (`app/e2e_tests/restore.rs`),
`a_restore_and_a_discard_bin_a_link_marked_assume_unchanged`,
`with_files_expected_outside_the_patterns_a_restore_bins_a_skip_worktree_file`,
`a_folder_discard_bins_a_skip_worktree_file_with_a_staged_change`
(`tests/discard_invariants.rs`), `a_question_is_withdrawn_when_its_git_is_cancelled`
(`apps/ctrlgit/tests/askpass.rs`), `e2e_a_question_of_git_closes_when_its_command_ends`
(`app/e2e_tests/remotes.rs`). Il repository rotto sotto una cartella dal nome non UTF-8 (voce della
roadmap) era già rifiutato dalla regola della fase 2 della review 2026-11-26
(`refuse_a_repository_not_utf8`): `every_discard_reaching_a_broken_repository_under_a_name_not_utf8_refuses`
(`tests/discard_protections.rs`) lo prova per ogni discard, la sua domanda, Cestino acceso e spento.

### 53. Rebase fermato (o file persi) da file non tracciati sulla sua strada

Caso reale di Matteo (2026-12-04): un ramo i cui primi commit tracciano una cartella (output di build)
che un commit successivo mette in `.gitignore` con `git rm --cached`; la cartella è ancora sul disco.
Rebase su un ramo che non la conosce: `git rebase` si ferma al primo commit che la traccia
("untracked working tree files would be overwritten by merge"), e si va avanti solo cancellandola;
Client A arriva in fondo e la lascia dov'era. Il risultato (commit, alberi) è identico nei due client.
Peggio, verificato con git 2.56: se anche la base ignora la cartella, git sovrascrive i file ignorati
al primo commit e li cancella a quello che smette di tracciarli, senza dire nulla; e un `.env`
ignorato che la base traccia viene sovrascritto dal template, perso.

Alternative valutate: `--autostash` salva solo i file tracciati; `git stash -u/--all` attraversa tutto
l'albero (un `node_modules` intero) e il pop fallisce su un percorso che il ramo ora traccia;
`git replay` (in memoria, sperimentale) non esegue hook né firma e non si ferma sui conflitti: un
rebase diverso da quello di git. Scelta: il comando resta `git rebase`, identico; prima di avviarlo
`ops::set_aside_for_replay` sposta in `.git/ctrlgit-set-aside/<n>/` i soli file non tracciati
(ignorati o no) nei percorsi la cui *ultima* modifica nei commit rigiocati è una cancellazione
(`git log --name-status` nell'ordine del rebase, `onto...branch` con `--cherry-pick
--right-only` come git, che salta i commit già applicati; per il piano interattivo, senza i drop): il
risultato non li traccia, git ci inciampa solo di passaggio. Un percorso che il risultato traccia
(la base lo aggiunge, un commit lo aggiunge per sempre) resta a git: rifiuto, o sovrascrittura di
un file ignorato, come in un checkout. La prima versione spostava anche quelli e li teneva da
parte: la contro-revisione l'ha bocciata come cambio di semantica, e su un file system
case-insensitive spostava file tracciati (`Readme.md` per `README.md`): ora il nome va confrontato
con l'elenco della cartella. Mai cartelle, file in repository annidati o sotto link simbolici,
né nulla con un'altra operazione in corso. `restore_set_aside` li rimette quando nessun rebase è
in corso (il job che l'ha finito, continue/skip/abort, o `settle_put_back` quando nulla di CtrlGit
gira nel repository, dopo un refresh che vede il rebase finire o la prima lettura), mai sopra un
file (hard link, che fallisce su un nome esistente) né attraverso un link o un sottomodulo; uno
che non può tornare resta là, nominato con la cartella (`PartlyDone`). Un lock per directory Git.
Una pull con rebase resta di git. Restano come in git gli scambi cartella/file (un file ignorato
dove un commit mette una cartella, o viceversa).

Test: `tests/rebase_untracked_in_the_way.rs`.

### 54. Hard Reset: una versione solo in stage con il file tornato com'è in `HEAD` (revisione della release del 06/12/2026, I1)

`git add f`, poi `f` riportato su disco al contenuto di `HEAD`: la versione in stage la tiene solo
l'indice, e `git reset --hard` la butta. La lettura del guard vedeva il lavoro da perdere con `git
diff HEAD` (il disco contro `HEAD`, che qui non vede nulla) e a parte le versioni in stage senza
file su disco: questa non cadeva in nessuna delle due, la domanda diceva "Nothing uncommitted is
thrown away" e, a conferma spenta, il reset partiva. Il blob restava solo fra gli oggetti
irraggiungibili. Ora `lost_staged` prende ogni versione in stage che nessun commit e nessun file su
disco tiene, purché il commit di destinazione non abbia proprio quella versione (allora il reset la
riscrive): il file sparito, tornato com'è in `HEAD`, o con un terzo contenuto (la contro-revisione:
il Cestino prendeva quello, la versione in stage andava persa senza nome; anche con
`diff.autoRefreshIndex=false`, che fa elencare a `git diff HEAD` un file solo toccato). Per
quest'ultimo caso il contenuto su disco si legge (`ls-files --stage` e `hash-object`) solo per i file
già nominati che hanno una versione in stage; dal minore 6 della stessa revisione è un `git diff` del
disco contro l'indice (per contenuto, con `diff.autoRefreshIndex=true`), letto in parallelo con le
altre tre letture del guard. Una voce di `git add -N` non tiene nulla e non è
nominata. La domanda dice "which no commit and no file on disk holds", il reset a conferma spenta
la rifiuta, uno chiesto senza nominarla si ferma (anche se la domanda nominava il file per il
disco). Test:
`a_staged_version_whose_file_is_back_at_head_is_named_and_not_lost_unasked`,
`e2e_hard_reset_names_a_staged_version_whose_file_is_back_at_head`.

### 55. Cancellare sul remoto un ramo già sparito cancellava il tag dello stesso nome (revisione della release del 06/12/2026, I3)

*Delete branch 'origin/b' on its remote* lanciava `git push origin --delete b`. Con il ramo `b` già
cancellato sul remoto (da un collega) e `origin/b` ancora qui, git 2.56 risolve `b` sul remoto come
`refs/tags/b` e cancella il tag; con ramo e tag tutti e due rifiuta ("matches more than one"). Ora
il push nomina `refs/heads/b`: il tag resta, e git dimentica solo `origin/b` qui ("deleting a
non-existent ref", esce con 0). Gli altri push che cancellano nominavano già il ref per intero (il
tag, `refs/tags/t`; il ramo di un worktree rimosso, `:refs/heads/b` con il lease). Test:
`deleting_a_remote_branch_or_tag_never_deletes_the_other_of_its_name`, con un remoto `file://`.

### 56. I lati di un conflitto scrivevano sopra il file senza Cestino (piano dei residui, fase 3, 06/12/2026)

*Use current/incoming version* (`git checkout --ours/--theirs`), *Keep base version* (`git
checkout-index --stage=1 --force`) e il lato che cancella (`git rm -f`) scrivevano sopra il file
com'era, anche una risoluzione fatta a mano a metà, e niente andava nel Cestino; *Restart Conflict
Resolution* chiedeva e diceva che il lavoro si perde. Provato con Git 2.56: `checkout --theirs` e
`checkout-index --force` cancellano anche una cartella al posto del file, con tutto ciò che
contiene, **anche un repository annidato con la sua storia**, e un file dove va una cartella del
percorso; `checkout --conflict=merge` di *Restart* fa lo stesso; `rm -f` rifiuta una cartella. Ora
passano dal guard: il file va nel Cestino prima (a Cestino acceso) quando il suo contenuto, letto
come git lo salva (`hash-object`, con i filtri), non è il lato tenuto (per *Restart*: nessuna
versione del conflitto); ciò che sta dove git scrive va nel Cestino, un repository lì fa rifiutare,
e a Cestino spento ogni cosa di mezzo fa rifiutare. A Cestino spento il lato scrive sopra il file
come git. Trovati per strada: *Restart* di un file cancellato da un lato chiamava `git checkout
--stage=2`, un'opzione che `git checkout` non ha (fallita in silenzio: il file restava
cancellato), ora `checkout-index --stage=N --force`; il messaggio dell'esito era sostituito da
"Repository refreshed"; il lato di un sottomodulo il cui checkout git fermava diceva solo l'errore
di git, con il conflitto già risolto nell'indice. Dalla contro-revisione: il lato che cancella un
sottomodulo faceva `git rm -f`, che toglieva il lavoro dentro il sottomodulo per sempre; ora `git
rm` senza `-f`, come git, che rifiuta finché c'è lavoro (anche solo file non tracciati). Un link
al posto di una cartella del percorso fa rifiutare (`git rm -f` cancellava il file dall'altra
parte del link). Un file uguale byte per byte a una versione non va nel Cestino (`hash-object`
con i filtri non legge l'indice come `git add`). Test: `tests/conflict_sides.rs`,
`restart_conflict_resolution_restores_staged_three_way_and_delete_modify_conflicts`,
`e2e_a_side_kept_over_a_changed_file_says_the_file_is_in_the_bin`,
`e2e_restart_conflicts_says_where_the_resolution_goes_and_bins_it`.

### 57. Un'estensione del repository che CtrlGit non conosce (piano della 0.31, fase 1, 08/12/2026)

Il guard prevede da sé che cosa git butterà; un'estensione (`extensions.*`) cambia come git salva
o legge il repository, e una che CtrlGit non conosce può fargli buttare ciò che la conferma non
nomina. Provato con Git 2.35.8 e 2.56.0 (`read_repository_format` in `setup.c`, letto dalla
`config` della cartella comune, senza `include`): con `core.repositoryFormatVersion` 1
un'estensione che git non conosce fa rifiutare ogni comando ("unknown repository extension
found": `status` e `reset --hard` escono con errore e non toccano nulla); con la versione 0 git la
ignora (dalla 2.28 un'estensione nuova si legge solo con la versione 1; `noop-v1`,
`relativeWorktrees`, `submodulePathConfig` con la versione 0 fanno rifiutare la 2.56,
`refStorage = true` è un valore che la 2.56 rifiuta). Quindi solo un repository alla versione 1 con
un'estensione che CtrlGit non conosce, e che la git dell'utente conosce, può cambiare ciò che git
fa. Decisione di Matteo (06/12/2026): **nessun rifiuto**. Ora le conferme che elencano ciò che va
perso (discard, *Discard All*, Hard Reset, autostash e stash) aggiungono una riga che dice che
l'elenco potrebbe essere incompleto, e che una git che non la conosce rifiuta di lavorare lì. Le
dieci estensioni della 2.56 vanno come prima (`KNOWN_EXTENSIONS`). Letto in processo (`.git`,
`commondir`, `config`), una volta per domanda. A domanda spenta non si dice nulla. Il rebase che
mette da parte i file non ha una domanda: nel caso peggiore lascia fare a git ciò che git
farebbe. Test: `tests/unknown_extensions.rs`,
`every_guard_question_says_an_unknown_extension_may_leave_its_list_incomplete`.

### 58. Undo di un reset che ripiegava su `--mixed`, e *Stash Anyway* che metteva nel Cestino ciò che lo stash salva (piano della 0.34, fase 1, 16/12/2026)

**Undo di un reset** (RS1, scheda `undo.undo`). La voce del reflog (`reset: moving to …`) non dice il modo.
CtrlGit faceva `reset --keep` e, se git rifiutava, `reset --mixed`: dopo un hard reset con un file cambiato dopo,
il ramo tornava indietro, i file restavano quelli del reset (le "modifiche" che disfanno il commit) e la barra
diceva *Undid the reset*. Provato con Git 2.56.0: `--keep` riesce dopo un `--soft` e dopo un `--hard` intatto,
rifiuta dopo un `--mixed` (dove `--mixed` sarebbe giusto) e dopo un `--hard` con un file toccato. Regola decisa da
Matteo (16/12/2026): il modo si legge dai file che il reset cambia: l'indice li ha come prima (`--soft`) →
`reset --soft`; altrimenti la working tree li ha come prima (`--mixed`, file intatti) → le loro voci dell'indice
come prima, poi `reset --soft`, lo stage del resto tenuto; altrimenti `reset --keep`, e se git rifiuta Undo
rifiuta, senza toccare niente. Un `--mixed` seguito da modifiche agli stessi file rifiuta anche lui (non si
distingue da un `--hard`). Il modo va nel reflog (`ctrlgit-undo reset soft|mixed|hard`) e Redo rifà lo stesso:
prima Redo aveva lo stesso ripiego, e rifaceva un `--mixed` annullato con `--keep`, che scriveva sopra i file. Un
reset fatto a mano nel terminale si annulla con la stessa regola (decisione di Matteo: la skill diceva "reset by
hand" fra i rifiutati, ma il codice lo annullava già). Dalla contro-revisione: file in conflitto senza
un'operazione in corso (uno stash applicato in conflitto) facevano fallire il `reset --soft` dopo che le voci
dell'indice erano già state rimesse, con il messaggio grezzo di git; ora Undo e Redo rifiutano prima (`git ls-files
-u`), e le voci dell'indice tornano in un solo comando (`--pathspec-from-file`, i nomi come byte). Dalla
seconda contro-revisione: con `diff.ignoreSubmodules=all` la `git diff` dei due commit lasciava fuori il commit di
un submodule, che restava in stage al valore vecchio; ora `--ignore-submodules=none`. Test:
`tests/undo_reset.rs`.

***Stash Anyway* e una cartella al posto di un file** (minore 18 della revisione mirata della 0.33). `git stash
push --include-untracked` salva i file non tracciati di una cartella dove l'ultimo commit ha un file, e il suo
reset cancella solo quelli ignorati (Git 2.56: `x/mine.c` nel terzo genitore dello stash, `x/keep.log` perso).
CtrlGit metteva nel Cestino tutta la cartella, quindi i non tracciati non arrivavano allo stash. Regola decisa da
Matteo (16/12/2026), come git: nel Cestino solo i file ignorati (una cartella tutta ignorata come una sola, come
la elenca `git ls-files --directory`; file per file quando git lì non elenca niente, una `.gitignore` che nomina la
cartella stessa), e la domanda nomina solo quelli. Come in git, applicando quello stash mentre il file è al suo
posto git rimette le modifiche ai file tracciati, poi si ferma sui file della cartella (`cannot create directory at
'x'`) e tiene lo stash. Test: `stash_save__stash_anyway_bins_only_the_ignored_files_of_a_folder_where_the_commit_has_a_file`.

### 59. Nomi ambigui, rami tenuti da `--update-refs`, `.gitmodules` del commit spinto (piano della 0.34, fase 2b, 17/12/2026)

**Ramo e tag con lo stesso nome.** git risolve un nome nudo nell'ordine `refs/<n>`, `refs/tags/<n>`,
`refs/heads/<n>`, `refs/remotes/<n>` (Git 2.56): il tag viene prima del ramo, e `refs/stash` prima di un ramo o tag
`stash` (`git branch nuovo stash` con un ramo `stash` e uno stash: ambiguo). Prendevano il tag: *Pull From…*
(`git pull origin b`, che con ramo e tag `b` sul remoto porta il tag e la barra diceva *Pulled origin/b*), *Create
Branch Here* e *Create Tag* su un ramo, *Export Archive*, *Take File from Branch…*, *Range-Diff*, *Add Worktree* da
un ramo con un ramo nuovo (`git worktree add -b nuovo p b` con ramo e tag `b`: "ambiguous object name"). Ora il core
nomina il ramo al momento dell'azione (`ops::named_revision`: `refs/heads/<n>` quando un tag o `refs/<n>` hanno il
nome; un nome pieno, un id o una revisione con `^ ~ : @{` passano come sono: dalla contro-revisione, `refs/heads/b@{u}`
fallisce e `refs/heads/stash@{0}` è la cima di un ramo `stash`, mentre git legge `b@{1}` dal ref che ha il reflog), e *Pull
From…* manda `refs/heads/<b>` (il commit di merge dice sempre *Merge branch 'b'*). Al contrario un tag accanto a un
ramo (o allo stash) del suo nome è nominato `refs/tags/<t>` dalla UI (*Check Out Tag*, *Export Archive*, *Compare*,
*Take File from…*, *Add Worktree*): `git checkout b` prende il ramo. Test in `tests/branch_ops.rs`
(`*__a_branch_beside_a_tag_*`), `sync_pull_from__takes_the_branch_not_a_tag_of_its_name`,
`tag_checkout__a_tag_beside_a_branch_of_its_name_detaches_at_the_tag`,
`compare_range_diff__the_branch_and_its_base_are_the_ones_meant_beside_names_of_the_other_kind`. Resta fuori
(roadmap): i nomi oscurati da altri `refs/<x>` (note, prefetch) nelle letture di *Compare*, che la UI non vede.

**Rami spostati da un rebase con `--update-refs` in un altro worktree.** Il rebase scrive in
`rebase-merge/update-refs` (righe a terne: ref, oid vecchio, oid nuovo) i rami impilati che sposterà alla fine.
Provato con Git 2.56: git rifiuta `branch -f` ("cannot force update the branch 'low' used by worktree at …"),
`branch -D` e un fetch dentro; permette checkout, `worktree add`, `branch -m` e rebase; `update-ref` non rifiuta. Il
drop qui spostava quei rami (poi il rebase là li avrebbe spostati di nuovo), *Clean Up* li offriva e il menu del
trascinamento offriva il fast-forward. Ora `gitdir::held_branches_in` legge anche quel file (`HeldBy::UpdateRefs`,
*being moved by a rebase*), i rami tenuti sono un insieme per worktree (`Worktree::held_branches`), anche per un
worktree la cui cartella non c'è più (prunable), e la riga del worktree nella sidebar nomina il ramo del suo rebase
o bisect invece di *detached*. Solo il fast-forward è tolto dal menu; il rebase dell'onto non è rifiutato. Test:
`worktree_branch_held__a_rebase_with_update_refs_and_a_prunable_worktree_hold_their_branches`,
`rebase_drop_commits__a_stacked_branch_a_rebase_moves_in_another_worktree_stays`.

**`.gitmodules` letto dalla working tree prima del push.** git legge i sottomoduli del commit spinto
(`submodule_from_path`). CtrlGit leggeva la working tree: *Push To…* di un ramo non estratto che aggiunge un
sottomodulo, o un sottomodulo spostato con `git mv` non ancora committato, sfuggivano al controllo. Regola decisa da
Matteo (17/12/2026): i sottomoduli del `.gitmodules` del commit in cima al ramo spinto più quelli della working tree;
la cartella per nome come git (il nome dal `.gitmodules` del commit, la cartella dal `.gitmodules` della working tree
con quel nome, altrimenti il percorso). Limite detto nella guida: un sottomodulo aggiunto e tolto dentro i commit
spinti resta fuori (tolto dalla fase 6b, caso 62). Test: `submodule_push_first__a_branch_not_checked_out_that_records_a_submodule_is_checked`,
`submodule_push_first__a_submodule_moved_since_the_pushed_commit_is_checked_in_its_folder`.

### 60. Il reword dell'ultimo commit a un'operazione ferma, e il reword in un'altra codifica (piano della 0.34, fase 4, 18/12/2026)

**L'ultimo commit con un'operazione ferma (D-B).** CtrlGit faceva `commit --amend --only` sul commit di `HEAD` senza
guardare l'operazione. Provato con Git 2.56: `commit --amend` funziona a un `edit` ("You can amend the commit now"), a
un `break` e dopo un `exec` fallito; git lo rifiuta durante un merge e un cherry-pick ("cannot amend"). Due casi
pericolosi: a un rebase fermo su un conflitto già risolto e in stage git riformula il commit prima del passo, che al
primo passo è un commit del ramo su cui si fa il rebase (`main2` riscritto dentro `side`); durante un revert lo
permette e cancella `REVERT_HEAD`, cioè il revert. Regola decisa da Matteo (18/12/2026): permesso solo a un `edit`
del rebase dell'ultimo commit (`rebase-merge/amend` uguale a `HEAD`, la stessa condizione della fase 1, o un
commit con gli stessi genitori: dopo un amend allo stop git lascia `amend` com'era e permette un altro amend; trovato
dalla contro-revisione), con il
dialogo che lo dice e che *Abort* butta anche il messaggio; rifiutato con il motivo, nella barra di stato e prima del
dialogo, a ogni altra fermata (conflitto, `break`, `exec`, merge, cherry-pick, revert, bisect, `git am`).
`ops::last_commit_reword`. Test: `tests/reword_during_operation.rs`,
`commit_reword__e2e_the_last_commit_is_named_at_an_edit_stop_and_refused_during_a_merge`.

**Il reword di un commit vecchio in un'altra codifica.** `rewrite_commit_object` sul commit riformulato toglieva
`encoding` ma copiava la riga `author` con i byte Latin-1 grezzi (un nome non UTF-8 in un commit ormai UTF-8), e sui
discendenti teneva `encoding ISO-8859-1` sopra il committer UTF-8 di `git var`. Provato con Git 2.56: `git rebase -i`
che riformula un commit scrive lui e i discendenti in UTF-8 senza intestazione (`repo_logmsg_reencode` verso
`i18n.commitEncoding`), e un commit senza intestazione con byte non UTF-8 lo corregge leggendo quei byte come
ISO-8859-1 (`verify_utf8`, con l'avviso *commit message did not conform to UTF-8*). Regola decisa da Matteo
(18/12/2026): lo stesso in-process per UTF-8 e ISO-8859-1 con i suoi nomi (byte per carattere, come iconv), la
correzione di `verify_utf8` portata così com'è (`find_invalid_utf8`: sequenze troppo lunghe o corte, forme
sovralunghe, surrogati, oltre U+10FFFF, U+xxFFFE/U+xxFFFF, U+FDD0–U+FDEF); rifiuto prima di scrivere per un commit in
un'altra codifica (o un ISO-8859-1 con un NUL, che git taglia) e per `i18n.commitEncoding` diverso da UTF-8, con il
rebase interattivo come via (lì converte git). Test: `tests/reword_encodings.rs` (tre commit Latin-1, uno senza
intestazione: uguali byte per byte, committer a parte, a ciò che scrive `git rebase -i`),
`commit_reword__a_commit_is_written_again_in_utf8_as_git_writes_it`.

### 61. La storia del kernel che si fermava a un commit ISO-8859-1, e il testo dei commit letto da git in un'altra codifica (piano della 0.34, fase 6a, 18/12/2026)

**Un commit non UTF-8 fermava la storia.** La camminata in-process (`LogWalk::next`), `range_commits` e
`commit_detail` rifiutavano ogni commit con un'intestazione `encoding`: sul kernel Linux il primo dei 191 commit
`ISO-8859-1` del 2011 (riga 1 244 905) faceva fallire la pagina, la rilettura completa che segue falliva allo stesso
commit, e da lì ogni pagina era `git log --skip=N`, che rilegge 1,2 milioni di commit: dopo 600 s la storia era ferma a
1 464 729 righe di 1 510 633. `rewritten_here` (il *Force Push ↑N* della toolbar) non guardava la codifica e mostrava
U+FFFD dove git mostra il testo. gix riconosce `encoding` solo subito dopo `committer`; git (`get_header` in
`repo_logmsg_reencode`) lo cerca fra tutte le intestazioni. Provato con Git 2.56 contro `pretty.c` e `utf8.c`: git
converte autore, committer e messaggio verso l'uscita (`--encoding=UTF-8`); ISO-8859-1 con iconv è un byte per
carattere (0x80–0x9F sono i controlli C1, non i caratteri di windows-1252 che `encoding_rs` darebbe); un byte non
valido nella codifica dichiarata fa uscire grezzo l'intero commit; un NUL tronca il messaggio.

**Il testo letto da git seguiva `i18n.logOutputEncoding`.** Il grafo con un filtro, la ricerca, i dettagli con git,
la storia di un file, i piani del rebase, bisect, i commit persi, gli autori della casella del commit e la spiegazione
del push rifiutato non passavano `--encoding=UTF-8`: con `i18n.logOutputEncoding=ISO-8859-1` git scrive in Latin-1 e
ogni lettera accentata diventava U+FFFD, mentre le letture in-process davano UTF-8.

**Regola decisa da Matteo (18/12/2026).** Il testo di un commit è quello che dà `git log --encoding=UTF-8`.
ISO-8859-1 e i suoi nomi (`ISO-8859-1`, `ISO8859-1`, `ISO_8859-1`, `LATIN1`, `LATIN-1`, maiuscole indifferenti) si
decodificano in-process, byte per carattere, sui campi che gix ha già separato (`git::commit_text::CommitText`). Ogni
altra codifica, un nome vuoto o un NUL in un commit Latin-1 li converte git, solo quei commit della pagina (`git log
--no-walk --stdin -z --encoding=UTF-8` con il formato della storia, `texts_from_git`), e la camminata va avanti
in-process: mai una rilettura completa per la codifica. `range_commits` e `commit_detail` lasciano a git il loro
intero lavoro in quel caso. Ogni lettura del testo dei commit con git passa `--encoding=UTF-8`; non lo passano le
letture che lo riscrivono a git (il file del messaggio del rebase), quelle che confrontano testo con testo letto allo
stesso modo, e quelle di un soggetto ASCII interno (stash, `index on`, la firma). Test:
`tests/inproc_vs_cli.rs` (le fixture Latin-1, scritte con `git hash-object -t commit`: su Windows l'ambiente non porta
byte Latin-1), `tests/history_pages.rs`
(`graph_load_more__a_commit_in_another_encoding_is_read_by_git_alone_and_the_walk_goes_on`,
`graph_show__rows_are_utf8_whatever_i18n_log_output_encoding_says`), `tests/test_push_ops.rs`
(`sync_push_refused__a_rewritten_latin1_commit_is_named_as_git_names_it`), `git/commit_text.rs` (i byte 0x80–0x9F,
l'intestazione dopo un'altra).

### 62. Un sottomodulo aggiunto e tolto dentro i commit spinti (piano della 0.34, fase 6b, 19/12/2026)

`git push --recurse-submodules=check` guarda ogni gitlink che i commit spinti cambiano, non i sottomoduli che la cima
ha ancora. Provato con Git 2.56: un sottomodulo aggiunto e poi tolto con la cartella rimasta è rifiutato; con la
cartella tolta (`git rm`) passa, perché non c'è nulla da guardare; un repository aggiunto con `git add` senza
`.gitmodules` è rifiutato; uno spostato con `git mv` conta anche per i commit registrati al percorso vecchio; un
percorso non dichiarato che è il nome di un altro sottomodulo è saltato con un avviso. CtrlGit partiva dai percorsi
dichiarati dal `.gitmodules` della cima e della working tree, e gli sfuggivano tre casi: l'aggiunto e tolto con la
cartella rimasta, il repository senza `.gitmodules` e il percorso vecchio di uno spostato.

**Regola decisa da Matteo (19/12/2026)**: ogni gitlink cambiato dai commit spinti, come git. Il nome viene dal
`.gitmodules` del commit che lo cambia; la cartella da quello della working tree con quel nome, altrimenti il percorso,
altrimenti la cartella col nome del sottomodulo. git guarda solo quest'ultima quando il nome non è più dichiarato:
CtrlGit chiede anche dove git passa (nome diverso dal percorso, cartella rimasta), perché quel commit manca davvero, e
per un gitlink del primo commit della storia, che git non guarda. Senza il `.gitmodules` sul disco vale quello
dell'indice, poi di `HEAD`, come git. Un clone parziale senza traccia di sottomoduli non si controlla: senza gli alberi
`git log --raw` li scaricherebbe un commit alla volta (300 commit, 302 `git fetch`, 6,4 s in locale; trovato dalla
controrevisione). In
process si leggono solo le cartelle che un commit cambia rispetto a ogni genitore; oltre 20 000 commit (un primo push)
solo i percorsi dichiarati da qualche `.gitmodules` di quei commit. Test in `tests/submodule_push.rs`:
`submodule_push_first__a_submodule_added_and_removed_in_the_pushed_commits_is_checked`,
`submodule_push_first__the_only_submodule_added_and_removed_is_checked_too`,
`submodule_push_first__a_submodule_moved_within_the_pushed_commits_is_one_check`,
`submodule_push_first__a_repository_added_without_a_gitmodules_is_checked`,
`submodule_push_first__each_commit_is_read_with_its_own_gitmodules`,
`submodule_push_first__a_first_push_of_a_long_history_still_checks_its_submodules`,
`submodule_push_first__a_gitmodules_missing_on_disk_is_read_from_the_index`,
`submodule_push_first__a_treeless_clone_downloads_nothing_for_the_check`.

### 63. Una risoluzione in coda dietro uno *Skip* (piano della 0.34, fase 6b, 19/12/2026)

Con *Save*, le versioni tenute e *Mark resolved* nella coda del repository, un clic fatto mentre gira uno *Skip* o un
*Continue* arriva dopo: se l'operazione si ferma di nuovo sullo stesso file, quello è un altro conflitto, e la
risoluzione del passo prima ci finirebbe sopra, staged, senza che nessuno lo abbia visto (trovato dalla
controrevisione, prima del commit).

**Regola**: una scrittura in coda controlla che ciò per cui è stata chiesta ci sia ancora. Save e le versioni tenute
portano le voci dell'indice con cui il conflitto è stato aperto (`ops::check_same_conflict`), *Mark resolved* il passo
dell'operazione (`ops::operation_step`; per `git am` il numero della patch, `rebase-apply/next`); se sono cambiati,
niente è scritto, lo si dice, e dopo un Save rifiutato il file si riapre com'è ora. Test:
`conflict_save__e2e_a_save_behind_a_skip_leaves_the_next_step_in_conflict`,
`conflict_mark_resolved__e2e_behind_a_skip_nothing_is_marked`,
`conflict_mark_resolved__e2e_behind_a_skipped_patch_nothing_is_marked`,
`conflict_save__e2e_refused_over_another_conflict_the_file_opens_as_it_is_now`.

### 64. Le impostazioni di centinaia di sottomoduli lette insieme, e i gitlink confrontati con i loro HEAD (piano della 0.34, fase 7, 19/12/2026)

Il controllo di fiducia chiedeva a git le impostazioni di ogni sottomodulo con un processo ciascuno: 602 processi e 9,5 s
con 600 sottomoduli sul nodo Windows. Ora un solo `git config --file - --list --includes --show-origin -z` per livello
legge, dallo standard input, un `[include]` del `config` e del `.gitmodules` di ognuno, fra due marcatori propri.

**Che cosa è uguale e che cosa no** (Git 2.56). Il file è letto con la stessa sintassi di `git --git-dir=<cartella>
config --list`, e l'origine di ogni voce dice da quale file viene: un marcatore vale solo dall'origine `standard
input:`, che un file del sottomodulo non può avere. Non è uguale, e quindi quel sottomodulo si chiede da solo: un
`include` o `includeIf` (nel `.gitmodules` git da solo non li segue; `hasconfig:` fa rileggere tutto l'input), un link
sul percorso, un `core.repositoryFormatVersion` o un'estensione che cambia la lettura, un `core.bare` o un
`extensions.preciousObjects` che non è un booleano, un `core.worktree` vuoto, il `config.worktree`, un worktree
collegato. Una differenza resta, e chiede in tutti e due i casi: con un `core.worktree` che porta a una cartella che
manca, da solo git dice solo che non si legge, insieme si elencano le impostazioni. Un file che git non sa leggere ferma la lista: quel sottomodulo si chiede da solo, gli altri di nuovo insieme.

**Il difetto trovato dalla contro-revisione**, prima del commit: la prima stesura seguiva gli `include` e teneva le
sezioni complete di un git finito male. Un `.gitmodules` con `[include] path = /dev/stdout` faceva leggere a git la sua
stessa uscita: si riprendeva ciò che aveva appena scritto, e il `core.fsmonitor` di quel sottomodulo non compariva (89
volte su 100; chiedendo a uno a uno sempre). Da un git finito male non si prende più niente, e un file che ne nomina altri
non entra mai in una lettura comune. Nemmeno una cartella Git a cui si arriva da un link: `.git` →
`/proc/self/cwd/g` è una cartella per il git della lettura comune, che parte dal repository aperto, e un'altra per quelli
che partono nel sottomodulo. Le impostazioni dell'utente
sono quelle che git elenca per il repository aperto; se hanno un `includeIf`, i file che nomina si leggono senza la
condizione, e se uno tocca qualcosa che il controllo guarda (`core.hooksPath`, `init.templateDir`, `help.autoCorrect`,
`remote.*`, `hook.*`) ogni sottomodulo si chiede da solo.

**Regola**: ciò che si legge insieme deve dare esattamente ciò che ognuno dà da solo; nel dubbio, da solo.

Trovato confrontando i due modi: la cartella Git rimasta in `.git/modules` di un sottomodulo la cui cartella non c'è più
(un ramo che non lo ha) era detta *(could not be read)*, perché il suo `core.worktree` porta a una cartella che manca e
git si ferma ("cannot chdir to"), e il repository chiedeva *Trust This Repository?* per quello soltanto. Ora si legge con
`--work-tree`, che non cambia le impostazioni; se la cartella che manca è fuori dal repository, dentro una cartella Git
o dietro un link che non porta a niente si dice ancora non letta. Un `.gitmodules` che è un link all'uscita di git
faceva aspettare il controllo per sempre (già prima di questa fase): ora dopo 10 s si dice non letto.

Lo stato confronta ogni gitlink, dichiarato o no, con l'`HEAD` del suo repository, come `ce_compare_gitlink`
(`inproc::gitlinks_moved`): gitoxide apriva ogni sottomodulo dal percorso relativo del suo file `.git`, oltre i 260
caratteri di Windows in una cartella profonda, e ogni refresh finiva a `git status`. Un ramo che è un ref simbolico, un
nome che git rifiuta, una configurazione che git non legge: lo stato va a git. Avanti e indietro si contano in
process (`inproc_state::submodule_position`), con git per i cloni shallow, i grafts, i replace, i formati che gitoxide non
legge e un commit che manca in un clone parziale.

Test: `repo_trust__submodules_asked_together_give_what_each_gives_alone`,
`repo_trust__the_users_settings_count_for_submodules_asked_together`,
`repo_trust__a_submodule_folder_a_checkout_deleted_leaves_its_settings_readable`,
`repo_trust__a_submodule_cannot_take_back_what_git_lists_of_it`,
`repo_trust__a_git_folder_behind_a_link_is_read_where_git_reads_it`,
`repo_trust__a_git_folder_left_whose_working_tree_is_elsewhere_is_said_not_read`,
`repo_refresh__a_tick_with_submodules_in_deep_folders_runs_no_git` (`tests/many_submodules.rs`),
`submodule_status__each_gitlink_is_listed_as_git_status_lists_it`,
`submodule_status__the_position_of_a_submodule_matches_git` (`tests/inproc_vs_cli.rs`).

### 65. Il commit di uno stash, il force delete, il push a metà e un `.git` attraverso `/proc` (piano della 0.34, fase 8, 19/12/2026)

Quattro comportamenti decisi da Matteo il 19/12/2026 ("Si a tutte" alle proposte della fase):

- **Il commit di uno stash** è un merge con l'indice come secondo genitore: `git cherry-pick` e `git revert` lo rifiutano
  senza `-m`, e con `-m 1` applicano le modifiche senza i file non tracciati né lo stage. `git stash apply` fa la cosa
  giusta, ed è già nel menu della riga. *Cherry-Pick* e *Revert* escono dal menu; in una selezione che contiene uno
  stash sono spenti, con il motivo.
- **`git branch -D`** cancella senza dire che cosa si perde. La domanda lo legge prima: se un altro branch, un branch
  remoto o un tag ha gli stessi commit se ne va solo il nome; altrimenti dice quanti commit non hanno più un nome e il
  `git branch <nome> <id>` che rimette il branch. Non dice più che si perdono per sempre: git li tiene finché non fa
  pulizia.
- **Un push rifiutato** può avere già mandato altro (`push.followTags`): git aggiorna ogni ref per conto suo. Il dialogo
  del rifiuto nomina ciò che è partito, letto dal resoconto di git.
- **Un `.git` che passa per `/proc`** (Linux): `/proc/self/cwd` è la cartella di chi legge, quindi CtrlGit controllava
  una cartella e git ne usava un'altra, con i suoi `core.fsmonitor` e hook. Ogni forma (file o link `.git`, `commondir`,
  `config`, `config.worktree`, `hooks`, `modules`) è detta non letta, e il repository chiede. La contro-revisione ha
  riprodotto altri modi, chiusi: un link scritto `./x` (il percorso ripartiva dalla cartella di CtrlGit), un solo hook
  o un solo file di `remotes/`, `branches/`, `remotes/`, un sottomodulo o una cartella di `modules/` che per CtrlGit non
  c'è, la cartella di hook dell'utente (`core.hooksPath` relativo), e la risposta ricordata per un'altra cartella con lo
  stesso nome (`check_key`). La seconda contro-revisione: il file `commondir` che è un link, e `core.worktree`
  (CtrlGit lo trovava nella cartella aperta, git altrove). E senza `/proc`, su ogni sistema, ciò che un
  checkout in un albero di lavoro del repository (anche di una worktree collegata) può cambiare dopo la domanda: un link
  della cartella Git verso un albero di lavoro, o verso niente, al posto di `hooks`, di un hook (anche con il testo di
  quello di Git LFS) o della configurazione; `.git` stesso che è un link così, o un file che passa per un link
  dell'albero; una cartella Git tenuta nell'albero di lavoro con un nome diverso da `.git` (non un clone bare con le
  worktree accanto). Innocui su questo ramo, dopo `git checkout` eseguivano un programma del ramo nuovo. E ogni
  `include.path` del repository: un nome nella cartella Git può essere un file che git scrive da sé (`MERGE_MSG`, dove un
  cherry-pick fermo mette il messaggio di un commit, letto poi come configurazione). Ora chiedono; un link verso un
  posto che nessun checkout scrive no.

Trovati dalla stessa contro-revisione (git 2.56, Git LFS 3.8.1):

- **`git lfs untrack`** confronta il pattern con la prima parola della riga com'è scritta: uno tra virgolette
  (`"a b.psd"`), uno con `\!` o la prima riga dopo un BOM resta nel file, con codice di uscita 0 e nessuna parola (e,
  per uno tra virgolette, il file riscritto con i fine riga LF). CtrlGit ne toglie le righe da sé.
- **`git grep --cached`** e la lettura di un blob scaricano ciò che manca in un clone parziale: cercare i
  `.gitattributes` delle cartelle non lo fa più (`GIT_NO_LAZY_FETCH`, da git 2.44).
- **Un branch che è un altro nome dello stesso** (`git symbolic-ref`) non tiene i commit: cancellato quello vero, non
  porta più a niente. Il force delete non lo conta.
- **Il resoconto di un push** chiama allo stesso modo un tag e un branch spostati con la forza o cancellati: CtrlGit
  dice *the ref*.

**Regola**: una domanda che cancella dice che cosa resta senza nome, letto da git; un percorso che cambia secondo chi lo
legge non è mai considerato letto.

Test: `graph_commit_menu__a_stash_row_offers_nothing_that_takes_its_commit_for_one_of_the_history`,
`branch_delete__the_commits_nothing_else_names_are_counted`,
`branch_delete__e2e_the_forced_question_says_which_commits_nothing_else_names`,
`sync_push_refused__e2e_the_dialog_says_the_tag_the_push_sent`,
`repo_trust__a_dot_git_that_goes_through_proc_is_asked_about`,
`lfs_untrack__the_lines_of_a_quoted_pattern_go_and_the_others_stay`,
`lfs_status__a_partial_clone_downloads_nothing_to_look_for_patterns`,
`lfs_status__a_line_is_read_the_same_in_process_and_with_git`,
`lfs_status__a_top_level_file_not_on_the_disk_is_read_from_the_index`,
`repo_trust__a_link_a_checkout_can_change_is_asked_about`.

### 66. Il lock che un *Cancel* lasciava in un submodule, e l'offerta che non lo trovava (roadmap della 0.35, 2b, 22/12/2026)

**git**: a `SIGTERM` git toglie i suoi file di lock e poi esce. In `git submodule update` l'`index.lock` del submodule
(`.git/modules/<nome>/index.lock`) lo tiene un `git checkout` nipote, che può uscire dopo il capofila.

**CtrlGit, prima**: mandava `SIGTERM` al gruppo, aspettava il solo capofila e poi mandava `SIGKILL` a tutti: il lock
poteva restare. *Discard Submodule Changes* allora rifiutava dicendo che CtrlGit offre di toglierlo, ma l'offerta
guardava solo la cartella Git del repository aperto.

**Ora**: `SIGKILL` arriva solo a chi è ancora nel gruppo dopo 2 s (`exec::stop_group`). L'offerta segue il lock che
l'errore nomina, se è del repository o di un suo submodule (sotto `modules/`, annidati compresi, o in una cartella
`.git` sua). Mai quello di un'altra worktree, di un repository che non è un submodule, o un file con quel nome che non è
di git (`ops::is_lock_of`).

**Regola**: su Unix CtrlGit non toglie da solo un lock, che può essere di un altro programma; un messaggio promette
un'offerta solo dove l'offerta c'è.

Test: `sync_cancel__what_git_started_gets_the_time_to_remove_its_lock` e i due vicini in `git/exec.rs`,
`operation_stale_lock_file__*` in `tests/interrupted_ops.rs`,
`operation_stale_lock_file__e2e_a_submodules_lock_is_offered_for_removal`.

### 67. Un'operazione ferma chiusa per sbaglio (fase 1 del piano per radici, 25/12/2026)

**git** (2.35.8 e 2.56, uguali salvo dove detto), con un merge, un cherry-pick o un revert fermo e il conflitto risolto:
`git reset` (anche `--mixed HEAD~1`, e con un cherry-pick o un revert `--soft` e `--keep`), `git stash`, `git stash
--staged`, `git reset --hard` e un `git rebase` con `rebase.autoStash` **dimenticano l'operazione e non lo dicono**; `git
commit --fixup` la conclude con il suo messaggio. `git reset HEAD -- <percorsi>` la lascia. Di una serie di commit resta
`sequencer/todo`: l'operazione sembra ancora ferma, e *Abort* va indietro da lì. Con un rebase fermo niente la chiude, ma
dopo uno stash o un reset il *Continue* lascia fuori il commit, in silenzio. `git rebase --skip` a una fermata `edit`
tiene il commit e fa `reset --hard`. `git am` avviato dentro un rebase è l'operazione su cui git agisce.

**CtrlGit, prima**: faceva lo stesso, e in qualche punto diceva il contrario (*Skipped commit*, *All conflicts resolved*,
*both in the stash and in the files*).

**Ora** (decisione D32): si rifiuta prima di git, con la via d'uscita; un controllo solo, `ops/in_progress.rs`. A una
fermata il cui commit è già nel ramo (`edit`, `break`, un `exec` fallito) *Reset*, *Amend*, commit e, dal 28/12/2026, *Stash* restano: è come si
divide un commit. Un bisect non ferma niente.

**Regola**: un comando che muove la storia passa da `refuse_during_an_operation`, o sta fra le eccezioni motivate di
`tests/history_moves.rs`.

Test: `tests/operation_in_progress.rs`, `app/e2e_tests/stopped_operation.rs`, `tests/history_moves.rs`.

### 68. L'autostash di un pull fermato, che nessuna lista mostra (fase 2 del piano per radici, 25/12/2026)

**git** (2.35.8–2.56, uguali salvo dove detto): `git pull --autostash` e `git merge --autostash` tengono le modifiche in
`MERGE_AUTOSTASH`, un rebase in `rebase-merge/autostash`. Se il merge si ferma prima di cominciare (un file tenuto
aperto, un filtro che fallisce, `Ctrl+C`) restano lì. Fino alla 2.43 il pull dopo ci scrive sopra; dalla 2.44 fallisce
con *cannot lock ref*. `git merge --abort` dimentica `MERGE_AUTOSTASH` prima di accorgersi che non può finire: il secondo
*Abort* riesce e le modifiche non tornano. `git merge --quit` le mette nella lista, anche senza un merge in corso.

**CtrlGit, prima**: riportava l'errore di git e non diceva dove fossero.

**Ora**: `ops/hidden_autostash.rs`. Dopo un errore `--quit`, poi lo stash torna nei file se quelli tracciati sono come
l'ultimo commit, altrimenti resta nella lista. Un pull su un autostash già rimasto è rifiutato. L'*Abort* rifiutato
rimette il riferimento. All'apertura si dice e si offre, non si fa: un terminale può avere un pull in corso.

**Regola**: chi lancia un merge, un pull o un rebase passa da `with_the_changes_back` (o `after_a_rebase`), o sta fra le
eccezioni motivate di `tests/history_moves.rs`.

Test: `tests/hidden_autostash.rs`, `app/e2e_tests/hidden_autostash.rs`, `tests/history_moves.rs`.

### 69. Un rebase tagliato dentro un passo, che *Continue* salta (fase 2 del piano per radici, 25/12/2026)

**git** (2.35.8–2.56, uguali) scrive un passo in `rebase-merge/done` **prima** di farlo. Ucciso in mezzo, o uscito per un
filtro che fallisce, `--continue` parte dal passo dopo: il commit esce dal ramo senza una parola. Dentro un `merge -C`
(`pull.rebase=merges`) escono il merge e tutto il suo lato. Ucciso mentre porta i file alla base, `--continue` dice
*Successfully rebased* e il ramo è dov'era. Dentro un `update-ref` cancella il ramo impilato, dentro un `label` il merge
dopo prende il lato vecchio. A una fermata sua scrive invece `message`, `stopped-sha` o `amend`, o rimette la riga in cima
alla lista e la nomina in `REBASE_HEAD`.

**CtrlGit, prima**: *All conflicts resolved*, e *Continue rebase completed*.

**Ora**: `ops::cut_at` lo riconosce dai file. Un `pick`, un `edit` o un `reword` torna in cima alla lista e git lo riapplica;
un `label` o un `update-ref` si rifà; dentro uno `squash`, un `fixup`, un `merge` o un `reset`, prima della base, o fra due
passi con uno che non è in nessuna lista, *Continue* e *Skip* sono spenti e resta *Abort* (decisione di Matteo). Provato
uccidendo git prima di ogni scrittura di dieci rebase, su quattro versioni: resta un solo punto, fra le due liste subito
dopo un `exec`, che non si distingue da un passo tolto a mano (in roadmap).

**Regola**: un'operazione ferma non è per forza una fermata di git: prima di continuare si guarda se l'ultimo passo è stato
fatto.

Test: `tests/rebase_cut.rs`, `operation_continue__e2e_*` in `app/e2e_tests/stopped_operation.rs`.

### 70. `git apply` che cancella prima di scrivere (fase 2 del piano per radici, 25/12/2026)

**git** (2.35.8–2.56, anche `--index` e `--3way`): toglie tutti i file della patch, poi li scrive uno a uno. Se uno non si può
scrivere (aperto da un altro programma, disco pieno, filtro che fallisce) resta vuoto o tronco, quelli dopo non ci sono più, e i
file nuovi già creati restano. *Applied patch to 'z.txt' cleanly* lo dice anche del file sparito.

**CtrlGit, prima**: riportava l'errore, e per un file da uno stash diceva che non si applicava.

**Ora**: `ops/held_files.rs` tiene ogni file con un secondo nome (hard link, senza copiare) finché git ha finito; se git fallisce
dopo aver cominciato, i file tornano e quelli nuovi si tolgono.

**Regola**: un `git apply` che scrive nel working tree passa da `held_files::hold`.

Test: `tests/held_files.rs`.

### 71. L'hook `post-checkout` gira anche per un ripristino (fase 2 del piano per radici, 25/12/2026)

**git** (2.35.8–2.56): `git restore` e `git checkout -- <file>` fanno girare `post-checkout`, e il suo codice d'uscita diventa
quello del comando, a file già scritti. Con i file divisi su più comandi, un hook che fallisce sempre li fa sembrare tutti falliti.

**CtrlGit, prima**: *The Trash took the files to discard, then git failed*, con i file già tornati, e si fermava al primo gruppo.

**Ora**: se l'hook c'è e un `git diff` dei file chiesti non trova più niente, il ripristino è fatto: va avanti e alla fine dice
*The files were put back, but the post-checkout hook failed*. Se manca qualcosa dice quali file sono tornati e quali no.

**Regola**: il codice d'uscita di un ripristino non dice se i file sono tornati: lo dicono i file.

Test: `changes_discard__a_failed_post_checkout_is_still_a_discard` e i vicini in `tests/halfway.rs`.

### 72. Un merge o un rebase già finito, che sembra ancora in corso (fase 2 del piano per radici, 26/12/2026)

**git** (2.39–2.56): fatto il commit del merge, rimette l'autostash e solo dopo toglie `MERGE_HEAD`; spostato il ramo del rebase,
rimette l'autostash, sposta i rami impilati e solo dopo toglie `rebase-merge/`. Ucciso lì, l'operazione sembra in corso: `git commit`
fa un secondo commit di merge, con dentro le modifiche se in quell'attimo erano in stage; `git rebase --continue` dice *You must edit
all merge conflicts*, poi *cannot lock ref … is at X but expected Y*, per sempre.

**CtrlGit, prima**: *Continue* faceva lo stesso (39 volte su 200 un commit di troppo, 5 con il lavoro dell'utente).

**Ora**: `ops/ended.rs` lo riconosce (i genitori di `HEAD` sono quelli di `MERGE_HEAD`; nessun passo rimasto e il ramo spostato dalla
fine del rebase, lo dice il suo reflog) e fa ciò che restava: `--quit`, i rami impilati, le modifiche nei file una volta sola, o nella
lista degli stash se ne era tornata solo una parte.

**Regola**: un'operazione «in corso» può essere già fatta: prima di *Continue* si guarda dov'è il ramo.

Test: `tests/ended.rs`, `operation_continue__e2e_a_merge_git_had_made_is_ended`.

### 73. Il ramo che non si legge, preso per un ramo senza commit (fase 3 del piano per radici, 26/12/2026)

**git** (2.56): con il file del ramo vuoto, di zeri o illeggibile, `git status` dà ogni file come nuovo, `git reset --hard` li
cancella tutti ed esce con 0, `git reset` svuota l'indice, `git merge` scrive i file e poi fallisce sul ramo. `git update-ref`
rifiuta (*reference broken*): si ripara scrivendo l'id nel file. Per git una cartella vuota al posto del file è «nessun ramo».

**CtrlGit, prima**: sette punti chiedevano `git rev-parse HEAD`, e un errore valeva «nessun commit»: *Discard all changes* toglieva
anche i file committati mai toccati. gitoxide su Windows risponde lo stesso per un file che il sistema non lascia aprire.

**Ora**: `git::head::commit_checked_out`, con tre esiti; il terzo è rifiutato prima di toccare file, indice o Cestino, con il file e
il commit che dà il reflog. «Sì» viene dai file, senza processi git; «no» solo se il ramo non è in nessun file, non ha il file del
reflog, nemmeno vuoto (git lo toglie con il ramo), `packed-refs` non è vuoto (git ci scrive sempre una riga) e `git rev-parse` non dà un errore: git tiene rami dove quei file non guardano (`refStorage` con un percorso,
`refs/worktree/`), e chiama rovinato un `packed-refs` che loro salterebbero.

**Regola**: «non c'è ancora un commit» si dice solo quando il ramo non è da nessuna parte; un comando fallito non lo dice.

Test: `tests/read_before_discarding.rs`, `tests/head_reads.rs`.

### 74. Una cartella rimasta senza `.git`, dentro un altro repository (fase 3 del piano per radici, 26/12/2026)

**git**: in una cartella senza `.git` sale fino al primo che trova, e agisce lì: dopo `git submodule deinit -f lib`, `git -C lib reset
--hard` butta le modifiche del repository sopra; `git -C lib config` scrive nelle sue impostazioni.

**CtrlGit, prima**: la scheda di `lib` mostrava il repository sopra dopo una rilettura, e *Hard Reset*, il commit e il resto finivano lì
(i nomi, dalla radice di sopra, cercati in `lib/`, non si trovavano: *Nothing uncommitted is thrown away*).

**Ora**: chi avvia git guarda già il `.git` della cartella (serve per i repository nudi nascosti): se non c'è, il comando è rifiutato
prima di partire, e `git config` si ferma lì. Restano fuori i comandi che non vogliono un repository (`clone`, `init`, `ls-remote`…),
quelli con `--git-dir` e le cartelle che sono una cartella di Git. Costo: niente in più per ogni git, un `lstat` per rilettura.

**Regola**: la radice di CtrlGit ha sempre un `.git` suo. git non parte mai in una cartella che non l'ha, contando su quello sopra.

Test: `tests/repository_gone.rs`, `reset_hard__e2e_the_tab_of_a_submodule_gone_never_resets_the_repository_above`.

### 75. Un nome non UTF-8 letto con `�` (fase 3 del piano per radici, 26/12/2026)

**git** tratta i nomi come byte: `reset --hard` butta anche le modifiche di `citt\xe0.txt`.

**CtrlGit, prima**: lo legge `citt�.txt`, non lo trova sul disco e lo toglieva dalla lista di ciò che va perso: *Nothing uncommitted
is thrown away*. Al contrario, un file con un `�` vero nel nome, appena messo nel Cestino, non era più sul disco e passava per un nome
non UTF-8: scarto a metà.

**Ora**: ciò che manca sul disco si cerca per come si legge (`ops::index::DiskReadAs`), e il reset è rifiutato; un nome con `�` è vero
se è sul disco, nell'indice o nell'ultimo commit, e si controlla una volta sola, prima del Cestino; se sul disco c'è anche un file
dal nome non UTF-8 che si legge uguale, si rifiuta. Lo stesso per i file che un rebase troverebbe sulla sua strada.

**Regola**: «non è sul disco» detto di un nome con `�` non vuol dire che non c'è niente da perdere.

Test: `tests/odd_names.rs`.

### 76. Il commit dove si ferma un clone *shallow* (fase 3 del piano per radici, 26/12/2026)

**git**: i commit elencati in `shallow` non hanno genitori per nessun comando. `git rebase -i <commit>^` rifiuta (*invalid upstream*),
ma `git rebase --root`, `git commit --amend` lo riscrivono come il primo della storia, `git revert` cancella tutti i file venuti prima,
`git cherry-pick` li aggiunge tutti: uscita 0. Con `--depth 1` è l'ultimo commit. git elenca lì anche un primo commit vero.

Un `git rebase` fra due rami che si separano prima del taglio lo riapplica con tutti i suoi file, anche quelli che l'altro ramo ha
tolto.

**CtrlGit, prima**: `<commit>^` che non si legge valeva «è il primo», quindi `--root`; la riscrittura del messaggio scriveva un
commit con un genitore che il clone non ha, e il ramo non si leggeva più.

**Ora**: `ops::refuse_where_history_stops`, prima di *Rebase* (un `git rev-list` in più, solo in un clone *shallow*), *Drop*, dell'editor del rebase, della riscrittura, di *Amend*, *Revert* e
*Cherry-Pick*: si guarda `shallow`, poi i genitori scritti nell'oggetto. La via d'uscita è *Fetch Full History*.

**Regola**: «senza genitori» si dice di un commit solo se non è fra quelli di `shallow`, o se il suo oggetto non ne ha.

Test: `tests/shallow_cut.rs`.

### 77. La ricerca dei commit non è `git log --grep` (passo 6 della 0.36, 28/12/2026)

**git**: `--grep=usb fix` cerca la frase, riga per riga; `--grep` e `--author` insieme vogliono tutti e due, e non c'è modo di chiedere
«uno o l'altro». Con `-i` le maiuscole accentate valgono solo se la lingua di sistema è UTF-8. `--author` guarda il nome del `.mailmap`, non
quello del commit. `--since` usa la data di commit e si ferma al primo commit vecchio, anche se sotto ce ne sono di nuovi. Con un commit
mancante esce con 128 dopo i primi trovati, e perde anche il commit **sopra** il buco: legge i genitori prima di scriverlo.

**CtrlGit, prima**: due `git log` (`--grep`, `--author`) senza filtri; con un filtro, i 2 050 commit più recenti confrontati dopo. Un errore di
git diventava *0*.

**Ora**: git elenca tutti i commit con il messaggio, e la domanda si confronta in un posto solo (`commit_search.rs`), lo stesso di *Find*:
ogni parola in qualunque ordine, la data d'autore, i due nomi, le lettere piegate da CtrlGit. Le espressioni guardano una riga per volta, come git.

**Regola**: dove la domanda è la stessa (una parola in ASCII, un'espressione) la risposta è quella di git, e un test a casi generati lo
controlla. Dove git la leggerebbe in un altro modo, lo dice la guida.

Test: `tests/commit_search.rs`.

### 78. Una lettura che fallisce non è una risposta vuota (fase 2 della 0.37, 29/12/2026)

**git**: `git status` esce con un errore se manca il programma di un filtro obbligatorio. `git for-each-ref` salta con un avviso un
ramo dal file rovinato (uscita 0), e fallisce del tutto se a un ramo manca il commit; `git log --branches` fallisce in tutti e due i casi
(*bad object*). `git stash list` con il file di `refs/stash` vuoto non elenca e non dice niente (uscita 0). Con il file del ramo su cui si è
rovinato `git status` esce con 0 e dà ogni file in stage; `git merge` scrive i file e poi non riesce a muovere il ramo.

git non controlla la somma in fondo all'indice: da un indice tagliato può elencare file che non ci sono, con uscita 0. `git reset` lo rifà,
ma chiude un merge, un cherry-pick o un revert in corso; `git read-tree HEAD` lo rifà e li lascia (in uno *sparse checkout* serve poi `git
sparse-checkout reapply`, o i file lasciati fuori risultano cancellati).

In un repository *reftable* il file `HEAD` nomina sempre `refs/heads/.invalid`, e `CHERRY_PICK_HEAD` e `REVERT_HEAD` non sono file.

**CtrlGit, prima**: ogni errore diventava un elenco vuoto; gitoxide apriva i repository *reftable* e rispondeva «non c'è».

**Ora**: ogni parte dice ciò che ha letto o perché no (`unread.rs`), la finestra tiene ciò che mostrava, le azioni che la usano rifiutano.
I rami sani si vedono anche con uno rovinato. *Merge* e *Pull* rifiutano prima. In *reftable* i riferimenti li legge git.

**Regola**: «vuoto» si dice solo quando la lettura è riuscita.

Test: `tests/unread_parts.rs`, `tests/reftable.rs`, `tests/unread_reads.rs`, `app/e2e_tests/unread.rs`.

### 79. I commit che nessun nome tiene più, e ciò che va via con un worktree (fase 6 del piano per radici, 01/01/2027)

**git**: `git checkout` che lascia un `HEAD` staccato avvisa dei commit che nessun riferimento tiene (*Warning: you are leaving 2 commits
behind*, con la maiuscola, sullo standard error), e prosegue. Tacciono: i passi del bisect (un checkout con `-q`), `git bisect reset` per i
commit segnati prima di quello in prova, `git submodule update` (`checkout -q`), `git rebase <onto> <ramo>` con `HEAD` staccato, `git pull --rebase`
quando `--fork-point` lascia fuori un commit che il ramo remoto non ha più. `git branch -d` con `HEAD` staccato vale «unito» ciò che ha solo `HEAD`; con
il ramo unito solo a monte avvisa e cancella. `git fsck` di un tag annotato cancellato nomina il tag (`dangling tag`), non il commit.

`git worktree remove` senza `--force` chiede a `git status`: non vede i file ignorati, quelli marcati, né ciò che nascondono
`status.showUntrackedFiles=no` e la cache dei file non tracciati (le chiavi passate con `-c` arrivano fin lì). Cancella i file, poi dimentica il worktree
anche se uno è rimasto, ed esce con un errore. Con `HEAD` staccato, un rebase fermo o dei sottomoduli non dice che cosa va via. `git worktree
prune` tratta una cartella spostata come una cancellata; prima, `git worktree repair <cartella>` la rimette. Di due registrazioni della stessa
cartella (un worktree spostato dove uno era stato cancellato a mano, poi `repair`) toglie l'una o l'altra come *duplicate entry*, anche quella viva, ma mai
una bloccata; `--dry-run --verbose` dice quali, sullo standard error.

Il reflog di `HEAD` dice come si è lasciato un commit: `checkout: moving from <id intero>` senza ramo; `rebase (start)` di `git rebase <onto> <ramo>`, che
finisce, o è annullato, su `refs/heads/<ramo>`; `rebase: checkout <ramo>` quando non c'è niente da rifare; niente con `checkout --orphan`. Un rebase senza ramo
non scrive la sua fine. Da un rebase fermo senza ramo, i commit di partenza sono solo in `rebase-merge/orig-head` e nel reflog.

**CtrlGit, prima**: l'avviso del checkout stava solo nella *Git Console*; il dialogo diceva *Its folder is deleted*; *Prune* non chiedeva.

**Ora**: `ops/left_behind.rs` dice i commit che restano: l'avviso di git dove c'è, altrimenti il reflog di `HEAD` (un commit **fatto qui**, e lasciato da un
checkout) e un solo `git log … --not` sui riferimenti. `ops/worktree_loss.rs` legge ciò che va con un worktree; la rimozione e il *prune* rileggono e
rifiutano ciò che la domanda non ha mostrato.

**Regola**: un inventario parte da tutto ciò che va via e toglie ciò che si sa salvo, mai il contrario: una forma non prevista deve essere nominata, non
taciuta. Un comando «per tenerli» li tiene tutti. Lasciare dei commit si dice, non si chiede: il reflog li tiene. Si chiede dove qualcosa è cancellato. Un commit di altri non è nominato, uno
riscritto con *amend* nemmeno. Una lettura fallita è una riga della domanda.

Test: `tests/left_behind.rs`, `tests/worktree_loss.rs`, `tests/worktree_loss_generated.rs`, `tests/worktree_submodules.rs`, `app/e2e_tests/names_left.rs`; il guardiano è
`every_command_that_takes_a_name_from_commits_says_what_it_leaves` in `tests/other_ways_to_lose.rs`.
