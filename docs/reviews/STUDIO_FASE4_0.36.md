# Studio della fase 4 della 0.36: lo stage di righe

Stato: del 26/12/2026, **fatta il 27/12/2026** nei cinque passi, con le scelte consigliate ([com'è andata](#comè-andata)). È la fase 4 del [piano per radici](PIANO_PER_RADICI.md); le schede dei
difetti sono nella [caccia](CACCIA_PERDITE_DATI_0.35.md). Codice letto e provato su `f49c8de3`. Il prototipo e le misure sono fuori dal repository, in
`~/.cache/ctrlgit-review/fase4-036/`. Una contro-revisione indipendente ha provato a smentirlo: ciò che ha trovato è già corretto qui ([in fondo](#che-cosa-ha-cambiato-la-contro-revisione)).

## In una pagina

**Il problema.** Quando metti in stage, togli dallo stage o scarti un blocco o alcune righe, CtrlGit costruisce la modifica dal testo che vedi nella finestra e
la dà a `git apply`. Ciò che il testo mostrato perde o cambia finisce nel commit o nel file, e la barra dice che è andata bene.

**Che cosa ho trovato.** I 17 difetti ci sono ancora tutti, ma non hanno una causa sola. In più ce n'è uno nuovo, della causa A:

| Causa | In parole semplici | Difetti |
| :--- | :--- | :--- |
| **A. La modifica nasce dal testo mostrato** | lettere, permessi, nome, posizione e a capo finale si perdono per strada | STAGELINES-2, -3, -4, -9, ALTRUI-13, il nuovo STUDIO-1, e il rimedio provvisorio di STAGELINES-1 |
| **B. L'ordine delle righe non è quello della vista affiancata** | la vista accoppia le righe simili, la modifica le accoppia per numero | ALTRUI-11 |
| **C. `git apply` cerca un posto somigliante** | in un file con blocchi uguali prende il primo che trova | RESTOREFILE-1, STASHSAVE-4 |
| **D. `git apply` segue le impostazioni dell'utente** | con `apply.whitespace=fix` toglie gli spazi a fine riga | STAGELINES-10, STASHAPPLY-5 |
| **E. Sette difetti separati** | stesso effetto (byte o permessi cambiati), codice diverso | CONFLICT-2, CONFLICT-8, CONFLICT-W1, CHECKOUT-11, CONFIGURAZIONI-8, EDITOR-4, LFS-9 |

**La strada consigliata.** Al clic si rilegge la modifica nei suoi byte veri, si controlla che sia ancora quella a schermo e la si costruisce da lì. Un prototipo
dà il risultato giusto, byte e permessi, in tutti i 3 925 casi generati; il codice di oggi, su 962 di quei casi, ne sbaglia 68 in silenzio.

| Passo | Che cosa cambia per chi usa CtrlGit | Taglia |
| :--- | :--- | :--- |
| 1 | Stage, unstage e scarto di righe e blocchi danno i byte giusti, anche nei file non UTF-8 | M–L |
| 2 | Nella vista affiancata una riga finisce dove la vedi | S |
| 3 | *Apply This File from Stash* e *Stash Staged Changes Only* non toccano un blocco gemello | M |
| 4 | Il merge tool tiene i byte, i permessi e gli a capo del lato scelto | S–M |
| 5 | Quattro difetti piccoli e separati, più il permesso `0600` nello scarto | S–M |

In tutto è una fase **L**. Ogni passo si unisce da solo; il 5 è il primo a cui rinunciare.

## Difetto per difetto

*Provato*: la prova della caccia, rifatta su `f49c8de3`, fallisce ancora. *Finestra*: rifatta anche con i clic.

| Difetto | C'è ancora? | Dove nasce oggi |
| :--- | :--- | :--- |
| STAGELINES-2 | sì, provato, finestra | `ops/diff.rs`: il diff letto da git passa da `textconv`, e la modifica si fa da quello |
| STAGELINES-3 | sì, provato, finestra | `ops/patch.rs`, `build_selected_patch`: l'ultima riga senza a capo resta senza anche quando non è più l'ultima |
| STAGELINES-4 | sì, provato, finestra | stessa funzione: unstage e scarto scrivono l'inizio **vecchio** del blocco, git ha bisogno del nuovo |
| STAGELINES-9 | sì, provato | stessa funzione: l'intestazione non dice permessi né tipo del file |
| ALTRUI-13 | sì, finestra | stessa funzione: il nome è scritto senza il tab finale, e git prende la data per una data |
| ALTRUI-11 | sì, finestra | stessa funzione: k-esima riga tolta con k-esima aggiunta; `diff_view.rs` usa invece `inline_block_diff` |
| STAGELINES-10 | sì, provato | nessun `git apply` interno dice `--whitespace` |
| STASHAPPLY-5 | sì; letto, e provato con git da solo | `ops/stash.rs`, `stash_apply_file`: lo stesso |
| RESTOREFILE-1 | sì, provato | `stash_apply_file`: prova prima `git apply`, che riesce nel posto sbagliato, e l'unione a tre vie non parte |
| STASHSAVE-4 | sì, provato | è `git stash push --staged` che toglie la riga gemella |
| CONFLICT-2 | sì, finestra | `git/inproc.rs`, `blob_texts`: i lati diventano testo e perdono i byte |
| CONFLICT-8 | sì, provato, finestra | `ops/conflict.rs`: il file va nel Cestino prima che se ne leggano permessi e a capo |
| CONFLICT-W1 | sì, provato su Linux con `core.fileMode=false` | `ops/conflict.rs`: `git add` tiene il permesso di prima |
| CHECKOUT-11 | sì, provato | `working_tree_guard.rs`, `autostash_push`: lo stash di git non salva `0600` |
| CONFIGURAZIONI-8 | sì, provato | `ops/patch.rs`, `PATCH_OPTIONS`: non dice quante righe di contesto |
| EDITOR-4 | sì, finestra | `code_editor.rs`, `with_endings`: una riga vuota nuova prende il posto di un'altra più in basso |
| LFS-9 | sì; letto, e provato con git-lfs da solo | `export_working_patch` e `save_file_at_revision`: scrivono il puntatore senza dirlo |

**Nuovo, STUDIO-1.** Con un file che si chiama `x[1].txt` e un altro `x1.txt`, tutti e due cambiati, *Stage Hunk* sul primo può registrarci la modifica del secondo: il nome è passato a git come un
modello (`ops/diff.rs`, `file_diff_cli_bytes` e quella delle rinomine). Succede solo quando il diff lo legge git (per esempio con un attributo `diff=<nome>`). Nomi così sono comuni nei progetti web:
`[id].tsx` e `d.tsx`. Provato dalla contro-revisione sul codice di oggi, e da me con git da solo. Si chiude nel passo 1.

## La strada: tre confrontate, una scelta

**1. La modifica dai byte di git, poi `git apply`. Consigliata.** È ciò che fa `git add -p`. Un meccanismo solo per stage, unstage e scarto, per blocco e per righe.

**2. Il contenuto nuovo calcolato e scritto nell'indice, senza `git apply`.** Scartata: per lo stage servono due processi invece di uno (112 ms contro 53 su Windows), e per
lo scarto non basta, perché sul disco bisogna rifare a mano a capo, filtri e permessi. Sarebbero due meccanismi.

**3. Correggere la funzione di oggi difetto per difetto, lasciandola sul testo.** Scartata: chiude STAGELINES-3, -4, -9 e ALTRUI-13, ma non `textconv` né i file non UTF-8.

### Come funziona

1. **Quando il diff si legge** si tengono i suoi byte solo se non sono UTF-8: altrimenti il testo è già i byte.
2. **Al clic**, sul thread del lavoro, la modifica si rilegge senza `textconv` e vi si ritrovano le righe scelte: stesso testo, stesso posto nel lato che l'azione non tocca (il file per lo stage,
   l'indice per lo scarto, l'ultimo commit per l'unstage). Così due clic veloci su due blocchi funzionano come oggi. Se le righe non ci sono più, niente cambia: *Nothing was staged: '<file>' changed
   since its changes were read. They are shown again: choose the lines again.* La finestra rilegge.
3. **La modifica** si scrive con l'intestazione completa di git: tipo e permessi per i file nuovi e cancellati, nome come lo scrive git.
4. **La posizione** è quella del blocco cliccato nel file che git sta per cambiare, quindi il posto è esatto. Provato con git 2.35, 2.45 e 2.56.
5. **Le opzioni** `--whitespace=nowarn --no-ignore-whitespace` stanno in un punto solo, per ogni `git apply` interno.

**L'a capo finale (STAGELINES-3).** Git non offre quella divisione. La regola: una riga senza a capo che non è più l'ultima lo prende, dello stesso tipo delle righe vicine.
Da `requests` senza a capo, scegliendo solo `+pandas`, si ottiene `requests` e sotto `pandas`.

**I file non UTF-8.** Tornano a funzionare: Latin-1, Windows-1252, Shift-JIS, e i file letti in una codifica scelta a mano. Un file UTF-16 che git mostra come testo per un attributo
funziona anch'esso, byte per byte come con git.

**Che cosa resta spento, con il motivo scritto sul pulsante**

| Caso | Perché | Che cosa resta |
| :--- | :--- | :--- |
| diff mostrato attraverso un `textconv` | le righe a schermo non sono quelle del file | *Stage*, *Unstage* e *Discard* del file intero |
| diff riletto in una codifica che sposta le righe (UTF-16, a volte ISO-2022-JP) | una riga a schermo non corrisponde a una riga di git: si controlla contandole | lo stesso |
| un file diventato collegamento, o il contrario | per git sono due modifiche, non una | lo stesso |
| metà della modifica di un collegamento | un collegamento ha una destinazione sola | il blocco intero |

Il `textconv` si riconosce dalla configurazione, senza un processo in più: serve un attributo `diff=<nome>`, e quei file li legge già git.

### Le prove

Un generatore crea file, scelte, nomi e impostazioni a caso, e confronta il risultato con un calcolo separato che non usa patch. Quando la scelta è a blocchi interi lo confronta anche con
`git add -p`, `reset -p` e `checkout -p`.

| Prova del prototipo | Casi | Di cui confrontati anche con `git … -p` | Sbagliati |
| :--- | ---: | ---: | ---: |
| Linux, git 2.56 | 2 812 | 722 | 0 |
| Linux, UTF-16 mostrato come testo | 474 | 100 | 0 |
| Linux, git 2.35.8 (la mia copia non ha `add -p`) | 459 | 0 | 0 |
| Windows, git 2.56.1 | 180 | 0 | 0 |

Dentro ci sono: a capo finale assente, LF, CRLF e misti, byte non UTF-8, blocchi uguali, righe che sembrano intestazioni, file nuovi, cancellati e vuoti, permessi, nomi con spazi, date, virgolette, tab e
barre rovesciate, `core.autocrlf`, `.gitattributes`, `apply.*` e `diff.*`. Con i collegamenti l'unico caso diverso è scegliere metà modifica: git rifiuta.

Non ci sono ancora, e vanno aggiunti nel passo 1: permesso cambiato insieme al contenuto (provato a parte dalla contro-revisione, regge), file non tracciati letti come tali, rinomine, filtri,
`working-tree-encoding`, spazi nascosti, due clic di fila.

**Gli stessi 962 casi sul codice di oggi**: 68 sbagliati in silenzio, 48 rifiutati da git, 615 rifiutati perché non UTF-8 (il generatore ne fa apposta molti), 231 giusti.

### Quanto costa

Mediana di 7. Il lavoro è già su un thread: niente per fotogramma.

| | Linux | Windows |
| :--- | ---: | ---: |
| Rileggere la modifica, 1 000 righe | 0,2 ms | 1,3 ms |
| Rileggere, 300 000 righe, 1 blocco | 31 ms | 60 ms |
| Rileggere, 300 000 righe, 7 500 blocchi | 42 ms | 79 ms |
| Lo stesso quando deve leggere git (vedi sotto) | 120 ms | 238 ms |
| `git apply --cached` di un blocco, 1 000 righe | 1,7 ms | 58 ms |
| `git apply --cached` di un blocco, 300 000 righe | 67 ms | 140 ms |

- **Processi git**: nessuno in più nel caso normale. Uno in più, solo al clic, quando CtrlGit fa già leggere il diff a git: attributo `diff=<nome>`, algoritmo `patience`,
  `diff.interHunkContext`, rinomine, file con `add -N`, alcuni CRLF (su Windows con `core.autocrlf=true` anche ogni file nuovo CRLF), lettura interna spenta. Su un file piccolo sono circa 55 ms su Windows.
- **Uno in meno** nei file non UTF-8: oggi il controllo provvisorio lancia un `git diff` in più ogni volta che il diff si apre.
- **Memoria**: 11 MB in più al massimo durante il clic, con 300 000 righe e 7 500 blocchi (Linux). Il diff tiene i suoi byte solo se non è UTF-8.

**Trovato misurando, non è un difetto di questa fase**: scegliere insieme migliaia di blocchi è già molto lento oggi. Con 15 000 blocchi in 300 000 righe git impiega 32 s su Linux e
60 s su Windows. La stessa modifica scritta come un blocco unico: 0,12 s su Linux. Non peggiora; va in roadmap.

## I passi

**Passo 1, i byte giusti (M–L).** Chiude STAGELINES-2, -3, -4, -9, -10, ALTRUI-13, STUDIO-1 e toglie il rimedio di STAGELINES-1. Porta il guardiano e il test generato. I pulsanti passano al nucleo la
scelta e il diff mostrato, non più una patch già fatta: così una patch dal testo non si può più passare.

**Passo 2, l'ordine delle righe (S).** Chiude ALTRUI-11. La finestra passa le coppie che sta mostrando, con la scelta: ricalcolarle non basta, perché cambiano con gli spazi
nascosti e nei diff lunghi, dove le righe si accoppiano in un secondo momento. Nella vista unita non c'è una riga accanto
da rispettare: si calcolano con `inline_block_diff`, e una riga cambiata finisce al posto di quella che le somiglia.

**Passo 3, gli stash (M).** Chiude RESTOREFILE-1, STASHSAVE-4 e STASHAPPLY-5.
- **Se il blocco da cambiare è uno solo**, nel file e nella versione di partenza, resta il `git apply` di oggi: il posto è certo e non serve un processo in più.
- **Se ci sono blocchi gemelli**, decide `git merge-tree`, il motore che usa `git stash apply`; il risultato si scrive con il meccanismo del passo 1. In 160 casi generati dà lo stesso esito di `git stash apply`, con
  git 2.56 e 2.39. Il `git apply` di oggi ne dà uno diverso in 67.
- **Se le versioni si scontrano**: per *Apply This File from Stash* il conflitto di oggi, o il rifiuto se il file ha modifiche non in stage; *Stash Staged Changes Only* rifiuta prima di cominciare.
- **Il limite**: quando un blocco gemello è stato spostato, anche `git stash apply` può sbagliare (12 casi su 41). Lì si fa come git.
- **Scartato** `git merge-file`, che avevo proposto prima: con un blocco spostato sbaglia da solo. Scartato anche confrontare le righe non in stage prima e dopo, come proponeva la caccia: sono uguali, cambia solo il
  posto (provato).
- **Costo**: una decina di processi git, solo con blocchi gemelli; da misurare. `merge-tree` c'è da git 2.38: sotto resta com'è oggi.

**Passo 4, il merge tool (S–M).** Chiude CONFLICT-2, CONFLICT-8 e CONFLICT-W1. Se un lato non è UTF-8 restano solo i pulsanti dei lati interi, che scrivono i byte giusti già oggi. *Overwrite* legge
permessi e a capo prima di mandare il file nel Cestino. Dopo lo stage si rimette il permesso che il merge dà.

**Passo 5, i piccoli (S–M).**
- CONFIGURAZIONI-8: le patch esportate hanno sempre tre righe di contesto.
- EDITOR-4: le righe uguali in testa e in coda si escludono prima di abbinare le altre.
- CHECKOUT-11: i permessi dei file messi da parte tornano com'erano. Lo stesso per lo scarto di righe, che oggi porta un file `0600` a `0644` (STUDIO-2, trovato dalla contro-revisione; `git
  checkout -p` fa uguale). Gli a capo su Windows restano come con `git stash`, e la guida lo dice.
- LFS-9: l'esportazione nomina i file di cui c'è solo il puntatore; *Save This Version As…* non salva un puntatore in silenzio.

## I test

- **Per ogni difetto** uno visto fallire prima, con il nome della sua scheda. I primi: `changes_stage_lines__a_file_not_utf8_keeps_its_bytes`,
  `changes_stage_lines__a_last_line_without_newline_is_not_joined`, `changes_discard_hunk__takes_the_one_clicked_of_two_equal`, `changes_stage_lines__a_new_script_keeps_its_permission`,
  `changes_stage_lines__a_converted_diff_is_off_with_the_reason`.
- **Il confronto generato con git**, nella suite con un seme fisso e pochi casi (300 su Linux in circa 10 s; su Windows meno, perché 180 costano quasi 4 minuti), e lungo a richiesta.
- **Il file cambiato sotto il diff**: rifiuta, niente cambia, il diff si rilegge.
- **Quando non si rifiuta**: due clic veloci su due blocchi, `�` vero in un file UTF-8, file toccato ma uguale, un altro file cambiato nel frattempo, spazi nascosti nella vista, file intero aperto, diff letto da git invece che da CtrlGit.
- **Il guardiano** legge i sorgenti e fallisce se un `git apply` interno non usa le opzioni comuni, o se una patch si costruisce dal testo mostrato. Due eccezioni, contate: *Apply Patch from File…*,
  dove la patch e le impostazioni sono dell'utente, e il calcolo di che cosa ha fatto `git am`, che deve seguire le stesse impostazioni di `git am`.

## Che cosa può rompersi

- **Un rifiuto di troppo.** Se le due letture dello stesso file dessero testi diversi (CtrlGit una volta, git l'altra), ogni clic sarebbe rifiutato. Il confronto guarda le righe e i loro numeri,
  non l'intestazione, e il generatore confronterà anche le due letture.
- **Il permesso di un file nuovo** letto da git con `core.fileMode=false` può essere quello del disco, che `git add` non registrerebbe: si prende dalla regola della lettura interna.
- **Un file che cambia fra la rilettura e `git apply`**, pochi millisecondi. Git rifiuta se le righe intorno non tornano; resta il caso di un file fatto di blocchi tutti uguali. È lo stesso limite
  di `git add -p`.
- **Le frasi e i test**: il passo 1 cambia la forma di sei funzioni pubbliche, chiamate una sessantina di volte nei test.

## Che cosa resta fuori

- Migliaia di blocchi scelti insieme: lento come oggi. In roadmap, **fatto quando** 15 000 blocchi vanno in stage in meno di un secondo.
- Scartare righe di un file LF con `core.autocrlf=true` porta tutto il file a CRLF: lo fa git, è già nella caccia. Si dice nella scheda.
- I permessi e gli a capo dopo uno *Stash* fatto dall'utente e il suo *Pop*: come git. CHECKOUT-11 riguarda solo ciò che CtrlGit mette da parte da sé.
- Un file rinominato fuori da git e aggiunto con `add -N`: righe e blocchi sono rifiutati, come oggi; si usa *Stage* del file. In roadmap.
- I file con un nome non UTF-8 (Linux): righe e blocchi restano rifiutati, come oggi.

## Che cosa non è verificato

- Lo scarto e l'unstage dalla finestra con il meccanismo nuovo: il prototipo è nel nucleo, senza finestra.
- La rilettura dentro CtrlGit: il prototipo legge i byte con `git diff`; il costo è misurato con la lettura interna di oggi, che calcola gli stessi byte e poi li fa diventare testo.
- macOS. Su Windows il confronto diretto con `git add -p`.
- Il ritrovamento delle righe scelte dopo un altro clic: è disegnato, non provato.
- Il passo 3 in un file con filtri, CRLF o un attributo `merge=`, e per *Stash Staged Changes Only* con `merge-tree`.
- STASHAPPLY-5 e LFS-9 nella finestra. La correzione dei passi 4 e 5: solo letta.

## Le domande per Matteo

1. **Parto con i cinque passi, in quest'ordine?** Consiglio: sì. Se il tempo stringe, si rinuncia al 5.
2. **Un file mostrato attraverso un `textconv`** (per esempio un file cifrato che vedi in chiaro): consiglio di continuare a mostrarlo convertito, con righe e blocchi spenti e il motivo. L'alternativa
   è mostrare il testo vero, cioè cifrato, con i pulsanti accesi: per un PDF o un file cifrato il diff non servirebbe più a leggere.
3. **L'a capo che manca**: consiglio di aggiungerlo quando la riga non è più l'ultima. L'alternativa è rifiutare la scelta, che è però la più naturale.

## Che cosa ha cambiato la contro-revisione

Il meccanismo del passo 1 ha retto: nessun byte e nessun permesso sbagliato, anche con altri 3 762 casi e controlli più stretti. Ha cambiato quattro cose:
- il passo 3: `git merge-file` poteva scrivere nel blocco sbagliato dove oggi va bene. Ora decide `git merge-tree`, e solo con blocchi gemelli;
- il confronto al clic: com'era scritto rifiutava il secondo di due clic veloci, che oggi funziona;
- STUDIO-1 e STUDIO-2, che lo studio non aveva visto;
- il passo 2: le coppie devono essere quelle a schermo, non ricalcolate.

Ha anche fatto correggere i numeri della tabella e stringere i controlli del generatore; i conti qui sopra sono quelli rifatti dopo.

## Com'è andata

Fatta fra il 26 e il 27/12/2026, nei cinque passi e in quest'ordine. I 17 difetti sono chiusi, e con loro STUDIO-1 e STUDIO-2. Che cosa è cambiato rispetto allo studio:

- **La patch si scrive sempre in avanti**, anche per togliere: con `git apply --reverse` i git fino alla 2.45 davano un permesso sbagliato a un file ricreato.
- **La versione deve essere quella del diff.** Cercare le righe per numero e testo non bastava: uno scarto seguito da uno stage, o un salvataggio di un altro programma, poteva
  portare un blocco uguale allo stesso posto. Ora si confronta anche il codice che git dà al contenuto. Se è cambiata solo quella versione, come in un log che cresce, la riga deve
  stare allo stesso posto in tutte e due.
- **Un secondo clic veloce** funziona su un altro blocco di righe. Sullo stesso blocco è rifiutato e il diff si rilegge.
- **Passo 3**: per *Stash Staged Changes Only* non decide `git merge-tree`. Per togliere una modifica un'unione è lo strumento sbagliato (con `merge=union` tiene tutte e due le
  versioni), e git 2.42 va in crash senza gli attributi. Le due modifiche si combinano in memoria, senza processi; se si toccano si rifiuta prima di cominciare.
- **Il posto è certo** solo se il blocco c'è una volta e niente intorno è cambiato dopo lo stash. Un blocco copiato e poi ritoccato c'è una volta sola anche lui.
- **I permessi** tornano in ogni `git apply`, anche di una patch dell'utente.

**La contro-revisione** ha fatto tre giri, con due revisori. Ha trovato difetti veri nelle correzioni a ogni giro; i più seri: la finestra bloccata scegliendo migliaia di blocchi nella vista
affiancata (circa 280 s, stimati, con 15 000 blocchi), il salvataggio lentissimo di un file con a capo misti, e i blocchi uguali presi per errore. Tutti corretti, con un test ciascuno.

| Confronto | Prima della fase | Ora |
| :--- | ---: | ---: |
| *Apply This File from Stash* in 1 507 file di blocchi uguali: diverso da `git stash apply` senza dirlo | 480 | 2 |
| *Stash Staged Changes Only* in 1 500 modifiche a sorgenti veri: giuste | 1 268 | 1 456 |
| ... stash salvato e file non ripuliti | 230 | 0 |
| ... rifiutate senza toccare niente | 0 | 39 |
| ... sbagliate | 2 | 5 |

Le righe dello stash in stage sono misurate su `df5ba056`; dopo sono cambiati solo l'a capo aggiunto e un rifiuto in più, e il conto non è stato rifatto.

**I costi** (Linux, mediana di 7, sul codice finale). Lo stage di un blocco passa da 1,8 a 2,1 ms in un file di 1 000 righe e da circa 66 a 125 ms in uno di 300 000; aprire quel diff da 32 a 55 ms,
perché si calcola il codice git del contenuto. Tutto fuori dal thread della finestra, e i processi git sono gli stessi. *Apply This File from Stash* in un file piccolo resta a 3 ms quando il posto è
certo, altrimenti circa 20 ms e una dozzina di processi; in uno di 300 000 righe circa 0,3 s. Su Windows il codice finale non è misurato.

**L'ultima rilettura**, di un revisore nuovo, ha trovato il difetto più serio rimasto: se un altro programma metteva una sezione uguale al posto di quella mostrata, *Discard* toglieva la riga
di un'altra sezione. La prima correzione ne chiudeva solo una forma; la regola finale è più semplice: le modifiche rilette devono essere quelle mostrate, nello stesso ordine, meno quelle già
fatte, o tutte con righe aggiunte in fondo al file. Altrimenti si rifiuta. Costa 25 secondi clic rifiutati di troppo su 1 121, su file veri; nessuno nel blocco sbagliato.

**Le suite complete**, sul codice finale (`3ccb256c`; dopo solo documenti): Linux 4 113 passati, 0 falliti, 56 ignorati; Windows 3 945 passati, 0 falliti, 57 ignorati, clippy pulito. Un primo giro su
`386e7443` aveva 3 falliti, gli stessi sui due sistemi: test che leggono il codice o i comandi git, aggiornati in `70135681`; il giro è stato rifatto perché dopo è cambiato il programma. macOS è
controllato solo da clippy: la suite la fa GitHub dopo il push.
