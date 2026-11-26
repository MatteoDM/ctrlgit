# Roadmap: cosa resta da fare

L'unico posto per le voci aperte di CtrlGit. Quello che è fatto sta nel `CHANGELOG.md`; le
revisioni e i piani chiusi, con il dettaglio di ogni correzione, sono in
[`docs/reviews/`](reviews/README.md).

Come si tiene: una voce fatta si toglie da qui e va nel `CHANGELOG.md`; una voce nuova entra
nella sezione giusta, in ordine di utilità. Aggiornata al 2026-11-26 (le verifiche della review
2026-11-16 mai fatte, rimaste solo nella sua sezione 13; i punti rimasti aperti della review
2026-11-18, con la sua fase 13; i punti aperti della contro-revisione dei sottomoduli del 24/11;
la chiusura della review 2026-11-25, fase 12 del suo piano: i punti aperti delle fasi 1–10, la sua
sezione 11, le voci della sua sezione 4 ancora aperte e la passata Windows mai fatta).

Review chiusa il 26/11/2026: [`reviews/CODE_REVIEW_2026-11-25.md`](reviews/CODE_REVIEW_2026-11-25.md),
fasi 1–10 del piano fatte, la fase 11 (Windows) è la voce della sezione 2 qui sotto. Le voci che la
citano danno il punto (C1, M25, D14…) o la fase; i test che falliscono ancora per una voce aperta
sono in [`reviews/CODE_REVIEW_2026-11-25_tests/`](reviews/CODE_REVIEW_2026-11-25_tests/README.md).

Piano chiuso il 21/11/2026: sedici voci piccole delle sezioni 1 e 4 (più i testi con spazi in mezzo) in
[`reviews/PIANO_CORREZIONI_PICCOLE_2026-11-18.md`](reviews/PIANO_CORREZIONI_PICCOLE_2026-11-18.md). Restano qui
il test instabile `inproc_setting` (punto 14, causa non trovata) e un test del punto 13 non riprodotto.

## 1. Funzionalità

**Come è stato fatto l'elenco** (2026-11-14, su v0.21.0): l'inventario di ciò che CtrlGit ha
(i circa 100 comandi della palette, le circa 210 funzioni pubbliche di `ctrlgit-core::ops`, le voci dei menu
di commit, file, branch e sidebar, le impostazioni di `AppConfig`) è stato confrontato con circa
110 funzioni di GitKraken, Fork, Sublime Merge, Tower, SmartGit, GitHub Desktop, VS Code con
GitLens e lazygit. Ogni voce qui sotto è stata cercata nel codice e nel `CHANGELOG.md` e non c'è.
Tra parentesi, i client che ce l'hanno.

### Alta priorità

Le tre voci di questa sezione (Bitbucket nelle PR e nella CI, creare la PR nell'app, status in
process sui repository enormi) sono fatte con il piano
[`reviews/PIANO_BITBUCKET_PR_REPO_ENORMI.md`](reviews/PIANO_BITBUCKET_PR_REPO_ENORMI.md) e stanno
nel `CHANGELOG.md`. Quello che il piano ha lasciato aperto è qui sotto e nella sezione 2.

Piano chiuso il 17/11/2026: 22 punti di interfaccia segnalati da Matteo (sidebar Repositories, edit mode, switch,
strumenti esterni, PR e AI configurabili, posizione e selezione del grafo, copia in Compare, anteprima Markdown con
Mermaid, icone dei file), tutti fatti in sette fasi, in
[`reviews/PIANO_UI_2026-11-17.md`](reviews/PIANO_UI_2026-11-17.md). Quello che ha lasciato aperto:
- [ ] **Prova dal vivo su Windows e macOS** delle sette fasi: lì sono passati solo clippy e i test di Linux (scala
  dello schermo 125%/150% per l'edit mode e le icone; antivirus per il rilevamento degli strumenti esterni).
- [ ] **Un test instabile sotto carico**, che da solo passa: `e2e_a_branch_tracking_the_main_line_is_published_under_its_own_name`
  (fase 2). Non riprodotto nella fase 3 del piano delle correzioni piccole (48 su 48 sotto
  carico, 21/11/2026): la causa probabile, il `gh` vero che scriveva nella cartella del test
  dopo la fine, è corretta da B20 della review 2026-11-18 (fase 11), come per
  `e2e_ci_statuses_survive_a_first_visit_to_another_repository`.
- [ ] **Anteprima Markdown**: un file di diversi MB compare dopo circa 430 ms (5 MB, letto in background): mostrare
  subito l'inizio e colorare i blocchi di codice solo quando entrano in vista; `Ctrl+A` nell'anteprima; la voce in
  Compare; le immagini remote a richiesta (oggi mai scaricate). Solo se servono davvero.
- [ ] **Mermaid**: i tipi oltre i 10 inclusi (mindmap, C4, sankey…) restano codice; merman pesa circa 25 MB nel
  binario release.
- [ ] **Icone dei file**: il salto a un file in Compare è passato da 4,2–4,6 a 4,7 ms nel benchmark, forse rumore:
  da rimisurare.

### Media priorità

Force push dopo una riscrittura (24/11/2026): fatte la prima fase (dialogo *Replace the Remote
Branch*, *Push Rejected* con i commit e gli autori, Force Push nella palette e nel menu
*Repository*; i 16 scenari validati da Matteo sono nell'artifact "Force push in CtrlGit") e la
seconda (bottone *Force Push ↑N* della toolbar, *Integrate and Replace*, *Commit and Push* dopo
l'amend di un commit pushato, il limite dei commit "mai avuti"). Il merge dell'utente annullato con
un reset resta in *Push Rejected*: la contro-revisione ha mostrato che "i suoi commit sono ancora
su un altro ramo remoto" non basta (un `git pull` con merge mette nello stesso posto i commit
pushati su questo stesso ramo; il ramo remoto può essere stato cancellato sul server). Resta:
- [ ] Provare la seconda fase su Windows (nella finestra vera su Linux è provata il 24/11/2026:
  Force Push ↑1, Integrate and Replace con e senza conflitto, amend con Commit and Push); il
  bottone della toolbar non segue un `pushRemote` diverso dall'upstream (fork) né un refspec di
  push: lì resta *Push* e il rifiuto si spiega come prima (review 2026-11-25, sezione 4: ancora
  così, per scelta e senza rischio; la conferma di *Force Push…* nel fork è corretta a parte, M3).

Finestre strette e font grandi (24/11/2026): i dialoghi con nomi lunghi, i colori del tema e tutte
le pagine delle Impostazioni stanno nella finestra minima (800 px, zoom 100%) a ogni dimensione del
font, con i test `e2e_wide_dialogs_keep_their_title_bar_over_their_content`,
`e2e_custom_theme_hex_fields_show_their_whole_value` e
`e2e_every_settings_page_fits_the_narrowest_window`. Resta, trovato dalle contro-revisioni:
- [ ] **Finestra minima con lo zoom sopra il 100%**: a 120% (606 punti) e font 22 la card
  dell'account GitHub in *Cloud & Forge Integrations* esce a destra; a 150% (485 punti) accanto
  alle categorie restano circa 220 punti e quasi ogni pagina esce. Servirebbe stringere o
  nascondere la colonna delle categorie sotto una certa larghezza.
- [ ] **Barra del titolo e barra di stato strette**: a 727 punti e font 22 il menu *Repository*
  è tagliato; a 606 punti lo "100%" dello zoom nella barra di stato.
- [ ] **Sovrapposizioni con le icone**: il controllo dei test confronta solo testo con testo; la
  versione nel piede delle Impostazioni coperta dal bottone della cartella e il nome di una scheda
  tema sotto i pallini sono stati visti solo negli screenshot.

Repository enormi (dal piano Bitbucket, PR e repository enormi):
- [x] **Client fsmonitor in process**: chiuso il 21/11/2026. La fase 5 della revisione vista git
  (`REVISIONE_VISTA_GIT_2026-11-20.md` sezione 6.3) ha misurato su Windows che il monitor non
  accelera `git status` (lo fa `core.fscache`): parlare con il suo daemon non servirebbe. Quello
  che rallenta il refresh è la lettura in-process: il seguito è la voce qui sotto.
- [ ] **Lettura in-process dello stato due volte più lenta di `git status` su Windows**
  (`REVISIONE_VISTA_GIT_2026-11-20.md` sezione 6.3, punto 4; review 2026-11-25, D14): sul PC di
  sviluppo, con Defender, 188 contro 94 ms su 100 000 file e 695 contro 313 ms su 600 000 (su
  Linux pari), perché gix fa uno `stat` per file e `git status` legge le cartelle in blocco con
  `core.fscache`. La scelta — far cronometrare a `status_choice` i due lettori anche senza sparse
  index sui repository grandi, sempre con il monitor spento — era rimandata alla fase 7 di quella
  revisione (passata sul PC aziendale), chiusa il 21/11/2026 senza passata: non ha più un posto
  dove essere presa. Da decidere con la tabella di 6.3 misurata sul PC aziendale (lo stesso
  binario di prova, da ricreare come dice la fase 7).
- [ ] **Storia molto lunga** (piano [`reviews/PIANO_CARICAMENTO_STORIA.md`](reviews/PIANO_CARICAMENTO_STORIA.md)):
  il caricamento fino in fondo al kernel è passato da 261 s a 54 s (nel `CHANGELOG.md`). Restano: provare il
  walker di gix per un ordine nativo «figli prima dei genitori» (apertura sul kernel con e senza commit-graph
  sotto circa mezzo secondo), cercare chi lancia i `git log --no-walk %G?` (516 in una corsa di 700 000 righe) e
  il percorso con git, dove ogni pagina è `git log --skip=N` (566 ms a N = 1 000 000).

Pull request e CI (dallo stesso piano):
- [ ] PR da un fork su Azure DevOps (serve `forkSource` con l'id del repository); oggi rimanda a
  *Open on Web*. Template di Azure per branch con `/` nel nome (`release/1.0`).
- [ ] Fork della testa su un altro host o servizio come `head_repo`; scelta esplicita del remoto
  di destinazione nella finestra *Create Pull Request*.
- [ ] Gli scope di un token GitHub classico detti prima dell'invio (header `X-OAuth-Scopes`, che
  `curl_request` non restituisce: `%header{}` di curl 7.84+).
- [ ] Un remoto Bitbucket Data Center via SSH senza account: l'API si cerca su `https://host`
  senza porta né path, che dall'URL SSH non si sanno.
- [ ] Aprire la build esterna (Jenkins, Bamboo) dal segno della CI invece della pagina del commit:
  scelta da fare per tutti i servizi insieme.

Rimasti dalla fase 4 del piano dopo la review del 25/11 (Discard con un repository più in
profondità; contro-revisione del 26/11/2026):
- [ ] ***Discard Submodule Changes* con un repository annidato nel sottomodulo**
  (`ops/submodule.rs`, `discard_submodule_changes`): `discard_changes_in` ora restituisce i
  repository che `git clean -fd` ha lasciato, ma il discard del sottomodulo li ignora e dice
  fatto (la riga `?? tools/vendor/` dell'anteprima arriva al `clean` senza il rifiuto di
  `refuse_nested_repositories`). Non fatto lì perché `ops/submodule.rs` è della fase 5.
- [ ] **Un repository annidato rotto si perde con il discard** (prima della fase 4, provato con
  git): una cartella con un `.git` senza `HEAD` non è un repository per git, e `git clean -fd`
  la cancella con tutti i suoi oggetti; con il Cestino acceso vi finiscono solo i file fuori da
  `.git`. `holds_a_repository` vede già il `.git`: rifiutare, o mettere nel Cestino la cartella
  intera.
- [ ] **Un messaggio di discard preso per uno stop sui conflitti** (`app/conflicts.rs`,
  `conflict_stop_message`): un errore il cui testo contiene "conflict" (il nome di un repository
  o di un file, `conflict-dir/`) mentre ci sono file in conflitto diventa "Stopped on N
  conflicted files"; vale per ogni errore di discard, non solo per questa fase.

Sottomoduli e repository annidati (contro-revisione del 24/11/2026 sui commit `cd270d5`..`9208f8b`,
passata Windows; plausibili, non riprodotti; il discard con `submodule.recurse` e *Sync URL* sono
corretti in `e0bbb40`):
- [ ] **Il controllo dei sottomoduli prima del push legge `.gitmodules` dalla working tree**
  (`ops/submodule_push.rs`, `unpushed_at`, a ogni livello): git lo legge dal commit spinto
  (`submodule_from_path`). Un branch spinto che non è quello estratto (*Push To…* di un altro
  branch, un branch trascinato) e che aggiunge o sposta un sottomodulo lo fa sfuggire al
  controllo. Già così prima della fase 3 del piano dopo la review 2026-11-25 (trovato dalla sua
  contro-revisione); ora vale anche ai livelli sotto.
- [ ] ***Stage all* con molti repository annidati oltre la riga di comando di Windows**
  (`ops/index.rs`, `stage_all_keeping`; anche `stage_files_keeping`, dove le esclusioni non sono
  contate da `command_line_batches`): un `:(exclude,literal)…` per ogni submodulo nascosto e
  repository lasciato fuori, senza lotti. Con circa 600 repository (o percorsi lunghi) si superano
  i 32 767 caratteri, CreateProcess fallisce e *Stage all* fallisce. Stesso rischio nei ripieghi
  con git del controllo prima del push (`pushed_gitlinks_cli`, oltre i 20 000 commit) e nel
  `ls-files` di `parse::declared_submodules`: lì il push partirebbe senza controllo.
  Correzione proposta: `--pathspec-from-file -` quando le esclusioni sono tante. Review 2026-11-25
  (sezione 4, M25): i discard che rimettono molti sottomoduli ora vanno a lotti (fase 3), *Stage
  all* e le esclusioni no; `pushed_gitlinks_cli` scatta anche in un clone shallow del padre, e un
  suo errore fa partire il push senza controllo (Dedotto su Windows). Da provare con W3 (sezione 2).
- [ ] **Scansioni O(modifiche × submoduli) a ogni refresh** (`repo.rs`:
  `list_work_inside_submodules`, `hide_ignored_submodules`, il filtro di `working_digest`): ogni
  submodulo con lavoro dentro scorre tutte le voci della lista, e `hidden.contains` è lineare. Con
  300 submoduli e 200 000 modifiche sono circa 60 milioni di confronti per tick. Da misurare;
  correzione proposta: un `HashSet<&str>` dei percorsi. Review 2026-11-25 (sezione 4): ancora
  aperta e non misurata; si aggiunge `submodule_digest`, che scorre tutte le modifiche per ogni
  submodulo.
- [ ] **Un repository embedded a un altro commit non compare tra le modifiche** (review
  2026-11-25, trovato dalla fase 8; c'era già a `4e23338`; gravità medio-bassa; lasciato per la
  chiusura da Matteo il 26/11). Un gitlink senza `.gitmodules` (`git add <cartella>`, o *Stage as
  Embedded Repository*) con l'HEAD del repository dentro a un altro commit: `git status
  --porcelain` dice ` M emb` (anche `-dirty` con lavoro dentro), la lista *Unstaged* non lo
  mostra; in stage compare. Visto durante la fase 8 in un e2e (`working.unstaged` con solo
  `dir/b.txt`) non tenuto nella suite: il test rosso va scritto con la correzione. *Stage all* (`git add -A`, `stage_all_keeping`) probabilmente lo mette in stage
  senza che sia mai stato mostrato (Dedotto): stessa classe dei sottomoduli con `ignore = all`, che
  *Stage all* tiene fuori. Causa probabile, non verificata: lo stato in process
  (`git/inproc_state.rs`, `repo.rs`) vede i gitlink solo dai sottomoduli di `.gitmodules`. La
  correzione: test core ed e2e (`e2e_tests/changes.rs`) rossi prima e verdi dopo; la lista come
  `git status` (` M`, diff `Subproject commit A → B`, `-dirty`); nessun costo al refresh senza
  gitlink (numeri prima e dopo); *Stage*, *Discard* e *Discard all* su quella riga come git. Il
  diff in stage è già senza hunk né vista file (fase 8, `ops::is_gitlink_diff`,
  `e2e_an_embedded_repositorys_diff_has_no_hunk_buttons_nor_file_view`).
- [ ] **Punti aperti dei sottomoduli della review 2026-11-25** (fasi 1, 3 e 8): un sottomodulo con
  `]` nel nome (`lib[1]`) cancellato lascia la sua sezione in `.gitmodules` e le chiavi in
  `.git/config` (`git config --remove-section` fallisce con `]`: chiave per chiave con
  `--unset-all`); la sezione `submodule.<nome>` di un sottomodulo mai clonato non si ripulisce più
  senza clone; `submodule.<nome>.gitdir` (git ≥ 2.52) non è seguito (il clone resta e il dialogo
  dice "no clone"); un annidato aggiunto all'indice del sottomodulo resta come repository non
  tracciato dopo il discard; *Discard* sulla riga di un sottomodulo spostato (B20) apre *Discard
  Submodule Changes…* per le modifiche tracciate e un'operazione in corso, non per i commit su
  nessun branch né per un sottomodulo `ignore=dirty` (lì la domanda, poi il messaggio che non lo
  rimette, come prima); il menu di un annidato senza commit o non fidato è grigio solo dopo la
  lettura del suo pannello (il clic destro la avvia).

Sicurezza e flusso:
- [ ] **Il menu di un conflitto e la palette offrono *Open in <tool>* anche per un link in
  conflitto** (Basso; contro-revisione della fase 1 del piano dopo la review 2026-11-25): il
  pulsante dell'editor dei conflitti è spento con il motivo, ma il menu del file e *Git: Open
  Conflict in External Merge Tool* lo dicono solo dopo il clic (nella barra di stato, senza aprire
  lo strumento). Serve sapere che il conflitto è di link senza leggere il disco: i modi delle righe
  `u` di `git status --porcelain=v2` in `FileChange` (file della fase 2, per questo non fatto lì).
- [ ] **Marcatori di conflitto non visti in casi limite** (Basso; stessa contro-revisione):
  *Mark Resolved* salta i file binari e oltre 1023 MiB guardando il file della working tree, git
  guarda i blob: con `working-tree-encoding=UTF-16` (marcatori con NUL, già così prima) o un file
  sotto il limite che con `core.autocrlf` lo supera su disco, un file con marcatori si aggiunge
  senza avviso.
- [ ] **`contained` su Windows: un link assoluto dentro il repository scritto con altre maiuscole,
  un nome 8.3 o un'unità `subst` è rifiutato come "fuori"** (Basso; stessa contro-revisione):
  `strip_prefix` confronta maiuscole e minuscole; ora tocca anche l'editor, la vista file e il diff
  delle immagini. Da provare nella passata Windows insieme al link verso una condivisione UNC.
- [ ] **Una sola finestra**: `ctrlgit <cartella>` (e *Open in CtrlGit* di Esplora risorse) con
  CtrlGit già aperto apre una seconda finestra, che riprende le schede dalle stesse impostazioni;
  Fork e GitKraken aprono la cartella in una scheda della finestra aperta (serve un canale tra i
  processi: named pipe o socket).

### Bassa priorità

- [ ] *Move Submodule* (`ops/submodule.rs`, `move_submodule`) crea le cartelle sopra il nuovo
  percorso prima di `git mv`; se git rifiuta, restano vuote nella cartella di lavoro (code review
  2026-11-21, punto 8). Correzione proposta: ricordare le cartelle create e toglierle (solo se
  vuote) quando `git mv` fallisce. Review 2026-11-25 (sezione 4): ancora aperta, il
  `create_dir_all` prima di `git mv` è invariato.
- [ ] *Create Pull Request* aperta mentre si spengono le pull request (trovato il 21/11/2026 con
  la correzione delle PR spente): la finestra resta aperta e può ancora creare una PR, mentre il
  dialogo *Pull Requests* ora si chiude. Decidere se chiuderla anche lei o lasciarla, visto che è
  un'azione chiesta dall'utente. Review 2026-11-25 (sezione 4): riprodotta, *Create* invia ancora
  (`flows_shell_create_pull_request_window_closes_when_pull_requests_are_turned_off`, in
  `reviews/CODE_REVIEW_2026-11-25_tests/e2e/flows_shell.rs`).
- [ ] Punti minori della contro-revisione del 24/11/2026 (sottomoduli), ricontrollati dalla review
  2026-11-25 (sezione 4): `read_submodules` rilegge il `.git` e la `config` di ogni submodulo
  inizializzato e fa un `stat` di `.gitmodules` per ciascuno, ma solo quando cambia il digest dei
  sottomoduli: una cache per data e dimensione del file; `collect_uncommitted`
  (`ops/submodule.rs`) conta tra i non tracciati un repository non tracciato dentro il submodulo,
  che `git clean -fd` lascia (il submodulo annidato cancellato detto "at another commit" è corretto,
  B16, fase 3); `with_nested_work` ignora lo `status.showUntrackedFiles=no` del submodulo stesso,
  quindi può dire "untracked content" dove git non dice nulla (riprodotto:
  `a_submodule_hiding_untracked_files_hides_them_in_its_nested_submodules_too`, in
  `reviews/CODE_REVIEW_2026-11-25_tests/core/flows_submod.rs`).
- [ ] Punti aperti di stash, autostash e hook della review 2026-11-25 (fasi 1, 4, 5 e 6): *Undo
  Stash Apply* lascia tenuto e in stage (`AD`, e lo nomina) un file aggiunto dallo stash e
  cancellato dopo l'apply, e lascia una cartella vuota lasciata dallo stash; il Cestino che rifiuta
  dice "Restore stopped…"; `autostash_id` prende uno stash più vecchio con lo stesso messaggio se
  quello giusto è stato tolto a mano, e in *Finish Checking Out* due note possono nominare due
  stash con lo stesso nome; un rifiuto di `pre-rebase` arrivato mentre è mostrata un'altra scheda
  resta solo nella barra di stato (nessuna nota al ritorno); un `hook.<nome>.event` locale che
  attiva un `hook.<nome>.command` della config globale dell'utente non è contato dalla domanda di
  fiducia (il comando è dell'utente).
- [ ] Menu dei rami (review 2026-11-25, fase 7, B22): le voci ora sono troncate con "…" invece
  che andare a capo, anche le note. (Esc durante la lettura di un file di un commit, `Alt+←` nelle
  Impostazioni di un sottomodulo e il suggerimento "D / Delete Drop" dell'editor del rebase,
  nella stessa voce alla chiusura, corretti il 26/11/2026.)
- [ ] Corsivo nell'anteprima Markdown (passata Windows del 24/11/2026): l'inclinazione sintetica di
  egui fa sembrare la parola in corsivo attaccata alla successiva ("*throwaway* repo"). Servirebbe
  un font corsivo vero.
- [ ] File scritti dentro un sottomodulo da un `submodule update` annullato (fase 6, caso 46): la
  lista del repository non li vede (`--ignore-submodules=dirty`), quindi il messaggio resta
  "cancelled"; li segnala solo l'icona del sottomodulo al refresh dopo.
- [ ] Layout a scala 150% (review 2026-11-16, W2): con lo zoom dell'app al 150% e la finestra
  larga 800 px i pannelli si sovrappongono (inspector tagliato sui due lati) e in *Settings* il
  testo a destra è tagliato. Provato solo con lo zoom dell'app, non con la scala di Windows.
- [ ] `// WIP` della riga delle modifiche nel grafo (trovato il 21/11/2026 provando le schede che
  non entrano): a 1100 px con lo zoom al 150% è tagliato al bordo invece di finire con "…".
- [ ] Percorsi con `/` e `\` mescolati in `open_repo_tabs` (trovato lo stesso giorno, con una config
  scritta a mano): scegliere la scheda ne apre una seconda per lo stesso repository. L'app non
  scrive mai percorsi così; confrontarli normalizzati costerebbe poco.
- [ ] *Conflict Preview* sotto la dimensione minima (review 2026-11-16, W21): a 400×300
  (ottenibile solo con `MoveWindow`) esce in alto e in basso, pulsanti compresi.
- [ ] Rami impilati detti prima del rebase (review 2026-11-16, B20): oggi la barra di stato
  nomina i rami spostati da `--update-refs` dopo il rebase. Dirlo prima chiede di leggere i rami
  sui commit da riapplicare (un processo git in più a ogni rebase), sul thread del rebase.
- [ ] Anteprima Markdown (review 2026-11-18, fase 9): la barra orizzontale di una tabella larga è
  sotto la sua ultima riga, e in una tabella più alta della vista si scorre di lato solo con
  `Shift` e la rotella o un trackpad; `Space` / `Shift+Space` e `←` / `→` per una tabella larga
  non ci sono (non chiesti).
- [ ] Prestazioni (review 2026-11-18, sezione 9): una riga di tabella larga dell'anteprima
  impagina tutte le sue celle al primo frame in cui entra in vista (salto a un titolo 2,1 ms di
  mediana su 60 tabelle da 24 colonne, contro 0,7): impaginare solo le colonne vicine alla vista.
  L'editor dei conflitti resta 0,15–0,2 ms sopra `a5881d7`, metà non attribuita; l'`interact` delle
  diff incorporate in Compare costa 0,03–0,05 ms a frame (da guardare solo se Compare cresce).
  Review 2026-11-25 (M29, fase 7): il frame vuoto costa ancora 3–4 µs più di `9cf1b61`, quasi
  tutti dello zoom nella barra di stato (+7,5 µs, spostato lì da `0911f61`); toglierlo sarebbe un
  cambiamento visibile, non fatto.
- [ ] Dopo un `MoveWindow` con un'altezza enorme (1,6 milioni di px, per errore in una prova) la
  finestra non disegna più, anche ridimensionata, e il processo risponde (review 2026-11-18, fase
  12). Nessun panic: il limite della superficie di A10 regge. Non riprodotto con dimensioni
  realistiche.
- [ ] Scorciatoie personalizzabili: oggi *Settings → Shortcuts* è solo un promemoria.
- [ ] Dividere un commit in più commit (GitKraken, lazygit): oggi solo a mano, con *Edit*
  nell'editor del rebase.
- [ ] Controllo ortografico del messaggio di commit.
- [ ] Interfaccia in altre lingue (italiano per primo); tema ad alto contrasto.
- [ ] Pageant su Windows; app OAuth di CtrlGit con device flow per GitHub e GitLab (rimandati
  per scelta: oggi l'accesso dal browser passa da Git Credential Manager).
- [ ] **AI, da ripensare per ultima** (decisione di Matteo, 15/11/2026): spiegare un commit e
  scrivere la descrizione di una PR, ma prima rivedere tutto l'AI di CtrlGit insieme: se i limiti
  di contesto (quanto diff si manda) hanno ancora senso con i modelli di oggi; il controllo dei
  segreti prima dell'invio, che è fondamentale; e la finestra dei conflitti risolti dall'AI, oggi
  poco bella da usare. Nessuna funzione AI nuova finché non è deciso. Gli interruttori (AI accesa o
  spenta, per funzione) e l'avviso prima di ogni invio sono nel piano UI del 17/11/2026, punto 15:
  sono solo il controllo, la revisione resta qui.

Esclusi per scelta (15/11/2026, Matteo): **comandi personalizzati** (i task di VS Code
vorrebbero l'ambiente di VS Code, un'altra dipendenza esterna per poco guadagno); **più
repository insieme** (poco utile, e una vista sempre aggiornata vorrebbe fetch continui e
pesanti); **`git notes` e `git subtree`**. Prima ancora: git-flow, discussione e review delle PR dentro l'app, project management
(Jira, Kanban), funzioni cloud a pagamento (cloud patches, team view di GitKraken).

## 2. Verifiche dal vivo

Quello che i test automatici non vedono e che non si è potuto provare: servono account, token o
sistemi che mancavano. I passi dettagliati sono in
[`reviews/VERIFICHE_MANUALI.md`](reviews/VERIFICHE_MANUALI.md).

- [ ] **Windows: *Discard* con il Cestino su migliaia di file** (piano
  [`reviews/PIANO_CARICAMENTO_STORIA.md`](reviews/PIANO_CARICAMENTO_STORIA.md), sezione 5): *Discard all*
  con *Move discarded files to the Recycle Bin* su un clone con 1 000, 5 000 e 20 000 file modificati; il
  tempo, se il Cestino rifiuta per capienza e con quale messaggio. Su Linux la parte di git e dell'elenco dei
  file è lineare (20 000 file in 2,9 s); il Cestino di Windows (una `IFileOperation`, una voce per file) non
  è mai stato misurato.
- [ ] **Test Connection con un token valido** su GitHub, GitLab e Azure DevOps (soprattutto
  Azure: `_apis/connectionData` senza versione), anche su un Azure DevOps Server.
- [ ] **PR e MR di progetti privati** su GitLab e Azure DevOps: elenco, filtri, checkout.
- [ ] **CLI `glab` e `az`** autenticati: stesso elenco e stesso checkout delle API REST.
- [ ] **Servizi mai provati con un account reale**: Bitbucket.org, Bitbucket Data Center, Azure
  DevOps e Azure DevOps Server, GitHub Enterprise, GitLab Self-Managed (solo server finti).
  Per Azure: creazione con `project.id`, chiavi SSH solo RSA.
- [ ] **PR e CI di Bitbucket, creazione delle PR** (piano Bitbucket, PR e repository enormi): con
  account veri sui 5 servizi la creazione di una PR, la bozza, una PR già aperta, un fork (la
  creazione è provata da Matteo su Linux, il 16/11/2026, su GitHub e GitLab: restano Bitbucket,
  Azure DevOps e i casi *Publish and Create* da `origin/main` e *Cancel* durante il push); su
  Bitbucket Cloud che il consumer OAuth di Git Credential Manager abbia `pullrequest` in lettura e
  scrittura e legga gli statuses, che `/commit/{hash}/statuses` accetti l'hash di 12 caratteri, cosa
  risponde un secondo POST con gli stessi branch; su Data Center il ripiego di
  `/rest/build-status/1.0` e `draft` prima della 8.18; i testi d'errore di GitLab, Data Center e
  Azure presi dalla documentazione.
- [ ] **GitHub con organizzazioni**: il token di Git Credential Manager (`repo gist workflow`,
  senza `read:org`) potrebbe non vederle tutte.
- [ ] **macOS** (CtrlGit.app aperta dal Dock): trova git-lfs e `node` di Homebrew per gli hook;
  `echo $LANG` nel terminale integrato non è vuoto; selettore di cartelle, portachiavi,
  scorciatoie con `Cmd`.
- [ ] **macOS, cartelle sull'icona del Dock e *Apri con*** (filone D, voce 5): con
  `CFBundleDocumentTypes` per `public.folder` (ruolo Viewer, rango Alternate) CtrlGit deve
  comparire per le cartelle senza diventare l'app predefinita del Finder. Da provare su un Mac
  vero: che compaia, e cosa succede all'apertura. winit 0.30 non passa l'Apple Event che nomina la
  cartella (servirebbe un `NSApplicationDelegate` con `application:openURLs:`), quindi l'app si
  apre senza; AppKit potrebbe anche mostrare "impossibile aprire documenti di questo tipo". Poi:
  aprirla davvero (delegate) e il *Servizio del Finder* (`NSServices`), entrambi codice
  Objective-C da provare su un Mac.
- [ ] **Linux, *Apri con → CtrlGit*** (filone D, voce 5): `MimeType=inode/directory` nel
  `.desktop`; da provare su omarchy e su un GNOME che CtrlGit compaia e che i file manager restino
  i predefiniti per le cartelle.
- [ ] **Windows 10**: con *Local SSH agent* e *Ask*, un host mai visto apre il dialogo
  (correzione con `DISPLAY=:0` per l'ssh 8.1 di Windows 10, provata solo su Windows 11). Con
  l'OpenSSH 8.1 anche: un prompt del server che nomina `~/.ssh/…` non riceve la passphrase
  ricordata (review 2026-11-16, W4, M2).
- [ ] **Windows, trascinare una cartella da Explorer con un dialogo aperto** (review 2026-11-16,
  W7): niente cambio di repository, un messaggio nella barra di stato. Il computer-use ha
  Explorer senza trascinamento: va provato a mano.
- [ ] **Windows, aggiornamento dell'installer** (review 2026-11-16, W10 e W18, B8): togliendo il
  task *explorermenu* (*Open in CtrlGit*) in un aggiornamento le voci di Explorer spariscono. Su
  una macchina o una VM di prova, non sull'installazione vera di Matteo.
- [ ] **Windows, *Stop for This Repository*** della manutenzione in background (review
  2026-11-16, W15): con l'Utilità di pianificazione, `maintenance.auto` tolto e l'attività di
  quel repository non più eseguita. Registra attività di sistema: chiedere a Matteo prima.
- [ ] **macOS, *Discard* nel Cestino** (review 2026-11-16, W19, M16): nessun dialogo
  Automazione, anche con migliaia di file.
- [ ] **Windows con l'antivirus aziendale** (review 2026-11-18, W6, W12): scrivere un comando nel
  campo dell'editor di *Settings → External Tools* non ferma la UI (ricerca su un thread), e
  riaprire *Settings* rifà le sonde; refresh completo e status su un repository grande con un file
  aperto nell'editor, tempi contro `a5881d7` (`first_page_kept` della fase 8, un controllo del
  file su disco per refresh della fase 4). Sul PC di sviluppo, senza quell'antivirus, la UI non si
  ferma. Anche le righe di comando lunghe e i costi per processo della review 2026-11-25 (M25,
  sezione 11), ragionati e non misurati lì.
- [ ] **Windows, scala dello schermo al 125% e al 150%** (review 2026-11-18, W14, W15): icone di
  file e cartelle nitide e allineate, anteprima nitida dopo un passo di zoom, *Create Pull
  Request* alla finestra minima con un rifiuto lungo del server, tutto nello schermo (M28).
  Provato solo con lo zoom dell'app al 120%.
- [ ] **Windows, `Shift` + rotella** su una tabella larga dell'anteprima, con un mouse vero
  (review 2026-11-18, W14, M16): con lo `Shift` iniettato da computer-use non si muoveva nulla;
  la rotella orizzontale fa scorrere la tabella.
- [ ] **Windows, `Esc` in un dialogo modale sopra *Settings*** nella finestra vera (review
  2026-11-18, W15, M37): chiude solo il dialogo. Il test e2e passa su Windows; i dialoghi modali
  di *Settings* che si possono aprire senza rischi toccano il portachiavi vero.
- [ ] **Windows, Gestione credenziali** (review 2026-11-18, W16): *Create Pull Request* e la
  sezione PULL REQUESTS rispondono, anche con il portachiavi lento o bloccato. Serve un account
  di prova: `CTRLGIT_CONFIG_DIR` non isola il portachiavi.
- [ ] **Windows, `diff.guitool` con `--gui`** su WinMerge o Beyond Compare (review 2026-11-18,
  W7): gli argomenti sono coperti dai test, gli strumenti non erano installati.
- [ ] **`gh` installato e non autenticato su un host** (review 2026-11-18, M29): l'intestazione
  delle pull request suggerisce `gh auth login` solo senza token e con un 401/403, e mostra
  l'errore REST da solo altrimenti; lo stesso con `glab` vero.
- [ ] **Storia a pagine, casi non provati** (review 2026-11-18, sezione 11): `Reachable` e
  `Ancestry` contro `git merge-base --is-ancestor` su storie lette a pagine; cloni shallow o con
  graft con il lookahead (ogni pagina legge 2 000–10 000 commit in più via `git log`); il
  trascinamento della barra di scorrimento del grafo; reword e rebase di un commit fuori dal
  branch di HEAD (B16) rifiutati in modo pulito.
- [ ] **Altri casi non provati** (review 2026-11-18, sezione 11): una bomba di decodifica vera
  nell'anteprima Markdown (M21); i menu dei file su un submodule e su una selezione multipla.
- [ ] **Windows, passata della review 2026-11-25** (fase 11 del suo piano, mai fatta; i passi in
  `reviews/CODE_REVIEW_2026-11-25.md`, sezione 13): W1 *Delete Submodule…* con un nome con unità
  (`C:\Users\Public\…`, `D:/x`) rifiutato senza toccare nulla fuori, e `--git-dir` della fiducia;
  W2 un'immagine del README symlink verso `\\host\share\x.png` e fuori dal repository, non letta e
  nessuna connessione SMB; W3 circa 600 sottomoduli dal percorso lungo, *Discard all*, *Stage all*
  e il push senza "command line too long"; W4 la finestra a scala 125% e 150%, nitida dopo l'avvio;
  W5 il checkout con l'autostash fermato da *File in Use*, *Put Back* e *Finish*, e `Delete` nel
  grafo con *File in Use* aperto; W6 la nota dell'hook e il retry con un hook `sh` in CRLF e con
  husky; W7 un clic del tasto indietro di un mouse vero fa un passo solo; W8 la skill `verify`
  intera (suite mai lanciata su Windows in quella review). Le fasi 4 e 8 citano anche Windows senza
  un passo loro nella sezione 13: *Undo Stash Apply* con l'antivirus (le letture dei file), e il
  pannello e il menu dei sottomoduli e dei repository annidati. W4 riguarda l'avvio
  (`placement::fitted_size`); la voce sulla scala del 125% e 150% della review 2026-11-18 resta.
- [ ] **Casi non provati della review 2026-11-25** (sezioni 6 e 11): annullare un `submodule
  update` mentre gira; un push interrotto dalla rete su HTTP o SSH; `git am` con "No changes"; le
  quattro varianti dell'animazione d'avvio una per una (due viste); il drop del commit radice su una
  storia enorme (legge tutta la storia, non misurato); un remote con `pushurl` diverso dall'URL (un
  possibile ciclo di "stale info", Dedotto); un sottomodulo non estratto con la cartella in
  `.git/modules` (git lo controlla prima del push, CtrlGit lo salta, Dedotto); drop e *Integrate
  and Replace* su commit che toccano gitlink; hook insieme a LFS e al controllo dei sottomoduli;
  *Sync URL* dal vivo; un SVG che dichiara un'altezza enorme su una GPU vera in release (M16, ora
  limitato da `bounded_size`). Le CLI e i servizi veri restano quelli delle voci sopra. Su macOS
  nulla di quella review è stato provato a run time (solo clippy): vale la voce *macOS* sopra.
- [ ] **`hook.<evento>.enabled=false` con Git 2.54 e 2.55** (review 2026-11-25, fase 5): provato
  solo con Git 2.56. Con le versioni prima gli hook da config (`hook.<nome>.command`) potrebbero
  restare accesi in *Continue without hooks* e nei retry; le chiavi sconosciute sono innocue.

## 3. Limiti noti

Accettati durante le revisioni, con il motivo. Si riaprono se diventano un problema reale.

- **Un SVG costruito apposta può ancora chiudere l'app** (contro-revisione del 22/11/2026):
  usvg e resvg ricorrono senza limite sulle catene di riferimenti (`clip-path`, `mask`, pattern,
  `fill` ereditato). Lo stack da 256 MiB (`SVG_STACK`, solo spazio di indirizzi) regge 100 000
  `clipPath` in catena a 10 × 10 px, ma un file fatto per andare oltre lo sfonda; e ogni clip o
  mask della catena tiene un layer grande quanto il disegno, quindi una catena corta su un SVG
  4096 × 4096 esaurisce la memoria (c'era anche prima). Un controllo che replicasse la semantica
  di usvg è stato provato e scartato: aggirabile in sei modi e con falsi rifiuti. La soluzione
  vera è disegnare gli SVG del repository in un processo figlio, con limiti di memoria e di tempo
  (crash isolato, ~1 avvio di processo per SVG). Ricontrollata dalla review 2026-11-25 (sezione 4):
  ancora aperta; il limite delle dimensioni di M16 non la tocca, e l'espansione di `<use>` è
  limitata da usvg 0.50 (1 000 000 di nodi).
- **Nomi di file non UTF-8**: i path sono stringhe UTF-8 in tutto il core. Il file si vede con
  `�` e le azioni sul singolo file danno un messaggio; *Stage All* lo prende. Un repository
  annidato con un nome non UTF-8 non è escluso da *Export Working Changes as Patch* (review
  2026-11-25, fase 6).
- **Fiducia e config condivisa** (review 2026-11-25, fase 1): gli `includeIf "onbranch:…"` e
  `gitdir:` del config comune sono coperti dalla fiducia data al repository anche quando la domanda
  non li elencava (un altro worktree o branch: la direttiva sta nel file fidato); per un repository
  annidato un hook da config conta qualunque sia il suo evento (prudente, a differenza dei file di
  hook).
- **Undo di un drop e rami senza reflog** (review 2026-11-25, B2): un ramo impilato con
  `core.logAllRefUpdates=false` non torna con l'Undo; la guida lo dice.
- **Errori riconosciuti dal testo**: separare `set_error` da `set_status` toccherebbe circa 300
  chiamate.
- **Editor del rebase rifiutato**: il piano modificato non si tiene, l'editor si riapre sui
  commit di adesso.
- **Costi per frame della sidebar e dell'albero dei file**: con 9.399 ref la sidebar visita
  ancora tutte le righe aperte (1,8 ms); con 50.001 file l'albero confronta la lista a ogni
  frame (0,7 ms). La versione completa tocca sezioni, cartelle e drag and drop.
- **Letture al clic sul thread UI**: `file_at_revision`, `commit_message`, i piani di
  cherry-pick e rebase, il reflog, `reword_impact`; il controllo di fiducia all'apertura di un
  repository.
- **Annulla su Windows**: forzato (`taskkill /F`), può lasciare un lock che l'app poi propone di
  togliere.
- **Diff per righe**: CtrlGit usa l'algoritmo di git (`diff.algorithm`), non quello di VS Code.
- **Link a cartelle su Windows** senza modalità sviluppatore: non vengono copiati, il messaggio
  lo dice (la libreria standard di Rust non crea i junction).
- **macOS, hook**: il PATH prende le cartelle di sistema e di Homebrew, non quelle di nvm, mise,
  asdf o `~/.local/bin`.

## 4. Test e infrastruttura

- [ ] **GitHub Actions ferme per la fatturazione.** Finché lo sono: le release si fanno in locale
  (Windows e Linux in Docker), e clippy per Linux va lanciato in Docker `rust:1-trixie` prima di
  ogni release.
- [ ] **Installer macOS**: senza Actions non vengono prodotti, e il binario `ctrlgit` resta fuori
  da clippy per macOS (`mimalloc` vuole un compilatore C per macOS).
- [ ] **Firma del codice**: installer Windows e app macOS non firmati (SmartScreen e Gatekeeper
  avvisano al primo avvio).
- [ ] **`chrono` non più mantenuto** (RUSTSEC-2026-0543, 22/11/2026): nessuna versione corretta,
  ignorato in `deny.toml` con il motivo. Passare a `jiff` (29 righe in 14 file: date dei
  commit, reflog, blame, bisect, grafo, Bitbucket) e togliere l'eccezione.
- [ ] **Test instabile `inproc_setting`**: in un giro su tre, sotto carico, la lista dei ref
  passa a `git for-each-ref`. Il test ora dice il motivo nel messaggio; non riprodotto nella
  fase 3 del piano delle correzioni piccole (60 giri del binario sotto carico, 21/11/2026) e
  nessuna causa trovata leggendo il codice: la si cerca la prossima volta che capita. Visto di
  nuovo su Windows il 21/11/2026 (suite su `main` con un'altra compilazione in parallelo):
  `["for-each-ref"] ran in process`, e tutti i fallback dicono "the repository's configuration
  changed while it was opened". Pista: una lettura in-process partita con le letture spente, o il
  config del repository riscritto da un test vicino mentre è aperto. Passato nella suite nativa
  Linux del 21/11/2026 (omarchy).
- [ ] **Test instabile `e2e_settings_say_when_the_keychain_cannot_keep_a_token`** (review
  2026-11-25, fasi 1, 3 e 6): fallisce per il timeout di 30 s del portachiavi finto, anche su
  `a8da834` (1 volta su 5 da solo, di più sotto carico); verde nelle suite a carico basso. Sotto
  carico falliscono per tempi anche
  `e2e_conflicts_go_to_the_ai_only_after_confirming_and_come_back_as_a_proposal` e
  `e2e_what_may_be_a_secret_goes_to_the_ai_only_once_agreed_to`, verdi da soli.
- [ ] **Test instabile `e2e_no_hook_warning_without_a_hook_or_at_a_conflict`**: una volta nella
  suite completa del 26/11/2026 (dopo la correzione dei symlink, `07a9e34`, a macchina scarica),
  "timed out waiting for the next conflict" dopo il clic su *Continue Rebase*; non riprodotto in
  386 giri del solo test sotto carico, anche con la suite UI in parallelo. Pista: il clic su
  *Continue Rebase* perso mentre il pannello si ridisegna; il test ora aspetta il pannello fermo
  prima del clic, come
  `e2e_a_nested_repository_is_listed_as_one_and_opened_staged_or_added_as_a_submodule`, che
  cliccava una riga mentre la lista si rileggeva (corretto lo stesso giorno, 100 giri su 100 sotto
  carico). Da chiudere se non si rivede.
- [ ] **Test casuali nel container Linux**: test di indice, conflitti e patch falliscono a caso,
  diversi a ogni giro (anche prima delle fasi Clone/SSH/Init).
- [ ] **Portachiavi nelle prove dell'app** (review 2026-11-18, fase 12): su Windows
  `CTRLGIT_CONFIG_DIR` non isola il portachiavi (Gestione credenziali).
- [ ] **`exercise_window` alla finestra minima** (review 2026-11-18, fase 11): `Driver::window`
  conta come "dentro" un dialogo anche i controlli della finestra principale che copre; per
  provare tutti i dialoghi a 800×500 servono i controlli presi dall'albero di AccessKit (review
  2026-11-25, sezione 4 e fase 7: ancora così, a 727×545 clicca la finestra principale; il
  `Driver` legge ora "disabilitato" da AccessKit, `Driver::enabled`).
- [ ] **Copertura**: `forge.rs` è il file del core più scoperto, `app.rs` in assoluto.
