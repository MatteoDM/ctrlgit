# Piano: ristrutturazione, i residui dei passi 1 e 3

Stato: **approvato per fase il 05/12/2026; fase 1a fatta il 05/12/2026; fase 1b fatta il 05/12/2026** (proposto il 04/12/2026 da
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
- `git-semantics` per ogni azione toccata: prima si scrive cosa fanno git, VS Code, GitKraken, Fork,
  GitHub Desktop; dove CtrlGit fa di più (Cestino, rifiuti), la conferma lo dice.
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
| 1c | **Le azioni ricevono la radice.** Le azioni dei dialoghi prendono la radice come argomento dove oggi leggono `self.repo_root` (`checkout_branch`, `handle_sidebar_action`, `handle_branch_action`…). Se Matteo lo vuole (domanda 6): un dialogo chiuso dal cambio di repository messo da parte per il ritorno. | da fare |
| 2a | **Hard Reset nel guard, core.** Una funzione del guard per `reset --hard`: legge l'insieme provato qui sopra; i file (modifiche, nuovi in stage, `add -N`, *Assume Unchanged*, non tracciati e ignorati di mezzo, i file in conflitto) nel Cestino prima del reset a Cestino acceso; un repository di mezzo, sano o rotto, fa rifiutare il reset (il Cestino non prende repository); *Skip Worktree* rifiutato prima, con il perché; `submodule.recurse` spento per il reset. `ops::reset` rifiuta `"hard"`; il divieto vede `reset --hard`. Test core e un'azione nuova nel generatore. | da fare |
| 2b | **Hard Reset nel guard, UI.** La conferma dei due ingressi si apre con il testo e si completa con la lettura su un thread (ciò che va, ciò che va nel Cestino, ciò che fa rifiutare); il pulsante si accende quando arriva; con `confirm_hard_reset` spento, la rilettura prima del primo comando (`check_asked`) e il rifiuto senza domanda; il testo dice che *Undo* rimette i commit ma non le modifiche; l'errore passa da `failed()`. e2e della conferma. | da fare |
| 3 | **I lati di un conflitto.** *Use Ours*, *Use Theirs*, *Use Base* e il lato che cancella: il file com'è va nel Cestino (a Cestino acceso) quando differisce dal lato scelto, senza domanda, e il messaggio lo dice; nessun confronto con i marcatori (le etichette, `merge.conflictStyle`, rerere, `-X`, i filtri li rendono inaffidabili). Se Matteo lo vuole (domanda 2): anche *Restart Conflict Resolution*. `submodule update` nel modulo del guard e visto dal divieto. | da fare |
| 4 | **Gli stash e gli autostash che chiedono.** L'insieme di `autostash_refusal` generalizzato ai percorsi (`stash push -u -- <paths>`); quando qualcosa andrebbe perso, una domanda che lo nomina, con *Stash Anyway* e *Cancel*, per *Stash Changes…*, gli stash rapidi (domanda 3: dove), il pull e il rebase con autostash; altrimenti nessuna domanda in più. | da fare |
| 5 | **Le classi 5, 6, 8 del generatore.** Tolte da `KNOWN` una alla volta, con il loro seme come test fisso (tocca `working_tree_guard.rs` e `nested.rs`); il generatore gira con `CTRLGIT_INVARIANT_CASES` alto prima del commit, numeri qui. | da fare |
| 6 | **Chiusura.** Generatore con molti casi, suite completa, la voce di *Alta priorità* della roadmap chiusa o ridotta a ciò che resta, i punti da provare su Windows nella sezione 2 della roadmap. | da fare |

## Fuori dal piano, e perché

- **Le chiavi che eseguono, annullate a ogni comando, e `--end-of-options`** (roadmap, *Bassa
  priorità*, "Fiducia oltre il controllo all'apertura"), e le letture gix dentro un annidato con un
  `.git` rotto: nessun concorrente lo fa e le CVE note riguardano l'apertura, già controllata.
- **Classi 3 e 9 del generatore**: fanno ciò che fa git; servono le decisioni di Matteo (domande 7
  e 8), non codice.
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

1. **Hard Reset**: i file che butta nel Cestino (a Cestino acceso), un repository di mezzo che fa
   rifiutare il reset, i file in conflitto nel Cestino e non rifiutati (l'Hard Reset è la via
   d'uscita solita da un merge), `submodule.recurse` spento per il reset, e con la conferma spenta
   il rifiuto senza domanda. GitKraken e Fork fanno un `reset --hard` con una conferma; GitHub
   Desktop non ce l'ha. Proposta: sì a tutto.
2. **Use Ours / Theirs / Base su un file che differisce dal lato scelto**: nel Cestino senza domanda,
   o una domanda? (VS Code, *Accept Current/Incoming*, cambia il buffer dell'editor, che Ctrl+Z e la
   Local History riportano indietro; GitKraken e Fork scrivono sopra.) E *Restart Conflict
   Resolution*, che chiede già: anche nel Cestino? Proposta: Cestino, senza domanda, per tutti e
   quattro.
3. **Stash rapidi**: senza dialogo, la domanda appare prima di partire (una lettura del guard prima
   dello stash), o lo stash parte e si ferma come l'autostash, dicendo perché? Proposta: la lettura
   prima, la domanda solo se qualcosa andrebbe perso.
4. ***Stash Anyway***: va contro la regola "CtrlGit non cancella repository" dell'autostash. La tua
   decisione del 30/11 ("chiedere") dice di sì; confermi? In alternativa i file *Assume Unchanged*
   nel Cestino prima, e i repository sempre rifiutati.
5. **Pull e rebase con autostash** nella fase 4, come dice la decisione del 30/11?
6. **Un dialogo chiuso dal cambio di repository** rimesso da parte e ridato al ritorno (fase 1c), o
   resta che si chiude e la barra di stato lo nomina?
7. **Classe 3**: il checkout (anche dopo l'autostash) che scrive sopra un file ignorato dove il ramo
   ha un file: resta come git, o va nel Cestino prima?
8. **Classe 9**: un file ignorato dove git rimette una cartella va nel Cestino senza riga: aggiungere
   la riga nella conferma, o resta?

## Decisioni prese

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
- **Punto aperto, non corretto: le righe scelte nella sidebar.** Le righe scelte con Ctrl+clic o
  Maiusc+clic (`sidebar_state.picks`: rami, tag, stash, rami remoti) non si azzerano al cambio
  di repository: restano scelte nell'altro quelle con lo stesso nome (`main`, `stash@{0}`), e il
  tasto Canc vi propone *Delete Branches*/*Drop Stashes*, passando da `request_destructive`. Non è una
  finestra e una correzione cambierebbe un comportamento visibile: domanda a Matteo se
  azzerarle al cambio o tenerle per repository come la selezione del grafo (`RepoView`).
