# La storia grande: che cosa conviene fare, che cosa si rischia

Stato: **analisi con le misure, nessuna modifica al codice** (23 dicembre 2026, codice di `3efb703d`). L'opzione 2 e la
ricerca, approfondite dopo la prima stesura, sono nella sezione 3. Ricontrolla l'[analisi del
17/12](ANALISI_STORIA_GRANDE_0.34.md) e risponde alla domanda di Matteo: pro, contro e che cosa può rompersi, prima di
decidere. I due client studiati si chiamano Client N e Client O.

Quanto è certa ogni cosa: **misurato**, **provato** (con un test o un esperimento), **letto** (nel codice), **stimato** (con
il conto), **non verificato**.

## In una pagina

**Il problema.** CtrlGit apre subito anche il kernel Linux, ma carica la storia a pezzi di 500 righe. Tenendo premuto
*Fine* si arriva al primo commit in 3,4 s con 50 000 commit e in 21,6 s con 300 000 (misurato). *Find* cerca solo fra le
righe caricate. E più righe hai caricato, più tardi il grafo mostra il risultato di un'azione: 0,4 s dopo con 50 000 righe,
3,1 s dopo con 300 000 (misurato). Di solito intanto la finestra resta usabile, ma non alla prima modifica di un file in un
albero pulito: lì **si blocca** per 1,1 s (misurato).

**Le quattro opzioni**
1. **Niente.**
2. **Miglioramenti piccoli**: pezzi di storia sempre più grandi mentre scorri, commit già letti che non si rileggono dopo
   ogni azione, ricerca che dice dove ha guardato.
3. **Le fasi F1 e F2** del piano: l'ordine dei commit preso da un file che git tiene per sé (il *commit-graph*), e il pezzo
   seguente letto in anticipo.
4. **Tutto il piano, F1–F6**: in memoria solo le righe che vedi, come fanno Client N e Client O.

| | 1. Niente | 2. Piccoli | 3. F1+F2 | 4. Tutto |
|---|---|---|---|---|
| Arrivare in fondo, 300 000 commit: *Fine* premuto / barra tenuta giù | 21,6 / 18,3 s | **3,6–3,9 / 3,2 s** | 20,2 / 14,5 s | meno di 1 s (stimato) |
| Arrivare in fondo, kernel | oltre 5 minuti (stimato) | 140 s | circa 100 s da sola (stimato); 35 s con le pagine grandi della 2 | circa 2 s; circa 20 s a ogni apertura finché il file di git manca (stimato) |
| Dopo uno stage / un commit, 300 000 righe caricate | 3,1 / 3,1 s | **0,06 s (1,5 la prima volta dopo aver scorso) / 1,5 s** | 2,1 s | decimi di secondo (stimato) |
| Lo stesso, kernel tutto caricato | 35 / 35 s | 0,2 (17 la prima volta) / 17 s | 26 s | circa 1,5–2 s (stimato) |
| Memoria dopo un'azione, 300 000 righe / kernel | 560–610 MB / 2,6–2,9 GB | **255–330 MB / 1,4–1,6 GB** | 540–590 MB / 2,4–2,7 GB | — / circa 0,2 GB (stimato) |
| Lavoro | nessuno | medio | medio | grande |
| Punti del codice da toccare (che possono sbagliare **senza dare errore**) | 0 | 121 (almeno 44), 57 li segnala il compilatore; con la ricerca in tutta la storia 138 (almeno 56) | 54 (22) | 138 (97) |

Sono tempi del nodo Linux, nella finestra vera per le prime due righe. Su Windows, nella finestra vera e a 300 000 commit,
*Fine* ripetuto arriva in fondo in 25,8–26,0 s oggi e in 4,5 con l'opzione 2.

**Pro e contro**

| | Pro | Contro |
|---|---|---|
| 1. Niente | nessun rischio prima della 1.0 | restano le attese, e la ricerca che non trova senza dire perché |
| 2. Piccoli | a 300 000 commit sei volte più veloce ad arrivare in fondo e cinquanta dal secondo stage in poi; metà della memoria; ogni pezzo si fa e si toglie da solo; non serve il file di git | il kernel resta lento; dopo un commit si aspetta ancora 1,5 s a 300 000 righe; almeno 44 punti da controllare con cura; chi non scorre non se ne accorge |
| 3. F1+F2 | niente più riletture intere sul kernel; il grafo segue prima le azioni | a 300 000 commit si sente poco: dal 6 al 21 % secondo il gesto. L'apertura rallenta: da 0,1 a 0,17 s, sul kernel da 1 a 2. Una seconda strada di lettura da mantenere |
| 4. Tutto | l'unica con il kernel «in un attimo», poca memoria, ricerca ovunque; il motore è provato | quasi una riscrittura del grafo, **anche per chi ha 1 000 commit** e non ci guadagna niente |

**Che cosa si può rompere, e come lo vedresti**

| Opzione | Che cosa | Come lo vedresti | Come si evita |
|---|---|---|---|
| 2 | i commit riusati | commit che mancano dal grafo, dopo un filtro per cartella o un *Fetch Full History* | si riusano solo le righe lette da CtrlGit, mai quelle date da git: 3 840 letture su 3 840 giuste; senza questa regola la stessa prova ne sbaglia 560 su 960 (provato) |
| 2 | la fluidità | uno scatto quando arriva un pezzo grande | un massimo di 16 000 righe: scatto peggiore 28 ms su Linux come oggi, 38 su Windows contro 32; con *Find* aperto 43 contro 30 (misurato; il limite è 50). Sul kernel si arriva a 130 ms, ma già oggi |
| 3 | le righe cambiano posto | con l'ordine del piano: nessuna in CtrlGit, 5 su 51 418, un terzo su 300 359, un quinto nel kernel | si calcola dal file l'ordine di oggi: identico (provato) |
| 3 | mancano commit | il commit appena fatto, o gli stash vecchi, non si vedono | si leggono a parte: nel file non ci sono |
| 3 | il file di git è rovinato | spariscono righe senza errore (provato: succede anche a git) | un controllo d'integrità del file: circa 0,1 s sul kernel (stimato) |
| 4 | la selezione | modifichi un messaggio e resta selezionato **un altro commit**; *Canc* propone quello | riconoscere sempre i commit dal loro codice, mai dal numero di riga |
| 4 | cherry-pick e revert | ne scegli 5, ne applica 3 | una riga il cui testo non è ancora arrivato non va presa per inesistente |
| 4 | i menu | *Drop* o *Fast-forward* offerti dove non si può, subito dopo un'azione | finché l'indice non è aggiornato, chiederlo a git |
| 4 | la ricerca, se non si rifà insieme | *No results* per un commit che esiste | F3 e F4 nella stessa versione |

Nessuna opzione cambia da sola i commit. Ma con la 4 un errore può farti agire **sul commit sbagliato**: è il rischio più grave.

**Il consiglio**
1. **Nella 0.36 l'opzione 2, la ricerca (onesta e in tutta la storia) e il salto a un commit lontano**, nell'ordine della sezione
   3.5: **deciso da Matteo il 23/12/2026**. Due cose vanno
   fatte comunque, perché sono difetti di oggi: la ricerca che sbaglia senza dirlo, e la finestra che **si blocca** quando,
   con molte righe caricate, si modifica il primo file (1,1 s a 300 000 righe, 15 sul kernel).
2. **F1 e F2 da sole no.** F1 serve come primo pezzo dell'opzione 4, con l'ordine di oggi.
3. **Dopo la 1.0 l'opzione 4, come versione a sé**, se il kernel «in un attimo» resta un obiettivo. È più fattibile di come la
   descriveva l'analisi, ma tocca troppo per farla a ridosso della 1.0.

Le decisioni che servono sono nella sezione 8.

## 1. Le fasi, una per una

| Fase | Che cosa fa |
|---|---|
| F1 | l'ordine di tutti i commit in una volta, dal *commit-graph* |
| F2 | legge la pagina seguente mentre si guarda quella di prima |
| F3 | in memoria solo le righe in vista: la barra copre tutta la storia, *Fine* porta al primo commit |
| F4 | *Find in Graph* cerca in tutta la storia |
| F5 | F3 anche per un ramo solo, i rami nascosti, *First-Parent* |
| F6 | dopo un commit o una fetch, l'indice di F3 si aggiorna senza fermare la vista |

| | F1 | F2 | F3 | F4 | F5 | F6 |
|---|---|---|---|---|---|---|
| Guadagno | benchmark sul kernel 302 → 67 s; totale e posizioni noti | benchmark sul kernel 55 → 46 s, oltre al testo su 3 thread | *Fine* e barra su tutta la storia, memoria ferma | trova nel passato: 0,8 s per 300 000 commit, 12 s sul kernel (5 con il file di git) | come F3 nelle viste ridotte | dopo un'azione niente attesa di secondi |
| Costo (stimato) | M | S–M | L | M | M | M |
| Chi lo nota | chi scorre molto in basso nelle storie con date invertite | quasi nessuno, se le pagine crescono | chi ha storie da decine di migliaia di commit (stimato) | chiunque cerchi un commit vecchio | chi usa *solo* su storie grandi | chi ha F3 e lavora |
| Punti toccati su 152 (in silenzio) | 40 (10) | 19 (12) | 117 (46) | 15 (8) | 47 (11) | 60 (51) |
| Peggiora di sicuro | l'apertura; una strada di lettura in più | un clic su un commit lontano, con una pagina in volo, rilegge tutto se non si cambia quel codice | il testo appare un attimo dopo, scorrendo forte | CPU durante la ricerca | un indice in più per vista | per un attimo il grafo resta quello di prima |
| Come si vede un guasto | righe mancanti o fuori posto | scorrimento a scatti | selezione, menu e ricerca sbagliati | *No results* falsi, un trovato che sposta la vista | passando a un ramo solo, compare l'indice dell'altra vista | etichette nuove su righe vecchie |
| Dipende da | niente: senza file l'ordine si calcola dagli oggetti | F1, nella forma provata | F1 | niente, con i risultati in elenco | F3 | F3 |
| Se ci si ferma lì | sta in piedi | sta in piedi | **no**: servono F4 e F6 | sta in piedi | sta in piedi | sta in piedi |
| Tornare indietro | facile | facile | difficile: cambia il tipo delle righe, letto anche da 29 file di test | facile | facile | facile |
| Prima o dopo la 1.0 | dopo, con F3 | non serve più | dopo | decisione D3 | dopo | dopo, con F3 |

I punti vengono dall'[inventario](ANALISI_F1_F6_dati/inventario.md): due elenchi fatti da agenti che non si sono visti (164 e
143), riconciliati in 152. I 51 di F6 sono molti perché ogni menu è contato da solo, anche se la causa è una: la parentela
fra commit letta da un indice vecchio.

## 2. Le tre domande

### 2.1 Pro e contro di ogni fase

Sono nella tabella qui sopra, e per opzioni in prima pagina.

### 2.2 Prima o dopo la 1.0, e la terza strada

- **F1+F2 nella 0.36, il resto dopo** (il consiglio di partenza della regia): le misure non lo sostengono. Per chi ha
  300 000 commit rende molto meno dei pezzi grandi, che sono anche più semplici.
- **Tutto nella 0.36**: il periodo d'uso di quattro settimane prima della 1.0 comincerebbe su un grafo appena riscritto.
  Sensato solo se il kernel conta più della data.
- **La terza strada chiesta** («con l'indice di F1 si arriva in fondo e si cerca ovunque senza F3?»):
  - *cercare ovunque*: **sì**, e senza il file. La ricerca prende 0,8 s per 300 000 commit (misurato), e i dettagli di
    un risultato si aprono senza caricare le righe sopra (letto);
  - *arrivare in fondo*: **sì a 300 000 commit** con i pezzi grandi; **sul kernel no in un secondo**: il meglio senza F3 sono
    26 s nel benchmark e 35 nella finestra;
  - tenere tutte le righe senza testo non conviene: sul kernel sono 353 MB di righe e 312 di linee (misurato), con quasi
    tutti i rischi di F3.

### 2.3 Chi non ha il kernel

| Misurato su Linux | 1 128 commit | 51 418 | 300 359 |
|---|---|---|---|
| *Fine* premuto, oggi → pezzi grandi (finestra vera) | — | 3,4 → 0,5 s | 21,6 → 3,6 s |
| Aggiornamento con tutto caricato, oggi | 37 ms | 0,39 s | 3,1 s |
| Con l'opzione 2: dopo uno stage (dal secondo) / un commit | 8 / 8 ms (prima pagina; oggi 8 / 11–23) | 0,03 / 0,14 s | 0,06 / 1,5 s |
| Lo stesso con F1 e testo su 3 thread | 38–40 ms | 0,22–0,24 s | 2,0–2,3 s |
| Riletture intere scorrendo, che F1 toglie | 0 | 0 | 3 |
| Ordine calcolato **senza** il file di git | 1 ms | 0,12 s | 0,85 s |

- **Con 1 000 commit nessuna opzione dà un guadagno.** L'opzione 4 ne porta però i rischi.
- **Con 50 000 e 300 000 il guadagno viene dai pezzi grandi e dall'aggiornamento.** F1 aiuta il secondo, ma meno di R.
- **Il file di git** (provato con 2.56, letto per le altre versioni): un clone appena fatto non ce l'ha mai. Dalla 2.54 lo
  scrive la prima fetch o il primo commit, se almeno 100 commit ne sono fuori; dalla 2.39 alla 2.53 solo un `gc`, e può
  mancare per mesi. Fino a 300 000 commit CtrlGit può farne a meno in circa 1 s.

### 2.4 Stiamo sbagliando modello?

Domanda di Matteo del 23/12/2026: lavorare su Chromium (2 milioni di commit) o sul kernel, cercare un commit nel passato e
guardarci attorno, è un obiettivo sensato? E il grafo di oggi ci può arrivare?

- **L'obiettivo è sensato**, ed è già scritto: CtrlGit è «for people who use git every day on large repositories»
  (`docs/spec/product.md`). Ma nessuno scorre un milione e mezzo di righe. Il gesto vero è: **trova, salta, guarda attorno**.
- **Il disegno del grafo va bene**: si disegna solo ciò che si vede, e le linee di tutto il kernel si calcolano in 0,1 s
  (misurato).
- **La scelta che non regge oltre qualche centinaio di migliaia di commit è una sola**: tenere in memoria ogni riga con il suo
  testo, in un elenco che cresce dall'alto. Da lì vengono le pagine, le riletture, la memoria e buona parte dei vincoli. Client N
  e Client O tengono in memoria solo l'ossatura e leggono il testo quando serve.
- **I quattro pezzi dell'opzione 2 non portano al kernel.** Portano bene fino a circa 300 000 commit; sul kernel dopo un commit
  restano 17 s di attesa, con tutto caricato.

**Il salto a un commit lontano, oggi**: per mostrarlo CtrlGit carica tutte le righe sopra. Per la v3.4 del kernel sono
1 210 274 righe: circa mezzo minuto, un minuto senza il file di git (stimato: 37 s per tutta la storia in una richiesta, più il
conteggio), e poi oltre 1 GB in memoria e ogni azione lenta.

**Una strada piccola che mancava: aprire il grafo da quel commit in giù.** È quello che fa `git log <commit>`. Misurato con il
codice di oggi, chiamando la lettura con quel commit come punta, prime 1 000 righe:

| Partendo da | Tempo |
|---|---|
| kernel, da v6.0 a v2.6.12 (sei punti diversi) | 1,25–1,39 s, uguale ovunque |
| 300 359 commit, v3.0 e v2.6.21 | 0,03–0,07 s |

- **Pro**: funziona su qualunque repository, senza indice e senza caricare niente sopra; insieme alla ricerca in tutta la storia
  copre il gesto intero.
- **Contro**: mostra il commit e **ciò che viene prima**, non ciò che è venuto dopo né i rami accanto. Serve un avviso chiaro e
  un modo per tornare alla vista intera, come per *solo*.
- **Taglia**: S–M (stimato). La lettura c'è già (`Scope::Refs` accetta un commit); la finestra oggi accetta solo rami
  (`branch_menu.rs`, `branch_ref_exists`).

**Dopo la 1.0**, se il grafo intero del kernel resta un obiettivo, l'opzione 4 va fatta **al posto** del modello di oggi, non
accanto: un elenco leggero (codice, genitori, data) che si può riempire dal file di git, dagli oggetti o dall'uscita di git, e il
testo letto quando serve. Con due modelli affiancati i vincoli raddoppiano. Che un modello solo copra anche filtri per cartella,
cloni *shallow* e SHA-256 è **un'ipotesi, non provata**: è la prima cosa da provare. Di ciò che si fa ora resterebbero la ricerca
e, in parte, le righe condivise; le pagine che crescono e il rimedio al blocco andrebbero via, ma sono i due pezzi più piccoli.

## 3. L'opzione 2 e la ricerca, a fondo

Tutto ciò che è *misurato* qui viene da un prototipo scritto nella forma in cui andrebbe scritto davvero (circa 400 righe di
codice di produzione aggiunte, fuori dal repository), confrontato con il codice di oggi sulle stesse azioni. I tempi sono
dell'aggiornamento, senza il comando di git. L'intera suite di CtrlGit gira sul prototipo: 3 666 test passati, 5 falliti. Quattro sono cambi voluti o da rifinire (sezione 3.4), uno confronta due
letture campo per campo e non conosce i campi nuovi. I punti del codice sono in
[opzione2-punti.md](ANALISI_F1_F6_dati/opzione2-punti.md) e [opzione2-ricerca.md](ANALISI_F1_F6_dati/opzione2-ricerca.md).

### 3.1 Che cosa si guadagna

| Con tutta la storia caricata | 51 000 commit | 300 000 | kernel |
|---|---|---|---|
| Dopo uno stage, dal secondo in poi, oggi → prototipo | 0,37 → **0,03 s** | 3,1 → **0,06 s** | 35 → **0,2 s** |
| La prima azione dopo aver scorso | 0,38 → **0,14 s** | 3,1 → **1,5 s** | 35 → **17 s** |
| Dopo un commit | 0,36 → **0,14 s** | 3,1 → **1,5 s** | 35 → **17 s** |
| Prima modifica in un albero pulito: **finestra bloccata** | 64 → **5 ms** | 1 066 → **5 ms** | 15 s → non rifatto |
| Memoria dopo un commit | 106–143 → **47 MB** | 560–610 → **283–332 MB** | 2,6–2,7 → **1,5–1,6 GB** |
| *Fine* premuto, finestra vera | 3,4 → **0,5 s** | 21,6 → **3,6–3,9 s** | oltre 5 minuti (stimato) → 140 s (un giro) |

| Windows, 300 000 commit | Oggi | Prototipo |
|---|---|---|
| Dopo uno stage / un commit | 3,6–3,8 / 3,7–3,8 s | 0,11 s (1,7 la prima volta) / 1,7–1,8 s |
| Prima modifica: finestra bloccata | 1,2–1,3 s | 3–6 ms |
| *Fine* ripetuto, finestra vera | 25,8–26,0 s | 4,5 s |
| Memoria dopo un commit | 550 MB | 278 MB |

**Con la sola prima pagina** (chi non scorre) non cambia quasi niente: 8 ms dopo uno stage, come oggi, e 8 invece di 11–23
dopo un commit nel repository di CtrlGit. Non peggiora.

### 3.2 I pezzi

Le sigle servono solo in questa sezione. *Riga*: un commit nel grafo. *Linee*: i rami disegnati a sinistra.

| Pezzo | Che cosa fa | Taglia | Punti (in silenzio) |
|---|---|---|---|
| **B0**, il blocco | la prima modifica fa rifare le linee in sottofondo, non alla finestra | S | difetto di oggi |
| **R0**, storia ferma | dopo uno stage, o un discard che lascia altre modifiche, righe e linee restano come sono | M | 18 (13) |
| **R**, righe condivise | un aggiornamento non rilegge i commit che ha già, e non ne tiene due copie | M | 66 (12), 54 trovati dal compilatore |
| **G**, pagine che crescono | la pagina raddoppia, da 500 a 16 000, solo mentre si scorre di continuo | S | 24 (12) |
| **A**, ricerca onesta | *Find* e l'imbuto dicono dove hanno guardato e non sbagliano in silenzio | S–M | 9 (7), più 4 di movimento |
| **B**, ricerca in tutta la storia | l'imbuto legge dentro CtrlGit, risultati a mano a mano, si ferma quando vuoi | M | 17 (12) |
| **S**, schede tenute | una scheda dove si è scorso resta pronta | S–M | solo con un tetto di memoria |

### 3.3 La ricerca

**Oggi dà risposte sbagliate senza dirlo** (*p* provato con git, *l* letto nel codice):

| Scrivi | Che cosa succede |
|---|---|
| una parola di un commit non caricato | *Find*: *No results* in rosso (l) |
| `usb fix` | *Find* cerca le due parole; l'imbuto solo la frase esatta, e trova meno (p) |
| `author:rossi login`, `regex:…` | l'imbuto taglia a 2 050 commit prima di finire il filtro, e il numero sembra completo (p, l) |
| una data o una regex scritta male | *Find* ignora il filtro e trova **tutto** (l) |
| `add`, `123` | *Find* trova anche i codici dei commit che li contengono in mezzo: in CtrlGit `12` dà 141 falsi (p) |
| qualunque cosa, con l'imbuto acceso | dopo ogni azione la selezione torna al primo risultato (l) |

**Quanto costa cercare ovunque** (misurato, dalla prima lettura, corpo del messaggio compreso, con un programma a parte:
nell'app non c'è ancora)

| | 51 000 commit | 300 000 | kernel |
|---|---|---|---|
| Imbuto di oggi, una parola che non c'è: Linux / Windows | 0,32 / 0,66 s | 2,2 / 3,3 s | 24 s / — |
| Imbuto di oggi, `fix` (si ferma a 2 050 trovati) | — | 1,2 s | 12,5 s |
| Imbuto di oggi, un autore frequente (si ferma a 2 050) | — | 0,3–0,4 s | — |
| Dentro CtrlGit, 3 thread, senza il file di git | 0,12 / 0,21 s | 0,81 / 1,1 s | 12 s / — |
| Lo stesso con il file di git | 0,06 / 0,14 s | 0,39 / 0,64 s | 5,1 s / — |
| Primo risultato (`fix`), senza il file / con il file, Linux | 3 / 12 ms | 10 / 95 ms | non misurato |
| Risponde a uno stop, senza il file / con il file, Linux | 4 / 1 ms | 4 / 39 ms | 9 / 692 ms |

Quindi la ricerca dentro CtrlGit è **da 1,5 a 3 volte più veloce se la parola è rara**, più lenta per un autore frequente
(stimato) e pari sul kernel senza il file di git. Il vantaggio vero è un altro: conta tutto, mostra subito i primi risultati e
si ferma quando vuoi. I trovati sono gli stessi di git per `fix` (90 338 su 90 338); più parole, altre codifiche, ramo solo e
rami nascosti non sono provati.

**Quattro forme possibili:**

| Forma | Pro | Contro | Rischio, e come si vede |
|---|---|---|---|
| **A** onestà | toglie quasi tutte le risposte sbagliate; serve comunque alle altre | resta git, lento sulle storie grandi | se si toglie il tetto dei 2 050 leggendo tutto in un colpo, memoria a centinaia di MB (stimato) |
| **B** imbuto dentro CtrlGit | conta tutto; primi risultati subito; si ferma; più veloce per le parole rare; le azioni dopo non rallentano | non vedi il commit in mezzo agli altri finché non ci salti; git resta per i casi speciali | due motori: 12 trovati qui e 9 in un clone *shallow* (con la storia tagliata). Si evita con lo stesso confronto per tutti e due |
| **C** *Find* prosegue caricando | vedi subito il contesto; poco codice dopo G | una parola sbagliata carica **tutto**, e da lì ogni commit costa 1,5 s | «sto cercando» che non finisce, se una fetch arriva a metà |
| **D** *Find* conta ovunque («3 di 812») | la risposta più completa | somma i costi di B e C; il conto riparte a ogni fetch | il numero di una storia già cambiata |

Consiglio **A, poi B** (deciso, sezione 8). Prima serve una regola sola per tutte e due le ricerche: tutte le parole, virgolette per la frase,
corpo compreso, codici solo dall'inizio, filtro non capito detto e non ignorato. Chi conta sulla frase esatta dell'imbuto
dovrà usare le virgolette.

### 3.4 Che cosa peggiora, e che cosa può rompersi

**Peggiora di sicuro**
- **La prima modifica appare dopo 1,2 s** a 300 000 righe (1,4 su Windows): oggi 1,1, ma a finestra bloccata. Vale con R e R0
  già fatti: da solo B0 costerebbe 3,1 s, e 35 sul kernel (stimato). Si aspetta anche l'elenco dei file modificati.
- **Chi arriva in fondo con facilità resta con tante righe caricate**: da lì ogni commit costa 1,5 s a 300 000. Il numero di
  righe non scende finché non si chiude la scheda.
- **Tornare su una scheda dove si è scorso** costa ancora 3,1 s a 300 000 righe, come oggi (letto): con G capita a più persone.
- **Un filtro per cartella dopo aver caricato tutto** chiede a git molto di più: 0,13 → 1,7 s (misurato). Va riabbassato il
  limite entrando nel filtro.
- **Lo scatto quando arriva una pagina**, su Windows: 38 ms contro 32, 43 contro 30 con *Find* aperto.
- **Il tempo per arrivare in fondo oscilla**: a volte il confine fra due pagine cade fra due commit con date invertite e si rilegge tutto. In 8
  partenze diverse a 300 000 commit è successo in 4, una volta ciascuna; su Windows costa circa 1,7 s.

**Può rompersi**

| Pezzo | Come lo vedresti | Stato nel prototipo |
|---|---|---|
| R | commit mancanti dopo un filtro per cartella o un clone *shallow* completato | escluso: 3 840 e 80 prove su altrettante, e 360 del revisore con pagine, commit e filtri mescolati; togliendo la regola la prova se ne accorge |
| R | la memoria non scende dopo aver cambiato scheda, se una lettura era in corso | **trovato dal revisore**: centinaia di MB (stimato). La lettura di un repository lasciato non deve tenere niente, e il tetto va sul peso vero |
| R0 | *Refresh Repository* (F5) con la storia ferma non rilegge niente | **non provato** (letto): F5 deve sempre rileggere tutto |
| R0 | dopo uno stage la selezione salta | non succede nella suite; da fissare con un test |
| R0 | l'etichetta di un worktree senza ramo (HEAD staccato) resta sul commit di prima | **non provato** (letto): la chiave delle etichette va completata |
| R0 | il *Performance Report* dà un'apertura troppo bella | **non provato** (letto): serve una lettura forzata |
| R0 | in un repository con i rami nel formato nuovo di git (*reftable*) un commit nuovo non compare | non dovrebbe: lì legge git, che non passa da questa strada (letto, non provato) |
| G | la vista salta verso l'alto se una pagina e un aggiornamento si incrociano | c'è già oggi con 500 righe; con 16 000 si nota (letto). Va corretto insieme a G |
| G | un clic su un commit lontano, con una pagina in arrivo, rilegge tutto | c'è già oggi (letto); con R costa circa la metà |
| G | dopo una rilettura lunga le pagine ripartono da 500 | **trovato misurando**: la crescita non deve azzerarsi lì |
| G | tornando su una scheda si caricano 1 000 righe in più invece di 500 | **trovato dalla suite**: la crescita deve valere solo per chi scorre |

I test che cambiano di proposito sono tre: due fissano le pagine a 500 righe, uno pretende che ogni aggiornamento ridisegni.

### 3.5 L'ordine che consiglio

Ordine deciso con Matteo il 23/12/2026, tutto nella 0.36:

1. **A**, la ricerca onesta: corregge risposte sbagliate per tutti, anche con 1 000 commit, e non dipende da niente.
2. **B**, la ricerca in tutta la storia, **e il grafo a partire da un commit** (2.4): il gesto «trova, salta, guarda attorno» sui
   repository enormi. Usano la regola unica di A.
3. **La prova sul grafo mostrato** nella suite (3.6): condizione obbligatoria per i passi che seguono.
4. **R e R0**: dimezzano la memoria e tolgono l'attesa dal secondo stage in poi.
5. **B0**, subito dopo: il rimedio è provato solo insieme a loro. Un'alternativa, da provare: rifare in sottofondo solo le linee e
   mostrare subito i file modificati.
6. **G**, dopo R: altrimenti porta più persone dove ogni azione costa 3 secondi. È il primo da rimandare se il tempo non basta.

R, R0, B0 e G servono solo a chi carica decine di migliaia di righe. Matteo (23/12/2026) scende «spesso molto in basso»:
per il suo uso servono, per questo stanno nella 0.36. Quanti altri lo facciano non si sa.

Per lo stesso motivo pesa di più anche S: tornando su una scheda dove si è scorso si rilegge tutto (3,1 s a 300 000 righe,
letto). Va rivista dopo R, quando le righe pesano la metà, con un tetto di memoria.

Ogni passo è un commit che sta in piedi da solo. Per tornare indietro: B0 e G con un commit, R0 con una condizione sempre
falsa, R smettendo di passare le righe vecchie (il cambio di tipo può restare: da solo non cambia niente).

### 3.6 «Vedrò grafi sbagliati?»

Provato il 23/12/2026 sul grafo **mostrato** dall'app, non solo sull'elenco dei commit. Su 120 storie generate per essere
difficili (date sbagliate o uguali, merge con molti genitori, più radici, stash) si fanno 60 azioni a caso l'una sull'altra,
spesso senza aspettare che la precedente sia finita: commit, amend, reset, merge, rami, tag, stash, file modificati, *solo*,
*First-Parent*, filtro per cartella, altre pagine. Poi il grafo mostrato si confronta con uno **letto da zero con git e
ridisegnato da capo**, e un controllo a parte segue le linee da ogni commit ai suoi genitori.

| | Grafi confrontati | Sbagliati |
|---|---|---|
| CtrlGit di oggi | 4 368 | 0 |
| Prototipo dell'opzione 2 | 4 362 (506 619 righe) | **0** |
| Grafo a partire da un commit (2.4) | 360 | **0** |

**La prova sa accorgersi degli errori?** Guastando apposta il prototipo:

| Guasto | Grafi sbagliati su 1 084 |
|---|---|
| si riusano anche le righe date da git | 456 |
| si tengono le linee vecchie quando la storia è cambiata | 9 |
| si aggiunge una pagina arrivata tardi | 2 |
| si tengono le linee anche se compare la riga delle modifiche | 0: il disegno ha un secondo controllo che le rifà |

In 2 confronti del prototipo e 3 di oggi un commit con la data sbagliata era appena oltre la parte caricata: il grafo è
coerente, e si completa alla pagina dopo. In 5 e 4 un aggiornamento e una pagina si sono incrociati e le righe erano meno di
quelle chieste: è il difetto di oggi già nella sezione 3.4.

**Che cosa questa prova non copre**: repository con più di circa 560 commit (lì ci sono le prove sulle righe della sezione 3),
Windows, worktree collegati, SHA-256, *reftable*, cloni *shallow*, e il codice definitivo, che non è ancora scritto. Per questo
la condizione, **decisa da Matteo il 23/12/2026, è obbligatoria**:
1. la prova entra nella suite, e passa sul codice di oggi, **prima** dell'aggiornamento leggero (R e R0), di B0 e di G;
2. nessuno di quei pezzi si unisce se trova anche un solo grafo sbagliato, su Linux e su Windows;
3. ognuno, prima di unirsi, mostra che la prova si accorge del suo guasto tipico (la tabella qui sopra);
4. la prova si estende ai casi che oggi non copre: worktree collegati, cloni *shallow*, storie più lunghe.

Il codice della prova e il generatore delle storie sono in [prova_grafo.rs](ANALISI_F1_F6_dati/prova_grafo.rs) e
[storie.py](ANALISI_F1_F6_dati/storie.py): da adattare alla suite, non da copiare così come sono.

## 4. Le misure

Nodo Linux (i5-8400, 6 CPU, SSD SATA), build release di una copia usa e getta, 23/12/2026. Repository: CtrlGit (1 128
commit), la storia del kernel fino a v2.6.21 (51 418) e a v3.4 (300 359), il kernel intero con tutte le ref (1 510 633). Il
prototipo di F1 usa l'ordine di oggi calcolato dal file; quello di F2 legge in anticipo il testo della pagina dopo, su 3
thread. Le misure nella finestra e quelle dei pezzi sono annotate, non tutte hanno un log conservato; il contro-revisore ne ha
rifatte la maggior parte e tornano.

**Finestra vera** su schermo virtuale, fino all'ultimo commit

| | 51 418 | 300 359 | kernel (un giro) |
|---|---|---|---|
| Oggi, *Fine* 30 volte al secondo / 60 volte / barra | 3,4 s / — / 2,5 s | 21,6 / 19,3 / 18,3 s | non misurato |
| Pagine che crescono | 0,5 s | 3,6 / — / 4,4 s | 180 s |
| Pagine che crescono e sveglia | 0,5 s | 3,6 / — / 3,2 s | — |
| F1+F2 | — | 20,2 / 16,5 / 14,5 s | — |
| F1+F2 e pagine che crescono | — | — | 35 s |

Con pagine da 500 ogni pagina vuole un tasto: a 30 pressioni al secondo F1+F2 è limitata dal tasto, non dalla lettura.

**Benchmark** `bench_graph_navigation`, fino all'ultima riga (non aspetta lo schermo; tre giri, kernel due; oltre 1 s stampa
secondi interi)

| | 51 418 | 300 359 | kernel | Picco di memoria sul kernel |
|---|---|---|---|---|
| Oggi | 0,95 s | 14 s | 302 s | 3 150 MB |
| Pagine che crescono | 0,41 s | 4 s | 154–156 s | 2 600 MB |
| F1 | 0,69 s | 6 s | 67 s | 1 570–1 600 MB |
| F1, testo su 3 thread | 0,58 s | 5 s | 55 s | 1 372 MB |
| F1+F2 | 0,50 s | 4 s | 46 s | 1 373 MB |
| F1+F2 e pagine che crescono | 0,24 s | 2 s | 26 s | 1 418–1 438 MB |

La 0.34 aveva misurato 279 s sul kernel, oggi 302 due volte: differenza non spiegata.

**Il motore di F3 e F4** (misurato a pezzi, non dentro l'app)

| | 51 418 | 300 359 | kernel |
|---|---|---|---|
| Ordine di oggi, dal file | 16 ms | 122 ms | 911 ms |
| Ordine `--date-order`, dal file: prime 3 000 righe / tutte | 1,2 / 10 ms | 4,7 / 79 ms | 13 / 549 ms |
| Ordine senza file, leggendo i commit | 0,12 s | 0,85 s | 18,4–19,0 s |
| Linee di tutte le righe, calcolate e conservate come oggi | 57 ms | 1 s | 15 s |
| Solo colonne e colori, calcolo compatto (0 righe diverse) | 3 ms | 21 ms | 115 ms |
| Linee di una schermata da un punto salvato: mediana / massimo | 0,4 / 1 ms | 0,8 / 3 ms | 2,3 / 7 ms |
| 256 testi: 1 thread / 3 thread | 1,1 / 0,7 ms | 1,3 / 0,8 ms | 3,2 / 1,5 ms |

Da qui le stime dell'opzione 4 sul kernel. *Tempo*: ordine 0,9 s, righe dei genitori circa 0,4, linee 0,1, un blocco di testo:
circa 1,5–2 s con il file; senza, 18–19 s in più a ogni apertura finché manca. *Dopo un'azione*, rifacendo tutto l'indice con
il file: sul kernel la stessa somma; a 300 000 commit 0,12 + circa 0,07 + 0,02 s, più i 0,04 di un aggiornamento piccolo: circa
0,3 s. *Memoria*: codici dei commit 30 MB, genitori 87, punti salvati
39, più l'app: circa 0,2 GB. Mancano stash e riga delle modifiche, che il calcolo compatto non tratta ancora.

**Windows 11** (i5-10400T, NVMe, git 2.56.1.windows.2, senza antivirus), stessi due tagli del kernel, tre giri

| `bench_graph_navigation`, fino all'ultima riga | 51 418 | 300 359 | Scatto peggiore a 300 359 |
|---|---|---|---|
| Oggi | 1 s | 17 s | 28–32 ms |
| Pagine che crescono | 0,50 s | 4 s | 35–38 ms |
| F1 | 0,93 s | 8 s | 27 ms |
| F1+F2 | 0,71 s | 6 s | 28 ms |
| F1+F2 e pagine che crescono | 0,27 s | 2 s | 34–37 ms |

- Aggiornamento con tutto caricato, oggi: 0,60–0,64 s a 51 418 righe, **3,7–3,9 s** a 300 359.
- Ordine senza file: 0,15 e 1,04 s; con il file: 14 e 100 ms.
- **Il file tenuto aperto non disturba git**: con il file mappato, `commit-graph write` (anche diviso), `maintenance` e `gc`
  escono con 0 e senza domande. Con git che lo riscriveva 74 volte, 1 260 letture senza un errore. Vale per Windows 11;
  Windows 10 non è provato, quindi la regola «apri, copia, chiudi» resta.

## 5. Le prove dell'ordine

- Il prototipo dà le righe di `git rev-list --date-order` in **1 800 confronti su 1 800**: 200 storie generate (date invertite
  e uguali, merge con più genitori, più radici, storie separate) con il file completo, vecchio, diviso e assente, a pagine
  irregolari, con e senza `--first-parent`; e sul kernel intero. (provato)
- **L'ordine di oggi si calcola dal file, identico**: 180 storie su 180 e quattro repository veri su quattro, contro una
  lettura completa di CtrlGit. (provato)
- `--date-order` sposterebbe righe rispetto a `git log`: 0 su 1 128, 5 su 51 418, 108 524 su 300 359 (fino a 12 099 posti),
  321 742 su 1 510 633. (misurato) Visto che l'ordine di oggi si può tenere, non c'è motivo di cambiarlo.
- Con `--first-parent` git stesso dà due ordini, con e senza il file: 18 storie su 96. (provato)

## 6. I casi limite che impongono una regola

I 36 casi sono in [casi-limite.md](ANALISI_F1_F6_dati/casi-limite.md). Valgono per F1 e per l'opzione 4:

1. I controlli di oggi (`walk_supported`: shallow, grafts, replace refs) prima di aprire il file. gix non guarda i grafts. (letto)
2. Il file si apre, si copia in memoria ciò che serve e si chiude.
3. Dentro una lettura il file è uno solo: mescolare due versioni ha sbagliato 86 storie su 360. (provato in Python)
4. Un file con un solo genitore cambiato fa sparire 2 righe su 1 128, uscita 0, nessun errore: in git e nel prototipo allo
   stesso modo. Troncato o con posizioni impossibili dà invece un errore, e si legge dagli oggetti. (provato)
5. I commit fuori dal file (appena fatti, HEAD staccato, stash oltre il primo) si leggono dagli oggetti; quelli interni agli
   stash si nascondono anche se il file li ha. (letto)
6. Un ripiego una volta sola se l'oggetto di un commit del file non c'è più, mai un ciclo di riletture. (letto)
7. L'ordine si calcola dopo la prima pagina, così l'apertura non rallenta. (non provato)

**Che cosa fanno gli altri due** (letto nei sorgenti, non provato in funzione): hanno avuto gli stessi problemi. Un commento
di Client O racconta il messaggio di un commit finito sotto il codice di un altro, e il clic su un tag del kernel che non
selezionava niente. I rimedi: tutto legato al codice del commit; la vista vecchia resta usabile finché la nuova è pronta; uno
scambio unico; mai un segnaposto sopra un commit già visibile. Senza il file Client N costruisce l'indice dagli oggetti,
Client O mostra un ordine provvisorio e poi riordina. Si riprendono le idee, non il codice.

## 7. Le conclusioni cadute

| Conclusione | Perché è caduta |
|---|---|
| «F3 tocca circa 60 punti» (17/12) | sono 117 su 152; il piano intero 138 |
| «F1+F2: il kernel in 25–35 s» (17/12) | 46 s nel benchmark; 35 s nella finestra solo con le pagine che crescono |
| «F2 vale anche nel modello a pagine» (17/12) | con il codice di oggi la pagina in anticipo verrebbe buttata (`app/refresh.rs:488`, `531`) |
| «F1 cambia per forza l'ordine» (17/12, e mia) | dal file si calcola quello di oggi |
| «Senza il file restano le pagine» (17/12) | l'ordine si calcola dagli oggetti in 0,85 s per 300 000 commit |
| «Servono 600 gesti per 300 000 commit» (mia) | *Fine* o la barra tenuti premuti incatenano le pagine |
| «L'imbuto cerca già in tutta la storia» (mia) | con `regex:` guarda i 2 050 commit più recenti: sul kernel meno di un mese, dal 20 novembre 2026 |
| «F3 non può arrivare in fondo in un secondo o due» (mia) | le linee costano 0,1 s, se si conservano solo quelle in vista |
| «Svegliare la finestra non serve» (mia) | con la barra tenuta giù e le pagine grandi: 4,4 → 3,2 s |
| «La ricerca nuova prende 0,7–0,8 s contro i 2,2 di git» (mia, prima stesura) | mancavano la camminata e il corpo dei messaggi. Rifatta contando tutto: 0,81 s contro 2,2, stessi risultati |
| «Il blocco si toglie con otto righe» (mia, seconda stesura) | solo insieme a R e R0: da solo costa un aggiornamento intero |
| «R raddoppia i testi in memoria» (mia, prima stesura) | con le righe condivise la memoria si dimezza |
| «Le linee compatte aiutano anche l'opzione 2» (mia) | il resto del tempo è conservarle: è lavoro dell'opzione 4 |

## 8. Le decisioni per Matteo

| # | Decisione | Consiglio | Perché |
|---|---|---|---|
| D1 | La ricerca onesta (A) | **deciso: sì**, per prima (Matteo, 23/12/2026) | corregge risposte sbagliate, serve a tutti |
| D2 | A, R con R0, B0 e G nella 0.36 | **deciso: sì a tutti e quattro** (Matteo, 23/12/2026) | guadagno misurato su due sistemi, memoria dimezzata, prove che sanno accorgersi dell'errore. Il rimedio al blocco è provato **insieme a R e R0** |
| D2b | La prova sul grafo mostrato (3.6) come condizione per R, R0, B0 e G | **deciso: obbligatoria** (Matteo, 23/12/2026) | è il controllo che si accorge dei commit mancanti e delle linee sbagliate |
| D3 | La ricerca in tutta la storia (B) **e il grafo a partire da un commit** (2.4) nella 0.36 | **deciso: sì**, subito dopo A (Matteo, 23/12/2026). Se manca il tempo si rimanda G | sono i due pezzi che servono a lavorare nel passato del kernel o di Chromium |
| D3b | La regola unica delle due ricerche | **deciso: sì**, tutte le parole in qualunque ordine, la frase esatta fra virgolette (Matteo, 23/12/2026) | *Find* e imbuto smettono di contraddirsi. Chi usava l'imbuto con più parole vedrà più risultati: va detto nella guida e nel `CHANGELOG.md` |
| D3c | Le schede tenute (S) | dopo, con un tetto di memoria | con R pesa la metà, ma 16 schede grandi sono comunque gigabyte |
| D4 | Il grafo intero del kernel resta un obiettivo? | sì, dopo la 1.0, come versione a sé e **al posto** del modello di oggi | il motore c'è; il costo è adattare il grafo |
| D5 | L'ordine delle righe | resta quello di oggi | si può tenere, quindi cambiarlo sarebbe solo un rischio |
| D5b | Che cosa può peggiorare (3.4), e fino a dove | **deciso: accettato, con i limiti scritti in *La storia lunga* di [`docs/ROADMAP.md`](../ROADMAP.md)** (Matteo, 29/12/2026) | oltre un limite ci si ferma e si chiede |
| D6 | F1 e F2 da sole | no | sotto il kernel rendono meno di G e R |

## 9. Che cosa non si sa ancora

| Domanda | L'esperimento che la chiarisce |
|---|---|
| Se un elenco leggero solo può reggere tutte le viste, anche quelle lette da git | un ramo di prova prima dell'opzione 4 |
| La stessa apertura e ricerca su Chromium | un clone (decine di GB) sul nodo Linux |
| Quante righe si caricano davvero (Matteo: «spesso molto in basso», senza un numero) | guardare la dimensione dei repository in cui succede: a 50 000 righe l'attesa di oggi è 0,4 s, a 300 000 è 3,1 |
| R0 con un worktree staccato, un repository *reftable*, F5 e il *Performance Report* | un test ciascuno, prima di scrivere R0 |
| La ricerca con un antivirus, che pesa sui processi di git e non sulla lettura dentro CtrlGit | la stessa misura sul PC di lavoro |
| Windows con un antivirus acceso | la stessa misura sul PC di lavoro, o sul nodo se Matteo lo accende |
| La rotella e il trackpad | la finestra vera con lo scorrimento simulato: conta la sosta a ogni pagina, non il tempo totale |
| Quanto dà fastidio il testo che arriva dopo (F3), e quante selezioni si rompono | un ramo di prova con il tipo nuovo delle righe: il compilatore elenca i lettori |
| La memoria con 16 schede grandi | la stessa prova, con 16 cloni |
| Perché il kernel oggi fa 302 s e non 279 | `bench_graph_navigation` sulla 0.34.1 e su oggi, a funzioni allineate |

## 10. Righe proposte per la roadmap

Portate in `docs/ROADMAP.md` il 23/12/2026 (voci *La 0.36*, *Storia molto lunga*, *Una scheda dove si è scorso
resta pronta* e *Difetti trovati leggendo il codice del grafo*), che da allora fa fede. Le proposte erano:

- **Il blocco alla prima modifica**, fra i difetti: `graph/canvas.rs` (`update_cache`) rifà tutte le linee sulla finestra quando la
  riga delle modifiche compare o sparisce in un aggiornamento leggero.
- **La prova sul grafo mostrato** nella suite (3.6), prima di R, R0, B0 e G: condizione obbligatoria per unirli.
- *Storia molto lunga*: al posto di F1–F2, i sei passi della sezione 3.5, tutti decisi per la 0.36, con i numeri della sezione 3. F1, F3, F4, F5 e F6
  dopo la 1.0, con «ordine di oggi, dal file o dagli oggetti se manca» e «138 punti su 152, 97 in silenzio». Correggere
  «54 s» per il kernel intero (QA12 dice 279) e «circa 60 punti».
- **I difetti di oggi trovati leggendo** (elenco completo con file e riga in fondo
  all'[inventario](ANALISI_F1_F6_dati/inventario.md)). I più visibili:
  - l'imbuto con `regex:`, `author:` o `since:` taglia a circa 2 050 commit prima di finire il filtro, e non lo dice (letto);
  - *Show in Graph* dalla storia di un file e da *Range-Diff* non carica le pagine, contro `graph.load-more` (letto);
  - il clic sul genitore nei dettagli non porta il grafo a quel commit (letto);
  - con l'imbuto acceso, ogni aggiornamento riseleziona la prima riga (letto);
  - *Search Code* su un commit non caricato cerca in `HEAD` (letto);
  - impostazioni, guida e scheda dicono che il grafo usa il commit-graph: in process non lo apre mai (letto);
  - un commit datato prima del 1970 sta in cima per git e più in basso per CtrlGit (**provato con un test**).
