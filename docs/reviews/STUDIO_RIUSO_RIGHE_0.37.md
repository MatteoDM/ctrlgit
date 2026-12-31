# Studio: l'aggiornamento che riusa le righe (0.37, passo 4)

Del 31/12/2026, su `main` a `2b793d47`. È il passo 4 della voce *La storia lunga* di [`docs/ROADMAP.md`](../ROADMAP.md), con le tre cose
trovate il 31/12 provando il kernel. I limiti e le decisioni di Matteo sono lì e qui non si riaprono. In fondo, *Com'è andata*.

## Prima

Ogni azione finisce con un aggiornamento completo. Oltre la prima pagina rileggeva ogni commit caricato dal suo oggetto, ne teneva due copie finché
quella vecchia non era liberata, e ridisponeva tutte le linee: 3,1 s a 300 000 righe, 35 s sul kernel, anche dopo uno stage, che la storia non la
tocca. Solo la prima pagina (al più 8 MB) restava in una cache del nucleo, senza un proprietario: una lettura che finiva dopo aver lasciato la
scheda ce la rimetteva.

## Il disegno

**Le righe portano con sé la loro provenienza.** `RepoState::rows` è un `Rows` (`crates/ctrlgit-core/src/rows.rs`): una lista di commit condivisi
(`Arc<Row>`), che si copia per puntatore, con dentro **di quale lettura è**. Chi cambia la lista in qualunque modo che non sia aggiungere la pagina
seguente perde quel segno. Così nessun punto del codice deve ricordarsi di che righe si tratta: era il motivo di quasi tutti i «25 punti in silenzio»
contati dall'analisi.

Due regole, ognuna in un posto solo:

1. **Un commit si riusa solo se l'ha letto la camminata in process dal suo oggetto.** Il segno è nella riga (`WalkedAt`, la data con cui la camminata lo
   ordina): una riga di git non l'ha, quindi non si può riusare nemmeno per sbaglio. git riscrive i genitori con un filtro per cartella, un clone
   *shallow*, i grafts e `git replace`.
2. **La lista intera si riusa solo per la stessa storia** (`HistoryKey`): stessi file dei riferimenti, stessi commit a cui puntano (due scritture nello
   stesso istante di un orologio grosso), stessi tagli, stessi argomenti, stessa vista, e almeno le righe chieste.

**La finestra dà all'aggiornamento ciò che ha** (`Shown`), e nient'altro lo tiene: niente cache nel nucleo. Lasciata la scheda, le righe se ne vanno
con lei, anche se una lettura è a metà. Per questo la cache della prima pagina, con il suo tetto di 8 MB, non c'è più: il criterio «il tetto conta i testi
e non solo i puntatori» era per una cache che non esiste. Resta pronta la scheda ferma alla prima pagina, come prima.

**A storia ferma** restano righe, linee, indice, risposte trovate su quelle righe e la pagina in arrivo; si rifanno solo i nomi accanto ai commit. Se compare o
sparisce la riga delle modifiche le linee si rifanno, sul thread dell'aggiornamento.

**F5 e il *Performance Report*** non danno niente all'aggiornamento: rilegge tutto, e gli oggetti li prende dal disco, non dalla memoria di gix. Vale
anche se F5 arriva con un aggiornamento in corso, e con l'imbuto acceso.

**La vista non scivola.** Quando la storia si muove si cerca, dalla prima riga in vista in giù, il primo commit che c'è ancora, e la vista va dove è lui. Chi
è in cima resta in cima e vede i commit nuovi. Una vista in viaggio verso un commit arriva a quello. Il commit a cui la vista è tenuta si ricorda finché un
fotogramma non la disegna: due aggiornamenti con il grafo coperto da un diff non la perdono. Se arrivano più commit di quante righe ci sono sotto, l'aggiornamento
legge oltre finché la vista ci può stare, con le righe fino al suo bordo in basso: al più 50 000 righe in più (la soglia del salto vicino), una pagina per volta, e
solo se il grafo è ancora lo stesso.

**Il commit cercato dal suo codice** si legge dal codice prima di camminare ed è il primo dell'elenco. Se il grafo non lo mostra lo si sa solo alla fine, e la
riga lo dice allora. Il conteggio non cambia.

**Il *Fast-forward* di un commit non caricato** aspetta la risposta di git, chiesta una volta su un thread come per le voci che riscrivono la storia: non
appare prima, così il menu non cambia sotto il puntatore nel caso comune.

Dei nove punti di *Che cosa insegna alla 0.36*, quelli del passo 4: il 5 (un antenato perso è detto da F5, le righe sopra restano), il 6 (avanti e indietro
di un ramo si contano una volta per la coppia di commit), il 7 (già fatto nel passo 3), l'8 (molti commit scelti in fondo).

## Rischi

| Rischio | Come si vede | Prova |
| :--- | :--- | :--- |
| Righe di git riusate | commit mancanti usciti da un filtro per cartella, o dopo aver completato un clone | guasto `git-rows-reused`; `repo_refresh__rows_git_gave_are_never_given_again` |
| La storia si è mossa e pare ferma | il commit nuovo non compare | guasto `history-taken-as-still` |
| Linee vecchie tenute | la riga delle modifiche senza linea, o una linea verso il nulla | guasto `lines-kept`, oltre a `old-lines` |
| La vista scivola | le righe scendono mentre le guardi | guasto `view-pushed`; la prova ora pretende il posto **per commit**, non per numero di riga |
| Un oggetto rovinato resta nascosto | niente, finché la riga è tenuta | accettato; F5 lo dice |

## Com'è andata

Fatta il 31/12/2026 come nel disegno, in due commit: il passo, e le correzioni nate dalla rilettura della regia (in fondo a *Il contro-revisore*). Nessun limite accettato è superato.

### Le misure

Prima: `main` a `2b793d47`. Dopo: questo passo. Versioni alternate, due giri, macchina ferma; tempi dall'azione al grafo aggiornato, in release. Il benchmark è
`bench_refresh_deep`, il comando è in [`DEVELOPMENT.md`](../DEVELOPMENT.md).

**Con 300 360 commit caricati**

| | Linux prima | Linux dopo | limite | Windows prima | Windows dopo | limite |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| uno stage | 3,13–3,31 s | **0,045–0,053 s** | 0,15 | 3,81–3,94 s | **0,080–0,085 s** | 0,25 |
| un commit | 3,10–3,26 s | **1,51–1,57 s** | 1,8 | 3,70–3,89 s | **1,74–1,84 s** | 2,1 |
| memoria dopo un commit | 509–559 MB | **259–310 MB** | 350 | 502–599 MB | **256–305 MB** | 350 |
| 1 000 commit scelti in fondo, fotogramma peggiore | 5 356–5 563 ms | **3,4–4,1 ms** | 50 | 4 426–4 448 ms | **4,5–4,7 ms** | 50 |
| prima modifica di un file (passo 5) | 1,16–1,2 s | uguale | | 1,2 s | uguale | |

**Con la sola prima pagina** (limite: non oltre il 20 % in più)

| | Linux prima | Linux dopo | Windows prima | Windows dopo |
| :--- | ---: | ---: | ---: | ---: |
| 300 000 commit, uno stage | 49–56 ms | 45–51 ms | 98–99 ms | 79–83 ms |
| 300 000 commit, un commit | 67–76 ms | 55–60 ms | 125–128 ms | 97–99 ms |
| il repository di CtrlGit, uno stage | 8–9 ms | 8–9 ms | | |
| il repository di CtrlGit, un commit | 11–23 ms | 8–11 ms | | |

**Il kernel intero**, 1 510 634 commit caricati, su una copia, solo Linux: uno stage 35,7–36,4 → 0,12–0,13 s; un commit 36,5–36,9 → 18,1–18,3 s; memoria 2,6–2,8
→ 1,7 GB; 1 000 commit scelti, fotogramma peggiore 29,7 s → 9,2 ms. La prima modifica resta 16 s, a finestra ferma: è il passo 5. Un commit cercato dal suo codice
è il primo dopo 8–9 ms (arrivava dopo circa 9 s), con gli stessi conteggi di prima.

**La soglia del salto vicino**, 51 419 commit: uno stage 0,38–0,40 → 0,03 s, un commit 0,36–0,40 → 0,15 s, memoria 143–179 → 43–80 MB; caricarli tutti 0,41 s. Resta 50 000.

Le misure delle prime due tabelle e del kernel sono del codice finale; la ricerca per codice e la soglia sono di prima della terza lettura, che non le tocca.

### La prova del grafo

| | storie | grafi confrontati | sbagliati |
| :--- | ---: | ---: | ---: |
| Linux, le 120 di sempre | 120 | 9 080 | **0** |
| Linux, semi 500000–500479 | 480 | 35 896 | **0** |
| Linux, semi 600000–600479, mai usati prima | 480 | 35 711 | **0** |
| Windows, le 120 di sempre | 120 | 9 064 | **0** |

Prima delle ultime correzioni erano già passate pulite altre 1 560 storie con semi nuovi (200000, 300000 e 400000, 480 ciascuno, e le 120). I 200000 alla prima corsa avevano
trovato i due casi qui sotto; i 500000 un allarme falso. Su Windows non sono girati semi nuovi.

I quattro guasti nuovi, su 30 storie (circa 2 260 grafi): righe di git riusate 74 sbagliati, storia presa per ferma 785, vista che scivola 64, linee tenute quando
la riga delle modifiche compare: visto. I sedici guasti girano nella suite, su meno storie, e si vedono tutti.

La prova ora giudica la vista **fotogramma per fotogramma e per commit**, senza tolleranza se non ai bordi della storia. Prima confrontava due momenti lontani, e dopo più aggiornamenti di fila dava un allarme
falso (semi 7030 e 200171). Altri sette allarmi della prima corsa erano suoi: abbassava il numero di righe chieste per farne arrivare altre.
L'ultimo, il seme 500244, falliva anche sul codice di prima: la prova saltava a un commit fatto nel terminale che l'app non aveva ancora letto, e il grafo da lì in giù era giusto. Ora
fa rileggere prima.

### I difetti che c'erano già

Trovati dalla prova con semi nuovi, corretti, con un test ciascuno.

| Che cosa si vedeva | Seme |
| :--- | :--- |
| con l'imbuto acceso l'elenco tornava in cima dopo la cancellazione di un ramo nascosto | 100306 |
| in *solo*, con un filtro per percorso, la ricerca elencava stash che quel percorso non lo toccano | 200417 |

### Il contro-revisore

Due revisori indipendenti, in quattro letture, provando i difetti che ipotizzavano. Nessuna ha trovato un commit sbagliato, mancante o doppio.

**La prima lettura** ha trovato un difetto che fermava il passo: se il disco non rispondeva mentre si scorreva, la storia restava tagliata lì per sempre, perché
le righe tenute sembravano complete. E altri sei: la vista scivolava se arrivavano più commit delle righe sotto; *F5* prendeva gli oggetti dalla memoria; *F5* con
l'imbuto acceso; uno stash in *solo* cercato dal suo codice dopo un aggiornamento; il seme 7030; circa 5 ms di lavoro sul thread della finestra che crescevano con le righe.

**La seconda**, sulle correzioni, ne ha trovati quattro, tutti nati da quelle: i commit nuovi nascosti a chi era in cima; la lettura «oltre» che partiva anche cambiando vista;
una rilettura in *solo* con uno stash; il viaggio verso un commit che finiva oltre le righe caricate. Ha anche messo nel codice dei difetti che nessun test vedeva: ora
c'è un test per ognuno.

**La terza**, di un revisore nuovo sulle ultime correzioni, sei difetti: la vista scivolava ancora se il suo commit restava fra le righe lette ma con meno di uno schermo sotto;
cancellato un ramo lungo in vista si leggevano fino a 50 000 commit per niente; il *Performance Report* misurava più di un'apertura; con due posti da tenere, uno sparito faceva
perdere l'altro; una vista tornata in cima mentre il grafo era coperto si perdeva cambiando scheda; con *First-Parent*, *solo* e un filtro per percorso la ricerca non trovava uno
stash mostrato. Ha notato anche che la prova scusava qualunque scivolata vicino alla fine delle righe **caricate**, e una riga di scarto a ogni fotogramma: ora non più.

**La quarta**, sulle correzioni della terza, due: vicino al fondo le righe caricate raddoppiavano ogni volta che arrivavano pochi commit; un conto sbagliato di uno all'ultima riga.
Dei diciassette guasti messi nel codice dal secondo revisore otto non li vedeva nessun test: ora tutti e otto, rimessi uno per uno, fanno
fallire un test.

Tutto corretto, con un test per ogni difetto. Le ultime due correzioni, piccole, non le ha rilette nessuno: le coprono i loro test e la prova, rifatta dopo.

### La rilettura della regia

Fatta sul primo commit, con una ricerca a caso che cambia tutto ciò da cui le righe dipendono. Cinque cose, corrette nel secondo:

1. **Mancavano commit dopo `git replace -d` a repository aperto.** gitoxide prende le sostituzioni quando apre il repository, che resta aperto: la camminata leggeva
   ancora i genitori sostituiti. C'era già, ma prima bastava una scrittura della configurazione a guarirlo; con il riuso le righe sbagliate restavano. Ora una lettura intera
   riapre il repository se le sostituzioni sono altre, e una camminata rifiuta un repository aperto con sostituzioni tolte. Anche il conto *avanti e indietro* e i
   dettagli già letti seguono.
2. Dopo *F5* con l'imbuto acceso ogni aggiornamento riapriva il repository, fino alla chiusura dell'imbuto. Ora una volta per richiesta.
3. La vista scivolava se si scorreva **mentre** un aggiornamento leggeva. Ora si rilegge una volta in più, mai due di fila.
4. *Avanti e indietro* non guardava `shallow` e `info/grafts` quando i genitori sono sul disco (c'era già). Ora lì conta git.
5. Con i riferimenti che continuano a muoversi la vista poteva costare otto letture intere di fila. Ora due al più.

`git replace` è entrato nella prova del grafo, con dadi suoi: le altre azioni di ogni seme restano quelle. Ha trovato subito, seme 33, che la prima correzione del punto 1 non bastava, se
la sostituzione si toglie durante la lettura.

Un **terzo revisore** indipendente ha letto queste correzioni: nessuna da rifare, sette ritocchi. Due stat in più per ogni ramo; una lettura scartata liberata sul thread della finestra; dettagli di un
commit letti a cavallo di una sostituzione; *F5* che scorrendo non diceva di aver finito; un segno che passava da una scheda all'altra; un panico, vecchio, se una sostituzione è un riferimento
simbolico; il pannello dei dettagli, in `ROADMAP.md`. Dei suoi otto guasti sette non li vedeva nessun test: sei ora sì, il settimo è stato tolto semplificando il codice. I ritocchi non sono stati
riletti da altri: li coprono i test e la prova.

Dopo tutte le correzioni, ritocchi compresi:

| | Linux | Windows |
| :--- | :--- | :--- |
| test | tutto il workspace: 4 544 passati, 0 falliti | il nucleo nei gruppi toccati, 897, e tutta l'interfaccia, 1 897: 0 falliti |
| prova del grafo, le 120 storie di sempre | 9 070 grafi, 0 sbagliati | 9 057 grafi, 0 sbagliati |
| prova, 480 storie nuove (semi 900000–900479) | 35 713 grafi, 0 sbagliati | 35 683 grafi, 0 sbagliati |
| stage, 300 000 commit tutti caricati | 0,045–0,051 s (prima 0,044–0,048) | 0,080–0,083 s (prima 0,080–0,085) |
| commit, tutti caricati | 1,48–1,50 s (prima 1,49–1,52) | 1,74–1,84 s (prima 1,74–1,84) |
| commit con 1 000 commit selezionati, fotogramma peggiore | 3,9–5,9 ms (prima 3,3–3,4) | 5,0–5,5 ms (prima 3,9–4,7) |
| stage e commit, solo la prima pagina | 46–53 e 53–62 ms (prima 46–50 e 51–58) | 79–83 e 96–99 ms (prima 79–83 e 97–99) |

«Prima» è il primo commit. Nelle 600 storie 446 commit sono stati sostituiti e 299 rimessi. Clippy pulito sui due nodi e sul
codice per macOS. Il fotogramma con 1 000 commit selezionati è circa 1 ms più lungo, in due giri per nodo: può essere rumore, la causa non è stata cercata.

### Nella finestra vera

Su Linux, 51 000 commit: la vista e la selezione restano ferme con 90 commit che arrivano dal terminale, con uno stage e con *F5*; in cima i commit nuovi si vedono. Sul
kernel: il commit cercato dal codice è il primo subito, 1 088 trovati; il menu non offre *Fast-forward* e chiede a git una volta sola.

### Le suite

- **Linux**, tutto il workspace: 4 531 passati, 0 falliti. Dopo è cambiata solo la prova del grafo (il falso allarme qui sopra), rifatta con i suoi test.
- **Windows**: 4 335 passati, 0 falliti, in due parti: il nucleo prima delle correzioni della terza lettura, l'interfaccia e i due gruppi del nucleo che toccano (ricerca e
  pagine, 72 test) dopo. Clippy pulito sui due nodi.

La prova generata sul codice nell'imbuto prendeva dieci minuti su Windows: nella suite sono 6 storie invece di 24 (le 24 sono passate su Linux e su Windows).

### Che cosa non copre

- macOS, e Windows con un antivirus acceso: non misurati. La finestra vera su Windows non è stata guardata.
- Un `info/grafts` scritto a mano si vede alla prima lettura intera, non da solo: come prima.
- *reftable*: un commit fatto da CtrlGit o nel terminale si vede senza *F5* (un test), ma la prova del grafo non ha storie così, come nel passo 3.
- Il kernel intero dopo un commit: 18 s, quasi tutti per disporre le linee su un thread a parte. È in `ROADMAP.md`.
