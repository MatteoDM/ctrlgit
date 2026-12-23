# Inventario riconciliato: chi usa le righe caricate del grafo

Dati di [`ANALISI_F1_F6.md`](../ANALISI_F1_F6.md). Scritto **prima** delle misure: i tempi citati qui non sono nuovi, e il
difetto D26 (date negative) è poi stato confermato con un test.

Codice: main a 3efb703d, solo letto: niente compilato, nessun test eseguito. Nasce da due elenchi fatti
da agenti che non si sono visti, A (164 punti, dal codice) e B (143, dal comportamento), con `casi-limite.md`. I numeri di riga e i nomi dei test sono
controllati da uno script contro il repository. I tempi citati vengono dal codice o dall'analisi del 17/12, non da misure.

**152 punti**: 146 dagli inventari e 6 mancati da tutti e due (N1-N6).

## L'ipotesi, una sola

- **Ogni fase è giudicata sopra le precedenti**: F1, poi F2, poi F3, F4, F5, F6.
- **F1** calcola l'ordine per la vista completa e per ogni altro insieme di punte: solo, rami silenziati, primo genitore,
  filtro su un ref. Le righe restano caricate a pagine, col testo. Restano come oggi: filtro per percorso, imbuto,
  repository shallow, con grafts o replace, SHA-256, letture in processo spente, e chi non ha un commit-graph.
- **F3** toglie dalla memoria le righe della sola vista completa. Solo, silenziati e primo genitore restano a pagine
  fino a **F5**, che dà loro lo stesso indice.
- **F6** pubblica i ref subito e l'indice dopo: per un tempo i due non vanno d'accordo.

Lettere: `=` stesso codice, stesso risultato; `C` cambia per progetto; `P` il meccanismo si perde nelle viste servite
(resta per le altre); `R` a rischio: si guasta **in silenzio** se nessuno ci pensa.

Regole usate per decidere fra A e B:

1. Ciò che è già `P` in una fase non si riconta dopo: vale `=`.
2. Un meccanismo delle pagine è `P` in F3 (vista completa) e `P` in F5 (le altre viste con indice).
3. F1 è `=` se il codice di oggi continua a dare la stessa risposta: le migliorie facoltative non contano.
4. Un guasto si conta una volta, dove nasce. Eccezione voluta: i menu che offrono azioni sono `R` in F6 uno per uno.
5. In F5 è `=` ciò che in solo o primo genitore già oggi si comporta così (per esempio un commit fuori dalla vista).

`ui/` = `crates/ctrlgit-ui/src/`, `core/` = `crates/ctrlgit-core/src/` (`core/tests/` = `crates/ctrlgit-core/tests/`).
I codici dei test (`t1`...) sono sciolti sotto la tabella; `—` = nessun test trovato.

## Tabella

### Lettura e ordine della storia

| id | file:riga | che cosa fa | F1 | F2 | F3 | F4 | F5 | F6 | test | scheda | da |
|---|---|---|---|---|---|---|---|---|---|---|---|
| P1 | `core/repo.rs:146` `core/git/gitdir.rs:452` | sceglie se rileggere tutto o solo lo stato, dall'impronta di HEAD e ref | R | = | R | = | = | R | t1 t2 | `repo.refresh` | A1, B20 |
| P2 | `core/repo.rs:105` | applica il solo stato di lavoro e tiene righe, cursore e limite | = | = | = | = | = | = | t3 t4 | `repo.refresh` | A2, B25 |
| P3 | `core/repo.rs:822` `:2507` | imbuto: righe trovate da git, al più max(limite, 2 000), senza cursore | = | = | = | = | = | = | t5 t6 | `graph.filter-search` | A3, B12, B13 |
| P4 | `core/repo.rs:832` `:1667` | sceglie le punte della camminata per ambito, sui ref di adesso | C | = | C | = | C | R | t7 t8 | `graph.show` | A4, B9 |
| P5 | `core/repo.rs:820` `core/git/inproc_state.rs:156` | primo genitore: cammina solo il primo genitore di ogni merge | R | = | = | = | C | C | t9 | `graph.first-parent` | A4, B10 |
| P6 | `core/repo.rs:844` | storia di un percorso con `git log --parents`, a pagine | = | C | = | = | = | = | t10 | `graph.path-filter` | A4, B11 |
| P7 | `core/repo.rs:960` `:1588` | in solo aggiunge gli stash fatti su un commit della pagina e ricomincia | C | = | = | = | C | C | t11 t12 | `graph.solo` | A5, A18, B8 |
| P8 | `core/repo.rs:972` `:1564` | ce ne sono altri? `has_more` e cursore dalla camminata lasciata a metà | C | C | P | = | P | = | t13 t14 | `graph.load-more` | A6, A16, B18 |
| P9 | `core/git/inproc_state.rs:117` `core/repo.rs:980` | legge testo e genitori di ogni commit e ne fa `Row` complete | C | C | C | C | = | C | t13 | `graph.show` | A7, A22, B1 |
| P10 | `core/repo.rs:1065` | nomi ed email degli autori, una copia sola per camminata | = | R | C | = | = | = | — | `graph.show` | A8, B23 |
| P11 | `core/repo.rs:1145` `:1454` | pagina successiva: riprende la camminata dal cursore | C | C | P | = | P | = | t15 t14 t16 | `graph.load-more` | A9, A14, B14 |
| P12 | `ui/app/refresh.rs:536` `core/repo.rs:1149` | storia mossa o pagina non aggiungibile: rilegge tutto col limite più grande | = | R | P | = | P | = | t17 t15 | `graph.load-more` | A29, B17 |
| P13 | `core/repo.rs:1174` `:1516` | legge 2 000-10 000 commit oltre e allunga la pagina per le date invertite | P | = | = | = | = | = | t18 t19 | `graph.load-more` | A10, A15, B16 |
| P14 | `core/repo.rs:1573` | figlio con il genitore già mostrato sopra: rilettura di tutto | P | = | = | = | = | = | t20 | `graph.load-more` | A17, B15 |
| P15 | `core/repo.rs:1608` | ordine delle righe: figli sopra i genitori, dentro la pagina letta | C | = | = | = | = | = | t21 | `graph.show` | A19, B2 |
| P16 | `core/repo.rs:1426` `:1720` | lettura in processo fallita: ricomincia con git, stesse righe e stesso ordine | R | = | R | = | = | = | t22 t13 t23 | `graph.load-more` | A13, B3 |
| P17 | `core/repo.rs:1259` `:1386` | prima pagina tenuta per 4 repository, 8 MiB l'una, e la sua chiave | R | = | C | = | C | C | t1 | `repo.refresh` | A11, A12, B19 |
| P18 | `core/repo.rs:1651` | toglie dalle righe i commit interni (indice, non tracciati) degli stash | R | = | R | = | R | = | t24 | `stash.list` | A20, B7 |
| P19 | `core/repo.rs:1720` `core/git/inproc_state.rs:337` | sceglie fra camminata in processo e git: shallow, grafts, replace, filtri | C | = | R | = | C | = | t25 t22 | `graph.show` | A21, A23, B4 |
| P20 | `core/repo.rs:1740` | commit appena fatti, HEAD staccato, rebase in corso: letti dagli oggetti | R | = | = | = | = | R | t3 | `graph.show` | A22, B5 |
| P21 | `core/repo.rs:1743` | ogni stash, anche oltre il primo, ha una riga | R | = | = | = | = | R | t24 | `stash.list` | A22, B6 |
| P22 | `core/git/inproc_state.rs:166` | testi in codifiche lasciate a git: un `git log --no-walk` per lettura | = | R | R | R | = | = | t26 | `graph.show` | A22, B21 |
| P23 | `core/git/inproc_state.rs:339` | da shallow a storia intera: si passa da git alla camminata in processo | R | = | R | = | = | R | t27 | `large-repo.fetch-full-history` | A23, B34 |
| P24 | `ui/app/large_repo.rs:136` | commit-graph scritto a repository aperto, da CtrlGit o dalla manutenzione | R | = | R | = | = | R | — | `large-repo.write-commit-graph` | A1, B35 |

### Refresh, pagine e stato della finestra

| id | file:riga | che cosa fa | F1 | F2 | F3 | F4 | F5 | F6 | test | scheda | da |
|---|---|---|---|---|---|---|---|---|---|---|---|
| P25 | `ui/app.rs:1481` `core/config.rs:1277` `ui/settings/appearance.rs:318` | `initialLoadCommits`: righe della prima lettura, limiti e testo dell'impostazione | = | = | C | = | C | = | t28 t29 t30 | `graph.load-more` | A24, A161, A162, B135 |
| P26 | `ui/app/refresh.rs:369` | refresh completo: rilegge quante righe erano caricate | C | = | C | = | = | C | t31 t1 | `repo.refresh` | A25, B24 |
| P27 | `ui/app/refresh.rs:423` | chiede una pagina; senza cursore o con una in volo alza il limite e rilegge | = | R | P | = | P | = | t28 | `graph.load-more` | A26, B29 |
| P28 | `ui/graph/canvas.rs:3111` `ui/app/graph_tab.rs:1819` | entro 12 righe dalla fine chiede altre 500 righe | = | C | P | = | P | = | t28 | `graph.load-more` | A30, A78, B29, B40 |
| P29 | `ui/graph/canvas.rs:3384` | ultima riga cliccabile *Load more commits...* | = | = | P | = | P | = | t28 | `graph.load-more` | A79, B39 |
| P30 | `ui/app/refresh.rs:484` `ui/app/messages.rs:945` | epoca delle righe: fa scadere pagine, ricerche e risposte in volo | = | R | R | R | R | R | t17 t32 | `graph.load-more` | A27, B27 |
| P31 | `ui/app/refresh.rs:506` | aggiunge la pagina in fondo alle righe e alza limite ed epoca | = | R | P | = | P | = | t28 | `graph.load-more` | A28, B30 |
| P32 | `ui/app/refresh.rs:550` | un panico durante la lettura è detto e si rilegge | = | = | R | R | = | R | t17 | `graph.load-more` | A29, B31 |
| P33 | `ui/app/refresh.rs:812` | corsie della pagina sul thread che la legge | = | C | P | = | P | = | t33 t34 | `graph.lanes` | A31, B43 |
| P34 | `ui/app/refresh.rs:859` `ui/graph/full_layout.rs:142` | mappa hash → riga, una `String` per riga | = | = | P | = | P | = | t35 t36 | `repo.refresh` | A32, A50, B28 |
| P35 | `ui/app/refresh.rs:861` `:898` | cammina da HEAD: quali righe, e il commit mostrato, sono nel suo ramo | = | = | C | = | R | C | t35 t37 t36 | `graph.commit-menu` | A33, A36, B28 |
| P36 | `ui/app/refresh.rs:879` | cerca i risultati di *Find* fra le righe nuove prima di mostrarle | = | = | P | R | = | C | t36 t35 t38 | `graph.find` | A34, B28, B122 |
| P37 | `ui/app/refresh.rs:889` `ui/graph/full_layout.rs:151` | dispone le corsie di tutte le righe sul thread del refresh | C | = | C | = | = | R | t36 t39 t35 t40 | `graph.lanes` | A35, A51, B28, B42 |
| P38 | `ui/app/messages.rs:935` | stato, righe, corsie e risposte nuove entrano insieme | = | = | R | = | = | R | t31 | `repo.refresh` | A37, B26 |
| P39 | `ui/app/messages.rs:1061` | con l'imbuto attivo ogni lettura completa seleziona la prima riga | = | = | = | = | = | = | t41 t42 | `graph.filter-search` | A38, B130 |
| P40 | `ui/app/graph_search.rs:53` `ui/app/refresh.rs:595` | entra ed esce da solo e primo genitore: rilegge con altre punte | = | = | R | = | C | = | t43 t44 | `graph.first-parent` | A149, B32, B136 |
| P41 | `ui/app/messages.rs:927` `:1043` | solo: la lettura è di un altro ramo, o il ramo o l'upstream è cambiato | = | = | = | = | C | R | t45 | `graph.solo` | B33 |
| P42 | `ui/app/refresh.rs:601` | fetch in background: se un ref si muove, refresh completo | = | = | = | = | = | R | — | `sync.background-fetch` | B143 |

### La selezione quando la storia cambia

| id | file:riga | che cosa fa | F1 | F2 | F3 | F4 | F5 | F6 | test | scheda | da |
|---|---|---|---|---|---|---|---|---|---|---|---|
| P43 | `ui/app/refresh.rs:122` `:267` | rebase fermo: tiene le righe di prima fino alla selezionata più 2 000 | = | = | R | = | = | R | t46 t47 | `graph.select-commit` | A39, A40, B71 |
| P44 | `ui/app/refresh.rs:153` `:162` | un selezionato c'è ancora? sì se è riga, stash, o oltre le righe caricate | C | = | R | = | R | R | t48 t49 t50 | `graph.select-commit` | A41, A42, B68 |
| P45 | `ui/app/refresh.rs:990` | distingue «spinto oltre l'ultima riga» da «sparito» con le righe che seguivano | P | = | = | = | = | = | t50 t49 | `graph.select-commit` | A43, B68 |
| P46 | `ui/app/refresh.rs:955` | la selezione va alla riga ora nel posto di quella sparita | R | = | C | = | = | R | t51 t52 t53 | `graph.select-commit` | A44, B70 |
| P47 | `ui/app/refresh.rs:1043` | trova la nuova versione di un commit riscritto: soggetto, data, autore uguali | = | = | R | = | = | R | t54 t55 | `commit.reword` | A45, B69 |
| P48 | `ui/app/repo_view.rs:195` | tornando su una scheda tiene i selezionati che ci sono ancora | = | = | R | = | R | R | t56 | `repo.switch-tab` | A46, B73 |
| P49 | `ui/app.rs:5815` | rifà il confronto quando arrivano altre righe dei selezionati | = | = | C | = | = | R | t57 t58 | `graph.select-commit` | A47, B65 |
| P50 | `ui/app/graph_tab.rs:91` | seleziona i commit fatti da un cherry-pick prima che siano righe | = | = | = | = | = | R | t57 t59 | `pick.cherry-pick` | A48, B67 |
| P51 | `ui/app/refresh.rs:149` `:249` | fatto il commit, seleziona HEAD al posto delle modifiche | = | = | = | = | = | R | t60 | `commit.create` | B72 |

### Corsie e identità delle righe

| id | file:riga | che cosa fa | F1 | F2 | F3 | F4 | F5 | F6 | test | scheda | da |
|---|---|---|---|---|---|---|---|---|---|---|---|
| P52 | `ui/graph/full_layout.rs:46` `ui/graph/canvas.rs:1949` `:2020` | riconosce le righe da indirizzo del buffer, lunghezza, primo e ultimo hash | = | = | R | = | C | R | t61 t62 t31 t32 | `graph.lanes` | A49, A60, A61, B27 |
| P53 | `ui/graph/canvas.rs:1930` `ui/graph/full_layout.rs:195` `:239` | da dove partono le corsie della pagina dopo, e il controllo che continuino | = | R | P | = | P | = | t33 t63 t34 | `graph.lanes` | A52, A53, A59, B43 |
| P54 | `ui/graph/lanes.rs:316` | linea tratteggiata dalla riga delle modifiche a HEAD, se HEAD è caricato | C | = | C | = | = | R | t64 t65 | `graph.lanes` | A54, B45 |
| P55 | `ui/graph/lanes.rs:349` | se la pagina porta l'HEAD atteso, ridispone tutto | C | R | P | = | P | = | t65 | `graph.lanes` | A55, B45 |
| P56 | `ui/graph/lanes.rs:77` `:358` | corsia di una riga da hash e genitori; aperta finché il genitore non arriva | = | = | C | = | C | = | t34 | `graph.lanes` | A56, B44 |
| P57 | `ui/graph/canvas.rs:2046` `ui/graph/lane_store.rs:387` | aggiunge in fondo corsie, mappa e ascendenza della pagina | = | C | P | = | P | = | t66 t34 | `graph.lanes` | A57, A62, B43 |
| P58 | `ui/graph/canvas.rs:3405` `ui/graph/lane_store.rs:422` `ui/graph/canvas.rs:3121` | prepara le corsie in vista; una riga senza corsia non è disegnata | = | = | R | = | = | = | t67 t68 t69 | `graph.lanes` | A58, A65, A83, B47 |
| P59 | `ui/graph/canvas.rs:3129` | porta in vista la corsia del commit raggiunto | = | = | C | = | = | R | t68 | `graph.lane-scroll` | A65, B48 |
| P60 | `ui/graph/canvas.rs:2092` | senza disposizione pronta, dispone tutto sul thread della finestra | = | = | R | = | = | = | t36 t35 | `graph.lanes` | A63, B28 |
| P61 | `ui/graph/canvas.rs:2537` | larghezza della colonna: la riga più larga fra quelle caricate | = | = | R | = | = | = | t70 | `graph.columns` | A64, B46 |

### Scorrimento e tastiera

| id | file:riga | che cosa fa | F1 | F2 | F3 | F4 | F5 | F6 | test | scheda | da |
|---|---|---|---|---|---|---|---|---|---|---|---|
| P62 | `ui/graph/canvas.rs:2836` `:3107` | barra: proporzionale alle righe caricate, più riga delle modifiche e *Load more* | = | = | C | = | C | = | t71 | `graph.show` | A66, B41 |
| P63 | `ui/graph/canvas.rs:3107` `:3063` | altezza e posizioni in `f32`, 28 punti a riga | = | = | R | = | = | = | t72 t73 | `graph.show` | A76, A77, B36 |
| P64 | `ui/graph/canvas.rs:1881` `:4652` | quale commit è in cima, da posizione / 28 | = | = | R | = | = | = | t74 | `repo.switch-tab` | A80, A81, B75 |
| P65 | `ui/graph/canvas.rs:2911` | la riga delle modifiche viene o va: la vista si sposta di 28 punti | = | = | R | = | = | = | t75 | `graph.show` | A70, B49 |
| P66 | `ui/graph/canvas.rs:2949` | salto animato in 0,2 s fino alla riga | = | = | R | = | = | = | — | `graph.select-commit` | A72 |
| P67 | `ui/graph/canvas.rs:2841` | senza righe dice *No commits to show* | = | = | R | = | R | = | t76 | `graph.show` | A67, B38 |
| P68 | `ui/graph/canvas.rs:2880` | scorre al commit chiesto: scansione delle righe a ogni fotogramma finché manca | = | = | R | = | C | R | t77 | `graph.select-commit` | A68, B80 |
| P69 | `ui/app.rs:2948` `:6397` | salto alla riga delle modifiche: va in cima senza cercare | = | = | = | = | = | = | — | `changes.show` | A69 |
| P70 | `ui/graph/canvas.rs:2928` | al ritorno rimette in cima lo stesso commit, cercandolo una pagina oltre | C | = | C | = | = | R | t78 t74 | `repo.switch-tab` | A71, B74 |
| P71 | `ui/graph/canvas.rs:2975` | frecce, PagSu/PagGiù, *Home*: da riga a riga | = | = | C | = | = | R | t72 t79 | `graph.select-commit` | A73, B60, B61 |
| P72 | `ui/graph/canvas.rs:3003` | *Fine* va all'ultima riga caricata | = | = | C | = | C | = | t71 | `graph.select-commit` | A74, B62 |
| P73 | `ui/graph/canvas.rs:3020` | Shift+freccia allunga l'intervallo di una riga | = | = | C | = | = | = | t80 | `graph.select-commit` | A75, B59 |
| P74 | `ui/graph/canvas.rs:2958` | arrivano commit in cima: nessuna compensazione, le righe scendono | = | = | = | = | = | R | — | `repo.refresh` | B50 |

### Disegno della riga

| id | file:riga | che cosa fa | F1 | F2 | F3 | F4 | F5 | F6 | test | scheda | da |
|---|---|---|---|---|---|---|---|---|---|---|---|
| P75 | `ui/graph/canvas.rs:3402` `:4294` `:4384` | disegna messaggio e autore dalla `Row` | = | = | C | = | = | = | t81 t82 | `graph.show` | A82, A88, A91, B37 |
| P76 | `ui/graph/canvas.rs:4125` | etichette di rami, tag e worktree, per hash | = | = | = | = | = | R | t83 t84 t85 | `graph.ref-labels` | A84, B51 |
| P77 | `ui/graph/canvas.rs:4229` | punto o avatar, da autore ed email | = | = | R | = | = | = | t86 | `graph.avatars` | A85, B54 |
| P78 | `ui/graph/canvas.rs:4251` | i primi 7 caratteri dell'hash | = | = | = | = | = | = | — | `graph.columns` | A86 |
| P79 | `ui/graph/canvas.rs:4269` `core/git/inproc_state.rs:140` | data mostrata: quella dell'autore, non quella dell'ordine | = | = | R | = | = | = | t87 t23 | `graph.columns` | A87, B22 |
| P80 | `ui/graph/canvas.rs:4315` | chiede a git la firma delle righe disegnate, 128 per volta | = | = | R | = | = | = | t88 | `graph.show` | A89, B52 |
| P81 | `ui/graph/canvas.rs:4362` | segno della CI su HEAD e punte disegnate | = | = | = | = | = | = | t89 | `ci.marks` | A90, B53 |
| P82 | `ui/graph/canvas.rs:4414` | con *Find* aperto attenua le righe fuori dall'insieme dei trovati | = | = | R | R | = | = | t41 | `graph.find` | A92, B126 |

### Selezione, intervalli e salti

| id | file:riga | che cosa fa | F1 | F2 | F3 | F4 | F5 | F6 | test | scheda | da |
|---|---|---|---|---|---|---|---|---|---|---|---|
| P83 | `ui/graph/canvas.rs:3431` | clic, Ctrl+clic, doppio clic e Invio: per hash | = | = | = | = | = | = | t90 t81 t91 t80 | `graph.select-commit` | A93, B55, B57, B63 |
| P84 | `ui/graph/canvas.rs:2447` `ui/app/graph_tab.rs:1518` | Shift+clic: i commit fra due righe nella storia del più nuovo | C | = | R | = | = | = | t91 t92 t90 | `graph.select-commit` | A94, A95, B58 |
| P85 | `ui/graph/canvas.rs:2425` | righe dei selezionati; chi non è caricato è saltato in silenzio | = | = | R | = | R | R | t93 | `graph.commit-menu` | A96, B100 |
| P86 | `ui/graph/canvas.rs:2396` | confronta e copia gli hash nell'ordine delle righe | C | = | C | = | = | = | t94 t95 | `compare.two-commits` | A110, B103, B104 |
| P87 | `ui/app.rs:5847` | dettagli di più commit: più nuovo e più vecchio per numero di riga | C | = | C | = | = | R | t91 t58 | `compare.two-commits` | A97, B64 |
| P88 | `ui/app.rs:5729` | il commit da raggiungere è già fra le righe? hash o prefisso | C | = | C | = | C | R | t77 t96 | `graph.select-commit` | A98, B78 |
| P89 | `ui/app.rs:5746` | conta con `rev-list --count --all` quante righe servono | P | = | = | = | = | = | t96 t77 | `graph.load-more` | A100, B78, B79 |
| P90 | `ui/app.rs:5771` | legge le pagine fino al commit più 150 | C | R | P | = | P | = | t77 | `graph.load-more` | A101, B79 |
| P91 | `ui/app/actions.rs:96` | barra laterale: clic su ramo, tag, worktree, stash seleziona e raggiunge | C | = | C | = | C | R | t97 | `graph.select-commit` | A104, B82 |
| P92 | `ui/app/reflog_view.rs:986` | reflog: clic su una voce e *View in Commit Graph* | C | = | C | = | = | R | t98 t99 | `reflog.view-in-graph` | A104, B83, B84 |
| P93 | `ui/app/graph_tab.rs:39` `ui/app/code_search.rs:161` | blame e *Search Code*: clic sul commit lo raggiunge nel grafo | C | = | C | = | = | = | t100 | `history.blame` | A104, B88, B89 |
| P94 | `ui/app/bisect.rs:96` | bisect: ogni passo seleziona e raggiunge il commit da provare | C | = | C | = | = | R | t101 | `bisect.view` | A104, B90 |
| P95 | `ui/app.rs:5735` | stash senza riga: porta al commit su cui è fatto, se caricato | = | = | C | = | R | = | — | `stash.list` | A99, B81 |
| P96 | `ui/app/diffs.rs:639` `ui/app/range_diff.rs:102` | *Show in Graph* da storia del file e Range-Diff: seleziona senza caricare pagine | = | = | C | = | = | = | — | `history.file-history` | A102, B85, B86 |
| P97 | `ui/app/graph_tab.rs:443` | clic sul genitore nei dettagli: seleziona, la vista non si muove | = | = | = | = | = | = | t102 | `diff.show` | A103, B87 |
| P98 | `ui/app/bisect.rs:57` | *Finish and Show in Graph*: seleziona senza scorrere | = | = | = | = | = | = | t101 | `bisect.stop` | A105, B91 |
| P99 | `ui/app.rs:5072` | legge in anticipo i dettagli delle 4 righe vicine | = | = | C | = | = | = | — | `diff.show` | A106, B66 |
| P100 | `ui/app/actions.rs:1332` `ui/app/graph_tab.rs:1499` | *Canc* e *Drop Commits*: tutti i selezionati, per hash | = | = | = | = | = | = | t103 t104 | `rebase.drop-commits` | A107, B105 |

### Menu del commit, trascinamento, esportazione

| id | file:riga | che cosa fa | F1 | F2 | F3 | F4 | F5 | F6 | test | scheda | da |
|---|---|---|---|---|---|---|---|---|---|---|---|
| P101 | `ui/graph/canvas.rs:2279` | menu di più commit: tutti sul ramo? c'è un merge? | = | = | C | = | = | R | t93 | `graph.commit-menu` | A108, B102 |
| P102 | `ui/graph/canvas.rs:1977` | il commit è sul ramo di HEAD? righe, poi git su un thread | = | = | C | = | R | R | t105 | `graph.commit-menu` | A114, B92 |
| P103 | `ui/graph/canvas.rs:3626` `:3771` | *Drop*, *Edit message*, rebase, fixup: solo sul ramo, merge esclusi | = | = | C | = | R | R | t106 t107 t108 | `rebase.drop-commits` | A115, B97, B98 |
| P104 | `ui/graph/canvas.rs:3586` | *Fast-forward* a questo commit o al remoto; offerto anche nel dubbio | = | = | C | = | = | R | t109 | `branch.fast-forward` | A113, B93, B94 |
| P105 | `ui/graph/canvas.rs:3545` | *Check Out* del remoto, nascosto se il ramo lo contiene già | = | = | C | = | = | = | — | `branch.track-remote` | A112, B95 |
| P106 | `ui/graph/canvas.rs:3670` | *Merge into* e *Rebase onto*, non offerti se già contenuto | = | = | C | = | = | R | t106 | `merge.into-current` | A116, B96 |
| P107 | `ui/graph/canvas.rs:2337` | *Squash* solo se ogni selezionato è il primo genitore del precedente | = | = | C | = | = | = | t93 | `graph.commit-menu` | A109, B101 |
| P108 | `ui/graph/canvas.rs:3507` | *Open Commit in Diff Tool*: passa i genitori della riga | = | = | C | = | = | = | t110 | `diff.open-in-diff-tool` | A111 |
| P109 | `ui/graph/canvas.rs:3688` | *Revert ...*: cerca un merge fra tutte le righe, a ogni fotogramma | = | = | R | = | = | = | t111 | `pick.revert` | A117, B99 |
| P110 | `ui/graph/canvas.rs:3903` | *Copy Subject*: il soggetto della riga | = | = | R | = | = | = | t112 | `graph.commit-menu` | A118, B107 |
| P111 | `ui/graph/canvas.rs:3581` | voci che passano solo l'hash: reset, ramo, tag, confronti, bisect, copia | = | = | = | = | = | = | t112 | `graph.commit-menu` | A119, B108 |
| P112 | `ui/graph/canvas.rs:4184` `ui/app/graph_tab.rs:1699` | un punto su un altro: squash o fixup, soggetti dalle righe | = | = | R | = | = | R | t113 | `rebase.squash-commits` | A120, A121, B111 |
| P113 | `ui/app/graph_tab.rs:1650` `ui/app.rs:2349` | *Export Commit As Patch*: nome del file e nota sui merge dalla riga | = | = | R | = | = | = | t114 | `patch.export` | A122, A123, B110 |
| P114 | `ui/app/code_search.rs:59` | *Search Code*: il commit selezionato se è fra le righe, altrimenti HEAD | = | = | C | = | = | R | t100 | `history.search-code` | A124, B132 |
| P115 | `ui/app/code_search.rs:89` | *Search Code*: soggetto del commit nel titolo | = | = | R | = | = | = | t100 | `history.search-code` | A125, B133 |
| P116 | `ui/graph/canvas.rs:3451` | il menu aperto resta sul suo commit quando le righe si spostano | = | = | = | = | = | = | t115 | `graph.commit-menu` | B109 |

### Chi è nel ramo di chi

| id | file:riga | che cosa fa | F1 | F2 | F3 | F4 | F5 | F6 | test | scheda | da |
|---|---|---|---|---|---|---|---|---|---|---|---|
| P117 | `ui/graph/canvas.rs:1963` `ui/branch_menu.rs:378` | X è nella storia di Y? cammina i genitori; ignoto oltre le righe | = | R | C | = | R | R | t62 t116 t105 | `graph.commit-menu` | A126, A127, B92 |
| P118 | `ui/branch_menu.rs:488` `:649` | insieme raggiungibile da HEAD e risposte tenute, per numero di riga | = | = | C | = | C | R | t117 t118 | `branch.drag-and-drop` | A128, A130 |
| P119 | `ui/branch_menu.rs:596` `:624` | prova il «no» con i commit oltre le righe | = | = | P | = | P | = | t119 t120 | `branch.drag-and-drop` | A129, B115 |
| P120 | `ui/branch_menu.rs:614` | col filtro per percorso non prova mai il «no» | = | = | = | = | = | = | t121 | `branch.drag-and-drop` | A129, B116 |
| P121 | `ui/branch_menu.rs:2135` `ui/app.rs:6281` `ui/graph/canvas.rs:567` | menu di un ramo locale, nel grafo e nella barra: voci secondo la relazione | = | = | C | = | = | R | t122 t109 | `branch.fast-forward` | A131, A132, A133, B112 |
| P122 | `ui/branch_menu.rs:963` | menu di un ramo remoto: come sopra | = | = | C | = | = | R | t122 t109 | `branch.fast-forward` | A131, A134, B113 |
| P123 | `ui/branch_menu.rs:1517` `ui/app/actions.rs:798` | ramo su ramo: dietro, davanti, divergenti; se ignoto lo chiede a git | = | = | C | = | = | R | t120 t123 | `branch.drag-and-drop` | A135, A136, B114 |
| P124 | `ui/app/actions.rs:1320` | palette: *Drop Selected Commits* spento se un selezionato non è sul ramo | = | = | C | = | = | R | t124 | `app.command-palette` | A137, B119 |
| P125 | `ui/inspector/mod.rs:592` | dettagli: riscrittura offerta se sul ramo; ignoto vale sì | = | = | C | = | = | R | t125 t126 | `commit.reword` | A138, B117 |
| P126 | `ui/inspector/mod.rs:423` | dettagli: la risposta ignota si richiede a ogni pagina aggiunta | = | = | P | = | P | = | t127 t126 | `commit.reword` | A139, B118 |

### Ricerca nel grafo

| id | file:riga | che cosa fa | F1 | F2 | F3 | F4 | F5 | F6 | test | scheda | da |
|---|---|---|---|---|---|---|---|---|---|---|---|
| P127 | `ui/app/graph_search.rs:178` | *Find*: cerca in tutte le righe caricate, sul thread della finestra | = | = | R | C | C | = | t128 t41 | `graph.find` | A140, B120 |
| P128 | `ui/app/graph_search.rs:195` | *Find*: scrivere seleziona il primo trovato | = | = | = | R | = | = | t128 t41 | `graph.find` | A140, B123 |
| P129 | `ui/app/graph_search.rs:155` `:220` | *Find*: di una pagina aggiunta cerca solo le righe nuove | = | = | P | = | P | = | t32 | `graph.find` | A141, A142, B121 |
| P130 | `ui/app/graph_search.rs:209` | *Find*: ritrova quale risultato è il selezionato | = | = | = | C | = | = | t38 | `graph.find` | A143, B122 |
| P131 | `ui/app/graph_search.rs:230` | *Find*: avanti e indietro in tondo fra i trovati | = | = | = | R | = | = | t41 | `graph.find` | A144, B124 |
| P132 | `ui/app/graph_search.rs:315` | imbuto: numero di righe, con «+» se ce ne sono altre | = | = | = | = | = | = | t41 | `graph.filter-search` | A145, B129 |
| P133 | `ui/app/graph_search.rs:327` | *Find*: «1 of 2» e *No results* sui soli caricati | = | = | R | C | = | = | t41 | `graph.find` | A146, B125 |
| P134 | `ui/app/graph_search.rs:414` `core/repo.rs:2460` | *Find*: confronta hash, soggetto, autore, email, data dell'autore | = | = | R | C | = | = | t128 t23 t129 | `graph.find` | A147, B22, B127 |
| P135 | `ui/app/repo_view.rs:310` | *Find*: al ritorno su una scheda si rifà senza selezionare il primo | = | = | C | R | = | = | t130 | `repo.switch-tab` | A155, B128 |
| P136 | `ui/app/graph_search.rs:382` | accende o spegne il filtro per percorso: azzera la selezione e rilegge | = | = | R | = | = | = | t10 t131 | `graph.path-filter` | A148, B131 |

### Schede dei repository, rapporto, Compare

| id | file:riga | che cosa fa | F1 | F2 | F3 | F4 | F5 | F6 | test | scheda | da |
|---|---|---|---|---|---|---|---|---|---|---|---|
| P137 | `ui/app/repo_tabs.rs:921` | lasciando una scheda tiene lo stato di 16 repository, se poco caricati | = | = | R | = | C | C | t132 t133 | `repo.switch-tab` | A150, B77 |
| P138 | `ui/app/repo_tabs.rs:1114` | tornando mostra subito lo stato tenuto, poi lo rivalida | = | = | C | = | C | R | t132 t133 | `repo.switch-tab` | A152, B77 |
| P139 | `ui/app/repo_tabs.rs:1070` | tornando chiede tante righe quante ce n'erano | = | = | P | = | P | = | t74 t56 | `repo.switch-tab` | A151, B76 |
| P140 | `ui/app/repo_tabs.rs:1131` | prima lettura di un repository aperto | C | = | C | = | = | = | t134 t13 | `repo.open` | A153, B1 |
| P141 | `ui/app/repo_view.rs:240` | tiene posizione, limite, selezione e àncora della scheda | = | = | C | = | = | = | t130 t56 | `repo.switch-tab` | A154, B76 |
| P142 | `ui/app/perf_report.rs:429` `:1106` | rapporto: ricorda e rimette limite, cima e selezione | = | = | C | = | = | = | t135 t136 | `large-repo.performance-report` | A156, A160, B140 |
| P143 | `ui/app/perf_report.rs:571` | rapporto: misura l'apertura fino al grafo disegnato | C | = | R | = | = | R | t135 | `large-repo.performance-report` | A157, B137 |
| P144 | `ui/app/perf_report.rs:602` | rapporto: scorre il grafo per punti e misura i fotogrammi | = | R | R | = | = | = | t135 | `large-repo.performance-report` | A158, B138 |
| P145 | `ui/app/perf_report.rs:1061` | rapporto: «N commits loaded» | = | = | R | = | = | = | t137 | `large-repo.performance-report` | A159, B139 |
| P146 | `ui/app/ref_picker.rs:139` | Compare: propone 25 righe, o fino a 60 trovate fra le caricate | = | = | R | C | = | = | — | `compare.pick-revisions` | A163, A164, B134 |

### Punti mancati da tutti e due

| id | file:riga | che cosa fa | F1 | F2 | F3 | F4 | F5 | F6 | test | scheda | da |
|---|---|---|---|---|---|---|---|---|---|---|---|
| P147 | `ui/app/perf_report.rs:560` | rapporto: fra una misura e l'altra aspetta che nessuna pagina sia in volo | = | R | = | = | = | R | — | `large-repo.performance-report` | N1 |
| P148 | `ui/app/repo_tabs.rs:987` `core/git/inproc.rs:214` | lasciando una scheda butta letture e prima pagina del repository | = | = | R | = | = | = | — | `repo.switch-tab` | N2 |
| P149 | `ui/settings/large_repos.rs:214` | impostazioni: «the graph walk it» detto del commit-graph | C | = | = | = | = | = | — | `large-repo.write-commit-graph` | N3 |
| P150 | `core/types.rs:784` | il contratto: `rows: Vec<Row>`, `has_more`, `history` in `RepoState` | = | = | C | = | = | = | t13 | `graph.show` | N4 |
| P151 | `ui/app/repo_windows.rs:284` | cambio di repository: ogni campo dell'app va detto chiuso o tenuto | = | = | C | C | = | C | — | `repo.switch-tab` | N5 |
| P152 | `ui/app/e2e_tests/graph.rs` `core/tests/history_pages.rs` | prove e misure che leggono `rows`, `has_more`, `commit_limit`, pagine | C | = | C | = | = | = | — | `graph.load-more` | N6 |

### I test

Un test nominato passa dal punto; non sempre controlla proprio quel dettaglio (vedi *I punti senza test*).

- `t1` `a_full_refresh_of_an_unchanged_history_does_not_walk_it_again`
- `t2` `idle_refresh_runs_no_git_and_stashes_need_no_rev_list`
- `t3` `e2e_incremental_refresh_picks_up_external_edits_and_commits`
- `t4` `working_tree_edits_are_incremental_and_new_commits_rebuild_history`
- `t5` `a_message_search_has_no_cursor_and_the_end_of_the_history_none_either`
- `t6` `test_search_filter_branch_and_message`
- `t7` `a_muted_scope_walks_the_branches_there_are_now_not_the_ones_it_was_chosen_on`
- `t8` `e2e_a_branch_deleted_while_another_is_hidden_leaves_the_graph_whole`
- `t9` `a_first_parent_history_gives_git_log_first_parent_and_its_pages_the_full_reads`
- `t10` `e2e_graph_path_filter_isolates_commits_and_renders_dashed_lines`
- `t11` `in_solo_mode_a_stash_based_on_a_commit_of_the_page_reads_the_history_again`
- `t12` `solo_mode_shows_the_stashes_made_on_its_history`
- `t13` `pages_give_the_rows_of_a_full_read_in_process_and_with_git`
- `t14` `a_page_that_takes_in_everything_read_still_knows_there_are_more_commits`
- `t15` `a_page_of_a_history_that_moved_reads_it_again`
- `t16` `a_page_read_in_process_starts_no_git_and_one_read_by_git_skips_what_is_shown`
- `t17` `e2e_a_panic_reading_a_page_of_the_history_is_said_and_the_rows_are_read_again`
- `t18` `reading_ahead_the_same_history_loads_in_pages_without_a_full_read`
- `t19` `a_commit_dated_before_its_parent_stays_in_the_page_of_the_parent`
- `t20` `a_child_further_from_its_parent_than_the_lookahead_reads_the_history_again`
- `t21` `pages_of_a_history_full_of_commits_dated_before_their_parents_are_those_of_a_full_read`
- `t22` `graph_load_more__a_failed_in_process_read_past_the_first_page_reads_on_with_git`
- `t23` `graph_log_matches_git`
- `t24` `every_stash_is_in_the_graph_however_many_there_are`
- `t25` `turning_in_process_reads_off_sends_refresh_conflict_and_ref_reads_through_git`
- `t26` `graph_load_more__a_commit_in_another_encoding_is_read_by_git_alone_and_the_walk_goes_on`
- `t27` `a_shallow_clone_has_its_last_commits_until_the_full_history_is_fetched`
- `t28` `e2e_scrolling_to_the_end_of_the_graph_appends_pages_without_reading_the_history_again`
- `t29` `up_to_fifty_thousand_commits_can_be_loaded_at_first`
- `t30` `settings_open__every_setting_is_on_the_page_the_reference_names_with_its_key_in_a_tooltip`
- `t31` `e2e_graph_is_laid_out_again_after_every_history_reload`
- `t32` `e2e_the_graph_search_searches_only_the_commits_appended_and_finds_what_searching_all_finds`
- `t33` `a_page_laid_out_ahead_is_taken_and_draws_what_the_canvas_would`
- `t34` `rows_appended_in_pages_get_the_layouts_of_laying_out_all_at_once`
- `t35` `a_full_state_read_again_comes_with_whether_the_commit_shown_is_on_head`
- `t36` `e2e_a_history_read_again_is_drawn_with_the_layout_made_by_the_thread_that_read_it`
- `t37` `e2e_a_history_read_again_comes_with_whether_the_commit_shown_is_on_head`
- `t38` `e2e_graph_search_follows_a_rewritten_history`
- `t39` `a_layout_made_ahead_is_taken_and_draws_what_the_canvas_would`
- `t40` `every_row_is_rebuilt_as_laid_out_whatever_the_history_and_options`
- `t41` `e2e_graph_search_highlights_matching_commits_and_steps_through_them`
- `t42` `e2e_a_repository_left_filtered_is_read_filtered_on_the_way_back`
- `t43` `e2e_the_graph_shows_the_first_parent_history_from_the_view_menu_and_the_palette`
- `t44` `e2e_solo_mode_lays_out_only_the_branch`
- `t45` `e2e_solo_mode_ends_when_the_branch_is_deleted`
- `t46` `rebase_drop_commits__a_refresh_in_the_middle_keeps_the_selection_in_its_place`
- `t47` `graph_select_commit__one_selected_while_a_rebase_is_stopped_is_followed_to_its_new_version`
- `t48` `a_vanished_selection_goes_to_the_new_version_or_to_the_row_in_its_place`
- `t49` `e2e_deleting_the_branch_of_a_deep_selected_commit_selects_the_row_in_its_place`
- `t50` `e2e_a_deep_selection_stays_on_its_commit_when_commits_arrive_on_top`
- `t51` `graph_select_commit__a_selection_made_while_a_rebase_is_stopped_goes_to_the_next_row`
- `t52` `e2e_dropping_the_selected_stash_selects_the_row_in_its_place_without_moving`
- `t53` `a_drop_of_commits_made_in_the_same_second_selects_the_row_in_their_place`
- `t54` `graph_select_commit__two_commits_alike_are_followed_each_to_its_own_version`
- `t55` `e2e_a_reworded_commit_stays_selected_in_its_new_version`
- `t56` `e2e_back_on_a_repository_deep_in_its_history_the_same_commit_is_selected`
- `t57` `pick_cherry_pick__the_commits_made_while_another_repository_is_shown_never_replace_a_later_selection`
- `t58` `pick_cherry_pick__e2e_the_panel_compares_the_commits_made`
- `t59` `pick_cherry_pick__e2e_the_commits_made_are_selected_and_counted`
- `t60` `e2e_a_stash_applied_or_popped_shows_the_changes_without_moving_the_graph`
- `t61` `a_layout_made_for_other_rows_or_settings_is_never_drawn`
- `t62` `the_graphs_answers_follow_the_rows_appended_read_again_and_head`
- `t63` `a_page_laid_out_from_other_lanes_rows_or_stashes_is_never_drawn`
- `t64` `the_working_tree_line_is_dashed_down_to_head_in_its_lane_colour`
- `t65` `the_working_tree_row_waiting_for_head_lays_everything_out_again_when_it_comes`
- `t66` `a_tail_is_appended_only_to_the_store_as_it_was_made_from`
- `t67` `rows_outside_the_last_rebuilt_ones_are_not_given`
- `t68` `e2e_graph_lanes_past_the_column_scroll_sideways`
- `t69` `e2e_graph_rows_paint_only_the_lanes_inside_the_graph_column`
- `t70` `many_stashes_widen_the_lanes_column_up_to_half_of_the_view`
- `t71` `e2e_end_selects_the_last_row_loaded`
- `t72` `e2e_arrow_keys_move_through_the_graph`
- `t73` `graph_show__e2e_a_frame_draws_what_is_on_screen_whatever_the_repository`
- `t74` `e2e_back_on_a_repository_the_graph_shows_the_same_commit_at_the_top`
- `t75` `e2e_the_changes_row_coming_or_going_leaves_the_commits_in_place`
- `t76` `e2e_an_empty_graph_says_why`
- `t77` `e2e_selecting_a_commit_past_the_loaded_rows_loads_the_pages_up_to_it`
- `t78` `e2e_back_on_a_repository_whose_top_commit_is_gone_the_graph_loads_one_page_more`
- `t79` `e2e_holding_an_arrow_key_reads_one_commit_at_a_time`
- `t80` `e2e_shift_arrows_select_a_range_and_enter_opens_the_commit`
- `t81` `e2e_graph_selects_a_commit_row`
- `t82` `e2e_lists_show_the_title_and_the_rest_of_the_message_after_it`
- `t83` `e2e_a_collapsed_branch_tag_column_still_shows_that_a_commit_has_labels`
- `t84` `e2e_a_hidden_branch_checked_out_keeps_its_label_in_the_graph`
- `t85` `test_update_cache_immediately_detects_new_branches`
- `t86` `e2e_commits_show_their_author_avatar_and_settings_turn_it_off`
- `t87` `e2e_a_narrow_date_column_drops_the_year_of_this_years_commits`
- `t88` `e2e_signed_commit_displays_verified_badge_in_graph_and_details`
- `t89` `e2e_ci_status_marks_the_branch_tips_the_pushed_branches_and_the_pull_requests`
- `t90` `e2e_shift_click_starts_from_the_commit_clicked_after_new_commits_arrive`
- `t91` `e2e_shift_click_selects_the_history_and_ctrl_click_compares_any_two_commits`
- `t92` `a_shift_click_range_keeps_only_the_history_of_the_newer_commit`
- `t93` `graph_commit_menu__e2e_several_commits_selected_offer_only_what_acts_on_them_all`
- `t94` `two_compared_commits_go_from_the_older_to_the_newer`
- `t95` `graph_commit_menu__copy_hashes_with_a_stash_selected_copies_its_id_too`
- `t96` `graph_load_more__e2e_selecting_a_commit_not_loaded_counts_on_a_thread`
- `t97` `e2e_the_sidebar_rows_are_reached_with_the_arrows_and_enter_checks_out`
- `t98` `e2e_reflog_explorer`
- `t99` `e2e_the_reflog_list_follows_an_arrow_key_held_down`
- `t100` `e2e_search_code_finds_the_lines_of_a_commit_from_the_palette_and_the_commit_menu`
- `t101` `e2e_bisect_finds_the_commit_that_broke_it`
- `t102` `e2e_commit_details_show_people_dates_refs_and_parents`
- `t103` `e2e_delete_drops_commits_only_when_the_graph_has_the_keys`
- `t104` `fd_drop_a_shift_click_range_with_delete`
- `t105` `e2e_the_menu_of_a_deep_row_knows_whether_it_is_on_head`
- `t106` `graph_commit_menu__has_only_what_acts_on_the_commit`
- `t107` `e2e_instant_squash_and_autosquash`
- `t108` `e2e_drop_is_not_offered_while_a_stash_apply_left_conflicts`
- `t109` `e2e_branch_menu_fast_forwards_and_rebases_the_current_branch`
- `t110` `e2e_open_in_diff_tool_from_the_menus_and_the_palette`
- `t111` `e2e_reverting_a_merge_asks_which_parent_to_keep`
- `t112` `graph_commit_menu__e2e_copy_commit_message_copies_the_whole_message`
- `t113` `e2e_a_commit_dropped_on_another_is_squashed_or_fixed_up_only_when_chosen`
- `t114` `e2e_export_import_patch_and_archive`
- `t115` `e2e_a_commit_menu_acts_on_its_commit_when_commits_arrive_on_top`
- `t116` `an_ancestry_walk_going_on_over_each_page_appended_answers_as_walking_all_the_rows`
- `t117` `the_rows_reachable_gone_on_over_each_page_answer_as_is_ancestor_over_the_rows_so_far`
- `t118` `the_graphs_answers_are_the_rows_and_each_pair_is_walked_once_for_the_rows`
- `t119` `the_rows_say_no_only_where_the_whole_history_does`
- `t120` `branch_drag_and_drop__branches_diverged_atop_a_history_longer_than_the_page_are_said_diverged`
- `t121` `branch_drag_and_drop__a_history_filtered_by_path_never_proves_two_branches_diverged`
- `t122` `e2e_graph_branch_label_menu_renames_the_branch`
- `t123` `branch_drag_and_drop__tips_past_the_page_are_placed_by_git_on_a_thread`
- `t124` `e2e_the_palette_drops_the_selected_commits_and_says_why_it_cannot`
- `t125` `whether_the_commit_is_on_head_follows_the_commit_head_and_rows`
- `t126` `e2e_whether_a_commit_off_head_is_on_head_goes_on_over_each_page_without_walking_all_again`
- `t127` `whether_the_commit_is_on_head_is_kept_or_asked_again_over_rows_appended`
- `t128` `the_graph_search_takes_the_hits_found_ahead_only_for_its_query_and_rows`
- `t129` `test_commit_search_query_quoted_and_rerere_and_gpgsign_config`
- `t130` `e2e_each_repository_keeps_its_own_searches_drafts_and_comparison`
- `t131` `e2e_context_menu_filter_graph_by_file`
- `t132` `e2e_returning_to_a_repository_shows_it_at_once_and_picks_up_new_commits`
- `t133` `e2e_a_returning_repository_whose_cache_hid_other_refs_is_read_again`
- `t134` `e2e_graph_is_drawn_after_reopening_a_repository`
- `t135` `e2e_the_performance_report_measures_and_changes_nothing_in_the_repository`
- `t136` `e2e_a_switch_stops_the_performance_report_and_gives_the_view_back`
- `t137` `large_repo_performance_report__the_window_shows_each_measure_as_a_table_row`

## (a) Conteggi per fase

| fase | = | C | P | R | toccati |
|---|---|---|---|---|---|
| F1 | 112 | 26 | 4 | 10 | 40 |
| F2 | 133 | 7 | 0 | 12 | 19 |
| F3 | 35 | 53 | 18 | 46 | 117 |
| F4 | 137 | 7 | 0 | 8 | 15 |
| F5 | 105 | 19 | 17 | 11 | 47 |
| F6 | 92 | 9 | 0 | 51 | 60 |

- Uguali in tutte le fasi: 14 (P2, P3, P39, P69, P78, P81, P83, P97, P98, P100, P111, P116, P120, P132).
- Toccati da almeno una fase: 138.
- I numeri di A e di B non si confrontano con questi: B giudicava F1 solo per la vista completa, A ogni fase per conto suo.

## (b) Le differenze fra A e B

- Punti con tutti e due e stesso giudizio in ogni fase: 18.
- Solo in A: 5. Solo in B: 5, più 4 fuori tema.
- Con giudizi diversi in almeno una fase: 117 punti, 266 giudizi (F1 45, F2 29, F3 58, F4 24, F5 58, F6 52).
- Deciso come B 130 volte, come A 78, come una parte di tutti e due 37, come nessuno dei due 21.
- Giudizio concorde ma cambiato qui: 1 (P13); altri per le regole 1 e 2, segnati *concordi*.

Molte differenze vengono dalle ipotesi, non dal codice: le regole 1-5 le chiudono. Quelle di merito hanno il file:riga.

### Solo in A

| punto | da | decisione | lettere | motivo |
|---|---|---|---|---|
| P66 | A72 | punto vero | ==R=== | Vero, mancato da B: passa per tutte le posizioni intermedie. |
| P69 | A69 | punto vero | ====== | Vero, mancato da B: usa solo la riga 0. |
| P78 | A86 | punto vero | ====== | Vero, mancato da B: l'hash è anche nell'indice. |
| P108 | A111 | punto vero | ==C=== | Vero, mancato da B. A lo dava senza test: c'è (e2e_tests/external_tools.rs:110). |
| P118 | A128, A130 | punto vero | ==C=CR | Vero come codice; B lo vede solo dai menu. F2: `rows_appended` già regge più pagine di fila. F6: l'unica guardia è `rows_walked() <= rows.len()` (branch_menu.rs:757): con due indici non basta: R. Corretto: F2 =C→=, F6 CR→R. |

### Solo in B

| punto | da | decisione | lettere | motivo |
|---|---|---|---|---|
| P41 | B33 | punto vero | ====CR | Vero, mancato da A: la guardia di messages.rs:927 butta le letture chieste per un altro solo. F6: l'indice arriva da un'altra strada e deve averla. |
| P42 | B143 | punto vero | =====R | Vero, mancato da A: non legge righe, ma è l'innesco più frequente. F2, F3, F5: conseguenze già contate in P12, P26, P17. Corretto: F2 R→=, F3 R→=, F5 R→=. |
| P51 | B72 | punto vero | =====R | Vero, mancato da A: `select_commit_in_graph(head)` va per hash, la riga può non esserci ancora. |
| P74 | B50 | punto vero | =====R | Vero, mancato da A. F3: l'àncora è una miglioria facoltativa. F6: lo spostamento arriva dopo, a refresh già detto finito. Corretto: F3 C→=. |
| P116 | B109 | punto vero | ====== | Vero, mancato da A: l'identità del menu è l'hash, e c'è un test. F6: le righe si spostano dopo, il menu no: uguale; lo spostamento è in P74. Corretto: F6 R→=. |
| — | B56 | fuori tema | — | dettagli di un commit letti per hash (`app.rs:5718`): non usa le righe; il salto è in P88 |
| — | B106 | fuori tema | — | riscrittura del messaggio, rebase, autosquash: piano letto da git per hash (`app.rs:3747`); A lo esclude con lo stesso motivo |
| — | B141 | fuori tema | — | bisect, editor del rebase e storia di un file: elenchi propri letti da git (`bisect_panel.rs:358`); A li esclude |
| — | B142 | fuori tema | — | *Open Commit* e *Copy Commit Link* dalla palette: solo l'hash selezionato o HEAD (`commit_links.rs:56`) |

Altri punti di B che A nomina solo dentro un altro (B5, B6, B21, B31, B35) sono nella tabella qui sotto. Doppioni
interni: A24, A161 e A162 sono la stessa impostazione (P25); A131 e A132 chiamano i menu di A133 e A134.

### Mancati da tutti e due

| punto | id | lettere | motivo |
|---|---|---|---|
| P147 | N1 | =R===R | F2: `more_commits_epoch.is_none()`: con la catena aspetta ogni volta. F6: non sa dell'indice in background. |
| P148 | N2 | ==R=== | `forget_repository` chiama `forget_first_page`: se l'indice sta lì, si perde a ogni cambio di scheda. |
| P149 | N3 | C===== | Oggi falso per le letture in processo; con F1 diventa vero. Anche USER_GUIDE.md:1047 e large-repo.md:227. |
| P150 | N4 | ==C=== | Se il tipo cambia il compilatore elenca i lettori; con segnaposto a testo vuoto molti R di F3 restano muti. Nessuno serializza lo stato. |
| P151 | N5 | ==CC=C | A lo esclude come «nome simile»: vero oggi, ma indice, blocchi e scansione sono campi nuovi. Il compilatore avvisa. |
| P152 | N6 | C=C=== | Circa 340 righe in 29 file, le misure comprese (`bench_history_pages.rs`, `e2e_tests/bench.rs`): fuori dagli elenchi di A e B, ma è lavoro. |

Cercati e lasciati fuori:

- **Accessibilità**: le righe non hanno un nome accessibile; ce l'hanno etichette, segno della CI e firma
  (canvas.rs:492, 657, 4349), che dipendono da ciò che è disegnato: P76, P80, P81.
- `test_trace.rs` e le sue chiamate (refresh.rs:438-455, canvas.rs:3114): solo nei test, vedi N6.
- `get_commits` (core/repo.rs:1827): pubblica, chiamata solo dai test.
- `apps/ctrlgit`, la barra di stato, la barra in alto, le scorciatoie: non leggono righe.
- Il watcher (core/watcher.rs:137): non guarda `objects/info`; è la stessa causa di P1.

### Giudizi divergenti

In *fasi*: lettere di A / lettere di B → decisione. Più lettere = più punti di quell'elenco, giudicati diversamente.

| punto | da | fasi | motivo |
|---|---|---|---|
| P1 | A1, B20 | F3 C/R→R; F4 R/=→=; F5 C/=→=; F6 C/R→R | F3: l'impronta non ha né `commit-graph` né `shallow` (gitdir.rs:452-470; neppure watcher.rs:137 li guarda): guasto muto, R. F4: la scansione guarda l'epoca, vedi P30. F5: riguarda i ref, non la vista. F6: `config` ed elenco dei tag remoti la muovono senza muovere la storia. |
| P2 | A2, B25 | F6 =/R→= | F6: `apply_working` non tocca righe né HEAD: non può mescolare due indici. |
| P3 | A3, B12, B13 | F3 =/=R→=; F4 C/=→= | F3: il rischio di tenere due modelli è contato in P19. F4: il codice dell'imbuto non cambia; va detto nella scheda che cerca anche nel corpo del messaggio e *Find* no. |
| P4 | A4, B9 | F1 C/=→C; F3 C/R→C; F6 C/R→R | F1: l'ordine si calcola per ogni insieme di punte (ipotesi). F3: B giudica solo e silenziati, che restano a pagine fino a F5; per la vista completa cambia. F6: la camminata rilegge i ref da sé (inproc_state.rs:77) dopo `parsed_refs`: oggi una finestra di millisecondi, in F6 quanto dura l'indice. |
| P5 | A4, B10 | F1 C/=→R; F3 C/R→= | F1: con `--first-parent` git dà due ordini, con e senza commit-graph (casi-limite, E: 14 storie su 48). F3: resta a pagine fino a F5. |
| P6 | A4, B11 | F1 C/=→=; F2 =/C→C; F3 C/R→=; F5 C/=→=; F6 C/=→= | F3: rischio contato in P19. F2: una pagina in anticipo qui è un `git log --skip` che rifà la camminata: da decidere se chiederla. A4 parla delle punte: vale P4. F1, F5, F6: il percorso non avrà un indice. |
| P7 | A5, A18, B8 | F1 C/=→C; F3 CP/=→=; F6 =/C→C | F1: anche solo ha l'ordine (ipotesi), il genitore si cerca lì. F3: solo resta a pagine fino a F5. F6: uno stash fatto o tolto cambia le punte dell'indice di solo. |
| P8 | A6, A16, B18 | F2 =C/=→C; F5 =/C→P | F2: il cursore è uno solo e si prende con `take()` (refresh.rs:434). F5: niente pagine neppure in solo e primo genitore (regola 2). |
| P9 | A7, A22, B1 | F4 =C/=→C; F5 =/C→=; F6 =C/C→C | F4: la scansione legge lo stesso testo, senza fare righe. F5: stesso codice di F3; le punte sono in P4. F6: si leggono solo i commit nuovi. |
| P10 | A8, B23 | F5 R/=→= | F5: il testo dei blocchi è per commit, non per vista: nessuna copia in più. |
| P11 | A9, A14, B14 | F2 CR/C→C; F5 =C/C→P; F6 =C/C→= | F2: il rischio della pagina da buttare è in P12. F5: regola 2. F6: per la vista intera non c'è più nulla da riprendere (regola 1). |
| P12 | A29, B17 | F1 C/=→=; F2 C/R→R; F3 P/C→P; concordi: F5 =→P, F6 C→= | F1: stesso codice, solo più raro. F2: con una pagina già in volo la richiesta dopo ricade nella rilettura intera (refresh.rs:431). F6: regola 1. F3, F5: P: senza pagine non c'è rilettura (regola 2). |
| P14 | A17, B15 | F2 =/R→=; F5 =/P→=; concordi: F3 P→= | F2: la pagina in volo è contata in P12. F3, F5: già persa in F1 (regola 1). |
| P15 | A19, B2 | F1 P/C→C; F3 P/C→= | F1: la funzione resta per chi non ha indice, ma l'ordine mostrato cambia, anche a sole date uguali (casi-limite, E: 17 storie su 48). F3: già cambiato in F1. |
| P16 | A13, B3 | F1 R/P→R; F3 R/P→R; F5 =/P→= | F1: la promessa «stesso ordine» (graph.md:79) non è persa per forza: `git log --date-order` dà la stessa regola (casi-limite, 34). F3: il ripiego deve rimettere pagine e `has_more`. F5: come F3. |
| P17 | A11, A12, B19 | F1 CR/R→R; F5 CR/C→C; F6 =C/C→C | F1: `FirstPageKey` (repo.rs:1216) non dice con quale ordine è stata letta. F5: la mappa è per repository (repo.rs:1300): una vista scaccia l'altra, costo e non errore: C. F6: è il posto dell'indice. |
| P19 | A21, A23, B4 | F1 C/=→C; F3 CR/R→R; F5 =C/R→C; F6 =R/=→= | F1: stessa condizione per l'indice. F3: qui nasce il rischio «due modelli di righe nella finestra», contato solo qui. F5: ogni ramo diventa una vista con indice. F6: un `replace` nuovo muove `refs/`, quindi si ripassa di qui. |
| P20 | A22, B5 | F1 C/R→R; F2 C/=→=; F3 C/R→=; F4 C/=→=; F5 =/R→=; F6 =/R→R | F1: non sono nel commit-graph (casi-limite, B): vanno uniti all'ordine. A li nomina e giudica C: manca un commit senza avviso, quindi R. F3, F5: stessa unione di F1. F2, F4: niente di suo. F6: il commit c'è, l'indice non ancora: R. |
| P21 | A22, B6 | F1 C/R→R; F2 C/=→=; F3 C/R→=; F4 C/=→=; F5 =/R→=; F6 =/R→R | F1: gli stash oltre `stash@{0}` non sono nel file. F3, F5: stessa unione di F1. F2, F4: niente di suo. F6: come P20. |
| P22 | A22, B21 | F1 C/=→=; F2 C/R→R; F3 C/R→R; F4 C/R→R | A non lo separa. `texts_from_git` parte una volta per chiamata: conta quante chiamate fa ogni fase. F1: legge gli stessi testi. F2, F3, F4: lo fa più volte: R. |
| P23 | A23, B34 | F1 C/R→R | F1: A guarda la condizione, che cambia; il guasto è l'ordine che cambia a vista aperta. |
| P24 | A1, B35 | F3 C/R→R; F4 R/=→=; F5 C/=→=; F6 C/R→R | A lo nomina dentro A1. F3: come F1, più il cambio di modello. F4, F5: niente di suo. F6: file riscritto mentre lo si legge (casi-limite, 22 e C). |
| P25 | A24, A161, A162, B135 | F1 =C/=→=; F3 CP/R→C; F5 =/R→C | F1: resta il numero di righe lette col testo (regola 3). F3: C e non P: vale ancora per le viste a pagine; il testo «parsed and rendered» va riscritto. F5: vale per ancora meno viste. |
| P26 | A25, B24 | F2 =/C→=; F4 C/=→=; F5 C/=→= | F2: stesso codice, solo più veloce. F4: la ricerca nel refresh è in P36. F5: l'ambito è già un parametro. |
| P27 | A26, B29 | F1 C/=→=; F2 R/C→R; F5 =/C→P; F6 R/=→= | F1: il cursore cambia nel core, non qui. F2: `busy` → cursore `None` → rilettura di tutto (refresh.rs:431, 453). F5: regola 2. F6: regola 1. |
| P28 | A30, A78, B29, B40 | F5 =/CP→P | F5: regola 2. B29 riguarda la funzione chiamata, P27. |
| P29 | A79, B39 | F2 R/=→=; F5 =/P→P | F2: la riga c'è finché `has_more`, come oggi; il clic con una pagina in volo già oggi non fa nulla (graph_tab.rs:1820). F5: regola 2. |
| P30 | A27, B27 | F2 C/R→R; F3 P/R→R; F4 =/R→R; F6 C/R→R | F2: ogni pagina aggiunta alza l'epoca (refresh.rs:531) e butta quella dopo, già in volo (488): muto. F3: non P: senza pagine la guardia serve ai blocchi. F4: serve alla scansione. F5, F6: un numero solo non distingue viste né ref da indice. |
| P31 | A28, B30 | F2 C/R→R; F6 =/R→=; concordi: F5 =→P | F2: `rows.extend` non controlla che la pagina continui le righe (513): fuori ordine non dà errore, R. F5: regola 2. F6: regola 1. |
| P32 | A29, B31 | F1 C/=→=; F2 C/R→=; F3 P/R→R; F4 =/R→R; F6 C/R→R | F2: stesso codice; il messaggio esce per una lettura non chiesta, ma la rilettura è giusta. F3, F4, F6: thread nuovi, che devono rispondere anche in panico (QA43). F1: niente di suo. |
| P33 | A31, B43 | F3 P/C→P; concordi: F5 =→P | F3: P: le sostituiscono le corsie dall'indice, P37. F5: regola 2. |
| P34 | A32, A50, B28 | F1 C/=→=; F2 =/R→=; F3 P/C→P; F4 =/C→=; F6 =C/C→=; concordi: F5 =→P | F1: le righe caricate restano un `Vec`, la mappa serve uguale. F2: la pagina in anticipo è in P53. F4: niente di suo. F5: regola 2. F6: regola 1. F3: P: posizione dall'indice. |
| P35 | A33, A36, B28 | F2 =/R→=; F4 =/C→=; F5 R/=→R; F6 =C/C→C | F5: B28 non lo separa: l'indice di solo può non contenere HEAD, e «assente» letto come «no» è muto. F2, F4: niente di suo. F6: rifatta a ogni indice. |
| P36 | A34, B28, B122 | F2 =/=R→=; F3 P/C→P; F4 C/CR→R | F3: il testo non è più tutto lì: P. F4: ogni ref mosso, anche dal fetch ogni 5 minuti, farebbe ripartire la scansione intera: R. F6: bastano i commit nuovi. F2: vedi P53. |
| P37 | A35, A51, B28, B42 | F1 C/=C→C; F2 =/=R→=; F4 =/=C→=; F5 C/=→=; F6 C/CR→R | F1: disegno diverso dove cambia l'ordine. F5: stesso codice su un altro indice. F6: i checkpoint sotto la prima riga mossa vanno rifatti: se non lo sono, nessuno lo dice. F2, F4: niente di suo. |
| P38 | A37, B26 | F3 C/R→R; F4 C/=→=; F5 C/=→=; F6 C/R→R | F3: oggi è uno scambio solo; indice, testo e corsie separati si mescolano in silenzio: R. F4: in P36. F5: in P30. F6: ref nuovi su righe vecchie. |
| P40 | A149, B32, B136 | F3 C/R→R; F6 C/=→= | F3: si passa da indice a pagine e ritorno: `commit_limit` e posizione non hanno più lo stesso senso. F6: quali viste rifare è in P17. |
| P43 | A39, A40, B71 | F3 C/R→R | F3: tiene righe con il testo (`rows.take`, refresh.rs:290): con un indice serve anche il testo di allora, che la cache può aver tolto: R. |
| P44 | A41, A42, B68 | F1 =C/C→C; F3 CR/C→R; F5 R/C→R | F1: assenza dall'ordine = sparito, certa. F3: `!new_state.has_more` vale «sparito» (refresh.rs:164): con `has_more` falso ogni riga non in memoria lo sembra: R. F5: nascosto non è sparito. |
| P45 | A43, B68 | F1 P/C→P; F3 P/C→=; F5 R/C→=; F6 =/R→= | F1: superfluo con l'ordine intero; resta senza indice. Dopo: regola 1; il resto di B68 è in P44. F3, F5, F6: già persa in F1. |
| P47 | A45, B69 | F1 R/=→= | F1: vecchie e nuove righe hanno la stessa regola d'ordine, e fra due uguali contano la posizione relativa e la distanza: la risposta resta. |
| P48 | A46, B73 | F1 =/C→=; F3 R/C→R | F1: il codice continua a rispondere come oggi (regola 3). F3: `|| repo.has_more` (repo_view.rs:217) diventa falso: R. |
| P50 | A48, B67 | F3 C/=→=; F5 R/=→= | F3: già oggi li seleziona prima delle righe: uguale. F5: in un ramo nascosto già oggi non hanno riga. |
| P52 | A49, A60, A61, B27 | F2 =/R→=; F3 CR/R→R; F4 =/R→=; F5 C/R→C | B lo conta solo nell'epoca (P30), che è un'altra guardia: F2 e F4 non lo toccano. F3: senza `Vec` unico l'indirizzo non dice nulla e la lunghezza è costante. F5: la chiave deve dire la vista: non ha l'ambito (canvas.rs:2025). |
| P53 | A52, A53, A59, B43 | F2 CR/C→R; F3 P/C→P; concordi: F5 =→P | F2: `page_start` dà `None` finché la pagina prima non è disegnata (canvas.rs:1933): ricade sul thread della finestra, muto: R. F5: regola 2. F3: P: niente catena. |
| P54 | A54, B45 | F2 =/R→=; F5 R/=→= | F2: B lo conta per l'arrivo di HEAD, in P55. F5: in solo già oggi HEAD può mancare e la linea non c'è. |
| P55 | A55, B45 | F1 P/C→C; F3 P/C→P; F6 =/R→=; concordi: F5 =→P | F1: C e non P: le righe arrivano ancora a pagine; con la posizione di HEAD la linea si può tirare subito. F6: vedi P54. F3, F5: P: niente pagine (regola 2). |
| P56 | A56, B44 | F1 C/=→=; F6 C/=→= | F1: codice uguale, il disegno diverso è contato in P37. F6: idem. |
| P57 | A57, A62, B43 | F3 CP/C→P; F6 =C/=→=; concordi: F5 =→P | F3: P: `LaneStore::append` resta per le viste a pagine; il riempimento a tratti è in P37. F5: regola 2. F6: regola 1. |
| P58 | A58, A65, A83, B47 | F3 C/=→R | F3: tutti e due dicono «cambia» o «uguale». Ma `else { continue }` sta prima di `allocate_exact_size` (3405-3413): la riga saltata non occupa spazio e quelle sotto salgono: R. |
| P59 | A65, B48 | F3 C/R→C; F6 =/R→R | F3: senza corsia la richiesta resta in attesa (non si azzera): arriva dopo, non sbaglia. F6: è un numero di riga. |
| P60 | A63, B28 | F1 R/=→=; F2 =/R→=; F3 R/C→R; F4 =/C→=; F5 R/=→=; F6 R/C→= | F1: con F1 le righe caricate sono quelle di oggi: uguale. F3: ripiego muto su 1,5 milioni di righe. F5, F6: stessa causa di F3. F4: niente di suo. F2: la pagina è in P53. |
| P61 | A64, B46 | F5 C/=→= | F5: stesso codice sul massimo della vista, come oggi. |
| P62 | A66, B41 | F1 C/=→=; F6 R/=→= | F1: dire il totale è facoltativo (regola 3). F6: già oggi un refresh cambia il numero di righe. |
| P63 | A76, A77, B36 | F3 CR/R→R | F3: 2^24 / 28 = 599 186 righe: oltre, le posizioni non sono esatte, senza errori: R. |
| P64 | A80, A81, B75 | F6 =/R→= | F6: si calcola sulle righe mostrate in quel momento: come oggi. |
| P68 | A68, B80 | F1 C/=→=; F3 C/R→R; F5 R/C→C | F1: le pagine fino alla posizione sono in P90; qui niente cambia. F3: scansione per prefisso di 1,5 milioni di righe se resta com'è: R. F5: già oggi il salto a un commit nascosto non arriva: dirlo è un cambio. |
| P70 | A71, B74 | F5 R/=→= | F5: assente dalla vista: già oggi resta la posizione lasciata. |
| P71 | A73, B60, B61 | F3 C/=C→C; F6 R/=R→R | F3: *Home* resta la prima riga; le altre leggono l'hash per posizione. F6: *Home* non rischia nulla, le frecce sì. |
| P73 | A75, B59 | F3 C/R→C | F3: il costo di rifare il tratto a ogni tasto è di P84. |
| P75 | A82, A88, A91, B37 | F2 =C/=→= | F2: le righe entrano col testo, come oggi: niente segnaposto. |
| P79 | A87, B22 | F1 =/R→=; F4 =/R→= | F1: il testo della pagina si legge ancora dall'oggetto, e con lui la data dell'autore. F4: contato in P134. |
| P81 | A90, B53 | F3 =/R→= | F3: le richieste sono già a gruppi di 8, uno al secondo, da ciò che è in vista (app/ci_status.rs:18-20). |
| P82 | A92, B126 | F3 R/=→R; F4 C/R→R; F6 R/=→= | F3: ciò che non è nell'insieme è attenuato, anche se mai cercato: R. F4: serve un terzo stato, «non ancora cercato». F6: stessa causa di F4. |
| P84 | A94, A95, B58 | F1 CR/C→C; F3 CR/R→R; F5 R/=→=; F6 =/R→= | F1: fra le stesse due righe possono stare altri commit, ma tutti veri: C. F3: due scansioni di tutte le righe e un tratto senza limite sul thread della finestra. F5: àncora fuori vista = solo il cliccato, già oggi. F6: l'azione porta hash, risolti nello stesso fotogramma. |
| P85 | A96, B100 | F1 C/=→=; F6 =/R→R | F1: l'ordine di cherry-pick e revert lo decide git (ops/replay.rs:456). F6: `filter(row.hash == hash)` salta la riga se mappa e righe non combaciano. |
| P86 | A110, B103, B104 | F1 R/C→C | F1: fra commit parenti il figlio resta sopra, quindi il verso è giusto; cambia solo fra commit senza parentela: C, non R. |
| P87 | A97, B64 | F1 R/C→C | F1: come P86. |
| P88 | A98, B78 | F5 R/C→C | F5: già oggi un commit nascosto non è trovato e carica pagine inutili: distinguerlo è un cambio. |
| P89 | A100, B78, B79 | F1 P/C→P; F3 P/CP→=; F5 P/C→=; F6 =/=R→= | F1: la posizione è nota in ogni vista con ordine: git non serve. Resta per percorso e senza indice. Dopo: regola 1. F6: in P88. F3, F5: già persa in F1. |
| P90 | A101, B79 | F2 R/=→R; concordi: F5 C→P | F2: con una pagina in volo ricade nella rilettura intera (P27). F5: regola 2. |
| P91 | A104, B82 | F5 R/C→C | F5: un ramo nascosto già oggi non è raggiunto: va detto. |
| P92 | A104, B83, B84 | F5 R/=→=; F6 R/=R→R | F5: un commit perso non è in nessuna vista, come oggi. F6: vale per *View in Commit Graph* di un commit nuovo; una voce persa (B84) non cambia. |
| P93 | A104, B88, B89 | F5 R/=→=; F6 R/=→= | F5: come oggi. F6: arrivano a commit vecchi, che l'indice vecchio ha. |
| P94 | A104, B90 | F5 R/=→= | F5: come oggi. |
| P95 | A99, B81 | F1 =/C→= | F1: il codice guarda le righe caricate: uguale (regola 3). |
| P96 | A102, B85, B86 | F1 C/=→=; F5 R/=→= | F1: il difetto resta, finché non si chiama il caricamento. F5: come oggi. |
| P97 | A103, B87 | F3 R/=→=; F5 R/=→= | F3, F5: la vista già oggi non si muove, neppure a commit caricato: il difetto resta, non nasce. |
| P98 | A105, B91 | F1 C/=→=; F3 R/=→=; F5 R/=→= | Come P97: nessuna fase lo tocca se nessuno cambia la chiamata. F1, F3, F5: A lo dice a rischio perché il commit può essere lontano, ma già oggi la vista non si muove. |
| P100 | A107, B105 | F3 R/=→=; F5 R/=→=; F6 =/R→= | F3, F6: agisce su ciò che è selezionato; la selezione sbagliata è contata dove nasce, P46 e P47. F5: commit nascosti ma selezionati: già oggi. |
| P101 | A108, B102 | F5 R/=→=; concordi: F6 =→R | F5: se le righe non sanno, chiede a git (canvas.rs:1977). F6: tutti e due «uguale», ma è la stessa domanda di P102: un HEAD o un indice vecchio la sbaglia. Cambiato in R. |
| P102 | A114, B92 | F1 C/=→=; F6 =/R→R | F1: la domanda si fa ancora alle righe caricate (regola 3). F6: la risposta viene dall'indice vecchio: R. |
| P103 | A115, B97, B98 | F5 R/=R→R; F6 R/=→R | F5: se l'indice di primo genitore tiene un genitore solo, un merge non si riconosce più. F6: come P102, fixup compreso. |
| P104 | A113, B93, B94 | F5 R/=→= | F5: nelle viste «non si sa» già oggi vale «offerto»; il rischio di leggere «assente» come «no» è in P117. |
| P105 | A112, B95 | F5 R/=→= | F5: nel dubbio la voce c'è, come oggi. |
| P106 | A116, B96 | F5 R/=→=; F6 =/R→R | F5: come P104. F6: la risposta viene da un indice vecchio. |
| P107 | A109, B101 | F1 R/=→=; F5 =/R→= | F1: in una catena di primi genitori l'ordine è uno solo, qualunque sia la regola a pari data. F5: i genitori sono riscritti solo col filtro per percorso, che resta a pagine. |
| P109 | A117, B99 | F3 C/R→R | F3: `repo.rows.iter()` a menu aperto (3691): con 1,5 milioni di righe non dà errore, rallenta: R. |
| P112 | A120, A121, B111 | F6 =R/R→R | F6: la domanda usa gli hash presi al trascinamento; sbagliata può essere la riga su cui si lascia. |
| P113 | A122, A123, B110 | F3 CR/R→R | F3: soggetto vuoto e merge non riconosciuto non danno errore. |
| P114 | A124, B132 | F5 R/=→=; F6 =/R→R | F5: come oggi in solo. F6: selezionato ma non ancora nell'indice: cerca in HEAD. |
| P117 | A126, A127, B92 | F2 =R/=→R; F6 =C/R→R | B lo conta nei gesti, non qui: è il posto del rischio F5 per tutti i menu. F2: fra pagina aggiunta e disegno costruisce una mappa intera (canvas.rs:1968). F6: risponde l'indice vecchio, muto. |
| P119 | A129, B115 | F5 R/=→P | F5: con l'indice della vista non serve; resta per le viste a pagine (regola 2). |
| P120 | A129, B116 | F3 P/R→=; concordi: F5 R→= | F3, F5: il percorso resta a pagine con lo stesso codice, e un test lo guarda. |
| P121 | A131, A132, A133, B112 | F5 R/=→=; F6 =R/R→R | F5: `None` = offerte tutte, già oggi in solo; il rischio è in P117. F6: relazione di prima. |
| P122 | A131, A134, B113 | F5 R/=→=; F6 =R/R→R | Come P121. F5, F6: stessi motivi. |
| P123 | A135, A136, B114 | F5 R/=→=; F6 =R/R→R | F5: ignoto → git, come oggi. F6: la punta nuova non è ancora nell'indice. |
| P124 | A137, B119 | F5 R/=→=; F6 =/R→R | F5: ignoto = offerto, come oggi. F6: come P103. |
| P125 | A138, B117 | F5 R/=→=; F6 =/R→R | F5: ignoto = offerto, come oggi. F6: la risposta tenuta è dell'indice vecchio. |
| P126 | A139, B118 | F2 C/R→=; concordi: F5 =→P | F2: l'epoca avanza pagina per pagina anche con due pagine nello stesso fotogramma (refresh.rs:530-533): uguale. F5: regola 2. |
| P127 | A140, B120 | F1 C/=→=; F5 C/=→C; F6 =/R→= | F1: l'ordine è già contato in P15. F5: la scansione segue i commit della vista. F6: in P36. |
| P128 | A140, B123 | F1 C/=→=; F4 C/R→R; F5 C/=→=; concordi: F3 R→= | F3: stessa causa di P127. F4: un trovato più in alto può arrivare dopo. F1, F5: niente di suo. |
| P129 | A141, A142, B121 | F2 =C/=→=; F4 CP/P→=; concordi: F5 =→P | F2: `get_or_insert` tiene il primo punto non cercato: regge più pagine. F4: già persa in F3 (regola 1). F5: regola 2. |
| P130 | A143, B122 | F3 =/C→=; F4 C/R→C; concordi: F6 C→= | F3, F6: cerca per hash fra i trovati: uguale; la rilettura è in P36. F4: da rifare a ogni arrivo di risultati. |
| P131 | A144, B124 | F1 C/=→=; F3 C/=→= | F1: l'ordine è in P15. F3: il salto è in P68. |
| P132 | A145, B129 | F3 R/=→= | F3: l'imbuto resta un elenco di `Row` (P19). |
| P134 | A147, B22, B127 | F1 =/=R→=; F3 R/=R→R; F4 C/=R→C | F1: vedi P79. F3: con testo vuoto trova solo per hash, e `until:` con data 0 trova tutto. F4: `matches` resta, la fonte cambia; `since:` e `until:` vogliono la data dell'autore. |
| P136 | A148, B131 | F5 C/=→= | F5: il percorso resta a pagine: niente di nuovo. |
| P137 | A150, B77 | F6 C/R→C | F6: l'indice vecchio mostrato al ritorno è in P138. |
| P138 | A152, B77 | F3 C/R→C | F3: la memoria è in P137. |
| P139 | A151, B76 | F1 =/C→=; concordi: F5 =→P | F1: stesso codice, stesse righe (regola 3). F5: regola 2. |
| P140 | A153, B1 | F2 =/C→=; F6 =/C→=; concordi: F5 C→= | F1: l'ordine si calcola prima della prima riga. F2: il testo è in P9. F5, F6: ambito già parametro; indice nuovo in P26. |
| P141 | A154, B76 | F1 =/C→=; F3 C/P→C | F1: come P139. F3: resta la posizione, il limite no. |
| P143 | A157, B137 | F3 C/R→R; F6 C/R→R | F3: aspetta solo `is_refreshing` (perf_report.rs:581): il numero esce bello anche con soli segnaposto: R. F6: come F3, con l'indice. |
| P144 | A158, B138 | F2 =/R→R; F3 C/R→R | F2: 180 passi da 120 punti = 771 righe: oggi, con 1 000 iniziali, nessuna pagina parte; con F2 una è in volo. F3: misura segnaposto, muto: R. |
| P145 | A159, B139 | F3 R/C→R | F3: `rows.len()` darebbe le righe in memoria, senza errore. |
| P146 | A163, A164, B134 | F1 =C/=→=; F3 CR/R→R; F4 =C/R→C; F5 =R/=→= | F1: l'ordine è in P15. F4: usa la stessa scansione, o dice che è parziale. F5: solo la vista, già oggi. F3: cerca nel testo delle righe: muto se manca, R. |
| P13 | A10, A15, B16 | concordi: F3 P→= | F3: già persa in F1 (regola 1); resta senza indice. |

## (c) I punti a rischio e il guasto che si vedrebbe

### F1: 10

- **P1** (`core/repo.rs:146`): Scritto il commit-graph a scheda aperta, la vista resta nell'ordine vecchio finché un ref si muove, poi le righe saltano di posto senza motivo apparente.
- **P5** (`core/repo.rs:820`): Le righe della vista *First-Parent* cambiano posto prima e dopo una manutenzione di git.
- **P16** (`core/repo.rs:1426`): Un errore a metà storia, o le letture in processo spente, e le stesse righe escono in un altro ordine.
- **P17** (`core/repo.rs:1259`): Pagina tenuta nell'ordine vecchio e pagine dopo in quello nuovo: righe doppie o mancanti alla giuntura.
- **P18** (`core/repo.rs:1651`): Totale e posizioni contano righe che non si vedono: il salto cade una o più righe sotto.
- **P20** (`core/repo.rs:1740`): Il commit appena fatto, o quelli di un rebase fermo, non hanno una riga.
- **P21** (`core/repo.rs:1743`): Si vede solo l'ultimo stash.
- **P23** (`core/git/inproc_state.rs:339`): Finito *Fetch Full History* le righe già viste cambiano posto.
- **P24** (`ui/app/large_repo.rs:136`): *Write Commit-Graph* dice fatto e non cambia nulla, o cambia l'ordine al refresh dopo.
- **P46** (`ui/app/refresh.rs:955`): Tolto un commit, resta selezionato non il vicino ma un commit dello stesso secondo finito lì.

### F2: 12

- **P10** (`core/repo.rs:1065`): Memoria più alta (nomi ripetuti per thread) o testo non più veloce (`Mutex` conteso).
- **P12** (`ui/app/refresh.rs:536`): Durante uno scorrimento un ref si muove: la catena di pagine va buttata e l'utente aspetta la rilettura di tutte le righe.
- **P22** (`core/git/inproc_state.rs:166`): Un processo git per thread e per pagina: con un antivirus lo scorrimento rallenta.
- **P27** (`ui/app/refresh.rs:423`): Con una pagina quasi sempre in volo, un clic su un ramo lontano fa rileggere tutta la storia caricata.
- **P30** (`ui/app/refresh.rs:484`): La pagina chiesta prima che quella precedente sia aggiunta viene buttata: F2 non accelera nulla, e nulla lo dice.
- **P31** (`ui/app/refresh.rs:506`): Due pagine arrivate in ordine inverso: 500 righe fuori posto, con linee verso l'alto.
- **P53** (`ui/graph/canvas.rs:1930`): Lo scorrimento resta a scatti: 10 ms di corsie sul thread della finestra a ogni pagina, quelli che F2 doveva togliere.
- **P55** (`ui/graph/lanes.rs:349`): HEAD arriva con una pagina in catena: corsie rifatte da capo sul thread della finestra, blocco visibile.
- **P90** (`ui/app.rs:5771`): Un clic su un ramo vecchio rilegge da capo tutte le righe invece di aggiungere quelle che mancano.
- **P117** (`ui/graph/canvas.rs:1963`): 55-155 ms di blocco (branch_menu.rs:641) ogni volta che un menu si apre fra una pagina e il disegno.
- **P144** (`ui/app/perf_report.rs:602`): Fotogrammi più lenti nel rapporto per una lettura che prima non c'era.
- **P147** (`ui/app/perf_report.rs:560`): Il rapporto resta fermo più a lungo fra le misure.

### F3: 46

- **P1** (`core/repo.rs:146`): La vista resta a pagine (o con un indice superato) anche quando il commit-graph c'è, e nessun refresh la cambia.
- **P16** (`core/repo.rs:1426`): L'indice fallisce e resta una vista corta senza *Load more*: la storia sembra finire lì.
- **P18** (`core/repo.rs:1651`): Commit `index on main` compaiono come righe, e tutto sotto è spostato di uno.
- **P19** (`core/repo.rs:1720`): Un repository shallow, un percorso filtrato o l'imbuto restano senza *Load more* o vuoti, perché il codice delle pagine non è più quello provato ogni giorno.
- **P22** (`core/git/inproc_state.rs:166`): Un processo git a ogni blocco e a ogni salto.
- **P23** (`core/git/inproc_state.rs:339`): La vista passa da pagine a indice sotto gli occhi: *Load more* sparisce e la posizione si perde.
- **P24** (`ui/app/large_repo.rs:136`): La vista resta a pagine finché un ref si muove.
- **P30** (`ui/app/refresh.rs:484`): Testo di un blocco dell'indice vecchio messo sulle righe del nuovo.
- **P32** (`ui/app/refresh.rs:550`): Segnaposto che non diventano mai testo.
- **P38** (`ui/app/messages.rs:935`): Corsie di una lettura sotto le righe di un'altra per qualche fotogramma, o fino al refresh dopo.
- **P40** (`ui/app/graph_search.rs:53`): Uscendo da solo la vista è in cima, o su un altro commit, e si leggono troppe o troppo poche righe.
- **P43** (`ui/app/refresh.rs:122`): Dopo un rebase fermo per un conflitto la selezione non trova la nuova versione e finisce altrove.
- **P44** (`ui/app/refresh.rs:153`): A ogni refresh la selezione salta dal commit scelto a un altro.
- **P47** (`ui/app/refresh.rs:1043`): Modificato un messaggio in profondità, i segnaposto sono tutti uguali: selezionato un commit a caso; poi *Canc*.
- **P48** (`ui/app/repo_view.rs:195`): Tornando su una scheda la selezione profonda è sparita.
- **P52** (`ui/graph/full_layout.rs:46`): Corsie mai ridisposte sotto righe nuove.
- **P58** (`ui/graph/canvas.rs:3405`): Mentre le corsie arrivano, le righe salgono: il clic cade su un commit diverso da quello puntato.
- **P60** (`ui/graph/canvas.rs:2092`): Finestra bloccata per secondi (oggi 3,75 s ogni 283 000 righe, full_layout.rs:4).
- **P61** (`ui/graph/canvas.rs:2537`): La colonna del grafo si allarga mentre si guarda, e il testo si sposta.
- **P63** (`ui/graph/canvas.rs:3107`): Oltre 600 000 righe lo scorrimento trema, frecce e *Fine* si fermano a mezza riga.
- **P64** (`ui/graph/canvas.rs:1881`): Al ritorno su una scheda, in profondità, la cima è un altro commit.
- **P65** (`ui/graph/canvas.rs:2911`): In profondità il grafo si muove di qualche punto a ogni file salvato.
- **P66** (`ui/graph/canvas.rs:2949`): Un salto lontano chiede e butta decine di blocchi: testo in ritardo proprio all'arrivo.
- **P67** (`ui/graph/canvas.rs:2841`): Aprendo un repository grande si legge che non ha commit, mentre l'indice si costruisce.
- **P68** (`ui/graph/canvas.rs:2880`): Finestra a scatti dopo un clic su un ramo.
- **P77** (`ui/graph/canvas.rs:4229`): Iniziali e colori di un autore vuoto, che poi cambiano su ogni riga.
- **P79** (`ui/graph/canvas.rs:4269`): Date del committer (dopo un rebase tutte uguali) o 01/01/1970, finché il testo arriva.
- **P80** (`ui/graph/canvas.rs:4315`): Trascinando la barra, un controllo di firma per ogni riga passata in vista: processi git in coda.
- **P82** (`ui/graph/canvas.rs:4414`): Commit che corrispondono appaiono spenti.
- **P84** (`ui/graph/canvas.rs:2447`): *Fine* e Shift+clic: centinaia di migliaia di commit selezionati e finestra ferma.
- **P85** (`ui/graph/canvas.rs:2425`): Cherry-pick o revert di 3 commit su 5, se una riga senza testo conta come assente.
- **P109** (`ui/graph/canvas.rs:3688`): Finestra a scatti finché il menu del commit è aperto.
- **P110** (`ui/graph/canvas.rs:3903`): Negli appunti finisce un testo vuoto al posto di ciò che c'era.
- **P112** (`ui/graph/canvas.rs:4184`): La domanda che riscrive la storia non dice quali commit.
- **P113** (`ui/app/graph_tab.rs:1650`): File senza nome del commit; un merge esportato senza dire che lo è.
- **P115** (`ui/app/code_search.rs:89`): Titolo con il solo hash e i due punti.
- **P127** (`ui/app/graph_search.rs:178`): Senza F4: *No results* in rosso per un commit che esiste.
- **P133** (`ui/app/graph_search.rs:327`): Il totale è dei soli blocchi letti e non lo dice.
- **P134** (`ui/app/graph_search.rs:414`): Risultati falsi, senza errore.
- **P136** (`ui/app/graph_search.rs:382`): Si passa da indice a pagine e ritorno: quante righe chiedere, e dove rimettere la vista, non lo dice più `commit_limit`.
- **P137** (`ui/app/repo_tabs.rs:921`): La condizione sul limite è sempre vera: fino a 16 storie intere in memoria.
- **P143** (`ui/app/perf_report.rs:571`): Un tempo di apertura che non comprende il testo.
- **P144** (`ui/app/perf_report.rs:602`): Fotogrammi veloci perché le righe sono vuote.
- **P145** (`ui/app/perf_report.rs:1061`): Un numero che non è né la storia né ciò che si vede.
- **P146** (`ui/app/ref_picker.rs:139`): Un commit che esiste non si trova per soggetto o autore.
- **P148** (`ui/app/repo_tabs.rs:987`): Sul kernel, indice rifatto a ogni ritorno sulla scheda (0,7 s stimati).

### F6: 51

- **P1** (`core/repo.rs:146`): Salvare un'impostazione di git rifà tutto l'indice; un `--unshallow` senza ref nuovi non lo rifà.
- **P4** (`core/repo.rs:832`): Un ramo creato o tolto mentre l'indice si rifà: etichetta su un commit senza riga, o righe di un ramo che non c'è più.
- **P20** (`core/repo.rs:1740`): Dopo ogni commit il grafo mostra per un momento la storia di prima, con HEAD senza riga.
- **P21** (`core/repo.rs:1743`): Uno stash appena fatto o tolto resta senza riga, o con una riga di troppo, finché l'indice arriva.
- **P23** (`core/git/inproc_state.rs:339`): I ref possono non muoversi: nessuno chiede l'indice, resta la storia corta.
- **P24** (`ui/app/large_repo.rs:136`): Generazioni di due file mescolate: ordine sbagliato. Su Windows git non riesce a sostituire il file aperto.
- **P30** (`ui/app/refresh.rs:484`): Risposte dell'indice vecchio accettate per il nuovo: menu e dettagli sbagliati.
- **P32** (`ui/app/refresh.rs:550`): Indice mai arrivato: la vista resta quella vecchia per sempre.
- **P37** (`ui/app/refresh.rs:889`): Dopo un commit le linee sotto il punto cambiato vanno a genitori sbagliati.
- **P38** (`ui/app/messages.rs:935`): Le etichette dei rami sono già quelle nuove, le righe no: `main` sparisce dal grafo.
- **P41** (`ui/app/messages.rs:927`): Usciti da solo, compare l'indice del ramo isolato.
- **P42** (`ui/app/refresh.rs:601`): Sul kernel un nucleo occupato per l'indice (0,7 s stimati) a ogni fetch che porta commit, per ogni vista tenuta, anche a finestra ferma.
- **P43** (`ui/app/refresh.rs:122`): Ogni passo del rebase rifà l'indice; due indici vivi per ore.
- **P44** (`ui/app/refresh.rs:153`): Un commit cancellato resta selezionato, o uno appena fatto risulta sparito.
- **P46** (`ui/app/refresh.rs:955`): Numero di riga di un indice letto nell'altro: selezionato un commit estraneo, e *Canc* propone quello.
- **P47** (`ui/app/refresh.rs:1043`): Vecchio e nuovo non sono insieme: dopo un amend la selezione si perde.
- **P48** (`ui/app/repo_view.rs:195`): Il commit fatto poco prima di cambiare scheda non è nell'indice: selezione vuota al ritorno.
- **P49** (`ui/app.rs:5815`): Dopo un cherry-pick il pannello confronta solo parte dei commit fatti.
- **P50** (`ui/app/graph_tab.rs:91`): La finestra senza righe passa da un refresh all'indice intero: pannello vuoto più a lungo.
- **P51** (`ui/app/refresh.rs:149`): Dopo *Commit* i dettagli mostrano il commit nuovo, ma nel grafo nessuna riga è selezionata.
- **P52** (`ui/graph/full_layout.rs:46`): Amend a metà di un ramo, stessi estremi e stessa lunghezza: linee e posizioni vecchie sotto commit nuovi.
- **P54** (`ui/graph/lanes.rs:316`): Dopo ogni commit la linea delle modifiche sparisce e ricompare.
- **P59** (`ui/graph/canvas.rs:3129`): Le corsie scorrono di lato verso un'altra riga.
- **P68** (`ui/graph/canvas.rs:2880`): Il salto a un ramo appena creato si perde: con `has_more` falso la richiesta è cancellata (canvas.rs:2904).
- **P70** (`ui/graph/canvas.rs:2928`): Al ritorno la cima si cerca nell'indice vecchio: la vista salta quando arriva il nuovo.
- **P71** (`ui/graph/canvas.rs:2975`): Fra due tasti le righe si spostano: la freccia salta un commit.
- **P74** (`ui/graph/canvas.rs:2958`): Le righe scendono sotto il puntatore mentre l'utente sta per cliccare.
- **P76** (`ui/graph/canvas.rs:4125`): Il ramo appena creato non si vede nel grafo finché l'indice non arriva.
- **P85** (`ui/graph/canvas.rs:2425`): Come F3, per un istante dopo ogni operazione.
- **P87** (`ui/app.rs:5847`): Un commit non ancora nell'indice è contato ma escluso dal confronto.
- **P88** (`ui/app.rs:5729`): Un commit appena fatto risulta assente: si parte a cercarlo.
- **P91** (`ui/app/actions.rs:96`): Clic sul ramo appena creato: nulla si muove.
- **P92** (`ui/app/reflog_view.rs:986`): La voce più recente del reflog non si trova nel grafo.
- **P94** (`ui/app/bisect.rs:96`): `refs/bisect` si muove a ogni passo: ogni *Good* o *Bad* rifà l'indice.
- **P101** (`ui/graph/canvas.rs:2279`): *Squash* o *Drop* di più commit spenti, o accesi, a torto subito dopo un'operazione.
- **P102** (`ui/graph/canvas.rs:1977`): Le voci di riscrittura mancano sul commit appena fatto.
- **P103** (`ui/graph/canvas.rs:3626`): *Drop* offerto su un commit che il ramo non ha più: git rifiuta dopo la conferma.
- **P104** (`ui/graph/canvas.rs:3586`): Dopo un fetch il *Fast-forward* manca, o è offerto e git rifiuta.
- **P106** (`ui/graph/canvas.rs:3670`): *Merge* offerto per un commit appena unito, o assente per uno nuovo.
- **P112** (`ui/graph/canvas.rs:4184`): Le righe si spostano durante il trascinamento: si lascia sul commit accanto.
- **P114** (`ui/app/code_search.rs:59`): Risultati di HEAD invece che del commit scelto.
- **P117** (`ui/graph/canvas.rs:1963`): Sì e no di prima dell'operazione, in tutti i menu insieme.
- **P118** (`ui/branch_menu.rs:488`): I bit di un indice letti con i numeri dell'altro: «è sul ramo» per commit a caso.
- **P121** (`ui/branch_menu.rs:2135`): *Merge* o *Fast-forward* offerti o negati a torto subito dopo un commit.
- **P122** (`ui/branch_menu.rs:963`): Dopo ogni fetch la punta remota non è nell'indice: voci nel dubbio.
- **P123** (`ui/branch_menu.rs:1517`): Il menu del rilascio propone azioni per la relazione di prima.
- **P124** (`ui/app/actions.rs:1320`): Voce spenta o accesa a torto.
- **P125** (`ui/inspector/mod.rs:592`): *Edit message* manca sul commit appena fatto.
- **P138** (`ui/app/repo_tabs.rs:1114`): Per la durata dell'indice si agisce su commit che un altro programma ha tolto.
- **P143** (`ui/app/perf_report.rs:571`): Un tempo di apertura che non comprende l'indice.
- **P147** (`ui/app/perf_report.rs:560`): Le misure dopo l'apertura comprendono la CPU dell'indice.

F4, senza dettaglio: 8 (P22, P30, P32, P36, P82, P128, P131, P135).
F5, senza dettaglio: 11 (P18, P30, P35, P44, P48, P67, P85, P95, P102, P103, P117).

Le cause comuni, dalla più grave:

1. **Due ordini mescolati** (F6; F1 se il commit-graph compare a metà): P46, P85, P118, P52. Un numero di riga di un indice letto
   nell'altro seleziona un commit estraneo, e *Canc* propone quello.
2. **«Non letto» scambiato per «vuoto» o «sparito»** (F3): P47, P44, P48, P85, P134, P112. Si chiude nel tipo (P150):
   testo come `Option`, non come stringa vuota.
3. **Parentela dell'indice vecchio** (F6): P117 e i menu P101-P104, P106, P121-P125. Un solo rimedio: chiedere a git finché l'indice
   non è di quei ref.
4. **Commit che il commit-graph non conosce** (F1): P20, P21; e quelli che conosce ma non vanno mostrati: P18.
5. **Una pagina sempre in volo** (F2): P27, P30, P90, P53. Con il codice di oggi la pagina in anticipo viene buttata, o fa rileggere tutto.
6. **Lavoro su tutte le righe nel thread della finestra** (F3): P60, P68, P84, P109.
7. **`f32`** (F3): P63, P64, P65.

## (d) I punti senza test

Nessun test trovato, 17 punti:

- **P10**: nomi ed email degli autori, una copia sola per camminata
- **P24**: commit-graph scritto a repository aperto, da CtrlGit o dalla manutenzione
- **P42**: fetch in background: se un ref si muove, refresh completo
- **P66**: salto animato in 0,2 s fino alla riga
- **P69**: salto alla riga delle modifiche: va in cima senza cercare
- **P74**: arrivano commit in cima: nessuna compensazione, le righe scendono
- **P78**: i primi 7 caratteri dell'hash
- **P95**: stash senza riga: porta al commit su cui è fatto, se caricato
- **P96**: *Show in Graph* da storia del file e Range-Diff: seleziona senza caricare pagine
- **P99**: legge in anticipo i dettagli delle 4 righe vicine
- **P105**: *Check Out* del remoto, nascosto se il ramo lo contiene già
- **P146**: Compare: propone 25 righe, o fino a 60 trovate fra le caricate
- **P147**: rapporto: fra una misura e l'altra aspetta che nessuna pagina sia in volo
- **P148**: lasciando una scheda butta letture e prima pagina del repository
- **P149**: impostazioni: «the graph walk it» detto del commit-graph
- **P151**: cambio di repository: ogni campo dell'app va detto chiuso o tenuto
- **P152**: prove e misure che leggono `rows`, `has_more`, `commit_limit`, pagine

Un test c'è, ma non prova il caso che conta:

- **P1**, **P23**: nessuno prova uno `shallow` o un commit-graph che cambiano senza un ref che si muove.
- **P29**: nessuno clicca *Load more commits...*; il test scorre.
- **P61**: prova la formula della larghezza, non il massimo della storia.
- **P63**, **P64**, **P65**: nessuno oltre 599 186 righe.
- **P68**, **P88**: nessuno sceglie un commit che la vista non contiene.
- **P87**: nessuno con tre scelti e due caricati.
- **P93**: *Search Code* sì, blame no.
- **P97**, **P98**: provano la selezione, non che il grafo si muova.
- **P104**, **P122**: nessuno sul caso «non si sa».
- **P113**, **P114**: nessuno con il commit non caricato.

Correzioni agli elenchi: *Open Commit in Diff Tool* (A111) e *Copy Subject* (B107) un test ce l'hanno
(`e2e_tests/external_tools.rs:110`, `e2e_tests/graph.rs:3962`).

## (e) I difetti di oggi, ricontrollati

Letti nel codice, nessuno riprodotto nell'app. *Confermato* = il codice fa quello che la segnalazione dice.

### Segnalati dai due inventari o da casi-limite

| n. | difetto | da | esito | dove e perché |
|---|---|---|---|---|
| D1 | *Show in Graph* da storia di un file e Range-Diff non carica le pagine | A102 B85 B86 | confermato | `ui/app/diffs.rs:639`, `ui/app/range_diff.rs:102`: `select_commit_in_graph`, poi `scroll_to_hash`; nessuno chiama `load_more`. Se il commit è già caricato funziona. Contro `graph.md:379` |
| D2 | Il clic sul genitore nei dettagli non muove il grafo | A103 B87 | confermato | `ui/app/graph_tab.rs:444`: chiede il salto, poi `select_commit_in_graph` lo azzera (`ui/app.rs:5721`), anche a commit caricato |
| D3 | *Finish and Show in Graph* non scorre | A105 B91 | confermato, spesso invisibile | `ui/app/bisect.rs:57`. Il commit è già stato raggiunto quando il bisect l'ha trovato (`bisect.rs:96`): si vede solo se intanto si è scorso altrove |
| D4 | `load_up_to` può non chiedere nulla e lasciare acceso il salto | A101 A68 B79 | confermato, caso più stretto | `ui/app.rs:5786` → `refresh.rs:428`. Se il commit è nella vista il conteggio basta sempre; capita se la vista **non** lo contiene (ramo nascosto, solo, commit perso) o se il conteggio manca |
| D5 | `rev-list --count --all` ignora solo, silenziati, primo genitore | A100 B79 | confermato | `ui/app.rs:5756`: conta troppo, mai troppo poco: legge pagine inutili |
| D6 | Il salto non trovato resta acceso: scansione a ogni fotogramma | A68 B80 B85 | confermato | `ui/graph/canvas.rs:2880-2907`. Neppure scorrere a mano lo annulla (2872-2877): se più tardi una pagina porta il commit, la vista salta da sola |
| D7 | Commit perso dal reflog: può caricare pagine che non lo conterranno | B84 | confermato | `ui/app/reflog_view.rs:989` → `ui/app.rs:5746` |
| D8 | Tre commit scelti e due caricati: confronto fra i due | B64 | confermato | `ui/app.rs:5871` (`pair` dai caricati) e 5884 (`count` dai scelti). Serve una selezione che la vista non contiene più, per esempio passando a solo |
| D9 | Menu di più commit: i non caricati saltati, il titolo li conta | B100 B104 A96 | confermato | `ui/graph/canvas.rs:2268-2273`, 2430: le voci dicono però il numero giusto (*Cherry-Pick 2 commit(s)*) |
| D10 | Dettagli: riscrittura offerta quando non si sa | B117 | confermato, scelta scritta | `ui/inspector/mod.rs:590-611` |
| D11 | *Fast-forward*, *Merge*, *Rebase* offerti quando non si sa | B93-B96 B112 B113 | confermato, scelta scritta | `ui/graph/canvas.rs:3591`, 3603; `ui/branch_menu.rs:964`, 2136. `branch.md:597` dice però «hidden otherwise» |
| D12 | *Search Code* cerca in HEAD se il selezionato non è caricato | A124 B132 | confermato | `ui/app/code_search.rs:59-68`. «Senza dirlo» è vero a metà: il titolo porta il nome del commit cercato |
| D13 | Con l'imbuto ogni lettura completa riseleziona la prima riga | B130 A38 | confermato | `ui/app/messages.rs:1061-1065` e 1116: toglie la scelta dell'utente dopo ogni azione |
| D14 | *Find* e Compare guardano solo i caricati | B120 B125 B134 | confermato, scritto nella scheda | `ui/app/graph_search.rs:327`, `ui/app/ref_picker.rs:139`: la scheda dice «loaded commits», il contatore no |
| D15 | Frecce, Shift+freccia, Shift+clic con la selezione fuori dalle righe | B58 B59 B60 | confermato | `ui/graph/canvas.rs:2996` (riparte dalla prima), 3027 (niente), `ui/app/graph_tab.rs:1524` (solo il cliccato) |
| D16 | Al ritorno un commit sparito resta selezionato | B73 | confermato, scelta scritta | `ui/app/repo_view.rs:217`: finché `has_more` |
| D17 | Commit in cima: le righe scivolano sotto gli occhi | B50 | confermato | nessuna compensazione: `pending_top` si usa solo al ritorno su una scheda e dopo il rapporto |
| D18 | Menu del commit: cerca un merge fra tutte le righe a ogni fotogramma | A117 B99 | confermato | `ui/graph/canvas.rs:3691`: basterebbero i genitori di `row`, già in mano |
| D19 | Uno stash senza riga raggiunge la base solo se è caricata | A99 B81 | confermato | `ui/app.rs:5735-5744` |
| D20 | Export come patch di un merge non caricato: nessuna nota | A123 B110 | confermato, solo dal reflog | `ui/app.rs:2354`; dal grafo la riga c'è sempre, dal reflog no (`reflog_view.rs:1041`) |
| D21 | L'impronta non vede `shallow` né commit-graph | A1 B20 B34 | confermato; l'effetto è da riprodurre | `core/git/gitdir.rs:452-470`. Da vedere: `git fetch --unshallow` in un terminale, senza ref mossi |
| D22 | Imbuto: al più 2 000 righe | B12 | confermato, documentato | `core/repo.rs:823`, `graph.md:477` |
| D23 | Figlio lontano dal genitore: si rilegge tutto | B15 | meccanismo confermato | `core/repo.rs:1573`; i 13-30 s non sono riverificati |
| D24 | Uno stash silenziato per nome è trattato diversamente in processo e con git | B, sez. 6 | smentito | `core/repo.rs:905` e 1778 differiscono, ma l'app passa solo hash e scarta il resto (`ui/app/refresh.rs:85`, 323) |
| D25 | L'ordine del cherry-pick di più commit viene dalle righe? | B, sez. 6 | smentito | lo decide git: `core/ops/replay.rs:456`, 487; per l'editor `cherry_pick_plan` (`ui/app.rs:3919`) |
| D26 | Commit con data negativa in fondo invece che in cima | casi-limite, 4 | **confermato con un test** (23/12) | `core/git/inproc_state.rs:190` legge la data con segno; git visto in casi-limite |

### Trovati riconciliando

| n. | difetto | esito | dove e perché |
|---|---|---|---|
| D27 | Impostazioni, guida e scheda dicono che il grafo usa il commit-graph | confermato | `ui/settings/large_repos.rs:214`, `USER_GUIDE.md:1047`, `large-repo.md:227`. La camminata del grafo legge ogni oggetto (`core/git/inproc_state.rs:131`) e non apre mai il file. Con F1 diventa vero |
| D28 | Conteggio mancato: «1 000 righe» vuol dire nessuna | confermato | `ui/app.rs:5785`: chiede 1 000 meno il limite, che di fabbrica è 1 000 |
| D29 | Reflog, freccia tenuta premuta: un `git rev-list` per voce non caricata | confermato | `ui/app/reflog_view.rs:622` → `ui/app.rs:5752`: `read_then` non scarta le richieste superate. Pesa su Windows con antivirus |
| D30 | *View in Commit Graph* di uno stash senza riga non arriva alla base | confermato | `ui/app/reflog_view.rs:995` riscrive il salto che `ui/app.rs:5742` aveva spostato sulla base |
| D31 | Compare: i primi 60 trovati, poi ordinati | confermato | `ui/app/ref_picker.rs:147-154`: un hash esatto oltre il sessantesimo trovato non compare |
| D32 | Modifiche selezionate più Ctrl+clic su un commit: «2 Commits Selected» | da riprodurre | `ui/app/graph_tab.rs:1510`, `ui/app.rs:5884`: `WORKTREE` è contato come commit |
| D33 | *Compare with HEAD* passa 7 caratteri dell'hash | da riprodurre | `ui/graph/canvas.rs:3801`, `ui/app/ref_picker.rs:155`: su milioni di oggetti il prefisso può essere ambiguo e git rifiutare |

## Copertura e limiti

- Script finale: 164 id di A su 164 e 143 di B su 143 coperti (4 di B come fuori tema); nessuno inventato.
- Il giudizio su F3 dipende dal tipo delle righe, non ancora deciso: con un tipo nuovo il compilatore trova molti `R`.
- Quante righe cambiano posto con F1 su un repository vero non si ricava dal codice: va misurato.
- Riletti nel codice: le differenze di merito, i punti di un solo elenco e i difetti. Le differenze chiuse dalle sole regole
  1-5 e i punti su cui A e B concordano non sono stati riaperti uno per uno.
