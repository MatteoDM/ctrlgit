# Analisi: la storia enorme (kernel Linux) in altri due client e in CtrlGit

Stato: **analisi, nessuna modifica al codice.** Scritta il 17 dicembre 2026 durante la 0.34, su richiesta della
regia della fase 1d, in due tempi: lo studio di due client open source che aprono il kernel e scorrono fino al primo
commit in pochi istanti, poi un approfondimento sui passi 3 e 4 delle proposte (sezioni 5–8).

I due client si chiamano qui **Client N** e **Client O** (regola degli pseudonimi). Nei percorsi dei loro file il
prefisso dei crate, che è il nome del prodotto, è scritto `<N>` e `<O>`: `crates/<O>-core/src/graph/lanes.rs`. Sono
stati letti da un clone `--depth 1` (Client N al commit `0dd27f76` del 16/12/2026, Client O a `64dd0ad3` del
07/12/2026), senza compilarli né eseguirne gli script.

Nelle tabelle **M** = misurato, **S** = stimato da misure (con il conto scritto accanto).

## 1. Il banco di prova

- Macchina: il nodo Linux, 6 CPU, 31 GB, disco già in cache dopo la prima lettura.
- Kernel: clone completo in `~/.cache/ctrlgit-review/linux` (1 510 630 commit nella storia di `HEAD`, 1 510 633
  con tutte le ref), più due copie leggere (reflink) per i confronti: `linux-cg` con un commit-graph scritto da
  `git commit-graph write --reachable` e `linux-nocg` senza.
- CtrlGit: build release del 17/12 (`main` a `6b9cd990`), benchmark `bench_graph_navigation` con
  `CTRLGIT_BENCH_REPO`, `CTRLGIT_BENCH_MAX_ROWS`, `CTRLGIT_BENCH_CHECKPOINT`.
- Un programma di misura a parte, scritto con gix 0.90 come CtrlGit e tenuto fuori dal repository, che separa la
  camminata dalla decodifica del testo (sezione 5.1).
- Il profilo per thread viene da campioni di stack presi con gdb durante il caricamento (`perf` non è installato).

## 2. Come fanno i due client

### 2.1 Client O

- **Topologia dal commit-graph**: `crates/<O>-core/src/graph/gix_stream.rs:12-16` legge i genitori come posizioni
  nel file (una lettura di puntatori su un mmap, senza hash né zlib): tutta la camminata del kernel in 0,74 s secondo
  la loro documentazione.
- **Ordine «figli prima dei genitori» che si ferma presto**: `crates/<O>-core/src/graph/topo.rs:1-22`. Il limite di
  generazione è per commit, non per la punta più bassa come in git e gix: le prime righe costano solo le generazioni
  sopra di loro (4096 righe in 14 ms secondo i loro documenti), e i primi *k* commit sono esattamente i primi *k* della
  camminata completa. Commit più nuovi del file: generazione `ABOVE_GRAPH = u32::MAX` (`topo.rs:36`).
- **Senza commit-graph o in un clone shallow**: prima pittura in ordine di data e riordino a camminata finita
  (`gix_stream.rs:33-47`); il conteggio totale lo danno solo con il commit-graph (`gix_stream.rs:54-66`).
- **Le righe**: un indice compatto in memoria (1 508 459 righe in 2,2 s e 95,5 MB, 66,4 byte a riga secondo la loro
  `docs/ARCHITECTURE.md`); il testo per blocchi visibili. Prima pittura `FIRST_PAINT_ROWS = 4096`
  (`crates/<O>-core/src/graph/stream.rs:78`), `HOLD_ROWS = 100` (`store.rs:246`).
- **Le corsie**: al massimo `MAX_LANES = 32` (`crates/<O>-core/src/graph/lanes.rs:13`), una linea oltre `LINE_LIMIT =
  500` righe viene interrotta (`lanes.rs:24`).
- **Lo scorrimento**: lo spazio scorribile è limitato a `MAX_SPACER_PX = 2 000 000` px e la posizione si riscala
  (`ui/src/graph/layout.ts:113-168`): un browser non sa scorrere 1,5 milioni di righe in pixel.
- **La ricerca**: `git log --grep/--author`, undici secondi a passata sul kernel (commento in
  `crates/<O>-core/src/repo.rs:751`), al massimo `FIND_LIMIT = 500` risultati (`ui/src/state/find.svelte.ts:5`).
- **Ogni spostamento di ref** rifà la camminata. La mappa dei metadati nel front-end non ha limite e viene copiata a
  ogni blocco (`ui/src/state/graph.svelte.ts:89-91`).
- I loro numeri (`tests/clients/results.json`, Core Ultra 9 285H, 64 GB): 6,16 s fino a scorrimento fermo, 283 MiB.

### 2.2 Client N

- **Indice della storia**: `crates/<N>-core/src/history_index.rs`, blocchi da `HISTORY_BLOCK_SIZE = 256` righe (`:10`)
  e al massimo `HISTORY_ROW_CACHE_LIMIT = 8192` righe di testo in memoria (`:11`). La topologia si legge in
  `crates/<N>-git-gix/src/repo/log/topology/graph_scan.rs` e `topology.rs`, il testo in `decode.rs` e
  `read_ahead.rs`.
- **Corsie con punti di ripresa**: un checkpoint ogni `CHECKPOINT_STRIDE = 1024` righe
  (`crates/<N>-ui-gpui/src/view/panes/history/indexed_graph.rs:5`), poi si rifanno le righe dal checkpoint alla
  finestra visibile.
- **Scorrimento logico**: `LogicalViewport` (`.../history/scroll.rs:7`) tiene riga e scostamento, non pixel in `f32`.
- **Ricerca su tutta la storia**: una scansione in background che versa il testo in un file temporaneo anonimo e
  tiene in memoria solo gli offset (`crates/<N>-state/src/history_find/cache.rs`), con risultati a blocchi.
- **Refresh incrementale dell'indice**: secondo la loro `docs/indexed-history-performance.md`, da 6,6–11,5 s a 19–66 ms
  sul loro repository di prova (1 792 921 commit, 39 250 ref); indice 0,65 s e costruzione completa 0,22 s sulla
  stessa `HEAD`, corsie 50–51 ms su `HEAD` e 88–95 ms con tutti i rami; 222 MiB residenti di cui 59,1 MiB di indice
  su 1 922 916 commit (Ryzen 5950X, 128 GB).

### 2.3 Che cosa hanno in comune

Topologia compatta separata dal testo; testo letto solo per le righe visibili, con una cache limitata; il totale
noto da subito; scorrimento che non dipende dalla precisione dei pixel; corsie che non si tengono tutte in memoria.
CtrlGit fa il contrario: legge pagine complete di righe (`Row` con il testo dentro) e le tiene tutte.

## 3. CtrlGit oggi sul kernel

### 3.1 Il benchmark (M)

`bench_graph_navigation` fino in fondo sul clone originale (nessun commit-graph a quel momento):

| Righe | Tempo | Heap vivo | Dettaglio |
|---|---|---|---|
| 1 000 (apertura) | 193 ms | — | |
| 250 191 | 13 s | 441 MB | stringhe 461 B a riga, struct `Row` 96,8 MB, corsie 62,3 MB, 692 corsie aperte |
| 500 165 | 24 s | 775 MB | |
| 750 277 | 53 s | 1 160 MB | |
| 1 000 444 | 85 s | 1 500 MB | corsie 228,5 MB, 702 corsie, `hash_to_idx` 96 MB |
| 1 250 075 | 496 s | 2 022 MB | |
| 1 255 075 | 600 s (scadenza) | 2 024 MB | picco di heap 5 489 MB |

I MB sono quelli che stampa il benchmark (MiB). Una seconda corsa fino a 1 000 444 righe: 87 s e 1 585 MB.

La memoria per riga a 1 000 444 righe, dalla riga CHECK della prima corsa (M, in byte):

| Parte | Byte a riga |
|---|---|
| Testo (stringhe di hash, genitori, autore, email, oggetto, descrizione) | 440 |
| Struttura `Row` (dimensione per capacità del `Vec`) | 330 |
| Corsie (`LaneStore`) | 240 |
| `hash_to_idx` | 100 |
| Non attribuito dalla riga CHECK | circa 460 |
| **Totale vivo** | **circa 1 570** |

Il «non attribuito» è la parte più grande dopo il testo e nessuno l'ha ancora misurato. I candidati (S): gli insiemi
`seen` e `queued` di `LogWalk` (circa 40–50 byte a riga), i 10 000 commit letti in anticipo, le cache di ricerca e
di antenati.

Frame: nessuno sopra i 100 ms, mediano 0,88 ms, massimo 96,6 ms su 653 828 frame. Freccia in fondo alla storia fino
ai dettagli: p90 43,7 ms, massimo 661 ms.

### 3.2 Il crollo a 1,24 milioni di righe

Il kernel ha 212 commit con un'intestazione `encoding` (M, `git log --all --format=%e | sort | uniq -c`):

| Codifica | Commit | Dove, nell'ordine del grafo |
|---|---|---|
| `ISO-8859-1` | 191 | dalla riga 1 244 905 (agosto 2011) alla 1 245 505 (luglio 2011) |
| `ISO-8859-2` | 21 | dalla riga 1 339 112 alla 1 340 329 (novembre 2009) |

Al primo, `LogWalk::next` si ferma con un errore (`crates/ctrlgit-core/src/git/inproc_state.rs:129-132`), la pagina
diventa `HistoryPage::Reload`, la rilettura passa a git (`crates/ctrlgit-core/src/repo.rs`, `HistoryWalk::first_page`)
e da lì ogni pagina è un `git log --skip=<N> --max-count=500` che rilegge 1,2 milioni di commit. È il passo 1 delle
proposte. **Convertire in-process solo ISO-8859-1 non basta**: la camminata si fermerebbe di nuovo ai commit
ISO-8859-2, a 1,34 milioni di righe, e le ultime 170 000 righe tornerebbero a `git log --skip`. Serve anche ISO-8859-2
(la sua tabella WHATWG, quella di `encoding_rs`, coincide con iconv anche per i byte 0x80–0x9F, a differenza di
ISO-8859-1; da verificare con una fixture) oppure, meglio, un commit in una codifica non convertita va a git **da
solo** (un `git log --no-walk --stdin --encoding=UTF-8` per i commit della pagina che ne hanno bisogno), senza far
passare a git tutta la camminata.

### 3.3 Git sul kernel (M)

| Comando | Tempo |
|---|---|
| `rev-list --count HEAD`, con commit-graph | 1,64 s |
| `rev-list --count HEAD`, senza commit-graph | 22,8 s |
| `rev-list --count --all` | 2,28 s |
| `log --all --format=%H%x1f%P` | 4,28 s |
| `log --all` con autore, data, oggetto | 27,1 s |
| `log --max-count=1000`, ordine normale | 0,05 s, con o senza commit-graph |
| `log --max-count=1000 --date-order` (o `--topo-order`) | **1,06 s** con commit-graph, **11,5 s** senza |
| `commit-graph write --reachable` | 16,4 s, file di 90,7 MB |

L'ordine «figli prima dei genitori» di git non si ferma presto sul kernel: conta i figli fino alla generazione della
punta più bassa, e le tag più vecchie stanno vicino alla radice.

## 4. Che cosa si rompe o si perde passando al modello «indice più testo a blocchi»

Inventario dei punti di CtrlGit che usano le righe caricate (circa 60):

- **Si perde o cambia**: *Cerca nel grafo* (oggi cerca nelle righe caricate: va rifatto come scansione di tutta la
  storia); la ricerca del selettore di ref; *Fine* porta alla radice; *Load more* e `initialLoadCommits` spariscono;
  il testo delle righe non ancora lette diventa un segnaposto.
- **A rischio**: il refresh (serve un indice incrementale o ricostruito); solo, rami silenziati e first-parent (un
  indice per vista, QA11 e QA12); il filtro per percorso resta a pagine; le corsie si dispongono progressivamente; lo
  scorrimento in pixel `f32` perde precisione oltre circa 600 000 righe da 28 px; i casi senza commit-graph, shallow,
  grafts e replace refs; la memoria delle 16 schede tenute in cache (`REPO_CACHE_SIZE`); con l'in-process spento,
  un processo git per blocco.
- **Migliora**: selezionare un commit non caricato diventa una ricerca nell'indice (sparisce una voce di RS4); le
  risposte sugli antenati sono complete; `Reload`, `misplaced` e la lettura in anticipo spariscono; il WIP trova sempre
  HEAD.
- **Test toccati**: tutto `crates/ctrlgit-core/tests/history_pages.rs`, una ventina di e2e (`graph.rs`,
  `branch_drag_and_drop.rs`), una quindicina di unitari.
- **Specifica toccata**: `graph.show`, `graph.lanes`, `graph.select-commit`, `graph.load-more`, `graph.find`,
  `graph.filter-search`, `graph.path-filter`, `graph.commit-menu`, `branch.md`, `reflog.md`, `settings.md`
  (`initialLoadCommits`), `roadmap.md`, RS4 in `risks.md`, QA10, QA11, QA12, QA15, QA18, QA20, QA24, la guida utente e
  il README.

Due righe della specifica sono già superate oggi: `graph.select-commit` nomina `oldest_first`, che nel codice non
esiste; il *Differs* di `graph.load-more` cita `app.rs:5189-5192`, oggi `app.rs:5325-5333`.

## 5. Approfondimento sul passo 3 (commit-graph nella camminata)

### 5.1 Dove va il tempo di una pagina (M)

Programma di misura con gix 0.90, stessa cache degli oggetti (32 MiB) e dei pack (64 MiB) di CtrlGit:

| Lavoro | µs a commit | Note |
|---|---|---|
| Camminata di oggi (`LogWalk`: genitori, date e testo) | 12,3 | 1 milione di commit in 12,3 s |
| Stessa camminata con le date dal commit-graph | 12,2 | |
| Solo testo (decompressione, decodifica, stringhe) | 9,5 | 1,51 milioni in 14,4 s |
| Camminata sul solo commit-graph | 0,19 | 1,51 milioni in 0,28 s |
| Ordine completo «figli prima dei genitori» dal commit-graph | 0,47 | 1,51 milioni in 0,71 s |

Oggi ogni commit viene decompresso una sola volta: `LogWalk::push` legge l'oggetto per la data, `next` lo ritrova
nella cache degli oggetti. Prendere le date dal commit-graph sposta la decompressione, non la toglie.

**Il passo 3 nella forma «date dal commit-graph» non fa guadagnare niente.**

### 5.2 CtrlGit con e senza commit-graph (M)

Due corse per caso fino a 500 000 righe, sulle due copie con l'indice di git aggiornato:

| | Apertura | 250 000 righe | 500 000 righe | Picco di heap |
|---|---|---|---|---|
| Senza commit-graph | 220–227 ms | 13 s | 24 s | 860–900 MB |
| Con commit-graph | 225–230 ms | 13 s | 24 s | 864–899 MB |

Identici: la camminata del grafo non usa il commit-graph (lo usano solo `rev_list` e `ahead_behind` in
`crates/ctrlgit-core/src/git/inproc_walk.rs`).

### 5.3 Anatomia di una pagina (M)

45 campioni di stack tra 250 000 e 500 000 righe; una pagina di 500 righe dura circa 22 ms.

- Il thread della storia lavora il **55 % del tempo**. Il resto è attesa: la pagina successiva parte solo quando la
  finestra ha aggiunto la precedente (`load_more_commits` e `apply_more_commits` in
  `crates/ctrlgit-ui/src/app/refresh.rs`).
- Del tempo in cui lavora: lettura e decodifica dei commit circa 40 %, anteprima della descrizione circa 12 %,
  disposizione delle corsie della pagina (`PageStart::lay_out`) circa 32 %, contabilità della lettura in anticipo
  (`page_len`, `misplaced`) circa 16 %.

### 5.4 La causa del rallentamento oltre le 500 000 righe (M)

40 campioni tra 800 000 e 1 milione di righe: in 17 il thread `ctrlgit-bg-refresh` rilegge tutta la storia e la
ridispone (`FullLayout::without_index`), mentre il thread delle pagine lavora solo in 11. Sono riletture complete
chieste da `misplaced`.

Nel kernel, nell'ordine di `git log`, ci sono 574 coppie in cui il genitore esce prima del figlio (date invertite):
495 entro 500 righe, 567 entro 10 000, **7 oltre le 10 000** che la lettura in anticipo (`MAX_LOOKAHEAD`) vede:

| Riga del figlio | Distanza dal genitore |
|---|---|
| 30 377 | 22 424 |
| 672 814 | 15 312 |
| 784 815 | 18 565 |
| 792 719 | 10 543 |
| 1 041 390 | 30 832 |
| 1 087 015 | 64 149 |
| 1 436 180 | 12 238 |

Ognuna fa rileggere e ridisporre tutte le righe caricate: per chi scorre, **una pausa di 13–30 s** in quel punto. Si
vede nei tempi: 250 000 righe ogni 11–13 s fino a 500 000, poi 29–32 s. La corsa fino a 1 milione di righe è
riproducibile: 85 s e 87 s.

Il piano di novembre (`PIANO_CARICAMENTO_STORIA.md`) contava 4 coppie lontane in 800 000 commit con il clone di
allora; il clone di oggi, con tutte le ref, ne ha 4 nelle prime 800 000 righe e 3 più in basso.

### 5.5 Le due forme del passo 3

- **3a, date dal commit-graph, stesso ordine di `git log`**: guadagno nullo (5.1). Da scartare come lavoro di
  velocità.
- **3b, ordine «figli prima dei genitori» dal commit-graph**: con l'ordine completo calcolato prima (0,71 s sul
  kernel) o con un limite di generazione per commit come Client O (prime righe in pochi ms), le pagine leggono solo il
  testo delle righe già ordinate. Spariscono le 7 riletture, la lettura in anticipo, `page_len`, `misplaced` e
  `children_before_parents`; il totale è noto; il testo si può decodificare su più thread, perché l'ordine non dipende
  più dalla lettura degli oggetti.

### 5.6 Rischi della forma 3b

- **Ordine.** Diventa quello di `git log --date-order` (che è anche quello di `git rev-list --date-order`). Oggi
  l'ordine è quello di `git log` più il riordino locale di `children_before_parents`, che non corrisponde a nessun
  comando git. Le due cose differiscono solo dove le date sono invertite o uguali al secondo. Il riferimento dei test
  (`logs_match_git` in `crates/ctrlgit-core/tests/inproc_vs_cli.rs`, QA11) diventa `--date-order`, e QA12 cambia la
  sua definizione di «lettura completa».
- **Il percorso con git resta com'è.** `--date-order` costa 1,06 s con commit-graph e 11,5 s senza per le prime 1000
  righe (3.3): la rilettura con git non può passarci senza perdere l'apertura veloce. I due percorsi daranno quindi un
  ordine diverso nei punti di date invertite.
- **Shallow, grafts, replace refs.** `walk_supported` (`inproc_state.rs:314-332`) li manda già a git; git stesso
  ignora il commit-graph in quei casi. Nessun cambiamento.
- **Commit-graph vecchio o parziale.** I commit più nuovi del file non ci sono: generazione «infinita» e lettura
  dall'oggetto. È corretto perché il file contiene sempre tutti gli antenati dei commit che contiene.
- **Split commit-graph.** gix legge le catene. Sul clone del kernel ne è comparsa una durante la prova dell'app, quasi
  certamente scritta dalla manutenzione automatica di git dopo la fetch in background (git 2.56; non verificato).
- **Generazioni v1 e v2**: valgono tutte e due per il limite. `core.commitGraph=false` va rispettato, come già fa
  `commit_graph_if_enabled`.
- **Windows.** gix tiene il file mappato: git gc e la manutenzione non riescono a sostituirlo finché è aperto. Va
  aperto a ogni lettura e lasciato subito; aprirlo costa meno di un millisecondo (M).
- **In-process spento**: resta il percorso con git di oggi.

### 5.7 Toglie davvero `Reload` e `misplaced`?

`misplaced`, la lettura in anticipo e `children_before_parents` spariscono **solo sul percorso in-process con un
commit-graph usabile**; il codice resta per git, per i repository senza commit-graph e per l'in-process spento.
`Reload` resta comunque per tre casi: la storia si è mossa (impronta diversa), uno stash basato su un commit della
pagina in modalità solo, un errore della lettura in-process.

## 6. Approfondimento sul passo 4 (modello a indice)

### 6.1 Le quattro decisioni

**Cerca nel grafo.**

| Opzione | Pro | Contro |
|---|---|---|
| a. Solo nelle righe con il testo in memoria | niente da fare | incoerente: dipende da dove si è scorso |
| b. `git log --grep/--author` a ogni ricerca (Client O) | semplice | circa 11 s a passata sul kernel; un processo a ricerca (antivirus); semantica diversa da oggi (hash, autore, email, data) |
| c. Scansione in-process di tutta la storia in background, risultati man mano, annullabile, stessa `CommitSearchQuery::matches` | stessa semantica; tutto il kernel in **3,45 s su 6 thread, 6,2 s su 3, 14,6 s su 1** (M); l'hash si trova subito nell'indice | uso di CPU durante la scansione |
| d. Come c, più una cache del testo su file temporaneo (Client N) | ricerche successive più veloci | un file da gestire e invalidare |

Consiglio: **c**; d solo se le misure su Windows lo chiedono.

**Segnaposto.** Un blocco di 256 righe si legge in **2–4 ms, 30 ms il primo** (M).

| Opzione | Pro | Contro |
|---|---|---|
| a. Grafo e hash sempre, autore, messaggio e data come segnaposto finché il blocco arriva; lettura in anticipo di due schermate per parte | il segnaposto si vede solo trascinando forte il cursore | un aspetto nuovo da disegnare e da testare |
| b. Leggere il blocco sul thread della finestra | niente segnaposto | 30 ms a freddo, di più con l'antivirus: viola R10.1 e R3.3 |
| c. Mostrare la data del commit-graph intanto | una colonna piena | è la data di commit, la colonna mostra quella d'autore: il valore cambierebbe sotto gli occhi |

Consiglio: **a**.

**Un indice per vista** (ambito, solo, silenziati, first-parent, filtro su ref).

| Opzione | Pro | Contro |
|---|---|---|
| a. L'indice si ricostruisce per ogni vista | ordine esattamente quello di git per quella vista; semplice | fino a 0,7 s sul kernel a ogni cambio (M per «tutto»), in background |
| b. Un indice di tutto più una maschera per vista | cambio di vista in decine di ms (S) | con date invertite l'ordine può differire da git per la vista |

Il filtro per percorso e la ricerca nel messaggio restano a pagine con git (semplificazione della storia). Consiglio:
**a**, b solo se il cambio di vista risulta lento.

**Senza commit-graph.**

| Opzione | Pro | Contro |
|---|---|---|
| a. Resta il modello a pagine, con il banner *Speed Up* che già offre di scriverlo (16,4 s sul kernel, M) | il modello a pagine serve comunque (git, filtro per percorso) | due modelli nel codice |
| b. Indice costruito leggendo tutti gli oggetti | un solo modello | circa 18 s sul kernel in sequenza (S: 12,3 µs × 1,51 milioni) |
| c. Scrivere il commit-graph senza chiedere | — | tocca il repository dell'utente: no |
| d. Ordine provvisorio per data e riordino dopo (Client O) | prima pittura subito | le righe si spostano sotto l'utente: no |

Consiglio: **a**.

### 6.2 Piano a fasi

Ogni fase si rilascia da sola.

| Fase | Contenuto | Taglia | Rischio |
|---|---|---|---|
| F1 | Ordine dal commit-graph (passo 3b): limite di generazione per commit per le prime righe, pagine che leggono il testo dall'indice, totale noto (sostituisce `rev-list --count` sul thread della finestra) | M | medio |
| F2 | Pagine in catena: la successiva letta in anticipo mentre si scorre, corsie in parallelo al testo, testo su 2–3 thread; vale anche per il modello a pagine | S–M | basso |
| F3 | Storia intera a blocchi: righe dall'indice, testo a blocchi con cache limitata, corsie con checkpoint, scorrimento logico oltre 600 000 righe, niente *Load more* per quella vista | L | alto (circa 60 punti del codice usano le righe) |
| F4 | *Cerca nel grafo* su tutta la storia (6.1, opzione c) | M | basso |
| F5 | Viste come indici propri (6.1, opzione a) | M | medio |
| F6 | Refresh: indice ricostruito in background (0,7 s sul kernel) o incrementale | S–M | medio |

Restano a pagine: i repository senza commit-graph, l'in-process spento, shallow, grafts, replace refs, il filtro per
percorso e la ricerca nel messaggio.

Schede della specifica: F1 tocca `graph.load-more` (regole e *Differs*), `graph.show` (ordine), QA11, QA12, RS4; F3
tocca `graph.show`, `graph.lanes`, `graph.select-commit`, `graph.find`, `settings.md` e QA24.

### 6.3 Che cosa vede l'utente

- **Resta uguale**: aspetto del grafo, corsie, colonne, menu, refresh dopo ogni azione, filtro per percorso e ricerca
  nel messaggio, e tutto sui repository piccoli.
- **Cambia dopo F1**: nessuna pausa scorrendo; dove le date sono invertite l'ordine diventa quello di
  `git log --date-order`.
- **Cambia dopo F3**: la barra di scorrimento copre tutta la storia e *Fine* porta alla radice; *Load more* e
  `initialLoadCommits` spariscono per quella vista; trascinando forte, il testo appare per qualche ms come
  segnaposto; la memoria non cresce più con la profondità.
- **Cambia dopo F4**: *Cerca nel grafo* trova anche nel passato, con i risultati che arrivano mentre cerca.

## 7. Il confronto onesto

Kernel, fino all'ultima riga:

| Configurazione | Tempo fino all'ultima riga | Memoria |
|---|---|---|
| Oggi | 1 milione di righe in 85–87 s (M); poi la rilettura con git, fermo a 1,25 milioni dopo 600 s (M) | 1,50–1,58 GB a 1 milione, due corse (M) |
| Con il passo 1 (ISO-8859-1 e ISO-8859-2, 3.2) | circa 3 min (S: 46 µs a riga più le 6 riletture rimaste dalla riga 672 814 in giù, circa 20 µs a riga ciascuna, tarate sugli 87 s a 1 milione; la prima, a 30 377 righe, costa poco) | circa 2,4 GB, picchi di 4,5–5 GB durante le riletture (S) |
| Passi 1 + 3b (F1) | circa 70 s, nessuna pausa (S) | picco uguale alla memoria in uso |
| Passi 1 + 2 + 3b + F2 | **25–35 s** (S: tolta l'attesa seriale e dimezzato il lavoro del thread) | **1,8–2,1 GB** (S: circa 1 570 byte a riga oggi; il passo 2 toglie 136 byte a riga nella parte sicura e 250–330 con gli hash compatti, secondo l'analisi d'impatto del piano 0.34; F1 toglie la contabilità della camminata, circa 50 byte) |
| Passo 4 completo (F3) | *Fine* in meno di 1 s (S) | **0,1–0,15 GB a ogni profondità** (S; coerente con i 95,5 MB di Client O e i 59 MiB di indice di Client N, misure loro) |

Per orientarsi (M): il 2024 comincia alla riga 264 000, il 2020 alla 618 000, il 2015 a 1 014 000, il 2010 a
1 331 000.

**Basta per l'uso reale?**

- **Per chi scorre, sì.** A pagine si caricano circa 20 000 righe al secondo, molto più di quanto scorra una persona;
  le sole pause sono le 7 riletture, che F1 toglie.
- **Per chi cerca, no.** *Cerca nel grafo* vede solo le righe caricate, e andare a un commit lontano costa quanto
  caricare tutto quello che c'è sopra: arrivare al 2015 resta circa 20 s anche dopo 1 + 2 + 3b + F2 (S). F4 serve in
  ogni caso; il modello a indice rende il salto istantaneo.

**Il passo 4 vale il suo rischio?**

- F1 e F2 sì, subito: rischio da basso a medio, guadagno misurato, e sono la base comune.
- F3 vale se resta l'obiettivo «il kernel fino in fondo in un attimo su macchine modeste»: qui sono 1,5 GB su 31, su
  un portatile Windows da 8 GB è il punto debole.
- Consiglio: decidere F3 dopo aver misurato F1 e F2, come milestone a parte.

## 8. Proposte in ordine

| # | Proposta | Taglia | Rischio | Specifica |
|---|---|---|---|---|
| 1 | Commit in ISO-8859-1 e ISO-8859-2 letti in-process come li converte git; ogni altra codifica a git commit per commit, senza far passare a git tutta la camminata (3.2) | S | basso | `graph.load-more`, QA9 |
| 2 | Righe compatte nel modello a pagine (`ObjectId`, autori condivisi, via il campo `Row.graph` mai letto, `hash_to_idx` senza `String`) | M | basso | QA24, R3.5 |
| 3 | Ordine «figli prima dei genitori» dal commit-graph (forma 3b, fase F1); la forma 3a da scartare | M | medio | `graph.load-more`, `graph.show`, QA11, QA12, RS4 |
| 3c | Pagine in catena (fase F2) | S–M | basso | `graph.load-more` |
| 4 | Modello a indice, fasi F3–F6, come milestone a parte | L | alto | `graph.*`, `settings.md`, QA24 |
