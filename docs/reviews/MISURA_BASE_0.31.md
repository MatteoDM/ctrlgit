# Misura di base della 0.31 sui due nodi

Fase 3 del [piano della 0.31](PIANO_0_31.md), 08/12/2026. Misura le soglie del criterio 3 della 1.0
([`PROPOSTA_CRITERI_1_0.md`](PROPOSTA_CRITERI_1_0.md)) sul nodo Linux e sul nodo Windows con il
*Performance Report* della fase 2 e con i benchmark, poi i quattro punti "da misurare nella stessa
sessione". Base: `main` a `5b70719f` (v0.30.1 più le fasi 1, 2 e 2b). Il codice dell'app non cambia;
gli strumenti di misura aggiunti sono nella sezione 8, i dati grezzi in
[`MISURA_BASE_0.31_dati/`](MISURA_BASE_0.31_dati/).

## 1. In breve

| Soglia del criterio 3 (100 001 file tracciati) | Limite | Nodo Linux (5 report) | Nodo Windows (5 report) |
| :--- | :--- | :--- | :--- |
| Apertura fino al grafo disegnato | ≤ 3 s | 0,11–0,13 s (massimo 0,14 s): **passa** | 0,30–0,31 s (massimo 0,32 s): **passa** |
| Rilettura dello stato | ≤ 1,2 × `git status` | 0,94–1,11 ×: **passa** (74–86 contro 77–79 ms) | 1,46–1,49 ×: **non passa** (225–230 contro 154–155 ms) |
| Scorrimento del grafo e delle liste, frame più lungo | ≤ 50 ms | grafo 3,5–4,4 ms, liste 3,5–5,6 ms: **passa** | grafo 6,6–28 ms, liste 5,4–6,8 ms: **passa** |
| Clic su stage, discard, diff (e il refresh dopo): la finestra ferma al massimo | ≤ 100 ms | 15 ms al massimo (discard): **passa** | 13 ms al massimo (refresh dopo): **passa** |

- **Una soglia non passa: la rilettura dello stato su Windows**, già **senza antivirus** (Defender
  installato, protezione in tempo reale spenta). È la voce di *Alta priorità* "Lettura in-process
  dello stato due volte più lenta di `git status` su Windows": ora ha i numeri del nodo e un *Fatto
  quando* (sezione 3). Ferma la 1.0 finché non passa sul nodo e sul PC di lavoro.
- **Il rebase con centinaia di commit già nel ramo di destinazione si riproduce su Windows**:
  *Interactive Rebase Current Branch onto* fallisce prima di aprire l'editor da 800 commit già
  presenti in "b" (790 passa), anche nella finestra vera (sezione 5.2). La storia è sintetica ma
  costruita come una vera (un `git rebase` vero di un ramo lungo); **se Matteo la considera
  realistica, per il criterio 3 questo ferma la 1.0**, ed è la lettura di questo documento.
- **Trovato in questa misura: un albero "toccato"** (date cambiate, contenuto uguale) rende ogni
  rilettura dello stato di CtrlGit 1,1–1,2 s su Windows (212 ms con l'indice fresco) finché qualcosa
  non riscrive l'indice: nuova voce di *Media priorità* (sezione 3). Il rapporto del report non lo
  vedrebbe: sullo stesso albero anche il suo `git status` (che non riscrive l'indice) è lento.
- Gli altri tre punti non fermano la 1.0 (nessuna soglia superata), e restano in roadmap con i numeri:
  - **Hard Reset**: 9 processi git; su Windows 193 ms per la domanda e 3 669 ms per l'esecuzione,
    di cui 3 490 ms del solo `git reset --hard`: il guard pesa circa il 10 %. Trovato: su un albero
    "toccato" la prima lettura del guard dura 32 s su Windows (sezione 5.1);
  - **`index.lock` dopo *Cancel***: riprodotto su Windows su un albero toccato, con un *Cancel*
    negli ultimi secondi del `git diff`, quando rinfresca l'indice (sezione 5.3);
  - **difftool**: su Windows parte con al massimo 834 percorsi di 28 caratteri; circa 460 con
    percorsi di 60 (sezione 5.4).

## 2. Le macchine e come si è misurato

| | Nodo Linux (`omarchy`) | Nodo Windows (`headlesswin11`) |
| :--- | :--- | :--- |
| CPU | Intel Core i5-8400, 2,8 GHz, 6 core / 6 thread | Intel Core i5-10400T, 2,0 GHz, 6 core / 12 thread |
| Memoria | 31 GB | 24 GB |
| Disco | SSD SATA Crucial MX500 1 TB, btrfs (il repository su disco, non su tmpfs) | SSD NVMe Micron 256 GB, NTFS |
| Sistema | Omarchy (Arch), kernel 7.2.15 | Windows 11 Pro, build 26300 |
| git | 2.56.0 | 2.56.1.windows.2 (`core.fscache=true` dalla configurazione di sistema di Git for Windows) |
| Antivirus | nessuno | Defender installato, *Normal mode*, protezione in tempo reale **spenta** (`RealTimeProtectionEnabled`, `OnAccessProtectionEnabled`, `IoavProtectionEnabled`, `BehaviorMonitorEnabled` tutti `False`), come ha deciso Matteo |
| Finestra | Xvfb `:99` 1600×1000, la finestra di CtrlGit a 1280×800 (senza window manager), disegno software (llvmpipe) | il desktop vero (session 1) a 1920×1080, la finestra massimizzata, Intel UHD 630 |
| Build | release (`cargo build --release --locked -p ctrlgit`, `CARGO_TARGET_DIR` del worktree) | release (`win.sh build --release`), lo stesso albero sincronizzato |

**Il repository.** `scripts/bench_repos.py files <dir>`: 100 001 file tracciati in 50 cartelle di 20
sottocartelle, 1 000 commit, 20 file modificati e 2 non tracciati. Creato sul nodo Linux; su Windows
(dove non c'è Python) con lo stesso `.git` copiato, `git init` del posto (che mette
`core.filemode=false`, `core.ignorecase=true` come farebbe lo script lì), `git fetch` e `git reset
--hard`, poi le stesse 20 modifiche e i 2 non tracciati (`target/bench/files100k` del checkout di
Windows). Uguali: stesso `HEAD` (`f6d91e97`), 100 001 file, `git status --porcelain` identico.

**Il carico.** Nessuna suite, nessuna build e nessun Docker durante le misure, su entrambi i nodi.
- Linux: carico 0,1–0,2 prima del primo report; durante i report sale a 1,7–3,6 per il disegno
  software della finestra stessa (llvmpipe usa tutti i core) e scende tra un report e l'altro; i
  report 4 e 5 sono partiti dopo 75 s di pausa (carico 0,5 e 0,2). I benchmark con carico 1,2–1,3 (la
  coda dei report e dei benchmark stessi; nessun altro processo pesante), i test dei quattro punti
  con carico 0,0–0,2 (il carico è scritto in testa a ogni test nei log).
- Windows: CPU al 2–6 % prima di ogni report; Docker Desktop acceso ma **nessun container**; nessuna
  build (`win.sh` fa un job alla volta). L'indicizzatore di Windows (*SearchIndexer*) non ha
  consumato CPU durante i report (tempo CPU 720→722 s in 15 minuti).

I dati delle due macchine (CPU, memoria, disco, sistema, git, `core.fscache`, lo stato di Defender)
sono in [`macchine.txt`](MISURA_BASE_0.31_dati/macchine.txt); il carico durante i report è stato
guardato a mano (`uptime` su Linux, `LoadPercentage` e il tempo CPU di *SearchIndexer* su Windows)
e non è salvato altrove.

**I report.** Cinque per nodo, ognuno con un avvio nuovo dell'app, dalla palette (*Help: Performance
Report*), il testo letto dagli appunti (Linux: una lettura X11 della selezione `CLIPBOARD`; Windows:
il passo `clip` del desk agent, sezione 8). Il testo integrale di ognuno è nell'appendice A.

## 3. Lo stato: in processo contro `git status`

| | Nodo Linux | Nodo Windows |
| :--- | :--- | :--- |
| *Performance Report*, mediane di 9 (5 report) | in processo 74–86 ms, `git status` 77–79 ms: **0,94–1,11 ×** | in processo 225–230 ms, `git status` 154–155 ms: **1,46–1,49 ×** |
| idem, massimi | 89–94 ms / 77–88 ms | 237–248 ms / 160–177 ms |
| `bench_status` (`ctrlgit-core`, configurazione di git isolata: niente configurazione di sistema né globale, quindi niente `core.fscache`) | 61,2 ms contro 64,9 ms | 210,1 ms contro **1,8 s** |
| `bench_status` su `big-sparse` (4 000 di 100 000 file) | 24,9 ms contro 40,9 ms | 43,3 ms contro 276,3 ms |

- Il report su Windows dice "status read by: in process": **CtrlGit legge lo stato con il lettore
  più lento** dei due su questo repository. `status_choice` cronometra i due lettori solo con lo
  sparse index.
- Il rapporto è stabile: 1,46–1,49 × in cinque report da cinque avvii, mediane di 9 letture ognuna.
  Non è l'antivirus: sul nodo la protezione in tempo reale è spenta. È la differenza che la voce di
  *Alta priorità* già descriveva (gix fa una `stat` per file, `git status` legge le cartelle in
  blocco con `core.fscache`): sul PC di sviluppo, con Defender acceso, era 2 × (188 contro 94 ms).
- **Senza la configurazione di Git for Windows `git status` è otto volte più lento**: con la
  configurazione isolata dei benchmark (`GIT_CONFIG_NOSYSTEM` e una globale vuota, quindi senza il
  `core.fscache=true` che Git for Windows mette nella configurazione di sistema, ma anche senza il
  resto di quella configurazione) `git status` impiega 1,8 s, 8,6 volte il lettore in processo. È
  probabilmente `core.fscache`, ma nessuna prova lo ha cambiato da solo (da confermare con `-c
  core.fscache=true` nella configurazione isolata). Il
  *Performance Report* fa girare `git status` con la configurazione dell'utente, come CtrlGit: il
  confronto a 1,2 × è contro il `git status` con `core.fscache`, che è quello dell'utente di Git for
  Windows.
- Su Linux i due lettori sono pari (0,94–1,11 ×; il lettore in processo a volte più lento di qualche
  millisecondo): la soglia passa, ma con poco margine.

**Un albero "toccato" (trovato in questa misura).** Quando i file hanno la data cambiata e il
contenuto uguale (un programma che li riscrive uguali, una copia della cartella, una
sincronizzazione), i dati di `stat` dell'indice non corrispondono più: il lettore in processo
rilegge il contenuto di ogni file per sapere che non è cambiato e, siccome il lettore in processo
non scrive mai l'indice, lo rifà a ogni refresh. `bench_status` su una copia del repository di
100 001 file (su Windows `reset100k`, senza modifiche; su Linux `touch100k`, con le 22 di
`files100k`)
([`stato-albero-toccato.log`](MISURA_BASE_0.31_dati/stato-albero-toccato.log)):

| `bench_status`, mediana del lettore in processo | Nodo Linux | Nodo Windows |
| :--- | :--- | :--- |
| Indice fresco | 61,2 ms (`files100k`, la tabella sopra) | 212,3 ms |
| Ogni file toccato | 183,1 ms (subito dopo una copia `cp -a`), 187,6 ms (dopo `touch`) | 1,1 s, poi di nuovo 1,2 s |
| Dopo un `git status` normale, che riscrive l'indice | 62,4 ms | 211,9 ms (il `git status` 6,1 s) |

- Su Windows **1,1–1,2 s a ogni rilettura**, 5–6 volte l'indice fresco, e non passa da
  solo: lo sistemano un `git status` da terminale, *Refresh Git's View* o un'azione di CtrlGit
  che fa girare un `git diff` (i guard), che rinfresca l'indice.
- Il `git status` della configurazione isolata di `bench_status` non riscrive l'indice: 10,9 s a
  ogni lettura sull'albero toccato.
- **Il rapporto del report non lo vedrebbe**: il `git status` del *Performance Report* gira senza
  lock opzionali e non riscrive l'indice, quindi sullo stesso albero toccato rilegge anche lui ogni
  file (il `git status` normale ha impiegato 6,1 s; quello isolato 10,9 s a ogni lettura) e il
  rapporto probabilmente passerebbe. Il problema è il costo assoluto: 1,1–1,2 s a ogni refresh,
  senza fine, mentre un `git status` da terminale paga una volta e poi torna a circa 155 ms. Va in
  *Media priorità* (sezione 7).

**Che cosa vuol dire per la 1.0.** La soglia "≤ 1,2 × `git status`" non passa sul nodo Windows
nemmeno senza antivirus: con l'antivirus aziendale (che rende più cara ogni `stat`) è probabile che
vada peggio, ma lo dirà il report del PC di lavoro. La voce di *Alta priorità* ha ora un *Fatto
quando* (sezione 7).

## 4. Il resto del report e i benchmark

**Il report**, oltre le soglie (mediane dei 5 report; il testo integrale nell'appendice A):

| | Nodo Linux | Nodo Windows |
| :--- | :--- | :--- |
| Lettura del guard della domanda di discard (su un thread, non blocca) | 21–35 ms | 184–200 ms |
| Diff disegnato dopo il clic | 3,8 ms | 19–24 ms |
| Refresh dopo un'azione, fino a quando è disegnato | 91–107 ms | 250–251 ms |
| Spazio più lungo fra due frame scorrendo (attesa dello schermo compresa) | 15–16 ms | 18–41 ms |
| Frame p90 scorrendo il grafo | 3,4 ms | 5,6–5,7 ms |

Lo scorrimento del grafo su Windows ha il frame più lungo fra 6,6 e 28 ms nei cinque report (le
liste 5,4–6,8 ms): sotto la soglia di 50 ms, ma con una variazione che su Linux non c'è (3,5–4,4 ms).

**I benchmark** (`bench_` di `ctrlgit-ui` con `--features heap-count` e di `ctrlgit-core`, in
release, una esecuzione ciascuno, sui repository di `bench_repos.py` creati uguali sui due nodi: su
Windows copiati da Linux e riletti da un `git status`). Il riferimento è la tabella della skill
`performance` (il PC di sviluppo Windows con Defender, o Linux dove lo dice):

| Benchmark | Nodo Linux | Nodo Windows | Riferimento della skill |
| :--- | :--- | :--- | :--- |
| `bench_workflows`, `big-history`: refresh completo / tick a riposo (5 000 modifiche) | 45,4 / 38,3 ms | 131,6 / 68,3 ms | 92 / 44 ms (PC di sviluppo) |
| idem: diff di 100 000 righe, unificato, riposo / scorrimento | 1,15 / 1,62 ms | 1,29 / 1,83 ms | 1,0 / 1,5 ms (Linux) |
| idem: affiancato, riposo / scorrimento | 1,22 / 1,70 ms | 1,47 / 2,14 ms | 2,2 / 2,9 ms (Linux); 7 ms (PC di sviluppo) |
| idem: heap alla fine | 34,1 MB | 34,1 MB | 33 MB (Linux) |
| `bench_graph_navigation`, `big-history`: fino alla fine della storia / frame peggiore caricando | 508 ms / 3,58 ms | 632 ms / 4,16 ms | 0,67 s / 5,4 ms (Linux) |
| `bench_compare_navigation`, `big-compare`: frame scorrendo / salto fino al diff | 1,02 / 4,44 ms | 1,38 / 7,63 ms | 0,5 / 7 ms (PC di sviluppo) |
| idem: scorrendo ogni file / heap dopo l'uscita | 1,54 ms / 12,6 MB | 2,02 ms / 12,6 MB | 0,9 ms / 5 MB (PC di sviluppo) |
| `bench_status`, `big-sparse` | 24,9 ms | 43,3 ms | 24,9–27,3 ms (Linux); 30 ms (PC di sviluppo) |
| `bench_workflows`, `files100k`: refresh completo / tick / stato | 67,0 / 63,2 / 62,8 ms | 226,7 / 214,8 / 212,8 ms | (nuovo) |

Contro i riferimenti Linux due numeri sono sopra: il diff unificato a riposo (1,15 contro 1,0 ms,
+15 %, oltre il 10 % di rumore della skill, da una esecuzione sola e forse su un'altra macchina
Linux) e **l'heap dopo l'uscita da Compare (12,6 MB contro 5 MB)**, uguale sui due nodi, quindi
dal codice e non dalla macchina. Il riferimento dell'heap è del 24/10/2026: se sia vecchio o se ci
sia una regressione non è stato verificato. Nessuno dei due tocca una soglia; vanno in una voce di
*Bassa priorità* (sezione 7). Contro i riferimenti del PC di sviluppo i numeri del nodo Windows
sono più alti (il refresh di `big-history`, lo scorrimento di Compare): sono macchine diverse (il
nodo ha una CPU a 2,0 GHz) e una esecuzione sola, quindi non si legge una regressione; il confronto
vero è con il report del PC di lavoro.

## 5. I quattro punti del criterio 3

### 5.1 Il costo del guard dell'Hard Reset

`bench_hard_reset` (nuovo, sezione 8) sul repository di 100 000 file, lo stato della misura della
revisione del 06/12: 20 file modificati di cui 5 in stage, 10 non tracciati, reset al commit prima,
Cestino spento; cinque esecuzioni, mediane. Su Windows due serie (la seconda con i tempi al millisecondo, nella
tabella; la prima dà la domanda a 191 ms, massimo 250 ms). I log di Linux e la prima serie di
Windows vengono da una versione precedente dei test che arrotondava i tempi al millisecondo o al
secondo (`2s` vuol dire 1,5–2,5 s).

| | Nodo Linux | Nodo Windows |
| :--- | :--- | :--- |
| Lettura per la domanda (su un thread) | 77 ms, 4 processi git | 193 ms (massimo 279 ms), 4 processi git |
| Esecuzione: il guard di nuovo, poi `git reset --hard` | 246 ms, 5 processi (il reset da solo 191 ms) | 3 669 ms, 5 processi (il reset da solo 3 490 ms) |
| In tutto | 324 ms | 3 862 ms (massimo 3 984 ms) |

- **9 processi git** per un Hard Reset con la domanda (4 + 5), come diceva la voce di roadmap dopo la
  correzione del minore 6 (da 15 a 9). Le quattro letture del guard sono un `git diff --cached`, un
  `git diff-index --cached` contro il commit, un `git diff HEAD -- .` e un `git diff` con
  `diff.autoRefreshIndex`: **i due `git diff` sul disco a
  ogni lettura** che il criterio nomina.
- Su Windows **il costo è quasi tutto di `git reset --hard`** (3 490 ms su 100 000 file, lo
  stesso che pagherebbe git da solo); il guard aggiunge circa 0,2 s per lettura, due letture (una per
  la domanda, su un thread, e una prima del reset).
- Contro la voce di roadmap, **sullo stesso nodo Windows** (release, Defender spento, "dal clic
  alla fine" nella finestra, refresh dopo compreso): 3 738 ms, v0.28.0 3 413 ms. Qui il solo lavoro
  del core fa già 3 862 ms (3 843–3 984 ms): più del numero di allora, che comprendeva anche il
  refresh. Può essere rumore (il reset da solo varia), un metodo diverso o una regressione di 0,1–0,4
  s: **non verificato**, e la voce di roadmap lo dice.
- **Un albero "toccato" costa molto di più**: quando i file hanno la data cambiata e il contenuto
  uguale (un programma che riscrive i file, una copia, una sincronizzazione), i `git diff` del guard
  rileggono il contenuto di ogni file. Sul repository di 100 000 file appena toccati la lettura del
  guard dura **circa 2 s su Linux e 32 s su Windows** (`bench_cancel_diff_lock`, sezione 5.3);
  dopo, con l'indice rinfrescato, 56 ms e 217–223 ms (due serie). Succede una volta (il `git diff`
  rinfresca l'indice), ma succede proprio sotto la domanda dell'Hard Reset, che aspetta la lettura.
  Un `git status` normale sullo stesso tipo di albero impiega 6,1 s (sezione 3): il guard costa
  circa 5 volte tanto, perché due `git diff` del disco rileggono ogni file in parallelo e poi
  `refresh_index_quietly` li rilegge sotto il lock.

Contro le soglie del criterio 3: la domanda e il reset girano su un thread (dal codice: la finestra
durante un Hard Reset non è stata cronometrata). Il criterio dice che gli altri punti fermano la 1.0
solo se superano le soglie: questo non le supera.
La voce di roadmap resta con i numeri nuovi (sezione 7).

### 5.2 L'*Interactive Rebase* "a" onto "b" con centinaia di commit già in "b"

**La storia.** `scripts/bench_repos.py rebase-onto <dir>` (nuovo): un progetto di 5 000 file e 300
commit su `main`; `feature` parte da `main~50` con 1 550 commit (ognuno cambia uno o due file delle
sue cartelle); `landed` porta i primi 1 500 su `main` con un `git rebase` vero (hash diversi, stesse
patch, il *committer* di un collega), come quando un ramo lungo è stato ribasato e integrato da un
altro; `landed-700` … `landed-1200` sono i primi n di quei commit. Su `feature`, *Interactive Rebase
Current Branch onto* `landed-n` deve elencare i commit che `landed-n` non ha.

**La misura** (`bench_rebase_onto`, nuovo: la lettura del piano, `onto_rebase_plan`, che l'editor
apre):

| Commit già in "b" | Riga di comando più lunga | Nodo Linux | Nodo Windows |
| :--- | :--- | :--- | :--- |
| 700 | 28 810 caratteri | piano di 850 commit, 113 ms | piano di 850 commit, 849 ms |
| 780 | 32 090 | 770 commit, 121 ms | 770 commit, 853 ms |
| 790 | 32 500 | 760 commit, 123 ms | 760 commit, 856 ms |
| **800** | **32 910** | 750 commit, 123 ms | **fallisce**: "Failed to start git process: The filename or extension is too long. (os error 206)" |
| 900 | 37 010 | 650 commit | fallisce (lo stesso) |
| 1 000 | 41 110 | 550 commit | fallisce |
| 1 200 | 49 310 | 350 commit | fallisce |
| 1 500 | 61 610 | 50 commit | fallisce |

**Riprodotto.** Su Windows il rebase fallisce **da 800 commit già presenti in "b"** (790 passa): la
riga `git log --no-walk=unsorted … <hash>…` di `empty_commits` supera i 32 767 caratteri di
`CreateProcess` (41 caratteri per commit; 791–799 non provati, il conto dà circa 796). Su Linux il
limite non si raggiunge. **Nella finestra vera**
(release sul nodo Windows, il desk agent: palette, *Interactive Rebase Current Branch onto*, il ramo,
`Enter`): con `landed-780` si apre l'editor del rebase ("Rebasing feature onto landed-780", 770
righe *Pick*); con `landed-1000` l'editor non si apre e la barra di stato dice in rosso "Cannot
rebase 'feature' onto 'landed-1000': Git error: Failed to start git proc…" (la *Git Console* ha un
avviso). L'ultimo comando dei due `app.log` è lo stesso `git log --no-walk=unsorted …`, con 780
hash (32 158 caratteri, partito) e con 1 000 (41 178, non partito)
([`rebase-finestra-windows.log`](MISURA_BASE_0.31_dati/rebase-finestra-windows.log), e gli
screenshot `rebase-finestra-landed-780.jpg` e `-1000.jpg` nella stessa cartella).

**Per il criterio 3 questo ferma la 1.0, se la storia è realistica** ("il rebase che fallisce
ferma la 1.0 se si riproduce con una storia realistica"): il realismo qui è argomentato, non
misurato, e la decisione è di Matteo. È una storia realistica? Un ramo di 800 e più commit già integrati altrove
è raro ma non strano (un ramo di lunga durata ribasato, un *fork* che riprende un *upstream*
riscritto, i commit di un rilascio portati con cherry-pick): il rebase che fallisce non perde nulla
(il piano non parte e lo dice), ma l'azione non si può fare. La voce di roadmap sale in *Alta
priorità* con il suo *Fatto quando* (sezione 7).

Lo stesso schema, non misurato: `cherry_pick_plan` (*Interactive Cherry-Pick*) mette sulla riga di
comando tutti i commit scelti, tre volte (`rev-list --topo-order`, il cui errore è ignorato,
`rev-list --no-walk=sorted` e `log --no-walk`): con più di circa 790 commit selezionati fallirebbe
allo stesso modo. Prima lancia un `git rev-parse` per ogni commit scelto (800 processi per 800
commit, un costo a parte su Windows). Scegliere 800 commit a mano è raro; è nella stessa voce.
`drop_plan` li passa già a lotti.

### 5.3 L'`index.lock` lasciato da un `git diff` fermato con *Cancel*

`bench_cancel_diff_lock` (nuovo): tocca ogni file tracciato (la data a ora, il contenuto uguale),
così i `git diff` del guard devono rinfrescare l'indice, poi legge il guard di un Hard Reset dentro
`cancellable` e alza *Cancel* dopo un ritardo; guarda se resta `index.lock` e se il comando che
scrive l'indice dopo (`git update-index --refresh`) riesce.

| | Nodo Linux | Nodo Windows |
| :--- | :--- | :--- |
| Toccare 100 001 file | 0,4 s | 12,9 s |
| Prima lettura del guard di un albero toccato, senza *Cancel* | circa 2 s (il log arrotonda) | 31,8 s |
| La stessa lettura dopo (l'indice rinfrescato dal `git diff`) | 56 ms | 223 ms (217 ms nella prima serie) |
| *Cancel* dopo 0,1–2 s | nessun lock rimasto (5 prove) | nessun lock rimasto (5 prove) |
| *Cancel* dopo 4, 8, 12, 16, 20, 24 s | — | nessun lock rimasto |
| *Cancel* dopo 28 s | — | **`index.lock` rimasto** (scritto l'ultima volta 3,9 s prima del controllo, cioè circa 25,7 s dopo l'inizio della lettura), e **il `git update-index --refresh` dopo fallisce** |

**Riprodotto su Windows, in una finestra stretta.** git prende `index.lock` solo alla fine, quando
il `git diff` ha trovato file solo toccati e rinfresca l'indice (`refresh_index_quietly`): su
100 000 file toccati è l'ultimo quinto di una lettura di 32 s (da circa 25,7 a 31,8 s). Lo fa anche
se CtrlGit lancia `diff` con `GIT_OPTIONAL_LOCKS=0`: `git diff` non guarda quella variabile. Un
*Cancel* lì uccide git (`TerminateProcess`), che non toglie il lock, e `left_locks` non lo toglie
perché `diff` non conta come comando che scrive l'indice. Il test toglie il lock subito; il comando
dopo che scrive l'indice è fallito (senza messaggio, per il `-q`): che fallisca per il lock è dedotto,
come il fatto che lo stesso varrebbe per ogni comando fino all'offerta di 30 s.

Che cosa **non** dice la misura:
- su Linux nessuna delle 5 prove è caduta nella finestra del lock (sarebbero circa gli ultimi 0,4 s
  di una lettura di 2 s); che git tolga il lock al `SIGTERM` è atteso dal codice, **non riprodotto**;
- con un indice fresco non c'è stata nessuna prova di *Cancel*. Dal codice di git, basta **un** file
  toccato con il contenuto uguale perché `git diff` rinfreschi l'indice sotto il lock: la finestra è
  più corta, non assente.

Contro le soglie: non è un tempo della finestra; il lock si toglie con l'offerta che c'è già, niente
va perso. Non ferma la 1.0. La voce di roadmap resta, con la riproduzione (sezione 7).

### 5.4 Il difftool con molti file

`bench_difftool_paths` (nuovo): `run_diff_tool` con n percorsi di file tracciati senza modifiche (git
non apre nessuno strumento), n crescente e poi a metà fino al limite.

- **Nodo Windows: il massimo è 834 percorsi** del repository di 100 000 file (28 caratteri per
  percorso, 39 sulla riga con `:(literal)` e lo spazio: 32 507 caratteri); con 835 il difftool non
  parte ("Failed to start git process: The filename or extension is too long. (os error 206)").
  In generale il limite è circa 32 700 / (lunghezza media del percorso + 11): con percorsi di 60
  caratteri (comuni in un progetto con cartelle profonde) circa 460 file, di 100 caratteri circa 290.
- Nodo Linux: nessun limite fino a 5 000 percorsi.
- Chi lo incontra: *Open in Diff Tool* su una selezione di molti file (le modifiche, Compare, un
  commit). Senza selezione (il commit intero, *Compare as Folders*) non si passano percorsi. L'errore
  è detto nella barra di stato, niente va perso.

Contro le soglie: non è un tempo, e il difftool che non parte non perde nulla: non ferma la 1.0. La
voce di roadmap ha ora la soglia misurata e un *Fatto quando* (sezione 7).

## 6. Che cosa non è stato misurato, e perché

- **Il costo dell'antivirus**: il nodo Windows ha la protezione in tempo reale spenta (scelta di
  Matteo); lo misura il *Performance Report* sul PC di lavoro, dopo la release.
- **Il lavoro vero di stage e discard** (il `git add` sul worker e il refresh dopo una modifica
  vera), **l'apertura a freddo** (la cache dei file del sistema resta calda), il commit, il push, il
  fetch, il checkout: il report non li misura, per scelta (voce di *Bassa priorità* "Ciò che il
  *Performance Report* non misura"). I numeri di questa fase non dicono che uno di questi serva: le
  soglie che passano passano con margine (apertura 0,3 s su 3 s, frame più lungo 28 ms su 50, clic
  13 ms su 100; lo spazio più lungo fra due frame, attesa dello schermo compresa, arriva a 41 ms su
  Windows); quella che non passa non dipende da loro.
- **macOS**: nessun Mac sui nodi (criterio 6 della proposta).
- **Il trackpad e Wayland**: non toccano le soglie; sono nella voce della fase 2b.
- **Le mediane dei benchmark** sono di una esecuzione per nodo (ognuno dà già mediana, p90 e massimo
  su decine o centinaia di frame): bastano a dire che nulla ha superato una soglia o è peggiorato
  oltre il rumore; non bastano per un confronto fine fra le due macchine, che non è lo scopo.
- **Il Cestino di sistema** nell'Hard Reset: spento, come nella misura del 06/12 (il suo costo è di
  `bench_discard`).
- **Il PC di lavoro di Matteo**: lì non c'è Claude; Matteo lancia il report dopo la release (sezione
  *Dopo la 0.31* del piano).

## 7. La roadmap

Nello stesso commit di questo documento, in [`ROADMAP.md`](../ROADMAP.md):

- **Aggiornata, *Alta priorità*: "Lettura in-process dello stato due volte più lenta di `git
  status` su Windows"**: i numeri dei due nodi e un *Fatto quando* (la rilettura entro 1,2 × nel
  report del nodo Windows e in quello del PC di lavoro, per esempio con `status_choice` che
  cronometra i due lettori anche senza sparse index; report prima/dopo nel commit). Ferma la 1.0.
- **Spostata da *Bassa* ad *Alta priorità*: "*Interactive Rebase 'a' onto 'b'* su Windows con più di
  790 commit già in `b`: il piano non parte"**, con la riproduzione e un *Fatto quando* più largo
  (`--stdin` o lotti anche in `cherry_pick_plan`, un test con 900 commit su Windows,
  `bench_rebase_onto` che legge `landed` sul nodo Windows). Ferma la 1.0. La voce di *Bassa
  priorità* è tolta (la stessa, ora in *Alta*).
- **Nuova, *Media priorità*: "Su un albero 'toccato' ogni rilettura dello stato rilegge il
  contenuto dei file"** (sezione 3), con un *Fatto quando*.
- **Aggiornate con i numeri, restano dove sono**: il costo del guard dell'Hard Reset (*Media*; il
  *Fatto quando* ora nomina `bench_hard_reset` e la prima lettura di un albero toccato), il
  `git diff` fermato con *Cancel* che lascia `index.lock` (*Bassa*; riprodotto), il difftool con
  molti file su Windows (*Bassa*; ha ora la soglia misurata e un *Fatto quando*), "Ciò che il
  *Performance Report* non misura" (*Bassa*; la fase 3 non ne chiede nessuna, resta il PC di
  lavoro).
- **Nuova, *Bassa priorità*: "L'heap dopo l'uscita da Compare e il diff unificato sopra i
  riferimenti della skill `performance`"** (sezione 4), con un *Fatto quando*.
- **Nessuna voce chiusa**: nessuno dei quattro punti è sparito con la misura.

## 8. Gli strumenti di misura aggiunti

Nessuno cambia l'app. Tutti nel commit di questa fase:
- `scripts/bench_repos.py rebase-onto <dir> [applied] [new]`: la storia della sezione 5.2.
- `crates/ctrlgit-core/tests/bench_hard_reset.rs`, `bench_rebase_onto.rs`, `bench_difftool_paths.rs`,
  `bench_cancel_diff_lock.rs`: `#[ignore]`, con `CTRLGIT_BENCH_REPO`; il modo d'uso in testa a
  ognuno. Quelli che cambiano il repository (Hard Reset, lock) chiedono un clone da perdere.
- `scripts/win.sh shot --node-repo target/<cartella>`: apre un repository già sul nodo Windows, sotto
  il `target\` del checkout, invece di spedirne uno (100 000 file non si spediscono a ogni job).
- Il passo `clip <nome>` del desk agent (`scripts/windows-desk-agent.ps1`): il testo degli appunti in
  `shots/clipNN-<nome>.txt`, così il testo del report arriva intero e non letto da uno screenshot.
- Le skill `windows-node` e `run-app` dicono come si usano gli ultimi due.

Fuori dal repository (nella cartella temporanea della sessione): il lettore degli appunti di X11 e i
tasti via XTest per Xvfb, lo script che crea `files100k` su Windows dal `.git` copiato.

## Appendice A: il testo integrale dei report

### Nodo Linux, report 1

```text
CtrlGit Performance Report
CtrlGit 0.30.1, release build · git version 2.56.0 · Omarchy (kernel 7.2.15-4-omarchy) · Intel(R) Core(TM) i5-8400 CPU @ 2.80GHz, 6 threads
Repository: 100,001 tracked files; 1,000 commits loaded, 22 changes; core.fscache=- core.untrackedCache=- core.fsmonitor=- index.sparse=- feature.manyFiles=-; status read by: in process
Criterion 3 of CtrlGit 1.0:
- Open until the graph is drawn: 0.13 s (median of 3, max 0.14 s), limit 3.00 s: pass
- Status read again: in process 74 ms, git status 79 ms (medians of 9; max 93 ms / 84 ms) = 0.94× git status, limit 1.2×: pass
- Scrolling, the longest frame: graph 3.6 ms (241 frames), lists 5.6 ms (182 frames), limit 50 ms: pass
- Clicks, the window stopped at most: stage 3.2 ms, discard 15 ms, diff 6.3 ms, the refresh after them 9.5 ms, limit 100 ms: pass
How: stage: on a changed file, from the click to the job queue, not run; discard: on a changed file, its question included (the guard's read on a thread: 32 ms median), answered Discard and stopped at the job queue, not run; diff: a changed file, 11 diff lines, drawn 3.8 ms after the click; the refresh after them: the refresh a stage or a discard ends with, run alone, read and shown in 91 ms (median); git status run as CtrlGit runs it (core.fsmonitor=false, no optional locks), after one untimed read of each; longest gap between frames while scrolling 15 ms (graph, p90 frame 3.4 ms).
Nothing in the repository was changed: stage and discard were timed up to the job queue and not run.
```

### Nodo Linux, report 2

```text
CtrlGit Performance Report
CtrlGit 0.30.1, release build · git version 2.56.0 · Omarchy (kernel 7.2.15-4-omarchy) · Intel(R) Core(TM) i5-8400 CPU @ 2.80GHz, 6 threads
Repository: 100,001 tracked files; 1,000 commits loaded, 22 changes; core.fscache=- core.untrackedCache=- core.fsmonitor=- index.sparse=- feature.manyFiles=-; status read by: in process
Criterion 3 of CtrlGit 1.0:
- Open until the graph is drawn: 0.13 s (median of 3, max 0.13 s), limit 3.00 s: pass
- Status read again: in process 85 ms, git status 78 ms (medians of 9; max 94 ms / 80 ms) = 1.09× git status, limit 1.2×: pass
- Scrolling, the longest frame: graph 3.6 ms (241 frames), lists 5.5 ms (182 frames), limit 50 ms: pass
- Clicks, the window stopped at most: stage 3.3 ms, discard 4.2 ms, diff 6.3 ms, the refresh after them 6.4 ms, limit 100 ms: pass
How: stage: on a changed file, from the click to the job queue, not run; discard: on a changed file, its question included (the guard's read on a thread: 21 ms median), answered Discard and stopped at the job queue, not run; diff: a changed file, 11 diff lines, drawn 3.8 ms after the click; the refresh after them: the refresh a stage or a discard ends with, run alone, read and shown in 92 ms (median); git status run as CtrlGit runs it (core.fsmonitor=false, no optional locks), after one untimed read of each; longest gap between frames while scrolling 15 ms (graph, p90 frame 3.4 ms).
Nothing in the repository was changed: stage and discard were timed up to the job queue and not run.
```

### Nodo Linux, report 3

```text
CtrlGit Performance Report
CtrlGit 0.30.1, release build · git version 2.56.0 · Omarchy (kernel 7.2.15-4-omarchy) · Intel(R) Core(TM) i5-8400 CPU @ 2.80GHz, 6 threads
Repository: 100,001 tracked files; 1,000 commits loaded, 22 changes; core.fscache=- core.untrackedCache=- core.fsmonitor=- index.sparse=- feature.manyFiles=-; status read by: in process
Criterion 3 of CtrlGit 1.0:
- Open until the graph is drawn: 0.11 s (median of 3, max 0.13 s), limit 3.00 s: pass
- Status read again: in process 82 ms, git status 78 ms (medians of 9; max 89 ms / 88 ms) = 1.05× git status, limit 1.2×: pass
- Scrolling, the longest frame: graph 3.8 ms (241 frames), lists 3.6 ms (182 frames), limit 50 ms: pass
- Clicks, the window stopped at most: stage 3.3 ms, discard 4.9 ms, diff 6.3 ms, the refresh after them 8.5 ms, limit 100 ms: pass
How: stage: on a changed file, from the click to the job queue, not run; discard: on a changed file, its question included (the guard's read on a thread: 22 ms median), answered Discard and stopped at the job queue, not run; diff: a changed file, 11 diff lines, drawn 3.8 ms after the click; the refresh after them: the refresh a stage or a discard ends with, run alone, read and shown in 107 ms (median); git status run as CtrlGit runs it (core.fsmonitor=false, no optional locks), after one untimed read of each; longest gap between frames while scrolling 15 ms (graph, p90 frame 3.4 ms).
Nothing in the repository was changed: stage and discard were timed up to the job queue and not run.
```

### Nodo Linux, report 4

```text
CtrlGit Performance Report
CtrlGit 0.30.1, release build · git version 2.56.0 · Omarchy (kernel 7.2.15-4-omarchy) · Intel(R) Core(TM) i5-8400 CPU @ 2.80GHz, 6 threads
Repository: 100,001 tracked files; 1,000 commits loaded, 22 changes; core.fscache=- core.untrackedCache=- core.fsmonitor=- index.sparse=- feature.manyFiles=-; status read by: in process
Criterion 3 of CtrlGit 1.0:
- Open until the graph is drawn: 0.12 s (median of 3, max 0.13 s), limit 3.00 s: pass
- Status read again: in process 86 ms, git status 77 ms (medians of 9; max 92 ms / 81 ms) = 1.11× git status, limit 1.2×: pass
- Scrolling, the longest frame: graph 4.4 ms (241 frames), lists 3.5 ms (182 frames), limit 50 ms: pass
- Clicks, the window stopped at most: stage 3.3 ms, discard 4.6 ms, diff 6.3 ms, the refresh after them 6.2 ms, limit 100 ms: pass
How: stage: on a changed file, from the click to the job queue, not run; discard: on a changed file, its question included (the guard's read on a thread: 32 ms median), answered Discard and stopped at the job queue, not run; diff: a changed file, 11 diff lines, drawn 3.8 ms after the click; the refresh after them: the refresh a stage or a discard ends with, run alone, read and shown in 97 ms (median); git status run as CtrlGit runs it (core.fsmonitor=false, no optional locks), after one untimed read of each; longest gap between frames while scrolling 15 ms (graph, p90 frame 3.4 ms).
Nothing in the repository was changed: stage and discard were timed up to the job queue and not run.
```

### Nodo Linux, report 5

```text
CtrlGit Performance Report
CtrlGit 0.30.1, release build · git version 2.56.0 · Omarchy (kernel 7.2.15-4-omarchy) · Intel(R) Core(TM) i5-8400 CPU @ 2.80GHz, 6 threads
Repository: 100,001 tracked files; 1,000 commits loaded, 22 changes; core.fscache=- core.untrackedCache=- core.fsmonitor=- index.sparse=- feature.manyFiles=-; status read by: in process
Criterion 3 of CtrlGit 1.0:
- Open until the graph is drawn: 0.11 s (median of 3, max 0.13 s), limit 3.00 s: pass
- Status read again: in process 81 ms, git status 77 ms (medians of 9; max 92 ms / 77 ms) = 1.05× git status, limit 1.2×: pass
- Scrolling, the longest frame: graph 3.5 ms (241 frames), lists 4.2 ms (182 frames), limit 50 ms: pass
- Clicks, the window stopped at most: stage 3.3 ms, discard 5.9 ms, diff 6.2 ms, the refresh after them 7.6 ms, limit 100 ms: pass
How: stage: on a changed file, from the click to the job queue, not run; discard: on a changed file, its question included (the guard's read on a thread: 35 ms median), answered Discard and stopped at the job queue, not run; diff: a changed file, 11 diff lines, drawn 3.8 ms after the click; the refresh after them: the refresh a stage or a discard ends with, run alone, read and shown in 94 ms (median); git status run as CtrlGit runs it (core.fsmonitor=false, no optional locks), after one untimed read of each; longest gap between frames while scrolling 16 ms (graph, p90 frame 3.4 ms).
Nothing in the repository was changed: stage and discard were timed up to the job queue and not run.
```

### Nodo Windows, report 1

```text
CtrlGit Performance Report
CtrlGit 0.30.1, release build · git version 2.56.1.windows.2 · Microsoft Windows 11 Pro 10.0.26300 · Intel(R) Core(TM) i5-10400T CPU @ 2.00GHz, 12 threads
Antivirus: Windows Defender (on); Defender real-time protection off, Normal mode
Repository: 100,001 tracked files; 1,000 commits loaded, 22 changes; core.fscache=true core.untrackedCache=- core.fsmonitor=- index.sparse=- feature.manyFiles=-; status read by: in process
Criterion 3 of CtrlGit 1.0:
- Open until the graph is drawn: 0.30 s (median of 3, max 0.32 s), limit 3.00 s: pass
- Status read again: in process 225 ms, git status 154 ms (medians of 9; max 239 ms / 160 ms) = 1.46× git status, limit 1.2×: FAIL
- Scrolling, the longest frame: graph 6.6 ms (241 frames), lists 6.8 ms (182 frames), limit 50 ms: pass
- Clicks, the window stopped at most: stage 3.5 ms, discard 6.9 ms, diff 4.7 ms, the refresh after them 11 ms, limit 100 ms: pass
How: stage: on a changed file, from the click to the job queue, not run; discard: on a changed file, its question included (the guard's read on a thread: 200 ms median), answered Discard and stopped at the job queue, not run; diff: a changed file, 11 diff lines, drawn 20 ms after the click; the refresh after them: the refresh a stage or a discard ends with, run alone, read and shown in 251 ms (median); git status run as CtrlGit runs it (core.fsmonitor=false, no optional locks), after one untimed read of each; longest gap between frames while scrolling 18 ms (graph, p90 frame 5.6 ms).
Nothing in the repository was changed: stage and discard were timed up to the job queue and not run.
```

### Nodo Windows, report 2

```text
CtrlGit Performance Report
CtrlGit 0.30.1, release build · git version 2.56.1.windows.2 · Microsoft Windows 11 Pro 10.0.26300 · Intel(R) Core(TM) i5-10400T CPU @ 2.00GHz, 12 threads
Antivirus: Windows Defender (on); Defender real-time protection off, Normal mode
Repository: 100,001 tracked files; 1,000 commits loaded, 22 changes; core.fscache=true core.untrackedCache=- core.fsmonitor=- index.sparse=- feature.manyFiles=-; status read by: in process
Criterion 3 of CtrlGit 1.0:
- Open until the graph is drawn: 0.31 s (median of 3, max 0.31 s), limit 3.00 s: pass
- Status read again: in process 228 ms, git status 155 ms (medians of 9; max 245 ms / 168 ms) = 1.47× git status, limit 1.2×: FAIL
- Scrolling, the longest frame: graph 28 ms (241 frames), lists 5.4 ms (182 frames), limit 50 ms: pass
- Clicks, the window stopped at most: stage 5.4 ms, discard 6.8 ms, diff 5.7 ms, the refresh after them 5.6 ms, limit 100 ms: pass
How: stage: on a changed file, from the click to the job queue, not run; discard: on a changed file, its question included (the guard's read on a thread: 184 ms median), answered Discard and stopped at the job queue, not run; diff: a changed file, 11 diff lines, drawn 20 ms after the click; the refresh after them: the refresh a stage or a discard ends with, run alone, read and shown in 251 ms (median); git status run as CtrlGit runs it (core.fsmonitor=false, no optional locks), after one untimed read of each; longest gap between frames while scrolling 41 ms (graph, p90 frame 5.7 ms).
Nothing in the repository was changed: stage and discard were timed up to the job queue and not run.
```

### Nodo Windows, report 3

```text
CtrlGit Performance Report
CtrlGit 0.30.1, release build · git version 2.56.1.windows.2 · Microsoft Windows 11 Pro 10.0.26300 · Intel(R) Core(TM) i5-10400T CPU @ 2.00GHz, 12 threads
Antivirus: Windows Defender (on); Defender real-time protection off, Normal mode
Repository: 100,001 tracked files; 1,000 commits loaded, 22 changes; core.fscache=true core.untrackedCache=- core.fsmonitor=- index.sparse=- feature.manyFiles=-; status read by: in process
Criterion 3 of CtrlGit 1.0:
- Open until the graph is drawn: 0.30 s (median of 3, max 0.32 s), limit 3.00 s: pass
- Status read again: in process 230 ms, git status 154 ms (medians of 9; max 248 ms / 173 ms) = 1.49× git status, limit 1.2×: FAIL
- Scrolling, the longest frame: graph 25 ms (241 frames), lists 5.7 ms (182 frames), limit 50 ms: pass
- Clicks, the window stopped at most: stage 5.4 ms, discard 6.3 ms, diff 5.4 ms, the refresh after them 8.4 ms, limit 100 ms: pass
How: stage: on a changed file, from the click to the job queue, not run; discard: on a changed file, its question included (the guard's read on a thread: 184 ms median), answered Discard and stopped at the job queue, not run; diff: a changed file, 11 diff lines, drawn 21 ms after the click; the refresh after them: the refresh a stage or a discard ends with, run alone, read and shown in 251 ms (median); git status run as CtrlGit runs it (core.fsmonitor=false, no optional locks), after one untimed read of each; longest gap between frames while scrolling 38 ms (graph, p90 frame 5.6 ms).
Nothing in the repository was changed: stage and discard were timed up to the job queue and not run.
```

### Nodo Windows, report 4

```text
CtrlGit Performance Report
CtrlGit 0.30.1, release build · git version 2.56.1.windows.2 · Microsoft Windows 11 Pro 10.0.26300 · Intel(R) Core(TM) i5-10400T CPU @ 2.00GHz, 12 threads
Antivirus: Windows Defender (on); Defender real-time protection off, Normal mode
Repository: 100,001 tracked files; 1,000 commits loaded, 22 changes; core.fscache=true core.untrackedCache=- core.fsmonitor=- index.sparse=- feature.manyFiles=-; status read by: in process
Criterion 3 of CtrlGit 1.0:
- Open until the graph is drawn: 0.30 s (median of 3, max 0.32 s), limit 3.00 s: pass
- Status read again: in process 228 ms, git status 155 ms (medians of 9; max 239 ms / 177 ms) = 1.47× git status, limit 1.2×: FAIL
- Scrolling, the longest frame: graph 17 ms (241 frames), lists 5.6 ms (182 frames), limit 50 ms: pass
- Clicks, the window stopped at most: stage 5.0 ms, discard 5.9 ms, diff 9.8 ms, the refresh after them 9.0 ms, limit 100 ms: pass
How: stage: on a changed file, from the click to the job queue, not run; discard: on a changed file, its question included (the guard's read on a thread: 185 ms median), answered Discard and stopped at the job queue, not run; diff: a changed file, 11 diff lines, drawn 24 ms after the click; the refresh after them: the refresh a stage or a discard ends with, run alone, read and shown in 250 ms (median); git status run as CtrlGit runs it (core.fsmonitor=false, no optional locks), after one untimed read of each; longest gap between frames while scrolling 30 ms (graph, p90 frame 5.6 ms).
Nothing in the repository was changed: stage and discard were timed up to the job queue and not run.
```

### Nodo Windows, report 5

```text
CtrlGit Performance Report
CtrlGit 0.30.1, release build · git version 2.56.1.windows.2 · Microsoft Windows 11 Pro 10.0.26300 · Intel(R) Core(TM) i5-10400T CPU @ 2.00GHz, 12 threads
Antivirus: Windows Defender (on); Defender real-time protection off, Normal mode
Repository: 100,001 tracked files; 1,000 commits loaded, 22 changes; core.fscache=true core.untrackedCache=- core.fsmonitor=- index.sparse=- feature.manyFiles=-; status read by: in process
Criterion 3 of CtrlGit 1.0:
- Open until the graph is drawn: 0.30 s (median of 3, max 0.30 s), limit 3.00 s: pass
- Status read again: in process 230 ms, git status 155 ms (medians of 9; max 237 ms / 171 ms) = 1.49× git status, limit 1.2×: FAIL
- Scrolling, the longest frame: graph 19 ms (241 frames), lists 5.8 ms (182 frames), limit 50 ms: pass
- Clicks, the window stopped at most: stage 5.4 ms, discard 5.9 ms, diff 6.8 ms, the refresh after them 13 ms, limit 100 ms: pass
How: stage: on a changed file, from the click to the job queue, not run; discard: on a changed file, its question included (the guard's read on a thread: 184 ms median), answered Discard and stopped at the job queue, not run; diff: a changed file, 11 diff lines, drawn 19 ms after the click; the refresh after them: the refresh a stage or a discard ends with, run alone, read and shown in 251 ms (median); git status run as CtrlGit runs it (core.fsmonitor=false, no optional locks), after one untimed read of each; longest gap between frames while scrolling 31 ms (graph, p90 frame 5.7 ms).
Nothing in the repository was changed: stage and discard were timed up to the job queue and not run.
```
