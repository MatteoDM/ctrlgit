# Casi limite: ordine dal commit-graph (F1) e indice di tutta la storia (F3-F6)

Dati di [`ANALISI_F1_F6.md`](../ANALISI_F1_F6.md). Scritto **prima** delle misure: dove dice «da misurare» o «non
verificato», vale il documento. In particolare: la variante per commit estratto è provata in Rust anche sul kernel; su
Windows 11 git sostituisce il file mappato senza errori; le date negative sono confermate con un test.

Letto su CtrlGit 3efb703d, gix 0.91.0 (gix-commitgraph 0.43.0, gix-revwalk 0.39.0, gix-traverse 0.65.0,
memmap2 0.9.12), git v2.56.0 (sorgenti dal tag). Nessuna compilazione, nessun test di CtrlGit, niente Windows.

**Certezza.** `PROVATO`: visto con git 2.56.0 su repository minuscoli (10-1 600 commit) usa e getta.
`LETTO`: letto nel codice, non eseguito. `STIMATO`: dedotto. `NON VERIFICATO`: serve un esperimento.
Gli algoritmi «portati» sono copie in Python, non il codice Rust di CtrlGit ne' quello di gix.

Percorsi: `inproc_*.rs`, `gitdir.rs`, `repo.rs`, `watcher.rs` in `crates/ctrlgit-core/src` (sotto `git/` i primi).

---

## 1. Risposte A-E

### A. Quando un utente normale ha un commit-graph

| Evento | git 2.54, 2.55, 2.56 | git 2.39-2.53 |
|---|---|---|
| `git clone` (1 000, 50 000, 300 000 commit) | **no, mai** (`builtin/clone.c` non chiama `run_auto_maintenance`) | no, mai |
| prima `git fetch`, `commit`, `merge`, `rebase`, `am` dopo il clone | **si', se almeno 100 commit raggiungibili dai ref sono fuori dal file**: catena `commit-graphs/` | solo se scatta `gc --auto` |
| repository sotto i 100 commit | no | no, salvo gc |
| `git gc` a mano, o `gc --auto` che scatta | si', file unico `commit-graph` (`gc.writeCommitGraph` = true) | si', uguale |
| `git maintenance start` / `register` | `maintenance.auto=false`, strategia `incremental`: ogni ora, catena | uguale |
| `scalar clone` / `register` | come `maintenance start`; scalar imposta anche `gc.auto=0` e **`commitGraph.generationVersion=1`** (`scalar.c:141-152`) | non riletto versione per versione |
| `fetch.writeCommitGraph` | false di default (`repo-settings.c`) | false |

- PROVATO: 99 commit, clone + fetch vuota: niente file. 100 e 1 000 commit: niente dopo il clone, catena dopo una
  fetch **vuota**. Con `maintenance.strategy=gc` (il default di prima) la stessa fetch non scrive nulla; `git gc` si'.
- Fonti: strategia di default `geometric` in `builtin/gc.c` 1502-1529 e 1581-1583 e in RelNotes 2.54; condizione
  `should_write_commit_graph` 835-856 (`maintenance.commit-graph.auto`, 100); `run_auto_maintenance` in
  `builtin/fetch.c` 2909-2926 e `run-command.c` 1956-1985. La soglia conta **commit**, non oggetti ne' pack.
- `gc --auto`: 6 700 oggetti sciolti (stimati) o piu' di 50 pack (`odb/source-files.c` 530-543; uguale in 2.39-2.50).
- **Dopo mesi d'uso**: con git >= 2.54 si', quasi certamente; con 2.39-2.53 solo se un gc e' scattato: un clone usato
  poco puo' non averlo mai. Un repository da 300 000 commit appena clonato **non ce l'ha alla prima apertura**.
- CtrlGit non disattiva la manutenzione: le sue fetch, commit e rebase fanno comparire il file **a scheda aperta**.
- Il file scritto cosi' non ha i filtri Bloom (utili ad altro, non a F1).
- Git per Windows: stesso codice; default dell'installer NON VERIFICATI.

### B. Quanto resta indietro

- git >= 2.54: al massimo 99 commit raggiungibili dai ref, poi la prossima manutenzione riscrive. PROVATO: +99 commit
  nessuna scrittura, al centesimo un secondo strato; con aggiunte da 100-200 gli strati restano 1-3 (fusione se la base
  ha al piu' il doppio dei commit nuovi, `split_graph_merge_strategy` 2282).
- Fino alla fine della manutenzione (in background su Linux e macOS) una fetch grossa lascia fuori **tutti** i suoi commit.
- Senza limite con git < 2.54, `maintenance.auto=false`, `gc.auto=0`.
- **Mai nel file**, quanto si voglia: commit raggiungibili solo da HEAD staccato, dal reflog, dagli stash oltre il primo.
- Conseguenza: un commit fuori dal file ha generazione infinita e va letto dagli oggetti **prima della prima riga**.
  Costo = numero di commit fuori: 99 e' niente, 20 000 dopo una fetch grossa no. Serve una soglia o un ripiego misurato.

### C. Windows

- **Chi apre**: gix usa `std::fs::File::open` (condivisione READ|WRITE|DELETE: conoscenza generale, non riletto) e
  memmap2, che **duplica e tiene l'handle** per tutta la vita della mappa, con una vista copy-on-write (Microsoft: la
  vista copy-on-write impegna memoria virtuale per l'intera vista).
- **Chi sostituisce**: git non scrive mai sul posto. File unico: `commit-graph.lock` poi rename. Catena: nuovo strato con
  nome proprio, rename di `commit-graph-chain`, poi `unlink` degli strati usciti (`commit-graph.c` 2095-2280, 2497-2554).
- `mingw_rename` (`compat/mingw.c` 2527-2652): rename con semantica POSIX (dalla 2.48), poi `MoveFileEx`; se il file e' in
  uso ritenta per circa 70 ms, poi chiede «Rename ... failed. Should I try again?» (`GIT_ASK_YESNO`, che CtrlGit
  intercetta), poi errore. `mingw_unlink` 516-550: stessa cosa.
- Commento in `mingw.c` 477-485: da Windows 10 build ~18363 `DeleteFileW` riesce anche con una vista mappata; prima no.
- **Su Windows la manutenzione non si stacca**: `daemonize()` torna ENOSYS (`setup.c` 2211-2215, `NO_POSIX_GOODIES` in
  `config.mak.uname`) e `gc.c` 1422-1425 prosegue in primo piano. Quindi la fetch di CtrlGit aspetta la scrittura, e la
  domanda di git arriverebbe **dentro CtrlGit**, causata da CtrlGit stesso. (LETTO)
- NON VERIFICATO: rename POSIX su un **destinatario** mappato (caso del file unico).
- Il problema esiste gia' per i pack (il pool `inproc.rs` tiene handle aperti con la scheda); F1 non deve aggiungerne:
  aprire, copiare in memoria cio' che serve, chiudere.
- **Esperimento minimo** (nodo Windows, repository da 1 000 commit): un processo mappa `objects/info/commit-graph` (e
  poi uno strato `graph-*.graph`) con FILE_SHARE_READ|WRITE|DELETE e resta fermo; con `GIT_ASK_YESNO` che risponde no:
  `git commit-graph write --reachable`, `write --reachable --split=replace`, `git gc`. Ripetere con
  `GIT_TEST_LEGACY_DELETE=1` e con git 2.47. Guardare codice d'uscita, stderr, `.lock` e strati rimasti.

### D. `history_fingerprint` se ne accorge?

**No.** `gitdir.rs` 452-470 guarda HEAD, `packed-refs`, `logs/refs/stash`, `config`, `ctrlgit/remote-tags`, `refs/`.
`watcher.rs` 137-150 non guarda `objects/info`. `FirstPageKey` (`repo.rs` 1216-1223) non ne sa niente.

Serve che F1 lo sappia, **ma non mettendolo nel fingerprint**: ogni manutenzione provocherebbe un `Reload`
(`load_more_history` 1145-1168), cioe' la storia riletta dopo una fetch vuota. Proposta:
1. Il cursore porta con se' l'ordine (o lo stato della coda **con il file gia' letto**), mai «riapri e continua».
2. `FirstPageKey` include la regola d'ordine usata (`git log` + riordino, o date-order).
3. Se la regola d'ordine e' **la stessa** con e senza file (sezione E), il file cambia solo la velocita' e il problema
   sparisce. E' la soluzione migliore: ripiego = stesso algoritmo sugli oggetti, non «come oggi».

Riprova del pericolo, sulla copia Python: generazioni mescolate v1/v2 nella stessa camminata (un file riscritto a meta')
danno un ordine diverso in **86 casi su 360**. Dentro una camminata il file deve restare lo stesso.

### E. L'algoritmo esatto di `--date-order`

Chiave: data di **commit** (committer), discendente; a parita', **il primo inserito in coda** (`prio-queue.c`, contatore).

```
punte = argomenti in ordine, senza doppioni, ordinati per data con ordinamento stabile
indegree(c) = numero di figli di c nell'insieme percorso
coda = punte con indegree 0, nell'ordine sopra
finche' coda non vuota:
    c = estrai (data piu' recente; a parita' il primo inserito);  emetti c
    per ogni genitore p, in ordine: indegree(p) -= 1;  se 0, inserisci p
```

«Coda per data dei commit senza figli rimasti» e' quindi esatto, con lo spareggio «chi e' diventato pronto prima».

- **Strada senza generazioni** (`limit_list` + `sort_in_topological_order`, `commit.c` 938-1047): legge tutto, poi ordina.
- **Strada con generazioni** (`init_topo_walk` 3880-3953, `expand_topo_walk` 3969-4007): code explore e indegree per
  generazione, calcolo degli indegree solo fino alla generazione che serve.
- **Le due strade, tutti i genitori: uguali.** PROVATO: 0 differenze su 96 confronti (date invertite, date uguali,
  octopus, 1-5 punte, file completo e parziale). La copia Python dell'algoritmo: 0 differenze su 96.
- **Con `--first-parent` NO.** PROVATO: 14 su 48 (date invertite) e 4 su 48 (date uguali) danno righe in ordine diverso
  con e senza file. Causa: con le generazioni conta solo l'arco del primo genitore (3847, 4004), senza conta tutti gli
  archi fra i commit in lista. Verificato con due copie, ognuna identica alla sua strada (0 su 96).
- **Date oltre 2^34**: diverse anche con tutti i genitori (sezione 2, caso 3).
- **L'ordine delle punte conta**: rovesciandole, 5 casi su 96 cambiano. F1 deve usare quello di oggi: `refs/heads`,
  `refs/remotes`, `refs/tags`, HEAD, stash (`graph_walk_inproc`, `repo.rs` 1720-1792).

**`children_before_parents` di oggi** (`repo.rs` 1608-1649): prende l'ordine di `git log` e, dentro la pagina, estrae
sempre il pronto con la **posizione** piu' bassa. Differenze: (a) a date uguali vince chi e' stato *scoperto* prima (dal
primo figlio), non chi e' diventato *pronto* prima; (b) dopo un'inversione usa le posizioni, non le date; (c) vede solo la
pagina. PROVATO su copia Python: 15 su 48 storie con date invertite e **17 su 48 con sole date uguali** differiscono. Sul
repository di CtrlGit (1 135 commit, 135 con lo stesso secondo di un altro, 0 inversioni): 0 righe spostate.
Quindi F1 **cambia l'ordine visibile** anche senza orologi storti (rebase, cherry-pick e am producono date uguali).

### E bis. Il limite di generazione di git non basta alla prima pagina

git abbassa il limite alla generazione della **punta piu' vecchia** prima di dare la prima riga. PROVATO:

| Caso | commit percorsi prima della prima riga |
|---|---|
| 1 000 commit, solo `main` | 2 |
| idem, piu' una punta vecchia (`main~990`) | **991** |
| `main` + una linea recente di 20 commit con radice propria, generazioni v2 / v1 | 5 / **984** |
| repository di CtrlGit, tutti i ref (58 punte) | **1 038 su 1 135** |

Un repository con tag vecchi, cioe' quasi tutti, percorre quindi quasi tutta la storia. Variante che lo evita, con lo
**stesso ordine**: le punte e i genitori entrano in coda subito, provvisori; quando `c` esce si esplora fino a `gen(c)` e,
se resta un figlio, `c` si scarta (lo reinserira' l'ultimo figlio; vale solo l'inserimento piu' recente).

- Perche' e' corretto: ogni figlio di `c` ha generazione maggiore di `c`, quindi esplorando fino a `gen(c)` sono noti tutti.
- PROVATO su copia Python: 0 differenze su 360 storie con v1 e 0 su 360 con v2 (file parziali compresi). Sul repository
  di CtrlGit: ordine identico a git, 1 / 200 / 500 commit esplorati per le righe 1 / 200 / 500 (v1: 503).
- Non misurato: tempi, e il comportamento sul kernel (vietato qui). E' la prima cosa da misurare.

---

## 2. Casi, uno per uno

Colonne ridotte a cio' che decide. «Oggi» = CtrlGit 3efb703d.

| # | Caso | git 2.56 | gix 0.91 | Oggi | F1 | F3-F6 | Guasto possibile | Prova | Certezza |
|---|---|---|---|---|---|---|---|---|---|
| 1 | Date invertite | date-order: figli prima | `Topo` di gix corregge, ma vedi 2 | riordino nella pagina, `misplaced` -> Reload | elimina `misplaced` | posizione stabile | linee del grafo verso l'alto se l'ordine si mescola | estendere `random_history`/`compare` di `inproc_walk.rs` con `--date-order` | PROVATO (git) |
| 2 | Date uguali | FIFO su «diventato pronto» | la `PriorityQueue` e' un BinaryHeap che confronta solo la chiave: **ordine arbitrario** | FIFO su «scoperto» | coda propria con contatore; non usare `gix_traverse::commit::Topo` | idem | ordine diverso da git, salti fra aggiornamenti | storie con date `i/3`, 5 punte | PROVATO (git), LETTO (gix) |
| 3 | Date oltre 2^34 (anno 2514) | con il file legge 34 bit: **l'ordine si rovescia** (20000000000 passa sotto una data del 2065) | dal file 34 bit, dall'oggetto intera | intera | come git con file; senza file intera: due ordini | idem | ordine diverso prima e dopo la manutenzione | commit con `hash-object --literally` | PROVATO (git) |
| 4 | Date negative | senza segno: -5 diventa enorme, **in cima** | i64: in fondo; dal file 34 bit: enorme | i64: **in fondo, diverso da git gia' oggi** | in cima con file, in fondo senza | idem | idem | aggiungere a `inproc_vs_cli.rs` (`logs_match_git`) | PROVATO (git), LETTO (gix, CtrlGit) |
| 5 | Octopus | chunk EDGE; 40 genitori: stesso ordine con e senza | EDGE letto; mancante o senza fine -> `Err` | tutti i genitori dagli oggetti | propagare l'`Err` -> ripiego | corsie: molti rami in una riga | `Err` ignorato = genitori persi | octopus da 3 e 40 | PROVATO (git), LETTO (gix) |
| 6 | Piu' radici, storie senza antenati comuni | normale; con v1 una radice recente fa esplorare tutto (984 contro 5) | generazioni v1 e v2 leggibili | normale | preferire v2; con v1 corretto ma lento | normale | lentezza nei repository `scalar` (v1) | linea recente con radice propria, v1 e v2 | PROVATO |
| 7 | Tag di tag / tag di blob | pelati / ignorati nella camminata | pelati | pelati; blob e tree saltati (`peel_to_commit` 358-367) | stessa funzione per le punte | idem | punta persa o errore | esiste in `inproc_vs_cli`, ripetere con file | LETTO |
| 8 | Shallow | non usa ne' scrive il file (PROVATO) | `Ok(None)` se il file `shallow` non e' vuoto | camminata in process rifiutata (`walk_supported` 337-355) | come oggi | senza indice: git, storia corta | `shallow` che compare a scheda aperta non e' nel fingerprint | `fetch --depth` a scheda aperta | LETTO |
| 9 | Grafts | non usa il file | **non controlla** | rifiutata da `walk_supported` | `walk_supported` **prima** di aprire il file, sempre | idem | genitori sbagliati in silenzio se si salta il controllo | `info/grafts` + file esistente | LETTO |
| 10 | Replace refs | non usa il file | non usa il file | rifiutata | come oggi | idem; un `refs/replace` nuovo cambia il fingerprint | - | file scritto prima, `git replace` dopo | LETTO |
| 11 | Partial clone | tutti i commit ci sono (`commit.c`: «does not support partial clones that exclude commits») | non scarica oggetti | come un clone normale | funziona | alberi e blob mancano: Find sul contenuto non puo' scaricare | rete avviata da una ricerca | `--filter=tree:0`: 1 000 commit, file scritto | PROVATO (git) |
| 12 | SHA-256 | file con hash 2 | CtrlGit compila gix con la sola feature `sha1` | tutto a git | niente F1 | niente indice: serve comunque la strada con git | la vecchia strada non si puo' togliere | test esistente `graph_show__the_graph_of_a_sha256_repository...` | LETTO |
| 13 | File assente | strada senza generazioni | `Ok(None)` | sempre cosi' | stesso ordine, dagli oggetti; legge **tutta** la storia per essere esatto | costo pieno alla prima apertura | clone fresco: prima apertura lenta o in ordine diverso | sezione A | PROVATO (git) |
| 14 | File vecchio o parziale | fuori dal file = infinito | uguale (`None` = fuori) | non usato | leggere prima tutti i commit fuori | aggiornamento incrementale naturale | 20 000 commit fuori dopo una fetch | file fermo a `main~N` | PROVATO (git) |
| 15 | Generazione 0 (file di git molto vecchi) | trattata come infinita (126-135) | **`Some(0)`** | non usato | `Some(0)` = infinita | idem | limite sbagliato: padri prima dei figli | file di prova con generazione azzerata | LETTO |
| 16 | Catena, strato mancante | usa la parte valida, con avviso | **`Ok(None)`: niente file** | `ahead_behind` torna lento | piu' lento, non sbagliato | idem | solo tempo | togliere lo strato in cima | PROVATO (git), LETTO (gix) |
| 17 | File unico corrotto + catena valida | passa alla catena | `Err` | `.ok().flatten()`: ignora | trattare `Err` come assente e scriverlo nel log | idem | - | - | LETTO |
| 18 | Troncato o vuoto | errore su stderr, ordine giusto | `Err` all'apertura, nessun panic | ignorato | come assente | idem | - | 1 500, 100, 0 byte | PROVATO (git), LETTO (gix) |
| 19 | **Byte cambiati, posizione valida** | **silenzio: 48 righe su 50** | **silenzio** (il checksum si controlla solo in `verify_integrity`) | non esposto (il grafo legge gli oggetti) | **righe perse o genitori falsi** | indice intero falso | commit spariti dalla vista | cambiare un genitore in CDAT | PROVATO (git), LETTO (gix) |
| 20 | Posizione fuori limite | `die` a meta' (29 righe) | `Err` | non esposto | ripiego | idem | panic solo con indici propri >= num_commits | posizione 5000 | PROVATO (git), LETTO (gix) |
| 21 | Commit nel file, oggetto sparito | `rev-list` 8 righe, codice 0; `log` si ferma al quarto; `GIT_COMMIT_GRAPH_PARANOIA=1` lo vede subito | lo da' per esistente | errore subito | totale e posizioni giusti, testo mancante | errore molto dopo, scorrendo o cercando | riga vuota o pagina che fallisce in ciclo | cancellare un oggetto sciolto | PROVATO (git), LETTO (gix) |
| 22 | File riscritto mentre si legge | rename: chi ha aperto tiene il vecchio | mappa della versione vecchia; fra catena e strati c'e' una finestra -> `Ok(None)` | poche letture, brevi | un'apertura per calcolo; mai riaprire a meta' | ricostruire da un'apertura sola | generazioni mescolate: 86 su 360 sbagliati | riscrivere fra due pagine | PROVATO (copia), LETTO |
| 23 | File troncato **sul posto** | git non lo fa | mappa: SIGBUS su Linux, eccezione su Windows; `catch_unwind` non lo ferma | esposto solo in `rev_list` e `ahead_behind` | copiare e chiudere accorcia la finestra | - | chiusura dell'app (disco di rete, programma terzo) | non riproducibile con git | STIMATO |
| 24 | Alternates (`clone --shared`) | usa il file dell'altro repository (PROVATO) | cerca **solo** in `objects/info` proprio | - | piu' lento, stesso ordine | idem | solo tempo | `clone --shared` | PROVATO (git), LETTO (gix) |
| 25 | `core.commitGraph=false`, valore non valido | non usato; `fatal` | rispettato; valore non valido: non riletto | - | come assente | idem | un cambio globale non e' nel fingerprint | `-c core.commitGraph=false` | PROVATO (git) |
| 26 | `commitGraph.generationVersion` | 1 = solo livelli | ignora l'opzione, guarda il file | - | leggere cio' che c'e' in **tutti** gli strati | idem | confrontare v1 con v2 | sezione D | LETTO |
| 27 | Worktree collegati | file nella cartella comune (PROVATO) | odb comune | - | un ordine per insieme di punte; HEAD diversi | indice condivisibile fra worktree, non fra viste | due copie da decine di MB | due schede sullo stesso repository | LETTO |
| 28 | Stash | file: primo stash con indice e non tracciati; gli **altri no** | - | dal reflog; genitori 2..n percorsi ma nascosti (`internal`) | contare a parte i nascosti: totale e posizione li escludono | l'indice non deve dare loro righe ne' risultati di Find | totale e salto a posizione sfasati | 3 stash con `-u`; un indice condiviso fra due stash | PROVATO (git), LETTO |
| 29 | Riga WIP | - | - | fuori dalla camminata | la posizione della riga e' spostata di uno se c'e' | idem | errore di uno nel salto | test con e senza modifiche | STIMATO |
| 30 | HEAD staccato, reflog | mai nel file | fuori | HEAD e' punta | letti dagli oggetti, pochi | idem | - | commit su HEAD staccato | LETTO |
| 31 | Solo | - | - | `Required`: ref mancante = vuoto | insieme di punte diverso = altro ordine | un indice per vista | indice della vista sbagliata dopo un cambio rapido | cambio solo durante il calcolo | LETTO |
| 32 | Rami silenziati | - | - | tag, HEAD e stash restano punte | idem | idem | - | - | LETTO |
| 33 | First-parent | due ordini, vedi E | `Topo` lo gestisce | percorre il primo, `parents` li elenca tutti | generazione valida (il primo genitore e' comunque piu' basso), limite solo meno stretto. **Scegliere l'arco solo-primo** (= git con file) | indice proprio | un test contro git senza file fallisce a ragione | confronto con file completo | PROVATO |
| 34 | Letture in process spente | - | - | tutto a git | `git log --date-order`: **ordine esatto**, ma prima riga dopo tutta la storia se manca il file | serve una fonte dell'indice da git, o la vecchia vista | due viste da mantenere | suite con `inproc::set_enabled(false)` | LETTO |
| 35 | 16 schede | - | - | 3 handle inattivi per repository; prima pagina tenuta per 4 repository, 8 MiB l'una | ordine = un `u32` per commit se nel file; rilasciare le schede non attive | indice, id e corsie: tetto totale con sfratto | centinaia di MB | 16 schede grandi, memoria prima e dopo | STIMATO |
| 36 | `gc`, `maintenance`, `fetch` in corso | fra strati e catena, vedi 22; il gc toglie dal file i commit spariti | vedi 22 | - | ripiego senza messaggio | rilettura se manca il testo | 21 | ciclo di `commit-graph write` durante le letture | LETTO |

---

## 3. Regole che ne derivano per F1

1. `walk_supported` prima, poi `commit_graph_if_enabled`; `Err` = assente, con una riga nel log.
2. Coda propria: `(data, contatore)`, punte ordinate come oggi e poi stabilmente per data.
3. Una sola apertura per calcolo; l'ordine si copia in memoria e la mappa si chiude.
4. `generation 0` e «fuori dal file» = infinito; v2 solo se tutti gli strati ce l'hanno.
5. **Difesa dal file corrotto**: a fine camminata emessi = raggiunti, altrimenti ripiego. Non basta (un genitore falso
   ma valido la supera): quando si legge il testo di una riga, i genitori dell'oggetto si confrontano con quelli del file;
   se differiscono, si butta l'ordine e si rifa' dagli oggetti. L'oggetto e' gia' letto: costo trascurabile (stimato).
6. Testo mancante per un commit del file: ripiego **una volta**, poi errore detto. Mai un ciclo di `Reload`.
7. Stesso ordine con e senza file. Resta la domanda del costo senza file (caso 13): vedi dubbi.

## 4. Test proposti

- `graph_order__is_git_date_order_whatever_the_dates`: storie casuali x {senza file, completo, parziale, catena, v1}.
- `graph_order__first_parent_is_git_with_a_commit_graph`.
- `graph_order__a_changed_parent_in_the_file_is_noticed`; `..._a_truncated_file_is_ignored`.
- `graph_order__a_commit_graph_written_between_two_pages_changes_nothing`.
- `graph_order__old_tags_do_not_read_the_whole_history`: contatore di commit esplorati, non un tempo.
- `graph_order__a_commit_whose_object_is_gone_falls_back_once`.
- `logs_match_git` con date negative: oggi, dal codice, dovrebbe **fallire**.

## 5. Correzioni all'analisi del 17/12

- «`--date-order` identico»: vero con tutti i genitori; falso con first-parent fra file presente e assente.
- «commit-graph quasi certamente dalla manutenzione automatica»: confermato, dalla 2.54 e da 100 commit.
- «gix legge le catene»: si', ma una catena incompleta vale zero e gli alternates non si guardano.
- Il limite di generazione alla maniera di git non rende veloce la prima pagina quando ci sono punte vecchie (E bis).

## 6. Dubbi

1. **Senza file**, un ordine esatto richiede di leggere tutta la storia dagli oggetti. Tre scelte: ordine provvisorio e
   poi sostituito (righe che si spostano); attesa; CtrlGit scrive il file da se' (oggi lo propone soltanto,
   `ops/speedups.rs`). E' una decisione di prodotto.
2. Windows: rename su file mappato (C). Default dell'installer di Git per Windows.
3. Tempi della variante «per commit estratto» sul kernel; i conteggi vengono da un repository da 1 135 commit.
4. Ordine visibile diverso da oggi a date uguali: accettabile? Le note di rilascio dovrebbero dirlo.
5. File su dischi di rete: errori di pagina non intercettabili (caso 23), stimato.

## 7. Come sono stati fatti gli esperimenti

git 2.56.0 di sistema, configurazione isolata, priorita' minima, circa 10 secondi in tutto. Sul repository principale di
CtrlGit solo letture (`rev-list`, `for-each-ref`). Gli script non sono conservati.
