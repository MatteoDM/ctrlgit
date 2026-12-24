# Piano per radici: chiudere le cause, non i difetti uno a uno

Stato: del 24/12/2026; Matteo ha deciso lo stesso giorno che cosa entra nella 0.36 e le domande 1–3; restano aperte le
4–7. Si
parte dopo la 0.35. Letto su `main` a `5afaa25b`: è
provato solo ciò che è detto provato.

**Perché.** Negli stessi giorni due sessioni hanno cercato difetti: la «Caccia alle perdite di dati», che li prova, e la
lettura dei [difetti di altri client](DIFETTI_DI_ALTRI_CLIENT_2026-12.md). Tornano le stesse cause. Correggerli uno a uno
costa di più e non impedisce il prossimo: qui ogni causa si chiude una volta, con un test che fallisce se si riapre.

**Quanto copre.** I difetti gravi e medi della caccia sono 166 il 24/12/2026 a metà mattina (10 gravi; 47
contro-verificati, tutti confermati). La caccia non è finita, e i numeri si muovono ancora di poco:

| | Chiusi | In tutto |
| :--- | ---: | ---: |
| La 0.35, con le correzioni aggiunte da Matteo lo stesso giorno | 18 | 18 (11 %) |
| Blocco A1, fasi 1–5 | 51 | 69 (42 %) |
| Blocco A2, fasi 6–10 | 44 | 113 (68 %) |
| Blocco B, fasi 11–16 | 39 | 152 (92 %) |
| Fuori, con il motivo | 14 | 166 |

FUZZFILES-1 e 2, BIGREPO-1, FUZZREFS-1, USCITE-1, SCIMMIA-1 e CINQUEB-1, 2 e 3, trovati nel pomeriggio, non sono fra i 166.

Il conto è sugli identificativi: alcuni sono lo stesso difetto trovato due volte. Quale va in quale fase è nell'appendice. È una
previsione: 23 dei 51 del blocco A1 stanno nelle fasi 2 e 4, che vanno ancora studiate.

**Parole usate.** S, M, L: taglia di una fase (piccola, media, grande). *Autostash*: le modifiche messe da parte prima di
un'azione e rimesse dopo. *Guardiano*: un test che legge i sorgenti e fallisce se un punto nuovo salta il controllo.
*Reftable*: un formato recente dei riferimenti di git. *Storia lunga*: i sei passi della voce *La storia lunga* di [`docs/ROADMAP.md`](../ROADMAP.md).

## Le sei radici

| | Radice | In parole semplici | Esempio |
| :--- | :--- | :--- | :--- |
| R1 | Bersaglio al momento sbagliato | l'azione sceglie il ramo quando parte, non quando clicchi | *Commit and push* pubblica un altro ramo |
| R2 | Errore preso per vuoto | una lettura fallita diventa «pulito» o «nessun commit» | *Working tree clean* con delle modifiche |
| R3 | Messaggio che non viene dal fatto | l'esito è deciso dal codice di uscita di git | *Pull completed*, ma le modifiche non sono tornate |
| R4 | Testo solo nella finestra | ciò che hai scritto sparisce senza che tu lo decida | il messaggio di commit, chiudendo la scheda |
| R5 | Si distrugge senza inventario | nessuno guarda prima che cosa va perso, o la domanda non lo dice | *Discard all* cancella un `.env` |
| R6 | Operazione in corso ignorata | un'azione chiude o rovina un merge o un rebase fermo | *Unstage All* chiude il merge |

L'ipotesi di partenza erano le prime quattro. Alla verifica spiegavano il 38 % dei difetti gravi e medi delle due sessioni: R5 e R6
mancavano, e sono quelle che fanno perdere più lavoro. Due famiglie non hanno un rimedio unico ma pesano abbastanza da avere una
fase: i **byte alterati** e le **azioni interrotte a metà**.

## Come si lavora

Come nella 0.34 ([`PIANO_0_34.md`](PIANO_0_34.md)): una fase alla volta, in una sessione e in un worktree suoi; ogni difetto ha un
test che si vede fallire prima; contro-revisione indipendente; suite completa su Linux e Windows una volta sola; scheda, guida e
`CHANGELOG.md` nello stesso commit; commit sul sì di Matteo. In più:

- **niente funzioni nuove**, tranne la ricerca corretta della 0.36, **e niente riscrittura generale** (decisione D1): per ogni
  radice il meccanismo più piccolo, su ciò che c'è;
- **un guardiano per radice**, come `tests/working_tree_rewrites.rs`, con le eccezioni contate e motivate. Dice che il controllo c'è,
  non che la frase è vera: per quello serve il test di ogni caso;
- **un test che dice quando non si chiede**, in ogni fase che aggiunge una domanda o un rifiuto;
- **nessun processo git in più** per le azioni normali; dove serve, si misura prima e dopo anche su Windows;
- una fase larga dice il suo taglio prima di partire, e ciò che resta va in roadmap con il suo «fatto quando».

**Nella 0.35** entrano già due pezzi definitivi: una sola funzione per `git checkout <nome>` e un controllo «operazione in corso» che
lascia passare il bisect. Deciso da Matteo il 24/12/2026: oltre ai gravi confermati entrano STAGELINES-1, UIRACE-1 e lo strumento di
merge esterno (ALTRUI-1); `⌘Q` su macOS va solo nei *Known issues*; *Remove Worktree* e *Prune Worktrees* per ora rifiutano e nominano i
commit dei sottomoduli non inviati, e il dialogo che li elenca prima viene con la fase 6. Una correzione che resta fuori dalla 0.35 entra nella fase della sua radice.

## Blocco A1, la 0.36: prima ciò che perde lavoro in un gesto comune

| Fase | Che cosa | Radice | Taglia | Stato |
| :--- | :--- | :--- | :--- | :--- |
| 1 | Un merge o un rebase fermo non si chiude per sbaglio | R6, R5 | M–L | da fare |
| 2 | Un'azione interrotta a metà rimette le modifiche, o dice dove sono | a sé | da studiare | da fare |
| 3 | Chi scarta o riscrive si ferma se non ha potuto leggere | R2 | M | da fare |
| 4 | Lo stage di righe non cambia un byte che non hai scelto | a sé | da studiare | da fare |
| 5 | Le perdite che nessuno guarda e nessuna decisione copre | R5 | M–L | da fare |

**Fase 1, operazione in corso.**
- *Oggi*: *Stash*, *Reset* e *Unstage All* chiudono un merge senza dirlo; *Skip* a una fermata *Edit* butta le modifiche e tiene il
  commit; *Abort* non nomina tutto ciò che va perso.
- *Dopo*: le prime due rifiutano e dicono come uscirne, *Unstage All* toglie solo i file in stage, *Skip* lì è spento, *Abort* nomina
  anche i commit fatti durante la fermata. Si corregge la frase «both in the stash and in the files».
- *Guardiano*: ogni comando che muove la storia passa dal controllo, o sta fra le eccezioni.

**Fase 2, azione interrotta.** Prima uno studio, perché le cause sono vicine ma non una sola.
- *Oggi*: un pull fermato o un rebase che non parte lasciano le modifiche fuori dai file, senza dire dove
  sono. Il *Cancel* mentre gira un hook è già nella 0.35: su Linux e macOS l'hook rimette le modifiche, su Windows il
  messaggio nomina la patch. Una scrittura fallita tronca il file. *Find dropped stashes*, su cui conta il recupero, può smettere di funzionare.
- *Dopo*: il lavoro è al suo posto, oppure il messaggio nomina dove si trova e come riaverlo. Si comincia da *Find dropped stashes*.

**Fase 3, leggere prima di scartare.**
- *Oggi*: sette punti decidono ciascuno per conto suo se c'è già un commit, e un errore vale «no». Con il file del ramo vuoto dopo
  un'interruzione di corrente, *Discard all* cancella anche file committati mai toccati. Se sparisce il `.git`, *Hard Reset* agisce
  sul repository della cartella sopra.
- *Dopo*: una funzione sola, che distingue «no» da «non ho potuto leggere»; nel secondo caso si rifiuta e niente cambia.

**Fase 4, stage di righe.** Prima uno studio: la patch si fa oggi dal testo mostrato, non dai byte del file.
- *Oggi*: righe in ordine sbagliato, incollate a fine file o messe in un blocco gemello; permessi persi; testo convertito nell'indice.
- *Dopo*: per ogni caso il file è uguale a quello che dà git con la stessa scelta. Toglie il rimedio provvisorio della 0.35 per i file
  non UTF-8.

**Fase 5, perdite non guardate.**
- *Oggi*: il fetch automatico può cancellare tag e rami che esistono solo qui; un checkout con `submodule.recurse` cancella le modifiche
  nel sottomodulo; *Apply Patch* scrive sopra un file non tracciato; *Discard all* cancella ciò che si salva mentre lavora; *Restore* e
  *Remove File* tolgono più di ciò che nominano. Con lo sparse checkout acceso, merge, fast-forward, pull, rebase, cherry-pick,
  bisect, *Reset Local* e *stash apply* scrivono sopra un file non tracciato (checkout, *Undo* e *Redo* sono già nella 0.35).
- *Dopo*: ognuna rifiuta, o nomina ciò che va via. Dopo il Cestino nessun `clean` dei file non tracciati.

## Blocco A2: il resto di ciò che si perde

| Fase | Che cosa | Radice | Taglia | Stato |
| :--- | :--- | :--- | :--- | :--- |
| 6 | *Remove Worktree* e i commit che restano senza nome | R5 | L | da fare |
| 7 | I messaggi scritti non spariscono | R4 | M | da fare, dopo la domanda 5 |
| 8 | Il merge tool: scelte tenute, lati letti da git | R4 | M–L | da fare |
| 9 | File ignorati: chiedere e mettere nel Cestino | R5 | L | da fare |
| 10 | Versioni solo in stage e testo tolto dai filtri | R5 | L | da fare |

**Fase 6.** Il dialogo legge su un thread tutto ciò che va via con il worktree: commit e stash dei sottomoduli, commit di un `HEAD`
staccato, file ignorati o nascosti. `--force` resta spento finché non ha letto. *Prune Worktrees* chiede ed elenca. Una rimozione a metà
dice che cosa non c'è più. Fine del bisect, checkout, *Update Submodule* ed eliminazione di un ramo dicono i commit che lasciano senza
nome.

**Fase 7.** Un solo punto svuota la casella del commit. Uscita, chiusura di una scheda, risposta dell'AI e comando rifiutato mettono il
testo nella cronologia dei messaggi, senza una domanda in più. Un campo di testo nuovo fa fallire il guardiano finché non dice che cosa ne
è del suo testo.

**Fase 8.** Un solo punto cambia ciò che il merge tool mostra (oggi 17). Una rilettura non sostituisce mai scelte non salvate: l'editor
resta, con una nota, e *Save* rifiuta. *Stage All* chiede prima di dare per risolto un file con i marcatori, come fa già *Mark resolved*. I
due lati vengono dalle versioni che git tiene, non dai marcatori nel testo.

**Fase 9.** Un `.env` o un database locale ignorato dove git deve scrivere: una domanda sola, con i nomi, *Move to Trash and Continue* o
*Cancel*. Per checkout e fast-forward rifiuta git stesso con `--no-overwrite-ignore` (provato con 2.35.8 e 2.56): CtrlGit poi confronta i
contenuti, e se sono uguali prosegue. Bisect e rebase mettono da parte e rimettono, perché lì il file serve di nuovo alla fine. *Undo*,
*Drop* e *Reset Local* fanno la stessa domanda.

**Fase 10.** Prima di *Unstage*, *Reset* mixed, *Undo* e di un autostash si guarda se un testo esiste solo in stage. *Pop* rimette quella
versione, o tiene lo stash e lo dice. Lo stesso per ciò che un filtro toglie. La domanda nasce solo da righe che il file sul disco non ha,
altrimenti lo stage a blocchi diventa fastidioso.

## Blocco B: la finestra dice il vero

| Fase | Che cosa | Radice | Taglia | Stato |
| :--- | :--- | :--- | :--- | :--- |
| 11 | Ciò che non si legge è detto, non mostrato vuoto | R2 | L | da fare |
| 12 | Ultimo commit, passo e riferimenti sono quelli della domanda | R1 | L | da fare |
| 13 | Ogni azione sul ramo attivo vale solo per il ramo mostrato | R1 | L | da fare, dopo la domanda 4 |
| 14 | L'esito viene dal repository dopo l'azione | R3 | L | da fare |
| 15 | Dialoghi, piano del rebase e pull request tornano se git rifiuta | R4 | M | da fare |
| 16 | Gli altri pannelli e i dischi scollegati | R2 | M | da fare |

**Fase 11.** Per ogni parte non letta la finestra dice il motivo e tiene ciò che mostrava. Un repository *reftable* va a git invece di
sembrare vuoto. **Va fatta prima del passo 4 della storia lunga**: riusare righe senza sapere se la lettura è fallita nasconde il guasto
fino a F5.

**Fase 12.** *Amend* si spegne se `HEAD` cambia. *Skip*, *Abort* e *Continue* valgono per il passo della domanda. Un ramo o un tag mosso
dopo la domanda non si elimina. *Force Push* nomina i commit e i rami che toglie davvero. Un doppio clic su *Pop* toglie uno stash.

**Fase 13.** Ciò che era a schermo è fotografato al clic, o all'apertura del dialogo, e ricontrollato nella prima riga del lavoro, in 28
punti. Sostituisce tre dei sette controlli che oggi lo fanno ciascuno a modo suo. Rischio: rifiutare azioni buone. Chiude un solo difetto
della caccia, ma nove dell'altra lettura.

**Fase 14.** Pochi file letti prima e dopo le azioni che muovono la storia dicono se non c'era niente da fare, se git si è fermato, se le
modifiche sono rimaste nello stash. Le 77 frasi fisse di oggi sono elencate, e l'elenco può solo scendere.

**Fase 15.** *Reword*, *Create Tag*, *Squash* e *Stash* tornano con il loro testo se git rifiuta. Il piano del rebase resta finché il rebase
non parte. Ogni ramo ha il testo della sua pull request.

**Fase 16.** *Compare*, i dettagli di più commit, le immagini, *Pull Requests* e le verifiche dicono l'errore. Un disco scollegato non toglie
il repository dall'elenco. Non chiude difetti della caccia: può scendere in fondo.

**Che cosa serve prima di che cosa.** La 3 introduce la lettura che distingue «no» da «errore», e la 11 la riusa. La 1 introduce il conto dei
commit senza nome, e la 6 lo riusa. La 2 introduce la lettura dell'autostash, e la 14 la riusa. La 7 e la 12 toccano le stesse righe della
casella del commit: mai in parallelo.

## Domande per Matteo

1. **Quando.** ✅ Deciso da Matteo il 24/12/2026: **la 0.36 è il blocco A1 più il passo 1 della storia lunga** (la ricerca corretta).
   Proposta sull'ordine, da confermare: il passo 1 per ultimo, dopo la fase 5, e il primo a essere rimandato se il tempo non basta. Al suo «Fatto quando» si aggiunge ciò che
   dicono i [difetti di altri client](DIFETTI_DI_ALTRI_CLIENT_2026-12.md) (*Che cosa insegna alla 0.36*, punto 1).
   Di conseguenza, da confermare quando la 0.36 è uscita: la 0.37 porta la fase 11 e i passi 2–6 della storia lunga; il blocco A2 e il
   resto del B vengono dopo, prima delle quattro settimane d'uso (criterio 7 di
   [`PROPOSTA_CRITERI_1_0.md`](PROPOSTA_CRITERI_1_0.md)). La voce *La 0.36* di [`docs/ROADMAP.md`](../ROADMAP.md) è riscritta così dal 24/12/2026.
2. **File ignorati: riaprire la decisione del 05/12/2026?** ✅ Sì (Matteo, 24/12/2026): si chiede con i nomi e si mette nel Cestino. Allora la
   domanda parlava solo del checkout; oggi la stessa perdita è provata in merge, pull, cherry-pick, revert, stash e bisect. Con la fase 9
   cambiano anche D15, i *Limiti noti*, la guida e le classi note del generatore; fino ad allora resta com'è.
3. **Con un'operazione in corso, rifiutare o chiedere?** ✅ Rifiutare e dire come uscirne (Matteo, 24/12/2026), come fa già *Undo*. È una scelta
   più severa di git, da scrivere fra le decisioni. Vale già nella 0.35 per il cambio di ramo.
4. **Doppio clic su un ramo e subito *Pull*: che cosa vale?** Consiglio: se il pulsante nomina il ramo vale quello; se non lo nomina vale il ramo
   che il checkout in coda sta raggiungendo.
5. **Messaggio di commit a metà, uscendo o chiudendo la scheda?** Consiglio: va nella cronologia, senza domanda. La tua decisione del 14/12 resta:
   la scheda riparte vuota.
6. **Bozza su disco contro crash e spegnimento?** Consiglio: sì, ma dopo questi blocchi, perché cambia il formato di `commit-messages.json`.
7. **Pull che guarda i file ignorati fra il fetch e il merge**: 2 processi in più, circa 0,1 s su Windows (stimato). Consiglio: sì, dopo averlo
   misurato. Per il pull con rebase resta il limite scritto in guida.

## Rischi

- **Rifiuti e domande di troppo**: un'app che chiede sempre insegna a confermare senza leggere.
- **Le fasi larghe**: sette sono L, tre M–L e due non studiate.
- **Le frasi che cambiano**: molti test confrontano il testo, e il colore della barra di stato dipende dalle parole.
- **Ciò che il guardiano non vede**: un errore perso in un canale, una frase falsa nella forma giusta, i git lanciati da git.
- **La caccia non è finita**: i difetti nuovi si assegnano a una fase prima di avviarla.

**Chiusi i tre blocchi il criterio 1 non è ancora soddisfatto da solo**: restano i 15 difetti qui sotto, ciascuno da correggere o da accettare
per iscritto.

## Che cosa resta fuori

- **Confine di sicurezza** (5 difetti, più le voci dell'altra lettura): un lavoro suo, da fare prima della 1.0. Uno è una riga sola ed entra
  nella 0.35 (Matteo, 24/12/2026). I dettagli non sono nel repository.
- **Riscritture che toccano altri rami** (3): prima la regola, con la skill `git-semantics`.
- **Codifica dei messaggi di commit** (4): messaggi in vecchie codifiche, e le righe che iniziano con `#` nelle note di un tag.
- **Casi isolati** (3): uno fa come git, due chiedono uno stato raro.
- **Attese, viste vecchie, crash della scheda grafica, LFS**: i casi 7, 10, 13 e 15 dei
  [difetti di altri client](DIFETTI_DI_ALTRI_CLIENT_2026-12.md), in roadmap ciascuno con il suo «fatto quando».

## Appendice: quale difetto in quale fase, e i test

Gli identificativi sono quelli della caccia. Finché il suo rapporto non è nel repository, il titolo di ognuno è in
`~/.cache/ctrlgit-review/difetti-altrui/radici/ASSEGNAZIONE.md`. I test sono i primi da scrivere; ogni difetto ha comunque il suo.

| Fase | Difetti | I primi test |
| :--- | :--- | :--- |
| 0.35 | UNDO-1, CHECKOUT-1, UNDO-4, CHECKOUT-3, CHECKOUT-4, PICKAPPLY-6, PICKAPPLY-7, UIRACE-1, CONFLICT-1, STAGELINES-1, DISCARD-1, OPERATION-1, WORKTREE-1, ALTRUI-1, ALTRUI-3b, ALTRUI-9, ALTRUI-15, FORGEHOOKS-1, FUZZFILES-2, FUZZREFS-1, USCITE-1, SCIMMIA-1, CINQUEB-1, di FUZZFILES-1 il checkout con *Undo* e *Redo*, e di BIGREPO-1 l'avviso con il rifiuto | nelle schede della caccia |
| 1 | STAGELINES-5, STASHSAVE-2, STASHSAVE-3, RESET-3, OPERATION-2, OPERATION-3, ALTRUI-2, UIRACE-7, CHECKOUT-6, CANCEL-3, SUBMODULE-2, REBASE-1 | `changes_unstage_all__keeps_the_merge_in_progress`, `stash_save__is_refused_during_a_merge`, `operation_skip__is_off_at_an_edit_stop_and_says_why`, `operation_abort__names_the_commits_made_at_the_stop`, `stash_save__asks_nothing_with_no_operation` |
| 2 | STASHAPPLY-1, CANCEL-1, CANCEL-2, REBASE-2, MERGEPULL-1, MERGEPULL-2, FORGEHOOKS-2, FORGEHOOKS-4, PICKAPPLY-3, EDITOR-3, CONFLICT-7, STAGELINES-7, RESTOREFILE-7, DISCARD-6 | li dice lo studio; di certo `reflog_lost_commits__works_when_the_remote_head_dangles`, `sync_pull__stopped_midway_puts_the_changes_in_the_stash_list` |
| 3 | ALTRUI-14, ALTRUI-8, RESET-1, REBASE-9, SETTINGS-3 | `changes_discard_all__a_broken_branch_ref_is_refused_and_nothing_changes`, `changes_discard_all__before_the_first_commit_still_works`, `reset_hard__a_repository_without_its_git_folder_is_refused` |
| 4 | STAGELINES-2, STAGELINES-3, STAGELINES-4, STAGELINES-9, ALTRUI-11, ALTRUI-13, STASHSAVE-4, CONFLICT-2, RESTOREFILE-1, STASHAPPLY-5 | li dice lo studio: per ogni caso, il confronto con git |
| 5 | PICKAPPLY-4, CHECKOUT-2, RESET-5, DISCARD-2, DISCARD-4, DISCARD-7, PUSH-1, RESTOREFILE-2, RESTOREFILE-3, RESTOREFILE-4, RESTOREFILE-6, FUZZFILES-1 (il resto) | `branch_checkout__recurse_refuses_over_submodule_changes`, `patch_apply__no_three_way_over_an_untracked_file`, `sync_background_fetch__keeps_what_exists_only_here` |
| 6 | WORKTREE-2, WORKTREE-3, WORKTREE-4, WORKTREE-5, WORKTREE-6, CHECKOUT-8, OPERATION-7, PICKAPPLY-8, SUBMODULE-1, SUBMODULE-4, REFS-3, REFS-4 | `worktree_remove__names_the_unpushed_commits_of_its_submodules`, `worktree_prune__asks_and_lists_what_it_forgets`, `branch_checkout__says_the_commits_left_on_no_branch`, `worktree_remove__asks_nothing_more_when_nothing_goes` |
| 7 | SETTINGS-1, UIRACE-4, OPERATION-5, OPERATION-6, COMMIT-4, ALTRUI-4, ALTRUI-6 | `app_quit__the_messages_of_every_tab_are_in_the_history_file`, `operation_continue__a_merge_refused_by_a_hook_keeps_the_typed_message` |
| 8 | CONFLICT-3, CONFLICT-4, CONFLICT-6, CONFLICT-14, STAGELINES-6 | `conflict_merge_tool__resolved_in_a_terminal_keeps_the_unsaved_output`, `changes_stage_all__with_picks_not_saved_stages_nothing` |
| 9 | PICKAPPLY-1, PICKAPPLY-2, UNDO-2, REBASE-3, MERGEPULL-4, STASHAPPLY-4, BIGREPO-1 (per intero: i file ignorati delle cartelle tolte elencati, chiesti e messi nel Cestino) | `branch_checkout__names_an_ignored_file_before_writing_over_it`, `branch_checkout__asks_nothing_when_the_content_is_the_same`, `bisect_stop__gives_the_ignored_file_back` |
| 10 | UNDO-3, MERGEPULL-5, STAGELINES-8, RESET-2, RESET-4, PICKAPPLY-10, STASHAPPLY-3, CHECKOUT-5, CHECKOUT-7, REFS-5, REBASE-10, DISCARD-3, RESTOREFILE-5, RESTOREFILE-8 | `changes_unstage__names_a_version_only_in_the_index`, `changes_unstage__asks_nothing_when_the_file_has_the_lines`, `stash_pop__keeps_the_stash_when_the_index_cannot_come_back` |
| 11 | STATUSREAD-2, STASHSAVE-1, STASHAPPLY-2, REFS-6 | `repo_refresh__a_part_git_cannot_read_is_named_not_empty`, `graph_show__a_new_repository_is_still_empty_with_no_error` |
| 12 | UIRACE-3, UIRACE-5, UIRACE-6, COMMIT-2, COMMIT-3, COMMIT-6, ALTRUI-7, ALTRUI-12, UNDO-6, FORGEHOOKS-6, PUSH-2, PUSH-3, PUSH-4 | `commit_amend__e2e_never_rewrites_the_commit_of_a_branch_checked_out_since`, `branch_delete__forced_keeps_a_branch_moved_since_the_question`, `stash_pop__e2e_a_double_click_pops_one_stash` |
| 13 | UIRACE-2 | `merge_into_current__e2e_a_branch_checked_out_since_is_not_merged_into`, `sync_push_to__e2e_pushes_only_the_branch_the_dialog_names` |
| 14 | MERGEPULL-3, MERGEPULL-6, REBASE-7, OPERATION-4, ALTRUI-3, PUSH-9, UNDO-5, STASHAPPLY-6, STASHAPPLY-7, STASHAPPLY-8, SUBMODULE-3, SUBMODULE-6, CONFLICT-5, UIRACE-8, UNDO-9, FORGEHOOKS-3, FORGEHOOKS-5 | `merge_into_current__already_merged_says_nothing_to_merge`, `sync_pull__an_autostash_in_conflict_is_said`, `facts__an_unread_repository_never_says_done_or_nothing` |
| 15 | COMMIT-5, REFS-2, SETTINGS-2, SETTINGS-4, REBASE-8, ALTRUI-5, EDITOR-1 | `commit_reword__refused_by_git_opens_again_with_the_text`, `rebase_interactive__a_plan_refused_before_starting_comes_back` |
| 16 | nessuno della caccia | `compare_read_diffs__e2e_a_diff_git_refuses_is_said_and_can_be_retried`, `repo_reopen_tabs__a_disk_away_keeps_its_tab_and_category` |
| sicurezza | EDITOR-2, PICKAPPLY-5, ALTRUI-10, WINDOWS-1 |  |
| riscritture | REBASE-4, REBASE-5, REBASE-6 |  |
| codifica dei messaggi | COMMIT-1, COMMIT-7, PICKAPPLY-9, REFS-1 |  |
| isolati | STASHSAVE-5, SUBMODULE-5, STATUSREAD-1 |  |
