# Piano: ristrutturazione, i residui dei passi 1 e 3

Stato: **approvato per fase il 05/12/2026; fase 1a fatta il 05/12/2026; fase 1b fatta il 05/12/2026; fase 1c fatta il 05/12/2026; fase 2a fatta il 05/12/2026; fase 2b fatta il 05/12/2026; fase 3 fatta il 06/12/2026; fase 4 fatta il 07/12/2026; fase 5 fatta il 07/12/2026; fase 6 fatta il 07/12/2026; piano concluso il 07/12/2026** (proposto il 04/12/2026 da
`e0b92a8b`, rivisto lo stesso giorno da una contro-revisione con prove su Git 2.56.0). È ciò che resta della prima voce di *Alta priorità* di
[`docs/ROADMAP.md`](../ROADMAP.md), "Ristrutturazione: le protezioni in un punto solo": i quattro passi
sono fatti (piano della review del 26/11, fasi 2, 4, 5b, 9;
[`PIANO_RISTRUTTURAZIONE_PASSI_2_4.md`](PIANO_RISTRUTTURAZIONE_PASSI_2_4.md)), ma ognuno ha lasciato un
*Resta*. Questo piano prende quelli della working tree e dei dialoghi, più tre classi del generatore
di invarianti che sono difetti e non scelte.

## Perché

### Strade che cancellano senza passare dal guard

`ops/working_tree_guard.rs` è il posto unico in cui si calcola cosa andrebbe perso, lo si dice nella
conferma e lo si mette nel Cestino (`Guard::plan_discarding`, `bin_planned`, `check_asked`, `finish`;
`ops::working_tree_preview`). Il divieto (`tests/working_tree_rewrites.rs`) guarda le parole `clean`,
`restore`, `checkout`, `stash`, `deinit`, `--checkout`. Restano fuori:

- **Hard Reset** (`ops/replay.rs`, `reset(root, hash, mode)`, che compone `--{mode}`: nessun test sui
  sorgenti vede "hard"). Ingressi: il grafo (`graph_tab.rs`) e il reflog (`reflog_view.rs`); conferma
  a testo fisso (`prompt_modal.rs`, "This cannot be undone easily", mentre *Undo* rimette i commit con
  `reset --keep`), saltata con `confirm_hard_reset` spento. Cosa fa `git reset --hard <commit>`
  (provato con Git 2.56):
  - butta le modifiche in stage e non in stage dei file tracciati;
  - cancella dal disco i file nuovi in stage, quelli aggiunti con `add -N` e quelli che HEAD ha e il
    commit no (con le loro modifiche);
  - sovrascrive le modifiche dei file *Assume Unchanged* e i file non tracciati **e ignorati** dove
    il commit ha un file;
  - cancella con tutto ciò che contiene una cartella dove il commit ha un file: anche un repository
    annidato **sano**, con la sua storia, e uno con un `.git` rotto;
  - fallisce senza fare niente quando un file *Skip Worktree* cambiato è cambiato anche dal commit;
  - lascia i non tracciati che non sono di mezzo (a differenza di *Discard all changes*, che fa
    `clean -fd`) e il contenuto dei sottomoduli; con `submodule.recurse=true` (che CtrlGit non
    spegne) butta anche le modifiche tracciate dentro i sottomoduli; un sottomodulo che il commit
    non ha resta su disco come repository non tracciato.
  `reset --hard` non prende percorsi: il guard non può "tenere" niente, solo mettere nel Cestino i
  file o rifiutare il reset.
- **I lati di un conflitto** (`ops/conflict.rs`): *Use Ours* / *Use Theirs* (`checkout --ours/--theirs`,
  l'unica di queste che è un'eccezione dichiarata del divieto), il lato che cancella in un conflitto
  modifica/cancella (`rm -f`), *Use Base* (`checkout-index --stage=1 --force`, che il divieto non vede
  affatto). Scrivono sopra il file com'è, anche con una risoluzione fatta a mano a metà, e niente va
  nel Cestino. *Restart Conflict Resolution* (`checkout --stage=` e `--conflict=merge`, le altre
  eccezioni) chiede già e dice che il lavoro si perde, ma non usa il Cestino.
- **Gli stash con i non tracciati**: *Stash Changes…* con *Include untracked*, e ogni stash rapido
  (`stash_push` passa `-u` quando non è "solo lo stage": la *Stash* della barra, *Quick stash all
  changes*, *Stash Changes* del grafo, *Quick Stash Files* dell'ispettore), senza dialogo. Il
  `reset --hard` interno dello stash cancella anche ciò che è di mezzo: tutto l'insieme che
  `what_the_stash_would_delete` e `autostash_refusal` calcolano già per l'autostash (repository
  rotti o bare, un repository o un file ignorato in una cartella dove HEAD ha un file, un file
  dove va un sottomodulo, le modifiche *Assume Unchanged*), ma solo per tutto l'albero. Decisione di
  Matteo del 30/11/2026: lo stash dell'utente **e il pull e il rebase con autostash** chiedono prima,
  nominando cosa perderebbero, solo quando qualcosa andrebbe perso (`remote.rs`, `pull_autostash`
  acceso di default; `interactive_rebase.rs`).
- **`git submodule update` senza `--checkout`**: ogni chiamata passa già da
  `refuse_files_where_git_checks_out` (*Update Submodules*, dopo un checkout, dal remote, il lato
  sottomodulo di un conflitto). Resta: non è nel modulo del guard, il divieto non lo vede, e il
  checkout dentro un sottomodulo scrive ancora sopra i suoi file ignorati.

### Dialoghi aperti senza la loro radice

Il passo 3 lega ogni dialogo al repository in cui si è aperto, ma dopo: ci sono **66** aperture
dirette `prompt_modal = Some(...)` fuori dai test (app.rs 22, actions.rs 18, graph_tab.rs 15,
submodules.rs 5, conflicts.rs 4, diffs.rs 1, push_refusal.rs 1), legate al primo `bind_dialog`
(`shortcuts.rs`); le azioni girano su `self.repo_root`; ogni finestra nuova va aggiunta a mano a
`close_what_is_about_the_repository_left` (`repo_tabs.rs`); un dialogo chiuso dal cambio di
repository non torna quando l'utente torna. L'ultima difesa è un controllo dopo il disegno
(`app.rs`): oggi un dialogo sul repository sbagliato è fermato, non impossibile.

### Tre classi del generatore che sono difetti

Roadmap, *Bassa priorità*, "Classi del generatore di invarianti non prese dalla fase 4"; ancora in
`KNOWN` di `tests/discard_invariants_generated.rs`:
- 5: l'autostash non rifiuta un file *Skip Worktree* cambiato che il ramo cambia, e finisce in un
  errore invece di "fatto in parte";
- 6 (solo API): un file *Assume Unchanged* con una modifica in stage, dato con la sua riga e con la
  cartella, è detto tenuto e perso;
- 8: un discard in cui tutto resta dice *Discarded the other changes* invece di *Nothing was
  discarded* (`nested.rs`).

## Regole

- Ogni fase è un commit su `main`, fatto quando Matteo lo chiede; `verify` completo con i numeri;
  una contro-revisione indipendente prima di dire "fatto".
- `git-semantics` per ogni azione toccata: prima si scrive cosa fanno git, Client K, Client A, Client B,
  Client F; dove CtrlGit fa di più (Cestino, rifiuti), la conferma lo dice.
- Il guard non si duplica: le strade nuove usano `plan_discarding`, `bin_planned`, `check_asked`,
  `finish` e `working_tree_preview`, generalizzati dove serve.
- Il divieto guadagna le parole che oggi non vede (`reset` con `--hard`, `checkout-index`, `rm` senza
  `--cached`, `submodule update`) e perde un'eccezione per ogni strada che entra nel guard; il suo
  conteggio lo fa rispettare.
- `performance`: la lettura delle conferme resta su un thread; nessun processo git in più per frame;
  su un repository enorme la conferma si apre subito con ciò che c'è e si completa dopo.
- `feature-completeness` per ogni conferma nuova o cambiata; CHANGELOG e guida nello stesso commit.

## Fasi

Ordine: prima i dialoghi (le fasi 2–4 aprono domande nuove, che nascono già con la radice), poi una
dopo l'altra, perché 2–5 toccano tutte `working_tree_guard.rs` e 2–4 anche `prompt_modal.rs`,
`app.rs` e `graph_tab.rs`. Nessuna fase in parallelo.

| Fase | Cosa | Stato |
|---|---|---|
| 1a | **Un'apertura sola per i dialoghi.** Un costruttore (`OpenDialog`) che prende la radice in cui il dialogo si apre; le 66 aperture passano da lì (un dialogo che si sostituisce da sé compreso); un test che legge i sorgenti vieta `prompt_modal = Some` fuori da quel punto. Nessun comportamento visibile cambia. | fatta: `open_dialog(root, modal)` in `app/open_dialog.rs`, unico punto in cui nasce un dialogo, con la radice presa dove l'azione parte; 68 aperture dirette convertite, più il dialogo che passa la mano a un altro e le 19 chiamate di `offer_modal`/`show_dialog_over`, che ora prendono la radice anche loro; `tests/dialog_openings.rs` vieta ogni altra scrittura di un dialogo. |
| 1b | **Le finestre con un repository in un registro.** *Create Pull Request*, *Search Code*, *Range-Diff*, *Sparse Checkout*, il menu del trascinamento, i popup… dietro un tratto o un registro comune che `close_what_is_about_the_repository_left` scorre, invece dell'elenco a mano. | fatta: il registro in `app/repo_windows.rs` (un tratto `RepoWindow` per le finestre con una radice: la radice e cosa dire alla chiusura) nomina **ogni campo** di `CtrlGitApp` in un pattern senza `..`, come fanno `SettingsState` e `LargeRepo`: un campo nuovo non compila finché non è messo fra ciò che il cambio chiude o fra il resto, con il perché; due domande delle Impostazioni dimenticate (*Turn On for This Repository…* del file system monitor, *Force Unlock…* di un lock LFS) ora si chiudono. |
| 1c | **Le azioni ricevono la radice.** Le azioni dei dialoghi prendono la radice come argomento dove oggi leggono `self.repo_root` (`checkout_branch`, `handle_sidebar_action`, `handle_branch_action`…). Se Matteo lo vuole (domanda 6): un dialogo chiuso dal cambio di repository messo da parte per il ritorno. | fatta: le risposte dei dialoghi girano in una funzione sola, `run_dialog` in `app/dialog_runs.rs`, che riceve la radice data a `open_dialog` e la passa a ogni azione (23 risposte, 28 azioni con i sei pulsanti di *Edit Submodule*); i lavori, le letture e i dialoghi che aprono partono da quella (`queue_local_job_in`, `read_then_in`, `open_dialog(root, …)`…); `tests/dialog_actions_root.rs` segue le chiamate da `run_dialog` e vieta `self.repo_root` letto per agire. Nessuna azione agiva sul repository sbagliato. Domanda 6, risposta di Matteo: no, il dialogo chiuso dal cambio resta chiuso e la barra di stato lo dice; la parte opzionale non si fa. |
| 2a | **Hard Reset nel guard, core.** Una funzione del guard per `reset --hard`: legge l'insieme provato qui sopra; i file (modifiche, nuovi in stage, `add -N`, *Assume Unchanged*, non tracciati e ignorati di mezzo, i file in conflitto) nel Cestino prima del reset a Cestino acceso; un repository di mezzo, sano o rotto, fa rifiutare il reset (il Cestino non prende repository); *Skip Worktree* rifiutato prima, con il perché; `submodule.recurse` spento per il reset. `ops::reset` rifiuta `"hard"`; il divieto vede `reset --hard`. Test core e un'azione nuova nel generatore. | fatta: `Guard::plan_a_hard_reset` legge l'insieme (provato di nuovo con Git 2.56, con quattro cose che il piano non diceva: sotto) e `HardResetPlan` lo esegue con `check_asked`, `bin_planned`, `finish`; `ops::hard_reset` e `ops::hard_reset_asked`, `WorkingTreeAction::HardReset`; perso è il lavoro che nessun commit tiene; un repository di mezzo (anche uno in cui git scriverebbe i file del commit) e un file marcato con modifiche che il commit cambia fanno rifiutare prima; `-c submodule.recurse=false`; `ops::reset` rifiuta `"hard"`; il divieto vede `reset --hard` e il modo fatto con `format!("--…")` (visto fallire), eccezioni 4 (6 righe), invariate; grafo e reflog passano da `run_destructive` con la conferma di oggi e l'errore come i discard; 19 test core, un e2e, `HardReset` nel generatore. |
| 2b | **Hard Reset nel guard, UI.** La conferma dei due ingressi si apre con il testo e si completa con la lettura su un thread (ciò che va, ciò che va nel Cestino, ciò che fa rifiutare); il pulsante si accende quando arriva; con `confirm_hard_reset` spento, la rilettura prima del primo comando (`check_asked`) e il rifiuto senza domanda; il testo dice che *Undo* rimette i commit ma non le modifiche; l'errore passa da `failed()`. e2e della conferma. | fatta: `guarded_action` dà `WorkingTreeAction::HardReset`, e la conferma dei due ingressi (grafo e reflog; nella palette l'Hard Reset non c'è) si apre con il testo e si completa con la lettura su un thread, come quella dei discard: nomina i file che vanno (otto, uno per riga, poi quanti altri), se vanno nel Cestino o sono persi a Cestino spento, ciò che resta e perché, oppure il rifiuto; *Hard reset* si accende alla lettura e resta spento su un rifiuto. La risposta chiama `hard_reset_asked` con l'anteprima mostrata, nel repository del dialogo; a conferma spenta `hard_reset_unasked` (l'anteprima vuota) rifiuta se qualcosa andrebbe perso, e la barra di stato nomina i file e dice come andare avanti; l'errore passa da `failed()`. Il testo dice che *Undo* rimette i commit e non le modifiche. Dalla contro-revisione: una versione solo in stage con il file cancellato è ora letta (`lost_staged`), nominata e rifiutata a conferma spenta. Due test core, un test unitario, cinque e2e nuovi, un passo nei nomi lunghi. |
| 3 | **I lati di un conflitto.** *Use Ours*, *Use Theirs*, *Use Base* e il lato che cancella: il file com'è va nel Cestino (a Cestino acceso) quando differisce dal lato scelto, senza domanda, e il messaggio lo dice; nessun confronto con i marcatori (le etichette, `merge.conflictStyle`, rerere, `-X`, i filtri li rendono inaffidabili). Se Matteo lo vuole (domanda 2): anche *Restart Conflict Resolution*. `submodule update` nel modulo del guard e visto dal divieto. | fatta: `keep_a_conflict_version` e `restart_conflicts` in `working_tree_guard.rs`: il file com'è va nel Cestino (a Cestino acceso, senza domanda) quando il suo contenuto, letto come git lo salva (`hash-object`, con i filtri), non è il lato tenuto, per *Restart* nessuna versione del conflitto; ciò che sta dove git scrive il file (una cartella, un file al posto di una cartella del percorso) va nel Cestino, un repository lì fa rifiutare, a Cestino spento ogni cosa di mezzo fa rifiutare; a Cestino spento il lato scrive sopra come git; la barra di stato dice cosa ha preso il Cestino, la domanda di *Restart* dice il vero (Cestino o perso) ed entra nella palette. `update_submodules` è l'unico punto di `submodule update`; il divieto vede `checkout-index`, `rm` senza `--cached`, `submodule update` (eccezioni da 4, 6 righe, a 1). Tre difetti trovati e corretti (sotto); dalle due contro-revisioni, il lato che cancella un sottomodulo legge prima la sua cartella e rifiuta se dentro c'è lavoro (modifiche, non tracciati, ignorati, un repository), poi `git rm` senza `-f`; un link al posto di una cartella del percorso fa rifiutare, un file uguale byte per byte a una versione non va nel Cestino, *Restart* nella palette solo con qualcosa da rimettere. 24 test core, 2 e2e e due test UI. |
| 4 | **Gli stash e gli autostash che chiedono.** L'insieme di `autostash_refusal` generalizzato ai percorsi (`stash push -u -- <paths>`); quando qualcosa andrebbe perso, una domanda che lo nomina, con *Stash Anyway* e *Cancel*, per *Stash Changes…*, gli stash rapidi (domanda 3: dove), il pull e il rebase con autostash; altrimenti nessuna domanda in più. | fatta (07/12/2026, ridotta): il pull, il rebase dell'editor, il drop che rigioca, squash e fixup con l'autostash di git chiedono quando il reset cancellerebbe qualcosa (letto dalla lista a schermo: nessun processo in più), *Stash Anyway* nel Cestino; gli stash dell'utente dell'albero intero chiedono anche loro (lettura di 1–2 processi, +14% / +9% su Windows); vedi *Decisioni prese per la fase 4* |
| 5 | **Le classi 5, 6, 8 e 9 del generatore.** Tolte da `KNOWN` una alla volta, con il loro seme come test fisso (tocca `working_tree_guard.rs` e `nested.rs`); per la classe 9 (domanda 8) la conferma nomina il file ignorato che va nel Cestino dove git rimette una cartella; il generatore gira con `CTRLGIT_INVARIANT_CASES` alto prima del commit, numeri qui. | fatta (07/12/2026, ridotta): classe 8 (un discard in cui tutto resta dice *Nothing was discarded*: il restore conta solo se tocca una modifica vera, e la lettura delle cartelle con un gitlink non conta ciò che resta) e classe 9 (la conferma dice che il file di mezzo è ignorato e che nessuna lista lo mostra); la 6 era già sparita con `4875dd2c`, tolta anche lei; quattro semi come test fisso; la 5 resta in roadmap; vedi *Fase 5: com'è andata* |
| 6 | **Chiusura.** Generatore con molti casi, suite completa, la voce di *Alta priorità* della roadmap chiusa o ridotta a ciò che resta, i punti da provare su Windows nella sezione 2 della roadmap. | fatta (07/12/2026): un repository messo dove c'era un file committato (` T`, da file a gitlink) non è più cancellato con la sua storia: ogni discard lo tiene e lo nomina, *Hard Reset*, gli stash dell'albero intero e gli autostash rifiutano; il generatore impara la forma (in stage e no); 24 000 casi; la voce di *Alta priorità* chiusa, ciò che resta in *Residui della ristrutturazione* e nelle voci vicine; i punti Windows nella sezione 2; vedi *Fase 6: com'è andata* |

## Fuori dal piano, e perché

- **Le chiavi che eseguono, annullate a ogni comando, e `--end-of-options`** (roadmap, *Bassa
  priorità*, "Fiducia oltre il controllo all'apertura"), e le letture gix dentro un annidato con un
  `.git` rotto: nessun concorrente lo fa e le CVE note riguardano l'apertura, già controllata.
- **Classe 3 del generatore**: fa ciò che fa git, e resta così (domanda 7). La classe 9 è passata
  alla fase 5 (domanda 8).
- **Il restore e *Undo Stash Apply* con la loro conferma**: hanno già l'anteprima del guard; unire le
  conferme è estetica.
- **`worktree remove --force`** (`worktree.rs`): cancella un intero worktree collegato (modifiche,
  non tracciati, ignorati, repository annidati) fuori dal guard; è ciò che l'utente chiede con
  *Force*, e il dialogo lo dice. Resta una voce della roadmap.
- **`git/inproc.rs` legge `gitdir:` e `commondir` con `trim`** (git vuole esattamente `gitdir: ` e
  toglie solo i fine riga): decide solo se lo stato va a git per reftable/SHA-256. Basso, resta
  nella roadmap.
- **Il remote locale scritto `~utente/x`** (passo 2): basso, resta nella roadmap.

## Domande a Matteo prima di partire

Tutte con risposta il 05/12/2026: le risposte in *Decisioni prese › Risposte alle domande*.

1. *(risposta)* **Hard Reset**: i file che butta nel Cestino (a Cestino acceso), un repository di mezzo che fa
   rifiutare il reset, i file in conflitto nel Cestino e non rifiutati (l'Hard Reset è la via
   d'uscita solita da un merge), `submodule.recurse` spento per il reset, e con la conferma spenta
   il rifiuto senza domanda. Client A e Client B fanno un `reset --hard` con una conferma; Client F
   non ce l'ha. Proposta: sì a tutto.
2. *(risposta)* **Use Ours / Theirs / Base su un file che differisce dal lato scelto**: nel Cestino senza domanda,
   o una domanda? (Client K, *Accept Current/Incoming*, cambia il buffer dell'editor, che Ctrl+Z e la
   Local History riportano indietro; Client A e Client B scrivono sopra.) E *Restart Conflict
   Resolution*, che chiede già: anche nel Cestino? Proposta: Cestino, senza domanda, per tutti e
   quattro.
3. *(risposta)* **Stash rapidi**: senza dialogo, la domanda appare prima di partire (una lettura del guard prima
   dello stash), o lo stash parte e si ferma come l'autostash, dicendo perché? Proposta: la lettura
   prima, la domanda solo se qualcosa andrebbe perso.
4. *(risposta)* ***Stash Anyway***: va contro la regola "CtrlGit non cancella repository" dell'autostash. La tua
   decisione del 30/11 ("chiedere") dice di sì; confermi? In alternativa i file *Assume Unchanged*
   nel Cestino prima, e i repository sempre rifiutati.
5. *(risposta)* **Pull e rebase con autostash** nella fase 4, come dice la decisione del 30/11?
6. *(risposta)* **Un dialogo chiuso dal cambio di repository** rimesso da parte e ridato al ritorno (fase 1c), o
   resta che si chiude e la barra di stato lo nomina?
7. *(risposta)* **Classe 3**: il checkout (anche dopo l'autostash) che scrive sopra un file ignorato dove il ramo
   ha un file: resta come git, o va nel Cestino prima?
8. *(risposta)* **Classe 9**: un file ignorato dove git rimette una cartella va nel Cestino senza riga: aggiungere
   la riga nella conferma, o resta?

## Decisioni prese

### Risposte alle domande (Matteo, 05/12/2026)

1. **Hard Reset:** sì a tutta la proposta. Con il Cestino acceso i file che git butta vanno nel
   Cestino, compresi quelli in conflitto; un repository di mezzo fa rifiutare il reset; *Skip
   Worktree* è rifiutato prima; `submodule.recurse` è spento durante il reset; con la conferma
   spenta, il reset è rifiutato senza domanda se qualcosa andrebbe perso.
2. ***Use Ours* / *Use Theirs* / *Use Base* e il lato che cancella:** il file nel Cestino senza
   domanda, per tutti e quattro, anche *Restart Conflict Resolution*.
3. **Stash rapidi:** prima la lettura, poi la domanda solo se qualcosa andrebbe perso.
4. ***Stash Anyway*:** confermato: si chiede, con *Stash Anyway* e *Cancel*.
5. **Pull e rebase con autostash:** sì, entrano nella fase 4.
6. **Un dialogo chiuso dal cambio di repository:** no, resta chiuso e la barra di stato lo dice;
   la parte opzionale della 1c non si fa.
7. **Classe 3:** resta come git.
8. **Classe 9:** sì, la conferma nomina il file ignorato che va nel Cestino; passa dal *Fuori dal
   piano* alla fase 5.

**Un'altra decisione, punto aperto da fare dopo la 1c:** le righe della barra laterale scelte con
Ctrl+clic o Maiusc+clic si azzerano quando si cambia repository (il punto aperto della fase 1b).
Non è fatto nella 1c. **Fatto il 06/12/2026** (sessione delle correzioni piccole dopo la pulizia
della roadmap): `open_repository_now` le azzera al cambio, test
`e2e_rows_picked_in_the_sidebar_are_dropped_by_a_switch`.

### Rivalutazione delle fasi 4 e 5 (Matteo, 07/12/2026)

Le due fasi proteggono casi rari, e ogni protezione costa letture in più su Windows con
l'antivirus. Dopo la fase 3, Matteo ha scelto di farle **ridotte**:

- **Fase 4.** Il pull e il rebase con autostash chiedono, nominando cosa andrebbe perso, invece di
  rifiutare: la lettura c'è già (`autostash_refusal`), quindi niente processi in più. Per *Stash
  Changes…* con *Include untracked* e per gli stash rapidi, che oggi partono senza leggere,
  prima si misura sul nodo Windows quanto costa la lettura del guard prima dello stash: si fa
  solo se il costo è trascurabile; altrimenti resta in `docs/ROADMAP.md` con i numeri.
- **Fase 5.** Si fanno la **classe 8** (un discard in cui tutto resta dice *Discarded the other
  changes* invece di *Nothing was discarded*) e la **classe 9** (la conferma nomina il file
  ignorato che va nel Cestino dove git rimette una cartella, domanda 8). Le **classi 5 e 6**
  restano in `KNOWN` e nella voce della roadmap "Classi del generatore di invarianti non prese
  dalla fase 4", con il loro "Fatto quando"; prima si controlla se la 6 è già sparita con la
  correzione del minore 10 (`4875dd2c`), e se sì si toglie da `KNOWN` con il suo seme come test.

### Decisioni prese per la fase 1a (05/12/2026)

- **Forma.** Un metodo, `CtrlGitApp::open_dialog(root: String, modal: PromptModal)`, non un tipo
  `OpenDialog`: un tipo non aggiungeva nulla a una coppia radice-dialogo. Sta in un modulo nuovo,
  `app/open_dialog.rs`, con tutto ciò che mette un dialogo a schermo o lo rimette da parte
  (`offer_modal`, `show_dialog_over`, `show_pending_modal`, `apply_answer`, `bind_dialog`,
  `dialog_numbered`…), spostato da `app/shortcuts.rs` senza altri cambi. Il test dice "fuori da
  questo modulo" come `working_tree_rewrites.rs` dice "fuori dal guard".
- **Le aperture contate.** Fuori dai test le aperture dirette erano 68, non 70: app.rs 22,
  actions.rs 18, graph_tab.rs 15, submodules.rs 5, conflicts.rs 5, diffs.rs 1, push_refusal.rs 1,
  reflog_view.rs 1. Il `grep` del brief contava anche una chiusura (`= None`) e un `if let … =
  &mut self.prompt_modal`. A queste si aggiungono le due scritture degli helper (`show_dialog`, ora
  dentro `open_dialog`, e il ritorno di un dialogo messo da parte in `show_pending_modal`) e il
  dialogo che si sostituisce da sé (`*modal = Some(next)` in `render_prompt_modal`).
- **La radice.** Nelle azioni sincrone è `self.repo_root.clone()` scritto nel punto in cui il
  dialogo si apre: è il repository mostrato al clic, e la 1c lo sostituirà con la radice passata
  come argomento. Nelle risposte di un thread (`read_then`, `read_once_then`) è la radice
  catturata quando la lettura parte; nei canali di `messages.rs` è la `root` del lavoro finito.
- **Anche `offer_modal` e `show_dialog_over` prendono la radice** (19 chiamate), perché un
  dialogo nasca con la sua anche quando aspetta il suo turno in `pending_modal`. Il test che già
  vietava a `messages.rs` di aprire un dialogo sopra un altro ora vieta anche `open_dialog` lì.
- **Una radice non più mostrata non apre nulla.** `open_dialog` e `show_dialog_over` rifiutano un
  dialogo su un repository diverso da quello mostrato, e la barra di stato lo dice ("Not asked:
  '…' is about …, which is no longer shown"). Oggi nessun chiamante ci arriva: tutti passano il
  repository mostrato, o quello di una risposta che si applica solo mentre è mostrato. L'unico
  caso raggiungibile in teoria è il dialogo che passa la mano a un altro mentre il suo
  repository non è più mostrato; prima il secondo dialogo appariva legato al repository vecchio,
  con i pulsanti fermati dal controllo dopo il disegno; ora non si apre e lo si dice. È la difesa
  che la fase voleva; il controllo dopo il disegno in `app.rs` resta.
- **Il dialogo che passa la mano** (*Push Rejected* → *Confirm Force Push*, *Git LFS Locks* →
  *Force Unlock*) torna a chi lo disegna in `handed_over` e si apre con `open_dialog`, con un numero
  nuovo; prima teneva quello del dialogo che sostituiva. Non si vede: il fuoco segue anche il
  titolo, che cambia, e nessuno dei due dialoghi di partenza apre un selettore di file.
- **`bind_dialog` resta**, ma ora serve solo a pulire la radice di un dialogo chiuso e a legare i
  dialoghi che i test mettono a schermo a mano.
- **Cosa vieta il test** (`crates/ctrlgit-ui/tests/dialog_openings.rs`). Fuori da
  `app/open_dialog.rs` e dai test: un'assegnazione diversa da `None` a `prompt_modal`,
  `prompt_modal_root`, `prompt_modal_instance`, `answer_under_dialog` o `pending_modal`; un campo di
  una struttura che riceve un dialogo; `replace`, `insert`, `get_or_insert*`, `push_*`, `extend`;
  un `&mut` di questi campi passato a una funzione o legato a un nome; una scrittura attraverso un
  `*…modal`; un `PromptModal` scritto attraverso qualunque riferimento (un dialogo sostituito sul
  posto). Un'eccezione sola: `render_prompt_modal` riceve `&mut self.prompt_modal` per disegnarlo e
  chiuderlo. Il test non vede un dialogo scritto attraverso un riferimento con un altro nome e un
  valore che non si scrive `PromptModal::…`. Un blocco `#[cfg(test)]` che non si chiude alla sua
  indentazione fa fallire il test, invece di nascondere il codice che segue.

### Decisioni prese per la fase 1b (05/12/2026)

- **Forma.** Un modulo nuovo, `app/repo_windows.rs`, con `close_what_is_about_the_repository_left`
  spostata da `repo_tabs.rs`. Le finestre con una radice (`BranchDropMenu`,
  `CreatePullRequestWindow`, `CodeSearch`, `RangeDiff`, `SparseCheckoutWindow`) implementano il
  tratto `RepoWindow`: `root()` e `closed()`, che dice cosa scrivere nella barra di stato
  (`Closed::Unanswered(nome)`, `After(frase)` per le richieste già partite di *Create Pull
  Request*, `Silently`). Una funzione sola, `take_left`, chiude quelle di un'altra radice e annota
  la frase. Ciò che non ha una radice propria (la palette e il suo *Pick*, `take_file_path`,
  `upstream_of`, le domande delle Impostazioni, i popup di egui) riguarda sempre il repository
  mostrato e si chiude a ogni cambio, come prima. I dialoghi li chiude il loro modulo,
  `open_dialog.rs` (`close_dialogs_left`), perché solo lì si scrivono; Create PR e Search Code
  tengono il testo e la ricerca con due funzioni libere (`create_pull_request::keep_text`,
  `code_search::put_away`) che i loro metodi di sempre ora chiamano.
- **Il controllo: un pattern esaustivo, non un test sui sorgenti.** La funzione destruttura tutti
  i 291 campi di `CtrlGitApp` (`let CtrlGitApp { …, x: _, … } = self;`, senza `..`), in quattro
  gruppi commentati: ciò che il cambio chiude (legato per nome e usato sotto), i dialoghi (chiusi
  da `close_dialogs_left`), ciò che riguarda un repository ma controlla da sé la propria radice
  (le scelte di file del sistema, *Test Patch*, la domanda di git a un comando in corso), e il
  resto. Un campo nuovo fa fallire la compilazione (E0027) finché qualcuno non decide dove va.
  Una struct `Windows` con i soli campi delle finestre avrebbe spostato il problema (una
  finestra nuova messa fuori dalla struct sarebbe stata dimenticata uguale) e cambiato circa 200
  righe; un test sui sorgenti non sa riconoscere una "finestra". Il costo è una riga per ogni
  campo nuovo di `CtrlGitApp`, accanto a quella che già serve in `new()`. Le due struct che
  oggi tengono finestre proprie sono coperte allo stesso modo: `SettingsState`
  (`close_what_is_about_the_repository_left`, 77 campi) e `LargeRepo`
  (`window_about_a_repository`, 6 campi); la palette, Create PR, Search Code, Range-Diff si
  chiudono intere. **Il limite:** gli altri stati nominati interi (`inspector_state`,
  `sidebar_state`, `graph_state`, `reflog_state`, la console…) e la memoria di egui non sono
  guardati dentro. Oggi lì non c'è una domanda sul repository che sopravviva al cambio (il merge
  tool e la sua conferma li azzera `open_repository_now`; le note degli hook le scambia
  `RepoView`), ma una conferma in linea aggiunta lì compilerebbe senza che nessuno decida: va
  messa nel registro a mano. Destrutturare anche `InspectorState` e `SidebarState` chiuderebbe il
  buco al prezzo di un altro centinaio di righe; non l'ho fatto. A runtime il pattern prende
  solo dei riferimenti: nessun costo, e gira solo al cambio di repository.
- **Visto fallire.** Un campo finto aggiunto a `CtrlGitApp`, `SettingsState` e `LargeRepo` (con
  il suo valore in `new()`/`Default`) dà tre E0027 "pattern does not mention field", uno per
  registro; tolto, compila.
- **Due finestre dimenticate, corrette.** Le Impostazioni restano aperte al cambio di repository
  (`repo_view.rs`), e con loro restavano due conferme in linea sul repository lasciato:
  *Turn it on anyway?* dopo *Turn On for This Repository…* del file system monitor (*Turn On*
  scriveva `core.fsmonitor` nel repository mostrato dopo) e *Take …'s lock away?* dopo *Force
  Unlock…* nella pagina Git LFS (la domanda compariva, mai fatta, su un lock con lo stesso
  percorso nell'altro repository). Ora si chiudono e la barra di stato le nomina con le altre
  ("Closed 'Turn On for This Repository…' of the file system monitor, 'Force Unlock…' of
  '<percorso>' unanswered: about …"). *Turn On Globally…* non riguarda un repository e resta.
  Test: `e2e_the_questions_of_settings_about_a_close_when_b_is_shown`, che fallisce senza la
  correzione; voce *Fixed* nel CHANGELOG, una frase nella guida (sezione 12).
- **Lo scanner dei dialoghi** (`tests/dialog_openings.rs`) vede ora anche uno slot scritto in
  forma abbreviata (`prompt_modal,` in un pattern `let CtrlGitApp { … }` o in un
  inizializzatore): con il pattern esaustivo a una parola di distanza, legare `prompt_modal`
  per nome fuori da `open_dialog.rs` sarebbe passato inosservato (contro-revisione).
- **Tutto il resto è identico.** Stesse condizioni (`root != next` per le finestre con radice,
  sempre per le altre), stessi effetti, stessi messaggi nello stesso ordine; i test e2e che li
  controllano passano senza modifiche.
- **Punto aperto, corretto il 06/12/2026: le righe scelte nella sidebar.** Le righe scelte con Ctrl+clic o
  Maiusc+clic (`sidebar_state.picks`: rami, tag, stash, rami remoti) non si azzerano al cambio
  di repository: restano scelte nell'altro quelle con lo stesso nome (`main`, `stash@{0}`), e il
  tasto Canc vi propone *Delete Branches*/*Drop Stashes*, passando da `request_destructive`. Non è una
  finestra e una correzione cambierebbe un comportamento visibile: domanda a Matteo se
  azzerarle al cambio o tenerle per repository come la selezione del grafo (`RepoView`).
  Risposta del 05/12/2026: si azzerano al cambio; da fare dopo la 1c. Fatto il 06/12/2026.

### Decisioni prese per la fase 1c (05/12/2026)

- **Forma.** Il `match` sulle risposte (`DialogRun`) esce da `app.rs` e va in un modulo suo,
  `app/dialog_runs.rs`: `run_dialog(ctx, root, run, msg)`, chiamata subito dopo il disegno con la
  radice del dialogo. Fa prima il controllo di sempre (radice diversa da quella mostrata: niente
  gira, "Nothing was done: the dialog was about …"), poi passa `root` a ogni ramo. Le azioni
  prendono `root: &str`; quelle che servono anche ai clic e ai menu tengono il nome di prima, che
  passa il repository mostrato, e hanno una forma `…_in(root, …)` (`checkout_branch_in`,
  `queue_local_job_in`, `queue_retryable_job_in`, `queue_destructive_in`,
  `run_git_action_async_in`, `read_then_in`, `open_range_diff_in`, `load_pull_requests_in`,
  `mark_conflicts_resolved_in`, `write_editor_file_in`, `add_nested_as_submodule_in`,
  `open_discard_submodule_in`, `open_delete_submodule_in`, `open_branch_rebase_editor_in`);
  quelle chiamate solo da un dialogo prendono la radice e basta (`start_push_on`,
  `restart_conflicts`, `stage_nested`, `add_submodule`, `send_conflicts_to_ai`). Anche
  `remember_before_writes` e il messaggio "wait until … finishes" di `while_no_write`
  (`running_in`) guardano la radice data.
- **Inventario.** 23 risposte ricevono la radice: `Job`, `Destructive`, `RetryableJob`,
  `CreateBranch`, `ResetLocalToRemote`, `Checkout`, `Push`, `Submodule` (sei pulsanti: *Update*,
  *Update from Remote*, *Sync*, *Open*, *Discard Changes…*, *Delete This Submodule…*),
  `ReviewDrop`, `Merge`, `Rebase`, `RangeDiff`, `RefreshPullRequests`, `RestartConflicts`,
  `StageNested`, `AddNestedAsSubmodule`, `AddSubmodule`, `MarkResolvedWithMarkers`,
  `ResolveWithAi`, `SendCommitToAi`, `SaveOverChangedFile`, `CheckPatch`, `RemoveLockFile`;
  28 azioni in tutto.
  Non la ricevono, e non serve: `OpenSettings` (nessun repository), `TrustRepository`,
  `DontOpen` e i quattro `Leave` (aprono, chiudono o dimenticano un repository per percorso o per
  indice di scheda), `SaveLowConfidence` (le risposte dell'AI nell'editor di merge aperto).
- **Due risposte ristrette.** `DialogRun::Sidebar(SidebarAction)` e `DialogRun::Branch(BranchAction)`
  passavano per `handle_sidebar_action` e `handle_branch_action`, che da lì raggiungono 126
  funzioni, 54 delle quali leggono `self.repo_root` 94 volte (i menu interi; contate con gli
  stessi `STOPS` sul commit di partenza). Un dialogo ne usava sei e tre:
  ora *Edit Submodule* dà un `SubmoduleRun` (in `submodules.rs`) e il conflict preview e
  *Push Rejected* danno `Merge`, `Rebase`, `RangeDiff`. I rami di quei due menu chiamano le
  stesse funzioni nuove (`update_submodule`, `sync_submodule`, `update_submodule_from_remote`,
  `open_submodule`, `merge_into_current`, `rebase_current_onto`) con il repository mostrato.
  *Open This Submodule* ora porta il percorso relativo e la radice del dialogo lo completa
  (prima era la radice letta dallo stato del repository mostrato).
- **Una strada fuori dal controllo, portata dentro.** Il *Refresh* del dialogo *Pull Requests*
  passava un flag nella memoria di egui, letto dopo il controllo e senza radice
  (`load_pull_requests_async` sul repository mostrato). Ora è `DialogRun::RefreshPullRequests`
  e passa dal controllo come le altre. Non era un difetto raggiungibile: il cambio chiude il
  dialogo, e ricaricare l'elenco non cambia niente nel repository. Allo stesso modo *Remove lock
  file* (il dialogo del lock lasciato da un altro programma) toglieva il lock mentre il dialogo
  si disegnava, sulla radice del dialogo, e la risposta poteva poi dire "Nothing was done":
  ora è `DialogRun::RemoveLockFile`, dopo il controllo (contro-revisione). Il campo `root` di
  `PromptModal::SendCommitToAi` e di `DialogRun::SendCommitToAi` è tolto: era la radice del
  dialogo scritta due volte.
- **Il controllo: un test sui sorgenti che segue le chiamate, non un tipo.**
  `crates/ctrlgit-ui/tests/dialog_actions_root.rs` legge i sorgenti di `ctrlgit-ui` (senza
  stringhe, commenti e codice di test), trova i metodi dei blocchi `impl CtrlGitApp`, parte da
  `run_dialog` e segue `self.f(…)`, `app.f(…)` (le closure delle risposte) e `Self::f`; fallisce
  su ogni `self.repo_root`/`app.repo_root` che non sia un confronto (`root == self.repo_root` è
  permesso: chiede se è quello mostrato), con la catena delle chiamate. Non entra nelle funzioni
  di `STOPS`, ognuna col perché: `open_repository_now`, `open_repository`,
  `close_repo_tab_confirmed`, `remove_repository_confirmed` (aprono o lasciano un repository per
  percorso), `refresh_state`, `load_editor_file`, `reload_open_diff`, `open_conflict_file`,
  `open_next_conflict` (disegnano il repository mostrato, che mentre la risposta gira è quello
  del dialogo). Uno stop non più raggiunto fa fallire il test; il test controlla anche di
  raggiungere sette funzioni note (`queue_local_job_in`, `start_push_on`…), perché uno scanner
  rotto che non legge niente non passi, e che nessun altro file smonti un `DialogRun`
  (un `DialogRun::X`, o `Self::X` in un `impl DialogRun`, seguito da `=>`, `|`, `=` o da una
  guardia `if`; e nessun `use` o `type` che dia un altro nome a `DialogRun` o alle sue
  varianti); che `dialog_runs.rs` contenga solo `use` e blocchi `impl CtrlGitApp`; e che un
  metodo percorso non passi l'app a una funzione che il percorso non segue (una funzione libera,
  il metodo di un altro tipo). Segue anche `(*self).f(…)` e `CtrlGitApp::f(self, …)`. La
  contro-revisione, in due giri, aveva trovato che passavano una guardia, gli alias (`as`,
  `type`, una variante importata), un `impl DialogRun`, queste due forme di chiamata, e un
  `impl DialogRun` o una funzione libera nello stesso `dialog_runs.rs`: ora fanno fallire il
  test, provate sui sorgenti veri. Un tipo `DialogRoot` non sarebbe bastato: una
  funzione che lo riceve può comunque leggere `self.repo_root` accanto, e solo i sorgenti lo
  dicono. `rust_files`, `code_lines` e `test_only` passano da `dialog_openings.rs` a un modulo
  comune dei test, `tests/source_scan/mod.rs`.
- **Visto fallire**, tre volte, ognuna da sola: `merge_into_current` con `queue_local_job` al posto
  di `queue_local_job_in` (fallisce su `app.rs` in `queue_local_job`, catena `run_dialog ->
  merge_into_current -> queue_local_job`); un ramo che chiama `handle_branch_action` (28 letture,
  da `checkout_branch` a `run_git_action_async`); un `if let Some(DialogRun::Checkout(..)) = &run`
  in `app.rs` (fallisce: smontato fuori da `dialog_runs.rs`). I due test dello scanner provano su
  codice scritto apposta le chiamate su più righe, i confronti, stringhe, commenti, lifetime e
  `'{'`, e i metodi di altri tipi con lo stesso nome.
- **Nessuna azione agiva sul repository sbagliato.** Ogni `DialogRun` passava già dal controllo
  dopo il disegno, quindi `self.repo_root` era la radice del dialogo; niente CHANGELOG. Cosa
  cambia: senza il controllo, un'azione ora andrebbe nel repository del dialogo e non in quello
  mostrato. Il test e2e `e2e_a_dialog_of_a_repository_no_longer_shown_runs_nothing`
  (`e2e_tests/dialogs.rs`) mette a mano *Create Branch* di A con B mostrato: nessun ramo in A
  né in B, e la barra lo dice; lo stesso dialogo di B crea il ramo in B. Tolto il controllo
  fallisce, con il ramo creato in A (prima della fase sarebbe nato in B).
- **Limiti.** Il test non vede un metodo chiamato attraverso un riferimento con un altro nome
  (`let this = &mut *self`) o un puntatore a funzione non scritto `Self::f` o `CtrlGitApp::f`,
  né ciò che un dialogo fa da sé mentre si disegna (un campo, un selettore, gli appunti), e non segue i metodi degli altri tipi (che non
  hanno `repo_root`). Le azioni leggono ancora ciò che è a schermo, lo stato del repository
  mostrato (il ramo corrente, i sottomoduli, l'editor aperto): è giusto solo perché
  `run_dialog` non fa girare niente se il repository del dialogo non è quello mostrato. Il
  dialogo *Edit Submodule* cerca il sottomodulo nello stato del repository mostrato, come prima.
- **Domanda 6: no** (Matteo, 05/12/2026). Un dialogo chiuso dal cambio di repository resta
  chiuso e la barra di stato lo nomina, come oggi; la parte opzionale della 1c non si fa.
- **Le righe scelte nella sidebar** si azzerano al cambio di repository (decisione di Matteo del
  05/12/2026): non fatto qui, è un punto aperto da fare dopo la 1c. Fatto il 06/12/2026.


### Decisioni prese per la fase 2a (05/12/2026)

- **Forma.** `Guard::plan_a_hard_reset(commit)` in `ops/working_tree_guard.rs`, accanto a
  `plan_discarding` e `plan_a_restore`: legge e non cambia niente. `HardResetPlan`
  (`plan_hard_reset`, `preview`, `run`) usa gli strumenti di sempre: `check_asked`, poi
  `bin_planned`, poi `git -c submodule.recurse=false reset --hard -q <id>`, il tutto dentro
  `finish`. API: `ops::hard_reset(root, hash)` e `ops::hard_reset_asked(root, hash, shown)` (in
  `ops/replay.rs`, accanto a `reset`, con `with_the_bin_as_asked` come gli altri `*_asked`);
  `WorkingTreeAction::HardReset { commit }` per l'anteprima. Generalizzato, non copiato:
  `gitlinks_of` è ora un filtro di `modes_in` (il modo di ogni percorso in una revisione, un `git
  ls-tree`), che il reset usa per sapere se il commit ha un file dove qualcosa è di mezzo. Il
  commit è letto una volta per chiamata (`rev-parse <commit>^{commit}`) e il reset va a
  quell'id; fra la domanda e il clic vale perché grafo e reflog passano un hash intero.
- **Cosa conta come perso: il lavoro che nessun commit tiene**, non tutto ciò che differisce dal
  commit. Un file con il contenuto di `HEAD` che il reset cancella o riscrive non va nel Cestino:
  `ORIG_HEAD` tiene il commit (e il reflog, quando c'è). Prima del primo commit (un ramo orfano)
  è il commit di destinazione a tenere un file con il suo contenuto: si confronta con quello. Altrimenti un reset di cento commit indietro metterebbe
  nel Cestino migliaia di file committati. Il generatore lo tiene: ogni file cambiato è nominato
  perso, o aveva il contenuto di `HEAD`. Un file non tracciato con lo stesso contenuto che il
  commit scrive è nominato e messo nel Cestino lo stesso (un di più, come `lost` permette).
- **L'insieme, rifatto con Git 2.56** (ogni caso a mano, poi un test): buttate le modifiche in
  stage e non in stage; cancellati i file nuovi in stage, quelli con `add -N`, quelli che `HEAD` ha
  e il commit no; il file in conflitto riscritto (e il merge finito, `MERGE_HEAD` tolto); scritti
  sopra i non tracciati e gli ignorati dove il commit ha un file; una cartella dove il commit ha un
  file cancellata con tutto ciò che tiene (anche una cartella tracciata con dentro non tracciati e
  ignorati, un repository sano, uno con il `.git` rotto, il checkout di un sottomodulo, un
  repository annidato registrato come gitlink con la sua storia); un file non tracciato dove il
  commit ha una cartella o un sottomodulo cancellato; restano i non tracciati fuori dai piedi, una
  cartella dove il commit ha un gitlink, un sottomodulo che il commit non ha (git avvisa
  "unable to rmdir"), una cartella al posto di un file che il commit non ha ("unable to unlink");
  con `submodule.recurse=true` le modifiche dentro i sottomoduli buttate, con `-c
  submodule.recurse=false` tenute.
- **Quattro cose che il piano non diceva**, provate con Git 2.56:
  1. ***Assume Unchanged* non è sempre scritto sopra.** Con modifiche locali git le scrive sopra
     solo quando il commit ha la versione dell'indice; se il commit la cambia o non l'ha, git
     rifiuta tutto il reset ("Entry 'f' not uptodate. Cannot merge."), come per *Skip Worktree*.
     Rifiutato prima, con *Skip Worktree*, nella stessa frase. Nel primo caso le modifiche vanno
     nel Cestino.
  2. **git guarda i tempi del file, non il contenuto.** Un file marcato (l'uno o l'altro) che il
     commit cambia, solo risalvato uguale, fa rifiutare il reset lo stesso; una cartella al suo
     posto anche. CtrlGit non legge lo stat come git: quando un file marcato che il commit cambia è
     su disco con il contenuto dell'indice, prima del Cestino gira il controllo di git stesso, `git
     read-tree -n --reset -u <id>` (non cambia niente; prende `index.lock` per un attimo), e un suo
     rifiuto diventa il rifiuto del guard, con il messaggio di git. Un processo in più solo in quel
     caso.
  3. **Un repository annidato in cui il commit ha dei file** (non al suo posto: dentro): git ci
     scrive i file del commit sopra i suoi file tracciati. È anche questo un "repository di mezzo":
     rifiutato. La regola: una cartella con un `.git` (o un repository bare) sopra un percorso dove
     il commit differisce dall'indice o che l'indice aggiunge; ci rientra un file di un repository
     rotto messo in stage con `add -A`, che git cancellerebbe. Non un file che il reset rimette
     com'è nell'indice: un `.git` fatto in una cartella tracciata non blocca un reset a `HEAD`.
  4. **Nello sparse checkout git riapplica i pattern**: un file fuori dai pattern trovato su disco
     è cancellato e rimarcato *Skip Worktree*, con le sue modifiche, che l'anteprima nomina e il
     Cestino prende. È ciò che fa il checkout; l'invariante `tracked-file-hidden` del generatore
     non vale per l'Hard Reset, come non vale per l'autostash.
- **Con il Cestino spento** ciò che va è perso come con git, e l'anteprima lo nomina (`aside`
  vuoto: niente va nel Cestino); i repository e i file marcati sono rifiutati lo stesso.
- **Ingressi.** Grafo e reflog passavano già da `request_destructive(HardReset)`: cambia solo il
  ramo di `run_destructive`, che chiama `ops::hard_reset` e restituisce l'errore come i discard
  (`discard_error`: "Reset failed: Nothing was reset: …", in rosso, prima era un messaggio di
  stato normale); la riuscita dice *(in the Trash)* quando il Cestino ha preso qualcosa. La
  conferma resta a testo fisso e `guarded_action` non la lega al guard. Con `confirm_hard_reset`
  spento l'app chiama ancora `hard_reset`, senza la rilettura: il rifiuto senza domanda
  (`hard_reset_asked` con un'anteprima vuota, già nel core e provato) è della 2b.
- **Il divieto.** `"reset"` è una parola nuova di `tests/working_tree_rewrites.rs`: è una
  riscrittura quando l'array ha `"--hard"`, oppure quando non ha un modo che tiene i file
  (`--soft`, `--mixed`, `--keep`, `--merge`), ha un argomento che non è una stringa e la funzione
  in cui sta scrive `"--hard"` o fa un'opzione con `format!("--`; `bisect reset` no. **Visto
  fallire**: la `reset` di prima (`format!("--{}", mode)`) e un `["reset", "--hard", hash]`
  scritto in `replay.rs` danno due righe fuori dal guard. `ops::reset` ora traduce `soft`,
  `mixed`, `keep` in letterali e rifiuta `hard` (e un modo che non conosce). Limite: un modo fatto
  altrove e passato dentro non si vede. **Eccezioni del divieto: 4 (6 righe), invariate**: il
  reset `--hard` non era un'eccezione (il divieto non lo vedeva) ed entra direttamente nel guard.
- **Limiti che restano.** Nello sparse checkout un file non tracciato fuori dai pattern dove il
  commit ha un file va nel Cestino, mentre git lo lascerebbe (diventa un file tracciato con
  modifiche): niente si perde, ma CtrlGit fa più di git; i pattern non si leggono. Un contenuto
  solo in stage, senza il file su disco (`git add f; rm f`), va perso come con git senza essere
  nominato: il Cestino non ha niente da prendere, come nei discard. Un modo del reset fatto in
  un'altra funzione e passato dentro sfugge al divieto.
- **Contro-revisione** (un subagent con il diff, prove con Git 2.56). Trovato e corretto, ognuno
  con un test che lo tiene:
  1. *perdita*: una cartella dove il commit ha un file di primo livello che comincia con `:`
     (`:x`) era cancellata senza nome, perché `ls-tree` leggeva `:x` come magia dei pathspec;
     ora `--literal-pathspecs` (anche in `gitlinks_of`, che usa la stessa lettura);
  2. un link simbolico marcato, non cambiato, che il commit cambia faceva rifiutare il reset
     (`differing_from_index` conta un link come cambiato): ora decide il controllo di git;
  3. su un ramo orfano tutti i file dell'indice andavano nel Cestino: ora si confronta con il
     commit di destinazione;
  4. un `.git` fatto in una cartella tracciata bloccava anche un reset a `HEAD`: ora solo se il
     reset ci scrive file del commit o ne cancella dell'indice;
  5. il divieto non vedeva `"--hard"` in una costante, in un `push` sugli argomenti, in
     `["--", mode].concat()`, né una funzione con un `fn ` in un commento: ora ogni `"--hard"`
     fuori dal guard fa fallire il test, e la funzione si trova dalla sua prima riga;
  6. un rifiuto di `read-tree -n` per un'altra causa (un `index.lock`) era detto come quello dei
     file marcati: ora è detto com'è;
  7. tre frasi di guida, skill e piano dicevano più del codice (il reflog, le cartelle in cui si
     cancellano file, il ramo fra domanda e clic): corrette.
  Il limite dello sparse checkout e del contenuto solo in stage sono sopra.
- **Generatore.** `ActionSpec::HardReset { rev }` (verso `HEAD`, `HEAD~1` o `target`) in un caso
  su dieci, estratto con numeri suoi (`RESET_DRAW`, scelto perché nessun seme del piano e della
  roadmap né i tre fissati cambi azione: `PINNED` invariato; `CTRLGIT_INVARIANT_RESET=off` ridà
  le azioni di prima). Il giro di Windows passa da 10 a 11 casi: l'undicesimo del seme di default
  è un Hard Reset. Invarianti come gli altri, con tre adattamenti: un file cambiato può non essere
  nominato solo se aveva il contenuto di `HEAD`; i ref restano uguali tranne il ramo di `HEAD`,
  che va al commit; `tracked-file-hidden` non vale (sopra, punto 4). Ambito e righe (`scope`,
  `listed`): nessuno, il reset prende tutto l'albero. Prima volta: un caso solo, il punto 4.
  **Numeri**: 100 casi di default, 6 Hard Reset (4 fatti, 2 rifiutati), 11,4 s; con
  `CTRLGIT_INVARIANT_CASES=5000`, due volte (prima e dopo le correzioni della contro-revisione),
  606 s: 509 Hard Reset, 397 fatti e 112 rifiutati, nessuna violazione fuori da `KNOWN` (le
  classi note: 1, 2, 18, 6, 10 violazioni, come prima).
- **Prestazioni** (kernel Linux, 97 371 file, build release, 3 file cambiati e uno nuovo in
  stage): la lettura di un reset di 2000 commit indietro (40 462 percorsi diversi) 330 ms, verso
  `HEAD` 57 ms; l'anteprima di *Discard All* sullo stesso albero 145 ms. Un processo `git diff`
  che legge l'albero, due che leggono solo l'indice, uno `stat` per percorso diverso dal commit;
  niente per frame.
- **Verify** (05/12/2026, Linux): suite completa 2860 passati, 0 falliti, 35 ignorati; `clippy
  --workspace --all-targets -D warnings` pulito; `fmt --check` pulito; clippy per
  `x86_64-pc-windows-msvc` e `aarch64-apple-darwin` (toolchain di `~/.cache/ctrlgit-cross`)
  puliti. La suite nativa su Windows non è stata fatta: il nodo Windows è in preparazione.
  Matteo (05/12/2026): non serve prima della 2b; i due punti da provare sono nella sezione 2 della
  roadmap (*Windows*), per la passata della fase 6 o prima, se il nodo arriva.
- **Il repository di mezzo resta rifiutato** (Matteo, 05/12/2026): CtrlGit fa meno di git, che lo
  cancella con la sua storia; nella 2b nessun *Reset Anyway*.

### Decisioni prese per la fase 2b (05/12/2026)

- **Il ramo di partenza.** Il worktree della 2b era stato tagliato dal ramo dell'altra sessione
  (`claude/linux-windows-nodes`, `315ad587`), senza la 2a: il ramo è stato rimesso su `main`
  (`c2ecf083`) prima di cominciare, senza perdere niente (nessun commit suo).
- **Forma.** Nessun dialogo nuovo: la conferma dell'Hard Reset è la `DestructiveConfirm` dei
  discard, con la stessa lettura su un thread (`ask_destructive`, `read_then`, `GuardRead`).
  `guarded_action` dà `WorkingTreeAction::HardReset { commit }`; `GuardPreview::new` scrive la
  nota del reset sul thread (`hard_reset_note`), non a ogni frame. Le parole della conferma che
  cambiano fra discard e reset (lo spinner, i due tooltip del pulsante spento, l'errore della
  lettura) sono in `guard_words`. Il dialogo è largo come quelli che elencano file (560 punti).
- **Cosa dice.** Subito: "Hard reset the current branch to <id>? …: uncommitted changes are
  thrown away, and the commits after it leave the branch. Undo puts those commits back, not the
  changes thrown away." e dove vanno (il Cestino, o persi per sempre a Cestino spento). Dopo la
  lettura: i file persi, i primi otto uno per riga e poi quanti altri (un reset di cento commit
  indietro può buttare molto più di ciò che sta nella finestra), con dove vanno; oppure che niente
  di non committato va perso (e allora la domanda non promette più il Cestino); poi ciò che resta
  e perché (`note_besides`: *Skip Worktree*, ciò che sta dove il commit scrive i suoi file) e i
  sottomoduli che restano al loro commit con il loro lavoro; oppure il rifiuto del guard, con il
  pulsante spento.
- **La risposta** è `DialogRun::Destructive(action, read.ready())` come per i discard: gira in
  `run_dialog` con la radice del dialogo e chiama `hard_reset_asked` con l'anteprima mostrata.
- **Con la conferma spenta: `ops::hard_reset_unasked`**, nuovo nel core accanto a
  `hard_reset_asked`. È lo stesso controllo dell'anteprima vuota (`plan.run(Some(&vuota))`), ma
  con un messaggio suo: `hard_reset_asked` con un'anteprima vuota direbbe "the working tree
  changed since the question", falso quando nessuna domanda c'è stata. Il messaggio nomina i
  file e dice come andare avanti: "Nothing was reset: it would throw away 'a.txt', which no commit
  holds, and the Hard Reset confirmation is off, so nothing was asked. Commit or stash it first,
  or turn the confirmation on (Settings → Confirmations → Hard reset, …)". Una lettura sola. La
  descrizione dell'impostazione lo dice prima che succeda (`feature-completeness`, regola 4).
- **L'errore** passa da `discard_error`, che per tutto ciò che non è `PartlyDone` ora chiama
  `failed()`: il testo non cambia, i rifiuti del guard passano da un punto solo.
- **Ingressi.** Solo il grafo e il reflog: l'Hard Reset non ha voci nella palette né altri menu
  (*Reset local branch to remote* è un'altra azione, con l'autostash). Nessuna voce nuova nella
  palette: il reset va a un commit scelto con il mouse, e verso `HEAD` è *Discard All*, che c'è.
- **Test.** Core: `the_unasked_hard_reset_refuses_to_throw_work_away_and_says_how_to_go_on`.
  e2e (`rewrite.rs`): `e2e_hard_reset_confirmation_waits_for_the_guard_and_names_what_goes_to_the_bin`
  (pulsante spento mentre legge, i file nominati, *Undo* nel testo, `exercise_window`, *Cancel*
  non tocca niente, confermato i file nel Cestino finto), `…_is_off_for_a_repository_in_its_way`,
  `e2e_hard_reset_without_its_confirmation_refuses_to_throw_work_away`,
  `e2e_hard_reset_refuses_what_changed_since_its_question`; l'e2e della 2a che cliccava *Hard
  reset* su un reset rifiutato è assorbito da questi (ora il pulsante è spento). In
  `e2e_layout_survives_very_long_names` un passo con il file dal percorso lungo nominato, messo
  dopo quello della console: la lettura aggiunge comandi alla console e spingeva fuori vista la
  riga che quel passo cerca (visto fallire).
- **Contro-revisione** (un subagent con il diff, prove con git). Niente di grave; corretto:
  1. *perdita senza nome*: una versione solo in stage con il file cancellato dal disco (`git add
     f; rm f`) era buttata senza essere nominata (il limite noto della 2a): la domanda diceva
     "Nothing uncommitted is thrown away" e, a conferma spenta, il reset partiva senza chiedere.
     Ora il guard la legge con lo stesso `git diff --cached` di prima (`--name-status` al posto
     di `--diff-filter=A`: nessun processo in più) e la mette in `WorkingTreePreview::lost_staged`;
     la nota la nomina, persa comunque (il Cestino non ha niente da prendere), `hard_reset_unasked`
     la rifiuta e `check_still` la conta (una nuova dopo la domanda ferma il reset). Test core
     `a_staged_version_with_no_file_on_disk_is_named_and_not_lost_unasked`. Per i discard il
     limite resta com'è;
  2. la guida diceva che la domanda resta sul suo repository se si cambia repository: il cambio la
     chiude e niente parte; corretto;
  3. CHANGELOG e skill dicevano "ogni file" dove la nota ne nomina otto e quanti altri: corretti;
  4. a Cestino spento la domanda e la nota dicevano "lost for good" due volte, o "lost for good"
     accanto a "nothing uncommitted is thrown away": letta l'anteprima, la domanda non dice più
     dove vanno i file (lo dice la nota), anche su un rifiuto;
  5. la nota del Cestino lento di Windows diceva "the discard waits": ora dice l'azione;
  6. "Commit or stash it first": uno stash senza `-u` lascia i non tracciati che stanno dove il
     commit scrive, e il reset resterebbe rifiutato: ora "stash it with the untracked files
     included";
  7. `ask_destructive` copiava due volte tutte le righe della lista per un reset che non le usa:
     non più;
  8. un test unitario della nota e della domanda (Cestino spento, versioni solo in stage, niente
     da perdere, la frase del Cestino tolta dopo la lettura).
  9. un e2e dal reflog (`e2e_hard_reset_from_the_reflog_asks_the_same_question`);
  10. il rifiuto del Cestino che non terrebbe i file diceva "Nothing can be discarded" anche per
     il reset: ora "This can't run with the Trash: it would not keep the files it throws away".
  Lasciati, come nit: il passo dei nomi lunghi guarda le sovrapposizioni del dialogo
  (`overlay_problems`), come gli altri dialoghi di quel test, e solo alle tre misure della
  finestra normale; il primo passo dell'e2e mette il dialogo "in lettura" a mano, come l'e2e dei
  discard, per tenerlo in quello stato.
- **Limite che resta.** Quando un file ha una versione in stage e un'altra su disco, il Cestino
  prende quella su disco; quella in stage va persa come con git. La domanda dice "as they are
  now".
- **Prestazioni.** Nessun processo git in più per la lettura (lo stesso numero di prima:
  `a_hard_reset_runs_a_handful_of_git_commands` invariato), uno `stat` per versione in stage
  senza file; la nota è scritta una volta sul thread; per frame solo il disegno delle stringhe.
- **Prova nella finestra vera** (Xvfb, build debug del worktree, `CTRLGIT_CONFIG_DIR` e il
  Cestino, `XDG_DATA_HOME`, in una cartella di prova, due repository usa e getta): dal menu del
  grafo *Hard (discard all changes)* verso `base` con una modifica, un file nuovo in stage e una
  modifica in `src/`: la domanda nomina i tre file e dice che vanno nel Cestino (non il file che
  `HEAD` ha e `base` no); confermato, il ramo è a `base` e i tre file sono nel Cestino. Verso il
  commit che ha un file `vendor` dove ora c'è un repository: la domanda dice il rifiuto e
  *Hard reset* resta spento; cliccato, niente parte (nessun `reset --hard` nel registro dei
  comandi, il repository intatto). La lettura è troppo veloce per fotografare *Checking…*: la
  tiene l'e2e.
- **Verify** (05/12/2026, Linux, dopo le correzioni 1–8 della contro-revisione; dopo la 9 e la 10
  i test dell'Hard Reset, del Cestino e dell'anteprima, core e UI): suite completa 2866
  passati, 0 falliti, 35 ignorati; `clippy --workspace --all-targets -D warnings` pulito; `fmt
  --check` pulito; clippy per `x86_64-pc-windows-msvc` e `aarch64-apple-darwin` (toolchain di
  `~/.cache/ctrlgit-cross`) puliti. La suite su Windows non è stata fatta: `scripts/win.sh` non
  è su `main` (è sul ramo `claude/linux-windows-nodes`).
- **Due frasi della conferma** (Matteo, 05/12/2026, dagli screenshot): nella domanda il rifiuto
  del guard non comincia più con "Nothing was reset:", che suonava come un'operazione fallita
  prima di ogni clic, ma con "The reset can't run:"; dopo un rifiuto vero (barra di stato,
  conferma spenta, "changed since the question") resta "Nothing was reset: …". E "(3 files): They
  go to the Trash…" diventa due frasi: "(3 files). They go to the Trash…".

### Decisioni prese per la fase 3 (06/12/2026)

- **Base.** Il worktree partiva da `main` a `28e5c3a1`, come chiesto.
- **Cosa fanno git e gli altri** (`git-semantics`). `git checkout --ours/--theirs -- f`, `git
  checkout-index --stage=1 --force -- f` e `git rm -f -- f` scrivono sopra (o cancellano) il file
  com'è, senza dire niente. Client K (*Accept Current/Incoming*) cambia il buffer dell'editor, che
  Ctrl+Z e la Local History riportano indietro; Client A, Client B e Client F scrivono sopra. CtrlGit
  fa di più (il Cestino) e lo dice nella barra di stato, senza domanda (Matteo, domanda 2).
- **Provato con Git 2.56, ciò che il piano non diceva.** `checkout --theirs`, `checkout-index
  --force` e `checkout --conflict=merge` cancellano anche una **cartella al posto del file** con
  tutto ciò che contiene, **un repository annidato con la sua storia** compreso, e un **file dove va
  una cartella del percorso**; un link al posto del file è sostituito (il suo bersaglio resta); `rm
  -f` rifiuta una cartella ("Is a directory"); `git checkout --stage=2` non esiste (`unknown
  option`).
- **Forma.** Nel guard: `keep_a_conflict_version(root, path, stage, chosen)` (i tre lati e quello
  che cancella), `restart_conflicts(root, targets, unmerged, resolve_undo)` (i comandi di *Restart*,
  spostati da `conflict.rs` con le loro letture rimaste là), entrambe con `Guard::plan_conflict_files`
  (che riempie `lost`, `aside` e `to_bin`), poi `bin_planned` e i comandi dentro `finish`, come la 2a.
  Nessuna domanda, quindi niente `check_asked` (la domanda di *Restart* è a testo, non un'anteprima).
  `conflict.rs` tiene l'API: `resolve_conflict_with_side` e `resolve_conflict_with_base` restituiscono
  ciò che il Cestino ha preso (`Vec<String>`), `restart_conflict_resolution` un `RestartedConflicts {
  files, binned }`; `conflict_bin_note` scrive la coda del messaggio ("; 'f' as it was is in the
  Trash").
- **Il confronto.** Con il contenuto del lato, mai con i marcatori: `git hash-object --stdin-paths`
  del file (con i filtri e le fini di riga di `.gitattributes`, come `git add`) contro l'id del lato;
  un link si confronta solo con un lato che è un link (il bersaglio con `hash-object --stdin
  --no-filters`), un file solo con un lato che non lo è; un nome che `--stdin-paths` non legge (a
  capo, virgolette in testa) conta come diverso. Per i lati il confronto è con **il lato scelto**,
  alla lettera della decisione: un file rimasto con i marcatori che git ha scritto va nel Cestino
  anche lui (non si leggono i marcatori per dire che è intatto), e così uno che ha il contenuto
  dell'altro lato. Per *Restart*, che non scrive un lato, il file va nel Cestino quando non è
  **nessuna** delle versioni del conflitto (stage e resolve-undo): quelle restano da riprendere con i
  lati. Un processo `hash-object` per clic (uno in più per un link), anche a Cestino spento.
- **Ciò che sta dove git scrive il file** (`in_the_way`, la regola dei restore): una cartella di
  sole cartelle non perde niente; una con un repository fa rifiutare, Cestino o no ("CtrlGit does
  not delete repositories"); altrimenti va nel Cestino intera (nominata `f/` in `aside`). Il lato
  che cancella non scrive, e git rifiuta da sé una cartella.
- **Cestino spento** (decisione di questa fase, con `git-semantics`): il lato scrive sopra il file
  come git e come oggi, e il messaggio non promette nessun Cestino; *Restart* idem, e la sua domanda
  dice che il lavoro si perde ("… is lost: Move discarded files to the Trash is off in Settings →
  Confirmations"). Ciò che sta **di mezzo** invece (una cartella, un file al posto di una cartella)
  fa rifiutare, con la frase che dice cosa spostare o di accendere il Cestino: è la regola del
  guard per i restore ("with the bin off it stays and is named"), e nessuna domanda l'ha nominato.
- **La domanda di *Restart*** è scritta da `restart_conflicts_question` con il Cestino com'è nel
  frame del clic. (Dopo la fase 3 la risposta va in coda come lavoro del repository, quindi il
  Cestino promesso al clic passa al lavoro con `with_the_bin_as_asked`, come per i lati.) Con il Cestino acceso: "… goes to the Trash first: each file as it
  is now, unless it is exactly one side's version or the base, which stay to pick again."
- **`submodule update` nel guard.** `update_submodules(root, SubmoduleUpdate { paths, init, remote,
  recursive, after })` fa sempre prima `refuse_files_where_git_checks_out`: *Update Submodules*,
  l'aggiornamento dopo un checkout, quello dal remoto e il lato di un sottomodulo in conflitto
  (`keep_a_conflict_commit`, che controlla, registra con `update-index --cacheinfo` e aggiorna)
  passano da lì; `put_submodules_back` (`--checkout`) c'era già. Anche `git rm -f` di *Delete
  Submodule* entra nel guard (`remove_submodule_entry`), come `deinit` nella U5. Il checkout dentro
  un sottomodulo scrive sopra i suoi file ignorati dove il commit ha un file: è la classe 3 (domanda
  7), resta come git.
- **Il divieto** (`tests/working_tree_rewrites.rs`) guadagna `"checkout-index"` (non con
  `--prefix=` o il `prefix_arg` che lo tiene: il merge tool scrive BASE/LOCAL/REMOTE in una
  cartella sua; un nome qualunque con "prefix" non basta più, dalla contro-revisione), `"rm"` (non con
  `--cached`, `-n`, `--dry-run`) e `"update"` in un array con `"submodule"` (ogni `submodule
  update`, non solo `--checkout`). **Visto fallire**: con `conflict.rs` e `submodule.rs` di prima,
  15 righe fuori dal guard. **Eccezioni: da 4 (6 righe) a 1 (1 riga)**, resta solo *Stash
  Changes…* (fase 4). *Mark resolved* di un file sparito dal disco passa da `rm -f` a `rm --cached
  -f` (stesso effetto, e un file salvato lì nel frattempo resta), invece di un'eccezione.
- **Tre difetti trovati e corretti per strada**, ognuno con un test:
  1. *Restart* di un conflitto modifica/cancella già risolto chiamava `git checkout --stage=2`, che
     non esiste: falliva in silenzio e il file restava cancellato. Ora `checkout-index --stage=N
     --force` con il lato che ha il file, come lo lascia il merge;
  2. il messaggio dell'esito (*Used … version for …*, *Resolved …*, *Restarted …*) era sostituito da
     "Repository refreshed" all'arrivo della rilettura: ora resta (`status_after_refresh`, come
     *Mark resolved*);
  3. il lato di un sottomodulo il cui checkout git fermava (modifiche dentro) diceva solo l'errore di
     git, con il conflitto già risolto nell'indice: ora `PartlyDone`, "resolved with that commit,
     but git did not check it out…".
- **Palette** (`feature-completeness`): *Git: Restart Conflict Resolution…*, che apre la stessa
  domanda del pulsante (non disponibile senza operazione né conflitti: "No conflicts to restart").
  I comandi per i lati del file aperto nel merge tool sono in roadmap (*Bassa priorità*, "I lati di
  un conflitto nella palette"). La descrizione dell'impostazione *Move discarded files to the
  Trash* nomina ora Hard Reset, i lati e *Restart*.
- **Generatore.** Nessuna azione nuova: gli stati di `random_repos` hanno conflitti solo da uno
  stash applicato (`StashConflict`, un file scritto per ultimo, senza niente di mezzo), quindi
  un'azione dei lati vedrebbe sempre lo stesso caso (il file con i marcatori, nel Cestino); i casi
  che contano (cartella, repository, file al posto di una cartella, link, filtri, binario, Cestino
  spento, modifica/cancella, sottomodulo) sono test fissi in `tests/conflict_sides.rs`.
- **Test.** Core `tests/conflict_sides.rs` (24, sei dalle contro-revisioni: il lato che
  cancella un sottomodulo con lavoro dentro e pulito, lo stesso quando il lato che l'ha cancellato
  è quello corrente (file sciolti, un repository, un ignorato, pulito; visto fallire senza la
  lettura della cartella), un link scritto come file con `core.symlinks=false`, un link al posto di una cartella del
  percorso, un file CRLF uguale byte per byte al lato, *Restart* di un modifica/cancella insieme a
  un file con i due lati; quello CRLF visto fallire senza la correzione): un lato su una risoluzione a metà, sui marcatori di
  git, su un file che è già il lato (binario), un binario con l'altro lato, Cestino spento, la base,
  il lato che cancella (acceso e spento), il lato che tiene il file com'è, i filtri (`eol=crlf`),
  cartella di mezzo (acceso e spento), repository di mezzo (tutti e tre i lati, acceso e spento),
  file al posto di una cartella (acceso e spento), un link (solo Unix), *Restart* (una risoluzione e
  un lato, acceso e spento; un file cancellato; un repository e una cartella di mezzo), la nota, il
  sottomodulo. In `test_conflict_ops.rs` il test di *Restart* ora guarda anche il file. e2e
  (`conflicts.rs`): `e2e_a_side_kept_over_a_changed_file_says_the_file_is_in_the_bin`,
  `e2e_restart_conflicts_says_where_the_resolution_goes_and_bins_it` (domanda a Cestino spento e
  acceso, dal pulsante e dalla palette, il file nel Cestino, il messaggio); in
  `e2e_files_with_leftover_markers_are_marked_resolved_only_when_confirmed` il messaggio di *Mark
  resolved* dopo la rilettura; nella palette
  `restart_conflicts_is_offered_only_with_something_to_put_back`.
- **Prestazioni.** Nessuna lettura per frame: tutto al clic, come prima. In più per clic, solo a
  Cestino acceso: un `git hash-object` (uno per link; un secondo, senza filtri, solo per i file
  che differiscono dopo il primo) e un `stat` per cartella del percorso; il `rev-parse
  --show-toplevel` e i due `stat` dei lock solo quando il Cestino prende qualcosa: *Use incoming
  version* passa da 2 processi (`checkout`, `add`) a 3 (`hash-object` in più) quando il file è già
  il lato, a 5 quando il Cestino lo prende (contati nella prova nella finestra: `hash-object`,
  `rev-parse`, `checkout --theirs`, `add`, più il secondo `hash-object` quando il primo differisce);
  a Cestino spento nessun processo in più. *Restart* di un file da 2 (`ls-files --resolve-undo`,
  `checkout --conflict=merge`) a 3–4; con N conflitti, i file senza i due lati (modifica/cancella,
  sottomodulo) vanno subito uno per uno e gli altri restano in lotti, invece di far fallire il
  lotto intero e rifare ogni file con il suo processo (prima della contro-revisione: N+3). Le
  azioni giravano già sul thread della finestra (`while_no_write`), e così restano: spostarle su un lavoro cambia tutti i seguiti del
  merge tool, ed è in roadmap (*Bassa priorità*, "I lati di un conflitto e *Restart* girano sul
  thread della finestra"). Fatto dopo la fase 3: i lati e *Restart* vanno in coda
  (`queue_local_job_in`), con un seguito che apre il conflitto dopo o chiude il merge tool.
- **Contro-revisione** (06/12/2026, un agente nuovo con il diff e l'intento, riproducendo con Git
  2.56 a mano). Confermati e corretti:
  1. **Perdita di dati**: il lato che cancella un sottomodulo in un conflitto modifica/cancella
     passava da `keep_a_conflict_version` e faceva `git rm -f`, che toglieva la cartella del
     sottomodulo con le modifiche e i file non tracciati, senza Cestino. Ora
     `remove_a_conflict_submodule`: `git rm` senza `-f`, come git, che rifiuta finché il
     sottomodulo ha lavoro ("has local modifications", anche per i soli non tracciati, provato) e
     lo toglie pulito (la storia resta in `.git/modules`); il rifiuto dice cosa fare.
  2. **Perdita fuori dal repository e messaggio falso**: una cartella del percorso sostituita da un
     link verso un'altra cartella faceva cancellare a `git rm -f` il file di là, mentre la barra di
     stato diceva che era nel Cestino (il Cestino non passa i link, e il file veniva tolto dalla
     lista in silenzio). Ora un link al posto di una cartella del percorso fa rifiutare ogni lato e
     *Restart*, Cestino o no; e il risultato nomina ciò che il Cestino ha preso, non il piano.
  3. **Rumore nel Cestino**: con `text=auto` (o `core.autocrlf`) e versioni salvate con CRLF, `git
     hash-object` con i filtri dà un id diverso dalla versione, mentre `git add` tiene il CRLF; un
     file già uguale al lato finiva nel Cestino. Ora i file che differiscono si confrontano anche
     senza filtri, con tutte le versioni (anche un link scritto come file con
     `core.symlinks=false`): byte per byte uguale a una versione, niente da perdere.
  4. **La palette offriva *Restart* dove il pulsante no**, e con niente da rimettere diceva
     "Restarted conflict resolution for 1 file(s)" e cancellava il messaggio scritto nel banner.
     Ora una regola sola (`conflicts_restartable`) per il pulsante e la palette, e con zero file
     "Nothing to restart…" senza toccare niente.
  5. **Processi**: un modifica/cancella faceva fallire il lotto di `checkout --conflict=merge` e
     rifare ogni file da solo; ora diviso prima (sopra, *Prestazioni*). A Cestino spento niente
     `hash-object`: nessuno legge il risultato.
  6. **Errori a metà di *Restart***: un errore dopo che dei file sono tornati in conflitto è ora
     `PartlyDone` e li nomina (la finestra rilegge lo stato).
  7. **La domanda di *Restart* prometteva troppo**: una risoluzione messa in stage e poi cambiata
     sul disco perde la versione in stage, come con git (`checkout -m` ricostruisce l'indice). La
     domanda ora promette solo il file su disco: "… is replaced: each file as it is on disk now goes
     to the Trash first, unless …". **Limite che resta**, come per l'Hard Reset.
  8. **Nomi**: una cartella nel Cestino è nominata con la `/` finale (era senza); un errore di
     `open_next_conflict` dopo un lato non è più coperto dal messaggio del lato alla rilettura.
  9. **Il divieto**: l'eccezione di `checkout-index` guardava "prefix" in qualunque nome, ora solo
     `--prefix=` o `prefix_arg`. Non corretti qui, in roadmap (*Bassa priorità*, "Il divieto vede
     solo gli array letterali, e due `apply` scrivono fuori dal guard"): un comando costruito a
     pezzi sfugge al divieto (nessuno oggi), e `apply --reverse` e `stash apply` scrivono fuori dal
     guard (git rifiuta da sé sopra le modifiche).

  Tenuto dalla revisione: nomi strani (spazi, unicode, `-` iniziale, `:`, glob, tab, `\`),
  resolve-undo vecchio (git lo svuota al passo successivo), *Restart* di un sottomodulo (resta come
  git), le cose di mezzo, `eol=crlf`, il Cestino che rifiuta o un lock (niente parte), gli errori
  dopo il Cestino (`PartlyDone`).
- ***Mark all resolved*** (visto nella prova nella finestra): il suo messaggio era coperto da
  "Repository refreshed" come quello dei lati; ora resta (`status_after_refresh`).
- **Prova nella finestra vera** (06/12/2026, Xvfb `:99`, build debug del worktree,
  `CTRLGIT_CONFIG_DIR` e il Cestino, `XDG_DATA_HOME`, in una cartella di prova, un repository usa e
  getta con un merge in conflitto su `a.txt` e `logo.bin`): `a.txt` risolto a mano a metà (il primo
  blocco scritto a mano, il secondo con i marcatori), `logo.bin` riscritto a mano. Nel merge tool
  *Use incoming version* su `logo.bin`: il registro dei comandi mostra `hash-object --stdin-paths`,
  `rev-parse --show-toplevel`, `checkout --theirs`, `add`; il file scritto a mano è nel Cestino e
  il registro dei messaggi dice "Used incoming version for 'logo.bin'; 'logo.bin' as it was is in
  the Trash". Poi `a.txt` finito a mano, *Mark all resolved*, e dalla palette *Git: Restart
  Conflict Resolution…*: la domanda dice il Cestino ("… goes to the Trash first: each file as it
  is now, unless …", il testo di prima della correzione 7); *Put markers back*:
  `ls-files --resolve-undo`, `hash-object`, un solo `checkout --conflict=merge` per i due file;
  `a.txt` scritto a mano nel Cestino, `logo.bin` (era il lato incoming) no; i due file di nuovo in
  conflitto; "Restarted conflict resolution for 2 file(s); 'a.txt' as it was is in the Trash".
  L'avviso di git "Cannot merge binary files" resta nella console come avviso (uscita 0). Le
  correzioni della contro-revisione sono venute dopo questa prova e sono tenute dai test.
- **Seconda contro-revisione** (06/12/2026, un altro agente nuovo sulle correzioni, con Git 2.56 a
  mano). Confermati e corretti:
  1. **Perdita di dati, ancora**: `git rm` senza `-f` controlla il lavoro del sottomodulo solo
     quando il lato corrente (stage 2) è il sottomodulo (`check_local_mod` in `builtin/rm.c`);
     quando il lato corrente è quello che l'ha cancellato (un rebase su un ramo che l'ha tolto,
     un merge su quel ramo) cancella la cartella con tutto, anche un repository con commit unici.
     Ora `remove_a_conflict_submodule` legge prima la cartella: un `.git` cartella (repository
     non assorbito) fa rifiutare; file senza un checkout fanno rifiutare; un checkout con
     `git status --porcelain --untracked-files=all --ignored` non vuoto fa rifiutare; poi `git rm`.
  2. **Gli ignorati dentro un sottomodulo pulito** se ne andavano con `git rm` (git li ignora): ora
     fanno rifiutare anche loro (`--ignored`), come dice la frase.
  3. **Un link scritto come file** (`core.symlinks=false`, il default di Windows) con solo versioni
     link finiva sempre nel Cestino: ora passa dal confronto byte per byte.
  4. **Instradamento**: un file sul disco dove il sottomodulo stava (l'altro lato l'ha reso un
     file) è il lato di un file (nel Cestino, poi `rm -f`), non di un sottomodulo. Gli altri
     rifiuti di `git rm` (un `.gitmodules` cambiato e non in stage, un nome che git non trova)
     restano l'errore di git, con "Could not use selected conflict version".
  5. **Limite che resta**: `conflicts_restartable` è la regola del pulsante di prima della fase
     (qualcosa in stage o modificato nell'editor); durante un merge i file uniti senza conflitto
     sono già in stage, quindi *Restart* è offerto anche prima di aver risolto qualcosa, e un file
     ancora con i marcatori di git va nel Cestino (`checkout --conflict=merge` scrive le etichette
     "ours"/"theirs", non "HEAD"/il ramo: i byte differiscono). Niente si perde, è rumore nel
     Cestino. In roadmap (*Bassa priorità*, "*Restart* offerto prima di aver risolto qualcosa").
- **Seconda prova nella finestra, dopo le correzioni** (06/12/2026, stessa preparazione): un merge
  in cui il lato corrente ha tolto il sottomodulo `lib` e l'altro l'ha aggiornato, con un checkout
  di `lib` e un `notes.txt` mio dentro (il caso che la seconda contro-revisione aveva visto
  cancellare). *Use current version*: un solo `git status --porcelain --untracked-files=all
  --ignored` in `lib`, nessun `git rm`; il messaggio "Could not use selected conflict version:
  Nothing was changed: the submodule 'lib' holds changes, untracked or ignored files, …";
  `notes.txt` al suo posto, il conflitto ancora aperto. Tolto `notes.txt`, di nuovo: `git rm -q
  -- :(literal)lib`, la cartella tolta, la storia in `.git/modules/lib`, "Used current version for
  'lib'".
- **Verify** (06/12/2026, sul codice finale, dopo le due contro-revisioni): `fmt --check` pulito;
  `clippy --workspace --all-targets -D warnings` pulito; suite Linux completa 2928 passati, 0
  falliti, 35 ignorati (118 binari); suite Windows (`scripts/win.sh test`) 2819 passati, 0
  falliti, 36 ignorati (119 binari, 37 minuti) e `win.sh clippy` pulito; clippy per
  `aarch64-apple-darwin` e `x86_64-pc-windows-msvc` (toolchain di `~/.cache/ctrlgit-cross`)
  puliti. I due test dei sottomoduli noti per essere instabili
  (`e2e_a_submodule_update_cancelled_halfway_names_what_it_left`,
  `e2e_deinitialize_names_the_work_and_bins_it_with_the_bin_on`) sono passati su Linux e su
  Windows.

### Decisioni prese per la fase 4 (07/12/2026)

Fase fatta senza Matteo (pieni poteri alla regia fino alla 0.30.0): le decisioni segnate **da
rivedere con Matteo** sono state prese nel modo più prudente (niente perso, niente processi in
più) e si possono cambiare.

- **Base.** Il worktree è stato portato a `main` a `dc6e7e7c` (`git merge --ff-only main`, come
  chiesto dalla regia): il commit dei lati di un conflitto in coda e di `exec.rs` che non
  interroga più ogni 20 ms. Le misure sono fatte da lì.
- **La premessa del piano non era esatta.** Il pull e il rebase con autostash **non** passano da
  `autostash_refusal` (solo il checkout con autostash lo fa): usano l'autostash di git
  (`pull --autostash`, `rebase -i --autostash`), senza nessuna lettura prima. Quindi "la lettura
  c'è già" non vale: andava trovata una lettura che non costasse processi.
- **Cosa fa git (2.56, provato a mano).** L'autostash di git è `stash create` più `reset --hard`:
  salva solo le modifiche ai file tracciati, poi il reset **cancella** ciò che sta dove l'ultimo
  commit ha un file (una cartella fatta al posto di un file cancellato, con dentro file ignorati,
  non tracciati o un repository annidato con la sua storia) e un file non tracciato o ignorato
  dove il commit ha una cartella. Una cartella di sole cartelle non perde niente. L'autostash di
  git **tiene** le modifiche di un file *Assume Unchanged*, i non tracciati altrove, un repository
  rotto in una cartella non tracciata, e rifiuta da sé un non tracciato al posto di un file del
  commit ("would be overwritten by reset"). Un link al posto di una cartella fa fallire
  l'autostash senza toccare niente.
  Lo stash dell'utente dell'albero intero: `git stash push` (senza `-u`) perde un repository
  annidato, i file ignorati e non tracciati in una cartella dove il commit ha un file, e le
  modifiche *Assume Unchanged*; `stash push -u` perde il repository annidato di mezzo, i file
  ignorati di mezzo, le modifiche *Assume Unchanged* e un repository rotto in una cartella non
  tracciata (pulita dallo stash); i non tracciati di mezzo li salva. Gli stash di percorsi (`stash
  push [-u] -- paths`) e `--staged` non perdono niente in questi casi (si fermano con un errore):
  restano senza domanda. Un file *Assume Unchanged* messo nel Cestino: il reset dello stash
  riscrive la versione di `HEAD`, il segno resta, e il pop va.
- **Forma, core.** In `working_tree_guard.rs`, sezione "git's own autostash":
  `Guard::plan_git_autostash` (ciò che il reset scriverebbe, da `in_the_way_of_a_reset`; un
  repository di mezzo fa rifiutare, il resto va in `aside` e nel Cestino) e
  `Guard::plan_a_stash(include_untracked)` (con `-u` `what_the_stash_would_delete` più
  `kept_repositories`, senza `-u` lo stesso insieme del reset; poi `assumed_with_changes`).
  Anteprime `git_autostash_preview` / `stash_preview`, e le esecuzioni dopo *Stash Anyway*
  `git_autostash_asked` / `stash_asked`: rileggono, `check_asked` (rifiuta se qualcosa è cambiato
  dalla domanda), `bin_planned`, e restituiscono ciò che il Cestino ha preso, per il messaggio.
  API pubbliche in `ops/remote.rs` e `ops/stash.rs`.
- **Forma, UI.** `app/git_autostash.rs`: `GitAutostashRun` (il lavoro, ciò che fa e "Nothing was
  …", `Resets::GitAutostash` o `Resets::Stash`), `ask_git_autostash_then`, la domanda
  `PromptModal::GitAutostashConfirm` (*Autostash Would Delete Files*, o *Autostash Can't Run* con
  il pulsante spento quando un repository è di mezzo), `DialogRun::GitAutostash` e
  `DialogRun::GitAutostashAsked`. Passano da lì: il pull (barra, palette, *Pull From*, il *Pull* di
  *Push Rejected* e di *Replace the Remote Branch*), il rebase dell'editor interattivo (anche il
  cherry-pick dell'editor), il drop che rigioca dei commit (non quello che fa `reset --keep`),
  squash e fixup; e gli stash dell'utente dell'albero intero: *Stash* della barra, *Quick stash
  all changes*, *Stash Changes* del grafo, *Stash Changes…* senza *staged only* né file scelti.
- **Processi contati, prima e dopo.**
  - Pull / rebase / drop / squash / fixup con autostash: prima, il solo comando git. Dopo,
    **nessun processo in più** quando la lista a schermo non ha file cancellati né cambiati di tipo
    (il caso di tutti i giorni): niente lettura e niente domanda. Con un file `D` nella lista, la
    lettura è una `lstat` per percorso e per cartella sopra, su un thread, **zero processi git**;
    con un `T` che non è un sottomodulo noto, un `git diff`. Dopo *Stash Anyway*, un `git diff`
    (la rilettura) e un `rev-parse --show-toplevel` (lo spostamento nel Cestino): solo quando
    l'utente ha risposto. Un test core lo controlla (`preview_from_the_list`: 0 processi dalla
    lista, 1 rileggendo, stesso risultato).
  - Stash dell'utente dell'albero intero: prima, `git stash push`. Dopo, **2 processi** prima
    (`git diff` e `git ls-files --others`) con *Include untracked*, **1** (`git diff`) senza; uno in
    più per cartella di mezzo con `-u` (`ls-files --ignored` su quella cartella) e uno con dei file
    *Assume Unchanged* (`hash-object`). Il test `a_stash_that_loses_nothing_asks_nothing` li conta.
- **La misura su Windows** (nodo Windows, build release, Git for Windows, `bench_stash_read`,
  `#[ignore]`; mediana di 9 giri, il primo scartato; 50 file modificati e 20 non tracciati per giro;
  lettura = quella dello stash `-u` dell'albero intero, 2 processi):

  | File tracciati | Lettura | `stash_push` di CtrlGit | `git stash push -u` |
  |---|---|---|---|
  | 5 001 | 147,4 ms | 1,1 s (la lettura aggiunge il 14%) | 969,8 ms (+15%) |
  | 50 001 | 235,0 ms | 2,6 s (+9%) | 2,7 s (+9%) |

  Linux (500 file): lettura 6,4 ms, stash 27 ms. **Decisione**: la regola diceva "al più il 15% circa
  o meno di 50 ms di mediana": siamo al 14–15% sul repository medio e al 9% su quello grande, quindi
  **gli stash dell'utente chiedono anche loro**. La lettura gira su un thread, la finestra non si
  ferma; lo stash parte dopo (il tempo in più si vede come attesa prima dello stash).
- **Da rivedere con Matteo:**
  1. **La lettura del pull viene dalla lista a schermo.** Un file cancellato dopo l'ultima lettura
     della lista (fino all'intervallo di aggiornamento, 5 s di default) non è visto, e il pull parte
     senza domanda come prima. È il prezzo di zero processi in più; la regola del piano ("nessun
     processo in più") l'ha decisa. Voce nella roadmap.
  2. **Lo stash senza *Include untracked*** (solo *Stash Changes…* con la casella tolta) chiede
     anche lui: perde più cose dello stash `-u` (anche i non tracciati di mezzo).
  3. **Gli stash di percorsi e `--staged` restano senza domanda**: provato che non perdono niente.
  4. **Il checkout con autostash resta com'è**: rifiuta con il motivo (`autostash_refusal`) invece
     di chiedere. Non era nel piano ridotto; voce nella roadmap.
  5. **Il rebase dell'editor interattivo**: l'editor si chiude prima della domanda, quindi *Cancel*
     perde il piano modificato (si riapre l'editor). Tenerlo aperto voleva dire spostare tutta
     l'esecuzione dell'editor; voce nella roadmap.
  6. **Il pull della barra dopo *Stash Anyway*** gira come lavoro in coda del repository (come i
     dialoghi), non come l'azione git della barra: il messaggio dice ciò che il Cestino ha preso.
     Senza domanda resta l'azione di prima, identica.
  7. **Un file *Assume Unchanged*** va nel Cestino intero (il file com'è), non solo la modifica.
  8. **Cestino spento**: la domanda dice che i file "would be lost for good" e *Stash Anyway* li
     perde, come git; il pulsante è rosso invece che arancione.
  9. **Una cartella di mezzo va nel Cestino intera**, anche con lo stash `-u`: i non tracciati che
     lo stash avrebbe salvato dentro quella cartella vanno nel Cestino con lei (si riprendono da
     lì), perché il Cestino prende la cartella e non i singoli file.
  10. **Un `T` della lista che non è un sottomodulo noto** (un gitlink incorporato, un link) si
      legge con un `git diff` prima di decidere: un processo, solo in quel caso.
- **Il divieto** (`tests/working_tree_rewrites.rs`): nessuna riga nuova fuori dal guard (lo stash e
  l'autostash restano comandi di `stash.rs` / `remote.rs` / `interactive_rebase.rs`, che il
  divieto non elenca); l'eccezione di *Stash Changes…* resta per lo stash di percorsi e `--staged`.
- **Test.** Core `tests/git_autostash.rs` (12): file ignorato dove il commit ha un file (nel
  Cestino, poi il pull); Cestino spento (*Stash Anyway* perde ciò che la domanda ha nominato);
  repository annidato rifiutato, Cestino o no; non tracciati di mezzo nel Cestino e cartelle vuote
  niente; *Assume Unchanged* tenuto dall'autostash di git, nessuna domanda; niente di perso, nessuna
  domanda; qualcosa cambiato dalla domanda fa rifiutare *Stash Anyway*; un rebase con autostash dopo
  *Stash Anyway*; lo stash `-u` che mette nel Cestino ciò che cancellerebbe; lo stash senza `-u`
  che nomina anche i non tracciati; lo stash che cancellerebbe un repository rifiutato; lo stash
  che non perde niente non chiede (e i processi contati). Il benchmark `bench_stash_read`
  (`#[ignore]`). UI: 3 test unitari della domanda e della lista; e2e `e2e_tests/autostash.rs` (3):
  il pull (domanda, *Cancel* che non tocca niente, *Stash Anyway* nel Cestino e il pull fatto), il
  drop (un repository di mezzo rifiutato con il pulsante spento, poi un ignorato nel Cestino e il
  drop fatto), lo stash della barra (*Assume Unchanged*: domanda, *Cancel*, *Stash Anyway*; poi uno
  stash che non perde niente, senza domanda).
- **Prova nella finestra vera** (07/12/2026, Xvfb `:99`, build debug del worktree,
  `CTRLGIT_CONFIG_DIR` e `XDG_DATA_HOME` nella cartella di lavoro della sessione, un `origin` nudo e
  due cloni usa e getta; *Pull with autostash* acceso, il pulsante della barra su *Pull*): nel
  clone, `x` (file del commit) cancellato e al suo posto la cartella `x/` con `build.log`, ignorato
  da `*.log`; un commit da tirare. Il clic su *Pull* apre *Autostash Would Delete Files*, che nomina
  `x/build.log` e dice che va nel Cestino: **nessun processo git** tra il clic e la domanda (la
  traccia non ha righe nuove). *Stash Anyway*: `git diff --raw … --diff-filter=DTU HEAD` (la
  rilettura), `rev-parse --show-toplevel` (il Cestino), poi `git pull --autostash --prune`; il
  ramo è al commit tirato, `x` di nuovo cancellato (l'autostash l'ha rimesso), `x/build.log` nel
  Cestino (`Trash/files/x/build.log`), la barra di stato dice *Pull completed; 'x/' is in the
  Trash*. Vista lì e corretta: la domanda del pull diceva "(or turn Assume Unchanged off)", che
  vale solo per gli stash dell'utente (l'autostash di git tiene quei file); ora solo per loro.
- **Contro-revisione** (07/12/2026, un agente nuovo con il diff e l'intento, riproducendo con Git
  2.56 e con un piccolo crate di prova che chiama le funzioni del core). Confermati e corretti:
  1. **`rebase.autoStash` / `merge.autoStash` facevano saltare la domanda**: con *Pull with
     autostash* spento il pull partiva senza leggere, ma git fa l'autostash lo stesso se la sua
     configurazione lo dice (provato: `a/x.log` sparito). Ora ogni pull (barra, palette, *Pull
     From*, *Push Rejected*) passa dalla domanda (`GitAutostashRun::pull`): senza file cancellati
     nella lista niente lettura, come prima; con, la lettura sul thread guarda prima la
     configurazione in-process (`ops::pull_autostashes`, gix: nessun processo) e chiede solo se git
     farà l'autostash. La regola, provata a mano con Git 2.56 in una configurazione isolata (12
     combinazioni): il pull che fa merge segue `merge.autoStash`, quello che fa rebase
     `rebase.autoStash`; il *fast-forward only* e il modo di git seguono `rebase.autoStash` solo se
     `branch.<ramo>.rebase` (o, senza, `pull.rebase`) dice rebase, altrimenti `merge.autoStash`
     (anche con `pull.ff = only`). La seconda contro-revisione aveva visto il *fast-forward only*
     seguire `rebase.autoStash`: era il `pull.rebase true` della configurazione globale di questo
     nodo, che il test core ora mette sempre a mano. Test core (13 casi della regola, zero
     processi) ed e2e: `rebase.autoStash` acceso chiede, spento no (e git rifiuta il pull da sé,
     niente perso).
  2. **Un sottomodulo tolto dall'indice** (`git rm --cached sub`: `D sub` in stage, `sub/` non
     tracciata) era rifiutato come repository di mezzo, ma git lo tiene: ora un `D` (o il vecchio
     nome di un `R`) che è un sottomodulo noto o un repository annidato della lista si legge con
     `git diff`, che sa che era un gitlink. Anche un sottomodulo con `ignore = all` (tolto dalla
     lista) che è diventato un file si legge con git (una `stat` per sottomodulo nascosto, al
     clic). Test unitario.
  3. **Uno stash che non salva niente** (solo un file *Assume Unchanged* cambiato, che git non
     vede): chiedeva, e *Stash Anyway* metteva il file nel Cestino prima di uno stash che non
     faceva niente ("No local changes to save"), lasciando il file tracciato sparito dal disco.
     Ora, se la lista non ha niente che lo stash salverebbe, niente domanda e niente Cestino
     (`the_stash_saves_something`). Test e2e e unitario.
  4. **La domanda poteva sostituire un dialogo aperto mentre la lettura girava**: ora passa da
     `offer_modal` (aspetta che si chiuda, e non chiede due volte la stessa cosa). Dalla seconda
     contro-revisione: `offer_modal` riconosce i doppioni dal `Debug`, che per due squash di
     coppie diverse era lo stesso; ogni richiesta ha ora un suo numero (`GitAutostashRun::id`).
  5. **Testi**: il titolo per gli stash dell'utente è *Stash Would Delete Files* / *Stash Can't
     Run*; il pulsante spento non dice più sempre "A Git repository is in the way" (il rifiuto
     può essere del Cestino).
  Lasciati, nella roadmap (*L'autostash che chiede: ciò che la fase 4 ha lasciato*): *Rebase
  onto*, il merge e i fast-forward che seguono `rebase.autoStash` / `merge.autoStash` senza
  domanda (fuori dal piano ridotto, che diceva pull e rebase con autostash); il pull già
  aggiornato che chiede e mette nel Cestino per niente (git non fa l'autostash se non c'è niente
  da tirare, ma CtrlGit lo sa solo dopo il fetch), e i controlli del lavoro (ramo non più
  attivo, operazione in corso, conflitti) che arrivano dopo il Cestino (il messaggio dice cosa ha
  preso); un cambio di scheda durante la lettura che lascia cadere l'azione senza dirlo; i falsi
  positivi bassi (una cancellazione in stage con non tracciati al suo posto, che git rifiuta da
  sé; file in stage dentro la cartella di mezzo, salvati dall'indice dello stash; con `-u` i non
  tracciati della cartella di mezzo, che lo stash salverebbe: la decisione 9); un file
  *Assume Unchanged* diventato cartella, nominato come `a` invece dei suoi file (a Cestino
  spento un file salvato lì dopo la domanda non è visto dalla rilettura).
- **Seconda contro-revisione** (07/12/2026, lo stesso agente sulle correzioni): 2–5 confermate; la
  1 da rifare per il *fast-forward only* e il modo di git, rifatta come detto sopra (la sua tabella
  veniva dalla configurazione globale del nodo, ricontrollata a mano in una isolata).
- **Seconda prova nella finestra, sul codice finale** (07/12/2026, stessa preparazione, repository
  rifatti): stessa domanda, ora senza "(or turn Assume Unchanged off)"; nessun processo git tra il
  clic e la domanda; *Stash Anyway*: `git diff` (rilettura), `rev-parse --show-toplevel` (Cestino),
  poi il pull; ramo al commit tirato, `x/build.log` nel Cestino, *Pull completed; 'x/' is in the
  Trash*.
- **Verify** (07/12/2026, sul codice finale, dopo le due contro-revisioni): `fmt --check` pulito;
  clippy `-D warnings` pulito su Linux e su Windows (`win.sh clippy`); suite Linux 2951 passati,
  0 falliti, 37 ignorati (120 binari); suite Windows (`win.sh test`) 2842 passati, 0 falliti, 38
  ignorati (121 binari); clippy incrociato per `aarch64-apple-darwin` e `x86_64-pc-windows-msvc`
  (toolchain di `~/.cache/ctrlgit-cross`) pulito. Il divieto (`working_tree_rewrites`) e i test
  dei dialoghi e della palette verdi nella suite.

### Fase 5: com'è andata (07/12/2026)

Fase fatta senza Matteo (pieni poteri alla regia), ridotta come deciso in *Rivalutazione delle
fasi 4 e 5*: classi 8 e 9, la 6 controllata, la 5 lasciata.

- **Base.** Worktree a `9e467f44` (il merge della fase 4).
- **Classe 6: sparita con `4875dd2c`.** Prima di toccare il codice, il suo seme
  (`0x5ce97caccce26332`, elementi `2,4`) passava con `CTRLGIT_INVARIANT_KNOWN=fail`, con e senza
  `CTRLGIT_INVARIANT_SPARSE=off`, e una corsa di 2 400 casi (4 semi × 600, `0x5A01`–`0x5A04`, binario
  della base) non l'ha mai vista: `without_assumed_that_go` del minore 10 toglie dai tenuti i file
  *Assume Unchanged* che vanno. Filtro tolto, seme fra i test fissi. La corsa lunga ha però trovato
  una sua variante (sotto, `0x22e5493e832a8a92`), che il filtro della 6 non prendeva e c'era già
  alla base: corretta.
- **Classe 8 (*Nothing was discarded*).** Il restore contava come "qualcosa scartato" appena
  girava un comando. Ora `Guard::restore` lo conta solo se i suoi pathspec raggiungono una modifica
  che il piano ha letto e che non resta (`reaching`, calcolato in `plan_discarding` dai file
  cambiati, scritti, dati esattamente e *Assume Unchanged* con modifiche in stage, tolto ciò che
  `leaves`); per un restore da una revisione che non raggiunge niente, un `git diff --cached` (solo
  in quel caso: un file in stage tornato uguale a `HEAD`, un gitlink in stage a un altro commit)
  dice se l'indice cambia. Una lettura che fallisce conta come cambiamento, come prima. Poi la
  corsa lunga ha trovato la stessa classe per un'altra strada: la lettura delle cartelle che
  contengono un gitlink (`changed_besides_gitlinks`, `index.rs`) contava anche ciò che resta (una
  cartella committata diventata file, tenuta a Cestino spento): ora gira dopo il piano e salta ciò
  che `leaves`. Nessun processo in più nel caso comune: il `diff --cached` gira solo quando un
  restore non raggiunge niente di letto.
- **Classe 9 (domanda 8).** `sort_in_the_way` raccoglie i file di mezzo che vanno da parte e li
  passa a un `git ls-files --others --ignored --exclude-standard` (un processo per blocco, solo a
  Cestino acceso e solo quando c'è un file di mezzo); quelli ignorati vanno in
  `WorkingTreePreview::aside_ignored`, e `note_besides` dice *'out' is an ignored file where git
  puts back a folder, and no list of changes shows it: it goes to the Trash first.* (plurale con
  *are ignored files … they go*). Il generatore ha un invariante nuovo,
  `ignored-in-gits-way-not-said`: un ignorato cambiato che sta dove git rimette una cartella deve
  essere in `aside_ignored`.
- **Variante della 6, trovata dalla corsa lunga** (`0x22e5493e832a8a92`, elementi `4,5,7`, solo
  API): un file *Assume Unchanged* con una modifica in stage, cambiato ancora, dato con la riga e
  con la cartella in un discard verso `HEAD`: il piano lo diceva perso, ma l'esclusione della
  cartella (`:(exclude,literal)`) vinceva sul suo pathspec e il restore lo lasciava com'era. Ora
  `Guard::restore` non esclude un file dato da sé. Il generatore lo ha visto solo perché un
  repository tenuto faceva dire "fatto in parte": manca un invariante "detto perso e rimasto",
  voce nuova nella roadmap.
- **Semi come test fissi** (`the_seeds_of_the_classes_fixed_stay_fixed`, non ignorato, 0,5 s):
  classe 6 `0x5ce97caccce26332` [2,4] e `0x22e5493e832a8a92` [4,5,7]; classe 8 `0x812aaa4377cc131`
  [0,3], `0x45ff9af761f711d6` [1] e `0xf53069fae3594ec6` [1,6]; classe 9 `0xdef67a5356d58fd` [0].
  Ogni seme controlla anche di rappresentare ancora la sua classe (se il generatore cambia, il test
  lo dice) e come finisce l'azione.
- **Numeri del generatore** (`CTRLGIT_INVARIANT_KNOWN=fail`, build debug, processi in parallelo
  sui 6 core del nodo Linux):

  | Corsa | Casi | Tempo | Classe 3 | 4 | 5 | 6 | 8 | 9 | Nuove |
  |---|---|---|---|---|---|---|---|---|---|
  | Base (`9e467f44`), filtri 6/8/9 presenti | 2 400 (4 × 600) | 84 s | 3 | 0 | 1 | 0 | 4 | 13 | — |
  | Dopo le classi 8 e 9 | 6 000 (6 × 1 000) | 184 s | 5 | 0 | 2 | 0 | 0 | 0 | 1 (`0xf530…`, classe 8 per un'altra strada) |
  | Dopo la correzione di `changed_besides_gitlinks` e della contro-revisione | 12 000 (12 × 1 000) | 358 s | 11 | 0 | 2 | 0 | 0 | 0 | 2 (`0x22e5…`, variante della 6; `0xdfa7…`, sotto) |
  | Codice finale | 3 600 (6 × 600) | 97 s | 3 | 0 | 0 | 0 | 0 | 0 | 0 |

  Le due "nuove" dell'ultima corsa lunga c'erano già alla base (provate con il binario della
  base). `0xdfa74a250c4279c1` (elementi `0,1,3,4,5`, `kept-repository-not-said` in *Discard all
  changes*): cinque repository rotti tenuti, il messaggio ne nomina quattro e "and 1 more"; non è di
  questa fase, voce nuova nella roadmap.
- **Lasciato fuori, nella roadmap con il suo "Fatto quando":** la classe 5 (scelta di Matteo), la 3
  (comportamento di git voluto) e la 4; un repository dove c'era un file committato è cancellato
  dai discard (*Alta priorità*: ` T` da file a gitlink, saltato da `worktree_diff`; trovato
  scrivendo i test della classe 8, c'era già alla base, provato rimettendo il codice della base);
  il generatore che non nomina un repository riassunto in "and N more"; il generatore senza
  l'invariante "detto perso e rimasto".
- **Test.** Core (`tests/discard_invariants.rs`): tutto resta → *Nothing was discarded* (due
  strade); una cartella che riprende solo una modifica in stage → *Discarded the other changes*; un
  gitlink in stage a un altro commit ripreso → *Discarded the other changes*, Cestino acceso e
  spento; una cartella con un gitlink il cui solo cambiamento resta → *Nothing was discarded*, per
  le due strade; il file *Assume Unchanged* dato due volte torna a `HEAD`, Cestino acceso e spento.
  `tests/working_tree_preview.rs`: il file ignorato di mezzo nominato come ignorato in quattro
  azioni, ignorato e no. E2e (`e2e_tests/changes.rs`): la domanda del discard nomina il file
  ignorato dove git rimette una cartella, e dopo il discard il file è nel Cestino. Prove di
  mutazione: ogni correzione tolta da sola fa fallire almeno un test nuovo.
- **Contro-revisione** (07/12/2026, un agente nuovo con il solo diff, riproducendo in una copia):
  1. **Confermato e corretto:** un gitlink in stage a un altro commit, che il discard verso `HEAD`
     riprende, faceva dire *Nothing was discarded* (il ripiego `diff --cached` saltava i gitlink e
     usava `--ignore-submodules=all`); ora `=dirty` e nessun filtro. Test nuovo, Cestino acceso e
     spento. Solo API (la lista dell'app passa da `Restore::Worktree`).
  2. **Seconda passata sulle correzioni** (il filtro `leaves` di `changed_besides_gitlinks`, il file
     *Assume Unchanged* dato due volte): nessun difetto. Ha trovato un problema che c'era già alla
     base, identico byte per byte: un file *Assume Unchanged* e *Skip Worktree* dato con la riga e
     con la cartella fa fallire `git restore` dopo aver scritto la cartella (solo API). È la
     classe 4: aggiunto alla sua voce della roadmap.
- **La suite ha preso una regressione mia**: `a_gitlink_restored_or_unstaged_is_something_discarded`
  (`tests/nested_repositories.rs`) è fallito alla prima suite completa: un sottomodulo con la
  cartella cancellata, che il restore della lista rimette, non era in `reaching` (i gitlink ne
  erano tutti fuori), e il discard diceva *Nothing was discarded*. Ora un gitlink scritto conta
  quando la sua cartella non c'è (una `lstat` per gitlink scritto). Il test, che c'era già, la
  copre; generatore rifatto dopo (3 600 casi, 97 s: solo la classe 3, 3 volte).
- **Verify** (07/12/2026, sul codice finale, dopo la contro-revisione): `fmt --check` pulito;
  clippy `-D warnings` pulito su Linux e su Windows (`win.sh clippy`); suite Linux 2959 passati,
  0 falliti, 37 ignorati (120 binari); suite Windows (`win.sh test`) 2850 passati, 0 falliti, 38
  ignorati (121 binari); clippy incrociato per `aarch64-apple-darwin` e `x86_64-pc-windows-msvc`
  (toolchain di `~/.cache/ctrlgit-cross`) pulito.

### Fase 6: com'è andata (07/12/2026)

Fase fatta senza Matteo (pieni poteri alla regia): il difetto lasciato dalla fase 5 e la chiusura.

- **Base.** Worktree a `763e2a2b` (il merge della fase 5).
- **Il difetto: un repository dove c'era un file committato** (`rm f; git clone … f`, oppure
  `git init f` con un commit: `git status` dice ` T f`, `git diff --raw` dice `:100644 160000 … T`;
  vale anche per un eseguibile e un link). `worktree_diff` saltava ogni riga con un `160000`, e il
  repository non era né cancellato né di mezzo per il guard. Provato con Git 2.56: `restore`,
  `reset --hard`, `stash` e `stash -u` cancellano il repository, storia compresa, per scrivere il
  file. Alla base (test esplorativi e binario mutante) lo cancellavano: il discard della riga a
  Cestino acceso, *Discard All Unstaged* e *Discard all changes* dalla lista dell'app, *Hard Reset*,
  l'autostash del checkout, gli stash dell'albero intero; messo in stage, anche il discard della riga
  in stage a Cestino spento, la cui conferma diceva che restava come sottomodulo.
- **La correzione** (`working_tree_guard.rs`, piccola: nessuna regola nuova). In `worktree_diff` una
  riga da `100644`/`100755`/`120000` a `160000` è un file cancellato: la cartella al suo posto è
  allora di mezzo (`in_the_way`), e un repository di mezzo resta ed è nominato
  (`KeptWhy::InTheWayRepository`) oppure fa rifiutare, con le strade che esistevano già. I veri
  sottomoduli (`160000`→`160000`) e il caso opposto (gitlink diventato file) passano come prima.
  Dalla contro-revisione, per la forma in stage: `plan_discarding` a Cestino spento legge anche i
  gitlink dati esattamente quando c'è una base (così la riga in stage rifiuta invece di cancellare),
  un repository che resta perché di mezzo non è detto anche *Submodule*, e *Discard all changes* non
  lo nomina due volte.
- **Test core.** `tests/discard_in_the_way.rs`: dieci strade (la riga verso l'indice e verso `HEAD`,
  *Discard All Unstaged* con le righe di git e con quelle dell'app, la riga `?? f/` dell'app,
  *Discard all changes*, la cartella verso `HEAD` e verso l'indice, *Restore from HEAD*, *Restore
  files from HEAD*) per file, eseguibile e link, Cestino acceso e spento: l'anteprima non dice perso
  e nomina il repository, il repository e la sua storia restano, il Cestino non prende niente, il
  messaggio lo nomina; l'autostash del checkout rifiuta; la forma in stage (riga, cartella,
  *Discard all changes*, Cestino acceso e spento). `tests/hard_reset.rs`: verso `HEAD` e verso un
  commit più vecchio, rifiutato prima. `tests/git_autostash.rs`: il pull (lista e lettura con git)
  e gli stash con e senza non tracciati rifiutano. Le strade che alla base cancellavano sono state
  viste cancellare prima di scrivere la correzione; con la riga della correzione spenta il
  generatore trova il difetto (la corsa del mutante, sotto).
- **Il generatore impara la forma.** `Change::BecameRepository` e `Change::BecameStagedRepository`:
  un elemento che diventa *cartella con un repository* diventa, con un'estrazione a parte
  (`AT_THE_FILE_DRAW`, per elemento: i semi fissi tengono i loro casi), un repository al percorso
  del file nel 50% dei casi, un terzo di questi messo in stage (`git add -f --sparse`).
  `CTRLGIT_INVARIANT_AT_THE_FILE=off` lo spegne. Classe nuova in `KNOWN`,
  `the-apps-list-shows-a-repository-at-a-files-path-as-deleted-and-untracked`: la lista dell'app
  (gix) mostra ` D f` e `?? f/` dove git dice ` T f`; nessuna perdita, voce in roadmap.
- **Numeri del generatore** (`CTRLGIT_INVARIANT_KNOWN=fail`, build debug, processi in parallelo sui
  6 core del nodo Linux):

  | Corsa | Casi | Tempo | Classe 3 | 4 | 5 | Repository al percorso di un file (lista) | Nuove |
  |---|---|---|---|---|---|---|---|
  | Mutante (correzione spenta) | 1 800 (3 × 600) | 67 s | — | — | — | — | il difetto: `repository-changed` e `lost-not-named` in molte azioni |
  | Correzione, forma non in stage | 12 000 (12 × 1 000) | 372 s | 10 | 4 | 3 | 452 | 1, c'era già alla base (sotto) |
  | Codice finale, forma in stage compresa | 12 000 (12 × 1 000) | 381 s | 10 | 2 | 1 | 303 | 1, c'era già alla base (sotto) |

  La "nuova" delle due corse lunghe (`0xe81c2b163a26dcc4` [2,3], `0xf743afaa16111cc4` [0,1],
  `partly-but-nothing-changed` in *Discard All Unstaged*): un sottomodulo con il `.git` rotto fa
  dire "fatto in parte" senza che niente cambi; provata con il binario mutante (la base), voce nuova
  nella roadmap. Una corsa intermedia di 1 800 casi ha trovato `git add` che falliva fuori dal cono
  sparse (il generatore, non l'app): `--sparse`, il seme ora passa.
- **Contro-revisione** (07/12/2026, un agente nuovo con il solo diff, riproducendo in una copia):
  1. **Confermato e corretto:** il repository messo in stage al posto del file, dato con la riga a
     Cestino spento, era cancellato e la conferma diceva che restava come sottomodulo; *Discard all
     changes* lo nominava due volte. Test nuovo
     (`a_staged_repository_at_the_path_of_a_committed_file_is_never_deleted`), che fallisce sul
     codice di prima.
  2. **In roadmap** (*Un repository al percorso di un file: ciò che resta*): in un checkout sparse
     il file fuori dal cono fa rifiutare quando potrebbe tenerlo; *Discard Submodule Changes* dice
     due volte che tiene un repository al posto di un file del sottomodulo.
  3. **Seconda passata sulle correzioni:** nessuna regressione (veri sottomoduli con un commit in
     stage, gitlink appena aggiunti, sottomodulo diventato file, dodici binari di test della copia,
     600 casi del generatore). Una nota minore che c'era già alla base, in roadmap: una cartella
     committata sostituita da un clone messo in stage come gitlink, dove il discard scrive il file
     di `HEAD` dentro il clone e la conferma dice insieme perso e tenuto come sottomodulo.
- **Verify** (07/12/2026, sul codice finale, dopo la contro-revisione): `fmt --check` pulito;
  clippy `-D warnings` pulito su Linux e su Windows (`win.sh clippy`); suite Linux 2964 passati,
  0 falliti, 37 ignorati (120 binari); suite Windows (`win.sh test`) 2855 passati, 0 falliti, 38
  ignorati (121 binari), i test nuovi compresi; il generatore su Windows con i suoi 11 casi di
  default passato (44 s); clippy incrociato per `aarch64-apple-darwin` e `x86_64-pc-windows-msvc`
  pulito.
- **Ciò che resta e dove.** In `docs/ROADMAP.md`: *Residui della ristrutturazione* (la conferma di
  restore e di *Undo Stash Apply*, il `trim` del gitdir in `inproc.rs`, il remote `~utente`,
  `worktree remove --force`), *La lista dell'app mostra un repository al percorso di un file come
  cancellato e non tracciato*, *Un repository al percorso di un file: ciò che resta*, *Generatore:
  "fatto in parte" accanto a un sottomodulo dal `.git` rotto*, *Classi del generatore di invarianti
  non prese dalla fase 4* (le classi 3, 4 e 5), *Dipendenza dalla versione di git del guard*
  (lasciata fuori da questo piano); i punti da provare nella finestra vera con il Cestino di
  Windows nella sezione 2, *Windows: il piano dei residui della ristrutturazione*. La voce di *Alta
  priorità* "Ristrutturazione: le protezioni in un punto solo" è chiusa.
