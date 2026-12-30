# Studio: la ricerca in tutta la storia e il grafo a partire da un commit (0.37, passo 2)

Del 30/12/2026, su `main` a `f7afa2e5`. È il passo 2 della voce *La storia lunga* di [`docs/ROADMAP.md`](../ROADMAP.md): dice che cosa si fa
e perché, prima del codice. I limiti e le decisioni di Matteo sono lì e qui non si riaprono. In fondo, *Com'è andata*.

## Oggi

- L'imbuto legge tutto `git log` **dentro l'aggiornamento** del repository. Finché cerca, l'elenco delle modifiche aspetta: fino a 17 s sul kernel.
- Se la storia si muove, riparte da capo. In fondo ai trovati, altri 500 si cercano da capo. Oltre 2 000 non si sa quanti sono.
- Un trovato lontano resta scelto, ma il grafo non ci arriva: per mostrarlo caricherebbe tutte le righe sopra.
- Diversi salti (*Show in Graph*, il genitore, il reflog, uno stash) non arrivano, caricano pagine inutili o restano accesi.

## Il disegno

### 1. La ricerca è un lavoro a sé

L'aggiornamento non cerca più. Con l'imbuto acceso non legge neanche la storia: porta rami, stash e modifiche, e i trovati restano dove sono. La
ricerca gira sui suoi thread e manda i trovati alla finestra mentre arrivano.

- **Una domanda, una ricerca.** Parte dallo stato già sullo schermo, senza rileggere il repository. Si ferma a una lettera nuova, a Esc, al
  cambio di scheda, di vista o di percorso, e alla chiusura.
- **Conta tutto, elenca una pagina.** Di ogni trovato si tengono codice, data e posto nella camminata (32 byte). Il testo si legge per la pagina
  mostrata, 500 righe; scorrendo se ne leggono altre dai codici, senza cercare.
- **I nuovi vanno in fondo.** L'ordine è quello del grafo (data di commit), non più la data d'autore: così ciò che arriva non sposta ciò che c'è.
- **La storia si muove** (commit, fetch, amend, reset): si guardano solo i commit nuovi e quelli a cui è cambiato un nome, e si tolgono quelli
  spariti. Se la ricerca è ancora in corso finisce, poi si mette in pari: due aggiornamenti non la fanno ripartire. I trovati nuovi prendono il
  posto della loro data, quindi un commit appena fatto è in cima.
- Si rifà intera solo se cambia la vista (*solo*, rami nascosti), il `.mailmap`, il filtro per percorso, i tagli della storia (*shallow*,
  grafts, replace), o se un commit con la data sbagliata fa cambiare l'ordine degli altri.

### 2. Due motori, un confronto

In process un thread cammina la storia nell'ordine di `git log` e due confrontano. git resta per *shallow*, grafts, replace, SHA-256, *reftable*,
letture in process spente e filtro per percorso. Il confronto è sempre `commit_search.rs`. Un commit in una codifica che solo git converte si
chiede a git, a blocchi; se sono tanti, git prosegue da quel punto (`--skip`).

**Un oggetto mancante** non ferma la camminata: si mostra il commit sopra il buco, si va avanti con gli altri rami, e alla fine si dice quale commit
manca. Lo stesso vale per il grafo aperto da zero.

**Il commit-graph non si usa.** Nel prototipo dimezza i tempi (0,81 → 0,39 s a 300 000 commit, 12 → 5 s sul kernel), ma il primo risultato arriva dopo
(10 → 95 ms), lo stop è più lento (4 → 39 ms, 9 → 692 sul kernel) e un file rovinato nasconde commit senza errore. Con i risultati a mano a mano il
tempo totale pesa poco: il rischio non vale il guadagno.

### 3. Il grafo da un commit in giù

È una vista come *solo*: `git log <commit>`, con una barra che lo dice e il modo di tornare. Non tocca *solo*, rami nascosti e filtro per percorso:
tornando si ritrova la vista di prima, nello stesso punto. *First-Parent* vale anche lì.

**Un salto solo per tutti**, in due forme:

- **chiesto** (*Show in Graph*, *View in Commit Graph*, *Finish and Show in Graph*, *Show Graph From Here*): se il commit è fra i primi 50 000 della vista
  si caricano le pagine fino a lì; altrimenti si apre il grafo da quel commit;
- **di passaggio** (un clic su un ramo, il genitore nei dettagli, Esc dalla ricerca): lo stesso, ma se il commit è lontano o la vista non lo mostra il
  grafo resta dov'è, e una riga sopra dice perché, con il bottone *Show Graph From It*.

Il posto si conta nella vista mostrata, mai con `--all`. Di un trovato lo si sa già dalla camminata. Nel reflog le frecce non chiedono niente: il
salto parte quando si torna al grafo, una volta.

### 4. I resti

Uscendo dall'imbuto con i rami non letti torna la storia di prima (le righe del grafo si tengono da parte). Il commit scelto fra i trovati segue la
scheda e resta scelto anche con due commit e F5. *Search Code* dalla palette cerca nel commit scelto anche se non è caricato (M7). La nota B1 si
guarda con un test per strada.

## Rischi

| Rischio | Come si vede | Prova |
| :--- | :--- | :--- |
| I due motori divergono | 12 trovati qui, 9 in un clone *shallow* | storie generate, stessa domanda in process e con git, in ogni vista |
| L'aggiornamento dei trovati diverge da una ricerca intera | un commit sparito resta in elenco | dopo ogni mossa a caso, i trovati aggiornati contro una ricerca da capo |
| Righe di un'altra domanda | *fi* sotto *fix* | ogni messaggio porta il numero della sua ricerca |
| Una ricerca che non si ferma | ventola accesa a scheda chiusa | lo stop si misura, e la ricerca lasciata si ferma da sola |
| La vista da un commit resta senza che si capisca | «mancano dei rami» | la barra, e un test per vista tornando sulla scheda |

## Fuori

Il riuso delle righe, la finestra ferma alla prima modifica e le pagine che crescono (passi 4–6); la prova sul grafo mostrato (passo 3).

## Com'è andata

Fatto il 30/12/2026, con i test visti fallire prima. Il disegno è rimasto quello, con quattro differenze:

- **L'aggiornamento dei trovati guarda le date.** Con un orologio sbagliato nella storia, `git rev-list A --not B` dà per spariti commit che ci
  sono ancora (git smette di cercare dopo cinque commit più vecchi). La camminata ora annota dove le date vanno all'indietro, e lì
  l'aggiornamento prosegue finché serve. Se per quelle date cambia l'ordine di altri commit, si cerca da capo.
- **La riga di un salto non riuscito** ha il bottone *Show in Graph*, non *Show Graph From It*: è lo stesso gesto di tutti gli altri posti.
- **Con un filtro per percorso** la ricerca si rifà intera quando la storia si muove: git semplifica i merge guardando tutta la storia.
- **Una sola apertura del repository per tutta la camminata.** Aprirlo a ogni blocco portava la ricerca su 300 000 commit da 0,9 a 2,1 s.

### Misure

Nodo Linux, build di release, macchina scarica. «Prima» è `f7afa2e5`. La ricerca di prima si fermava a 2 000 trovati, senza dire quanti erano.

| Ricerca | Prima | Dopo |
| :--- | :--- | :--- |
| 51 000 commit, parola che non c'è | 0,29 s | 0,10 s |
| 300 000 commit, parola che non c'è | 1,86 s | 0,73 s |
| 300 000 commit, `usb` | 0,35 s, *2000+* | 0,86–1,16 s, tutti i 13 001; il primo dopo 1 ms |
| kernel, 1 510 633 commit, parola che non c'è | 16,8 s | 12,5 s |
| kernel, `usb` | 2,3 s, *2000+* | 13,4 s, tutti i 58 820; il primo dopo 2 ms |
| kernel, `author:torvalds usb` | 14,8 s, *2000+* | 12,6 s, tutti i 2 818 |
| 300 000 commit, con git (letture in process spente) | 1,86 s | 1,72 s |
| un commit nuovo con la ricerca aperta: 300 000 / kernel | da capo: fino a 1,9 / 16,8 s | 0,8–1,7 / 2,6–7,0 ms |
| un amend con la ricerca aperta: 300 000 / kernel | da capo | 1,2–2,1 / 3,9–8,5 ms |

- **Limite, ricerca fermata**: entro 50 ms senza commit-graph. Misurato: 0,8 ms a 51 000 commit, 15,0 ms a 300 000, **24,9 ms sul kernel**; 18,7 ms dove
  legge git. Rispettato. Il limite di 200 ms con il commit-graph non serve: non si usa.
- **Limite, un commit della v3.4 aperto dal risultato** in meno di 2 s sul kernel, senza le righe sopra. Misurato: **1,35 s** (1,33 con il commit-graph
  presente), 1 000 righe caricate, dal commit in giù. Rispettato. Tornare indietro: 1 s.
- **Il resto non peggiora**: apertura, aggiornamento e controllo periodico uguali su un repository di 1 000 commit (17 / 4,0 / 2,5 ms) e su 300 000
  (65–71 / 37 / 29–32 ms); i fotogrammi del grafo su 51 000 commit uguali. Un aggiornamento chiesto durante la ricerca: 53 ms a 300 000 e 1 s sul
  kernel, dove prima aspettava la ricerca.
- **Memoria**: durante la ricerca l'app usa in più 37 MB a 51 000 commit, 60 a 300 000 e 176 sul kernel (memoria viva); finita, torna a quella di
  prima o meno. Il processo però ne tiene una parte per sé: 204–311 MB contro 126–141 a 300 000 commit, 369–809 contro 580–599 sul kernel. In
  cambio non c'è più il processo `git log`, la cui memoria non è contata.

**Nodo Windows**, idem. Le ripetizioni di prima e dopo sono alternate.

| Windows | Prima | Dopo |
| :--- | :--- | :--- |
| 30 000 commit, parola che non c'è | 0,46 s | 0,05 s |
| 51 000 commit, parola che non c'è | 0,70 s | 0,13 s |
| 300 000 commit, parola che non c'è | 3,34 s | 1,05 s |
| 300 000 commit, `usb` | 0,87 s, *2000+* | 1,27 s, tutti i 13 001; il primo dopo 2 ms |
| ricerca fermata: 51 000 / 300 000 | — | 1 / 13,4 ms; 40,9 ms per un codice di commit, il tempo di un `git` che parte |
| apertura / aggiornamento / controllo, 30 000 commit | 141–146 / 114–115 / 56 ms | 141–142 / 114–115 / 56 ms |
| lo stesso, 300 000 commit | 969 / 910 / 860–863 ms | 971 / 912 / 862–865 ms |
| fotogramma fermo / scorrendo / freccia, 51 000 commit | 1,64–1,80 / 2,70–2,73 / 5,2–6,0 ms | 1,76–1,87 / 2,64–2,75 / 5,6–6,0 ms |
| il più vecchio dei trovati aperto nel grafo, 300 000 commit | non ci arrivava | 1,25 s |

Il fotogramma fermo e la freccia, su Windows, hanno mediane più alte di circa 0,1 e 0,3 ms, dentro la variabilità delle tre ripetizioni; su Linux
sono identici.

### La contro-revisione

Un revisore indipendente, con il codice e senza le mie conclusioni, ha trovato **dieci difetti, nove con una prova**. Due toccavano un *mai*:

1. un trovato **spariva** mettendo o togliendo un tag o un ramo su un commit in mezzo alla storia, con *solo* o dal grafo di un commit;
2. un trovato **spariva** togliendo un ramo, con sei o più commit datati da un orologio indietro;
3. *Show the Whole Graph* spostava la scelta su HEAD, se il grafo intero non ha quel commit (perso, o di un ramo nascosto);
4. il filtro per percorso restava scritto sopra il grafo da un commit, che non lo applica, ed `Esc` toglieva il filtro invece di tornare;
5. un commit mancante e poi tornato lasciava il grafo tagliato fino alla mossa dopo;
6. con i rami che non si leggono, tornando al grafo intero restavano le righe del grafo da un commit, come se fossero tutta la storia;
7. due commit scelti fuori dal grafo: cambiando scheda ne restava uno;
8. i commit dello stesso secondo, aggiornando, si scambiavano di posto;
9. dal trovato al grafo da lì e ritorno, si perdeva il punto in cui era il grafo;
10. dopo una ricerca fallita e poi rimessa in pari restava scritto *then it stopped*.

Corretti tutti, con i test del revisore portati nel repository. Correggendo il secondo ho trovato che anche l'**ordine** poteva cambiare: la prova
generata ora confronta l'elenco intero, in ogni vista, con date in ordine e con date a caso.

Una **seconda lettura**, sulle sole correzioni, ha trovato altri cinque difetti, tutti con una prova e tutti corretti:

1. con *solo* su un ramo nato da uno stash, togliendo lo stash il suo commit **spariva** dai trovati;
2. nello stesso caso, un commit in più lo spostava in fondo all'elenco;
3. con *solo*, gli stash letti da git erano in ordine di data e non in quello degli stash;
4. dal grafo di un commit si tornava a metà e non in cima, se in cima c'era la riga delle modifiche;
5. cambiando scheda subito dopo *Show the Whole Graph*, si tornava sul commit sbagliato.

La prova a caso del revisore (storie di 4–17 commit che crescono, sei viste, quattro domande, date a caso, in ordine, uguali e indietro di anni),
rilanciata alla fine: **108 501 aggiornamenti dei trovati contro una ricerca da capo, nessuno diverso**; in altri 18 219 casi si cerca da capo. Una
prima corsa con altrettanti semi ne aveva trovati 50 in un ordine sbagliato, sempre uno stash in un ramo con date a caso: corretto anche quello.

Un'**ultima lettura** delle correzioni successive ne ha trovato uno lieve, corretto: riaprendo il repository già aperto, a metà del ritorno al grafo
intero, si perdeva il punto. La prova a caso con semi nuovi: altri 66 515 aggiornamenti, nessuno diverso.

Altri tre li hanno trovati le suite e le misure: tornando su una scheda con 701 trovati elencati ne tornavano 500 (visto su Windows; su Linux lo nascondeva
una pagina in più); e *First-Parent History* acceso un attimo prima di cambiare scheda poteva mancare dal grafo al ritorno (1 volta su 60, c'era
già). Le misure su Windows, uno: con 300 000 commit una ricerca fermata rispondeva in 95–114 ms, **oltre il limite**, perché aspettava l'avvio di un
`git` già partito. Ora non lo aspetta.

### Verifica finale

Suite completa sul codice finale: Linux 4 412 passati, 0 falliti, 59 ignorati; Windows 4 227 passati, 0 falliti, 60 ignorati. Clippy pulito sui due
nodi, fmt e `docs/spec/check.sh` senza problemi. Finestra vera provata su Linux, sul kernel e a 300 000 commit; non su Windows.
