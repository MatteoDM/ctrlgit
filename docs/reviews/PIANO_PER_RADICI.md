# Piano per radici: chiudere le cause, non i difetti uno a uno

Stato: del 24/12/2026; Matteo ha deciso lo stesso giorno che cosa entra nella 0.36 e le domande 1–3, e la 5 il 02/01/2027; restano aperte le
4, 6 e 7. Si
parte dopo la 0.35. Letto su `main` a `5afaa25b`: è
provato solo ciò che è detto provato.

**Perché.** Negli stessi giorni due sessioni hanno cercato difetti: la «[Caccia alle perdite di dati](CACCIA_PERDITE_DATI_0.35.md)», che li prova, e la
lettura dei [difetti di altri client](DIFETTI_DI_ALTRI_CLIENT_2026-12.md). Tornano le stesse cause. Correggerli uno a uno
costa di più e non impedisce il prossimo: qui ogni causa si chiude una volta, con un test che fallisce se si riapre.

**Quanto copre.** La caccia è finita la sera del 24/12/2026: 326 difetti distinti, 11 gravi, 167 medi e 148 bassi. I gravi e i medi:

| | Chiusi | In tutto |
| :--- | ---: | ---: |
| La 0.35: gli 11 gravi e 11 medi | 22 | 22 (12 %) |
| Blocco A1, fasi 1–5 | 57 | 79 (44 %) |
| Blocco A2, fasi 6–10 | 46 | 125 (70 %) |
| Blocco B, fasi 11–16 | 41 | 166 (93 %) |
| Fuori, con il motivo | 12 | 178 |

I bassi si correggono con la loro fase. Il conto è sui difetti distinti; gli elenchi dell'appendice sono più lunghi, perché alcuni
identificativi sono lo stesso difetto trovato due volte. È una previsione: 23 dei 57 medi del blocco A1 stanno nelle fasi 2 e 4, che
vanno ancora studiate. I resti delle correzioni della 0.35 sono in roadmap (*I resti del passo 5c*).

**Parole usate.** S, M, L: taglia di una fase (piccola, media, grande). *Autostash*: le modifiche messe da parte prima di
un'azione e rimesse dopo. *Guardiano*: un test che legge i sorgenti e fallisce se un punto nuovo salta il controllo.
*Reftable*: un formato recente dei riferimenti di git. *Storia lunga*: i sei passi della voce *La storia lunga* di [`docs/ROADMAP.md`](../ROADMAP.md).

## Le sei radici

| | Radice | In parole semplici | Esempio |
| :--- | :--- | :--- | :--- |
| R1 | Bersaglio al momento sbagliato | l'azione sceglie il ramo quando parte, non quando clicchi | *Commit and push* pubblica un altro ramo |
| R2 | Errore preso per vuoto | una lettura fallita diventa «pulito» o «nessun commit» | *Working tree clean* con delle modifiche |
| R3 | Messaggio che non viene dal fatto | l'esito è deciso dal codice di uscita di git | *Pull completed*, ma le modifiche non sono tornate |
| R4 | Testo solo nella finestra | ciò che hai scritto sparisce senza che tu lo decida | il messaggio di commit, chiudendo la scheda |
| R5 | Si distrugge senza inventario | nessuno guarda prima che cosa va perso, o la domanda non lo dice | *Discard all* cancella un `.env` |
| R6 | Operazione in corso ignorata | un'azione chiude o rovina un merge o un rebase fermo | *Unstage All* chiude il merge |

L'ipotesi di partenza erano le prime quattro. Alla verifica spiegavano il 38 % dei difetti gravi e medi delle due sessioni: R5 e R6
mancavano, e sono quelle che fanno perdere più lavoro. Due famiglie non hanno un rimedio unico ma pesano abbastanza da avere una
fase: i **byte alterati** e le **azioni interrotte a metà**.

## Come si lavora

Come nella 0.34 ([`PIANO_0_34.md`](PIANO_0_34.md)): una fase alla volta, in una sessione e in un worktree suoi; ogni difetto ha un
test che si vede fallire prima; contro-revisione indipendente; suite completa su Linux e Windows una volta sola; scheda, guida e
`CHANGELOG.md` nello stesso commit; commit sul sì di Matteo. In più:

- **niente funzioni nuove**, tranne la ricerca corretta della 0.36, **e niente riscrittura generale** (decisione D1): per ogni
  radice il meccanismo più piccolo, su ciò che c'è;
- **un guardiano per radice**, come `tests/working_tree_rewrites.rs`, con le eccezioni contate e motivate. Dice che il controllo c'è,
  non che la frase è vera: per quello serve il test di ogni caso;
- **un test che dice quando non si chiede**, in ogni fase che aggiunge una domanda o un rifiuto;
- **nessun processo git in più** per le azioni normali; dove serve, si misura prima e dopo anche su Windows;
- una fase larga dice il suo taglio prima di partire, e ciò che resta va in roadmap con il suo «fatto quando».

**Nella 0.35** entrano già due pezzi definitivi: una sola funzione per `git checkout <nome>` e un controllo «operazione in corso» che
lascia passare il bisect. Deciso da Matteo il 24/12/2026: oltre ai gravi confermati entrano STAGELINES-1, UIRACE-1 e lo strumento di
merge esterno (ALTRUI-1); `⌘Q` su macOS va solo nei *Known issues*; *Remove Worktree* e *Prune Worktrees* per ora rifiutano e nominano i
commit dei sottomoduli non inviati, e il dialogo che li elenca prima viene con la fase 6. Una correzione che resta fuori dalla 0.35 entra nella fase della sua radice.

## Blocco A1, la 0.36: prima ciò che perde lavoro in un gesto comune

| Fase | Che cosa | Radice | Taglia | Stato |
| :--- | :--- | :--- | :--- | :--- |
| 1 | Un merge o un rebase fermo non si chiude per sbaglio | R6, R5 | M–L | fatta: 25/12/2026, vedi sotto |
| 2 | Un'azione interrotta a metà rimette le modifiche, o dice dove sono | a sé | L | fatta: 25/12/2026, vedi sotto e [`STUDIO_FASE2_0.36.md`](STUDIO_FASE2_0.36.md) |
| 3 | Chi scarta o riscrive si ferma se non ha potuto leggere | R2 | M | fatta: 26/12/2026, vedi sotto |
| 4 | Lo stage di righe non cambia un byte che non hai scelto | a sé | L | fatta: 27/12/2026, vedi sotto e [`STUDIO_FASE4_0.36.md`](STUDIO_FASE4_0.36.md) |
| 5 | Le perdite che nessuno guarda e nessuna decisione copre | R5 | L | fatta: 27/12/2026, vedi sotto e [`STUDIO_FASE5_0.36.md`](STUDIO_FASE5_0.36.md) |

**Fase 1, operazione in corso.**
- *Oggi*: *Stash*, *Reset* e *Unstage All* chiudono un merge senza dirlo; *Skip* a una fermata *Edit* butta le modifiche e tiene il
  commit; *Abort* non nomina tutto ciò che va perso.
- *Dopo*: le prime due rifiutano e dicono come uscirne, *Unstage All* toglie solo i file in stage, *Skip* lì è spento, *Abort* nomina
  anche i commit fatti durante la fermata. Si corregge la frase «both in the stash and in the files».
- *Guardiano*: ogni comando che muove la storia passa dal controllo, o sta fra le eccezioni.
- *Fatta il 25/12/2026*: chiusi tutti i difetti della riga 1 dell'appendice, più V5C-3, V5C-5 e il minore 25 della revisione
  mirata della 0.35. Restano in roadmap i minori 8, 10 e 11, che sono un altro pezzo di codice (come si distingue il lavoro di git
  da quello dell'utente). Decisioni prese lavorando:
  - il rifiuto (D32) vale per tutto ciò che chiude un'operazione, ne avvia un'altra o mette via i file: anche pull, merge,
    rebase, cherry-pick, revert, patch come commit, *Amend* e `fixup!`, non solo *Stash* e *Reset*;
  - a una fermata *Edit* *Reset*, *Amend* e il commit **restano**: la guida li indica per dividere un commit, e lì git non
    chiude niente. *Stash* rifiuta anche lì, come deciso;
  - per dividere un commit serviva un terminale: nel pannello c'è *Commit staged changes, stay here* (GIORNATA-2);
  - *Continue* di un rebase con niente in stage chiede come *Skip* (DOMANDE-3);
  - fra due commit di una serie di cherry-pick o revert *Stash* resta: git non dimentica niente, ed è ciò che consiglia lui.
    *Continue* lì rifiuta e nomina il commit non applicato, che git salterebbe in silenzio (OPERATION-4, era nella fase 14);
  - una patch avviata dentro un rebase è l'operazione mostrata finché non finisce, come per git (OPERATION-10).
  Il guardiano è `crates/ctrlgit-core/tests/history_moves.rs`.

**Fase 2, azione interrotta.** Prima uno studio, perché le cause sono vicine ma non una sola.
- *Oggi*: un pull fermato o un rebase che non parte lasciano le modifiche fuori dai file, senza dire dove
  sono. Il *Cancel* mentre gira un hook è già nella 0.35: su Linux e macOS l'hook rimette le modifiche, su Windows il
  messaggio nomina la patch. Una scrittura fallita tronca il file. *Find dropped stashes*, su cui conta il recupero, può smettere di funzionare.
- *Dopo*: il lavoro è al suo posto, oppure il messaggio nomina dove si trova e come riaverlo. Si comincia da *Find dropped stashes*.
- *Fatta il 25/12/2026* nei sette passi dello studio, con le quattro scelte di Matteo: le modifiche messe da parte da un pull
  tornano nei file se sono puliti, se no nella lista degli stash; all'apertura si dice e si offre un pulsante; dentro uno `squash`
  o un merge *Continue* è spento e resta *Abort*; BIGREPO-8 e LFS-3 vanno in roadmap. I guardiani leggono i sorgenti:
  `history_moves.rs` (pull, merge e rebase riportano l'autostash), `whole_files.rs` (nessuna scrittura diretta sui file
  dell'utente), `held_files.rs` (ogni `git apply` tiene i file che riscrive).

**Fase 3, leggere prima di scartare.**
- *Oggi*: sette punti decidono ciascuno per conto suo se c'è già un commit, e un errore vale «no». Con il file del ramo vuoto dopo
  un'interruzione di corrente, *Discard all* cancella anche file committati mai toccati. Se sparisce il `.git`, *Hard Reset* agisce
  sul repository della cartella sopra.
- *Dopo*: una funzione sola, che distingue «no» da «non ho potuto leggere»; nel secondo caso si rifiuta e niente cambia.
- *Fatta il 26/12/2026*: chiusi gli otto difetti della riga 3 dell'appendice. Decisioni prese lavorando:
  - «c'è già un commit?» si legge dai file del repository, senza processi git (`git/head.rs`); «no» si dice solo se il ramo non è
    da nessuna parte, non ha un reflog e anche git non lo trova (un processo in più, solo lì). Si legge due volte prima di rifiutare. Il
    rifiuto nomina il file e, se il reflog lo dice, l'id da scriverci;
  - vale anche per *Unstage*, perché git lì svuota l'indice, e per lo scarto dentro un sottomodulo;
  - il `.git` sparito si controlla in un punto solo, dove parte ogni git: quella lettura c'era già. Un comando che vuole un
    repository non parte in una cartella senza `.git`, e la rilettura lo dice lasciando a schermo ciò che c'era;
  - nel clone *shallow* il rifiuto copre anche *Amend*, *Revert* e *Cherry-Pick* di quel commit, non solo *Drop* e il messaggio, e il
    *Rebase* che lo riapplicherebbe: con `--depth 1` un *Amend* taglia la storia, e un *Revert* cancella tutti i file venuti prima, con uscita 0;
  - il token di un server si cancella solo se le impostazioni che si salvano lo avevano, o se il server è tolto in *Impostazioni*; con un valore del tipo sbagliato
    in `config.json` l'impostazione resta com'era, invece di tornare al valore di partenza.
  Le tre contro-revisioni hanno trovato nelle correzioni quattro perdite vere, chiuse: un `commondir` illeggibile per un istante, un
  `packed-refs` rovinato, due nomi che si leggono uguali, una rilettura delle impostazioni che faceva cancellare lo stesso il token.
  Il guardiano è `crates/ctrlgit-core/tests/head_reads.rs`; i casi in cui non si rifiuta sono in
  `tests/read_before_discarding.rs`. I resti sono in roadmap.

**Fase 4, stage di righe.** Prima uno studio: la patch si fa oggi dal testo mostrato, non dai byte del file.
- *Oggi*: righe in ordine sbagliato, incollate a fine file o messe in un blocco gemello; permessi persi; testo convertito nell'indice.
- *Dopo*: per ogni caso il file è uguale a quello che dà git con la stessa scelta. Toglie il rimedio provvisorio della 0.35 per i file
  non UTF-8.
- *Fatta il 27/12/2026* nei cinque passi dello studio: chiusi i 17 difetti della riga 4 dell'appendice, più STUDIO-1 e STUDIO-2
  trovati studiando. Decisioni:
  - la finestra passa la scelta e il diff mostrato, mai una patch: al clic la modifica si rilegge nei byte del file, e se il file non è
    più quello mostrato si rifiuta e si rilegge. Vale anche per un secondo clic sullo stesso blocco di righe, per uno scarto seguito
    subito da uno stage, e se un altro programma ha cambiato altro nel file: potevano prendere un blocco uguale;
  - righe e blocchi sono spenti, con il motivo, solo dove il diff non mostra le righe del file: `textconv`, una codifica che le sposta,
    un file diventato collegamento (scelta di Matteo). L'ultima riga senza a capo lo prende, se non è più l'ultima (scelta di Matteo);
  - uno stash torna nel suo blocco: dove il posto non è certo decide `git merge-tree`, il motore di `git stash apply`. Per lo stash
    delle sole modifiche in stage, se le modifiche si scontrano, si rifiuta prima di toccare qualcosa;
  - ogni `git apply` interno ha le stesse opzioni; una patch dell'utente segue ancora le sue impostazioni;
  - i permessi dei file che git riscrive per conto di CtrlGit tornano com'erano, anche con *Apply Patch*.
  Il guardiano è `crates/ctrlgit-core/tests/patches_keep_their_bytes.rs`; il confronto generato con git è in `lines_like_git.rs` e
  `twin_blocks.rs`. I resti sono in roadmap.

**Fase 5, perdite non guardate.**
- *Oggi*: il fetch automatico può cancellare tag e rami che esistono solo qui; un checkout con `submodule.recurse` cancella le modifiche
  nel sottomodulo; *Apply Patch* scrive sopra un file non tracciato; *Discard all* cancella ciò che si salva mentre lavora; *Restore* e
  *Remove File* tolgono più di ciò che nominano. Con lo sparse checkout acceso, merge, fast-forward, pull, rebase, cherry-pick,
  bisect, *Reset Local* e *stash apply* scrivono sopra un file non tracciato (checkout, *Undo* e *Redo* sono già nella 0.35).
- *Dopo*: ognuna rifiuta, o nomina ciò che va via. Dopo il Cestino nessun `clean` dei file non tracciati.
- *Fatta il 27/12/2026* nei sette passi dello studio: chiusi 34 dei 35 difetti della riga 5 dell'appendice; CINQUEB-4 e un pezzo di
  CINQUEB-3 sono in roadmap, CINQUEB-5 fra i casi di sicurezza. Decisioni di Matteo:
  - il fetch **automatico** non cancella mai ciò che esiste solo qui; *Fetch* e *Pull* chiesti dall'utente seguono le impostazioni di git;
  - un file salvato mentre *Discard all* lavora resta com'è, ed è nominato alla fine;
  - la pulizia LFS chiede prima al server, e senza risposta non cancella niente. Con un remoto su disco, un agente di trasferimento
    proprio o un git-lfs prima della 3.5 è rifiutata, con il motivo.
  E dal lavoro: nello sparse checkout si rifiuta dove git rifiuta altrove, seguendo la serie passo per passo; se due nomi sono lo stesso
  file lo dice il disco, non `core.ignoreCase`.
  I guardiani sono `crates/ctrlgit-core/tests/other_ways_to_lose.rs` (i comandi che scrivono per un'altra strada, quelli che tolgono
  riferimenti, i file che CtrlGit cancella da sé, ognuno con il suo motivo) e il confronto generato in `sparse_writes_over_nothing.rs`.
  I resti sono in roadmap.

## Blocco A2: il resto di ciò che si perde

| Fase | Che cosa | Radice | Taglia | Stato |
| :--- | :--- | :--- | :--- | :--- |
| 6 | *Remove Worktree* e i commit che restano senza nome | R5 | L | fatta: 01/01/2027, vedi sotto e [`STUDIO_FASE6_0.38.md`](STUDIO_FASE6_0.38.md) |
| 7 | I messaggi scritti non spariscono | R4 | M | fatta: 02/01/2027, vedi sotto e [`STUDIO_FASE7_0.38.md`](STUDIO_FASE7_0.38.md) |
| 8 | Il merge tool: scelte tenute, lati letti da git | R4 | M–L | da fare |
| 9 | File ignorati: chiedere e mettere nel Cestino | R5 | L | da fare |
| 10 | Versioni solo in stage e testo tolto dai filtri | R5 | L | da fare |

**Fase 6.** Il dialogo legge su un thread tutto ciò che va via con il worktree: commit e stash dei sottomoduli, commit di un `HEAD`
staccato, file ignorati o nascosti. `--force` resta spento finché non ha letto. *Prune Worktrees* chiede ed elenca. Una rimozione a metà
dice che cosa non c'è più. Fine del bisect, checkout, *Update Submodule* ed eliminazione di un ramo dicono i commit che lasciano senza
nome.
- *Fatta il 01/01/2027*: chiusi i 21 difetti della riga 6 dell'appendice, nessuno dei quali era già chiuso dalle fasi 1–5 e 11, più V5C-2 (con un
  caso stretto che resta) e il minore 15 della revisione mirata della 0.35. Decisioni prese lavorando:
  - **dire non è chiedere**: un checkout, un bisect, *Update Submodule*, un pull e l'eliminazione di un ramo **dicono** nella barra i commit che lasciano,
    con il modo di riaverli, e non si fermano, come git. **Chiede** solo ciò che cancella: il worktree, il *prune*, il clone di un sottomodulo;
  - è nominato solo ciò che è **fatto qui** (lo dice il reflog di `HEAD`): non un commit di altri, non uno rifatto con *amend*;
  - la rimozione rilegge e fa ciò che la domanda ha mostrato, o niente; i commit dei sottomoduli, rifiutati dalla 0.35, si lasciano andare dopo
    averli visti. Ciò che non si è potuto leggere è una riga della domanda e vuole *Force*;
  - *Prune Worktrees* elenca con una casella per worktree, e spunta solo quelli che non perdono niente: tenerne uno c'era già, ma lo decideva CtrlGit;
  - i file ignorati sono elencati, non messi nel Cestino: è della fase 9, e il dialogo lo dice;
  - **riaperta e richiusa il 02/01/2027**: una rilettura indipendente ha trovato perdite che restavano (un rebase fermo senza ramo, un comando che teneva
    un commit solo, il *prune* di una registrazione non mostrata). L'inventario ora parte da tutto ciò che il worktree è il solo a tenere, e un test
    generato lo confronta con `git fsck`;
  - dopo una rimozione a metà il ramo chiesto insieme resta, ed è detto: ogni passo parte solo se il precedente è riuscito;
  - per un tag o un remoto la domanda non aspetta la lettura: in una storia lunga può durare secondi, e quei commit restano fino alla pulizia di git.
  Il guardiano è in `crates/ctrlgit-core/tests/other_ways_to_lose.rs`: ogni comando che toglie un nome o sposta `HEAD` è contato, con chi dice ciò
  che lascia. I resti sono in roadmap.

**Fase 7.** Un solo punto svuota la casella del commit. Uscita, chiusura di una scheda, risposta dell'AI e comando rifiutato mettono il
testo nella cronologia dei messaggi, senza una domanda in più. Un campo di testo nuovo fa fallire il guardiano finché non dice che cosa ne
è del suo testo.
- *Fatta il 02/01/2027*: chiusi i difetti della riga 7 dell'appendice, nessuno dei quali era già chiuso dalle fasi 1–6 e 11, tranne DOMANDE-9, che è in
  roadmap con il suo motivo. Chiuso anche DOMANDE-6, della fase 8: sono le stesse righe di *Quit when finished*. Decisioni prese lavorando:
  - ciò che l'utente non ha scritto (il modello, il messaggio dell'ultimo commit con *Amend*, le parole dell'AI, il messaggio preparato da git) non va in
    cronologia finché non lo cambia;
  - il messaggio di un merge o di un rebase fermo è legato al passo (tipo, commit, numero, messaggio di git), non più ai nomi dei rami. Resta nel pannello se il
    comando è rifiutato e dopo *Restart Conflicts*; se il passo finisce senza usarlo va in cronologia. All'uscita non si chiede più neanche per quello;
  - a un'operazione ferma, *Commit Staged Changes* e *Use a Previous Commit Message…* della palette valgono per il pannello che si vede;
  - si chiede solo quando il testo si perderebbe davvero: il file non si scrive (l'uscita aspetta al massimo 4 secondi), o il messaggio supera i 64 KB;
  - il formato di `commit-messages.json` non cambia.
  Il guardiano è `crates/ctrlgit-ui/tests/written_texts.rs`: ogni campo di testo dice che cosa ne è del suo testo, e un solo file svuota o sostituisce un messaggio.

**Fase 8.** Un solo punto cambia ciò che il merge tool mostra (oggi 17). Una rilettura non sostituisce mai scelte non salvate: l'editor
resta, con una nota, e *Save* rifiuta. *Stage All* chiede prima di dare per risolto un file con i marcatori, come fa già *Mark resolved*. I
due lati vengono dalle versioni che git tiene, non dai marcatori nel testo.

**Fase 9.** Un `.env` o un database locale ignorato dove git deve scrivere: una domanda sola, con i nomi, *Move to Trash and Continue* o
*Cancel*. Per checkout e fast-forward rifiuta git stesso con `--no-overwrite-ignore` (provato con 2.35.8 e 2.56): CtrlGit poi confronta i
contenuti, e se sono uguali prosegue. Bisect e rebase mettono da parte e rimettono, perché lì il file serve di nuovo alla fine. *Undo*,
*Drop* e *Reset Local* fanno la stessa domanda.

**Fase 10.** Prima di *Unstage*, *Reset* mixed, *Undo* e di un autostash si guarda se un testo esiste solo in stage. *Pop* rimette quella
versione, o tiene lo stash e lo dice. Lo stesso per ciò che un filtro toglie. La domanda nasce solo da righe che il file sul disco non ha,
altrimenti lo stage a blocchi diventa fastidioso.

## Blocco B: la finestra dice il vero

| Fase | Che cosa | Radice | Taglia | Stato |
| :--- | :--- | :--- | :--- | :--- |
| 11 | Ciò che non si legge è detto, non mostrato vuoto | R2 | L | fatta il 29/12/2026, nella 0.37 ([studio](STUDIO_NON_LETTO_0.37.md)) |
| 12 | Ultimo commit, passo e riferimenti sono quelli della domanda | R1 | L | da fare |
| 13 | Ogni azione sul ramo attivo vale solo per il ramo mostrato | R1 | L | da fare, dopo la domanda 4 |
| 14 | L'esito viene dal repository dopo l'azione | R3 | L | da fare |
| 15 | Dialoghi, piano del rebase e pull request tornano se git rifiuta | R4 | M | da fare |
| 16 | Gli altri pannelli e i dischi scollegati | R2 | M | da fare |

**Fase 11.** ✅ Per ogni parte non letta la finestra dice il motivo e tiene ciò che mostrava; le azioni che la usano sono spente o
rifiutano. Un repository *reftable* va a git invece di sembrare vuoto. Un ramo rovinato è nominato, e gli altri si vedono; *Merge* e *Pull*
lo rifiutano prima. Il guardiano è `tests/unread_reads.rs`. **Va fatta prima del passo 4 della storia lunga**: riusare righe senza sapere se la lettura è fallita nasconde il guasto
fino a F5.

**Fase 12.** *Amend* si spegne se `HEAD` cambia. *Skip*, *Abort* e *Continue* valgono per il passo della domanda. Un ramo o un tag mosso
dopo la domanda non si elimina. *Force Push* nomina i commit e i rami che toglie davvero. Un doppio clic su *Pop* toglie uno stash.

**Fase 13.** Ciò che era a schermo è fotografato al clic, o all'apertura del dialogo, e ricontrollato nella prima riga del lavoro, in 28
punti. Sostituisce tre dei sette controlli che oggi lo fanno ciascuno a modo suo. Rischio: rifiutare azioni buone. Chiude un solo difetto
della caccia, ma nove dell'altra lettura.

**Fase 14.** Pochi file letti prima e dopo le azioni che muovono la storia dicono se non c'era niente da fare, se git si è fermato, se le
modifiche sono rimaste nello stash. Le 77 frasi fisse di oggi sono elencate, e l'elenco può solo scendere.

**Fase 15.** *Reword*, *Create Tag*, *Squash* e *Stash* tornano con il loro testo se git rifiuta. Il piano del rebase resta finché il rebase
non parte. Ogni ramo ha il testo della sua pull request.

**Fase 16.** *Compare*, i dettagli di più commit, le immagini, *Pull Requests* e le verifiche dicono l'errore. Un disco scollegato non toglie
il repository dall'elenco. Non chiude difetti della caccia: può scendere in fondo.

**Che cosa serve prima di che cosa.** La 3 introduce la lettura che distingue «no» da «errore», e la 11 la riusa. La 1 introduce il conto dei
commit senza nome, e la 6 lo riusa. La 2 introduce la lettura dell'autostash, e la 14 la riusa. La 7 e la 12 toccano le stesse righe della
casella del commit: mai in parallelo.

## Domande per Matteo

1. **Quando.** ✅ Deciso da Matteo il 24/12/2026: **la 0.36 è il blocco A1 più il passo 1 della storia lunga** (la ricerca corretta).
   L'ordine, confermato da Matteo il 27/12/2026: il passo 1 per ultimo, dopo la fase 5. Fatto il 28/12/2026
   ([`STUDIO_RICERCA_0.36.md`](STUDIO_RICERCA_0.36.md)). Al suo «Fatto quando» si aggiunge ciò che
   dicono i [difetti di altri client](DIFETTI_DI_ALTRI_CLIENT_2026-12.md) (*Che cosa insegna alla 0.36*, punto 1).
   Di conseguenza, confermato da Matteo il 29/12/2026: la 0.37 porta la fase 11 e i passi 2–6 della storia lunga; il blocco A2 e il
   resto del B vengono dopo, prima delle quattro settimane d'uso (criterio 7 di
   [`PROPOSTA_CRITERI_1_0.md`](PROPOSTA_CRITERI_1_0.md)). La voce *La 0.36* di [`docs/ROADMAP.md`](../ROADMAP.md) è riscritta così dal 24/12/2026.
2. **File ignorati: riaprire la decisione del 05/12/2026?** ✅ Sì (Matteo, 24/12/2026): si chiede con i nomi e si mette nel Cestino. Allora la
   domanda parlava solo del checkout; oggi la stessa perdita è provata in merge, pull, cherry-pick, revert, stash e bisect. Con la fase 9
   cambiano anche D15, i *Limiti noti*, la guida e le classi note del generatore; fino ad allora resta com'è.
3. **Con un'operazione in corso, rifiutare o chiedere?** ✅ Rifiutare e dire come uscirne (Matteo, 24/12/2026), come fa già *Undo*. È una scelta
   più severa di git, da scrivere fra le decisioni. Vale già nella 0.35 per il cambio di ramo.
4. **Doppio clic su un ramo e subito *Pull*: che cosa vale?** Consiglio: se il pulsante nomina il ramo vale quello; se non lo nomina vale il ramo
   che il checkout in coda sta raggiungendo.
5. **Messaggio di commit a metà, uscendo o chiudendo la scheda?** ✅ Va nella cronologia dei messaggi, senza domanda (Matteo, 02/01/2027). La
   decisione del 14/12 resta: la scheda riparte vuota.
6. **Bozza su disco contro crash e spegnimento?** Consiglio: sì, ma dopo questi blocchi, perché cambia il formato di `commit-messages.json`.
7. **Pull che guarda i file ignorati fra il fetch e il merge**: 2 processi in più, circa 0,1 s su Windows (stimato). Consiglio: sì, dopo averlo
   misurato. Per il pull con rebase resta il limite scritto in guida.

## Rischi

- **Rifiuti e domande di troppo**: un'app che chiede sempre insegna a confermare senza leggere.
- **Le fasi larghe**: sette sono L, tre M–L e due non studiate.
- **Le frasi che cambiano**: molti test confrontano il testo, e il colore della barra di stato dipende dalle parole.
- **Ciò che il guardiano non vede**: un errore perso in un canale, una frase falsa nella forma giusta, i git lanciati da git.
- **Trovare altri difetti lavorando**: ognuno si assegna a una fase prima di avviarla.

**Chiusi i tre blocchi il criterio 1 non è ancora soddisfatto da solo**: restano i 12 medi qui sotto, ciascuno da correggere o da accettare
per iscritto.

## Che cosa resta fuori

- **Confine di sicurezza** (3 medi, più le voci dell'altra lettura): un lavoro suo, dopo le fasi 12–16 ([`docs/ROADMAP.md`](../ROADMAP.md), *L'ordine del lavoro*). Un altro è
  già corretto nella 0.35. I dettagli non sono nel repository.
- **Riscritture che toccano altri rami** (3): prima la regola, con la skill `git-semantics`.
- **Codifica dei messaggi di commit** (4): messaggi in vecchie codifiche, e le righe che iniziano con `#` nelle note di un tag.
- **Casi isolati** (2 medi e qualche basso): come git, o in uno stato raro.
- **Attese, viste vecchie, crash della scheda grafica, LFS**: i casi 7, 10, 13 e 15 dei
  [difetti di altri client](DIFETTI_DI_ALTRI_CLIENT_2026-12.md), in roadmap ciascuno con il suo «fatto quando».

## Appendice: quale difetto in quale fase, e i test

Gli identificativi sono quelli della caccia. La scheda di ognuno è nel [suo
rapporto](CACCIA_PERDITE_DATI_0.35.md), tranne quelle di sicurezza ancora aperte. I test sono i primi da scrivere; ogni difetto ha comunque il suo.
I *bassi*, e i medi aggiunti alla fine delle righe, vengono dall'ultima parte della caccia.

| Fase | Difetti | I primi test |
| :--- | :--- | :--- |
| 0.35 | UNDO-1, CHECKOUT-1, UNDO-4, CHECKOUT-3, CHECKOUT-4, PICKAPPLY-6, PICKAPPLY-7, UIRACE-1, CONFLICT-1, STAGELINES-1, DISCARD-1, OPERATION-1, WORKTREE-1, ALTRUI-1, ALTRUI-3b, ALTRUI-9, ALTRUI-15, FORGEHOOKS-1, FUZZFILES-2, FUZZREFS-1, USCITE-1, SCIMMIA-1, CINQUEB-1, TESTI-1, di FUZZFILES-1 il checkout con *Undo* e *Redo*, e di BIGREPO-1 l'avviso con il rifiuto | nelle schede della caccia |
| 1 | STAGELINES-5, STASHSAVE-2, STASHSAVE-3, RESET-3, OPERATION-2, OPERATION-3, ALTRUI-2, UIRACE-7, CHECKOUT-6, CANCEL-3, SUBMODULE-2, REBASE-1, DOMANDE-2, DOMANDE-3, GIORNATA-2, USCITE-4, USCITE-6; *bassi*: OPERATION-10, OPERATION-W1, USCITE-8 | `changes_unstage_all__keeps_the_merge_in_progress`, `stash_save__is_refused_during_a_merge`, `operation_skip__is_off_at_an_edit_stop_and_says_why`, `operation_abort__names_the_commits_made_at_the_stop`, `stash_save__asks_nothing_with_no_operation` |
| 2 | STASHAPPLY-1, CANCEL-1, CANCEL-2, REBASE-2, MERGEPULL-1, MERGEPULL-2, FORGEHOOKS-2, FORGEHOOKS-4, PICKAPPLY-3, EDITOR-3, CONFLICT-7, STAGELINES-7, RESTOREFILE-7, DISCARD-6, LFS-1, SCIMMIA2-2, USCITE-5; *bassi*: BIGREPO-5, BIGREPO-8, EDITOR-5, EDITOR-6, FORGEHOOKS-9, LFS-3, OPERATION-11, RESET-8, RESTOREFILE-9, STASHAPPLY-W1, SUBMODULE-7, WINDOWS-5 | li dice lo studio; di certo `reflog_lost_commits__works_when_the_remote_head_dangles`, `sync_pull__stopped_midway_puts_the_changes_in_the_stash_list` |
| 3 | ALTRUI-14, ALTRUI-8, RESET-1, REBASE-9, SETTINGS-3; *bassi*: FORMATS-2, RESET-10, SETTINGS-6 | `changes_discard_all__a_broken_branch_ref_is_refused_and_nothing_changes`, `changes_discard_all__before_the_first_commit_still_works`, `reset_hard__a_repository_without_its_git_folder_is_refused` |
| 4 | STAGELINES-2, STAGELINES-3, STAGELINES-4, STAGELINES-9, ALTRUI-11, ALTRUI-13, STASHSAVE-4, CONFLICT-2, RESTOREFILE-1, STASHAPPLY-5; *bassi*: CHECKOUT-11, CONFIGURAZIONI-8, CONFLICT-8, CONFLICT-W1, EDITOR-4, LFS-9, STAGELINES-10 | li dice lo studio: per ogni caso, il confronto con git |
| 5 | PICKAPPLY-4, CHECKOUT-2, RESET-5, DISCARD-2, DISCARD-4, DISCARD-7, PUSH-1, RESTOREFILE-2, RESTOREFILE-3, RESTOREFILE-4, RESTOREFILE-6, FUZZFILES-1 (il resto), BIGREPO-2, BIGREPO-4, CINQUEB-2, LFS-4, REFS-W1, RESTOREFILE-W2, SOTTOMODULI2-1, WINDOWS-W1; *bassi*: BIGREPO-7, CINQUEB-3, CINQUEB-4, CINQUEB-5, CINQUEB-6, CINQUEB-7, DISCARD-W1, LFS-6, RESET-6, RESTOREFILE-10, SETTINGS-7, SOTTOMODULI2-4, STASHSAVE-6, WORKTREE-8, PICKAPPLY-X1, WINDOWS-4 | `branch_checkout__recurse_refuses_over_submodule_changes`, `patch_apply__no_three_way_over_an_untracked_file`, `sync_background_fetch__keeps_what_exists_only_here` |
| 6 | WORKTREE-2, WORKTREE-3, WORKTREE-4, WORKTREE-5, WORKTREE-6, CHECKOUT-8, OPERATION-7, PICKAPPLY-8, SUBMODULE-1, SUBMODULE-4, REFS-3, REFS-4, BIGREPO-3, DOMANDE-1; *bassi*: DOMANDE-7, DOMANDE-8, REFS-8, SUBMODULE-10, SUBMODULE-9, WORKTREE-7, MERGEPULL-8 | `worktree_remove__names_the_unpushed_commits_of_its_submodules`, `worktree_prune__asks_and_lists_what_it_forgets`, `branch_checkout__says_the_commits_left_on_no_branch`, `worktree_remove__asks_nothing_more_when_nothing_goes` |
| 7 | SETTINGS-1, UIRACE-4, OPERATION-5, OPERATION-6, COMMIT-4, ALTRUI-4, ALTRUI-6, DOMANDE-5; *bassi*: COMMIT-11, COMMIT-13, COMMIT-15, SCIMMIA-4, TESTI-3, SETTINGS-X1, DOMANDE-9 (in roadmap) | `app_quit__the_messages_of_every_tab_are_in_the_history_file`, `operation_continue__a_merge_refused_by_a_hook_keeps_the_typed_message` |
| 8 | CONFLICT-3, CONFLICT-4, CONFLICT-6, CONFLICT-14, STAGELINES-6, DOMANDE-6 (chiuso con la fase 7), GIORNATA-1, LFS-8, SOTTOMODULI2-7; *bassi*: CONFLICT-10, CONFLICT-12, CONFLICT-13, CONFLICT-9, FORMATS-4 | `conflict_merge_tool__resolved_in_a_terminal_keeps_the_unsaved_output`, `changes_stage_all__with_picks_not_saved_stages_nothing` |
| 9 | PICKAPPLY-1, PICKAPPLY-2, UNDO-2, REBASE-3, MERGEPULL-4, STASHAPPLY-4, BIGREPO-1 (per intero: i file ignorati delle cartelle tolte elencati, chiesti e messi nel Cestino), DOMANDE-4, RESET-X1 | `branch_checkout__names_an_ignored_file_before_writing_over_it`, `branch_checkout__asks_nothing_when_the_content_is_the_same`, `bisect_stop__gives_the_ignored_file_back` |
| 10 | UNDO-3, MERGEPULL-5, STAGELINES-8, RESET-2, RESET-4, PICKAPPLY-10, STASHAPPLY-3, CHECKOUT-5, CHECKOUT-7, REFS-5, REBASE-10, DISCARD-3, RESTOREFILE-5, RESTOREFILE-8, FUZZFILES-3, FUZZFILES-6, LFS-2; *bassi*: CHECKOUT-9, FUZZREFS-3, RESET-9, SOTTOMODULI2-5, SUBMODULE-11, SUBMODULE-8, UNDO-11 | `changes_unstage__names_a_version_only_in_the_index`, `changes_unstage__asks_nothing_when_the_file_has_the_lines`, `stash_pop__keeps_the_stash_when_the_index_cannot_come_back` |
| 11 | STATUSREAD-2, STASHSAVE-1, STASHAPPLY-2, REFS-6, FORMATS-1, FORMATS-9; *bassi*: STATUSREAD-3, STATUSREAD-4, UNDO-8 | `repo_refresh__a_part_git_cannot_read_is_named_not_empty`, `graph_show__a_new_repository_is_still_empty_with_no_error` |
| 12 | UIRACE-3, UIRACE-5, UIRACE-6, COMMIT-2, COMMIT-3, COMMIT-6, ALTRUI-7, ALTRUI-12, UNDO-6, FORGEHOOKS-6, PUSH-2, PUSH-3, PUSH-4, CHIUSURA-3, COMMIT-10, CONFIGURAZIONI-2; *bassi*: DISCARD-5, PUSH-11, REFS-9, UIRACE-10 | `commit_amend__e2e_never_rewrites_the_commit_of_a_branch_checked_out_since`, `branch_delete__forced_keeps_a_branch_moved_since_the_question`, `stash_pop__e2e_a_double_click_pops_one_stash` |
| 13 | UIRACE-2 (il *Merge* dal menu di un ramo è chiuso nella 0.35: resta quello dal grafo e trascinando), il resto di I9 della revisione mirata della 0.35 (commit, *Amend*, fixup, *Pull From…*); *bassi*: UIRACE-9 | `merge_into_current__e2e_a_merge_clicked_during_a_checkout_never_goes_into_the_other_branch` e `sync_push_to__e2e_the_branch_the_dialog_names_is_the_only_one_sent` ci sono già: lo stesso per le altre |
| 14 | MERGEPULL-3, MERGEPULL-6, REBASE-7, OPERATION-4, ALTRUI-3, PUSH-9, UNDO-5, STASHAPPLY-6, STASHAPPLY-7, STASHAPPLY-8, SUBMODULE-3, SUBMODULE-6, CONFLICT-5, UIRACE-8, UNDO-9, FORGEHOOKS-3, FORGEHOOKS-5, CONFIGURAZIONI-1, LFS-7, SCIMMIA-3, USCITE-2, CHECKOUT-X1; *bassi*: BIGREPO-6, CANCEL-4, CHECKOUT-10, CHIUSURA-5, COMMIT-8, CONFIGURAZIONI-5, DISCARD-8, DOMANDE-10, DOMANDE-11, FORGEHOOKS-7, FORGEHOOKS-8, FUZZFILES-4, FUZZFILES-5, GIORNATA-3, GIORNATA-4, GIORNATA-5, MERGEPULL-7, OPERATION-8, PICKAPPLY-12, PUSH-10, PUSH-7, REBASE-13, REFS-7, RESET-W2, RESTOREFILE-11, RESTOREFILE-12, RESTOREFILE-13, RESTOREFILE-W1, SCIMMIA-2, SETTINGS-8, STASHSAVE-7, UNDO-10, CONFLICT-X1, CONFLICT-X2, UNDO-V1, STASHAPPLY-9, STASHAPPLY-11 | `merge_into_current__already_merged_says_nothing_to_merge`, `sync_pull__an_autostash_in_conflict_is_said`, `facts__an_unread_repository_never_says_done_or_nothing` |
| 15 | COMMIT-5, REFS-2, SETTINGS-2, SETTINGS-4, REBASE-8, ALTRUI-5, EDITOR-1, COMMIT-W1; *bassi*: EDITOR-7, TESTI-2 | `commit_reword__refused_by_git_opens_again_with_the_text`, `rebase_interactive__a_plan_refused_before_starting_comes_back` |
| 16 | *bassi*: SETTINGS-5 | `compare_read_diffs__e2e_a_diff_git_refuses_is_said_and_can_be_retried`, `repo_reopen_tabs__a_disk_away_keeps_its_tab_and_category` |
| sicurezza | EDITOR-2, PICKAPPLY-5, ALTRUI-10, WINDOWS-1; *bassi*: RESTOREFILE-14, WINDOWS-2 |  |
| riscritture | REBASE-4, REBASE-5, REBASE-6; *bassi*: COMMIT-9, FUZZREFS-2, REBASE-11, REBASE-15 |  |
| codifica dei messaggi | COMMIT-1, COMMIT-7, PICKAPPLY-9, REFS-1; *bassi*: COMMIT-12, COMMIT-14, CONFIGURAZIONI-4, CONFIGURAZIONI-6, CONFIGURAZIONI-7, REBASE-12, REBASE-14 |  |
| isolati | STASHSAVE-5, SUBMODULE-5, STATUSREAD-1; *bassi*: RESTOREFILE-X1, FORMATS-8, PUSH-6, UNDO-7 |  |
