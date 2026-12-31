# Studio: la prova sul grafo mostrato (0.37, passo 3)

Del 30 e 31/12/2026, su `main` a `3cb68737`. È il passo 3 della voce *La storia lunga* di [`docs/ROADMAP.md`](../ROADMAP.md): dice che cosa si
confronta, che cosa no, le eccezioni e i guasti, prima del codice. I passi 4, 5 e 6 non si uniscono se questa prova trova un solo grafo
sbagliato, quindi vale quanto è capace di accorgersi di un errore. In fondo, *Com'è andata*.

## Che cosa cambia rispetto al prototipo

La prova del prototipo ([ANALISI, sezione 3.6](ANALISI_F1_F6.md)) aveva tre punti ciechi:

1. **Il termine di paragone passava dal codice di CtrlGit**: la rilettura «con git» usava la stessa funzione del nucleo, con le stesse
   regole per l'ordine, il limite e gli stash. Un errore lì sarebbe stato uguale da tutte e due le parti.
2. **Guardava le linee conservate, non quelle dipinte.** Le righe in vista si ricostruiscono a parte dall'elenco compatto.
3. **La pagina arrivata tardi dipendeva dal caso**: 2 volte su 1 084.

Un quarto lo ha trovato la contro-revisione: **chiedeva sempre un aggiornamento prima di guardare**, che guarisce ciò che era sbagliato.

## Che cosa si confronta

Dopo ogni gruppo di azioni si aspetta che l'app sia ferma e si guarda il grafo **due volte**: come lo ha lasciato l'ultima azione, e dopo
l'aggiornamento che l'app fa da sola ogni pochi secondi (o F5), che non deve spostare niente.

| Controllo | Contro che cosa | Da chi è indipendente |
| :--- | :--- | :--- |
| **La vista**: *solo*, rami nascosti, cartella, *First-Parent*, da un commit, ricerca | ciò che la prova ha chiesto, tenuto da lei scheda per scheda | dall'app |
| **Le righe**: codice, genitori, autore, data, titolo, descrizione, ordine, quante sono, «ce ne sono altre» | `git log` lanciato dalla prova con le sue punte, e l'ordine «figli prima dei genitori» riscritto nella prova | da tutto il nucleo |
| **Le linee**: colonna, colore, tratteggio, di ogni riga caricata | le stesse righe di git disposte da capo | da pagine, riuso e passaggi fra thread; non dal codice che dispone le linee |
| **Dove portano le linee, e il loro aspetto** | un inseguitore che scende riga per riga: ogni linea finisce in un genitore, ogni genitore caricato è raggiunto, nessuna cambia aspetto per strada | dal codice che dispone le linee |
| **Ciò che è dipinto** nelle righe in vista: codice, titolo, testo, autore, data, nomi, ogni segmento e curva, il pallino e il suo colore; niente dipinto sopra; la vista piena fino in fondo | le forme che la finestra manda allo schermo, dov'è e in più punti a caso | dal disegno e dall'elenco compatto |
| **I nomi**: rami con quello corrente, tag, stash, worktree, in ogni vista | `git for-each-ref`, `git worktree list` | dal nucleo |
| **Il posto**: il commit in cima e quanto è scorsa la vista | dov'era prima dell'aggiornamento | dall'app |

Il confronto **non fa ridisporre niente** all'app: legge ciò che l'ultimo fotogramma ha lasciato. In più, **nei fotogrammi di passaggio**, mentre
le letture sono in corso, righe, linee e forme dipinte devono essere coerenti fra loro.

## Che cosa si fa

Azioni a caso, spesso senza aspettare la precedente: commit, amend, reset, merge fino a sei genitori, rami, tag, stash, file modificati, commit
che arrivano da fuori fra quelli già mostrati, *solo*, rami, tag e stash nascosti, *First-Parent*, filtro per cartella, altre pagine, scorrimento, grafo da
un commit e ritorno, *Show in Graph*, ricerca aperta e chiusa, cambio di scheda. Tre incroci si fanno **apposta**, trattenendo una risposta: la
pagina che arriva dopo l'aggiornamento, l'aggiornamento che arriva dopo la pagina, la pagina che arriva dopo essere usciti e rientrati nella
scheda. Alla fine di ogni storia si carica tutto e si confronta l'intero.

Le storie si generano in Rust con `git fast-import`: date indietro, avanti e uguali, merge con molti genitori, più radici, stash. Cinque
tipi: semplice, con worktree collegati (uno aperto come seconda scheda, uno senza ramo che si sposta), *shallow* poi completata, con commit
prima del 1970, e lunga (oltre 5 000 commit, con la lettura in anticipo vera dell'app). Il seme decide storia e azioni.

## Le eccezioni

**Nessuna per un difetto.** La prima stesura ne dichiarava cinque (D21, D26, il nome di un worktree che si muove, le righe in meno, il salto contato dal
limite), da togliere nei passi 4 e 6. Matteo ha chiesto perché lasciarli (30/12/2026): sono stati corretti qui, e la prova ora pretende il grafo giusto. Ciò
che si conta e si stampa come *known* è giusto, e non ancora completo, o in un ordine che le schede lasciano libero:

| Nome | Che cosa vuol dire |
| :--- | :--- |
| **appena oltre** | un commit datato prima di un genitore già mostrato è oltre l'ultima riga: lo porta la pagina dopo |
| **stash oltre** | in *solo*, uno stash fatto su un commit non ancora caricato non si vede ancora |
| **stessa data** | nell'elenco di una ricerca aggiornata, commit con la stessa data in un altro ordine, come dice la scheda; dopo F5 no |
| **nascosti spariti** | il ramo nascosto non c'è più: le righe sono quelle di prima, i commit dello stesso secondo in un altro ordine |

## I guasti

Un interruttore che esiste solo nei test (`graph_faults.rs`, sotto `#[cfg(test)]`) guasta il prodotto in un punto alla volta. Un test della suite
pretende che ognuno sia visto; i passi 4–6 aggiungono i loro. I grafi sbagliati, su circa 2 260 (30 storie da 60 azioni):

| Guasto | Sbagliati |
| :--- | :--- |
| una pagina arrivata tardi si aggiunge lo stesso | 6 |
| una riga tolta | 1 694 |
| un genitore cambiato | 1 677 |
| le linee di prima tenute, con il secondo controllo del disegno acceso | **18** |
| le linee di prima tenute, spento anche quello | **1 568** |
| una linea non dipinta | 1 670 |
| le righe di prima tenute fino all'aggiornamento dopo | 171 |
| una rilettura su quattro butta le pagine caricate | 101 |
| i rami nascosti dimenticati | 331 |
| la vista torna in cima | 424 |
| i nomi della riga sotto | 2 030 |
| metà vista dipinta | 1 753 |

**Il secondo controllo del disegno nasconde ancora le linee vecchie.** `update_cache` le rifà sul thread della finestra se cambiano il numero di righe, la
prima riga, HEAD o la riga delle modifiche: di 1 568 grafi sbagliati se ne vedono 18. Fra i nascosti c'è il caso della riga delle modifiche che compare,
come nel prototipo. La prova stampa quante volte le linee si rifanno sul thread della finestra: il passo 5 deve portarle a zero, e poi togliere quel
controllo.

## Com'è andata

### I numeri

Codice finale, in release.

| | Linux | Windows |
| :--- | :--- | :--- |
| storie / azioni | 120 / 7 200 | 120 / 7 200 |
| grafi confrontati | 9 073 | 9 066 |
| visti di passaggio | 7 687 | 7 725 |
| righe confrontate / dipinte | 1 706 975 / 471 360 | 1 704 898 / 470 882 |
| **sbagliati** | **0** | **0** |
| appena oltre / stash oltre / stessa data / nascosti spariti | 2 429 / 41 / 1 / 2 | 2 430 / 47 / 1 / 2 |
| linee rifatte sul thread della finestra, tutte / una pagina | 1 687 / 158 | 1 692 / 200 |
| tempo | 111 s | 935 s |

Con **semi nuovi** su Linux la caccia è andata avanti finché un gruppo mai visto non è passato pulito. Alla fine: 1 920 storie (semi da
50 000, 60 000, 70 000 e 80 000, 480 ciascuno), circa 143 500 grafi, **0 sbagliati**; l'ultimo gruppo alla sua prima corsa. I gruppi prima
hanno trovato i casi rari qui sotto, circa uno o due ogni 480 storie: le 120 di ogni volta non li vedono. Prima di unire un passo della storia lunga
conviene lanciarne almeno 480 con semi nuovi (8 minuti).

Nella suite la prova aggiunge cinque test. I test dell'interfaccia passano da 126 a 134 s su Linux.

**La suite completa sul codice finale.** Linux: 4 440 passati, 0 falliti. Windows: il nucleo e il resto 2 411 passati, 0 falliti; l'interfaccia 1 648 passati
e 194 falliti; **rifatta sul codice unito a `main`, 1 815 passati, 0 falliti**. La causa, trovata dalla regia e poi riprodotta, è fuori da CtrlGit: la memoria condivisa di Git per Windows (msys) resta fatta a
metà quando un test uccide `sh`, e ogni `sh` dopo aspetta 15 secondi e muore (`add_item ("/") failed, errno 1`). Dei 194, 70 lo scrivono; gli altri 124
aspettavano un hook, un editor, un sottomodulo o un trasporto di git, cioè `sh`. Fra questi uno dei cinque test di questa prova, fermo su
`git clone file://…` dopo 54 secondi: che sia la stessa causa è dedotto, perché quel test non scrive l'errore di git. La suite di Windows era passata tutta
(4 250, 0 falliti) la notte stessa, prima delle ultime correzioni (difetti 11, 12 e 13).

### I difetti trovati, tutti corretti

Ognuno con un test visto fallire prima.

| # | Che cosa si vedeva | Come è uscito |
| :--- | :--- | :--- |
| 1 | in *solo* uno stash mancava, con il suo commit mostrato, anche a storia tutta caricata (date indietro) | la prova |
| 2 | un commit due volte, o mancante, se ne arrivava un altro mentre git leggeva la storia (clone *shallow*, filtro per cartella) | la prova, 1 volta su 42 000 |
| 3 | dopo `fetch --unshallow` nel terminale, altre righe caricate davano commit doppi e mancanti (D21, più grave di quanto scritto) | la seconda contro-revisione |
| 4 | un commit prima del 1970 in fondo invece che in cima (D26) | già noto |
| 5 | il nome di un altro worktree fermo sul commit di prima fino a F5 | la prova |
| 6 | con rami nascosti, i commit dello stesso secondo in un ordine o in un altro a seconda di chi legge | la prova |
| 7 | una pagina incrociata con un aggiornamento, o riletta con più righe del limite, toglieva righe; *Show in Graph* non scendeva | la prova |
| 8 | il grafo vuoto per qualche fotogramma quando la lista diventa più corta | la prova |
| 9 | un salto rimasto in sospeso sotto una ricerca riaperta, che spostava il grafo più tardi | la prova, semi nuovi |
| 10 | *Show in Graph* su un commit di un ramo nascosto non faceva nulla e toglieva la selezione, se in quel momento arrivava l'ultima pagina | la prova, un seme nuovo su 480 |
| 11 | con un ramo solo o dei rami nascosti, **il grafo vuoto senza dirlo** se un ramo veniva cancellato fra la lettura dei rami e quella della storia; se il suo file era bloccato in quel momento, il ramo mancava e basta. Ora la storia parte dai commit appena letti con i rami | la prova, semi nuovi; la quarta contro-revisione |
| 12 | i commit dello stesso secondo trovati da una ricerca in un ordine diverso dal grafo, con un `origin/HEAD` | la prova, semi nuovi |
| 13 | il grafo vuoto per un fotogramma tornando su una scheda, o dopo una ricerca senza risultati: l'area che scorre era dove l'aveva lasciata l'altra | la prova, semi nuovi |
| 14 | un **salto perso** se la storia si muoveva mentre arrivavano le pagine (nota del passo 2) | la quarta contro-revisione |
| 15 | i test dell'interfaccia, lanciati da un hook o da `rebase --exec` in un worktree, scrivevano nel repository di chi li lancia (`GIT_DIR`) | la prima contro-revisione |
| 16 | un test del passo 2 (`graph_from_commit__from_a_commit_found_…`) falliva 1 volta su 4 a macchina carica: `all_read` non aspettava le pagine | la suite |

Tre sono scelte di Matteo (30/12/2026): il worktree si segue rileggendo **solo i nomi**, mai la storia, che un rebase altrove farebbe rileggere a ogni passo; con
rami nascosti vale l'ordine del caso normale; D26 anticipato dal passo 4. L'aggiornamento periodico fa in più uno `stat` per `shallow`, la lettura di
`worktrees/` e, per ogni altro worktree, un elenco della sua cartella e due `stat`: misurato in release,
un aggiornamento che non trova novità, con 0, 10 e 50 altri worktree: 2,1 / 2,2 / 2,6 ms su Linux, 7,5 / 9,1 / 15,4 su Windows (senza antivirus), su
un thread a parte.

### La prima versione non bastava

La prima versione dava zero sbagliati e vedeva i quattro guasti chiesti. Un **contro-revisore indipendente**, con il codice e senza le mie conclusioni, ha
messo nel prodotto venti difetti, e **quattordici passavano**: le righe vecchie tenute fino all'aggiornamento dopo (la prova ne chiedeva sempre uno, che le
guariva), le pagine buttate, i rami nascosti dimenticati (che cosa era stato chiesto si rileggeva dall'app), nomi, colori, testi, metà vista vuota, vista che salta
in cima. Ora tutti e venti si vedono, e sei sono guasti fissi della suite.

Un **secondo** ha letto le correzioni e la prova rifatta: le correzioni reggono, con quattro ritocchi fatti; quattro difetti passavano ancora (corsie e
colori scelti male, grafo vuoto durante una lettura, vista che salta quando la storia cambia, un falso «non letto»). Anche questi ora si vedono, provati
uno per uno.

Un **terzo** ha letto solo le correzioni dei difetti 4–9, scritte dopo, e ci ha trovato quattro difetti nuovi, tutti dimostrati e corretti con un test:
con un ramo nascosto i tag erano dati a git per nome, uno per uno (con 20 000 tag una ricerca o un salto passava da 0,1 a 6–7 s, in debug), e un tag dal nome non
UTF-8 perdeva i suoi commit; di un altro worktree restavano scritti il lucchetto e «rebase» dopo la fine; vicino al fondo i commit si spostavano fino a
una riga quando spariva la riga delle modifiche. Intanto la prova con semi nuovi ha trovato un ritocco sbagliato mio (il grafo ancora vuoto per un
fotogramma, 11 volte in 600 storie) e il difetto 10. Lo stesso revisore ha poi riletto questi
ritocchi e ne ha trovati altri tre da chiudere, chiusi: gli altri worktree in *reftable*, un cherry-pick lasciato con `--quit`, uno stash cancellato
mentre il grafo ci andava.

Un **quarto** revisore, nuovo, ha letto queste tre: una era troppo larga (un commit riscritto durante il salto non era più seguito) e attorno c'erano
difetti di prima, corretti: il **salto perso** quando la storia si muove mentre arrivano le pagine (nota del passo 2 in `ROADMAP.md`), uno stash cancellato
che tornava scelto, il motivo di un lucchetto e i rami tenuti da un rebase altrove che non si aggiornavano. Ha riletto anche queste,
in due giri: un salto ripartito riportava indietro la vista che l'utente aveva spostato a mano, e metà di un test non provava nulla. Corretti come ha
indicato. Lo stesso revisore ha letto anche le correzioni dei difetti 11, 12 e 13; su sua nota il difetto 11 è stato rifatto alla radice.

**Anche la prova ha sbagliato**, con i semi nuovi: cinque segnalazioni erano sue, non dell'app (due cambi di scheda senza un fotogramma in mezzo, una lista
di una ricerca di fatto già in cima, uno stash nascosto prima che l'app lo conoscesse, uno stash fatto su un altro stash, il clone di un clone incompleto).
Corretti i controlli, senza renderli più larghi del caso.

### Che cosa non copre

- Repository *reftable* e SHA-256, grafts e `git replace`; le firme, gli avatar e lo stato della CI accanto alle righe.
- Il grafo nella finestra vera (GPU), il trascinamento della barra e delle colonne, il mouse sulle righe. La vista si sposta impostando la posizione.
- Gli aggiornamenti periodici e l'osservatore dei file sono spenti: li chiede la prova. Le storie lunghe arrivano a 5 500 commit, non a 300 000.
- Il seme ripete storia e azioni, non quanto è avanti una lettura quando arriva l'azione dopo: un errore raro può volere più giri dello stesso seme.
- Le 1 920 storie con semi nuovi sono girate solo su Linux; su Windows le 120 di sempre.
- macOS: gira solo la versione della suite, nella CI.
