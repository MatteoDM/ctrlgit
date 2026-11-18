# Piano: caricamento della storia sui repository enormi (kernel Linux)

Stato: **opzione A fatta e verificata il 18 novembre 2026** (fasi 1–5), in `main` con `cc6eb5a` e le correzioni
`bd32da1` e `ef2478b` (sezioni 11 e 12); la fase 6 (Windows) e la prova del walker di gix restano aperte. Una fase =
un commit su `main`.

| Fase | Stato |
|------|-------|
| 1 | fatta: simulazione dei tagli (sezione 8): la finestra piccola non basta, le coppie lontane sono quelle che contano; `chi lancia i git log %G?` resta da cercare |
| 2 | fatta: Matteo ha scelto A |
| 3 | fatta: core, `HistoryWalk::advance` e `page_len`, finestra tra 2 000 e 10 000 commit, test di `history_pages.rs` |
| 4 | fatta: UI (`commit_limit` conta le righe lette), tre corse sul kernel: 54-55 s fino a 700 054 righe (era 261-267 s) |
| 5 | fatta: `verify` (1 641 test passati, 0 falliti, 17 ignorati; fmt e clippy `-D warnings` su Linux, Windows e macOS), CHANGELOG, `docs/ARCHITECTURE.md` punto 9, tabella della skill `performance` |
| 6 | condizionata ai numeri di Windows: *Discard* con il cestino su migliaia di file (sezione 5) |
| 7 | idea, non fatta: ordine nativo «figli prima dei genitori» con il walker di gix (sezione 9) |

## 1. Cosa è stato misurato (17 novembre 2026, Linux, release, clone del kernel)

Il clone è `~/Work/linux`: 1 507 199 commit nella storia di `HEAD`, 954 tag, un pack di 3,8 GB.
`bench_graph` carica il grafo scorrendo fino in fondo, una pagina di 500 commit alla volta.

| Righe caricate | Heap vivo | Picco | Frame peggiore | Frame ≥ 100 ms | Tempo |
|---|---|---|---|---|---|
| 450 000 | 621 MB | 781 MB | 19,7 ms | 0 | 66 s |
| 700 000 | 1,1 GB | 1,86 GB | 47 ms | 0 | 261 s |

La memoria cresce in modo lineare (circa 1,3 KB a riga) e i frame restano corti: **a memoria e fluidità non
c'è nulla da correggere**. I 20–22 GB e i frame di 12–21 s dei log della notte tra il 16 e il 17
(`~/Work/bench-linux-gix.log`, `bench-linux-git.log`) non si riproducono: venivano quasi certamente da un
binario precedente alle correzioni della skill `performance` (la freccia fino ai dettagli era a 30 ms
mediani, oggi 4–14 ms; mancavano le righe di riepilogo che oggi il benchmark stampa).

Quello che resta è il **tempo per arrivare in fondo**: 66 s per 450 000 righe, 261 s per 700 000.

- Il lavoro di una pagina è costante a ogni profondità: lettura circa 8 ms, layout circa 6 ms,
  applicazione alle righe 0,1 ms. La sola camminata in process (`bench_history_walk`) legge 800 000
  commit in 10,1 s, pagina peggiore 14 ms. Mille e quattrocento pagine costerebbero circa 21 s.
- Il resto sono **13 pause** tra una pagina e la richiesta della successiva, 104 s su 135 nella corsa
  fino a circa 650 000 righe: 1,0 s a 26 500 righe, 8,0 s a 283 000, 13,3 s a 512 000, 16,1 s a 623 000.
  Ogni pausa è una `RefreshOutcome::Full` senza cursore, con il limite dell'intera storia già
  caricata, e dura quanto rileggerla e disporla da capo.
- Il motivo è registrato: in 300 000 righe le 9 riletture erano tutte `misplaced=true`
  (`HistoryWalk::misplaced`, `repo.rs`): un commit della pagina ha un genitore già mostrato in una pagina
  precedente. Succede quando il genitore ha la data del committer più recente del figlio (orologi sballati,
  rebase, patch applicate in momenti diversi): la camminata per data lo emette prima, e una lettura completa
  con `children_before_parents` lo sposterebbe sotto il figlio, cosa che aggiungere righe non sa fare.
  Il percorso `Reload` rilegge allora tutta la storia.
- Quante sono: nelle prime 800 000 righe del kernel **396 coppie figlio/genitore invertite**, in 276 pagine.
  Distanza tra i due: fino a 500 righe 373 coppie, fino a 2 000 383, fino a 10 000 392, fino a 100 000 396.
  Quasi tutte stanno dentro la stessa pagina (nessun problema: l'ordine lo ripara `children_before_parents`
  sulla pagina). Fanno una rilettura solo quelle a cavallo di due pagine: 13 fino a 650 000 righe.
- Con git al posto del percorso in process (`CTRLGIT_NO_INPROC`) ogni pagina è `git log --skip=N`, che
  rilegge N commit: 98 ms a N = 100 000, 207 ms a 300 000, 297 ms a 500 000, 404 ms a 650 000, 566 ms a
  1 000 000. Caricare tutta la storia per pagine costerebbe un quarto d'ora. Succede solo quando la
  lettura in process non si può usare (clone shallow, grafts, `refs/replace`, messaggi non UTF-8).

Osservazione non verificata: in una corsa di 700 000 righe sono partiti 516 processi
`git log --no-walk=unsorted --stdin --format=%H%x1f%G?` (`ops::tag::signature_statuses`, le firme delle
righe in vista, una per schermata con un commit firmato). Su un PC con antivirus ogni processo costa. La
fase 1 controlla chi li chiede e se il risultato si conserva tra due schermate.

## 2. Perché oggi è così

`tests/history_pages.rs` impone che **ogni pagina dia esattamente le righe di una lettura completa con il
limite più grande** (`assert_pages_match_full_reads`), e il test
`a_commit_dated_before_a_parent_already_shown_reads_the_history_again` impone il `Reload` per questo caso.
È una scelta voluta: dopo un refresh (che rilegge con `limit = commit_limit`) le righe non cambiano ordine
sotto gli occhi di chi legge, e il grafo disposto per pagine è identico a quello letto intero.

## 3. Le opzioni

### A. Chiudere la pagina dove nessuna coppia la attraversa (consigliata)

La pagina non finisce alla riga 500 esatta: finisce alla prima riga a partire da lì per cui nessun commit
visto più avanti (con una finestra di lettura anticipata W) ha un genitore tra le righe già emesse. Il
contratto resta esatto, ma diventa «le righe di una lettura completa con questo taglio»: la lettura
completa e la prima lettura usano la stessa regola, quindi tagli e righe coincidono tra pagine e refresh.

- Costo: una pagina può avere qualche riga in più di quelle chieste (un figlio con il suo genitore: 1–7
  righe nei casi misurati). `commit_limit` deve contare le righe lette davvero, non `count`.
- Resta il `Reload` per le coppie più lontane di W (con W = 2 000 sono circa 13 su 396 nelle 800 000
  righe: da rimisurare in fase 1 sul numero che conta, quelle a cavallo di un taglio).
- Tocca: `HistoryWalk::advance`, `first_page`, la lettura completa (`assemble_repo_state_with_status`),
  il ramo `git log --skip` (chiede W commit in più e li tiene in `pending`), i test di
  `history_pages.rs` (il confronto passa a «stesso taglio», il caso lontano continua a dare `Reload`).

### B. Finestra di lettura anticipata senza regola esatta

Tenere W commit in `pending` e riordinarli con `children_before_parents` prima di emettere la pagina. Più
semplice, ma le ultime righe di una pagina possono differire da quelle di un refresh con lo stesso limite
(una coppia a cavallo di W): dopo ogni refresh due righe in fondo possono scambiarsi. Il contratto esatto
dei test va rinunciato.

### C. Lasciare com'è

Per chi arriva a 600 000 righe ogni pausa è un caricamento fermo per 15 s circa, la UI resta fluida. Si
documenta e basta. Plausibile, perché nessuno scorre fino a 600 000 righe del kernel di mestiere.

## 4. Le fasi

### Fase 1: misure

- Estendere `crates/ctrlgit-core/tests/bench_history_walk.rs` (già scritto, non committato): per W in
  {64, 500, 2 000, 10 000} simulare le pagine e contare le coppie che attraversano un taglio con la
  regola A, e quelle che restano (le riletture che resterebbero).
- Ripetere con `--first-parent`, con un filtro per percorso e con il limite iniziale di 1 000, che sono gli
  altri modi in cui il grafo legge la storia.
- Cercare chi lancia le 516 `signature_statuses` e se si conservano.
- Uscita: una tabella nel piano. Se W = 2 000 lascia più di una o due riletture su 650 000 righe, A non
  basta e la scelta torna a Matteo.

### Fase 2: decisione

Matteo sceglie A, B o C. Con C il piano si chiude qui e la sezione 1 va nella roadmap.

### Fase 3: core

- La regola scelta nel percorso in process (`LogWalk`, `HistoryWalk::advance`) e nel percorso git.
- `tests/history_pages.rs`: ogni pagina contro la lettura completa con lo stesso taglio, in process e con
  git; il test del genitore già mostrato diventa due: coppia vicina (nessun `Reload`) e coppia più lontana
  di W (`Reload`).
- Il test a mano su un repository con orologi sballati (un commit con data 2001 sopra uno del 2024).

### Fase 4: UI e misure

- `apply_more_commits` e `load_more_commits`: `commit_limit` aumenta delle righe lette; il salto a un
  commit non caricato (`app.rs`, `needed_count`) e la ricerca nel grafo usano il numero vero.
- `bench_graph` sul kernel fino a 700 000 righe, tre giri: pause lunghe come prima o meno (atteso: 0–2),
  tempo fino in fondo (atteso: dell'ordine dei 30 s invece di 261 s, **da misurare**), heap e frame peggiore
  invariati. Prima e dopo con `cargo clean --release -p ctrlgit-ui` tra i due, e controllando la riga
  `Compiling ctrlgit-ui` (memoria *Two checkouts, one target dir*).

### Fase 5: chiusura

`verify` completo, CHANGELOG sotto `## [Unreleased]`, `docs/ARCHITECTURE.md` punto 9 (il contratto delle
pagine), la tabella delle misure della skill `performance`. I benchmark nuovi sono già nella skill.

## 5. *Discard* con il cestino su Windows (fase 6)

Il dubbio di Matteo: su Windows, con il kernel, il discard verso il Cestino potrebbe dare problemi.

Misurato su Linux, copia del kernel, cestino di prova (una `rename`), `bench_discard`:

| File modificati + nuovi | Tempo | Processi git | Voci nel cestino |
|---|---|---|---|
| 5 000 + 1 000 | 1,31 s | 6 | 5 000 |
| 20 000 + 5 000 | 2,86 s | 6 | 20 001 (20 000 file e la cartella dei nuovi) |
| 50 000 + 20 000 | 6,18 s | 6 | 49 994 |

Il lavoro di git e dell'elenco dei file è lineare e non preoccupa. Quello che **non si può misurare qui** è
il Cestino di Windows. Dal sorgente di `trash` 5.3.0 (`src/windows.rs`):

- una sola `IFileOperation` per tutti i file, con `FOF_NO_UI | FOF_ALLOWUNDO | FOF_WANTNUKEWARNING`;
- per ogni percorso una `canonicalize` (apre il file) e una `SHCreateItemFromParsingName`;
- una cartella di file nuovi va come una voce sola (un `git clean` di 5 000 file è una voce), i file
  tracciati modificati uno per uno: 20 000 file sono 20 000 voci;
- un file che il Cestino non prende (troppo grande per la sua capienza, Cestino disattivato su quel disco)
  è rifiutato e riportato per nome, non cancellato in silenzio: lo dice il sorgente, non è stato visto
  girare. Quelli già presi restano nel Cestino e git non parte (`trash_before_discarding`).

Cosa fare, nell'ordine:

1. **Provarlo** sul PC Windows: *Discard all* con *Move discarded files to the Recycle Bin* acceso su un
   clone con 1 000, 5 000 e 20 000 file modificati (`bench_discard` li prepara; il Cestino vero va provato a
   mano), e il tempo che passa. Aggiungere alla roadmap sezione 2 (verifiche dal vivo).
2. Se supera pochi secondi: dirlo **prima**, nella conferma (come vuole la skill `feature-completeness`:
   «N file andranno nel Cestino, può volerci qualche minuto»), e con un limite oltre il quale la conferma
   propone di disattivare il Cestino per quel discard.
3. Se supera la capienza del Cestino: l'errore c'è già; controllare che nomini il motivo (capienza) e non
   solo il primo file.
4. Solo se i numeri lo chiedono: il Cestino a gruppi di 1 000 file, con avanzamento e *Cancel* tra un gruppo
   e l'altro. Un gruppo è un'operazione sola, quindi l'annullamento non può essere a metà di un gruppo.

## 6. Cosa non si è potuto controllare

- Windows e il PC con antivirus: i tempi del Cestino e dei processi `git log %G?`.
- macOS a run time.
- La storia fino all'ultima riga del kernel (1,5 milioni): le corse sono state fermate a 700 000–800 000.
- Altri repository enormi: solo il kernel (non è stato provato `git.git` o un repository con molti merge).

## 7. Come riprodurre

```bash
# il grafo sul kernel, fino a 700 000 righe, con i riepiloghi ogni 25 000
CTRLGIT_BENCH_REPO=<linux> CTRLGIT_BENCH_MAX_ROWS=700000 CTRLGIT_BENCH_CHECKPOINT=25000 \
  cargo test --release -p ctrlgit-ui --features heap-count --lib bench_graph -- --ignored --nocapture
# la sola camminata e le coppie invertite
CTRLGIT_BENCH_REPO=<linux> CTRLGIT_BENCH_MAX_ROWS=800000 \
  cargo test --release -p ctrlgit-core --test bench_history_walk -- --ignored --nocapture
# il discard, su un clone che si può perdere; TMPDIR sullo stesso disco del clone
TMPDIR=<stesso disco> CTRLGIT_BENCH_REPO=<clone> CTRLGIT_BENCH_MODIFIED=20000 CTRLGIT_BENCH_UNTRACKED=5000 \
  cargo test --release -p ctrlgit-core --test bench_discard -- --ignored --nocapture
```

Per vedere quale delle riletture ferma il caricamento basta stampare il motivo nei tre `return
HistoryPage::Reload` di `load_more_history` e il tipo di ogni `refresh_repo_state`: nel kernel tutte e 9 le
riletture dei primi 300 000 righe dicevano `misplaced=true`.

## 8. Esito della fase 1 e della regola A

Simulazione (`bench_history_walk`, 800 000 righe del kernel, pagine di 500 dopo una prima lettura di 1 000),
riletture complete che restano per ogni finestra: **0** (taglio ogni 500 righe, come prima): 29; 64: 23;
500: 20; 2 000: 12; 10 000: 3; 50 000: 0. Righe in più rispetto alle 500 chieste, in tutto: 315, 6 797, 32 797,
80 797, 104 797. Con `--first-parent` nessuna coppia invertita in 79 222 righe. La previsione della sezione 4
(da 0 a 2 riletture con W = 2 000) era troppo ottimista: le coppie a più di 500 righe sono 23 e non si
risolvono spostando di poco il taglio.

Scelta: la finestra cresce con le righe già lette, `target.clamp(2 000, 10 000)`: una lettura mancata
costa una rilettura proporzionale alle righe, mentre guardare avanti 10 000 commit costa 100-200 ms
all'apertura (400 ms con la finestra fissa a 10 000; 263-282 ms con questa).

Risultati (tre corse, `CTRLGIT_BENCH_MAX_ROWS=700000`): 54, 54 e 55 s fino in fondo, apertura 263-282 ms,
picco di heap 1,66-1,73 GB, nessun frame di 100 ms o più, frame peggiore 52-53 ms (47-50 ms prima).

## 9. Ordine nativo: perché non ora

Misurato con git sul kernel (prime 1 000 righe, `--branches --remotes --tags HEAD`): ordine di oggi
0,24 s con il commit-graph e 0,08 s senza; `--date-order` 2,4 s e 20,4 s; `--topo-order` 1,6 s e 16,8 s. Per
emettere un commit git deve sapere che tutti i suoi figli sono usciti: senza i numeri di generazione
cammina quasi tutta la storia prima della prima riga. Le coppie invertite sono lo 0,05% delle righe, quindi
pagare su tutte per sistemarle non conviene. Il walker di gix (`gix-traverse` 0.64.0, `commit::topo`,
`Sorting::DateOrder`) non è stato misurato: se all'apertura sul kernel, con e senza commit-graph, resta sotto
circa mezzo secondo, può sostituire A (niente `Reload` da coppie invertite, niente finestra, niente pagine
più lunghe).

## 10. Le righe a pagine sono quelle di una lettura completa (kernel)

`bench_history_pages` (`crates/ctrlgit-core/tests/bench_history_pages.rs`): una prima lettura di 1 000, pagine
di 500, una lettura completa dove una pagina la chiede (come fa l'app), poi una lettura completa di tante righe
quante se ne sono caricate. Stessi hash, stessi genitori, stesso ordine, a 300 131 righe (591 pagine, 6 più
lunghe di 500, 1 lettura completa) e a 700 054 righe (1 350 pagine, 15 più lunghe di 500, 2 letture complete).
Il disegno del grafo dipende solo da questa sequenza di righe.

## 11. Difetti trovati dopo il commit `cc6eb5a`, e un limite noto

Matteo ha chiesto un test con una storia piena di date invertite. Un generatore casuale ripetibile
(`skewed_history` in `tests/history_pages.rs`: rami lasciati aperti, merge, un terzo dei commit con la data
prima del genitore, a distanze vicine, medie e lontane) ha trovato un difetto del commit già pushato:

- **`has_more` falso con la coda nascosta.** Se la pagina si allunga fino a includere tutti i commit già letti,
  non resta in attesa nessun commit che dica se la storia continua: `HistoryWalk::has_more` rispondeva no e il
  grafo si fermava lì, con il resto della storia mai caricato. Con la finestra normale (2 000–10 000 commit)
  serve una catena di coppie invertite lunga quanto la finestra; con finestra piccola (i test) capitava subito.
  Ora `advance` legge ancora finché dopo la pagina resta almeno un commit non interno o la storia è finita
  (`a_page_that_takes_in_everything_read_still_knows_there_are_more_commits`, che sul codice pushato fallisce).
- Lo stesso vale se dopo la pagina restano solo gli snapshot degli stash.

**Limite noto, non un difetto.** Se un figlio sta oltre la finestra rispetto al genitore già mostrato, la pagina
che lo porta chiede una lettura completa (come prima). Nelle righe che la precedono, una lettura completa di
tante righe quante ne ha il grafo vede già quel figlio nella sua finestra e riordina: il genitore scende sotto il
figlio e le righe sono qualcuna di più. Quindi un refresh in quell'intervallo può spostare qualche riga in basso,
come farebbe la rilettura quando lo scorrimento arriva al figlio. L'ordine mostrato è valido in ogni momento
(nessun genitore sopra un figlio, controllato a ogni pagina). Nei test il confronto esatto con la lettura completa
vale alla fine e ogni volta che la lettura completa non si allunga oltre le righe caricate; nella caccia lunga
(`CTRLGIT_PAGES_SEEDS=25`) 2 784 confronti esatti e 510 saltati per questo motivo.

Controlli dopo la correzione: `bench_history_pages` sul kernel (700 054 righe, 2 letture complete, righe uguali a
una lettura completa), il test della UI `e2e_a_history_full_of_commits_dated_before_their_parents_is_drawn_as_a_full_read_draws_it`
(1 500 commit, almeno una rilettura completa, linee uguali a quelle calcolate da zero).

## 12. Il test casuale esteso a tutti i modi di leggere la storia

Il generatore (`skewed_history`) ora scrive un file in ogni commit e due stash su commit vecchi (uno con file
non tracciati, tre genitori) e il test prova sei letture: tutti i rami, solo primi genitori, primi genitori di
HEAD, la storia di un file, solo su `main`, rami nascosti; in process e con git; con la lettura anticipata a
0, 8 e 2 000 (nella caccia lunga anche 1, 3 e 50). Controlli a ogni passo: nessun genitore sopra un figlio e,
dove la lettura completa non guarda più avanti delle pagine, le stesse righe di una lettura completa.

Caccia lunga (`CTRLGIT_PAGES_SEEDS=30`, 566 s): 30 semi, pagine da 1 a 100 righe, nessuna differenza. Confronti
esatti con una lettura completa, per lettura: rami nascosti 4 252, tutti i rami 4 282, primi genitori 3 718,
primi genitori di HEAD 2 190, solo 2 474, storia di un file 1 642. Saltati per i due motivi sotto: 1 394, 1 444,
1 776, 158, 546 e 382. Con la lettura anticipata di 2 000 e storie di 400 commit nessuna delle letture ha
bisogno di una rilettura completa, tranne solo con stash (al massimo una per stash).

Cosa ha trovato questo giro:

- **Un difetto del test.** Il cache di `full_read_rows` non aveva la lettura anticipata nella chiave: i confronti
  della caccia precedente (2 784) potevano usare una lettura completa fatta con un altro valore. Ora il cache si
  svuota a ogni configurazione e la caccia è stata rifatta (sopra).
- **Un limite che c'era già, solo con stash.** Alla modalità solo la lettura completa fa due passate: la prima
  senza stash, dalla quale vede una base di stash nel commit «in attesa» (il primo non mostrato); la seconda con
  lo stash come cima, in cui le righe contano anche lo stash. Le pagine, che contano già lo stash di prima, vedono
  quella base una riga dopo: un confronto a quella lunghezza mostra uno stash in più nella lettura completa.
  Verificato sul codice di prima della regola A (`3c70521`) con lo stesso test confrontando a ogni pagina: stessa
  differenza, stesse righe. Non è una regressione. Il test la tollera solo per la modalità solo.
- **Ritardo massimo della lettura completa.** Gli altri saltati sono i confronti in cui la lettura completa vede
  un figlio lontano più avanti delle pagine (sezione 11).
