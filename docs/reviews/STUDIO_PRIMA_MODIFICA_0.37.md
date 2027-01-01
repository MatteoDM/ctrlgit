# Studio: la finestra ferma alla prima modifica (0.37, passo 5)

Del 01/01/2027, su `main` a `3a3a3a36`. È il passo 5 della voce *La storia lunga* di [`docs/ROADMAP.md`](../ROADMAP.md), con il difetto D18. I
limiti e le decisioni di Matteo sono lì e qui non si riaprono. Dopo la 0.37 il grafo sarà rifatto con il modello a indice: qui serve la
soluzione più semplice che regge. In fondo, *Com'è andata*.

## Prima

La riga delle modifiche (*// WIP*) sta sopra i commit e la sua linea scende fino a `HEAD`. Quando compare o sparisce, `update_cache`
(`graph/canvas.rs`) rifà le linee di tutte le righe caricate sul thread della finestra. Misurato su Linux, 300 360 righe, due giri: la prima modifica appare dopo
1,17–1,26 s, e in quel tempo c'è un fotogramma solo, di 1 115–1 206 ms.

## Chi rifà le linee sulla finestra, oggi

Contati uno per uno, con la causa, sulle 120 storie di sempre (1 714 volte; 197 pagine):

| Quante | Causa | Si sente? |
| ---: | :--- | :--- |
| circa 1 510 | l'elenco di una **ricerca** (l'imbuto): punti, nessuna linea | no: poche righe, una colonna |
| circa 120 | il ritorno su una **scheda** ferma alla prima pagina | sì, con *Initial Commits* alto (fino a 50 000 righe: 64 ms) |
| 77 | la **riga delle modifiche** che compare o sparisce | **sì: 1,1 s a 300 000 righe** |
| 8 | una **pagina** porta `HEAD`, che la riga delle modifiche aspettava | **sì, uguale**, scorrendo fino a un `HEAD` vecchio |
| 197 pagine | altri 500 trovati di una ricerca | no |

Nessuna pagina del grafo è disposta sulla finestra: le 180–200 contate sono tutte di ricerche.

## Le strade

**Le linee sul thread dell'aggiornamento** (il prototipo). L'elenco dei file aspetta le linee: 1,2 s, accettato, ma senza un motivo.

**Aggiornare le linee senza rifarle.** Le linee con e senza la riga delle modifiche tornano uguali, da una certa riga in giù, solo in alcuni casi. Provato
su tre repository:

| `HEAD` è | le linee tornano uguali |
| :--- | :--- |
| il primo commit del grafo | dalla riga dopo, sempre |
| la punta di un ramo, più in basso | poco dopo l'unione dei due rami; sul kernel mai, nelle prime 3 000 righe |
| un commit con altri sopra (un ramo **indietro**) | quasi mai: la corsia in più sposta di uno i colori di tutte le righe sotto |

Un ramo indietro dopo un *Fetch* è la norma, quindi il rifacimento intero serve lo stesso. Sarebbe una strada in più accanto, con l'elenco compatto da spostare
di una riga: non una semplificazione. **Scartata**: il modello a indice non tiene le linee di tutte le righe.

**I file subito, le linee dopo** (l'alternativa chiesta). **Scelta**: è la più semplice delle tre, perché la riga resta quella di prima
finché le linee nuove non ci sono, e il disegno usa già ovunque «la riga delle modifiche c'è *nelle linee*» e non «ci sono modifiche».

## Il disegno

1. **Un posto solo.** Quando fra le linee disegnate e lo stato cambia solo la riga delle modifiche, il grafo resta com'è (righe, linee, vista) e un thread rifà le linee; quando arrivano
   prendono il posto delle vecchie in un fotogramma, e la vista scende o sale di una riga come oggi. L'elenco dei file, il conteggio e il pannello non aspettano.
2. **Vale per ogni aggiornamento a storia ferma**, non solo per quello leggero: anche quello completo (*Discard All*, F5 no) dice «stesse righe» e lascia al grafo la sua riga. Prima le
   rifaceva sul suo thread, e l'elenco dei file aspettava.
3. **Se intanto arrivano altre righe** si aggiungono alle linee disegnate; il thread, quando ha finito, riparte da dove era per le sole righe in più.
4. **Se le modifiche tornano com'erano**, o la storia si muove, il lavoro si ferma e non vale più.
5. **La pagina che porta `HEAD`**: il thread che la legge dispone tutte le righe, non solo le sue, e arriva con loro.
6. **Una scheda ferma alla prima pagina** tiene le sue linee insieme alle righe.
7. **L'elenco di una ricerca** non dipende da `HEAD`: quando si muove non si rifà.

Il «secondo controllo» del disegno, che rifaceva in silenzio le linee rimaste indietro, resta solo come ultima difesa se un thread non risponde; la prova ora **lo conta come un errore**. Così
non può più nascondere niente.

Nell'attesa, a 300 000 righe circa un secondo: se la riga sta per comparire si vede il grafo di prima; se sta per sparire resta e dice *No changes*.

**D18**: il menu di un commit cercava un merge fra tutte le righe a ogni fotogramma. Il commit del menu ce l'ha già in mano: guarda i suoi genitori.

## Rischi

| Rischio | Come si vede | Prova |
| :--- | :--- | :--- |
| La riga non compare mai, o resta | modifiche senza riga, o una riga senza modifiche | guasto `lines-kept`, ora in un posto solo |
| Le linee arrivate tardi prese per quelle di tutte le righe | le ultime righe senza linee | guasto `late-lines`, con una pagina che arriva apposta nel mezzo |
| Linee di una storia che non c'è più | linee verso il nulla | le righe si confrontano una per una, per indirizzo, prima di prenderle |
| Il disegno crede a `changes` invece che alle linee | la vista salta di una riga nell'attesa | la prova guarda ogni fotogramma; un test trattiene la risposta |

## Com'è andata

Fatta il 01/01/2027 come nel disegno, sopra la correzione dei tag senza commit (un commit a parte). Nessun limite accettato è superato.

Tre cose trovate lavorando hanno allargato il disegno:

- anche `HEAD` che si sposta sotto la riga delle modifiche mentre le righe restano (una ricerca appena chiesta) passa dal thread;
- le righe che restano tengono le **loro** linee, qualunque cosa sia stata chiesta dopo: con *First-Parent* tolto e una ricerca chiesta subito, per un momento il grafo
  disegnava linee verso commit che non elenca. C'era già;
- una pagina chiesta prima che le righe rilette siano disegnate riparte dalle linee arrivate con loro.

### Le misure

Prima: `main` a `3a3a3a36`. Benchmark `bench_refresh_deep`, in release, versioni alternate, due giri, macchina ferma; il dopo è il codice finale.

**La prima modifica, con tutti i commit caricati**

| | Linux prima | Linux dopo | limite | Windows prima | Windows dopo | limite |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| 300 360 commit, fotogramma peggiore | 1 091–1 207 ms | **3–9 ms** | 50 | 1 165–1 290 ms | **2–5 ms** | 50 |
| l'elenco dei file | 1,13–1,26 s | **0,04–0,05 s** | 1,4 | 1,17–1,30 s | **0,01 s** | 1,6 |
| la riga nel grafo | 1,13–1,26 s | 1,09–1,10 s | | 1,17–1,30 s | 1,15–1,30 s | |
| 51 419 commit, fotogramma peggiore | 63–65 ms | **6–7 ms** | 50 | | | |
| kernel intero, 1 510 634, fotogramma peggiore | 15,3–15,4 s | **6–8 ms** | 50 | | | |
| kernel intero, l'elenco dei file | 15,5–15,6 s | **0,1 s** | | | | |
| kernel intero, la riga nel grafo | 15,5–15,6 s | 15,0 s | | | | |

**Il resto non cambia.** Con 300 360 commit caricati, Linux: uno stage 0,044–0,056 → 0,047–0,059 s, un commit 1,48–1,51 → 1,46–1,48 s, memoria dopo un commit
259–310 → 261–310 MB; kernel: un commit 17,5–17,7 → 17,0–17,3 s. Con la sola prima pagina, Linux: stage 43–53 → 44–52 ms, commit 50–60 → 52–56, prima
modifica 36–43 → 36–41. Windows: con tutti i commit uno stage 0,078–0,080 → 0,077–0,082 s, un commit 1,72–1,81 → 1,72–1,87 (limite 2,1);
con la sola prima pagina stage 77–85 → 78–83 ms, commit 95–100 → 96–99, prima modifica 11–17 → 12–13, e i file dopo 8.

### La prova del grafo

| | storie | grafi confrontati | sbagliati | linee rifatte dalla finestra |
| :--- | ---: | ---: | ---: | ---: |
| prima di questo passo, Linux | 120 | 9 069 | 0 | 1 714 |
| Linux, le 120 di sempre | 120 | 9 875 | **0** | **0** |
| Linux, semi 1100000–1100479, mai usati | 480 | 38 913 | **0** | **0** |
| Linux, semi 1200000–1200479, mai usati (regia) | 480 | 38 988 | **2**, non di questo passo | **0** |
| Windows, le 120 di sempre | 120 | 9 873 | **0** | **0** |
| Windows, semi 1100000–1100479 | 480 | 38 892 | **0** | **0** |

**I due grafi sbagliati** sono tutti del seme 1200148, che fallisce sempre, e sono gli stessi sul codice di prima (`3a3a3a36`): il difetto è anche nella 0.36. Con un filtro per
cartella e *First-Parent* insieme, *Show in Graph* su un merge che il grafo ha non lo trova e mostra il grafo da lì in giù, perché la posizione si conta senza `--parents` e con un
percorso git elenca altri commit. Le linee sono giuste: è la vista che non è quella chiesta. Non è corretto qui; è in `ROADMAP.md`, per la rilettura mirata della 0.37.

Le prime 480 storie con semi nuovi (1000000–1000479) hanno trovato i due casi qui sopra, con 38 904 grafi tutti giusti; corretti e rilanciate, 0 e 0.

La prova fa ora **apposta** l'incrocio tipico del passo: le modifiche spariscono e compaiono a storia ferma, e le linee rifatte arrivano dopo una pagina.

**Il guasto che GitHub non vedeva.** `graph_lanes__the_proof_sees_every_fault` era fallito una volta su Linux: «lines-kept is not seen». Riprodotto qui sul codice di `main`:
da solo, a macchina ferma, 1 volta su 30. A macchina carica, 24 cicli a vuoto o due soli processori contesi, mai in 20 giri: non è il carico. Quel guasto si vedeva in
un solo grafo, nato da un `checkout` dato mentre l'aggiornamento dell'`amend` prima stava ancora leggendo; se la lettura finiva un attimo prima o un attimo dopo, la storia si muoveva
insieme alle modifiche e le linee si rifacevano comunque. Con l'incrocio i grafi sono 5 su 14, sempre gli stessi: 20 giri su 20 a macchina carica, 40 su 40 da solo. Gli altri
guasti con pochi grafi (`late-page`, `pages-dropped`, `hidden-forgotten`, `old-rows-once`, `view-pushed`, `git-rows-reused`, `view-moved`, `history-taken-as-still`, `late-lines`)
danno lo stesso conto in tutti i 20 giri, e 40 su 40 da soli: non hanno quella debolezza.

Un grafo giusto ma disposto dalla finestra si conta a parte, e la prova non lo accetta. `old-lines` si vede solo così: il controllo del disegno lo raddrizza sempre.

### Il contro-revisore

Un revisore indipendente, in due letture. **La prima**, sul passo: nessuna linea sbagliata che resti. Ha trovato che la riga delle modifiche poteva aspettare la pagina di un'**altra scheda**
fino a 15 s; che una scheda lasciata con le righe di prima sotto una ricerca tornava con **commit mancanti** (c'era già); un viaggio verso un commit che finiva una riga più in là; il testo della riga
che si contraddiceva; e sei difetti, messi da lui nel codice, che nessun test vedeva. **La seconda**, sulle correzioni: quella dei commit mancanti copriva solo *First-Parent* e non il
commit che arriva, più comune; e due resti minori sulla posizione. Tutto corretto, con un test visto fallire, e ogni difetto rimesso fa fallire il suo. Le ultime correzioni, piccole, non le ha
rilette nessuno: le coprono i loro test e la prova.

La correzione che proponeva per *First-Parent* non è stata presa così: avrebbe cambiato che cosa guarda la ricerca.

### Nella finestra vera

Su Linux, circa 250 000 commit caricati: in fondo la prima modifica non muove un pixel del grafo; in cima la riga compare e sparisce da sola, senza toccare il mouse.

### Le suite

- **Linux**, tutto il workspace: 4 571 passati, 0 falliti. Dopo è cambiata una riga chiesta da clippy (una variante in un `Box`); sul codice finale i test
  dell'interfaccia: 1 926 passati, 0 falliti.
- **Windows**, tutto il workspace, prima di quella riga: 4 376 passati, 0 falliti, compresi i sei test nuovi dei tag senza commit.
- Clippy pulito sui due nodi e sul codice per macOS, `cargo fmt`, `docs/spec/check.sh`.

### Che cosa non copre

- La finestra vera su Windows, un Windows con antivirus acceso, e macOS (solo clippy).
- Il kernel intero su Windows.
- Le linee restano alla finestra in due casi rari, con una parte del repository che non si legge: in `ROADMAP.md`.
