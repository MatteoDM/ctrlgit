# Caccia alle perdite di dati, prima della 0.35

Fatta il 24/12/2026 in sola lettura: nessuna riga di codice, test o scheda è cambiata. Cercava tutti i modi in cui CtrlGit può far perdere lavoro all'utente. Cominciata su `main` a `4ff03e2a`, i
difetti sono confermati su `5afaa25b`, che ha già la protezione dei repository annidati (passo 5b della 0.35); le righe citate sono di quel commit.

**Dopo questo documento** (25/12/2026). È del 24/12/2026 e non è riscritto; per lo stato di oggi fanno fede il
[piano per radici](PIANO_PER_RADICI.md), dove ogni difetto ha la sua fase, e la [roadmap](../ROADMAP.md). La 0.35.0 è uscita
il 25/12/2026 con le correzioni del passo 5c, più V5C-1 e V5C-6; V5C-2, V5C-3, V5C-4, V5C-5 e V5C-7 sono in roadmap (*I
resti del passo 5c*), e le frasi del CHANGELOG che promettevano troppo sono corrette.

## In una pagina

| | Difetti distinti | Fermano |
| :--- | ---: | :--- |
| **Gravi** | 11 | la 0.35: tutti corretti nel suo passo 5c, nato da questa caccia (`docs/ROADMAP.md`), in `main` da `f773da22` |
| **Medi** | 167 | la 1.0 (11 sono già corretti nella 0.35), finché non sono corretti o accettati per iscritto ([criterio 1](PROPOSTA_CRITERI_1_0.md): nessuna perdita di dati nota) |
| **Bassi** | 148 | niente da soli: si correggono con la loro fase; una ventina non ne ha ancora una |

Le segnalazioni erano 376; unite quelle che dicono lo stesso difetto ne restano 326. Ognuna ha avuto una prova che gira e la contro-verifica di un secondo agente, che ha provato a smentirla: una sola è caduta
per intero, una quarantina è scesa di gravità. Nel conto ci sono anche 9 difetti usciti durante le contro-verifiche e controllati a loro volta: sono [a parte](#usciti-durante-le-contro-verifiche).

**Nessun difetto grave è nato nella 0.35**: ci sono tutti già nella 0.34.1. Succedono con le impostazioni di fabbrica. Quattro vogliono
qualcosa in più: BIGREPO-1 lo sparse checkout, WORKTREE-1 i sottomoduli, FORGEHOOKS-1 il programma pre-commit, FUZZFILES-2 un file segnato *Assume Unchanged*.

| Grave | Che cosa si perde | Quanto è probabile | Correzione |
| :--- | :--- | :--- | :---: |
| [DISCARD-1](#i-gravi) | i file ignorati (`.env`) con *Discard all* | media | M |
| SCIMMIA-1 | la risoluzione non salvata, con due clic nel grafo | media, fra chi risolve conflitti | S |
| OPERATION-1 | il lavoro in stage, con *Abort* o *Skip* | medio-bassa | M |
| ALTRUI-3b | il lavoro in stage da prima, dopo un *Revert* di più commit rifiutato | medio-bassa | S |
| CONFLICT-1 | una risoluzione scritta a mano | medio-bassa | S |
| CHECKOUT-3 | commit tolti da un ramo e messi su un altro | medio-bassa | S |
| FUZZFILES-2 | le modifiche ai file *Assume Unchanged*, con un merge rifiutato | medio-bassa | S-M |
| FORGEHOOKS-1 | le modifiche non in stage, con *Cancel* durante pre-commit | medio-bassa | S-M |
| BIGREPO-1 | i file ignorati, i cloni e i worktree fuori dallo sparse checkout | bassa | M; nella 0.35 ridotta, S |
| UNDO-1 | le modifiche di una cartella con il nome del ramo cancellato | bassa | S |
| WORKTREE-1 | i commit non inviati nei sottomoduli di un worktree | bassa | M; nella 0.35 ridotta, S |

**Nella 0.35, passo 5c**, oltre ai gravi, sono corretti dei medi: CHECKOUT-4, UNDO-4, UIRACE-1, STAGELINES-1, ALTRUI-1, ALTRUI-9, CINQUEB-1, PICKAPPLY-6, PICKAPPLY-7, TESTI-1 e, di FUZZFILES-1, la parte di checkout, *Undo* e
*Redo* (il resto va alla fase 5). Di BIGREPO-1 e WORKTREE-1 c'è la forma ridotta. Le schede qui sotto descrivono il codice **prima** di quelle correzioni.

**Rifatte le prove su `main` corretto** (`3d3a6d58`, Linux): le undici perdite gravi non ci sono più per la strada della loro scheda, e nessuna correzione porta perdite nuove. Cercando altre strade restano sette difetti, quattro medi e tre bassi:
sono in [Dopo le correzioni](#dopo-le-correzioni). Il CHANGELOG della 0.35 promette più del vero per V5C-1, V5C-2 e V5C-6.

**Medi e bassi per fase** del [piano per radici](PIANO_PER_RADICI.md) (senza i 9 usciti durante le contro-verifiche). I medi delle fasi 1–5 sono quelli della 0.36:

- **Medi**: 0.35, passo 5c (11), fase 1 (15), fase 2 (15), fase 3 (4), fase 4 (8), fase 5 (15), fase 6 (12), fase 7 (4), fase 8 (8), fase 9 (7), fase 10 (14), fase 11 (3), fase 12 (13), fase 13 (1), fase 14 (16), fase 15 (7), sicurezza (3), riscritture (3), codifica dei messaggi (4), isolati (2).
- **Bassi**: fase 1 (3), fase 2 (12), fase 3 (4), fase 4 (8), fase 5 (18), fase 6 (6), fase 7 (6), fase 8 (5), fase 10 (8), fase 11 (4), fase 12 (6), fase 13 (1), fase 14 (36), fase 15 (2), fase 16 (1), sicurezza (2), riscritture (4), codifica dei messaggi (7), isolati (1), senza fase (7).

**Che cosa insegna**
- **Le forme che tornano fra i gravi**: l'uscita offerta dopo un rifiuto distrugge ciò che il rifiuto aveva salvato (OPERATION-1, ALTRUI-3b); un comando git su tutto l'albero dopo che le regole sono cambiate (DISCARD-1,
  BIGREPO-1); una frase rassicurante che non viene dai fatti (WORKTREE-1, OPERATION-1). Sono le radici del [piano per radici](PIANO_PER_RADICI.md).
- **Leggere non basta**: SCIMMIA-1, il più comune con DISCARD-1, l'ha trovato un generatore di clic a caso, mentre le letture ne avevano visto solo due vie rare. ALTRUI-3b l'ha ritrovato da solo un generatore di sequenze.
- **Ciò che regge nei casi comuni**: la lettura dello stato, il Cestino, l'*Undo* dei commit, gli stash, le impostazioni con più finestre aperte. Le eccezioni sono stati meno comuni, ma ci sono: STATUSREAD-2 per lo stato,
  DISCARD-2 e DISCARD-3 per il Cestino, UNDO-6 per l'*Undo*, STASHAPPLY-3 e STASHSAVE-5 per gli stash.

**Da sapere prima di decidere**
- La gravità misura che cosa si perde e quanto è facile arrivarci. *Grave*: perso per sempre, o detto il falso, in un percorso normale. *Medio*: stato o impostazione insoliti, oppure recuperabile ma non detto. *Basso*: molto
  raro, o come git e di poco conto.
- **Medio non vuol dire recuperabile**: in circa sessanta medi su 167 ciò che si perde non torna; sono medi perché chiedono uno stato o un'impostazione insoliti.
- **I medi da cui partire**: OPERATION-3 (*Skip* a una fermata *Edit* butta le modifiche e tiene il commit; è quasi grave, ma *Skip* lì è un gesto insolito e la domanda avverte in parte); CANCEL-1 e MERGEPULL-2 (su Windows basta un
  documento modificato lasciato aperto e la risposta *Skip*: il lavoro si ritrova con *Find dropped stashes*, ma nessuno lo dice); WORKTREE-3 (un `.env` perso togliendo un worktree); LFS-1 (se la pulizia automatica di LFS è accesa).
- **La fase 9** (PICKAPPLY-1, UNDO-2, MERGEPULL-4 e gli altri) è la classe dei file ignorati. Matteo ha deciso il 24/12/2026: si chiede, con i nomi, e si mette nel Cestino.
- **Mai provato**: macOS; servizi veri (`gh`, server LFS, ssh); il Cestino vero di Windows se non in un caso. I vuoti sono scritti nella [matrice](#la-matrice).

**Come leggere le schede.** La *fase* è quella del [piano per radici](PIANO_PER_RADICI.md); il segno ¹ vuol dire che il piano non la elencava e la propone questa caccia. S è meno di mezza giornata, M uno o due giorni, L di più.
Le prove stanno sul nodo Linux in `~/.cache/ctrlgit-review/caccia-0350/`, con un `LEGGIMI.md` che dice come rilanciarle; `prove/…` è da lì. I percorsi del codice sono sotto `crates/ctrlgit-core/src/`, o
`crates/ctrlgit-ui/src/` quando cominciano con `ui/`. Di quelli di [sicurezza](#fuori-dalle-fasi-sicurezza) ancora aperti c'è solo il numero.

## Dopo le correzioni

Le prove della caccia rifatte sul codice corretto, cercando per ogni difetto anche altre strade per la stessa perdita (`prove/v5c/VERIFICA.md` e `VERIFICA2.md`). Su Windows non sono state rifatte.

| Resto | Che cosa resta aperto | Resto di | Gravità | Correzione |
| :--- | :--- | :--- | :--- | :--- |
| **V5C-1** | Cherry-pick cominciato in un bisect e risolto, poi *Stop Bisect* e *Abort*: il ramo torna al commit in prova e perde quelli in cima. Restano nel *Reflog*, ma nessuno lo dice e *Undo* rifiuta. | PICKAPPLY-6, CHECKOUT-3 | medio | rifiutare *Good*, *Bad*, *Skip* e *Stop Bisect* a operazione ferma, provata (S) |
| **V5C-2** | *Remove Worktree* con *--force* cancella per sempre un commit del sottomodulo che un ramo del progetto registra, se il sottomodulo si è poi spostato (*Update all*). | WORKTREE-1 | medio | contare anche i commit che i rami del progetto registrano (M) |
| **V5C-3** | *Rebase* resta acceso durante un merge risolto: con `rebase.autoStash` attivo chiude il merge senza dirlo. I file tornano. | CHECKOUT-4 | basso | rifiutare e spegnere la voce a operazione ferma (S) |
| **V5C-4** | *Cancel* con un hook definito nella configurazione di git, o più lento di dieci secondi: le modifiche restano fuori dai file. La barra nomina la patch che le contiene. | FORGEHOOKS-1 | basso | riconoscere anche gli hook in configurazione (S) |
| **V5C-5** | *Abort merge* resta spento se un filtro di git fallisce su un file toccato, anche quando git ci riuscirebbe. Niente si perde: si esce dal terminale. Nuovo, prima funzionava. | OPERATION-1 (portato dalla correzione) | basso | dire che la lettura è fallita e lasciare la scelta (S) |
| **V5C-6** | In uno sparse checkout, il doppio clic su un ramo remoto con quello locale indietro scrive sopra un file non aggiunto, senza stash né avviso: perso per sempre. | FUZZFILES-1 | medio | lo stesso controllo del checkout prima del fast-forward, provata (S) |
| **V5C-7** | `Esc` mentre si scrive nel filtro dei rami o nel messaggio del merge chiude lo strumento di merge e butta le scelte non salvate. Di fabbrica quei campi sono nascosti. | TESTI-1 | medio | in un campo, `Esc` lascia solo il campo (S) |

## I gravi

### DISCARD-1 — *Discard all* cancella per sempre i file ignorati quando scarta anche il `.gitignore` che li ignora

- **Si perde**: `.env`, database locali, `node_modules/`, repository *bare* in cartelle ignorate. Non sono su disco, né nel Cestino, né in un oggetto git.
- **Passi**: menu di `.env` → *Add to .gitignore*, senza committare; più tardi *Discard all changes…*, oppure *Discard all* con un file nuovo in lista. Succede anche con una cartella nuova che
  ha il suo `.gitignore`: lì la domanda dice perfino *Ignored file 'tool/.env' stays*.
- **Quanto è probabile**: media. Serve un `.gitignore` nuovo o cambiato e non committato, cioè un progetto appena iniziato. Lo scarto di righe singole non lo fa.
- **Dove**: `ops/working_tree_guard.rs:4034`, `ops/index.rs:1242`: `git clean -fd` su tutto, dopo che il Cestino e il checkout hanno già tolto le regole.
- **git**: `git clean -fd` da solo tiene il file; `reset --hard` seguito da `clean -fd` lo cancella. **0.34.1**: sì. **Recupero**: nessuno. Riprodotto anche su Windows.
- **Correzione (M)**: dopo il Cestino nessun `clean` su tutto, solo sulle cartelle rimaste vuote; a Cestino spento, `clean` riceve solo i percorsi letti dal piano.
- **Prova**: `prove/discard/ui_e2e_caccia_discard.rs`, `prove/discard/core_caccia_discard.rs` (test `d1`).

### SCIMMIA-1 — Un clic su *Graph* fa sparire lo strumento di merge, e un clic su un commit butta la risoluzione

- **Si perde**: le scelte e il testo dell'*Output* non salvati del file aperto. Il file su disco resta in conflitto.
- **Passi**: merge fermo, un conflitto risolto nello strumento; clic sulla scheda *Graph*, o *View → Graph*: lo strumento sparisce senza una parola; clic su un commit, o freccia giù: perso. Lo strumento
  sparisce anche dopo una conferma che non c'entra, come *Delete Tag* o *Drop Stash*. Fra i due clic le scelte sono ancora in memoria, ma nessuna delle strade provate le riporta.
- **Quanto è probabile**: media fra chi risolve conflitti. È un gesto comune, con le impostazioni di fabbrica. Un file alla volta.
- **Dove**: `ui/app/top_bar.rs:840`, `ui/app.rs:3339`, `:5748` e `:5297`. La 0.34 aveva corretto solo una parte di questo difetto: la scheda del conflitto, la guida e il CHANGELOG 0.34 promettono che un clic su un commit non butta le scelte.
- **git**: non si applica. **0.34.1**: sì, provato. **Recupero**: nessuno.
- **Correzione (S)**: il controllo che già protegge le scelte va messo anche sulla scheda *Graph* e nei tre gesti di scelta del grafo; dopo una conferma non toccare il file aperto; l'avviso rimetta a schermo lo strumento. Una parte è provata in una
  copia (`prove/scimmia/verifica/fix.patch`): 229 test sui conflitti passati, suite completa non eseguita.
- **Prova**: `prove/scimmia/verifica/`, test `caccia_vg11`.

### OPERATION-1 — *Abort* e *Skip* cancellano il lavoro messo in stage durante la fermata, senza nominarlo

- **Si perde**: ogni modifica in stage, anche estranea al conflitto, e i file nuovi in stage, tolti dal disco. Con un revert o una patch, anche il lavoro cominciato prima dell'operazione.
- **Passi**: una modifica in corso a `mine.txt`; *Revert* di un commit che si ferma su un conflitto in un altro file; *Stage all* nel pannello; *Abort Revert* e conferma, oppure *Skip commit*. Uguale con un merge.
- **Che cosa dice CtrlGit**: solo che si perdono i progressi sui conflitti; il pulsante promette *Stop and return to the state before it started*. È falso: prima dell'operazione la modifica c'era.
- **Quanto è probabile**: medio-bassa: serve mettere in stage durante la fermata e poi annullare. Nessuna impostazione particolare.
- **Dove**: `ops/operation.rs:1281` e `:1486`; domande in `ui/app/prompt_modal.rs:3059` e `:3957`.
- **git**: uguale, ma la sua guida avverte. **0.34.1**: sì. **Recupero**: nessuno; solo nel merge, *Find dropped stashes* trova le modifiche di prima, e l'app non lo dice.
- **Correzione (M)**: prima di *Abort* e *Skip* leggere che cosa andrà perso oltre ai file in conflitto, nominarlo e mandarlo nel Cestino. Ripiego **S**: dirlo soltanto.
- **Prova**: `prove/operation/`, test `vg6_op1_` e `op1`.

### ALTRUI-3b (anche FUZZREFS-1, USCITE-1) — *Revert* di più commit rifiutato: *Abort* o *Skip* cancella il lavoro che era già in stage

- **Si perde**: tutto ciò che era in stage prima. Le modifiche tornano a `HEAD`, i file nuovi spariscono dal disco. Il revert non aveva fatto niente.
- **Passi**: *Stage all*; due commit scelti nel grafo → *Revert 2 commit(s)*: rifiutato, ma resta *Revert in progress*; *Abort*, che è l'uscita naturale. Stessa perdita da *Integrate and Replace*, con due o più commit di un collega.
- **Quanto è probabile**: medio-bassa dal *Revert*, bassa da *Integrate and Replace*. Con un commit solo non succede.
- **Dove**: `ops/replay.rs:420` (il punto comune), `ops/operation.rs:1286` e `:1507`.
- **git**: `--abort` e `--skip` uguali; `--quit` tiene il lavoro. **0.34.1**: sì. **Recupero**: nessuno; *Undo* dice *Undid the reset* e non riporta niente.
- **Correzione (S)**: rifiutare prima di lanciare git se c'è qualcosa in stage. Va messa nel punto comune, altrimenti *Integrate and Replace* resta scoperto.
- **Prova**: `prove/altrui-a/`, test `a3c_`, `a3d_`, `v3b_`; `prove/uscite/`, test `us8_`. Un generatore di sequenze a caso l'ha ritrovato da solo.

### CONFLICT-1 — Una risoluzione scritta a mano con un marcatore dimenticato è sostituita dal lato A

- **Si perde**: ciò che si è scritto nel file in conflitto e ciò che git aveva unito dall'altro ramo.
- **Passi**: si risolve il file in un altro editor e resta una riga come `>>>>>>> ramo`; si apre il file nello strumento di merge, che mostra il lato A intero, *1 of 1 resolved* e *Save and mark resolved* acceso; *Save*.
  Con l'app già aperta ci si arriva anche rispondendo *Reload from Disk*.
- **Quanto è probabile**: medio-bassa: un marcatore dimenticato è comune, ma bisogna salvare senza guardare l'*Output*.
- **Dove**: `ui/inspector/conflict_merge/state.rs:43-62`, `conflict_text.rs:72`.
- **git**: non tocca il file. **0.34.1**: sì. **Recupero**: nessuno.
- **Correzione (S)**: se il file su disco non è il lato A, l'*Output* parte dal testo su disco, con *Save* spento finché resta un marcatore.
- **Prova**: `prove/conflict/caccia_conflict_e2e.rs`, test `e01`.

### CHECKOUT-3 — Un doppio clic su un altro ramo con un rebase fermo, poi *Continue*: commit tolti da un ramo e scritti sull'altro

- **Si perde**: i commit già riapplicati escono dal ramo in rebase; quelli rimasti finiscono sull'altro ramo, spesso `main`. La barra dice *Continue rebase completed*.
- **Passi**: rebase fermo a *Edit* o su un conflitto risolto; doppio clic su `main`, o *Check Out Branch* dal menu; *Continue Rebase…*. Uguale con un cherry-pick di più commit.
- **Quanto è probabile**: medio-bassa. *Abort*, invece, rimette tutto.
- **Dove**: `ops/branch.rs:103`, `ui/app.rs:5338`. La palette e il menu del trascinamento lo rifiutano già.
- **git**: `git checkout` uguale e muto, `git switch` rifiuta. **0.34.1**: sì. **Recupero**: a mano dal *Reflog*, non detto; *Undo* rifiuta.
- **Correzione (S)**: rifiutare il checkout a operazione in corso, come fa già *Reset Local to Here*. Chiude anche CHECKOUT-4.
- **Prova**: `prove/checkout/verifica/`, test `vg5_a` e `b3`.

### FUZZFILES-2 — Un merge che git rifiuta riscrive i file *Assume Unchanged*, e il messaggio nomina solo un altro file

- **Si perde**: le modifiche a un file segnato *Assume Unchanged*, di solito la configurazione locale. In casi rari anche i file di una cartella messa al posto di un file tracciato e, in uno sparse checkout, le modifiche
  fuori dalle cartelle scelte: queste ultime le ritrova *Find dropped stashes*, non detto.
- **Passi**: `conf.toml` modificato e segnato *Local Ignore → Assume Unchanged*; più tardi, con qualcosa in stage o con un file modificato che il ramo cambia, *Merge 'other' into 'main'* su un ramo divergente. Con *Pull* solo se *Pull with autostash* è spento: di fabbrica è acceso.
- **Quanto è probabile**: medio-bassa: il rifiuto è comune, e chi usa *Assume Unchanged* ha quasi sempre una modifica lì.
- **Dove**: `ops/replay.rs:11`, `ops/remote.rs:412`.
- **git**: uguale dalla 2.39.5 alla 2.56.1, non nella 2.35.8. **0.34.1**: sì. **Recupero**: nessuno per *Assume Unchanged*, né per la cartella al posto di un file.
- **Correzione (S-M)**: prima di un merge vero con l'albero modificato, la domanda che c'è già per lo stash dell'albero, col Cestino.
- **Prova**: `prove/fuzzfiles/`, test `f2_` e `vg9_merge`.

### BIGREPO-1 — *Sparse Checkout* cancella i file ignorati, i cloni e i worktree nelle cartelle escluse

- **Si perde**: in ogni cartella esclusa senza modifiche né file non tracciati, tutto ciò che è ignorato: `.env`, un clone con commit mai pubblicati, un worktree collegato con lavoro non committato. Non va nel Cestino.
- **Passi**: *Repository → Sparse Checkout…*, spuntare una cartella, *Turn On with These Folders*. Oppure, già sparse, cambiare le spunte e *Apply*.
- **Quanto è probabile**: bassa fra tutti, quasi certa per chi lo accende su una copia in cui ha già lavorato.
- **Dove**: `ops/sparse.rs:198`, `ui/app/large_repo.rs:263`, testo in `ui/modals/sparse_checkout.rs:261`. La scheda dice *Danger: None*.
- **git**: uguale e muto, ma il suo manuale lo dice. **0.34.1**: sì. **Recupero**: nessuno.
- **Correzione (M)**: elencare, chiedere, mandare nel Cestino. Nella 0.35 la forma ridotta decisa da Matteo: dirlo nella finestra, e rifiutare se una cartella esclusa contiene un repository o un worktree.
- **Prova**: `prove/bigrepo/`, test `sparse_deletes`; git: `prove/bigrepo/vg10_git.sh`.

### FORGEHOOKS-1 (anche ALTRUI-15) — *Cancel* di un commit mentre gira pre-commit toglie dai file le modifiche non in stage

- **Si perde**: ogni modifica non in stage dei file tracciati. In CtrlGit non resta da nessuna parte, e *Undo* toglie anche il commit precedente.
- **Passi**: una parte in stage e il resto no; *Commit*; controlli lenti; *Cancel*. Succede sempre. Provato dai pulsanti con pre-commit 4.7.0 vero; con lint-staged resta uno stash visibile.
- **Quanto è probabile**: medio-bassa fra tutti, media per chi usa pre-commit.
- **Dove**: `git/exec.rs:845` (il segnale mandato all'hook) e `:1704` (la sua uscita, buttata).
- **git**: `Ctrl+C` nel terminale rimette tutto. **0.34.1**: sì. **Recupero**: solo fuori da CtrlGit, con `git apply` su una patch in `~/.cache/pre-commit/` che nessuno nomina. Per questo è il meno pesante dei gravi.
- **Correzione (S-M)**: su Linux e macOS lo stesso segnale di `Ctrl+C`, con più attesa; ovunque, mostrare ciò che l'hook ha scritto dopo un *Cancel*.
- **Prova**: `prove/forgehooks/`, test `vg8_1_cancel`; `vg8-git.sh`. Riprodotto anche su Windows con un hook finto.

### UNDO-1 (anche CHECKOUT-1) — *Undo* di un checkout butta le modifiche della cartella che ha il nome del ramo cancellato

- **Si perde**: le modifiche non in stage sotto quella cartella. La barra dice *Undid branch checkout*, ma il ramo non è cambiato.
- **Passi**: sul ramo `docs`, passare a `main`; cancellare o rinominare `docs`; modificare `docs/guide.md`; *Undo*. Anche con *Redo*, e con un doppio clic su un ramo appena cancellato da un terminale.
- **Quanto è probabile**: bassa: un ramo con il nome di una cartella o di un file in cima al repository, e nessun `origin/docs` rimasto.
- **Dove**: `ops/undo.rs:72`, `ops/branch.rs:135`: `git checkout docs` senza `--`, che git legge come un percorso.
- **git**: `git switch docs` e `git checkout docs --` rifiutano. **0.34.1**: sì. **Recupero**: nessuno. Riprodotto anche su Windows.
- **Correzione (S)**: `--` in fondo ai `git checkout <nome>`, e prima il controllo che il ramo esista.
- **Prova**: `prove/undo/`, test `caccia_u6_`, `caccia_undo_ctrl`; git: `prove/undo/verifica-git.sh`.

### WORKTREE-1 — *Remove Worktree* con *--force* cancella i commit fatti nei sottomoduli di quel worktree

- **Si perde**: commit, rami e stash non inviati dei sottomoduli. Il ramo del progetto resta e registra un commit che nessuno ha più.
- **Passi**: *Add Worktree* con i sottomoduli (acceso di fabbrica); un commit nel sottomodulo, registrato e non inviato; *Remove This Worktree…*: git rifiuta; si riapre e si spunta *--force*, che parla solo di file non committati o non tracciati.
- **Quanto è probabile**: bassa fra tutti; reale per chi usa insieme worktree e sottomoduli, perché lì *--force* serve ogni volta.
- **Dove**: `ui/app/submodules.rs:727` e `:2175`, `ops/worktree.rs:251` e `:331`.
- **git**: uguale e muto; la frase rassicurante è di CtrlGit. **0.34.1**: sì. **Recupero**: nessuno.
- **Correzione (M)**: leggere e nominare i commit prima. Nella 0.35 la forma ridotta decisa da Matteo: rifiutare e nominarli.
- **Prova**: `prove/worktree/`, test `perde_i_commit_dei` e `vg2_worktree_with_a_submodule`.

## I medi

### Nella 0.35, passo 5c

**ALTRUI-1** **— *Open in …* butta le scelte non salvate su un conflitto se lo strumento si chiude senza salvare** · fase 0.35, passo 5c · S
- **Si perde**: i lati scelti e il testo scritto nell'Output di quel file, minuti di lavoro. I due lati di partenza restano. Nessun recupero: `Ctrl+Z` non li ridà, il Cestino è vuoto.
- **Passi**: scegliere un lato, scrivere nell'Output, *Open in …*, chiudere lo strumento senza salvare: nessuna domanda · **probabilità** media, per chi usa uno strumento esterno
- **git**: non si applica, non ha scelte in sospeso · **0.34.1**: sì · **Dove**: `ui/app/graph_tab.rs:617`, `ui/app/conflicts.rs:1267`
- **Correzione**: file invariato, tenere le scelte; file cambiato, chiedere · **Prova**: `prove/altrui-a/caccia_altrui_a.rs`, test `a1_open_in_the_tool_closed_without_saving_drops_picks_and_typed_text`

**ALTRUI-9** **— Un repository preparato da altri può far perdere il contenuto di un file, anche fuori dalla sua cartella** · fase 0.35, passo 5c · S
- **Si perde**: il contenuto del file colpito. Nessuna domanda, niente Cestino, il messaggio non fa capire il danno: nessun recupero.
- **Passi**: non descritti qui, perché il repository è pubblico; sono nelle prove · **probabilità** bassa: per caso non succede, serve qualcuno che lo prepari
- **git**: confronto solo nelle prove · **0.34.1**: sì · **Dove**: indicato solo nelle prove
- **Correzione**: piccola, scritta in `prove/altrui-b/RAPPORTO.md` · **Prova**: `prove/altrui-b/e2e_caccia_altrui_b.rs`, il test di ALTRUI-9

**CHECKOUT-4** **— Cambiare ramo, o crearne uno, durante un merge già risolto annulla il merge senza dirlo** · fase 0.35, passo 5c · S
- **Si perde**: il merge in corso e il suo messaggio: il commit dopo non è un merge e l'altro ramo risulta non unito. File e risoluzioni restano in stage. Recupero: rifare il merge a mano, *Undo* non lo riporta.
- **Passi**: merge con i conflitti risolti, poi doppio clic su un altro ramo, oppure *Branch* e *Create & Check Out* · **probabilità** medio-bassa: serve un merge risolto e non ancora concluso
- **git**: `git checkout` uguale e muto, `git switch` rifiuta · **0.34.1**: sì · **Dove**: `ui/app.rs:5338`, `ops/branch.rs:103` e `:441`
- **Correzione**: a operazione in corso, rifiutare di passare a un altro ramo, anche nuovo · **Prova**: `prove/checkout/e2e_caccia_checkout.rs`, test `caccia_u8_the_branch_button_during_a_merge`

**CINQUEB-1** **— *Pull* con autostash cancella la cartella di un sottomodulo che ha il suo commit in stage** · fase 0.35, passo 5c · S-M
- **Si perde**: il lavoro non committato nel sottomodulo; di un repository incorporato anche la storia. Nessun recupero: Cestino vuoto, *Undo* rifiuta. Restano i commit di un sottomodulo vero
- **Passi**: sottomodulo su un commit nuovo e un altro file modificato; *Stage all*, *Pull* · **probabilità** bassa: nei commit in arrivo il sottomodulo deve essere diventato un file o un link
- **git**: uguale · **0.34.1**: sì, e anche senza niente in stage · **Dove**: `over_repositories.rs:283` e `:1022`
- **Correzione**: con l'autostash, controllare il sottomodulo registrato in `HEAD` e non solo quello in stage · **Prova**: `prove/cinqueb/caccia_cinqueb_e2e.rs`, test `e2e_cinqueb_pull_with_a_staged_submodule_commit`

**FUZZFILES-1** **— In uno sparse checkout, cambiare ramo o *Undo* scrive sopra un file non tracciato e dice riuscito** · fase 0.35, passo 5c · M
- **Si perde**: tutto il file non tracciato, se il commit d'arrivo ne ha uno con lo stesso nome; con *Undo* di un *Mixed Reset*, ciò che si è scritto dopo il reset. Nessun recupero: né stash, né Cestino, né git.
- **Passi**: *Sparse Checkout…* acceso, file nuovo, doppio clic su un ramo che ha quel file (anche merge, pull, rebase, cherry-pick) · **probabilità** bassa: sparse spento di fabbrica e stesso nome
- **git**: uguale, dalla 2.35.8 alla 2.56.1; in un checkout normale invece rifiuta · **0.34.1**: sì · **Dove**: `ops/branch.rs:484`, `ops/undo.rs:83`
- **Correzione**: con lo sparse acceso, cercare prima questi file e rifiutare · **Prova**: `prove/fuzzfiles/e2e_caccia_fuzzfiles.rs`, test `caccia_ff1_double_click_on_a_branch_in_a_sparse_checkout`

**PICKAPPLY-6** **— Un bisect avviato con un cherry-pick o un rebase fermo, poi *Continue*: commit spariti dal ramo** · fase 0.35, passo 5c · S
- **Si perde**: i commit in cima al ramo, mentre la barra dice *Cherry-picked 2 commits onto main.* Restano solo nel reflog di `main`, non detto: *Undo* rifiuta e *Find Lost Commits* non li mostra.
- **Passi**: cherry-pick fermo su un conflitto, menu del grafo *Git Bisect*, *Start Bisect: It Worked Here*, *Continue* · **probabilità** bassa: serve un bisect a metà di un cherry-pick
- **git**: uguale con un rebase fermo; con un vero cherry-pick rifiuta di continuare · **0.34.1**: sì · **Dove**: `ui/graph/canvas.rs:3825`, `ops/operation.rs:538`
- **Correzione**: spegnere il bisect a operazione in corso, come fa già la palette · **Prova**: `prove/pickapply/caccia_pickapply_e2e.rs`, test `e2e_pk_continue_a_cherry_pick_while_a_bisect_runs`

**PICKAPPLY-7** **— Un bisect avviato durante un merge già risolto chiude il merge senza dirlo** · fase 0.35, passo 5c · S
- **Si perde**: il merge in corso e il suo messaggio: il commit dopo non è un merge e l'altro ramo risulta non unito. Le modifiche restano in stage. Recupero: rifare il merge, non detto.
- **Passi**: merge risolto, menu del grafo *Git Bisect*, avvio, *Stop Bisect*: la barra dice solo *Bisect finished* · **probabilità** bassa: serve un bisect prima di concludere il merge
- **git**: uguale · **0.34.1**: sì · **Dove**: `ui/graph/canvas.rs:3825`, `bisect.rs:84` (in `ctrlgit-core`)
- **Correzione**: la stessa di PICKAPPLY-6 · **Prova**: `prove/pickapply/caccia_pickapply_e2e.rs`, test `e2e_pk_a_bisect_started_in_a_merge_does_not_end_it`

**STAGELINES-1** **— In un file non UTF-8, *Stage Hunk* e *Discard Hunk* scrivono `�` al posto delle lettere accentate** · fase 0.35, passo 5c · S
- **Si perde**: le lettere accentate, nel commit (stage) o nel file (scarto), senza avviso; il commit rovinato si può pubblicare. Recupero, non detto: file su disco dopo lo stage, stage o ultimo commit dopo lo scarto.
- **Passi**: diff di un file Latin-1 o Windows-1252, *Stage Hunk*, *Discard Hunk* o *Unstage Hunk* · **probabilità** non stimata: serve un file non UTF-8 e una riga accentata fra righe senza accenti
- **git**: diverso, `git add -p` conserva i byte · **0.34.1**: sì · **Dove**: `ui/app/graph_tab.rs:1118`, `ops/patch.rs:214`
- **Correzione**: spegnere righe e hunk nei file non UTF-8, con la frase che c'è già · **Prova**: `prove/stagelines/e2e_caccia_stagelines.rs`, test `e2e_caccia_latin1_stage_hunk`

**TESTI-1** **— `Esc` nella scheda *Reflog* butta la risoluzione non salvata del merge tool, che non è a schermo** · fase 0.35, passo 5c · S
- **Si perde**: le scelte e il testo dell'Output non salvati del file aperto. Nessun recupero: non sono sul disco, nel Cestino o in git. La barra dice solo *Repository refreshed*.
- **Passi**: risolvere nel merge tool, clic su *Reflog*, `Esc`; oppure `Esc` mentre si scrive in un campo accanto allo strumento, come il messaggio del merge · **probabilità** bassa-media: serve un `Esc` durante un conflitto
- **git**: non si applica · **0.34.1**: sì · **Dove**: `ui/app/shortcuts.rs:667`
- **Correzione**: nel *Reflog* `Esc` non tocca lo strumento (provata); in un campo lascia solo il campo (non provata) · **Prova**: `prove/testi/verifica/caccia_testi_v.rs`, `caccia_testi__v_escape` (stampa l'esito, non fallisce)

**UIRACE-1** **— Commit con *Push* spuntato e subito cambio di ramo: è pubblicato l'altro ramo, non il commit fatto** · fase 0.35, passo 5c · S
- **Si perde**: niente in locale. Vanno sul remoto i commit non pubblicati di un altro ramo, anche privato; il commit fatto resta qui e la barra dice *Push completed*. Dal remoto si toglie solo con un push forzato. Dietro un fetch in corso il push può sparire quasi senza messaggio.
- **Passi**: *Push* spuntato, commit, doppio clic su un altro ramo prima che il commit finisca · **probabilità** bassa: *Push* è spento di fabbrica e il commit deve essere lento (hook, firma, fetch in corso)
- **git**: diverso, `git commit && git push` invia il ramo del commit · **0.34.1**: sì (letto nel codice) · **Dove**: `ui/app.rs:4999`
- **Correzione**: ricordare il ramo del commit e non inviarne mai un altro · **Prova**: `prove/uirace/caccia_uirace.rs`, test `caccia_uirace__commit_and_push_then_a_checkout`

**UNDO-4** **— *Undo* dopo aver cancellato un ramo lo ricrea dal remoto, senza i commit solo locali, e dice fatto** · fase 0.35, passo 5c · S
- **Si perde**: la vista dei commit solo locali: il ramo sembra tornato ma non li ha. Restano nel reflog di `HEAD`, non detto; il comando di recupero dato alla cancellazione non va più, perché il ramo esiste già.
- **Passi**: doppio clic su `main`, *Delete Branch…* di `feat`, *Force Delete (-D)*, `Ctrl+Z`: *Undid branch checkout* · **probabilità** bassa: serve un ramo cancellato con commit mai inviati e una copia remota
- **git**: `git checkout feat` uguale, con `--no-guess` rifiuta · **0.34.1**: sì · **Dove**: `ops/undo.rs:72`
- **Correzione**: rifiutare se il ramo locale non c'è più · **Prova**: `prove/undo/caccia_undo.rs`, test `undo_checkout__of_a_deleted_branch_does_not_take_a_tag_or_a_remote_branch_for_it`

### Fase 1: operazione in corso

**CANCEL-3** **— *Cancel* di un cambio di ramo con autostash: la frase su dove sono le modifiche è falsa** · fase 1 · S
- **Si perde**: niente, è tutto nello stash *CtrlGit autostash before checking out …*. Ma la barra dice che le modifiche sono anche nei file, e non è vero; oppure dà un errore che non nomina lo stash.
- **Passi**: modifiche in corso, doppio clic su un altro ramo, *Cancel* durante lo stash; o CtrlGit ucciso lì: alla riapertura non dice nulla · **probabilità** non stimata: momento stretto
- **git**: non ha questo autostash nel cambio di ramo · **0.34.1**: sì · **Dove**: `ui/app/action_check.rs:297`, `ops/branch.rs:502`
- **Correzione**: togliere *and in the files* e nominare lo stash (vedi CHECKOUT-6) · **Prova**: `prove/cancel/e2e_caccia_cancel.rs`, test `e2e_cc_a_checkout_cancelled_while_its_stash_is_made_says_where_the_changes_are`

**CHECKOUT-6** **— Cambio di ramo con un file in uso: dice che le modifiche sono anche nei file, ma non è vero** · fase 1 · S
- **Si perde**: niente subito: solo il file in uso ha ancora le modifiche, le altre e i file nuovi sono solo nello stash. Chi crede alla frase e lo toglie li perde. Recupero: riapplicare lo stash, che è nominato.
- **Passi**: file aperto in un altro programma, cambio di ramo, *File in Use*, *Skip* (con *Retry* va bene). LFS senza rete: vedi CHECKOUT-X1 · **probabilità** medio-bassa: file aperti su Windows
- **git**: si ferma allo stesso modo, ma non promette niente · **0.34.1**: sì · **Dove**: `ops/partial.rs:492`, `ops/branch.rs:148`
- **Correzione**: dire che sono nello stash e che nei file può restarne una parte (stessa frase in STASHSAVE-2 e CANCEL-3) · **Prova**: `prove/checkout/caccia_checkout.rs`, test `c4_both_in_the_stash_and_in_the_files`

**DOMANDE-2** (anche USCITE-3) **— *Discard all and end the revert* non chiude un revert di più commit; *Abort* cancella poi lavoro nuovo** · fase 1¹ · S
- **Si perde**: il lavoro messo in stage dopo, a revert creduto finito: *Abort Revert* lo cancella senza nominarlo. Recupero: solo oggetti interni di git, con `git fsck`, non detto; *Undo* rifiuta.
- **Passi**: revert di due commit, conflitto, *Discard all and end the revert*, file nuovo in stage, *Abort Revert* · **probabilità** medio-bassa: il pannello del revert resta visibile
- **git**: `git reset --hard` uguale, ma non promette di chiudere il revert · **0.34.1**: sì · **Dove**: `ui/app/prompt_modal.rs:1733`, `ops/index.rs:1311`
- **Correzione**: dopo lo scarto chiudere davvero il revert o il cherry-pick con `--quit` · **Prova**: `prove/domande/ui_caccia_domande.rs`, test `caccia_domande__discard_all_and_end_the_revert`

**DOMANDE-3** **— *Discard All* a un rebase fermo, poi *Continue Rebase*: quel commit sparisce dal ramo senza avviso** · fase 1¹ · M
- **Si perde**: il commit su cui il rebase era fermo, con anche i file che non erano in conflitto; la barra dice *Continue rebase completed*. Recupero: reflog del ramo, non detto. Se il commit della fermata aggiunge solo file nuovi, basta un *Mixed Reset* e *Continue* per toglierlo dal ramo.
- **Passi**: rebase fermo su un conflitto, *Discard All* per ricominciare, *Continue Rebase* come invita il pannello · **probabilità** media, per chi usa *Discard All* durante un rebase
- **git**: uguale e muto · **0.34.1**: sì · **Dove**: `ui/app/prompt_modal.rs:1747`
- **Correzione**: se non c'è niente in stage, *Continue* chiede come *Skip* · **Prova**: `prove/domande/ui_caccia_domande.rs`, test `caccia_domande__discard_all_at_a_stop_then_continue`

**GIORNATA-2** **— Dividere un commit a una fermata *Edit*: il pannello promette che *Continue* committa, poi *Continue* rifiuta** · fase 1¹ · M
- **Si perde**: niente senza domanda. *Skip* e *Abort* buttano la divisione, e chiedono. Se ne esce con `git commit` nel terminale, o con *Stash*, *Continue Rebase* e *Pop*: torna tutto, ma da committare in cima.
- **Passi**: *Edit* su un commit, *Reset 'HEAD' to Here* → *Mixed* sul commit prima, *Stage all*, *Continue Rebase*: *Please, commit them first* · **probabilità** media-bassa: è la strada indicata dalla guida
- **git**: rifiuta anche lui, ma non promette niente · **0.34.1**: sì · **Dove**: `ui/inspector/operation_panel.rs:791`, `ops/operation.rs:538`
- **Correzione**: dire di committare prima (S); un pulsante *Commit* alla fermata (M) · **Prova**: `prove/giornata/caccia_giornata.rs`, test `giornata_2_a_commit_split_at_an_edit_stop_can_go_on`

**OPERATION-2** (anche UIRACE-7) **— *Abort Rebase* butta anche le modifiche non in stage e i commit fatti durante la fermata** · fase 1 · M
- **Si perde**: le modifiche ai file tracciati fatte durante la fermata, per sempre. I commit fatti a mano restano solo nel *Reflog*, non detto; *Undo* rifiuta. Il lavoro di prima del rebase è salvo.
- **Passi**: rebase fermo a *Edit* o su un conflitto, altre modifiche o un commit da terminale, *Abort Rebase*: la domanda parla solo dei conflitti · **probabilità** non stimata: serve lavorare durante la fermata
- **git**: uguale e muto · **0.34.1**: sì · **Dove**: `ops/operation.rs:1278`, `ui/app/prompt_modal.rs:3046`
- **Correzione**: nominare file e commit nella domanda, i file nel Cestino · **Prova**: `prove/operation/e2e_caccia_operation.rs`, test `op2_abort_rebase_at_an_edit_throws_away_work_and_commits`

**OPERATION-3** (anche ALTRUI-2) **— A una fermata *Edit*, *Skip commit* tiene il commit, butta le modifiche e dice di averlo saltato** · fase 1 · S
- **Si perde**: le modifiche non committate, anche di file estranei; i file nuovi in stage sono cancellati. Cestino e stash vuoti: nessun recupero. Il commit è ancora nel ramo e si può pubblicarlo per sbaglio.
- **Passi**: rebase con *Edit* su un commit, *Start Rebase*, si modificano dei file, *Skip commit* e conferma: *Skipped commit …* · **probabilità** media, fra chi usa *Edit*
- **git**: butta le modifiche allo stesso modo, ma non dice di aver saltato un commit · **0.34.1**: sì · **Dove**: `ui/app/prompt_modal.rs:3945`, `ops/operation.rs:1483`
- **Correzione**: a una fermata senza conflitti non offrire *Skip*, o dire ciò che fa · **Prova**: `prove/operation/e2e_caccia_operation.rs`, test `op3_skip_at_an_edit_keeps_the_commit_and_loses_the_work`

**REBASE-1** **— *Skip* di un commit con *Reword* cambia il messaggio del commit prima, anche se già pubblicato** · fase 1 · S
- **Si perde**: il messaggio di un commit non toccato; se era la punta di `main`, il ramo ne ha una copia riscritta e diverge. I file sono intatti. Recupero: reflog, non detto; *Undo* rifiuta.
- **Passi**: rebase interattivo, *Reword* su un commit che risulta vuoto o in conflitto, *Skip commit* (o *Continue* senza più niente) · **probabilità** bassa: serve un arresto proprio su quel commit
- **git**: diverso, il suo `reword` saltato non tocca il commit prima · **0.34.1**: sì · **Dove**: `interactive_rebase.rs:1091`, `ops/operation.rs:1483`
- **Correzione**: se il commit è saltato, togliere anche il suo cambio di messaggio · **Prova**: `prove/rebase/caccia_rebase_e2e.rs`, test `e01_skip_commit_of_a_reworded_one_leaves_the_commit_before_alone`

**RESET-3** **— *Mixed Reset* durante un merge o un cherry-pick chiude l'operazione senza dirlo, e *Undo* non la riporta** · fase 1 · S-M
- **Si perde**: il merge, le scelte non salvate e, in un cherry-pick, autore e messaggio. Il commit dopo non è un merge e può contenere i marcatori di conflitto. Recupero: rifare il merge, le scelte no. In un cherry-pick di più commit, *Continue* dopo il *Mixed Reset* riesce, ma il commit fermo non è nel ramo.
- **Passi**: merge in conflitto, *Reset 'main' to Here*, *Mixed Reset*: nessuna domanda; *Undo* dice *Undid the reset* · **probabilità** medio-bassa: la voce è offerta apposta durante un'operazione
- **git**: uguale e muto · **0.34.1**: sì · **Dove**: `ops/replay.rs:249`, `ui/app/graph_tab.rs:1766`
- **Correzione**: rifiutare e dire come uscirne, come deciso il 24/12 · **Prova**: `prove/reset/e2e_caccia_reset.rs`, test `caccia_reset__mixed_during_a_merge_with_unsaved_picks`

**STAGELINES-5** **— *Unstage All Changes* durante un merge, un cherry-pick o un revert chiude l'operazione senza dirlo** · fase 1 · S
- **Si perde**: l'operazione, il messaggio e l'elenco dei conflitti; in un cherry-pick anche l'autore. Un autostash resta nello stash, non detto. I file restano. Recupero: rifare il merge, non detto.
- **Passi**: merge fermo o risolto, menu della riga delle modifiche nel grafo, *Unstage all changes* (o dalla palette) · **probabilità** medio-bassa: nel pannello del merge il bottone non c'è
- **git**: `git reset` uguale · **0.34.1**: sì · **Dove**: `ops/index.rs:248`, `ui/app/working_changes.rs:192`
- **Correzione**: togliere solo i file in stage, senza chiudere l'operazione · **Prova**: `prove/stagelines/e2e_caccia_stagelines.rs`, test `e2e_caccia_unstage_all_in_a_merge`

**STASHSAVE-2** **— *Stash* con un file in uso: dice che le modifiche sono anche nei file, ma sono solo nello stash** · fase 1 · S
- **Si perde**: niente finché lo stash resta: gli altri file sono già tornati indietro e i nuovi cancellati. Chi toglie lo stash «doppione» li perde; *Find dropped stashes* lo ritrova, fino alla pulizia di git.
- **Passi**: file aperto in un altro programma, *Stash*, *File in Use*, *Skip*; oppure *Cancel* mentre i file tornano indietro · **probabilità** non stimata; su Windows un file aperto altrove è normale
- **git**: lascia lo stesso stato, ma non dice che le modifiche sono nei file · **0.34.1**: sì · **Dove**: `ops/partial.rs:492`, `ui/app/action_check.rs:297`
- **Correzione**: dire il vero, anche nella guida (vedi CHECKOUT-6) · **Prova**: `prove/stashsave/core_caccia_stashsave.rs`, test `m1_a_tracked_file_in_use__the_message_tells_the_truth_about_the_other_files`

**STASHSAVE-3** **— *Stash* durante un merge già risolto lo chiude senza dirlo; in un rebase fa sparire un commit** · fase 1 · S-M
- **Si perde**: lo stato del merge e il suo messaggio: il commit dopo ha un solo padre. Nel rebase, il commit in corso esce dal ramo. Il contenuto resta nello stash e nel *Reflog*, ma non è detto.
- **Passi**: merge con conflitti tutti risolti, *Stash*, *Pop*, commit; oppure rebase fermo, *Stash*, *Continue Rebase* · **probabilità** bassa: si mette via un attimo e ci si accorge tardi
- **git**: uguale, in silenzio · **0.34.1**: sì · **Dove**: `ops/stash.rs:14`, `ui/app/git_autostash.rs:701`
- **Correzione**: con un'operazione in corso rifiutare e dire come uscirne, come deciso il 24/12 · **Prova**: `prove/stashsave/e2e_caccia_stashsave.rs`, test `caccia_g1_the_toolbars_stash_ends_a_resolved_merge_without_a_word`

**SUBMODULE-2** (anche SOTTOMODULI2-3) **— *Update* di un sottomodulo con un rebase fermo dentro: *Continue* poi toglie commit dal suo ramo** · fase 1 · S
- **Si perde**: i commit già riapplicati (2 su 3 nella prova), o lo stato del merge in corso nel sottomodulo. I commit si ritrovano nel *Reflog* del sottomodulo, ma non è detto.
- **Passi**: rebase fermo a *Edit* nel sottomodulo; nel repository padre, menu della riga, *Update lib*; di nuovo nel sottomodulo, *Continue* · **probabilità** bassa: stato insolito, ma *Update* resta acceso
- **git**: uguale · **0.34.1**: sì · **Dove**: `ops/working_tree_guard.rs:5968`, `ui/app/actions.rs:2774`
- **Correzione**: rifiutare *Update* se nel sottomodulo c'è un'operazione in corso · **Prova**: `prove/submodule/caccia_submodule_ui.rs`, test `perde_02_e2e_update_lib_during_a_rebase_inside_it`

**USCITE-4** **— Una patch mai applicata è detta risolta, e *Continue Patch* committa il lavoro dell'utente col nome altrui** · fase 1¹ · S
- **Si perde**: nessun contenuto. Manca la correzione creduta applicata, e il lavoro dell'utente è committato con autore e messaggio della patch. Il commit si può disfare; il file della patch c'è ancora.
- **Passi**: file modificato che la patch tocca, *Apply as Commit* (rifiutato), *Stage all*, *Continue Patch* · **probabilità** medio-bassa: *Apply as Commit* va scelto, e la barra mostra l'errore vero
- **git**: committa uguale, ma non dice mai *resolved* · **0.34.1**: sì · **Dove**: `ui/inspector/operation_panel.rs:746`, `ops/patch.rs:1199`
- **Correzione**: rifiutare prima se la patch tocca file con modifiche, come già si fa per quelle in stage · **Prova**: `prove/uscite/e2e_caccia_uscite.rs`, test `us5_continue_a_patch_git_never_applied`

**USCITE-6** **— *Pull* con una patch ferma avvia un merge mai mostrato, che finisce sotto il nome della patch** · fase 1¹ · S
- **Si perde**: niente per sempre. *Continue Patch* committa il merge con autore, messaggio e genitori sbagliati; *Abort Patch* lascia le modifiche solo nello stash *autostash*, e non è detto.
- **Passi**: patch ferma e risolta, altre modifiche, *Pull* che entra in conflitto, poi *Continue Patch* (a conflitto risolto) o *Abort Patch* · **probabilità** bassa: serve un *Pull* a metà di una patch
- **git**: uguale, ma dice che le modifiche sono nello stash · **0.34.1**: sì · **Dove**: `ui/modals/command_palette.rs:1156`, `git/gitdir.rs:743`
- **Correzione**: spegnere *Pull* con un'operazione in corso, come *Merge* e *Rebase* · **Prova**: `prove/uscite/e2e_caccia_uscite.rs`, test `us12_abort_patch_after_a_pull_that_conflicts`

### Fase 2: azione interrotta a metà

**CANCEL-1** **— Un rebase che non riesce a partire toglie le modifiche dai file, e *Abort* non funziona mai** · fase 2 · M
- **Si perde**: le modifiche escono dai file e non sono in STASHES. Tornano con *Find Lost Commits and Dropped Stashes*, non detto. Perso per sempre ciò che si riscrive dopo, se si prova *Skip this commit*. Con git fino alla 2.45 la guida promette *nothing is left in progress*, ed è falso.
- **Passi**: modifiche in corso, *Drop Commit* o *Pull* con rebase; un file non si può sostituire o un hook `pre-rebase` rifiuta · **probabilità** bassa; su Windows basta un file aperto altrove e *Skip* a *File in Use*
- **git**: stesso stato, ma stampa il codice dell'autostash · **0.34.1**: sì · **Dove**: `interactive_rebase.rs:1231`, `ops/operation.rs:1283`
- **Correzione**: riconoscere il rebase mai partito, chiuderlo con `git rebase --quit` e rimettere modifiche e file messi da parte (solo chiuderlo e nominare lo stash: S)
- **Prova**: `prove/cancel/e2e_caccia_cancel.rs`, test `e2e_cc_a_drop_git_could_not_start_gives_the_changes_back`

**CONFLICT-7** **— *Save* di un conflitto su disco pieno tronca il file, e il *Save* dopo incolpa un altro programma** · fase 2 · S-M
- **Si perde**: il file com'era: al suo posto c'è un pezzo del risultato, e l'errore non lo dice. *Mark all resolved* può metterlo in stage troncato. Le scelte restano finché lo strumento di merge è aperto.
- **Passi**: conflitto aperto, disco pieno, *Save*; poi, fatto spazio, di nuovo *Save* · **probabilità** bassa: serve il disco pieno e un risultato più grande del file
- **git**: non confrontato · **0.34.1**: sì · **Dove**: `ops/conflict.rs:811`
- **Correzione**: scrivere un file accanto e poi rinominarlo, tenendo i permessi · **Prova**: `prove/conflict/caccia_conflict_core.rs`, test `c07_a_save_on_a_full_disk_leaves_the_file_as_it_was`

**DISCARD-6** **— *Discard all* si ferma a metà di una cartella nuova e dice che ogni file è com'era** · fase 2 · S
- **Si perde**: file spariti dalla cartella (1 su 3 nella prova). Le copie sono in `~/.local/share/Trash/files`, senza le informazioni del Cestino: un file manager può non elencarle. CtrlGit non lo dice.
- **Passi**: *Discard all* con una cartella nuova che ne contiene una di sola lettura, e il Cestino su un altro disco · **probabilità** bassa: serve anche un disco la cui radice l'utente non può scrivere
- **git**: si ferma a metà anche lui, ma nomina ciò che non ha tolto · **0.34.1**: sì · **Dove**: `ops/working_tree_guard.rs:3698`
- **Correzione**: confrontare i file rimasti con quelli previsti e dire dove sono le copie · **Prova**: `prove/discard/core_caccia_discard_system.rs`, test `s2_another_file_system_and_a_read_only_folder_inside`

**EDITOR-3** **— Un salvataggio su disco pieno taglia il file senza dirlo, poi dà la colpa a un altro programma** · fase 2 · M
- **Si perde**: la versione non committata su disco. Il testo buono resta nell'editor finché è aperto: *Overwrite* lo rimette tutto, *Reload from Disk* lo butta.
- **Passi**: file modificato aperto nell'editor, disco pieno, `Ctrl+S`; fatto spazio, di nuovo `Ctrl+S`, poi *Reload from Disk* · **probabilità** bassa: serve il disco pieno
- **git**: non c'entra, scrive l'editor di CtrlGit · **0.34.1**: sì (codice identico, test non eseguito) · **Dove**: `ui/inspector/code_editor.rs:462`
- **Correzione**: scrivere prima un file nuovo e poi sostituire; se fallisce, dire che il file su disco è incompleto · **Prova**: `prove/editor/ui_e2e_caccia_editor.rs`, test `e2e_caccia_a_save_on_a_full_disk`

**FORGEHOOKS-4** **— *Discard* e altre azioni riuscite sono dette fallite se l'hook `post-checkout` dà errore** · fase 2 · M
- **Si perde**: niente che non fosse chiesto. Il messaggio è falso e invita a riprendere dal Cestino ciò che si voleva scartare. A Cestino spento un discard lungo si ferma: 13.871 file su 14.000 non toccati, non detto.
- **Passi**: hook `post-checkout` che fallisce, *Discard* di un file o *Discard all* · **probabilità** bassa; ma a ogni discard per chi ha gli hook di Git LFS senza `git-lfs`
- **git**: finisce il lavoro ed esce col codice d'errore dell'hook · **0.34.1**: sì · **Dove**: `ops/working_tree_guard.rs:1586`
- **Correzione**: trattare l'errore del solo `post-checkout` come già si fa nel cambio di ramo · **Prova**: `prove/forgehooks/ui/caccia_forgehooks.rs`, test `w03_a_discard_with_a_failing_post_checkout`

**LFS-1** **— La pulizia LFS automatica cancella per sempre le modifiche messe da parte da un pull fermo** · fase 2¹ · S
- **Si perde**: il contenuto dei file LFS modificati e non committati prima del pull, merge o rebase. Non è in git né nel Cestino, e niente lo dice: nessun recupero.
- **Passi**: *Auto-prune old LFS objects* acceso, file LFS modificato, *Pull* fermo su un conflitto, fetch in background, *Abort Merge* · **probabilità** bassa: è spento di base. Vale anche a mano
- **git**: uguale con i due comandi a mano; qui parte da solo · **0.34.1**: sì · **Dove**: `ops/lfs.rs:541`, `ui/app.rs:2563`
- **Correzione**: non pulire, e dirlo, finché c'è un autostash fermo; in più verificare gli oggetti sul server (da solo non basta). Da fare per primo fra i medi
- **Prova**: `prove/lfs/e2e_caccia_lfs.rs`, test `caccia_lfs_1_auto_prune_deletes_the_changes_a_stopped_pull_put_aside`

**MERGEPULL-1** **— Un *Abort Merge* rifiutato da git fa sparire le modifiche che il pull aveva messo da parte** · fase 2 · S
- **Si perde**: tutte le modifiche non committate di prima del pull: né nei file né in STASHES. Tornano con *Find dropped stashes* e *Restore to Stash List* finché git non fa pulizia, ma non è detto.
- **Passi**: modifiche, *Pull* in conflitto, si ritocca un file già in stage, *Abort Merge* (rifiutato), tolto il ritocco *Abort Merge* · **probabilità** medio-bassa: ogni passo è normale
- **git**: uguale · **0.34.1**: sì · **Dove**: `ops/operation.rs:1282`, `ui/app/prompt_modal.rs:3046`
- **Correzione**: leggere l'autostash prima di annullare; se git rifiuta, rimetterlo o salvarlo in STASHES e dirlo
- **Prova**: `prove/mergepull/caccia_mergepull_e2e.rs`, test `e2e_mp_a_refused_abort_then_an_abort_keeps_the_changes_the_pull_put_aside`

**MERGEPULL-2** (anche FORGEHOOKS-2, CHIUSURA-1) **— Un *Pull* fermato a metà fa sparire le modifiche e non dice dove sono** · fase 2 · M
- **Si perde**: le modifiche non committate escono dai file e non sono in STASHES. Tornano col commit seguente o con *Find dropped stashes* e *Restore to Stash List*, ma non è detto.
- **Passi**: modifiche, *Pull*, poi *Cancel*, *Quit now*, un filtro che fallisce o un file in uso · **probabilità** media su Windows: basta un documento aperto e *Skip* a *File in Use* (*Retry* salva); altrove bassa
- **git**: uguale, ma stampa il codice dell'autostash · **0.34.1**: sì · **Dove**: `ops/remote.rs:881`
- **Correzione**: dopo un pull fallito, e all'apertura, salvare l'autostash in STASHES e dirlo (dirlo soltanto: S)
- **Prova**: `prove/mergepull/caccia_mergepull_e2e.rs`, test `e2e_mp_a_pull_with_a_changed_file_in_use_keeps_the_other_change`

**PICKAPPLY-3** **— *Apply Patch* che non può scrivere un file cancella quelli dopo, con le modifiche non committate** · fase 2 · M
- **Si perde**: le righe non committate dei file che nella patch vengono dopo quello bloccato: nessun recupero. Il messaggio dice *Applied patch to 'z.txt' cleanly* del file sparito.
- **Passi**: patch su due file, il primo bloccato, il secondo con modifiche proprie; *Test Patch Cleanliness* dice di sì, *Apply Patch* · **probabilità** bassa; su Windows (provato) basta un file aperto altrove
- **git**: uguale · **0.34.1**: sì · **Dove**: `ops/patch.rs:1080`, `ops/patch.rs:1118`
- **Correzione**: copiare prima i file modificati che la patch tocca e rimetterli se fallisce · **Prova**: `prove/pickapply/caccia_pickapply.rs`, test `a10_a_file_that_cannot_be_written_does_not_take_the_others_away`

**REBASE-2** (anche CHIUSURA-2, CANCEL-2) **— *Cancel* durante un rebase, poi *Continue Rebase*: un commit sparisce dal ramo** · fase 2 · M
- **Si perde**: un commit intero, mentre la barra dice *Continue rebase completed*. Resta solo nel *Reflog*, non detto. *Abort Rebase* prima di continuare rimette tutto; se rifiuta, vanno prima scartati i file lasciati da git.
- **Passi**: rebase, *Cancel* (o *Quit now*) mentre git applica un commit, si scrive un titolo, *Continue Rebase*; a volte serve prima *Discard all* · **probabilità** bassa: di solito dopo *Cancel* si annulla
- **git**: uguale, ma *All conflicts resolved* lo dice CtrlGit · **0.34.1**: sì · **Dove**: `ops/operation.rs:538`, `ui/inspector/operation_panel.rs:746`
- **Correzione**: rimettere in cima alla lista il commit rimasto a metà, anche alla riapertura · **Prova**: `prove/rebase/caccia_rebase_e2e.rs`, test `e03_cancel_then_continue_rebase_loses_no_commit`

**RESTOREFILE-7** **— Disco pieno durante *Apply This File from Stash*: il file è rovinato e il motivo detto è falso** · fase 2 · S
- **Si perde**: le modifiche non committate di quel file: nessun recupero. Il messaggio dice che lo stash non si applica al file com'è ora, non che il disco è pieno.
- **Passi**: file modificato, disco quasi pieno, *Apply This File from Stash* · **probabilità** bassa: serve il disco pieno. Provato senza passare dalla finestra
- **git**: `git apply` rovina il file ma dice il vero; `git stash apply` rifiuta prima di scrivere · **0.34.1**: sì · **Dove**: `ops/stash.rs:1230`
- **Correzione**: dire l'errore vero (S) e tenere prima una copia del file (M) · **Prova**: `prove/restorefile/core_caccia_restorefile.rs`, test `s02_a_full_disk_keeps_the_uncommitted_changes`

**SCIMMIA2-2** **— *Cancel* mentre gira un hook dopo il checkout dice solo *Checkout cancelled*, ma il ramo è cambiato** · fase 2¹ · S
- **Si perde**: niente per sempre. Le modifiche e i file nuovi escono dalla cartella e stanno solo in uno stash, visibile in *STASHES*, che il messaggio non nomina. *Undo* e poi *Pop* rimettono tutto.
- **Passi**: modifiche che il ramo d'arrivo tocca, doppio clic su quel ramo, *Cancel* mentre gira un hook `post-checkout` lento · **probabilità** bassa: serve quell'hook e un *Cancel* proprio allora
- **git**: `git checkout` da solo non mette niente da parte, e il suo hook gira a ramo già cambiato · **0.34.1**: sì · **Dove**: `ui/app/action_check.rs:245`, `ui/app.rs:6891`
- **Correzione**: se il ramo è cambiato, dirlo e nominare lo stash · **Prova**: `prove/scimmia2/`, SCIMMIA2-2

**STAGELINES-7** **— *Discard Hunk* che fallisce a metà lascia il file vuoto o troncato** · fase 2 · S-M
- **Si perde**: tutte le altre modifiche non committate del file. Il Cestino è vuoto: nessun recupero. Il messaggio riporta l'errore di git e non dice che il file è vuoto.
- **Passi**: file con più modifiche, *Discard Hunk* su una, conferma · **probabilità** bassa: serve un filtro obbligatorio che fallisce o il disco pieno
- **git**: uguale (provato col filtro) · **0.34.1**: sì · **Dove**: `ops/patch.rs:27`, `ops/patch.rs:138`
- **Correzione**: copiare prima il file e rimetterlo se git fallisce
- **Prova**: `prove/stagelines/caccia_stagelines2.rs`, test `discard_hunk_with_a_required_smudge_filter_that_fails_keeps_the_file`

**STASHAPPLY-1** **— *Find dropped stashes* non trova più niente dopo che il server rinomina il ramo predefinito** · fase 2 · S
- **Si perde**: l'unico recupero che CtrlGit offre per stash tolti e commit persi. Gli oggetti ci sono ancora: dopo `git remote set-head origin -a` nel terminale la ricerca li trova, ma non è detto.
- **Passi**: il server rinomina `master` in `main`, *Fetch*, *Drop Stash…*, *Find dropped stashes* · **probabilità** media: lo stato è comune e dura; serve però anche uno stash tolto per errore
- **git**: diverso: stampa l'errore e anche lo stash perso · **0.34.1**: sì · **Dove**: `ops/lost.rs:27`
- **Correzione**: tenere ciò che git ha trovato, dire che l'elenco può essere incompleto e indicare il rimedio
- **Prova**: `prove/stashapply/e2e_caccia_stashapply.rs`, test `caccia_sa_lost_commits_dopo_il_cambio_di_ramo_predefinito`

**USCITE-5** **— Dopo un *Create & Check Out* o *Reset Local to Here* annullato, *Put Back* e *Finish* non funzionano** · fase 2¹ · M
- **Si perde**: niente per sempre: le modifiche restano nello stash, nominato nel primo messaggio e nella finestra. I pulsanti offerti però non le riportano, e i file scritti a metà da git restano come modifiche.
- **Passi**: modifiche, *Create & Check Out* o *Reset Local to Here*, *Cancel* a metà, *Put Back* o *Finish* · **probabilità** bassa: serve un *Cancel* mentre git scrive i file; allora succede sempre
- **git**: non ha questa finestra · **0.34.1**: sì · **Dove**: `ui/app/messages.rs:299`, `ui/app/half_done.rs:80`
- **Correzione**: passare alla finestra il commit d'arrivo e l'azione da rifare, non il nome del ramo · **Prova**: `prove/uscite/e2e_caccia_uscite.rs`, test `us3_put_back_after_a_cancelled_new_branch`

### Fase 3: leggere prima di scartare

**ALTRUI-8** **— La scheda di un repository senza più `.git` mostra quello sopra, e *Hard Reset* ne butta le modifiche** · fase 3 · S-M
- **Si perde**: le modifiche non committate del repository sopra; la domanda dice *Nothing uncommitted is thrown away*. Nessun recupero: Cestino vuoto, *Undo* non le riporta
- **Passi**: si guarda la scheda di `lib`; nel terminale `git submodule deinit -f lib`; dopo 3 secondi *Hard Reset* · **probabilità** bassa: solo la scheda che si sta guardando
- **git**: uguale, ma non promette niente · **0.34.1**: sì · **Dove**: `repo.rs:680`, `ops/working_tree_guard.rs:5189`
- **Correzione**: a ogni rilettura e prima di scrivere, controllare che il `.git` ci sia · **Prova**: `prove/altrui-b/e2e_caccia_altrui_b.rs`, test `caccia_ab_8_sottomodulo_dopo_deinit`

**REBASE-9** **— In un clone parziale (*shallow*) il commit più vecchio è preso per il primo: *Drop* taglia la storia** · fase 3 · S
- **Si perde**: con *Drop* i file venuti prima (da 9 a 2; *Undo* li rimette). Con la riscrittura del messaggio grafo vuoto e push fallito: rimedia *Fetch Full History*, ma nessuno lo dice
- **Passi**: sul commit più vecchio del clone *Drop Commit...*, o *Edit commit message...* → *Rewrite Commit* · **probabilità** bassa: è un commit sempre già pubblicato
- **git**: diverso, rifiuta · **0.34.1**: sì · **Dove**: `interactive_rebase.rs:279`, `ops/reword.rs:154`
- **Correzione**: su quel commit rifiutare e proporre *Fetch Full History* · **Prova**: `prove/rebase/caccia_rebase.rs`, test `t19_dropping_the_oldest_commit_of_a_shallow_clone_does_not_cut_the_history`

**RESET-1** **— *Hard Reset* butta le modifiche di un file dal nome non UTF-8 e dice che non si perde nulla** · fase 3 · S
- **Si perde**: le modifiche non in stage del file, un file non tracciato o una cartella con un nome così. Nessun recupero, anche a Cestino acceso
- **Passi**: modificare il file; *Reset 'main' to Here* → *Hard Reset (Discard Changes)…* → *Hard Reset* · **probabilità** bassa: solo Linux e nomi Latin-1, ma lì succede sempre
- **git**: butta uguale, ma non afferma il falso · **0.34.1**: sì · **Dove**: `ops/working_tree_guard.rs:5189` e `:5288`
- **Correzione**: rifiutare e nominare il file, come fa già *Discard all changes* · **Prova**: `prove/reset/e2e_caccia_reset.rs`, test `caccia_reset__hard_over_a_latin1_name`

**SETTINGS-3** **— Con `config.json` rovinato, tolto o più vecchio si cancella il token dei server propri** · fase 3 · S
- **Si perde**: il token d'accesso dei server self-hosted, senza dirlo; rimessa la copia buona il server torna senza token. Recupero: solo un token nuovo dal servizio
- **Passi**: `config.json` troncato, tolto, con un valore sbagliato negli account o senza quel server; aprire e chiudere CtrlGit · **probabilità** bassa: serve un file rovinato o cambiato
- **git**: non c'entra · **0.34.1**: sì · **Dove**: `secrets.rs:279`, `config.rs:2561`
- **Correzione**: cancellare un token solo se il server è stato tolto in questa sessione · **Prova**: `prove/settings/caccia_settings_core.rs`, test `token_of_an_own_server_after_a_file_cut_short`

### Fase 4: stage di righe e byte alterati

**ALTRUI-11** **— Vista affiancata: stage o scarto di una riga scrive le righe in un altro ordine** · fase 4 · M
- **Si perde**: l'ordine delle righe, in stage o nel file su disco, senza avviso; nessuna riga sparisce. Si rimedia a mano, se ce ne si accorge
- **Passi**: vista affiancata, blocco modificato con una riga inserita in mezzo; *Stage (1)* o *Discard (1)* di una riga · **probabilità** media: gesto normale, ma la vista non è quella di partenza
- **git**: nessun equivalente · **0.34.1**: sì · **Dove**: `ui/inspector/diff_view.rs:1135`, `ops/patch.rs:332`
- **Correzione**: costruire la modifica con le coppie di righe mostrate · **Prova**: `prove/altrui-b/e2e_caccia_altrui_b.rs`, test `caccia_ab_11_discard_della_riga_let`

**ALTRUI-13** **— Un hunk di un file il cui nome finisce con una data viene scartato da un altro file** · fase 4 · S
- **Si perde**: la modifica di `backup`, mentre si scarta un hunk di `backup 2026-12-24`: domanda e messaggio nominano il secondo. Nessun recupero, niente Cestino
- **Passi**: diff di `backup 2026-12-24` → *Discard Hunk* → conferma; *Stage Hunk* di un file nuovo mette in stage il nome sbagliato · **probabilità** bassa: data ISO in fondo, senza estensione
- **git**: diverso, non sbaglia file · **0.34.1**: sì · **Dove**: `ops/patch.rs:432-440`
- **Correzione**: mettere un tab dopo i nomi con spazi, come fa git · **Prova**: `prove/altrui-b/e2e_caccia_altrui_b.rs`, test `caccia_ab_13_discard_hunk_di_un_nome_con_la_data`

**CONFLICT-2** **— *Take all of B* salva caratteri `�` al posto dei byte del lato B** · fase 4 · S
- **Si perde**: i byte non UTF-8 del lato scelto, con *Resolved*. I `�` si vedono, ma nessuno avvisa. Si recupera con *Restart Conflicts* o dal ramo: non è detto
- **Passi**: conflitto con A di testo e B in UTF-16; togliere *Take all of A*, *Take all of B*, *Save* · **probabilità** bassa: per Latin-1 e CRLF serve anche l'attributo `-merge`
- **git**: diverso, `git checkout --theirs` tiene i byte · **0.34.1**: sì (letto nel codice) · **Dove**: `git/inproc.rs:1041`, `ui/inspector/conflict_merge/state.rs:24-33`
- **Correzione**: se un lato non è UTF-8, offrire solo i pulsanti dei lati interi · **Prova**: `prove/conflict/caccia_conflict_e2e.rs`, test `e02_side_b_in_utf16_is_kept_as_it_is`

**RESTOREFILE-1** **— *Apply This File from Stash* scrive la modifica nel blocco sbagliato e dice *Applied*** · fase 4 · S
- **Si perde**: niente di unico, lo stash resta; ma cambia in silenzio la funzione o la voce sbagliata, e la si può committare. Si rimedia a mano: il diff la mostra
- **Passi**: file con blocchi uguali; *Apply This File from Stash* due volte di fila, o dopo un commit con un blocco simile sopra · **probabilità** medio-bassa: servono tre righe uguali prima e dopo
- **git**: diverso: `git stash apply` trova il posto giusto, e la seconda volta rifiuta · **0.34.1**: sì · **Dove**: `ops/stash.rs:1228-1246`
- **Correzione**: se il file è cambiato dopo lo stash, provare prima l'unione a tre vie · **Prova**: `prove/restorefile/core_caccia_restorefile.rs`, test `s01_the_stashed_change_lands_where_git_stash_apply_puts_it`

**STAGELINES-2** **— Con un filtro `textconv`, *Stage Hunk* registra il testo mostrato e non il file, anche un segreto in chiaro** · fase 4 · S
- **Si perde**: il contenuto vero in stage e nel commit. Il file su disco resta giusto dopo lo stage, ma *Discard Hunk* ci scrive il testo convertito. Un segreto pubblicato non si riprende
- **Passi**: `textconv` che decifra i file; diff di un file cifrato nuovo → *Stage Hunk* · **probabilità** bassa: pochi hanno quel filtro, ma a loro succede con ogni file nuovo o cancellato
- **git**: diverso, `git add -p` usa il testo vero · **0.34.1**: sì · **Dove**: `ops/diff.rs:227-266`, `git/inproc.rs:1679`
- **Correzione**: costruire la modifica da un diff senza `textconv`, o togliere quei bottoni e dire perché · **Prova**: `prove/stagelines/e2e_caccia_stagelines.rs`, test `e2e_caccia_stage_hunk_of_a_new_vault`

**STAGELINES-3** **— File senza a capo finale: stage o scarto di una sola riga incolla due righe** · fase 4 · S-M
- **Si perde**: l'a capo fra due righe (`requestspandas`), in stage o, con lo scarto, nel file su disco. Il messaggio dice che è andata bene. Si corregge a mano, se lo si vede
- **Passi**: riga aggiunta in fondo; clic sulla riga, *Stage (1)*; oppure riga tolta, *Discard (1)* → *Discard selected lines* · **probabilità** media: file comuni e scelta naturale
- **git**: diverso, `git add -p` non offre quella divisione · **0.34.1**: sì · **Dove**: `ops/patch.rs:365-381`
- **Correzione**: riscrivere l'ultima riga con l'a capo, o rifiutare · **Prova**: `prove/stagelines/e2e_caccia_stagelines.rs`, test `e2e_caccia_discard_a_removed_line_after_a_last_line_without_newline`

**STAGELINES-4** **— *Discard Hunk* e *Unstage Hunk* possono togliere un altro hunk uguale, non quello cliccato** · fase 4 · S
- **Si perde**: la stessa modifica in un altro punto del file; quella cliccata resta. Nessun recupero dall'app: si può ricopiare da quella rimasta, se ce ne si accorge
- **Passi**: stessa modifica in due blocchi uguali, molte righe aggiunte più su; *Discard Hunk* sul secondo · **probabilità** medio-bassa: serve un file ripetitivo (JSON, YAML)
- **git**: diverso, `git checkout -p` e `git reset -p` prendono quello giusto · **0.34.1**: sì · **Dove**: `ops/patch.rs:309` e `:398-404`
- **Correzione**: scrivere nell'hunk la posizione nuova invece della vecchia · **Prova**: `prove/stagelines/e2e_caccia_stagelines.rs`, test `e2e_caccia_discard_hunk_takes_the_one_clicked`

**STAGELINES-9** **— Gli hunk di file nuovi o cancellati perdono il permesso di esecuzione; un link diventa un file** · fase 4 · S
- **Si perde**: il permesso di esecuzione di uno script, o il link simbolico, in stage o su disco. Il contenuto resta; la lista mostra una modifica rimasta. Si rimedia a mano
- **Passi**: *Stage Hunk* di uno script nuovo eseguibile o di un link; *Discard Hunk* degli stessi cancellati · **probabilità** media per lo script nuovo, bassa per il resto
- **git**: diverso, `git add -p` e `git checkout -p` tengono permesso e link · **0.34.1**: sì · **Dove**: `ops/patch.rs:434-440`
- **Correzione**: scrivere nella patch il tipo di file letto dal diff · **Prova**: `prove/stagelines/caccia_stagelines.rs`, test `modes::stage_hunk_of_a_new_script_keeps_the_exec_bit`

### Fase 5: perdite che nessuno guarda

**BIGREPO-2** **— Accendere lo sparse checkout cancella le modifiche dei file *Skip Worktree* nelle cartelle tolte** · fase 5¹ · S
- **Si perde**: la versione locale di quei file, nessun recupero. Nelle cartelle tenute il contenuto resta, ma il segno sparisce senza dirlo e *Stage all* prende il file
- **Passi**: file modificato → *Local Ignore* → *Skip Worktree*; *Sparse Checkout…* → *Turn On with These Folders* senza la sua cartella · **probabilità** bassa: due funzioni insieme, alla prima accensione
- **git**: uguale, ma avvisa dei segni persi · **0.34.1**: sì · **Dove**: `ops/sparse.rs:198` e `:210`
- **Correzione**: prima di accendere, rifiutare e nominare i file modificati, o metterli nel Cestino · **Prova**: `prove/bigrepo/caccia_bigrepo.rs`, test `difetto_sparse_deletes_changes_of_locally_ignored_files`

**BIGREPO-4** (anche LFS-5) **— La pulizia LFS cancella l'unica copia di un file che *Undo* promette di riportare** · fase 5¹ · S
- **Si perde**: il contenuto LFS di un commit mai pubblicato e tolto dal ramo; *Undo* fallisce a metà e il file manca dal disco. Nessun recupero
- **Passi**: *Hard Reset* di un commit locale con un file LFS, *Prune Local LFS Objects*, *Undo* · **probabilità** bassa: pulizia prima dell'*Undo*; quella automatica è spenta di base
- **git**: uguale, `git lfs prune` non guarda il reflog · **0.34.1**: sì · **Dove**: `ops/lfs.rs:541`
- **Correzione**: verificare sul remoto prima di cancellare (basta con HTTP, non con un remoto `file://`) e dirlo · **Prova**: `prove/lfs/caccia_lfs.rs`, test `difetto_12_prune_then_undo_of_a_hard_reset`

**CHECKOUT-2** (anche SOTTOMODULI2-2) **— Con `submodule.recurse=true` un checkout cancella le modifiche dentro un sottomodulo** · fase 5 · M
- **Si perde**: le modifiche non in stage ai file tracciati del sottomodulo; i file nuovi restano. Nessun recupero: niente stash, e *Undo* non le riporta
- **Passi**: modifica in un sottomodulo, doppio clic su un ramo che ne registra un altro commit: *Checked out* · **probabilità** bassa: impostazione spenta di base; media per chi la usa
- **git**: uguale; ma se blocca un altro file git rifiuta, CtrlGit con l'autostash va avanti e dice *stashed and applied again*, falso · **0.34.1**: sì · **Dove**: `ops/branch.rs:135`
- **Correzione**: prima dell'autostash rifiutare e nominare il sottomodulo con modifiche · **Prova**: `prove/checkout/caccia_checkout.rs`, test `i2_recurse_loses_the_work_inside_a_submodule`

**CINQUEB-2** **— I file messi a mano nella cartella di un sottomodulo non scaricato spariscono senza una parola** · fase 5¹ · S
- **Si perde**: quei file, che la lista delle modifiche non mostra mai. Nessun recupero: Cestino vuoto, e *Undo* non li riporta
- **Passi**: clone senza sottomoduli, file copiati in `lib/`; *Pull*, o doppio clic su un ramo (anche merge, rebase, *Pop*) · **probabilità** bassa: lì deve arrivare un file o un link
- **git**: uguale, in silenzio · **0.34.1**: sì · **Dove**: `ops/working_tree_guard.rs:5796`, `over_repositories.rs:136`
- **Correzione**: contare come lavoro da proteggere anche la cartella che contiene un file qualsiasi · **Prova**: `prove/cinqueb/caccia_cinqueb.rs`, test `c3_files_in_a_submodule_not_checked_out`

**DISCARD-2** **— Repository nella radice di un volume montato: *Discard all* cancella anche il Cestino appena riempito** · fase 5 · S
- **Si perde**: tutto ciò che è stato scartato, mentre il messaggio dice *(in the Trash)*. Nessun recupero. Provato su Linux; Windows e macOS non provati. Succede anche se il repository è la cartella di casa e il Cestino non esiste ancora.
- **Passi**: repository nella radice di una chiavetta o partizione; *Discard all* o *Discard all changes...* → conferma · **probabilità** bassa: disposizione rara
- **git**: non ha un Cestino · **0.34.1**: sì · **Dove**: `ops/working_tree_guard.rs:4034`, `ops/index.rs:1242`
- **Correzione**: niente `git clean` dopo il Cestino (la stessa di DISCARD-1) · **Prova**: `prove/discard/core_caccia_discard_system.rs`, test `s1_a_repository_that_is_a_mount_point`

**DISCARD-4** **— Ciò che si salva mentre *Discard all* lavora è cancellato, senza Cestino e senza dirlo** · fase 5 · M
- **Si perde**: un file nuovo, o la modifica a un file che era pulito, salvati durante lo scarto. Nessun recupero
- **Passi**: *Discard all* con molti file; intanto salvare dall'editor · **probabilità** non stimata: 0,5 secondi su Linux con 2.000 file; su Windows 21 secondi per 1.000 (numero scritto nel codice)
- **git**: uguale, ma per un tempo più breve · **0.34.1**: sì · **Dove**: `ops/working_tree_guard.rs:3992` e `:4034`, `ops/index.rs:1237`
- **Correzione**: ripristinare e cancellare solo i percorsi letti dal controllo, non tutta la cartella · **Prova**: `prove/discard/core_caccia_discard.rs`, test `d4_a_file_saved_while_the_discard_runs`

**DISCARD-7** **— Discard di un file aggiunto con `git add -N` lo svuota, ma la barra dice *Not discarded*** · fase 5 · S
- **Si perde**: il testo del file, e il messaggio dice il contrario. Col Cestino acceso la copia è lì, ma non è detto. Col Cestino spento è perso, come chiesto: nessun recupero.
- **Passi**: `git add -N` in un terminale, poi ↺ (*Discard*) sulla riga del file e conferma · **probabilità** bassa: serve `git add -N`
- **git**: uguale nello svuotare il file; la frase falsa è di CtrlGit · **0.34.1**: sì · **Dove**: `ops/index.rs:1099`, `ui/app/action_check.rs:44`
- **Correzione**: trattare questa riga come fa già *Discard All*, che toglie il file · **Prova**: `prove/discard/ui_e2e_caccia_discard.rs`, test `e2e_caccia_the_row_of_an_intent_to_add_file`

**LFS-4** **— La pulizia LFS cancella versioni già in un commit ma mai pubblicate** · fase 5¹ · S
- **Si perde**: il contenuto LFS dei commit non in cima a un worktree senza ramo (HEAD staccato), o mai arrivato al server. Quei commit non si possono più pubblicare. Nessun recupero.
- **Passi**: due commit in un worktree staccato, poi *Prune LFS Cache Now* dalla copia principale (o la pulizia automatica dopo un fetch) · **probabilità** bassa: stati insoliti; il caso del server è provato solo da script
- **git**: uguale (git-lfs), ma guida e Settings promettono di tenerli · **0.34.1**: sì · **Dove**: `ops/lfs.rs:541`
- **Correzione**: far verificare al server prima di cancellare, come per LFS-1, e correggere la frase · **Prova**: `prove/lfs/caccia_lfs.rs`, test `difetto_23_prune_deletes_unpushed_commits_of_a_detached_worktree`

**PICKAPPLY-4** **— *Apply Patch* sovrascrive un file non tracciato dove la patch rinomina un altro file** · fase 5 · S
- **Si perde**: il file non tracciato, anche quello che l'utente ha rinominato a mano e poi cambiato. La barra dice *Applied patch to 'g.txt' cleanly*. Nessun recupero.
- **Passi**: `g.txt` non tracciato, una patch che rinomina `f.txt` in `g.txt` e lo cambia, *Apply Patch* con le opzioni di partenza · **probabilità** bassa: serve lo stesso nome
- **git**: diverso, rifiuta · **0.34.1**: sì · **Dove**: `ops/patch.rs:1118` e `:1028`
- **Correzione**: rifiutare come git · **Prova**: `prove/pickapply/caccia_pickapply_e2e.rs`, test `e2e_pk_apply_patch_keeps_an_untracked_file_where_it_renames`

**PUSH-1** **— Il fetch automatico cancella tag, rami locali e note che esistono solo qui, senza dirlo** · fase 5 · M
- **Si perde**: tag, note e rami mai pubblicati. Undo non li riporta. Un ramo si ritrova nel reflog se era stato estratto; note e messaggi dei tag solo con `git fsck`. Non è detto.
- **Passi**: nessuno, basta il repository aperto (*Auto-Prune* è acceso di fabbrica); anche *Fetch*, *Pull* e *Prune* · **probabilità** non stimata: serve una configurazione di git non comune
- **git**: diverso: `git fetch --all` li tiene; li toglie solo se l'utente ha acceso anche `fetch.prune` · **0.34.1**: sì · **Dove**: `ops/remote.rs:9` e `:135`
- **Correzione**: usare `--prune` solo per i remoti che scrivono in `refs/remotes/`, mai sui tag · **Prova**: `prove/push/ui_caccia_push.rs`, test `PUSH_1_il_fetch_a_tempo_cancella_un_tag_mai_pubblicato_senza_dirlo`

**REFS-W1** **— Solo Windows: cancellare `feat` toglie anche `Feat`, se i nomi cambiano solo per le maiuscole** · fase 5¹ · M
- **Si perde**: il nome dei commit di `feat`; vale anche per i tag. Si ritrovano finché git non ripulisce, nel *Reflog* di HEAD o in *Lost Commits* secondo dove si è lavorato. Non è detto.
- **Passi**: `feat` già impacchettato da git (dopo `git gc`), *Create Branch* `Feat`, *Delete Branch* di `feat` · **probabilità** bassa: due nomi quasi uguali; per i tag basta un clone
- **git**: uguale · **0.34.1**: non provato (stesso codice) · **Dove**: `ui/app/prompt_modal.rs:2613`, `ops/branch.rs:442`
- **Correzione**: rifiutare un nome già preso a parte le maiuscole, per rami, tag e worktree · **Prova**: `prove/windows/verifica_w/caccia_vw.rs`, test `r1_what_is_left_of_the_packed_twin`

**RESTOREFILE-2** **— Riportare un file dove ora c'è una cartella cancella il file marcato locale che è dentro** · fase 5 · S
- **Si perde**: le modifiche al file marcato *Assume Unchanged* o *Skip Worktree* (di solito impostazioni della macchina), anche col Cestino acceso e senza domanda. Nessun recupero.
- **Passi**: `config` era un file e ora è una cartella con dentro il file marcato; dal vecchio commit, *Restore This Version* di `config` · **probabilità** bassa: tre condizioni insieme
- **git**: uguale, ma la guida promette domanda e Cestino · **0.34.1**: sì · **Dove**: `ops/restore.rs:113`, `ops/working_tree_guard.rs:1244`
- **Correzione**: contare i file marcati sotto la cartella nella domanda e nel Cestino · **Prova**: `prove/restorefile/e2e_caccia_restorefile.rs`, test `caccia_restorefile__u5_a_marked_file_under_the_folder_is_named`

**RESTOREFILE-W2** **— Solo Windows: riportare la versione di prima di una rinomina di maiuscole butta la modifica** · fase 5¹ · S
- **Si perde**: la modifica non ancora in un commit. Nessuna domanda, e non finisce nel Cestino anche se è acceso. Nessun recupero.
- **Passi**: `Readme.txt` rinominato `readme.txt` nella storia, si modifica, poi *Restore This Version* di una versione di prima · **probabilità** non stimata: serve una rinomina di sole maiuscole
- **git**: uguale, ma CtrlGit promette di chiedere · **0.34.1**: non provato (stesso codice) · **Dove**: `ops/restore.rs:50`, `ui/app/restore_file.rs:43`
- **Correzione**: su questi dischi confrontare i nomi senza maiuscole · **Prova**: `prove/windows/verifica_w/caccia_vw.rs`, test `k1_an_old_version_over_an_edit_after_a_rename_by_case` (finestra letta, non cliccata)

**SOTTOMODULI2-1** **— Con `submodule.recurse=true` merge o pull rifiutati, *Abort* e *Skip* cancellano il lavoro nei sottomoduli** · fase 5¹ · S
- **Si perde**: le modifiche ai file tracciati di ogni sottomodulo, anche annidato. Nessun recupero. Col merge rifiutato anche quelle in stage: le trova solo `git fsck`, non detto. I file nuovi restano.
- **Passi**: modifica in un sottomodulo, poi un *Merge* o *Pull* che git rifiuta, o *Abort* o *Skip commit* a un conflitto · **probabilità** nulla di fabbrica; media con quella chiave accesa e un sottomodulo modificato
- **git**: uguale; il merge rifiutato dalla 2.39.5 · **0.34.1**: sì · **Dove**: `ops/replay.rs:11`, `ops/pull_steps.rs:162`, `ops/operation.rs:1286` e `:1507`
- **Correzione**: passare `-c submodule.recurse=false` a questi comandi, provata · **Prova**: `prove/sottomoduli2/caccia_sottomoduli2.rs`, test `perde_1a_a_refused_merge_wipes_the_submodule_with_recurse`

**WINDOWS-W1** **— *Stash* cancella un file nuovo con un nome che git rifiuta (su Windows `aux.h`) e dice fatto** · fase 5¹ · S
- **Si perde**: il contenuto del file. Non è nello stash, nel Cestino o in *Lost Commits*. L'autostash del checkout dice anche, a torto, che è nello stash. Nessun recupero.
- **Passi**: un file nuovo `aux.h`, `com1.log` o `prn.c`, poi *Stash*, o un checkout con autostash · **probabilità** bassa: nomi rari; su Linux ancora di più
- **git**: uguale nella perdita, ma stampa *Ignoring path aux.h* · **0.34.1**: non provato (stesso codice) · **Dove**: `ops/stash.rs:14`, `ops/working_tree_guard.rs:4541`
- **Correzione**: nominarli in *Stash Would Delete Files*; l'autostash rifiuta · **Prova**: `prove/windows/windows/caccia_windows2.rs`, test `a1_a_new_file_with_a_reserved_name_survives_a_stash`

### Fase 6: worktree e commit senza nome

**BIGREPO-3** **— *Remove Worktree* senza `--force` cancella un file non tracciato che git non vede** · fase 6¹ · S
- **Si perde**: i file non tracciati del worktree nascosti dalla cache di git non aggiornata. La barra dice *Removed worktree*, il Cestino è vuoto. Nessun recupero.
- **Passi**: `core.untrackedCache` acceso, un programma rimette la data della cartella, *Remove Worktree* senza la casella · **probabilità** bassa: su Linux serve anche `core.trustctime=false`
- **git**: uguale; su Windows non è provato, e se lì git rifiuta il difetto è basso · **0.34.1**: sì · **Dove**: `ops/worktree.rs:251`, `git/exec.rs:2149`
- **Correzione**: spegnere quella cache per questo comando e correggere la guida · **Prova**: `prove/bigrepo/caccia_bigrepo.rs`, test `difetto_worktree_remove_trusts_a_stale_untracked_cache`

**CHECKOUT-8** (anche PICKAPPLY-8, OPERATION-7) **— Passando a un ramo, o finendo un bisect, i commit fatti senza ramo spariscono dal grafo e niente lo dice** · fase 6 · S
- **Si perde**: niente subito, ma restano solo nel reflog; *Find Lost Commits* non li elenca. *Undo* li riporta solo subito dopo; dopo *Good* e poi *Stop Bisect* resta la vista *Reflog*. Non è detto.
- **Passi**: estrarre un commit o un tag, fare commit, doppio clic su `main`; o un commit durante un bisect, poi *Good* o *Stop Bisect* · **probabilità** media; medio-bassa nel bisect
- **git**: diverso: avvisa e dà il comando, qui solo nella *Git Console*; dopo un *good* tace anche lui · **0.34.1**: sì · **Dove**: `ops/partial.rs:273`, `git/exec.rs:27`, `bisect.rs:127`
- **Correzione**: dirlo nella barra, anche dopo *Good* e *Bad*, con il modo di riaverli · **Prova**: `prove/checkout/e2e_caccia_checkout.rs`, test `caccia_u4_leaving_commits_on_no_branch`

**DOMANDE-1** **— *No lost commits* è falso dopo aver cancellato un tag annotato** · fase 6¹ · S
- **Si perde**: i commit che solo quel tag teneva, quando git ripulisce. Prima si recuperano con `git fsck` e `git tag <nome> <id>`, ma CtrlGit non lo dice.
- **Passi**: *Delete Tag…* di un tag annotato, *Delete tag*, poi *Find Lost Commits* · **probabilità** medio-bassa: i commit non devono essere in un ramo né in un reflog
- **git**: diverso: `git fsck` nomina il tag perso · **0.34.1**: sì · **Dove**: `ops/lost.rs:68`, `ui/app/reflog_view.rs:271`
- **Correzione**: cercare anche i tag persi e dire nella domanda quanti commit restano senza nome · **Prova**: `prove/domande/ui_caccia_domande.rs`, test `caccia_domande__a_deleted_archive_tag_and_no_lost_commits`

**REFS-3** **— *Clean Up Branches* e *Delete Branch* tolgono un ramo dicendo che i suoi commit sono altrove** · fase 6 · S-M
- **Si perde**: l'unico nome dei commit del ramo, una volta passati a un altro ramo. Tornano con Undo subito dopo il checkout, poi dal *Reflog*. Non è detto.
- **Passi**: *Check Out Commit (Detached HEAD)* in cima a `feat`, *Clean Up Branches…*, *Delete 1 Branch*, doppio clic su `main` · **probabilità** medio-bassa: ramo mai inviato, HEAD staccato lì
- **git**: cancella anche lui, ma mostra l'id e avvisa al checkout dopo · **0.34.1**: sì · **Dove**: `ops/branch.rs:1331`, `ui/app/branch_tools.rs:183`
- **Correzione**: con HEAD staccato, dire unito solo un ramo i cui commit sono in un altro ramo o tag · **Prova**: `prove/refs/e2e_caccia_refs.rs`, test `caccia_refs3_clean_up_on_a_detached_head`

**REFS-4** **— *Delete Branch* tace che i commit restano solo in `origin/feat`, che il fetch poi toglie** · fase 6 · S
- **Si perde**: il nome di commit che non sono in altri rami. Undo fallisce. Si ritrovano nel *Reflog* se il ramo era stato estratto qui. Non è detto.
- **Passi**: ramo già tolto dal server, *Delete Branch…* prima di un fetch, poi il fetch automatico · **probabilità** media; lavoro vero perso solo se la richiesta è stata chiusa senza fusione
- **git**: diverso: avvisa e di fabbrica non toglie `origin/feat`; qui l'avviso è solo nella *Git Console* · **0.34.1**: sì · **Dove**: `ops/branch.rs:1051`, `ui/app.rs:511`
- **Correzione**: dire nella barra l'id e che i commit sono solo in `origin/feat` · **Prova**: `prove/refs/e2e_caccia_refs.rs`, test `caccia_refs4_delete_a_pushed_branch_the_server_no_longer_has`

**SUBMODULE-1** **— *Update* di un sottomodulo lascia su nessun ramo i commit fatti dentro, e non lo dice** · fase 6 · M
- **Si perde**: niente subito, ma i commit restano solo nel reflog del sottomodulo. Tornano aprendolo: Undo subito dopo, poi *Reflog*. Non è detto.
- **Passi**: *Open This Submodule*, un commit, ritorno al padre, *Update lib* dal menu della riga (o *Update All*) · **probabilità** alta per chi fa commit nei sottomoduli, di norma senza ramo
- **git**: uguale, tace anche `git submodule update` · **0.34.1**: sì · **Dove**: `ops/working_tree_guard.rs:5968`, `ui/app/actions.rs:2784`
- **Correzione**: prima di *Update*, contare quei commit e chiedere o rifiutare · **Prova**: `prove/submodule/caccia_submodule_ui.rs`, test `perde_01_e2e_update_lib_leaves_my_commit_unsaid`

**SUBMODULE-4** **— *Also delete its clone* rompe i worktree collegati del sottomodulo senza nominarli** · fase 6 · S-M
- **Si perde**: stage e HEAD di quei worktree (i file restano su disco), rami e stash del sottomodulo. Col Cestino acceso torna tutto rimettendo a posto il clone, non detto. Se è spento, nessun recupero.
- **Passi**: *Delete This Submodule…*, spuntare *Also delete its clone*, *Delete Submodule* · **probabilità** bassa: serve un worktree fatto dal sottomodulo
- **git**: non ha questo comando · **0.34.1**: sì · **Dove**: `ops/submodule.rs:3609`, `ui/app/submodules.rs:1787`
- **Correzione**: rifiutare se ci sono worktree collegati; contare commit e stash nella domanda · **Prova**: `prove/submodule/caccia_submodule_ui.rs`, test `perde_05_e2e_also_delete_its_clone_does_not_name_the_linked_worktree`

**WORKTREE-2** **— *Remove Worktree* senza `--force` porta via i commit su nessun ramo e non lo dice** · fase 6 · S
- **Si perde**: il nome dei commit fatti senza ramo o rifatti in un rebase fermo. *Find Lost Commits* li trova finché git non ripulisce, ma niente lo dice. Undo annulla altro.
- **Passi**: *Add Worktree* di un tag, un commit lì, *Remove This Worktree…*, *Remove Worktree* senza la casella · **probabilità** medio-bassa: serve un worktree senza ramo o un rebase fermo
- **git**: uguale, tace anche lui · **0.34.1**: sì · **Dove**: `ui/app/submodules.rs:2132`, `ops/worktree.rs:299`
- **Correzione**: dire nel dialogo quanti commit restano senza nome e se c'è un rebase in corso · **Prova**: `prove/worktree/e2e_caccia_worktree.rs`, test `e2e_caccia_wt_staccato_e_ignorati`

**WORKTREE-3** **— *Remove Worktree* senza `--force` cancella file ignorati e modifiche marcate locali** · fase 6 · S-M
- **Si perde**: `.env` e altri file ignorati, un clone in una cartella ignorata coi suoi commit, le modifiche *Assume Unchanged* / *Skip Worktree*. Niente va nel Cestino: nessun recupero.
- **Passi**: *Remove This Worktree…*, *Remove Worktree* senza la casella; il dialogo dice solo *Its folder is deleted* · **probabilità** media per i file ignorati, bassa per il resto
- **git**: uguale · **0.34.1**: sì · **Dove**: `ui/app/submodules.rs:2132`, `ops/worktree.rs:251`
- **Correzione**: nominarli nel dialogo, come fa *Delete This Submodule…* · **Prova**: `prove/worktree/caccia_worktree.rs`, test `perde_ignorati_e_repository_annidato_ignorato_senza_force`

**WORKTREE-4** **— *Remove Worktree* cancella file nuovi mai in stage, senza *--force*, se git non li mostra** · fase 6 · S
- **Si perde**: i file nuovi mai messi in stage, senza domanda e contro ciò che dicono finestra e guida. Neanche la lista di CtrlGit li mostra. Nessun recupero.
- **Passi**: con `status.showUntrackedFiles=no`, *Remove Worktree…*, casella *--force* spenta, *Remove Worktree* · **probabilità** bassa: impostazione rara, usata sui repository enormi
- **git**: uguale, ma CtrlGit promette il contrario · **0.34.1**: sì · **Dove**: `ops/worktree.rs:251`
- **Correzione**: passare `-c status.showUntrackedFiles=normal` al comando: così git rifiuta (provato) · **Prova**: `prove/worktree/e2e_caccia_worktree.rs`, test `e2e_caccia_wt_non_tracciati`

**WORKTREE-5** **— *Could not remove worktree* appare quando i file sono già stati cancellati** · fase 6 · S
- **Si perde**: solo la cartella che si voleva togliere, ma il messaggio è falso: file e `.git` non ci sono più, git ha dimenticato il worktree. Il ramo spuntato resta, e non è detto. Nessun recupero.
- **Passi**: *Remove Worktree…* con un terminale nella cartella o un suo file aperto (Windows) · **probabilità** alta su Windows, caso di tutti i giorni; bassa su Linux: serve una cartella di sola lettura
- **git**: uguale, stesso errore dopo aver cancellato · **0.34.1**: sì (provato su Linux) · **Dove**: `ops/worktree.rs:332`
- **Correzione**: dopo un errore, se il worktree non è più in elenco dire che è tolto e che cosa resta su disco · **Prova**: `prove/worktree/e2e_caccia_worktree.rs`, test `e2e_caccia_wt_a_meta`

**WORKTREE-6** **— *Prune Worktrees* non chiede nulla per un worktree solo spostato o su un disco staccato** · fase 6 · S-M
- **Si perde**: i commit su nessun ramo, le versioni solo in stage e i commit fatti nei suoi sottomoduli, questi senza recupero. I file restano, ma la cartella non è più un repository.
- **Passi**: rinominare la cartella (o staccare il disco), menu della riga → *Prune Worktrees* · **probabilità** medio-bassa: stato insolito, ma il menu offre solo quella voce e basta un clic
- **git**: uguale; prima del prune `git worktree repair` rimette tutto, ma l'app non lo dice · **0.34.1**: sì · **Dove**: `ui/app/actions.rs:537`, `ops/worktree.rs:282`
- **Correzione**: una domanda che nomina i worktree e ciò che si perde, e indica *repair* · **Prova**: `prove/worktree/e2e_caccia_worktree.rs`, test `e2e_caccia_wt_prune`

### Fase 7: messaggi scritti

**DOMANDE-5** (anche CHIUSURA-4) **— *Quit when finished* chiude CtrlGit anche se commit o push sono rifiutati, e non lo dice** · fase 7¹ · S
- **Si perde**: nessun contenuto, solo la notizia: si crede fatto un commit o un push che non c'è. Le modifiche restano e il messaggio è in *Git: Use a Previous Commit Message…*, ma non è detto.
- **Passi**: *Commit* con un hook lento (o *Push*), chiudere la finestra, *Quit when finished*; il comando è rifiutato · **probabilità** medio-bassa: hook lenti, a fine giornata
- **git**: non c'entra · **0.34.1**: non provato (stesso codice) · **Dove**: `ui/app/repo_tabs.rs:499`, `ui/app/dialog_runs.rs:221`
- **Correzione**: se l'azione fallisce o si ferma a metà, restare aperti e mostrare l'errore · **Prova**: `prove/domande/ui_caccia_domande.rs`, test `caccia_domande__quit_when_finished_and_the_commit_is_refused`

**OPERATION-5** (anche ALTRUI-4) **— Il messaggio del merge scritto nel pannello sparisce se *Commit and Merge* è rifiutato** · fase 7 · S
- **Si perde**: il messaggio: torna quello di git, e *Continue without hooks*, offerto lì, usa quello. Un clic nel campo e `Ctrl+Z` lo riportano se ci si era fermati un secondo dopo l'ultimo tasto: non è detto.
- **Passi**: merge in conflitto risolto, scrivere il messaggio, *Commit and Merge*; un hook rifiuta, c'è un lock o manca l'identità · **probabilità** media: un hook che rifiuta è normale
- **git**: uguale con lo stesso comando; il commit normale di CtrlGit invece rimette il testo · **0.34.1**: sì · **Dove**: `ui/app/conflicts.rs:519`, `ops/operation.rs:654`
- **Correzione**: se il comando fallisce, lasciare nel campo il testo scritto · **Prova**: `prove/operation/e2e_caccia_operation.rs`, test `op5_a_merge_message_refused_by_a_hook_is_lost`

**OPERATION-6** **— Il fetch automatico cancella il messaggio che si sta scrivendo per un merge o un rebase fermo** · fase 7 · S
- **Si perde**: il messaggio in corso, sostituito da quello di git mentre lo si scrive. La barra dice solo *Repository refreshed*. Recupero: le prove non lo dicono. Succede anche rinominando un ramo, cancellando quello in fusione o al primo push.
- **Passi**: *Pull (merge)* o rebase su `origin/main` fermo su un conflitto; si scrive; il fetch (ogni 5 minuti di fabbrica) porta un commit · **probabilità** media: un collega deve pubblicare in quei minuti
- **git**: non c'entra · **0.34.1**: sì · **Dove**: `ui/inspector/operation_panel.rs:197`, `ui/app/conflicts.rs:316`
- **Correzione**: non legare il testo ai nomi dei rami, che cambiano quando il fetch li sposta · **Prova**: `prove/operation/e2e_verifica_operation.rs`, test `v6_the_real_background_fetch_empties_the_message`

**SETTINGS-1** (anche UIRACE-4) **— Il messaggio di commit che si sta scrivendo si perde chiudendo scheda o CtrlGit, senza domanda** · fase 7 · S
- **Si perde**: sommario e descrizione non ancora in un commit; file e stage restano. Nessun recupero: il testo non è in nessun file né nella cronologia dei messaggi. Anche con *Remove from CtrlGit*.
- **Passi**: scrivere il messaggio, poi × della scheda, `Ctrl+W` fuori dal campo, `Ctrl+Q` o chiusura della finestra · **probabilità** alta: gesto normale, ma di solito il testo è breve
- **git**: nessun equivalente esatto · **0.34.1**: sì · **Dove**: `ui/app/repo_tabs.rs:393` e `:215`. Deciso il 14/12 solo per la scheda, che riparte vuota; per l'uscita no.
- **Correzione**: metterlo nella cronologia, senza domanda (consiglio del piano, da decidere) · **Prova**: `prove/settings/caccia_settings_e2e.rs`, test `quit_with_a_commit_message_being_written_asks_or_keeps_it`

### Fase 8: lo strumento di merge

**CONFLICT-3** **— *Take all of A* o *B* non dà quel lato intero se il testo ha righe simili ai marcatori** · fase 8 · M
- **Si perde**: righe del lato scelto, o entrano pezzi dell'altro; l'app dice *Resolved*. *Restart Conflicts* ridà il conflitto (non è detto), ma lo strumento sbaglia di nuovo: si esce solo a mano.
- **Passi**: conflitto con un titolo sottolineato da sette `=`, *Take all of B*, *Save and mark resolved* · **probabilità** medio-bassa: titoli come *License* o *Install* sono comuni in Markdown e RST
- **git**: diverso: `git checkout --ours` e `--theirs` danno il lato intero · **0.34.1**: sì · **Dove**: `conflict_text.rs:47` e `:208-232`
- **Correzione**: rifare il testo dalle tre versioni di git e confrontarlo col file, prima di leggerlo a righe · **Prova**: `prove/conflict/caccia_conflict_e2e.rs`, test `e11_all_of_a_with_a_heading_underline_is_side_a`

**CONFLICT-4** (anche STAGELINES-6) **— *Stage All Changes* dà per risolti i file in conflitto e butta le scelte non salvate** · fase 8 · S-M
- **Si perde**: scelte e testo non salvati nello strumento di merge, senza recupero. I marcatori vanno in stage; li rimette *Restart Conflicts*, che però manca dopo uno stash applicato dal terminale.
- **Passi**: conflitto aperto con scelte non salvate, palette → *Git: Stage All Changes* (o menu della riga `// WIP` del grafo) · **probabilità** medio-bassa: *Stage all* del pannello non prende i conflitti
- **git**: uguale (`git add -A`), ma lì non ci sono scelte da perdere · **0.34.1**: non provato (stesso codice) · **Dove**: `ui/app/working_changes.rs:67-92`, `ui/app/actions.rs:1165`
- **Correzione**: lasciare fuori i file in conflitto, o chiedere come *Mark resolved* · **Prova**: `prove/conflict/caccia_conflict_e2e.rs`, test `e06_stage_all_asks_before_staging_conflict_markers`

**CONFLICT-6** **— *Mark all resolved* mette in stage il file su disco e butta il testo non salvato** · fase 8 · S
- **Si perde**: scelte e testo non salvati nello strumento di merge; la barra dice *Marked 1 file(s) as resolved*. Nessun recupero: il testo non è da nessuna parte.
- **Passi**: file già senza marcatori su disco (risolto altrove o da git), scrivere nell'Output, *Mark all resolved* · **probabilità** bassa: coi marcatori c'è una domanda, che però non nomina il testo
- **git**: non c'entra · **0.34.1**: non provato (stesso codice) · **Dove**: `ui/app/conflicts.rs:560-576` e `:1109`
- **Correzione**: saltare quel file e dire che le sue scelte non sono salvate · **Prova**: `prove/conflict/caccia_conflict_e2e.rs`, test `e05_mark_all_resolved_does_not_drop_the_output_not_saved`

**CONFLICT-14** **— Un file cifrato in conflitto è detto cambiato da altri, e *Save* lascia fuori il lato B** · fase 8 · S-M
- **Si perde**: le modifiche di B, fuori dal merge (restano sul suo ramo). Con *Take all of B* il file in chiaro diventa testo cifrato rovinato, e l'app dice *Resolved*. Dopo A *Restart Conflicts* non è offerto.
- **Passi**: conflitto su un file cifrato da un filtro di git, aprirlo, *Save and mark resolved* · **probabilità** bassa: solo repository con questi file, ma lì è il caso normale
- **git**: diverso: dice *Cannot merge binary files* e lascia il conflitto · **0.34.1**: non provato (stesso codice) · **Dove**: `ui/inspector/conflict_merge/state.rs:43-52`
- **Correzione**: confrontare il file passando dal filtro e offrire solo i due lati interi · **Prova**: `prove/conflict/caccia_conflict_e2e.rs`, test `e13_an_encrypted_file_git_left_as_side_a_is_not_said_changed`

**DOMANDE-6** **— Dopo *Quit when finished* il lavoro fatto nell'attesa si perde, anche se poi si risponde *Stay*** · fase 8¹ · S
- **Si perde**: le scelte non salvate nello strumento di merge e il testo scritto nell'editor. Nessun recupero.
- **Passi**: *Quit when finished* durante un'azione lunga, continuare a lavorare; finita l'azione la finestra si chiude · **probabilità** bassa: serve lavorare dopo aver chiesto di uscire
- **git**: non c'entra · **0.34.1**: sì (col testo dell'editor) · **Dove**: `ui/app/repo_tabs.rs:499-503`
- **Correzione**: *Stay* ritira la richiesta, e prima di chiudere si ricontrolla; va con DOMANDE-5 · **Prova**: `prove/domande/ui_caccia_domande.rs`, test `caccia_domande__quit_when_finished_and_work_begun_meanwhile`

**GIORNATA-1** **— Dopo un *Pull* in conflitto con le proprie modifiche, il merge tool le chiama *Incoming (theirs)*** · fase 8¹ · S
- **Si perde**: niente per sempre. Chi si fida del nome tiene il lato sbagliato e le sue modifiche escono dal file. Restano nello stash *autostash*, visibile in STASHES; dopo un *Pull* nessuna frase lo dice.
- **Passi**: modificare una riga cambiata anche da un collega, *Pull*; anche con *Drop* e cherry-pick, dove però la barra nomina lo stash · **probabilità** alta per il nome falso, più bassa per l'errore: i due testi si vedono
- **git**: diverso, scrive *Stashed changes* nel file · **0.34.1**: sì · **Dove**: `ui/app.rs:6931`, `ui/inspector/conflict_merge/state.rs:82`
- **Correzione**: dare al lato il nome dello stash con lo stesso contenuto, insieme a MERGEPULL-3 · **Prova**: `prove/giornata/caccia_giornata.rs`, test `giornata_1_the_side_with_my_changes_is_not_called_theirs_after_a_pull`

**LFS-8** **— Lo strumento di merge salva il puntatore LFS al posto del file e dice *Resolved*** · fase 8¹ · M
- **Si perde**: il file su disco diventa un testo di tre righe: lo rimette *Pull LFS Files*. Coi due lati insieme il commit contiene un testo inutile; i due contenuti restano nei due commit. Non è detto.
- **Passi**: merge con lo stesso file LFS cambiato di qua e di là, *Take all of A* (o *B*, o tutti e due), *Save and mark resolved* · **probabilità** media fra chi ha conflitti su file LFS
- **git**: diverso: `git checkout --ours` scrive il contenuto · **0.34.1**: sì · **Dove**: `ops/conflict.rs:355` e `:772`
- **Correzione**: per i file LFS offrire solo le versioni intere, come per un binario · **Prova**: `prove/lfs/e2e_caccia_lfs.rs`, test `caccia_lfs_4_the_merge_tool_saves_the_pointer_as_the_file`

**SOTTOMODULI2-7** **— Sottomodulo eliminato dall'altro ramo e spostato qui: *All conflicts resolved*, ma il conflitto c'è** · fase 8¹ · S
- **Si perde**: nessun file. La finestra non fa scegliere l'eliminazione. Con *Stage all* e *Commit and Merge* il sottomodulo resta registrato senza `.gitmodules`, e chi clona non può scaricarlo.
- **Passi**: un ramo elimina il sottomodulo, `main` ne registra un altro commit, *Merge*: *Conflicted Files (0)* · **probabilità** bassa-media per chi usa i sottomoduli; succede sempre, con le impostazioni di fabbrica
- **git**: diverso, `git status` mostra il conflitto · **0.34.1**: sì · **Dove**: `git/inproc.rs:2595`, `git/parse.rs:148`
- **Correzione**: non cambiare la lettera delle righe in conflitto; una riga, provata · **Prova**: `prove/sottomoduli2/e2e_caccia_sottomoduli2.rs`, test `caccia_sm2_conflict_not_listed`

### Fase 9: file ignorati

**DOMANDE-4** **— *Put Back* dice che tutto è com'era, ma un file ignorato ha il testo dell'altro ramo** · fase 9¹ · S
- **Si perde**: il contenuto del file ignorato (`.env`), e l'app dice *'main' is as it was before the checkout*. Nessun recupero. Che il checkout lo riscriva è noto e cambia con la fase 9: nuova è la frase falsa.
- **Passi**: checkout lungo, *Cancel*, finestra *Checkout Cancelled*, *Put Back 'main'* · **probabilità** bassa: checkout annullato e file ignorato qui ma tracciato nell'altro ramo
- **git**: perde lo stesso contenuto, ma non promette niente · **0.34.1**: sì · **Dove**: `ui/app/half_done.rs:90` e `:292`
- **Correzione**: nominare i file ignorati forse riscritti, o dire solo che sono tornati i file scritti da git · **Prova**: `prove/domande/ui_caccia_domande.rs`, test `caccia_domande__put_back_says_as_it_was`

**MERGEPULL-4** **— Pull, merge e fast-forward sovrascrivono un file ignorato (`.env`) senza domanda** · fase 9 · M (S per i soli testi)
- **Si perde**: il contenuto del file ignorato, o tutta la cartella ignorata dove il commit in arrivo ha un file. Nessun recupero: Cestino vuoto. Le schede dicono *nothing is thrown away*, falso.
- **Passi**: `.env` ignorato qui, qualcuno lo mette in un commit; *Pull*, *Merge 'theirs' into 'main'* o *Fast-forward 'main' to 'theirs'* · **probabilità** bassa: serve un commit così, ma è un errore classico
- **git**: uguale, in silenzio · **0.34.1**: sì (pull provato; merge e fast-forward: stesso codice) · **Dove**: `ops/remote.rs:881`, `ops/replay.rs:13`
- **Correzione**: chiedere, nominando i file ignorati che stanno per essere riscritti · **Prova**: `prove/mergepull/caccia_mergepull_e2e.rs`, test `e2e_mp_an_ignored_file_a_pull_writes_over_is_named`

**PICKAPPLY-1** **— Un bisect cancella il file ignorato (`.env`) che i commit vecchi tracciavano** · fase 9 · M (S per la sola domanda)
- **Si perde**: il file ignorato, o la cartella ignorata dove un commit vecchio ha un file. L'app dice solo *Bisect finished*. Nessun recupero: `Ctrl+Z` rimette la versione vecchia, non quella dell'utente.
- **Passi**: *Start Bisect: It Worked Here* su un commit vecchio, risposte, *Stop Bisect* o *Finish* · **probabilità** bassa: git deve provare un commit di quando il file era tracciato
- **git**: uguale; nel rebase però CtrlGit quel file lo mette da parte · **0.34.1**: sì · **Dove**: `bisect.rs:84` e `:127`
- **Correzione**: mettere da parte quei file prima di partire e rimetterli alla fine; o almeno chiedere · **Prova**: `prove/pickapply/caccia_pickapply_e2e.rs`, test `e2e_pk_a_bisect_gives_the_ignored_env_back`

**PICKAPPLY-2** **— Revert, cherry-pick e *Apply as Commit* scrivono sopra un file ignorato senza domanda** · fase 9 · M (S per i soli testi)
- **Si perde**: il contenuto del file ignorato, sostituito da quello del commit o della patch, senza che l'app lo nomini. Nessun recupero.
- **Passi**: *Revert* del commit che ha tolto `.env` da git, *Cherry-Pick* di uno che lo aggiunge, o *Apply as Commit* anche se *Test* dice che non si applica · **probabilità** bassa: storia particolare
- **git**: uguale (senza `--3way`, `git am` rifiuta) · **0.34.1**: sì · **Dove**: `ops/replay.rs:420`, `ops/patch.rs:1205`
- **Correzione**: la stessa domanda di MERGEPULL-4, una per tutta la famiglia · **Prova**: `prove/pickapply/caccia_pickapply_e2e.rs`, test `e2e_pk_a_revert_leaves_the_ignored_env`

**REBASE-3** **— *Drop Commit* dell'ultimo commit sovrascrive un file ignorato, e *Undo* poi lo cancella** · fase 9 · S-M
- **Si perde**: il contenuto del file ignorato già al drop; *Undo* toglie poi anche la versione vecchia. Nessun recupero: né Cestino né stash. La domanda dice solo *Undo puts it back*.
- **Passi**: l'ultimo commit ha tolto `config.env` da git, il file è cambiato da allora; *Drop Commit*, poi *Undo* · **probabilità** bassa: serve proprio quel commit
- **git**: uguale (`git reset --keep`), ma la guida dice che il drop rifiuta · **0.34.1**: sì · **Dove**: `interactive_rebase.rs:915-921`
- **Correzione**: nominare quei file nella domanda e mandarli nel Cestino · **Prova**: `prove/rebase/caccia_rebase_e2e.rs`, test `e07_dropping_the_commit_that_untracked_a_file_names_or_keeps_the_ignored_file`

**STASHAPPLY-4** **— *Pop* e *Apply* scrivono sopra un file ignorato, o cancellano una cartella ignorata, senza dirlo** · fase 9 · S
- **Si perde**: il file ignorato di oggi (`.env`, `conf.local`), o un'intera cartella ignorata, dove lo stash aggiunge un file. La barra dice *Pop stash completed*. Niente Cestino, nessun recupero. Basta un file tracciato sul ramo dello stash e ignorato qui.
- **Passi**: file nuovo in stage, *Stash*, il nome va in `.gitignore`, il file è riscritto, *Pop*; o *Pop* su un ramo dove il file è ignorato · **probabilità** bassa: lo stesso nome deve essere diventato ignorato
- **git**: uguale e muto, ma la scheda dice che git rifiuta di sovrascrivere · **0.34.1**: sì · **Dove**: `ops/stash.rs:251` e `:608`
- **Correzione**: la collisione è già letta: chiedere, o mandare il file nel Cestino; almeno correggere scheda e guida · **Prova**: `prove/stashapply/e2e_caccia_stashapply.rs`, test `caccia_sa_pop_a_meta_e_sopra_un_ignorato`

**UNDO-2** **— *Undo* di un reset o di un drop scrive sopra un file che ora è ignorato, come `.env`** · fase 9 · M
- **Si perde**: il contenuto di oggi del file ignorato, se il commit tolto lo conteneva; o una cartella ignorata dove quel commit ha un file. La barra dice *Undid the reset*. Niente Cestino, nessun recupero.
- **Passi**: `.env` committato per errore, *Mixed Reset* al commit prima, `.env` in `.gitignore`, modificarlo, *Undo* · **probabilità** medio-bassa: serve *Undo* prima del commit seguente
- **git**: `git reset --keep` uguale, `git reset` misto no; la guida promette un rifiuto · **0.34.1**: sì · **Dove**: `ops/undo.rs:589` e `:86`
- **Correzione**: chiedere, con il nome del file, e metterlo nel Cestino, come deciso il 24/12 · **Prova**: `prove/undo/e2e_caccia_undo.rs`, test `caccia_undo_button_after_a_mixed_reset_keeps_an_ignored_file`

### Fase 10: versioni solo in stage e testo tolto dai filtri

**CHECKOUT-5** **— L'autostash del cambio di ramo butta ciò che un filtro di git toglie, come gli output di un notebook** · fase 10 · M
- **Si perde**: il testo tolto dal filtro (output, righe locali), nei file modificati e non tracciati, anche estranei al cambio di ramo. La barra dice *stashed and applied again*. Nessun recupero.
- **Passi**: filtro come `nbstripout`, notebook eseguito, una modifica che blocca il cambio, doppio clic sul ramo: nessuna domanda · **probabilità** alta per chi ha un filtro così, che è una minoranza
- **git**: diverso, `git checkout` rifiuta e non tocca niente; `git stash` toglie lo stesso testo · **0.34.1**: sì · **Dove**: `ops/branch.rs:477`, `ops/working_tree_guard.rs:4286`
- **Correzione**: se il filtro cambierebbe un file da mettere da parte, rifiutare il cambio di ramo · **Prova**: `prove/checkout/verifica/caccia_vc.rs`, test `caccia_vc5_filter`

**CHECKOUT-7** (anche CONFIGURAZIONI-3) **— L'autostash del cambio di ramo può svuotare lo stage e dire che le modifiche sono tornate** · fase 10 · S-M
- **Si perde**: la scelta di che cosa committare e la versione che era solo in stage. Il file su disco resta. Recupero: *Find dropped stashes*, finché git non pulisce; non è detto. *Undo* rifiuta.
- **Passi**: righe in stage, altre modifiche allo stesso file, doppio clic su un ramo che cambia righe vicine · **probabilità** media fra chi mette in stage a pezzi
- **git**: diverso, `git stash pop --index` si ferma e tiene lo stash · **0.34.1**: sì · **Dove**: `ops/branch.rs:944`
- **Correzione**: se lo stage non torna, tenere lo stash e dirlo; scheda e guida promettono che torna · **Prova**: `prove/checkout/e2e_caccia_checkout.rs`, test `caccia_u5_staged_only_version`

**DISCARD-3** **— *Discard* promette il Cestino, ma ciò che un filtro di git toglie dal file è perso per sempre** · fase 10 · S-M
- **Si perde**: ciò che il filtro tiene fuori dai commit: output di un notebook, la password vera in un file di configurazione. La domanda dice *go to the Trash*, ma nel Cestino non c'è. Nessun recupero.
- **Passi**: cambiare solo la parte filtrata, ↺ (*Discard*) sulla riga o *Discard all*, conferma · **probabilità** media fra chi usa questi filtri: il diff vuoto invita a scartare; nulla per gli altri
- **git**: uguale nello scrivere sopra, ma non promette un Cestino · **0.34.1**: sì · **Dove**: `ops/working_tree_guard.rs:574`, `ops/index.rs:1099`
- **Correzione**: leggere con `-c diff.autoRefreshIndex=false`: provato, va nel Cestino · **Prova**: `prove/discard/ui_e2e_caccia_discard.rs`, test `e2e_caccia_a_row_whose_filter_strips_the_change_goes_to_the_bin`

**FUZZFILES-3** **— Un *Branch from Stash…* rifiutato svuota lo stage** · fase 10¹ · S
- **Si perde**: la scelta di che cosa era in stage e la versione in stage diversa dal file. I file su disco e lo stash restano. Recupero: solo `git fsck`, non detto; *Find dropped stashes* non la trova.
- **Passi**: qualcosa in stage, uno stash che ha anche lui una parte in stage, *Branch from Stash…*, *Create Branch*: errore *Index was not unstashed* · **probabilità** non stimata: serve lo stage pieno da entrambe le parti
- **git**: uguale · **0.34.1**: sì · **Dove**: `ops/stash.rs:1316`, `ui/app/prompt_modal.rs:5162`
- **Correzione**: rifiutare prima di creare il ramo, se stage e stash hanno entrambi una parte in stage · **Prova** (non dalla finestra): `prove/fuzzfiles/caccia_fuzzfiles_casi.rs`, test `f4_branch_from_stash_refused`

**FUZZFILES-6** (anche SCIMMIA2-1) **— In uno sparse checkout l'autostash fa sparire un file modificato fuori dalle cartelle scelte** · fase 10¹ · S-M
- **Si perde**: la modifica di quel file: non è più su disco né nella lista, e la barra dice *stashed and applied again*. Recupero: *Find dropped stashes*, finché git non pulisce; non è detto.
- **Passi**: file tracciato fuori dalle cartelle scelte, modificato; altro in stage; doppio clic su un ramo che tocca il file in stage. Anche *Branch from Stash…* · **probabilità** non stimata: servono tre condizioni insieme
- **git**: `git stash pop --index` uguale, dalla 2.39.5 alla 2.56.1; la 2.35.8 lo tiene · **0.34.1**: sì · **Dove**: `ops/branch.rs:947`, `ops/stash.rs:1316`
- **Correzione**: dopo il ritorno dello stash, rimettere o nominare i file mancanti · **Prova**: `prove/fuzzfiles/verifica2/verifica_fuzzfiles.rs`, test `v6_checkout_autostash_staged`; dalla finestra `prove/scimmia2/`

**LFS-2** **— Con lo scaricamento LFS spento, l'autostash lascia un puntatore di tre righe al posto del file** · fase 10¹ · M
- **Si perde**: il file LFS modificato o nuovo su disco; la barra dice *applied again*. Il contenuto resta nel deposito LFS locale: si salva con un commit, ma una pulizia LFS prima del commit lo cancella per sempre.
- **Passi**: `git lfs install --skip-smudge` o `lfs.fetchexclude`, file LFS modificato, doppio clic su un ramo che git rifiuta; *Pull LFS Files* non lo rimette · **probabilità** alta con quella configurazione, nulla per gli altri
- **git**: `git checkout` rifiuta; `git stash` e `pop` fanno lo stesso danno · **0.34.1**: sì · **Dove**: `ops/branch.rs:574`
- **Correzione**: riscrivere dal deposito locale i file rimasti puntatori, o (S) nominarli · **Prova**: `prove/lfs/e2e_caccia_lfs.rs`, test `caccia_lfs_2_the_checkout_autostash_leaves_a_pointer_for_the_users_file`

**MERGEPULL-5** **— Un *Pull* con autostash, acceso di fabbrica, svuota lo stage senza dirlo** · fase 10 · S (dirlo), M (rimetterlo)
- **Si perde**: la scelta di blocchi e righe in stage, e la versione solo in stage. Il file su disco resta. Recupero: la versione è in *Find dropped stashes* come *On main: autostash*; non è detto.
- **Passi**: righe in stage, *Pull* con qualcosa da integrare, anche in altri file; *Pull (Rebase)* anche con niente da scaricare · **probabilità** alta per chi prepara un commit e poi fa pull; di solito si perde solo la scelta
- **git**: `git pull --autostash` uguale; `git pull` semplice tiene lo stage o rifiuta · **0.34.1**: sì · **Dove**: `ops/remote.rs:268`, `config.rs:548`
- **Correzione**: almeno dirlo; meglio, uno stash di CtrlGit che rimette anche lo stage · **Prova**: `prove/mergepull/caccia_mergepull.rs`, test `sync_pull__a_staged_version_of_its_own_comes_back_or_is_said`

**PICKAPPLY-10** **— *Cherry-Pick* svuota lo stage e perde la versione che era solo lì, senza dirlo** · fase 10 · S (dirlo), M (rimetterlo)
- **Si perde**: la scelta di che cosa era in stage e la versione solo in stage. Il file su disco resta. Recupero: *Find dropped stashes*, alla voce *On main: autostash*; non è detto.
- **Passi**: file in stage, poi cambiato ancora, *Cherry-Pick* di un commit che non lo tocca, *Start Cherry-Pick* · **probabilità** non stimata: basta avere qualcosa in stage perché la scelta vada persa
- **git**: diverso, `git cherry-pick` rifiuta e lascia tutto com'è · **0.34.1**: sì · **Dove**: `interactive_rebase.rs:1231`
- **Correzione**: almeno dirlo; meglio, salvare lo stage e rimetterlo. Stessa radice di MERGEPULL-5 · **Prova**: `prove/pickapply/caccia_pickapply_e2e.rs`, test `e2e_pk_a_cherry_pick_says_what_became_of_the_staged_version`

**RESET-4** **— *Hard Reset* butta ciò che un filtro di git toglie e dice *Nothing uncommitted is thrown away*** · fase 10 · M
- **Si perde**: gli output di un notebook o le righe locali tolte dal filtro: non nominati e non nel Cestino. Nessun recupero; gli output di solito si rifanno, le righe locali no.
- **Passi**: repository *Trusted* con un filtro così, notebook eseguito, *Hard Reset (Discard Changes)…*, anche sull'ultimo commit; a conferma spenta parte subito · **probabilità** medio-bassa, fra chi usa quei filtri
- **git**: uguale nello scrivere sopra, ma non afferma niente · **0.34.1**: sì · **Dove**: `ops/working_tree_guard.rs:5040`, `ui/app/prompt_modal.rs:298`
- **Correzione**: mettere quei file nel Cestino, insieme a DISCARD-3; il minimo (S) è togliere la frase falsa · **Prova**: `prove/reset/e2e_caccia_reset.rs`, test `caccia_reset__hard_over_a_file_whose_filter_leaves_something_out`

**RESTOREFILE-5** **— *Restore This Version* dice che tutto è nel Cestino, ma la versione solo in stage è persa** · fase 10 · S-M
- **Si perde**: la versione in stage diversa dall'ultimo commit e dal file. Nel Cestino va solo il file su disco, che di solito contiene già ciò che era in stage. Recupero: solo `git fsck`, non detto.
- **Passi**: file in stage, poi cambiato ancora; su un commit, clic destro sul file, *Restore This Version*, *Restore file* · **probabilità** non stimata: serve una versione in stage diversa dal disco
- **git**: uguale e muto, senza promesse · **0.34.1**: sì · **Dove**: `ops/working_tree_guard.rs:1213`, `ui/app/prompt_modal.rs:1951`
- **Correzione**: nominare la versione in stage nella domanda, come fa già *Hard Reset* · **Prova**: `prove/restorefile/ui_e2e_verifica_restorefile.rs`, test `verifica_rf__e5_staged_only_from_the_menu`

**RESTOREFILE-8** **— *Restore This Version* cancella senza domanda gli output di un notebook che un filtro nasconde** · fase 10 · M
- **Si perde**: la parte del file che il filtro toglie, se il file non è cambiato dopo l'ultimo stage. Non va nel Cestino, anche se è acceso. Nessun recupero.
- **Passi**: notebook con output appena committato, su un commit vecchio clic destro sul file, *Restore This Version*: nessuna domanda · **probabilità** non stimata: riguarda solo chi usa un filtro che toglie testo
- **git**: uguale e muto; la guida però dice che ciò che c'era è nella storia, e qui è falso · **0.34.1**: sì · **Dove**: `ops/restore.rs:50`
- **Correzione**: per i file con un filtro, confrontare il disco con ciò che git scriverebbe; insieme a DISCARD-3 · **Prova**: `prove/restorefile/ui_e2e_verifica_restorefile.rs`, test `verifica_rf__e8_notebook_outputs`

**STAGELINES-8** **— *Unstage* perde la versione solo in stage, mentre il suggerimento dice che le modifiche restano** · fase 10 · S
- **Si perde**: la versione in stage diversa dal file; per un file aggiunto e poi cancellato dal disco, l'unica copia. Recupero: solo `git fsck`, non detto.
- **Passi**: file in stage, poi cambiato ancora o cancellato dal disco; *Unstage all*, *Unstage Folder* o − sulla riga: nessuna domanda · **probabilità** media se cambiato ancora, ma spesso è voluto; bassa se cancellato
- **git**: uguale e muto · **0.34.1**: sì · **Dove**: `ops/index.rs:243`, `ui/inspector/mod.rs:2163`
- **Correzione**: chiedere se il file non è più su disco, dirlo nella barra negli altri casi · **Prova**: `prove/stagelines/verifica_stagelines_e2e.rs`, test `vs_unstage_all_button_takes_the_staged_only_versions`

**STASHAPPLY-3** (anche WINDOWS-3) **— *Stash* e poi *Pop* o *Apply* perdono la versione che era solo in stage** · fase 10 · S-M
- **Si perde**: la versione solo in stage; se il file su disco era come l'ultimo commit non torna niente. Su Windows anche il permesso di esecuzione in stage. Recupero, mai detto, in tre passi qui sotto.
- **Passi**: stage, altra modifica, *Stash*, *Pop*: *Pop stash completed*. Recupero: *Find dropped stashes*, *Restore to Stash List*, *Branch from Stash…* · **probabilità** media; bassa per la perdita totale
- **git**: uguale, salvo `stash.index=true` nei git recenti · **0.34.1**: sì · **Dove**: `ops/stash.rs:251`
- **Correzione**: provare a rimettere anche lo stage; se git rifiuta, riprovare senza e dirlo · **Prova**: `prove/stashapply/e2e_caccia_stashapply.rs`, test `caccia_sa_stash_e_pop_perdono_la_versione_solo_in_stage`

**UNDO-3** (anche REBASE-10, REFS-5) **— *Undo* di un reset o di un drop, *Drop Commit* e *Reset Local to Here* svuotano lo stage senza dirlo** · fase 10 · M
- **Si perde**: la scelta di righe e file in stage, e la versione solo in stage. Il file su disco resta. Recupero, non detto: `git fsck`; se il *Drop* è di un commit più vecchio, *Find Lost Commits and Dropped Stashes*
- **Passi**: stage, altra modifica allo stesso file, poi *Undo* di un hard reset o di un drop, *Drop Commit* o *Reset Local to Here* · **probabilità** media per la scelta di righe, bassa per una versione unica
- **git**: `git reset --keep` uguale, ma CtrlGit dice *Your uncommitted changes stay* e *Uncommitted changes are kept* · **0.34.1**: sì · **Dove**: `ops/undo.rs:86`, `interactive_rebase.rs:915`, `ops/branch.rs:372`
- **Correzione**: nominare la versione che si perde; *Undo*, che non chiede, rifiuta · **Prova**: `prove/undo/caccia_undo.rs`, test `undo_hard_reset__keeps_the_staging_area`; `prove/rebase/` `e04_`, `prove/refs/` `caccia_refs5_`

### Fase 11: ciò che non si legge è detto

**FORMATS-1** (anche STASHSAVE-1, STASHAPPLY-2, REFS-6) **— Nei repository in formato *reftable* CtrlGit crede che rami e stash non esistano: esiti falsi** · fase 11¹ · S
- **Si perde**: niente è distrutto. Il push rimanda a un commit di sottomodulo che nessun altro ha; lo stash non si vede (`git stash pop` lo ridà); i commit fatti dopo il clic su `origin/x` sono senza ramo.
- **Passi**: repository *reftable*, commit non inviato in un sottomodulo, *Push*: nessuna domanda, *Push completed* · **probabilità** bassa oggi: formato facoltativo; certa a ogni clic in un repository così
- **git**: stash e checkout diversi, funzionano; il push è muto anche lì, il merge prende il tag omonimo ma avverte · **0.34.1**: sì · **Dove**: `git/inproc.rs:134`, `ops/submodule_push.rs:60`
- **Correzione**: far leggere a git ogni repository non *files* · **Prova**: `prove/formats/caccia_formats.rs`, test `f1c_reftable__the_push_names_the_submodule_commits_not_published`

**FORMATS-9** **— Sottomodulo *reftable*: lo scarto lascia indietro i commit senza ramo e assicura che un ramo li tiene** · fase 11¹ · S
- **Si perde**: i commit fatti nel sottomodulo senza creare un ramo: escono dalla vista e nessun ramo li ha. Recupero, non detto: il reflog del sottomodulo, finché git non lo pulisce.
- **Passi**: sottomodulo *reftable*, un commit lì dentro senza ramo, poi *Discard all changes* sopra (o lo scarto della sua riga) · **probabilità** bassa: git di base non crea quel formato
- **git**: `reset --hard` non tocca il sottomodulo, `submodule update` fa uguale e tace · **0.34.1**: sì · **Dove**: `git/gitdir.rs:684`, `ops/submodule.rs:1336`
- **Correzione**: in quel formato chiedere il ramo a git, non al file `HEAD` · **Prova**: `prove/formats/caccia_formats.rs`, test `f9a_discard_all__keeps_a_reftable_submodule_with_a_commit_on_no_branch`

**STATUSREAD-2** **— Se `git status` fallisce CtrlGit mostra tutto pulito e, in un merge, butta le scelte non salvate** · fase 11 · S-M
- **Si perde**: lati scelti e testo non salvati sul conflitto, senza domanda: nessun recupero. Il file coi marcatori è intatto. Fuori da un merge è solo falso: *Working tree clean* con lavoro presente.
- **Passi**: conflitto aperto con lati scelti; il programma di un filtro (Git LFS, git-crypt) manca e un suo file cambia data: dopo 2 secondi spariscono da sole · **probabilità** bassa: guasto durante il merge
- **git**: diverso, dà errore e non dice mai pulito · **0.34.1**: sì · **Dove**: `repo.rs:768`, `ui/app/refresh.rs:670`
- **Correzione**: trattarlo come errore, tenere le scelte · **Prova**: `prove/statusread/e2e_caccia_statusread.rs`, test `caccia_statusread__a_failed_status_closes_the_merge_tool_with_its_picks` (filtro finto, non il vero LFS)

### Fase 12: ciò che la domanda mostrava

**CHIUSURA-3** **— Due worktree in due schede: il *Pop* di una cancella lo stash appena fatto nell'altra** · fase 12¹ · M
- **Si perde**: tutto lo stash dell'altra scheda, file nuovi compresi, senza messaggio. Recupero, non suggerito: *Find Lost Commits and Dropped Stashes*, poi *Restore to Stash List*, ridà tutto.
- **Passi**: *Pop Latest Stash* in una scheda; mentre git scrive i file, *Stash Changes* nell'altra. Può succedere anche fra gli autostash di due checkout · **probabilità** bassa: due worktree e un Pop che dura
- **git**: uguale · **0.34.1**: sì · **Dove**: `ui/app/repo_work.rs:24`, `ops/stash.rs:258`
- **Correzione**: uno stash alla volta per repository; *Pop* per codice · **Prova**: `prove/chiusura/core_caccia_chiusura.rs`, test `stash_pop__a_stash_made_in_another_worktree_meanwhile_stays_in_the_list`

**COMMIT-2** **— Commit con *Push* spuntato: se si cambia scheda prima della fine, il push non parte e nessuno lo dice** · fase 12 · S
- **Si perde**: niente in locale, il commit è salvo. Manca il push promesso, e la barra dice solo *Changes committed*. Si rimedia con *Push*: tornando nella scheda il pulsante segna *Push ↑1*.
- **Passi**: *Push* spuntato, commit, clic su un'altra scheda mentre gira un hook o la firma · **probabilità** media con un hook di qualche secondo, nulla se il commit è immediato
- **git**: diverso, `git commit && git push` pubblica · **0.34.1**: sì (letto nel codice) · **Dove**: `ui/app/messages.rs:304`, `ui/app.rs:4993`
- **Correzione**: fare il push in quel repository, o almeno dire che non è partito · **Prova**: `prove/commit/e2e_caccia_commit.rs`, test `caccia_commit__u01_commit_and_push_then_another_tab`

**COMMIT-3** **— Cambiando scheda durante un amend, *Amend* resta spuntato e il commit dopo si fonde con quello** · fase 12 · S
- **Si perde**: un commit distinto e il messaggio di quello appena corretto: il lavoro nuovo ci finisce dentro. Recupero completo con `Ctrl+Z` subito dopo, se ci si accorge.
- **Passi**: *Amend Last Commit*, altra scheda mentre gira l'hook, ritorno: casella vuota e *Amend* spuntato; messaggio nuovo e conferma · **probabilità** bassa: il pulsante dice *Amend Last Commit*
- **git**: non si applica, non ha una spunta che resta · **0.34.1**: sì (letto nel codice) · **Dove**: `ui/app/messages.rs:304`, `ui/app.rs:5003`
- **Correzione**: a commit finito togliere la spunta anche nella scheda non mostrata · **Prova**: `prove/commit/e2e_caccia_commit.rs`, test `caccia_commit__u02_amend_then_another_tab_then_a_new_commit`

**COMMIT-6** (anche ALTRUI-7) **— *Amend Last Commit* dalla palette, a un conflitto risolto di un rebase, fonde due commit in uno** · fase 12 · S
- **Si perde**: il commit che si stava applicando e il suo messaggio: le sue modifiche finiscono nel commit prima. Recupero dal reflog, non detto; *Undo* rifiuta finché il rebase è in corso.
- **Passi**: rebase fermo, conflitto risolto e in stage; palette *Git: Amend Last Commit…*, *Git: Commit Staged Changes*, poi *Continue Rebase*. Anche in un revert · **probabilità** bassa: solo dalla palette
- **git**: uguale, permette lo stesso amend · **0.34.1**: sì · **Dove**: `ui/modals/command_palette.rs:1210`, `ops/index.rs:1366`
- **Correzione**: spegnere la voce durante un'operazione e dire perché · **Prova**: `prove/commit/e2e_caccia_commit.rs`, test `caccia_commit__u13_palette_amend_at_a_solved_conflict_of_a_rebase`

**COMMIT-10** **— Cambiare il messaggio di un commit durante un checkout riscrive l'altro ramo, senza nominarlo** · fase 12¹ · S
- **Si perde**: nessun contenuto: i commit dell'altro ramo cambiano codice, `main` resta com'era. *Undo* rifiuta; recupero dal reflog, non detto.
- **Passi**: doppio clic su `other`; mentre il checkout dura, *Edit commit message...* su un commit e *Rewrite Commit* · **probabilità** non stimata: servono un commit comune ai due rami e un checkout lento
- **git**: diverso, nel terminale ogni comando aspetta il precedente · **0.34.1**: sì (letto nel codice) · **Dove**: `ui/app/prompt_modal.rs:4515`, `ops/reword.rs:182`
- **Correzione**: ricordare il ramo della domanda e rifiutare se è cambiato · **Prova**: `prove/commit/e2e_caccia_commit.rs`, test `caccia_commit__u06_reword_after_a_checkout_elsewhere`

**CONFIGURAZIONI-2** **— Con un remoto *mirror* o un refspec col `+`, un *Push* semplice cancella i commit dei colleghi** · fase 12¹ · M
- **Si perde**: sul remoto, i commit dei colleghi; con *mirror* anche i loro rami. Esito: *Push completed*. Recupero dal loro clone, o qui da `origin/main` se il commit era già stato scaricato.
- **Passi**: `remote.origin.mirror=true` o refspec di push col `+`; un collega ha inviato un commit; *Push*: nessuna domanda · **probabilità** bassa: impostazioni rare, scelte dall'utente
- **git**: uguale, ma stampa *forced update* e *[deleted]*; la guida promette una conferma (riga 565) · **0.34.1**: sì · **Dove**: `ops/remote.rs:1172`, `ui/app/submodule_push.rs:375`
- **Correzione**: leggere prima queste impostazioni e aprire la domanda coi rami toccati (solo rifiutare: S) · **Prova**: `prove/configurazioni/caccia_configurazioni_prove.rs`, test `c2_plain_push_overwrites_the_remote`

**FORGEHOOKS-6** **— *Commit without hooks* dopo un amend rifiutato riscrive l'ultimo commit di un altro ramo** · fase 12 · S
- **Si perde**: l'ultimo commit di `other` prende il messaggio di `main` e ciò che è in stage; la barra non nomina il ramo. Recupero completo con *Undo*, se ci si accorge; anche dal reflog.
- **Passi**: *Amend*, *Amend Last Commit* rifiutato da un hook, doppio clic su `other`, *Commit without hooks* nella nota rimasta: nessuna domanda · **probabilità** bassa: serve un rifiuto e poi un cambio di ramo
- **git**: uguale, ma stampa il nome del ramo · **0.34.1**: sì (letto nel codice) · **Dove**: `ui/app/hooks.rs:1053`, controllo che manca `:180`
- **Correzione**: ricordare ramo e commit del rifiuto, rifiutare se cambiati; insieme a UIRACE-3 · **Prova**: `prove/forgehooks/ui/caccia_forgehooks.rs`, test `x03_amend_without_hooks_on_another_branch_checked_out_since`

**PUSH-2** **— *Delete Remote Branch* cancella anche i commit inviati da altri dopo l'ultimo fetch, senza dirlo** · fase 12 · M
- **Si perde**: sul remoto, i commit di un collega che qui non sono mai arrivati. Recupero solo dal suo clone; se il commit era nato sul server, nessun clone lo ha.
- **Passi**: menu del ramo remoto, *Delete Remote Branch…*, *Delete remote branch*. La domanda parla del ramo, non di commit mai visti · **probabilità** bassa: solo fra un fetch e l'altro
- **git**: uguale, `git push --delete`; ma CtrlGit, togliendo un worktree col suo ramo, controlla e rifiuta · **0.34.1**: sì · **Dove**: `ops/branch.rs:1200`, `ui/app/prompt_modal.rs:1845`
- **Correzione**: cancellare solo se il remoto è come letto (come in UIRACE-10), e dire quanti commit vanno via · **Prova**: `prove/push/ui_caccia_push.rs`, test `PUSH_2_delete_remote_branch_non_dice_i_commit_che_si_perdono`

**PUSH-3** **— *Force Push* dice *already re-applied* di un commit di un collega che non lo è, e lo cancella** · fase 12 · S-M
- **Si perde**: la modifica del collega sul remoto, dopo una frase falsa. Resta nel suo clone e qui nel reflog di `origin/main`; il dialogo ne mostra il codice ma non dice come recuperarlo.
- **Passi**: ramo riscritto qui, commit del collega uguale a uno mio salvo rientro o posizione; *Push*, *Force Push*, *Force Push with Lease* · **probabilità** bassa: servono riscrittura e due commit quasi uguali
- **git**: `git cherry` sbaglia uguale, ma `--force-if-includes` rifiuta il push · **0.34.1**: sì · **Dove**: `ops/remote.rs:2190`, frase in `ui/app/prompt_modal.rs`
- **Correzione**: confrontare anche spazi e contesto · **Prova**: `prove/push/ui_caccia_push.rs`, test `PUSH_3_force_push_dice_gia_riapplicato_il_commit_di_un_collega_che_cancella`

**PUSH-4** **— Con impostazioni di push particolari, *Force Push* riscrive o cancella rami che il dialogo non nomina** · fase 12 · S
- **Si perde**: commit di un collega su `main` del remoto; con *mirror* i rami degli altri; con upstream locale il `main` di qui, che resta nel reflog (non detto). Per il remoto, recupero dai loro cloni.
- **Passi**: `remote.origin.push` che nomina `main`, `feature` estratto, *Force Push (--force)*: il dialogo parla di `feature`, che non parte · **probabilità** bassa: impostazioni rare
- **git**: uguale, ma stampa il ramo riscritto; *Force Push with Lease* rifiuta, tranne col *mirror* · **0.34.1**: sì · **Dove**: `ops/remote.rs:1183` e `:1943`
- **Correzione**: inviare sempre ramo e destinazione scritti; se non si leggono, non offrire il push forzato · **Prova**: `prove/push/core_caccia_push.rs`, test `PUSH_4b_force_push_di_feature_riscrive_main_sul_remoto`

**UIRACE-3** **— *Amend* resta spuntato dopo un cambio di ramo e riscrive il commit dell'altro ramo col messaggio vecchio** · fase 12 · S
- **Si perde**: il messaggio dell'ultimo commit dell'altro ramo. Se quel commit è già pubblicato, manca anche l'avviso promesso dalla guida. Recupero completo con *Undo*, se ci si accorge.
- **Passi**: *Amend* su `main`, doppio clic su `other`, *Changes*, *Amend Last Commit*. Anche con un commit fatto da terminale · **probabilità** medio-bassa: basta l'ordine dei clic, ma il messaggio vecchio si vede
- **git**: diverso, `--amend` parte dal messaggio del commit di adesso · **0.34.1**: sì · **Dove**: `ui/app.rs:4864`
- **Correzione**: se il commit è cambiato, rileggere il messaggio o togliere la spunta e dirlo · **Prova**: `prove/uirace/caccia_uirace.rs`, test `caccia_uirace__amend_ticked_then_checkout_in_ctrlgit`

**UIRACE-6** **— *Skip commit* e *Abort* agiscono sul passo di adesso, non su quello nominato nella domanda** · fase 12 · S
- **Si perde**: un commit saltato senza averlo mai visto, e nessuno lo dice: resta nel reflog, non detto. Le risoluzioni già in stage a quel passo: nessun recupero, non vanno nel Cestino.
- **Passi**: rebase con più conflitti, *Continue Rebase* e subito *Skip commit*, o *Skip commit* confermato due volte. *Abort* sbaglia solo se si usa il terminale · **probabilità** bassa: il momento è breve
- **git**: `rebase --skip` salta il passo di adesso, ma non nomina un altro commit · **0.34.1**: sì · **Dove**: `ui/app/graph_tab.rs:68`, `ops/operation.rs:1278`
- **Correzione**: rifiutare se il passo è cambiato e spegnere i pulsanti mentre gira · **Prova**: `prove/uirace/caccia_uirace.rs`, test `caccia_uirace__skip_asked_of_one_commit_drops_the_next`

**UNDO-6** **— *Undo* con *Amend* spuntato lascia la spunta: il clic dopo riscrive il commit prima, già pubblicato** · fase 12 · S
- **Si perde**: il messaggio del commit precedente, che non è più un commit a sé; nessun avviso che è già pubblicato. Recupero, non detto: un altro *Undo* subito dopo, o il reflog.
- **Passi**: *Amend* spuntato, poi *Undo*, poi *Amend Last Commit* · **probabilità** bassa: serve cambiare idea con *Amend* spuntato e non togliere la spunta
- **git**: non ha un equivalente · **0.34.1**: sì (letto nel codice) · **Dove**: `ui/app.rs:4978` e `:4864`
- **Correzione**: dopo *Undo* togliere la spunta tenendo il testo, o rileggere se il commit è pubblicato · **Prova**: `prove/undo/e2e_caccia_undo.rs`, test `caccia_undo_with_amend_ticked_does_not_rewrite_the_commit_before`

### Fase 13: il ramo mostrato

**UIRACE-2** **— Merge, rebase o reset scelti per `main` durante un checkout agiscono sull'altro ramo, e dicono `main`** · fase 13 · S-M
- **Si perde**: nessun commit, ma è cambiato il ramo sbagliato con un messaggio falso. *Undo* rifiuta merge e rebase: si torna indietro a mano, con un reset dal grafo o dal reflog. Il reset si annulla.
- **Passi**: doppio clic su `other`; mentre il checkout dura o aspetta un fetch, trascinare `topic` su `main`, *Merge 'topic' into 'main'* · **probabilità** non stimata: serve un checkout lento o in attesa
- **git**: diverso, nel terminale ogni comando aspetta il precedente · **0.34.1**: sì · **Dove**: `ui/app/actions.rs:955` e `:994`, `ui/app/graph_tab.rs:1766`
- **Correzione**: rileggere il ramo al momento di agire, rifiutare se è cambiato · **Prova**: `prove/uirace/caccia_uirace.rs`, test `caccia_uirace__merge_dropped_on_main_while_a_checkout_waits`

### Fase 14: l'esito viene dal repository

**CONFIGURAZIONI-1** **— Con un file CRLF non normalizzato ogni *Pull* toglie le modifiche dai file e dice *Pull completed*** · fase 14¹ · S
- **Si perde**: niente per sempre: le modifiche non committate vanno tutte nello stash *autostash*, senza dirlo. *Pop* è rifiutato: tornano con *Stage* del file CRLF e poi *Pop*, ma non è detto.
- **Passi**: `build.bat` con CRLF e regola `*.bat text eol=crlf`, un altro file modificato, *Pull* (o *Abort Merge*) · **probabilità** bassa: pochi repository, ma lì a ogni pull che porta commit
- **git**: uguale, ma avvisa: *could not apply autostash* · **0.34.1**: sì · **Dove**: `ops/remote.rs:870`, `ops/operation.rs:1286`
- **Correzione**: con MERGEPULL-3, leggere l'avviso di git, anche in *Abort* · **Prova**: `prove/configurazioni/caccia_configurazioni_prove.rs`, test `c8_pull_completed_while_the_changes_left_the_files`

**CONFLICT-5** **— Lo strumento di merge esterno fallisce, ma il file binario o cancellato risulta *Resolved*** · fase 14 · S
- **Si perde**: la versione dell'altro lato resta fuori dal merge senza una scelta; è ancora nel suo ramo. Per un binario resta solo *Abort Merge*, che butta le altre risoluzioni; per un file cancellato c'è *Restart Conflicts*.
- **Passi**: conflitto su un binario, o su un file cancellato da un lato; *Open in …*; lo strumento esce con un errore · **probabilità** media, per chi usa uno strumento esterno su questi file
- **git**: diverso: chiede se il merge è riuscito, o lascia il conflitto · **0.34.1**: sì · **Dove**: `mergetool.rs:674`, `ui/app/conflicts.rs:1221`
- **Correzione**: se lo strumento dà errore o il file è identico, non segnarlo risolto e dirlo · **Prova**: `prove/conflict/caccia_conflict_e2e.rs`, test `e08_a_tool_that_fails_does_not_mark_a_binary_file_resolved`

**FORGEHOOKS-3** **— *Restart Conflicts* con un hook `post-checkout` che fallisce scrive un solo lato, senza marcatori** · fase 14 · S
- **Si perde**: le righe dell'altro lato, se si salva: il file sembra già risolto. Si riprendono dal commit dell'altro ramo; il file di prima è nel Cestino, ed è detto.
- **Passi**: conflitto già risolto, *Restart Conflicts*, *Put markers back*, *Save and mark resolved* · **probabilità** bassa: serve un hook che fallisce, e il merge tool mostra ancora l'altro lato
- **git**: diverso: rimette i marcatori ed esce con l'errore dell'hook · **0.34.1**: sì · **Dove**: `ops/working_tree_guard.rs:6440` e `:6474`
- **Correzione**: dopo un errore guardare se i marcatori ci sono già · **Prova**: `prove/forgehooks/ui/caccia_forgehooks.rs`, test `w02_restart_conflicts_with_a_failing_post_checkout`

**LFS-7** **— Con file LFS committati interi ogni *Pull* toglie le modifiche dai file, e *Pop* rifiuta sempre** · fase 14¹ · S
- **Si perde**: niente per sempre: le modifiche vanno in uno stash *autostash* che nessun messaggio nomina. Tornano mettendo in stage e committando i file LFS, poi *Pop*; non è detto.
- **Passi**: file committati interi che `.gitattributes` dà a LFS (basta un clone nuovo), un altro file modificato, *Pull* · **probabilità** medio-bassa: stato noto fra chi usa LFS, e si ripete
- **git**: uguale, ma avvisa: *your changes are safe in the stash* · **0.34.1**: sì · **Dove**: `ops/remote.rs:843`, `ui/app/messages.rs:1239`
- **Correzione**: quella di MERGEPULL-3; nel rifiuto di *Pop* dire di committare prima quei file · **Prova**: `prove/lfs/e2e_caccia_lfs.rs`, test `caccia_lfs_5_a_pull_where_lfs_files_are_committed_whole`

**MERGEPULL-3** **— *Pull completed* e *Commit merge completed* anche se le modifiche non sono tornate nei file** · fase 14 · S-M
- **Si perde**: niente per sempre: le modifiche restano nello stash *autostash*, che nessun messaggio nomina. Si riprendono da STASHES.
- **Passi**: modificare un file cambiato anche sul server, *Pull* (o *Commit and Merge*) · **probabilità** alta con un conflitto, che però si vede; bassa quando le modifiche mancano e basta (hook, file ritoccato)
- **git**: uguale, ma avvisa: *Your changes are safe in the stash* · **0.34.1**: sì · **Dove**: `ops/remote.rs:881`, `ops/operation.rs:649`
- **Correzione**: leggere l'avviso di git e dire che le modifiche sono nello stash; stessa causa di REBASE-7 · **Prova**: `prove/mergepull/caccia_mergepull.rs`, test `sync_pull__an_autostash_not_put_back_at_all_is_said`

**PUSH-9** **— *Force push cancelled* quando il ramo sul server è già stato sostituito** · fase 14 · S-M
- **Si perde**: niente di suo: è un messaggio falso su un'azione distruttiva. Il server ha già la storia nuova e chi legge crede di no. Recupero non detto.
- **Passi**: *Force Push with Lease*, poi *Cancel* mentre il server esegue un suo hook lento dopo aver accettato · **probabilità** non stimata: dipende da quanto dura l'hook del server
- **git**: stesso stato, ma non afferma niente · **0.34.1**: sì (codice uguale, non eseguito) · **Dove**: `ui/app.rs:6891`
- **Correzione**: dire che il server può averlo già preso, e rileggerlo al fetch dopo · **Prova**: `prove/push/ui_caccia_push.rs`, test `PUSH_9_cancel_dopo_che_il_remoto_ha_accettato` (passa: stampa soltanto)

**REBASE-7** (anche PICKAPPLY-13, OPERATION-9) **— Rebase, *Drop* e cherry-pick detti finiti o annullati quando le modifiche non sono tornate nei file** · fase 14 · S
- **Si perde**: niente per sempre: modifiche in conflitto o solo nello stash *autostash*, in STASHES. La barra dice solo *Continue rebase completed*, *rebase aborted* o *Cherry-picked 1 commit onto main*
- **Passi**: un file modificato, *Drop* di 2 commit o cherry-pick, conflitto, *Continue*; o *Abort Rebase* · **probabilità** media per il rebase su un ramo (serve `rebase.autoStash`), bassa per il resto
- **git**: uguale, ma avvisa · **0.34.1**: sì · **Dove**: `ops/replay.rs:173`, `ops/operation.rs:538`, `:730` e `:1278`
- **Correzione**: con MERGEPULL-3: alla fine cercare conflitti o un nuovo *autostash*, e dirlo · **Prova**: `prove/rebase/caccia_rebase_e2e.rs`, test `e02_rebase_onto_with_an_autostash_that_clashes_is_not_said_done`

**SCIMMIA-3** **— *Skipped commit* è detto di un commit che invece resta nel ramo** · fase 14¹ · S
- **Si perde**: nessun lavoro, ma si può pubblicare un commit che si crede tolto. Niente nella finestra lo segnala. Recupero: *Drop Commit* su quel commit.
- **Passi**: a rebase fermo, creare un file che un commit dopo aggiunge; *Skip commit*, git si ferma lì; spostare il file, di nuovo *Skip commit* · **probabilità** bassa: serve proprio quel percorso
- **git**: uguale, ma non dice di averlo saltato · **0.34.1**: sì · **Dove**: `ops/operation.rs:1492` e `:841`
- **Correzione**: togliere dalla lista anche il commit che git non ha potuto iniziare (provata con git 2.56.0) · **Prova**: `prove/scimmia/caccia_scimmia.rs`, test `caccia_scimmia__finding_skip`

**STASHAPPLY-6** **— *Pop* o *Apply* fatto a metà è detto *failed*, senza dire che altri file sono stati scritti** · fase 14 · S
- **Si perde**: niente: lo stash resta. Il messaggio inganna: parte dello stash è già nei file, e un secondo *Pop* viene rifiutato proprio per quelle modifiche. Anche un *Pop* rifiutato con *Aborting* ha già scritto i file non tracciati; ogni *Pop* dopo fallisce per quei file.
- **Passi**: uno stash con un file non tracciato che oggi esiste già su disco, poi *Pop*: *Pop stash failed* · **probabilità** media
- **git**: stesso effetto, ma mostra lo stato e dice *The stash entry is kept* · **0.34.1**: sì · **Dove**: `ui/app/actions.rs:26`, `ops/stash.rs:629`
- **Correzione**: dire che cosa è stato scritto e che lo stash resta, come fa già l'autostash · **Prova**: `prove/stashapply/core_caccia_stashapply.rs`, test `sbagliato_pop__fatto_a_meta_e_detto_fallito`

**STASHAPPLY-7** **— *Branch from Stash…* dice *Could not create a branch*, ma il ramo c'è ed è quello attivo** · fase 14 · S
- **Si perde**: niente, lo stash resta. Ma si è già sul ramo nuovo mentre il messaggio lo nega: il commit dopo può finire nel ramo sbagliato. Il ramo attivo si vede nella finestra.
- **Passi**: modificare un file che è anche nello stash, poi *Branch from Stash…* dal menu dello stash · **probabilità** medio-bassa
- **git**: stesso effetto, ma dice *Switched to a new branch* · **0.34.1**: sì · **Dove**: `ops/stash.rs:1316`, `ui/app/prompt_modal.rs:5176`
- **Correzione**: dopo un errore guardare il ramo attivo e dire che è stato creato · **Prova**: `prove/stashapply/core_caccia_stashapply.rs`, test `sbagliato_branch__il_ramo_c_e_ma_il_messaggio_dice_di_no`

**STASHAPPLY-8** **— Un secondo *Pop* rifiutato fa sparire *Undo Stash Apply…*, anche se niente è cambiato** · fase 14 · S
- **Si perde**: l'annullamento offerto per il primo *Pop*; la palette dice, a torto, che non c'è uno stash in conflitto. Lo stash resta. Recupero: scartare i file dello stash.
- **Passi**: *Pop* che finisce in conflitto, poi un altro clic su *Pop*: *Pop stash failed* · **probabilità** media: il pulsante resta acceso e lo stash è ancora in lista
- **git**: non ha un annullamento · **0.34.1**: sì · **Dove**: `ops/stash.rs:594`
- **Correzione**: dimenticare il primo *Pop* solo se il secondo è partito · **Prova**: `prove/stashapply/e2e_caccia_stashapply.rs`, test `caccia_sa_secondo_pop_toglie_undo_stash_apply`

**SUBMODULE-3** (anche SOTTOMODULI2-6) **— Il sottomodulo è detto *at its recorded commit* quando git non l'ha toccato** · fase 14 · S
- **Si perde**: niente di suo: è un messaggio falso su dove si trova il sottomodulo. Recupero: non serve.
- **Passi**: *Update* di un sottomodulo in conflitto o con `update=none`; o *Discard Submodule Changes* se le sue impostazioni mancano da `.git/config` · **probabilità** non stimata
- **git**: non fa niente nemmeno lui, ma scrive *Skipping submodule* · **0.34.1**: sì · **Dove**: `ops/working_tree_guard.rs:5913`, `ui/app/actions.rs:2784`
- **Correzione**: rileggere il commit del sottomodulo dopo il comando e confrontarlo · **Prova**: `prove/submodule/caccia_submodule.rs`, test `falso_03_update_ok_when_git_skipped_the_submodule`

**SUBMODULE-6** **— *Deinitialized submodule* è detto con i file che git non ha potuto cancellare ancora lì** · fase 14 · S
- **Si perde**: niente: è un falso successo. Poi *Initialize* rifiuta e chiama *files of yours* quelli di git. *Delete* si ferma a metà e non lo dice; su Windows, chiuso il programma, riesce. Lo stesso falso successo con `.git/config.lock` presente.
- **Passi**: una cartella di sola lettura nel sottomodulo, o su Windows un file aperto; *Deinitialize Submodule* · **probabilità** non stimata: su Windows basta un documento aperto
- **git**: uguale, ma avvisa: *Could not remove submodule work tree* · **0.34.1**: sì · **Dove**: `ops/working_tree_guard.rs:5850`
- **Correzione**: dopo il comando guardare se la cartella è vuota, e dirlo · **Prova**: `prove/submodule/caccia_submodule2.rs`, test `falso_09_deinit_ok_with_the_files_still_there`

**UNDO-5** **— *Undo* dice *Undid the reset* quando non ha annullato niente** · fase 14 · S
- **Si perde**: niente oltre a ciò che il reset aveva già tolto (è nel Cestino, se acceso). Ma si crede che sia tornato, e il commit di prima non si può più annullare con *Undo*.
- **Passi**: *Hard Reset* sull'ultimo commit, o *Abort Revert*, poi *Undo* · **probabilità** non stimata: è il modo comune di buttare tutte le modifiche
- **git**: non ha un *Undo* · **0.34.1**: sì · **Dove**: `ops/undo.rs:17` e `:42`
- **Correzione**: saltare ogni reset che lascia il ramo sullo stesso commit · **Prova**: `prove/undo/e2e_caccia_undo.rs`, test `caccia_undo_after_a_hard_reset_on_the_last_commit_says_the_truth`

**UNDO-9** (anche FORMATS-3) **— *Drop* e *Hard Reset* promettono che *Undo* rimette i commit anche dove *Undo* poi rifiuta** · fase 14 · S
- **Si perde**: il commit tolto, che esce dal ramo. Resta in `ORIG_HEAD` e, se c'è il reflog, in `HEAD@{1}`: si riprende da terminale, ma non è detto.
- **Passi**: *Drop Commit* con il reflog spento o svuotato da git, o come prima mossa in un worktree di un clone *bare*; poi *Undo*. *Hard Reset* solo a reflog spento · **probabilità** non stimata: capita anche di fabbrica
- **git**: non ha un *Undo* · **0.34.1**: sì · **Dove**: `ui/app/prompt_modal.rs:3332` (e `:1767` per *Hard Reset*), `ops/undo.rs:244`
- **Correzione**: usare `HEAD@{1}`; senza reflog non prometterlo · **Prova**: `prove/undo/caccia_undo.rs`, test `undo_drop__without_a_reflog_puts_the_commits_back_as_the_question_promises`; in `prove/formats/` `f3_undo_drop__`

**USCITE-2** **— Dopo *Cancel* la barra dà a git i file salvati dall'utente e consiglia di scartarli** · fase 14¹ · S
- **Si perde**: seguendo il consiglio, ciò che si è scritto mentre l'azione girava. Col Cestino acceso è lì, ed è detto; col Cestino spento nessun recupero, ma la domanda nomina i file.
- **Passi**: *Commit* con un hook lento, intanto salvare un file, *Cancel*, poi *Discard All Changes* · **probabilità** media per la frase falsa, bassa per la perdita: bisogna crederle
- **git**: diverso: non dice niente del genere · **0.34.1**: sì · **Dove**: `git/left_locks.rs:41`, `ui/app/action_check.rs:231`
- **Correzione**: un elenco a parte dei comandi che scrivono i file · **Prova**: `prove/uscite/e2e_caccia_uscite.rs`, test `us1_cancel_a_commit_says_git_changed_what_the_user_saved`

### Fase 15: dialoghi e piano del rebase

**COMMIT-5** **— Il messaggio scritto in *Reword Commit* sparisce se git rifiuta, o con `Esc`** · fase 15 · S
- **Si perde**: il messaggio nuovo, senza domanda. Torna riaprendo la finestra dello stesso commit e premendo `Ctrl+Z` nel campo, ma non è detto.
- **Passi**: *Edit commit message...*, scrivere, `Esc` o *Cancel*; oppure *Save Message* su un ultimo commit vuoto, che git rifiuta sempre · **probabilità** media per `Esc`, bassa per i rifiuti
- **git**: diverso: con il suo editor il testo resta in `.git/COMMIT_EDITMSG` · **0.34.1**: sì (la finestra solo letta) · **Dove**: `ui/app/prompt_modal.rs:4495`
- **Correzione**: tenere il messaggio nella cronologia e riaprire la finestra col testo se fallisce · **Prova**: `prove/commit/e2e_caccia_commit.rs`, test `caccia_commit__u05_a_refused_reword_keeps_the_message`

**COMMIT-W1** **— Solo Windows: in un worktree collegato o sottomodulo non si riscrive il messaggio di un commit vecchio** · fase 15¹ · S
- **Si perde**: solo il messaggio scritto, perché la finestra si chiude al clic. Ramo, stage e file restano com'erano. Per riuscirci: *Interactive Rebase*, ma l'errore non lo dice.
- **Passi**: in un worktree collegato, *Edit commit message...* su un commit che non è l'ultimo, *Rewrite Commit* · **probabilità** non stimata: lì fallisce sempre; sull'ultimo commit riesce
- **git**: diverso: `git rebase -i` riesce · **0.34.1**: non provato (stesso codice) · **Dove**: `ops/reword.rs:498`, `ui/app/prompt_modal.rs:4508`
- **Correzione**: passare a git il percorso nella forma semplice, che sa aprire · **Prova**: `prove/commit/windows/caccia_commit.rs`, test `giro2_reword_where_dot_git_is_a_file`

**EDITOR-1** **— `Ctrl+S` nell'editor durante un checkout: git scrive sopra il testo appena salvato** · fase 15 · S-M
- **Si perde**: tutto ciò che si è scritto e salvato in quel file, anche nell'editor. Non è nello stash, nel Cestino o nel reflog, e `Ctrl+Z` non lo riporta: nessun recupero.
- **Passi**: *Edit in CtrlGit*, scrivere, doppio clic su un ramo che cambia quel file, `Ctrl+S` mentre il checkout lavora · **probabilità** bassa: finestra breve (1,3 s con 20 000 file), più lunga con l'antivirus
- **git**: uguale, ma un altro editor può avere ancora il testo · **0.34.1**: sì (codice identico, non eseguito) · **Dove**: `ui/app/diffs.rs:79`, `ui/inspector/code_editor.rs:494`
- **Correzione**: rimandare il salvataggio alla fine del checkout, e dirlo · **Prova**: `prove/editor/ui_e2e_caccia_editor.rs`, test `e2e_caccia_a_save_during_a_checkout`

**REBASE-8** (anche ALTRUI-5) **— Il messaggio scritto nel pannello di un *Reword* fermo su un conflitto viene buttato** · fase 15 · S-M
- **Si perde**: il messaggio appena scritto: il commit prende quello dato prima nell'editor del rebase. Recupero, non detto: il testo intero è nel reflog, si vede in *Reflog Explorer*.
- **Passi**: *Reword* su un commit che va in conflitto, risolvere, riscrivere il messaggio nel pannello, *Continue Rebase* · **probabilità** media, fra chi usa *Reword* e trova un conflitto
- **git**: diverso, il suo `reword` tiene ciò che si scrive alla fermata · **0.34.1**: sì · **Dove**: `interactive_rebase.rs:1091`, `ops/operation.rs:612`
- **Correzione**: mostrare nel pannello il messaggio nuovo e salvare lì le modifiche · **Prova**: `prove/rebase/caccia_rebase_e2e.rs`, test `e08_the_message_typed_in_the_panel_of_a_stopped_reword_is_the_commits`

**REFS-2** **— Se la creazione di un tag è rifiutata, le note scritte spariscono e il messaggio indica un file che non c'è** · fase 15 · S-M
- **Si perde**: tutto il messaggio del tag: la finestra si chiude prima dell'esito e riapre vuota. Recupero, non detto: *Copy Command* sul comando fallito nella *Git Console*, finché l'app è aperta.
- **Passi**: *Create Tag Here…*, note, *Sign tag*, *Create Signed Tag* senza una chiave valida; vale per ogni rifiuto, anche di un hook · **probabilità** media: errore tipico del primo tag firmato
- **git**: stessa frase falsa su `.git/TAG_EDITMSG` dalla 2.42.4, ma il testo resta nel terminale · **0.34.1**: sì, finestra non provata · **Dove**: `ui/app/prompt_modal.rs:4078`, `ops/tag.rs:32`
- **Correzione**: all'errore riaprire la finestra con il testo, e togliere la frase falsa · **Prova**: `prove/refs/e2e_caccia_refs.rs`, test `caccia_refs2_the_notes_of_a_signed_tag_when_the_key_is_missing`

**SETTINGS-2** **— Uscendo, CtrlGit non chiede per tre testi non salvati: merge in un'altra scheda, pull request, *Reword*** · fase 15 · S
- **Si perde**: il messaggio di merge o rebase scritto in un'altra scheda, titolo e descrizione di una pull request, il testo di *Edit commit message...*. Nessun recupero: non sono in nessun file.
- **Passi**: scrivere uno di questi testi, poi `Ctrl+Q` o chiudere la finestra: nessuna domanda; per il merge, solo se è mostrata un'altra scheda · **probabilità** non stimata; basta un tasto
- **git**: nessun equivalente; la guida (riga 441) promette la domanda · **0.34.1**: sì · **Dove**: `ui/app/repo_tabs.rs:393` e `:437`
- **Correzione**: aggiungere i tre casi alla domanda di uscita · **Prova**: `prove/settings/caccia_settings_e2e.rs`, test `quit_with_an_operation_message_edited_in_another_tab_asks`

**SETTINGS-4** **— Si tiene il testo di una sola pull request: scriverne una per un secondo ramo cancella la prima** · fase 15 · S
- **Si perde**: titolo e descrizione scritti per il primo ramo, senza messaggi. Nessun recupero.
- **Passi**: *Create Pull Request…* su un ramo, scrivere, `Esc`; lo stesso su un altro ramo, basta una lettera; il primo riapre vuoto · **probabilità** medio-bassa: servono due testi in sospeso
- **git**: non si applica · **0.34.1**: sì · **Dove**: `ui/app/create_pull_request.rs:545` (un posto solo per tutta l'app, quindi anche fra repository diversi: letto, non provato)
- **Correzione**: tenere un testo per ogni repository e ramo · **Prova**: `prove/settings/caccia_settings_e2e.rs`, test `pull_request_text_typed_for_a_branch_survives_another_one`

### Fuori dalle fasi: sicurezza

Tre medi (EDITOR-2, PICKAPPLY-5, WINDOWS-1) e due bassi (ALTRUI-10, RESTOREFILE-14) non sono ancora corretti, e il
repository è pubblico: qui c'è solo il loro numero, e così per CINQUEB-5 (fase 5) e WINDOWS-2 (fase 11), che li toccano. La funzione, l'effetto, i passi e la correzione sono nelle prove, sul
nodo Linux; le schede entrano qui quando la correzione è uscita in una release. Si correggono prima della 1.0
(*Confine di sicurezza* del [piano per radici](PIANO_PER_RADICI.md)).

### Fuori dalle fasi: riscritture che toccano altri rami

**REBASE-4** **— Il rebase perde le modifiche fatte a mano dentro un commit di merge, e la guida dice il contrario** · fase riscritture · M (S il minimo)
- **Si perde**: gli adattamenti scritti nel merge che non tornano come conflitto, senza una parola. Recupero, non detto: solo dal reflog; *Undo* rifiuta.
- **Passi**: unire `main` in `feature` con un adattamento; `main` va avanti; *Rebase 'feature' onto 'main'* o *Interactive Rebase…* · **probabilità** media: unire e poi ribasare è comune, l'adattamento meno
- **git**: uguale, in silenzio; ma la guida (riga 497) dice che quel merge non porta niente · **0.34.1**: sì · **Dove**: `ops/replay.rs:173`, `interactive_rebase.rs:372`
- **Correzione**: se il merge ha modifiche sue, dirlo e chiedere; come minimo correggere la guida · **Prova**: `prove/rebase/caccia_rebase.rs`, test `t12_rebase_onto_keeps_or_names_the_changes_of_a_merge_commit`

**REBASE-5** **— *Squash* o *Fixup* col trascinamento, e *Autosquash*, tolgono commit a un ramo impilato** · fase riscritture · S-M
- **Si perde**: commit del ramo più basso, che pubblicato o unito da solo ne resta senza. Sono ancora nel ramo sopra e nel reflog; *Undo* rifiuta.
- **Passi**: trascinare un commit su uno più vecchio, *Fixup (Keep Target Message)*; oppure *Autosquash Rebase from Here...* · **probabilità** bassa: servono rami impilati
- **git**: diverso, con `--autosquash --update-refs` il ramo tiene i suoi commit · **0.34.1**: sì · **Dove**: `interactive_rebase.rs:1103`, `ui/app/prompt_modal.rs:5574`
- **Correzione**: lasciare il ramo dopo l'ultimo commit che conteneva, e dire quali rami si muovono · **Prova**: `prove/rebase/caccia_rebase.rs`, test `t16_squash_by_drag_keeps_the_commits_of_a_stacked_branch`

**REBASE-6** **— Un ramo di riserva fatto prima di un rebase si sposta con gli altri e non protegge più i commit tolti** · fase riscritture · S
- **Si perde**: l'unico nome sui commit tolti. Dopo un rebase interattivo *Undo* rifiuta e resta il reflog, non detto. Dopo *Drop Commit* invece *Undo* rimette tutto.
- **Passi**: *Create Branch Here* sull'ultimo commit, poi rebase interattivo con *Drop*, o *Rebase 'feature' onto 'main'* · **probabilità** media: fare una riserva prima di un rebase è comune
- **git**: diverso, senza `--update-refs` la riserva resta dov'è; CtrlGit lo accende di fabbrica e la guida lo dice · **0.34.1**: sì · **Dove**: `interactive_rebase.rs:915` e `:1062`
- **Correzione**: nominare prima i rami che si muoveranno; se lasciare fermo quello sul commit tolto è da decidere · **Prova**: `prove/rebase/caccia_rebase.rs`, test `t39_a_backup_branch_made_before_a_rebase_stays`

### Fuori dalle fasi: codifica dei messaggi

**COMMIT-1** **— *Amend* e *Edit commit message...* scrivono `�` al posto degli accenti di un vecchio commit Latin-1** · fase codifica dei messaggi · S
- **Si perde**: le lettere accentate del messaggio nel commit nuovo; il danno si vede già nel box. Recupero: *Undo* per l'amend; per un commit più vecchio solo il reflog, non detto.
- **Passi**: commit con accenti Latin-1 e senza codifica dichiarata; *Amend Last Commit*, o *Edit commit message...* e salvare · **probabilità** bassa: solo repository vecchi
- **git**: diverso, conserva gli accenti · **0.34.1**: sì · **Dove**: `ops/reword.rs:6`, `git/exec.rs:1727`
- **Correzione**: leggere il messaggio come byte e convertirlo con la funzione che c'è già · **Prova**: `prove/commit/caccia_commit.rs`, test `c01_amend_of_a_latin1_commit_without_header_keeps_its_accents`

**COMMIT-7** **— Con `i18n.commitEncoding` diverso da UTF-8 gli accenti escono illeggibili, e ogni *Amend* li peggiora** · fase codifica dei messaggi · S
- **Si perde**: le lettere accentate di ogni messaggio scritto nel box: "caffè" si legge "caffÃ¨", e la barra dice *Changes committed*. Recupero: le prove non lo dicono.
- **Passi**: impostazione attiva, messaggio con accenti, commit; poi *Amend* senza toccare niente · **probabilità** bassa: impostazione rara, più facile in vecchi repository aziendali su Windows
- **git**: uguale alla prima scrittura con gli stessi byte, ma i suoi amend non peggiorano · **0.34.1**: sì · **Dove**: `ops/index.rs:1366`
- **Correzione**: dichiarare a git che il messaggio è UTF-8, nel commit e nell'amend · **Prova**: `prove/commit/caccia_commit.rs`, test `c03_a_commit_with_commit_encoding_latin1_reads_as_typed`

**PICKAPPLY-9** **— Un commit esportato e rimesso con *Apply as Commit* cambia messaggio e fine riga senza dirlo** · fase codifica dei messaggi · S
- **Si perde**: il prefisso `[JIRA-12]`, il messaggio dopo una riga `---`, i CR di un file nuovo CRLF. Recupero: il messaggio è ancora nel file patch; per i CR non detto.
- **Passi**: esportare il commit come patch, *Apply Patch*, *Apply as Commit*; se modifica un file CRLF si ferma, anche se il *Test* diceva di sì · **probabilità** media, con CRLF nel repository o codici fra quadre
- **git**: uguale, `git am` senza opzioni; ma la scheda `patch.export` promette lo stesso commit · **0.34.1**: sì · **Dove**: `ops/patch.rs:1199` e `:968`
- **Correzione**: `git am --keep-cr --keep-non-patch`; per `---` avvisare all'esportazione · **Prova**: `prove/pickapply/caccia_pickapply.rs`, test `a4_a_commit_exported_and_applied_keeps_its_message`

**REFS-1** **— *Create Tag* butta le righe del messaggio che iniziano con `#` e dice che il tag è creato** · fase codifica dei messaggi · S
- **Si perde**: titoli Markdown e righe come `#12 …` delle note; con soli titoli il tag resta senza messaggio. Recupero, non detto: *Copy Command* nella *Git Console*, finché l'app è aperta (ultimi 120 comandi).
- **Passi**: *Create Tag Here…*, note con titoli Markdown, *Create Annotated Tag* o *Create Signed Tag* · **probabilità** alta, per chi scrive le note in Markdown
- **git**: uguale con `git tag -a`, dalla 2.35.8 alla 2.56.1; `git commit -m` invece le tiene · **0.34.1**: sì · **Dove**: `ops/tag.rs:19`, `ui/app/prompt_modal.rs:4079`
- **Correzione**: aggiungere `--cleanup=whitespace`, già provato · **Prova**: `prove/refs/e2e_caccia_refs.rs`, test `caccia_refs1_the_release_notes_typed_in_create_tag`

### Fuori dalle fasi: casi isolati

**STASHSAVE-5** **— Ciò che un altro programma salva durante lo *Stash* si perde, e lo stash è detto completo** · fase isolati · S (nella guida), L (nel codice)
- **Si perde**: un file nuovo o una modifica salvati in quel momento: né su disco né nello stash. In una prova, 20 file su 108. Nessun recupero, niente nel Cestino.
- **Passi**: *Stash* mentre scrive un editor con salvataggio automatico, una compilazione o un agente · **probabilità** bassa: circa un decimo di secondo con 3000 file, cresce con i file; Windows non misurato
- **git**: uguale, 94 file persi su 400 nella prova · **0.34.1**: sì · **Dove**: `ops/stash.rs:70`
- **Correzione**: scriverlo nella guida; oppure pulire solo i file rimasti uguali allo stash · **Prova**: `prove/stashsave/core_caccia_stashsave.rs`, test `r1_what_is_written_while_git_stashes_is_not_lost`

**STATUSREAD-1** **— Con lo sparse index una modifica può non vedersi, e *Delete Submodule* la cancella senza nominarla** · fase isolati · S
- **Si perde**: il file modificato nel sottomodulo, anche col Cestino acceso: nessun recupero. Nel repository principale non si perde niente, ma *Working tree clean* è falso.
- **Passi**: file riscritto con la stessa lunghezza nello stesso secondo di uno stage o checkout, poi *Delete Submodule* · **probabilità** bassa: sparse index acceso a mano, e uno script che scrive subito
- **git**: diverso, vede la modifica e rifiuta di togliere il sottomodulo · **0.34.1**: sì · **Dove**: `git/inproc.rs:2188`, `ops/submodule.rs` (`collect_uncommitted`)
- **Correzione**: tenere l'orario vero dell'indice; una riga, già provata · **Prova**: `prove/statusread/caccia_statusread_submodule.rs`, test `delete_submodule__an_edit_hidden_by_the_sparse_index_goes_unnamed`


## I bassi

| Difetto | Che cosa va storto | Quando | git | Dove | Fase | Correzione | Prova |
|---|---|---|---|---|---|---|---|
| **OPERATION-10** | *Abort Rebase* annulla solo la patch ferma e dice *rebase aborted*, ma il rebase è ancora in corso. Va persa solo quella patch; un secondo *Abort* chiude il rebase. | patch applicata con *Apply as Commit (git am)* e ferma su un conflitto, durante la fermata *Edit* di un rebase | diverso: rifiuta | `git/gitdir.rs:904`, `ops/operation.rs:1291` | 1¹ | riconoscere prima la patch in corso, come fa git (S) | `prove/operation/` `op11_a_patch_inside_a_rebase` |
| **OPERATION-W1** | Solo Windows: *Abort* di un merge o di un revert è rifiutato anche dopo aver chiuso il file che lo bloccava. Niente si perde. Lo sblocca *Repair Git's File Status*, nella palette. | un altro programma tiene un file aperto senza condividerlo e intanto si esegue `git status` in un terminale | uguale | `ops/operation.rs:1286` | 1¹ | aggiornare lo stato dei file prima di annullare (S) | `prove/windows/` `o1_abort_after_a_status_over_an_unreadable_file` |
| **USCITE-8** | La voce conclude il merge in corso con un commit di nome `fixup! …` a due genitori. Si perde il messaggio del merge; contenuto e genitori restano, e un *Amend* rimette il messaggio. | *Create fixup! Commit for This* dal grafo, durante un merge già risolto | uguale | `ui/graph/canvas.rs:3774` | 1¹ | spegnere le voci *fixup!* e *squash!* a operazione in corso, dicendo perché (S) | `prove/uscite/` `vu8_click_fixup_during_a_merge` |
| **BIGREPO-5** | *Apply* fallisce ma lascia lo sparse checkout acceso con 0 cartelle e toglie i segni *Skip Worktree*: le modifiche locali nascoste tornano in lista e *Stage All* le mette in stage. Nessun contenuto perso. Spegnere lo sparse checkout non riporta il segno *Skip Worktree*. | *Apply* dello sparse checkout mentre un altro git tiene `index.lock` | uguale | `ops/sparse.rs:198` | 2¹ | se fallisce, rimettere la configurazione di prima (S) | `prove/bigrepo/` `difetto_a_refused_set_turns_sparse_on_and_drops_the_marks` |
| **BIGREPO-8** | Il file resta sul disco a 0 byte e l'errore non lo dice. A Cestino spento la versione modificata è persa in cambio di niente, dopo la domanda *This cannot be undone*. A Cestino acceso è nel Cestino, ed è detto. | clone parziale senza rete: *Restore* di una versione mai scaricata, o *Discard* a Cestino spento | uguale | `ops/restore.rs:243`, `ops/working_tree_guard.rs:1386` | 2¹ | scaricare le versioni prima di toccare il file, rifiutare se non arrivano (S-M) | `prove/bigrepo/` `difetto_offline_restore_and_discard_leave_the_file_empty` |
| **EDITOR-5** (anche PICKAPPLY-11) | L'esportazione fallisce, ma l'archivio che c'era già è svuotato a 0 byte. Il messaggio dice solo l'errore. | *Export Archive* sopra un archivio esistente, con una revisione scritta male | uguale | `ops/patch.rs:1292` | 2¹ | scrivere in un file accanto e rinominarlo a buon fine (S) | `prove/editor/` `export_archive_that_fails_keeps_the_archive_already_there` |
| **EDITOR-6** | Se la scrittura fallisce, il file che c'era è già tagliato: resta un pezzo di 4096 byte, su Windows anche niente. Si perde il file sostituito, o il resto di un `.gitignore` non committato. | disco pieno con *Export Patch* e *Save This Version As*; per `.gitignore` serve una quota, o su Windows un file bloccato | — | `ops/gitignore.rs:122`, `ops/patch.rs:591`, `ops/restore.rs:385` | 2¹ | scrivere in un file nuovo e rinominarlo, con una sola funzione per tutti (S-M) | `prove/editor/` `exports_on_a_full_disk_keep_the_file_already_there` |
| **FORGEHOOKS-9** | Restano due stash con lo stesso nome. Il secondo messaggio dice che le modifiche sono state riapplicate e nomina lo stash sbagliato. Niente si perde: il lavoro è in `stash@{1}`. | checkout con autostash che fallisce per un filtro obbligatorio (per esempio LFS senza rete), ripetuto | diverso: un solo stash | `ops/branch.rs:478` | 2¹ | non fare un secondo autostash se c'è già quello dello stesso checkout (M) | `prove/forgehooks/` `y02_a_checkout_with_autostash_failed_and_retried_leaves_no_second_stash` |
| **LFS-3** | I file LFS spariscono dal disco, anche quelli mai modificati, e non è detto. A Cestino spento la versione modificata è persa, dopo la domanda *This cannot be undone*. Quelli puliti tornano con *Discard*. | *Restore*, *Discard* o *Hard Reset* con il server LFS irraggiungibile | uguale | `ops/restore.rs:202` e `:244`, `ops/working_tree_guard.rs:1386`, `ops/replay.rs:292` | 2¹ | con BIGREPO-8: scaricare prima i file, se non arrivano rifiutare (M) | `prove/lfs/` `difetto_21_restore_discard_and_hard_reset_with_the_server_down_delete_the_files` |
| **OPERATION-11** | Le modifiche restano solo nello stash *CtrlGit autostash before checking out …*, visibile in STASHES. Niente si perde, ma alla riapertura nessun messaggio dice dove sono. | CtrlGit ucciso durante un checkout con autostash | — | `ui/app/half_done.rs` | 2¹ | all'apertura, una riga che offre di applicare quello stash (S-M) | `prove/operation/` `v11_a_real_kill_during_a_checkout_with_autostash` |
| **RESET-8** | a) Le modifiche vanno nel Cestino prima che git rifiuti il commit: è detto. b) Il reset si ferma a metà e dice solo *Reset failed*, ma file e stage sono già cambiati. Niente si perde. | *Hard Reset*: a) commit con un nome di file che git rifiuta; b) lock del ramo rimasto, o filtro che fallisce | nel caso a rifiuta prima; nel caso b fa lo stesso | `ops/working_tree_guard.rs:4918` e `:1567` | 2¹ | fare sempre il controllo di git prima del Cestino; dire che dei file possono essere già cambiati (S) | `prove/reset/` `hard__a_commit_git_refuses_takes_the_changes_away_first` |
| **RESTOREFILE-9** | Il messaggio dice solo il file che non è riuscito, non quelli già sostituiti. Le loro modifiche sono perse, ma la sostituzione era confermata con *This cannot be undone*. | *Restore* di più file a Cestino spento, uno in una cartella di sola lettura | uguale | `ops/working_tree_guard.rs:2289` e `:1567` | 2¹ | dire i nomi dei file già sostituiti (S) | `prove/restorefile/` `r05_many_files_stopped_halfway_say_so` |
| **STASHAPPLY-W1** | Solo Windows: l'annullamento si ferma a metà e, chiuso il file, risponde *Nothing to undo*; una modifica resta nei file. Lo stash resta; la risoluzione persa era detta nella domanda. | *Undo Stash Apply* a Cestino spento, con un file aperto in un altro programma | — | `ops/stash.rs:1108` | 2¹ | controllare i file aperti anche a Cestino spento; ricordare l'apply finché l'annullamento non è finito (S) | `prove/windows/` `d1_undo_stash_apply_with_a_file_in_use_then_free` |
| **SUBMODULE-7** | La cartella del sottomodulo è già svuotata, ma si legge solo l'errore di git sul lock. A Cestino spento le modifiche sono perse, come diceva la domanda. Riprovare completa la cancellazione. | *Delete* di un sottomodulo mentre un altro git tiene `index.lock` | uguale con gli stessi due comandi | `ops/submodule.rs:3721` e `:2046` | 2¹ | guardare il lock prima di svuotare, e dire che cosa è già fatto (S) | `prove/submodule/` `falso_04_e2e_delete_stopped_by_a_lock_after_the_folder_is_emptied` |
| **WINDOWS-5** | Solo Windows: *Cancel* toglie il lock del commit aperto nel terminale. Il commit c'è, ma git dà un errore e lo stage resta vecchio. Nessun contenuto perso. | *Cancel* di un pull mentre in un terminale `git commit -a` aspetta l'editor | — | `git/left_locks.rs:138` | 2¹ | togliere solo i lock nati dopo la fine del fetch (S) | `prove/windows/` `c1_cancel_of_a_pull_leaves_the_lock_of_a_commit_in_a_terminal` |
| **ALTRUI-14** | *Discard all changes* toglie dalla cartella anche i file committati mai toccati. A Cestino spento si perdono le modifiche; i file committati tornano quando il ramo è di nuovo leggibile. | file che indica il commit del ramo vuoto, o illeggibile per un momento | uguale | `ops/working_tree_guard.rs:3820`, `ops/index.rs:640` | 3 | «nessun commit» solo se quel file non esiste; se non si legge, rifiutare e dirlo (M) | `prove/altrui-b/` `caccia_ab_14_ref_del_ramo_vuoto_a_cestino_spento` |
| **FORMATS-2** | I file scelti vanno nel Cestino, poi CtrlGit si ferma dicendo a torto che il nome non è UTF-8. L'azione resta a metà; i file si riprendono dal Cestino, ed è detto. Un file con `�` nel nome già cancellato dal disco non si riporta con *Restore*, nemmeno a Cestino spento. | *Discard* o *Restore This Version*, a Cestino acceso, di un file con il carattere `�` nel nome | diverso: nessun problema | `ops/index.rs:107` | 3¹ | controllare i nomi una volta sola, prima del Cestino (S) | `prove/formats/` `v2_v8_as_the_window` |
| **RESET-10** | Il rebase parte lo stesso e dice riuscito, ma i file ignorati che andavano messi da parte sono cancellati. Nessuno dice che la protezione è saltata. | la cartella `.git/ctrlgit-set-aside` non si può scrivere: stato artificiale, provato senza la finestra | uguale | `ops/set_aside.rs:248` | 3¹ | fermare il rebase anche per questi errori (S) | `prove/reset/` `aside__a_folder_that_cannot_be_written_stops_the_rebase` |
| **SETTINGS-6** | Il salvataggio dopo riporta l'intera voce al valore di partenza, senza copia né avviso: perse per esempio tutte le categorie, i repository recenti o quelli fidati. | `config.json` modificato a mano con CtrlGit aperto, con un valore del tipo sbagliato | — | `config.rs:2017` | 3¹ | fare una copia datata del file prima di riscriverlo (S) | `prove/settings/` `hand_edit_of_the_categories_while_running_keeps_them_or_a_copy` |
| **CHECKOUT-11** | I file tornano con altri permessi (una chiave privata `0600` diventa `0644`, leggibile da altri) e, su Windows, con i fine riga da LF a CRLF. La barra dice solo che sono riapplicati. | checkout con autostash; i fine riga solo con `core.autocrlf=true` | uguale a `git stash`; `git checkout` rifiuta | `ops/working_tree_guard.rs:4541` | 4¹ | rimettere i permessi dei file non tracciati; i fine riga dirli nella guida (S) | `prove/checkout/` `caccia_vc11_modes` |
| **CONFIGURAZIONI-8** | La patch esportata non si applica né con *Apply Patch* né con `git apply`: chi esporta e poi scarta se ne accorge tardi. Si recupera con `git apply --unidiff-zero`, non detto. | *Export Patch* con `diff.context=0` nella configurazione di git | uguale | `ops/patch.rs:501` | 4¹ | esportare sempre con tre righe di contesto (S) | `prove/configurazioni/` `c4_context_zero_exports_a_patch_that_does_not_apply` |
| **CONFLICT-8** | Lo script perde il permesso di esecuzione, su disco e in stage, senza avviso. Si vede nel diff e un comando lo rimette. Una riga scritta a mano resta LF in un file CRLF. | Linux e macOS, Cestino acceso: *Overwrite* su uno script in conflitto cambiato fuori da CtrlGit | — | `ops/conflict.rs:96` e `:807` | 4¹ | rimettere permessi e fine riga letti prima (S) | `prove/conflict/` `e14_overwrite_keeps_the_exec_bit` |
| **CONFLICT-W1** | Solo Windows: il permesso di esecuzione dato allo script dall'altro ramo si perde nel commit, senza avviso. Si rimette con `git update-index --chmod=+x`. | *Use incoming version* o *Save and mark resolved* su uno script che l'altro ramo ha reso eseguibile | uguale | `ops/conflict.rs:547` | 4¹ | dopo lo stage, rimettere il permesso se il merge lo dà (S) | `prove/conflict/` `w01_the_incoming_side_keeps_its_exec_bit` |
| **EDITOR-4** | Righe mai toccate cambiano fine riga, da LF a CRLF, ed entrano nel diff e nel commit. Nessun testo perso. | editor, file con fine riga misti: si aggiunge una riga vuota e più in basso ce n'è un'altra | — | `ui/inspector/code_editor.rs:896` | 4¹ | escludere l'inizio e la fine uguali prima di abbinare le righe (S) | `prove/editor/` `e2e_verifica_4_enter_in_a_mixed_text_file` |
| **LFS-9** | Nella patch o nel file salvato c'è solo il puntatore LFS, non il contenuto, e non è detto. Chi li tiene come copia non ha il lavoro. | esportare come patch le modifiche di un file LFS; *Save This Version As* solo se git è impostato per non scaricare i file LFS | uguale | `ops/patch.rs:791`, `ops/restore.rs:384` | 4¹ | nominare i file LFS nell'esportazione; non salvare un puntatore in silenzio (S) | `prove/lfs/` `osserva_25_patch_and_save_as` |
| **STAGELINES-10** (anche STASHAPPLY-5) | Gli spazi a fine riga spariscono dalle righe messe in stage o rimesse, per esempio gli a capo di Markdown. La scheda della funzione promette che restano. | *Stage Hunk* o *Discard Hunk* con `apply.whitespace=fix` impostato dall'utente | uguale | `ops/patch.rs:14` | 4¹ | `--whitespace=nowarn` in ogni `git apply` interno (S) | `prove/stagelines/` `stage_hunk_with_apply_whitespace_fix_keeps_the_line` |
| **STASHSAVE-4** | Può sparire una riga non in stage uguale a quella in stage, ma in un altro punto del file. Non è nello stash e *Pop* non la riporta. Si perde la posizione, non un testo unico. | *Stash Staged Changes Only* su un file anche cambiato fuori dallo stage, con la stessa riga aggiunta in due punti e righe spostate | uguale | `ops/stash.rs:32` | 4 | controllare che le modifiche non in stage restino uguali, se no rimetterle o rifiutare (M) | `prove/stashsave/` `s1_staged_only_takes_the_staged_line_not_the_same_one_elsewhere` |
| **BIGREPO-7** | La lista scritta a mano è riscritta come nomi di cartelle e i commenti spariscono. Alcune cartelle lasciano il disco con i loro file ignorati, per esempio un `.env`. | *Apply* dello sparse checkout con regole scritte a mano e la modalità *cone* accesa | diverso: avvisa, e `add` rifiuta | `ops/sparse.rs:38` | 5¹ | riconoscere le regole scritte a mano e trattarle come non *cone* (S) | `prove/bigrepo/` `vb_7_patterns_by_hand` |
| **CINQUEB-3** | Il `.git` della cartella è cancellato con tutti i suoi commit, rami e stash. Nessun recupero: *Undo* riporta i file, non il `.git`. | `git init` in una cartella tracciata, poi checkout, pull, merge, rebase o cherry-pick verso un commit dove al suo posto c'è un file o un link | uguale | `over_repositories.rs:136`, `ops/working_tree_guard.rs:5748` | 5¹ | rifiutare se il commit scrive un file dove c'è un repository; insieme al clone in una cartella ignorata, già in roadmap (M) | `prove/cinqueb/` `w_cinqueb_3_repository_in_a_tracked_folder` |
| **CINQUEB-4** | Un clone non tracciato è cancellato con la sua storia e il suo lavoro, e la barra dice riuscito. Nella lista il clone si vede. | cherry-pick di due commit, il primo aggiunge lì un sottomodulo e il secondo lo cambia in un file; il ramo ha un commit suo | uguale | `over_repositories.rs:136` | 5¹ | con CINQUEB-1: guardare anche i sottomoduli portati dai commit della serie (S) | `prove/cinqueb/` `w_cinqueb_4_pick_two_on_a_branch_gone_on` |
| **CINQUEB-5** | non descritto: vedi [sicurezza](#fuori-dalle-fasi-sicurezza) | — | — | — | 5¹ | nelle prove | nelle prove |
| **CINQUEB-6** | Il sottomodulo è cancellato con il suo lavoro: nessun controllo lo vede. Provato senza la finestra. | solo Linux: checkout o merge che sostituisce un sottomodulo con un nome non UTF-8 (vecchi nomi Latin-1) | uguale | `git/inproc_state.rs:1307`, `ops/working_tree_guard.rs:5748` | 5¹ | rifiutare quando il commit sostituisce un sottomodulo con un nome così (S) | `prove/cinqueb/` `c6_a_name_not_utf8` |
| **CINQUEB-7** | Un repository annidato nel sottomodulo è cancellato con il lavoro non committato. La barra dice, a torto, che il sottomodulo è al commit registrato. | *Update Submodule* con `submodule.<nome>.update=rebase`, se un commit locale ha lì un file al posto del repository | uguale | `ops/submodule.rs:330` | 5¹ | seguire i commit ribasati anche dentro il sottomodulo (M) | `prove/cinqueb/` `v_cinqueb_7_update_that_rebases` |
| **DISCARD-W1** (anche RESET-W1) | Solo Windows: lo scarto si ferma a metà e il file manca dalla cartella. La modifica è nel Cestino, ed è detto. Un secondo clic completa, ma con le due righe scelte il file resta cancellato. | rinomina di sole maiuscole in stage, poi *Discard all changes*, *Hard Reset* o scarto delle due righe, a Cestino acceso | diverso: `git reset --hard` riesce | `ops/working_tree_guard.rs:3698` | 5¹ | contare una volta sola i due nomi dello stesso file; togliere il nome nuovo prima di scrivere il vecchio (S) | `prove/discard/` `giro2_a_case_only_rename_by_every_way` |
| **LFS-6** | *Push without hooks* pubblica i puntatori Git LFS senza i file e dice *Push completed*. Qui non si perde niente subito, ma gli altri non possono estrarre quei file. Una pulizia LFS può poi cancellare l'unica copia. Rimedia `git lfs push`. | Regole LFS solo nel `.gitattributes` di una cartella, `pre-push` senza la parola `lfs`, e il suo rifiuto scavalcato | uguale (`--no-verify`), ma non promette altro | `hooks.rs:726`, `ops/remote.rs:1088` | 5¹ | usare la lettura che guarda già anche le cartelle (S) | `prove/lfs/` `v_lfs_6_push_without_hooks_from_its_button` |
| **RESET-5** | *Rebase … onto this* cancella i file ignorati di una cartella e dice *Rebased onto …*, senza domanda. Nessun recupero. La guida promette che sono protetti. | Cherry-pick fermo perché vuoto, o merge risolto tenendo il lato corrente; cartella un tempo tracciata, ora ignorata da ramo e base | uguale | `ops/set_aside.rs:240`, `ui/graph/canvas.rs:3679` | 5 | rifiutare il rebase con un'operazione in corso (S) | `prove/reset/` `caccia_reset__rebase_during_an_empty_cherry_pick_keeps_the_ignored_folder` |
| **RESET-6** | Un file pulito, salvato da un editor mentre il Cestino prende gli altri, è riscritto da *Hard Reset*, detto riuscito. Quel salvataggio è perso e non è nel Cestino. | Salvataggio in pochi millesimi di secondo; più file vanno nel Cestino, più il rischio dura | uguale, ma per un tempo molto più breve | `ops/working_tree_guard.rs:4953` | 5¹ | rileggere i file cambiati dopo il Cestino e fermarsi se ce n'è uno nuovo (S) | `prove/reset/` `hard__a_file_saved_while_the_bin_takes_the_others` |
| **RESTOREFILE-3** | Da Compare, *Restore Folder as in '…'* non nomina i file di una cartella che sta al posto di un file da riportare. Col Cestino spento sono persi. Col Cestino acceso ci vanno, e la barra lo dice. | Cestino spento (di norma è acceso) e una cartella col nome di un file tracciato | uguale, non chiede niente | `ui/app/prompt_modal.rs:1914`, `ui/app/restore_file.rs:115` | 5 | la stessa lettura del ripristino di un file solo, e i nomi nella domanda (S-M) | `prove/restorefile/` `caccia_restorefile__u1_restore_folder_names_what_no_list_shows` |
| **RESTOREFILE-4** | *Remove File, as Before This Commit* toglie una cartella intera, senza domanda, e parla di un file solo. Vanno via solo file uguali a `HEAD`: si vedono come cancellazioni in stage e tornano da lì. I file modificati sono chiesti. | Il commit aveva aggiunto un file, e oggi c'è una cartella con quel nome | uguale con `git restore`; `git checkout` rifiuta | `ops/restore.rs:192` e `:335` | 5 | rifiutare se il nome oggi è una cartella (S) | `prove/restorefile/` `caccia_restorefile__u2_remove_file_asks_before_it_removes_a_folder` |
| **RESTOREFILE-6** | Un file salvato mentre il suo ripristino aspetta in coda è sovrascritto senza domanda. Col Cestino spento il salvataggio è perso. Col Cestino acceso ci va, ed è detto. | Cestino spento, un commit con un hook lento in corso, *Restore This Version* e poi un salvataggio dello stesso file | uguale, sovrascrive senza chiedere | `ui/app/restore_file.rs:91` | 5 | ricontrollare al momento di scrivere e rifiutare se il file è cambiato (S) | `prove/restorefile/` `caccia_restorefile__u3_a_file_saved_while_the_restore_waits_is_kept_asked_or_binned` |
| **RESTOREFILE-10** | *Add to .gitignore* e *Track with Git LFS* lasciano nel file su disco solo la riga nuova: le altre regole spariscono. File ignorati, anche segreti, tornano non tracciati e *Stage all* li prenderebbe. Le regole si riprendono da `HEAD`. | Sparse checkout non a cono, fatto a mano: CtrlGit imposta solo quello a cono | — (per LFS scrive git-lfs) | `ops/gitignore.rs:85`, `ops/lfs.rs:462` | 5¹ | se il file manca su disco, partire dalla versione che git ha nell'indice (S) | `prove/restorefile/` `g01_adding_to_a_sparse_gitignore_keeps_its_rules` |
| **SETTINGS-7** | L'importazione delle impostazioni accetta qualunque oggetto JSON, come `package.json`, e lo dice riuscito. Preferenze e temi tornano ai valori iniziali. Si recupera: la domanda nomina il file e la barra dice dov'è la copia datata. | Si sceglie il file sbagliato e si conferma *Import settings* | — | `config.rs:2718` | 5¹ | rifiutare un file senza nessuna chiave `ctrlgit.` (S) | `prove/settings/` `vs7_import_of_package_json_by_the_button` |
| **SOTTOMODULI2-4** | *Deleted 'lib'*: spariscono anche i file ignorati, nascosti o *Assume Unchanged* di un sottomodulo annidato. Nessun recupero, Cestino vuoto. CtrlGit promette di rifiutare in questo caso, ma guarda solo il primo livello. | *Delete the file* su un sottomodulo in conflitto, eliminato da questo lato, con un altro sottomodulo dentro | uguale: `git rm` cancella gli ignorati | `ops/working_tree_guard.rs:6182` | 5¹ | controllare ogni livello, come fa già *Delete Submodule*; provata (S) | `prove/sottomoduli2/` `perde_3_the_deleting_side_loses_what_the_nested_submodule_hides` |
| **STASHSAVE-6** | *Quick Stash File* su un file rinominato mette via solo il nome nuovo. Il vecchio resta cancellato e in stage, e il commit dopo lo cancella. Il contenuto è nello stash: niente è perso. | File rinominato e in stage, mostrato in una riga sola (*Renamed from …*) | uguale con lo stesso percorso | `ui/inspector/mod.rs:2322`, `ui/inspector/file_tree.rs:1386` | 5¹ | passare allo stash anche il nome vecchio (S) | `prove/stashsave/` `caccia_n1_quick_stash_file_on_a_renamed_file` |
| **WORKTREE-8** | *Cancel clone* cancella anche i file messi dall'utente nella cartella d'arrivo, per esempio un `.env`. Non vanno nel Cestino. Il suggerimento dice che toglie solo ciò che ha scaricato. | Un file scritto nella cartella mentre il clone è in corso, poi annullato; molto raro | uguale | `ops/clone.rs:309` | 5¹ | togliere solo `.git`, e il resto solo se l'estrazione dei file era iniziata (S) | `prove/worktree/` `perde_i_file_messi_nella_cartella_durante_il_clone_annullato` |
| **DOMANDE-7** | *Find Lost Commits* dice *No lost commits* e rimanda al reflog di HEAD e dei rami. I commit rimasti solo nel reflog di un ramo remoto non sono però in nessuna lista di CtrlGit. Niente è perso: li mostra `git reflog origin/<ramo>`. | Dopo il force push di un altro; di solito sono commit altrui | — | `ui/app/reflog_view.rs:652` e `:358` | 6¹ | aggiungere i rami remoti al selettore del reflog, o nominarli nella frase (S) | `prove/domande/` `caccia_domande__commits_only_a_remote_branchs_reflog_holds` |
| **DOMANDE-8** | *Remove Remote* rassicura sui rami locali, ma non dice che i commit presenti solo sui rami del remoto restano senza nome. Si ritrovano nel reflog di HEAD, se il ramo era stato estratto qui, o con *Find Lost Commits*. | Ramo inviato, cancellato in locale, poi remoto tolto | uguale, in silenzio | `ui/app/prompt_modal.rs:4332` | 6¹ | contare quei commit e dirlo nella domanda, come *Force Delete* (S) | `prove/domande/` `caccia_domande__remove_remote_with_a_branch_only_there` |
| **REFS-8** | *Force Delete* offre un comando che riporta il ramo, ma non la descrizione, il ramo a monte, `pushRemote` e il reflog del ramo. I commit tornano. È solo un testo inesatto. | A ogni *Force Delete* di un ramo che aveva quei dati | uguale, ma non promette niente | `ui/app/prompt_modal.rs:5208`, `:5209`, `:5231` | 6¹ | dire nella domanda che vanno via anche ramo a monte e reflog (S) | `prove/refs/` `refs8_the_command_that_brings_a_branch_back_brings_what_it_had` |
| **SUBMODULE-9** | *Deinitialize* e *Delete* cancellano anche un repository dentro una cartella ignorata del sottomodulo. La domanda dice solo *1 ignored file(s) or folder(s)*. Col Cestino spento è perso con la sua storia; col Cestino acceso ci va intero. | Cestino spento e un repository in una cartella ignorata del sottomodulo | non confrontato | `ops/submodule.rs:2175`, `ui/app/submodules.rs:1587` | 6¹ | nominare i file ignorati e, a parte, i repository (S) | `prove/submodule/` `falso_06_a_repository_in_an_ignored_folder_is_only_an_ignored_folder` |
| **SUBMODULE-10** | Cancellando un sottomodulo, la domanda può offrire come *Its clone* il clone rimasto di un altro. Se si accetta, sparisce quello, con la sua storia, e resta quello giusto. La domanda ne mostra però il percorso. | Sezione di `.gitmodules` rinominata, e un vecchio clone con lo stesso nome; rarissimo | — | `ops/submodule.rs:3272` | 6¹ | non offrire il clone se il `.git` del sottomodulo porta altrove (S) | `prove/submodule/` `falso_05b_the_clone_is_found_by_name_not_by_the_git_file` |
| **WORKTREE-7** | *Remove Worktree and Delete 'fix' (Local & Remote)…* cancella sul server `origin/develop`, se `fix` lo segue. Il dialogo lo nomina, ma la casella è già spuntata. Nessun commit è perso: si rimedia con il push di `develop`. | `fix` nato da `origin/develop`, e un `develop` locale con gli stessi commit | — | `ui/sidebar/mod.rs:4180` e `:5029`, `ui/app/submodules.rs:727` | 6¹ | offrirlo solo se il ramo remoto ha lo stesso nome, o lasciare la casella spenta (S) | `prove/worktree/` `e2e_caccia_wt_upstream_altro_nome` |
| **COMMIT-4** (anche ALTRUI-6) | Se il commit è rifiutato per un sottomodulo a metà di un'operazione, sommario e descrizione spariscono dal box e non vanno nella cronologia. `Ctrl+Z` in ogni campo li riporta. | Sottomodulo in stage con un merge o un rebase aperto dentro; raro | — | `ui/inspector/mod.rs:2808` e `:2619`, `ui/app/actions.rs:1419`, `ui/app/graph_tab.rs:1990` | 7 | controllare prima di svuotare il box, o rimettere il messaggio (S) | `prove/commit/` `caccia_commit__u04_refused_for_a_submodule_keeps_the_message` |
| **COMMIT-11** | Un messaggio di commit oltre 64 KB svuota la cronologia dei messaggi di quel repository, senza dirlo e senza copia. Il commit riesce e tiene il suo messaggio: si perdono i precedenti dalla cronologia. | Un messaggio di almeno 65.537 byte; molto raro | — | `commit_message/history.rs:339` | 7¹ | non indicata (S) | `prove/commit/` `c06_a_huge_message_does_not_forget_the_others` |
| **COMMIT-13** | *Commit Staged Changes* dalla palette, durante un merge, usa una vecchia bozza e non il messaggio mostrato nel pannello. Il merge resta con un messaggio sbagliato. *Undo* rifiuta; si corregge con un amend. Senza bozza non committa, ma dice a torto che manca il sommario, che nel pannello c'è. | Merge in corso, una bozza rimasta nel box del commit, comando dato dalla palette | — | `ui/app/actions.rs:1399` | 7¹ | con un'operazione in corso, usare il messaggio del pannello (S) | `prove/commit/` `caccia_commit__u12_palette_commit_during_a_merge_uses_the_message_on_screen` |
| **COMMIT-15** | Una bozza messa da parte con la freccia su non torna più con la freccia giù, come invece promette la guida. `Ctrl+Z` la riporta, tranne ciò che è stato scritto nell'ultimo secondo: solo quello è perso. | Bozza, freccia su, un'altra scheda e ritorno | — | `ui/app/repo_view.rs:229` | 7¹ | al cambio di scheda rimettere anche la bozza, non solo azzerare la posizione (S) | `prove/commit/` `caccia_commit__u09_a_draft_put_aside_by_the_arrows_then_another_tab` |
| **SCIMMIA-4** | *Restart Conflicts* butta il messaggio scritto nel pannello del merge o del rebase e rimette quello di git. La domanda parla solo dei file. Il testo non è nella cronologia né altrove: nessun recupero. | Messaggio scritto, poi *Restart Conflicts* su tutti i conflitti e *Put markers back* | — | `ui/app/conflicts.rs:900`, `ui/inspector/operation_panel.rs:347` | 7¹ | non azzerare il messaggio, o salvarlo prima nella cronologia; non provata (S) | `prove/scimmia/` `vs4_restart_drops_the_message` |
| **TESTI-3** | Titolo e descrizione che si stanno scrivendo sono sostituiti, e non è detto. `Ctrl+Z` nel campo riporta il testo che era già fermo. Ciò che si scrive senza pause mentre l'AI risponde è perso. | *AI Generate* con un modello configurato, o un messaggio precedente scelto, con il box già scritto | — | `ui/app/messages.rs:198`, `ui/inspector/mod.rs:555`, `ui/app/repo_view.rs:230` | 7¹ | non sostituire un testo cambiato dopo il clic, oppure tenerlo per la freccia giù, e dirlo (S) | `prove/testi/` `caccia_testi__ai_over_typed`, `caccia_testi__previous_over_typed` (stampano l'esito, non falliscono) |
| **CONFLICT-9** | Lo strumento di merge si chiude e butta il testo scritto nell'Output e le scelte non salvate. La barra dice solo *Repository refreshed*. Nessun recupero. | Il file è risolto da fuori mentre si scrive, per esempio con `git add -A` nel terminale | — | `ui/app/refresh.rs:669` | 8¹ | dirlo e lasciare copiabile il testo dell'Output (S) | `prove/conflict/` `e10_picks_dropped_by_a_resolution_in_a_terminal_are_said` |
| **CONFLICT-10** | *Restart Conflicts* perde il permesso di esecuzione dato dal merge, e in un collegamento scrive i marcatori come destinazione. Non nomina una risoluzione solo in stage: resta soltanto un oggetto che trova `git fsck`. | File reso eseguibile dall'altro ramo, conflitto fra collegamenti, o risoluzione solo in stage | uguale nei primi due casi (`git checkout --merge`) | `ops/working_tree_guard.rs:6410` e `:6635` | 8¹ | non indicata (M) | `prove/conflict/` `c05_restart_keeps_the_exec_bit_the_merge_gave` |
| **CONFLICT-12** | *Apply Recorded Conflict Resolutions* registra anche un file risolto a metà: il prossimo conflitto uguale riceve quella risoluzione, e CtrlGit non ha un comando per dimenticarla. Con rerere spento non fa nulla ma dice *completed*. | File senza marcatori ma non finito, oppure rerere spento | uguale nel registrare, ma ha `git rerere forget`; con rerere spento tace | `ui/app/actions.rs:2379`, `ops/conflict.rs:941` | 8¹ | non indicata (S) | `prove/conflict/` `c14_rerere_run_records_nothing_of_a_file_left_wrong` |
| **CONFLICT-13** | *Save* dello strumento di merge sovrascrive senza domanda un file che un altro programma ha fatto crescere oltre 50 MB. La modifica di quel programma è persa. | Il file supera i 50 MB dopo l'apertura dello strumento; rarissimo | — | `ops/conflict.rs:65` | 8¹ | non indicata (S) | `prove/conflict/` `c08_a_file_grown_huge_since_it_was_opened_is_not_written_over` |
| **FORMATS-4** (anche CONFLICT-11) | *Restart Conflicts* su un file con le virgolette nel nome mette in conflitto un altro file, che perde la versione solo in stage, senza dirlo. Con un a capo nel nome, o in SHA-256, il conflitto non torna; il file risolto è nel Cestino. | File modificato da un lato e cancellato dall'altro, con un nome così (impossibile su Windows), o repository SHA-256 | diverso: con `-z` prende il nome giusto | `ops/working_tree_guard.rs:6487` | 8¹ | passare il nome a git con `-z`, e zeri lunghi quanto l'id (S) | `prove/formats/` `f4_restart__a_modify_delete_with_quotes_leaves_the_other_file_alone` |
| **CHECKOUT-9** | Cambiando ramo, l'autostash tiene la versione del ramo, butta la modifica e dice *applied again*. La modifica si ritrova solo fra gli stash tolti (*Find dropped stashes*), e non è detto. | File con `merge=ours` e quel driver configurato; raro | `git stash pop` uguale; `git checkout` rifiuta | `ops/branch.rs:944` | 10¹ | se dopo il pop un file dello stash è uguale a `HEAD`, tenere lo stash e nominarlo (S-M) | `prove/checkout/` `a4_merge_driver_ours` |
| **FUZZREFS-3** | *Undo* di un *Mixed Reset* rimette su disco un file che l'utente aveva cancellato. Si perde solo la cancellazione, nessun contenuto. La scheda del catalogo promette che i file non sono toccati. | *Mixed Reset*, poi si cancella a mano un file che il commit tolto cambiava, poi *Undo* | uguale (`git reset --keep`) | `ops/undo.rs:586` e `:83` | 10¹ | rifiutare se manca dal disco un file che c'è in `HEAD` e nella destinazione; con UNDO-2 (S) | `prove/fuzzrefs/` `f3_undo_of_a_mixed_reset_leaves_a_deleted_file_deleted` |
| **RESET-2** | *Mixed Reset* butta senza domanda una versione che stava solo in stage. Resta un oggetto che trova solo `git fsck`, e non è detto. Il file su disco è intatto. *Undo* non riporta lo stage. | File in stage e poi modificato ancora, o file nuovo in stage e cancellato dal disco | uguale, in silenzio | `ops/replay.rs:249`, `ui/app/graph_tab.rs:1766`, `ui/app/reflog_view.rs:1024` | 10 | chiedere, nominando i file, solo se ci sono versioni così; correggere la scheda del catalogo (M) | `prove/reset/` `caccia_reset__mixed_over_a_staged_version` |
| **RESET-9** | Dopo un *Mixed Reset* le modifiche fuori dal cono non sono in lista e mancano dal commit rifatto. Restano nel commit di prima, nel reflog, ma non è detto. *Undo* rifiuta. Il *Soft Reset* invece le tiene in stage. | Sparse checkout, e il commit tolto toccava file fuori dal cono | uguale | `ops/replay.rs:249` | 10¹ | dirlo nella barra e consigliare il *Soft Reset* (S) | `prove/reset/` `mixed__over_a_commit_with_files_outside_the_sparse_checkout` |
| **SOTTOMODULI2-5** | Il commit del sottomodulo messo in stage torna non in stage, e il messaggio non lo dice. Nessun file o commit va perso. Basta rimetterlo in stage; se il sottomodulo si è spostato intanto, niente dice quale commit era. | *Merge* o *Pull* rifiutato con un commit di sottomodulo in stage | uguale dalla 2.39.5; la 2.35.8 lo tiene in stage | `ops/replay.rs:11`, `ops/pull_steps.rs:162` | 10¹ | rifiutare prima e nominare il sottomodulo (S) | `prove/sottomoduli2/` `perde_4_a_refused_merge_unstages_the_submodules_commit` |
| **SUBMODULE-8** | Dopo *Deinitialize* la versione in stage di un file, diversa da quella su disco, non è nel Cestino e la domanda non lo dice. Resta nel clone finché *Initialize* non la sovrascrive: poi è persa. | File del sottomodulo in stage e poi modificato ancora | non confrontato | `ops/submodule.rs:1926` e `:2019` | 10¹ | una riga nella domanda (S) | `prove/submodule/` `perde_12_the_staged_version_is_in_neither_the_bin_nor_the_clone_after_initialize` |
| **SUBMODULE-11** | *Add Submodule* mette in stage tutto `.gitmodules`. Una versione diversa, che stava solo in stage, è sostituita e persa. Le modifiche non in stage entrano in stage. La barra non lo dice. | `.gitmodules` già modificato, in stage e diverso su disco | uguale | `ops/submodule.rs:845` | 10¹ | aggiungere la nota che *Delete* ha già (S) | `prove/submodule/` `falso_11_add_replaces_the_staged_gitmodules` |
| **UNDO-11** | Il Redo di un commit lascia in stage il contrario di quel commit: un commit fatto subito dopo lo annullerebbe. I file sono intatti e la lista in stage lo mostra. Niente è perso subito. | *Undo* di un commit, *Unstage all*, poi `Ctrl+Y` | uguale (`git reset --soft`) | `ops/undo.rs:603` | 10¹ | se lo stage è uguale a `HEAD`, rifare con un reset misto (S) | `prove/undo/` `redo_commit__after_unstage_all_leaves_no_change_undoing_it` |
| **STATUSREAD-3** | In un worktree collegato, un file non tracciato può mancare dalla lista: così non finisce in stage né nel commit. Nessun file è cancellato. | Configurazione con `includeIf "gitdir:<repo>/.git"` che imposta `core.excludesFile`; le forme più usate vanno bene | diverso, mostra il file | `git/inproc.rs:134` | 11¹ | in questo caso lasciare la lettura a git, o rileggere la configurazione (S-M) | `prove/statusread/` `linked_worktree__an_include_for_the_main_repository_hides_untracked_files` |
| **STATUSREAD-4** | La lista può mostrare in stage i file sbagliati, fino alla scrittura successiva dell'indice: si può committare altro da ciò che si vede. Nessun file è perso. | Indice riscritto con orario uguale o più vecchio: `.git` ripreso da un backup, orologio indietro; atteso, non provato, su dischi exFAT o FAT32 | diverso, mostra lo stato vero | `git/inproc.rs:969` e ogni altra lettura dell'indice | 11¹ | rileggere l'indice se dimensione o orario sono diversi, o se è di questo secondo (S) | `prove/statusread/` `coarse_times__an_index_written_twice_in_a_second_is_read_once` |
| **UNDO-8** | Un revert o cherry-pick fermo non è visto: niente pannello, e *Undo* toglie l'ultimo commit invece di rifiutare. Si perdono lo stato e il messaggio dell'operazione; la risoluzione resta in stage. | repository in formato *reftable* (raro), revert avviato dal terminale | uguale | `git/gitdir.rs:918`, `:921` | 11¹ | in *reftable* chiedere a git se c'è un revert o un cherry-pick (S-M) | `prove/undo/` `undo_refuses_during_a_revert_or_a_cherry_pick_on_reftable` |
| **WINDOWS-2** | non descritto: vedi [sicurezza](#fuori-dalle-fasi-sicurezza) | — | — | — | 11¹ | nelle prove | nelle prove |
| **ALTRUI-12** | Il doppio clic su *Pop* applica e toglie due stash. Le modifiche sono tutte nei file, ma mescolate; la versione solo in stage può perdersi. Lo stash tolto torna con *Find dropped stashes*, non detto. | due stash e doppio clic, su un repository piccolo | uguale | `ui/app.rs:3646`, `ui/app/actions.rs:1976` | 12 | togliere solo lo stash mostrato, come fa il menu del bottone, anche dalla palette (S) | `prove/altrui-b/` `caccia_ab_12_doppio_clic_su_pop` |
| **DISCARD-5** | Un file nuovo sparisce dal disco e dallo stage e non è nel Cestino, che la domanda prometteva. Il contenuto resta solo fra gli oggetti di git (`git fsck`), e l'app non lo dice. | file segnato con `git add -N` e messo in stage dal terminale a domanda aperta | diverso | `ops/index.rs:1202`, `:1221`, `:1242` | 12¹ | rileggere quei file prima di agire, o metterli nel Cestino (S) | `prove/discard/` `d5_an_intent_to_add_file_staged_before_the_discard_runs` |
| **PUSH-11** | Cancellare `team/x/foo` cancella il ramo `x/foo` del remoto `team`, e l'esito dice il contrario. Si perde un ramo sul server sbagliato; la domanda però nomina quello che cancellerà davvero. | remoti `team` e `team/x` insieme (git 2.56 non li crea più) | — | `ops/branch.rs:1192` | 12¹ | dividere remoto e ramo come fa già la barra laterale (S) | `prove/push/` `PUSH_11_delete_remote_branch_con_un_remoto_col_nome_a_cartella` |
| **REFS-9** | Il fast-forward di un alias del ramo estratto sposta quel ramo e lascia in stage modifiche che tolgono il lavoro arrivato. Subito non si perde niente; un commit dato così annulla quel lavoro. | alias di ramo creato a mano con `git symbolic-ref` (molto raro) | uguale | `ops/branch.rs:403-437` | 12¹ | risolvere l'alias prima del confronto con il ramo estratto (S) | `prove/refs/` `refs6_fast_forward_of_another_name_of_the_branch_checked_out` |
| **UIRACE-5** | *Force Delete (-D)* cancella anche i commit fatti dopo la domanda e dà il codice vecchio: il comando offerto riporta il ramo senza quei commit. Si ritrovano nel reflog o in *Find Lost Commits*. Vale anche per un tag annotato rifatto. | commit sul ramo a domanda aperta | uguale, ma dà il codice vero | `ui/app/prompt_modal.rs:5267`, `:6217`, `ops/branch.rs:1051` | 12 | cancellare solo se il ramo è ancora dove la domanda l'ha letto (S) | `prove/uirace/` `caccia_uirace__force_delete_of_a_branch_that_got_a_commit` |
| **UIRACE-10** (anche STASHAPPLY-10, RESET-7) | Cinque conferme non rileggono che cosa è cambiato. Vanno via uno stash nuovo, i commit di un altro ramo (né la domanda né l'esito di *Hard Reset* dicono quale), righe appena scritte, un blocco gemello, commit di un collega mai scaricati (vedi PUSH-2). I primi due si recuperano, il secondo con *Undo* o dal reflog. | *Clear All Stashes*, *Hard Reset*, *Discard* a Cestino spento, *Discard Hunk*, *Delete Remote Branch*; qualcosa cambia a domanda aperta, per esempio il ramo da un terminale | quasi sempre uguale | `ops/stash.rs:1328`, `ops/replay.rs:292`, `ui/app/prompt_modal.rs:37`, `ops/index.rs:1026`, `ops/patch.rs:27`, `ops/branch.rs:1184` | 12¹ | dare all'azione ciò che la domanda mostrava e rifiutare se è cambiato (S ciascuna) | `prove/uirace/` `caccia_uirace__clear_stashes_takes_one_made_since_the_question` e altri quattro; `prove/reset/` `caccia_reset__hard_confirmed_after_the_branch_changed_in_a_terminal` |
| **UIRACE-9** | Un push cliccato dopo un commit in coda può partire prima. Niente va perso: il commit resta da inviare, anche se è stato detto *Push completed*. | qualcosa già in stage, poi *Stage all* lento, Commit e *Push* di seguito (1 volta su 8) | — | `ui/app/repo_work.rs:129-158` | 13¹ | dare il turno alle azioni nell'ordine dei clic (S-M) | `prove/uirace/` `caccia_uirace__a_push_clicked_after_a_queued_commit_sends_it` |
| **BIGREPO-6** | *Sparse checkout turned off: every file is back* è detto anche se git ha lasciato fuori dei file. Niente va perso: quei file compaiono nella lista come cancellati. | un file dell'utente sta dove git deve scrivere | diverso, avvisa | `ui/app/large_repo.rs:301`, `ops/sparse.rs:232` | 14¹ | leggere l'avviso di git e dirlo (S) | `prove/bigrepo/` `caccia_sparse_off_says_every_file_is_back` |
| **CANCEL-4** | *Drop cancelled* è detto quando il commit è già tolto (*Undo* lo rimette). Nella riscrittura di un messaggio e in *Discard Submodule Changes* esce un motivo falso, e niente è cambiato. Niente va perso. | *Cancel* durante le ultime letture, a lavoro finito | — | `interactive_rebase.rs` dopo `:1341`, `ops/reword.rs:190`, `ops/submodule.rs` | 14¹ | non accettare più *Cancel* dopo il comando che scrive (S) | `prove/cancel/` `v1_a_plan_finished_is_not_said_cancelled` |
| **CHECKOUT-10** | *Reset Local to Here* dice solo *Reset failed*, ma l'app è già passata sull'altro ramo. Niente va perso; si rischia di fare il commit sul ramo sbagliato, perché il cambio si vede solo in alto. | un file non tracciato ferma il reset | diverso, non muove niente | `ops/branch.rs:371`, `:464` | 14¹ | dire che il ramo è cambiato ma non è stato resettato (S) | `prove/checkout/` `g1_reset_local_half` |
| **CHIUSURA-5** | *Quitting now stops Git midway* è falso: git continua e il commit può farsi lo stesso, a finestra chiusa. Con un cambio di ramo le modifiche restano in un autostash fra gli STASHES. Se CtrlGit è ucciso alla fine dell'*Undo* di un *Drop*, un ramo appoggiato sopra resta indietro. Niente di questo è detto; niente va perso. | *Quit now* mentre un commit o un checkout è in corso, o CtrlGit ucciso | — | `ui/app/repo_tabs.rs:453-463`, `ui/app.rs:6839` | 14¹ | fermare davvero git, come per MERGEPULL-2, e nominare le modifiche messe da parte (S) | `prove/chiusura/` `s2-quit-during-commit.sh`, `s4-close-during.sh` |
| **COMMIT-8** | *Commit cancelled* è detto quando il commit è già fatto, e il messaggio torna nel box come se fosse da rifare. Il push chiesto non parte. Niente va perso. | *Cancel* mentre gira l'hook `post-commit` | — | `ui/app/action_check.rs:245`, `ui/app/messages.rs:510-530` | 14¹ | se `HEAD` si è mosso, dire che il commit è fatto (S) | `prove/commit/` `caccia_commit__u03_cancel_during_post_commit` |
| **CONFIGURAZIONI-5** | *Push completed*, ma il ramo non è stato inviato. Niente va perso; l'unico segno è il bottone, che resta *Push ↑1*. | `push.recurseSubmodules=only`, anche senza sottomoduli | uguale, ma lo fa capire | `ops/remote.rs:1172-1194` | 14¹ | con `only`, dire che il ramo non è stato inviato (S) | `prove/configurazioni/` `c6_push_only_the_submodules_says_done` |
| **DISCARD-8** | La domanda dice che una cancellazione è in stage e che i file saranno riscritti: non è vero. Niente va perso, i file oltre il link restano intatti. La frase esagera il pericolo. | cartella tracciata sostituita da un link | — | `ops/working_tree_guard.rs:619` | 14¹ | non indicata (S) | `prove/discard/` `d11_a_folder_replaced_by_a_link` |
| **DOMANDE-10** (anche USCITE-7) | *Hard Reset* promette *Undo puts those commits back*, ma *Undo* rifiuta. Niente va perso: il ramo non si è mosso, *Abort* lo riporta e i commit sono nel reflog. | reset a una fermata di un rebase | — | `ui/app/prompt_modal.rs:1767`, `ops/undo.rs:701` | 14¹ | a operazione in corso togliere la promessa e nominare *Abort* o il Reflog (S) | `prove/domande/` `d5_undo_puts_back_the_commits_of_a_hard_reset_during_a_rebase` |
| **DOMANDE-11** | *Delete Tag* dice che il prossimo fetch riporta il tag, ma il fetch non lo riporta. Si perde il tag locale; sul remoto c'è ancora. | `remote.<nome>.tagOpt=--no-tags` | uguale | `ui/app/prompt_modal.rs:1621` | 14¹ | con `--no-tags` non prometterlo e indicare il ripristino dal remoto, insieme a REFS-7 (S) | `prove/domande/` `d9_the_next_fetch_brings_a_tag_back` |
| **FORGEHOOKS-5** | *Check Out Pull Request* dice che è fallito e nomina solo `pr-7`, ma il ramo è cambiato: il commit seguente va lì. Il lavoro resta tutto e la finestra mostra subito il ramo nuovo. | checkout con `gh` e un file modificato, o due rami con commit propri | — | `forge.rs:2391-2428` | 14 | dopo un errore di `gh` rileggere il ramo e, se è cambiato, fermarsi e dirlo (S) | `prove/forgehooks/` `r02_a_dirty_tree_is_not_moved_by_a_checkout_said_failed` |
| **FORGEHOOKS-7** | *Could not create the worktree* è detto quando cartella e ramo ci sono. I file da portare (`.env`) non sono copiati e i sottomoduli non sono presi, e non è detto. Niente va perso. | l'hook `post-checkout` fallisce | uguale, ma si capisce che c'è | `ui/app/prompt_modal.rs:4532`, `ops/worktree.rs:48` | 14¹ | non indicata (S) | `prove/forgehooks/` `h05_a_worktree_added_with_a_failing_post_checkout_is_said_added` |
| **FORGEHOOKS-8** | Il messaggio dice che `pr-7` ha commit che la pull request non ha, ma non ne ha: è un file modificato a fermare l'aggiornamento. Il motivo vero segue nella stessa frase. Niente va perso. | secondo checkout della stessa pull request, senza `gh`, con un file modificato | diverso | `forge.rs:2937-2939` | 14¹ | non indicata (S) | `prove/forgehooks/` `r03_the_branch_checked_out_with_a_dirty_file_says_why_it_was_not_updated` |
| **FUZZFILES-4** | *Discard all* dice *Nothing was discarded* dopo aver tolto un file nuovo che era solo in stage. Quel file si perde: la domanda lo aveva nominato, il messaggio dopo lo nega. | Cestino spento, una cartella di soli file ignorati al posto di un file, nessun'altra modifica | — | `ops/index.rs:1311-1334` | 14¹ | contare anche i file nuovi che sono solo in stage (S) | `prove/fuzzfiles/` `f3_nothing_was_discarded_after_emptying_the_staging_area` |
| **FUZZFILES-5** | Il *Drop* dell'ultimo commit dice *Nothing was dropped*, ma un file già committato è sparito dal disco; *Reset Local* lo cancella e non lo dice. *Discard* lo rimette. | file aggiunto con `git add -N` e segnato *Skip Worktree*; con git da solo basta un file nuovo in stage, segnato e poi modificato | uguale | `interactive_rebase.rs:929`, `ops/undo.rs:83`, `ops/branch.rs:326` | 14¹ | dopo un rifiuto confrontare lo stato e dire, o rimettere, i file spariti (S) | `prove/fuzzfiles/` `v5_drop_the_last_commit` |
| **GIORNATA-3** | *Branch Has Diverged* dice *Someone probably rebased or force-pushed*, ma il collega ha solo fatto un push. Niente va perso. La frase spinge verso *Reset Local to Here*, che toglie i propri commit: li conta, e *Undo* li riporta. | doppio clic su `origin/main` con un commit nuovo per parte | diverso, dice solo che i rami divergono | `ui/app/prompt_modal.rs:4838` | 14¹ | togliere la causa e nominare *Pull*; correggere anche `USER_GUIDE.md:223` (S) | `prove/giornata/` `giornata_3_a_plain_divergence_is_not_called_a_force_push` |
| **GIORNATA-4** | Il secondo *Undo* dice *use Redo to restore it* e intanto spegne *Redo*. Niente va perso: `Ctrl+Y` funziona ancora, le modifiche sono in stage e il commit è nel reflog. | *Undo* premuto due volte, poi il pulsante *Redo* | — | `ui/app.rs:4620` | 14¹ | se un *Undo* è rifiutato, lasciare *Redo* com'era (S) | `prove/giornata/` `giornata_4_redo_stays_after_an_undo_that_says_to_use_it` |
| **GIORNATA-5** | Il *Pull* consigliato dal dialogo fallisce sempre: *There is no tracking information*. Niente va perso. L'altra scelta del dialogo, *Force Push*, toglie dal remoto i commit del collega, ma li nomina e chiede. Se ne esce con *Set Upstream…*, che il dialogo non nomina. | primo push di un ramo che sul remoto c'è già | uguale: `git pull` da solo fallisce, `git pull origin login` riesce | `ui/app/prompt_modal.rs:1142`, `ui/app/push_refusal.rs:258` | 14¹ | senza upstream, usare il remoto e il ramo del push rifiutato (S) | `prove/giornata/` `giornata_5_the_pull_of_a_refused_first_push_pulls` |
| **MERGEPULL-6** | Un pull fermo su un conflitto è detto *Pull failed: Git error: From ...*, senza nominare il conflitto né le modifiche messe da parte. Niente va perso: pannello, *Abort* e strumento di merge ci sono. Succede anche con i commit già scaricati e con *Pull (Rebase)*. | pull con merge che scarica lui i commit in conflitto | diverso, nomina il conflitto | `git/exec.rs:1755-1775`, `ui/app/conflicts.rs:1649` | 14 | riconoscere la fermata dai conflitti letti, non dal testo di git (S) | `prove/mergepull/` `e2e_mp_a_pull_stopped_on_conflicts_is_said_as_a_stop` |
| **MERGEPULL-7** | *Merged 'feature'* è detto quando il merge non è concluso: le modifiche sono solo in stage. Un autostash può restare da parte fino al commit, e non è detto. Niente va perso. | `--squash` o `--no-commit` in `branch.<nome>.mergeOptions` (raro) | diverso, lo dice | `ops/replay.rs:11-15`, `ui/app/actions.rs:2741` | 14¹ | controllare che il ramo contenga davvero il commit unito (S) | `prove/mergepull/` `merge_into_current__a_squash_or_no_commit_is_not_said_merged` |
| **OPERATION-4** (anche ALTRUI-3) | *Continue revert completed*, ma uno dei commit scelti non è stato annullato. Nessun file va perso. Se c'era lavoro in stage, può finire in un commit al posto del revert. Il pannello dice *All conflicts resolved* anche per un passo che git non ha mai avviato. | revert di più commit con modifiche in corso, poi *Git: Continue Revert* dalla palette; dai pulsanti solo con qualcosa in stage | uguale | `ops/operation.rs:713`, `:730` | 14 | rifare il passo mai partito, o dire quale commit è rimasto fuori (S-M) | `prove/operation/` `op4_core_continue_revert_leaves_a_commit_out` |
| **OPERATION-8** | *revert aborted* è detto quando git non ha rimesso niente: i revert già fatti restano nel ramo. L'avviso di git è solo nella *Git Console*. Niente va perso. | più revert insieme e un commit fatto a mano durante la fermata, poi *Abort Revert* | diverso, avvisa | `ops/operation.rs:1278` | 14¹ | se git dice che non ha riavvolto, dirlo (S) | `prove/operation/` `op9_abort_revert_with_head_moved_says_aborted` |
| **PICKAPPLY-12** | *Export Working Changes as Patch* non dice che lascia fuori la versione solo in stage e i file *Assume Unchanged*. Chi la usa come copia e poi scarta li perde. | patch usata come copia di sicurezza; con `diff.context=0` CtrlGit non la riapplica | — | `ops/patch.rs:791`, `:500` | 14¹ | nominarli nel dialogo e fissare le righe di contesto (S) | `prove/pickapply/` `e3_the_working_patch_has_or_names_every_uncommitted_change` |
| **PUSH-7** | *Push Rejected* accusa il ramo che è stato inviato, mentre il rifiuto riguarda un altro ramo o un altro indirizzo. *Pull* non serve e il push dopo è rifiutato di nuovo. Niente va perso. | `push.default=matching`, o un remoto con due indirizzi di push | — | `ui/app/messages.rs:1262-1318`, `ops/remote.rs:1469` | 14¹ | leggere dal rapporto di git quale ramo e quale indirizzo ha rifiutato (S-M) | `prove/push/` `PUSH_7_matching_il_dialogo_parla_del_ramo_sbagliato` |
| **PUSH-10** | *Push completed*, ma il ramo estratto non è partito. Niente va perso: i commit restano solo qui e il bottone resta *Push ↑1*. | `remote.<nome>.push` nomina un altro ramo | uguale, ma lo fa capire | `ops/remote.rs:1123` | 14¹ | non indicata (S) | `prove/push/` `PUSH_10_push_completed_senza_mandare_il_ramo_estratto` |
| **REBASE-13** | *Drop failed* è detto quando i commit sono già tolti dal ramo. Niente va perso, e *Undo* è acceso. | un ramo impilato sui commit tolti non si può spostare (file di lock) | — | `interactive_rebase.rs:930-955` | 14¹ | non indicata (S) | `prove/rebase/` `t22_a_drop_done_whose_stacked_branch_cannot_move_is_not_said_failed` |
| **REFS-7** | *Delete Tag* promette *the next fetch brings it back*, ma torna un tag diverso. Si perdono il messaggio e la firma del tag locale; il suo codice è solo nella *Git Console*, non detto. | il remoto ha un altro tag con lo stesso nome sullo stesso commit; con più tag, anche su un altro | diverso, non promette niente | `remote_tags.rs:92`, `:272`, `ui/app/prompt_modal.rs:1621` | 14¹ | confrontare anche il codice del tag, non solo il commit (S-M) | `prove/refs/` `refs7_a_tag_the_remote_has_on_the_same_commit_with_another_message` |
| **RESET-W2** | Non si perde niente. La domanda di *Hard Reset* dice che un file pulito sarà buttato; a conferma spenta il reset è rifiutato con un motivo falso: *which no commit holds*, ma il file è nell'ultimo commit. | solo Windows, reset oltre una rinomina di sole maiuscole | diverso, il reset riesce | `ops/replay.rs:318` (la frase) | 14¹ | non contare come nuovo un file tracciato con altre maiuscole (S) | `prove/reset/` `hard_over_a_case_rename_with_nothing_changed` |
| **RESTOREFILE-11** | *Tracked '\*.psd' with Git LFS* è detto anche se `.gitattributes` non è cambiato. Nessun file perso, ma i file grandi finiscono poi in git normale. | `.gitattributes` in sola lettura | diverso: esce con successo, ma l'errore si legge | `ops/lfs.rs:462`, `ui/app/graph_tab.rs:345`, `ui/settings/mod.rs:237` | 14¹ | rileggere le regole dopo il comando (S) | `prove/restorefile/` `verifica_rf__e11_lfs_track` |
| **RESTOREFILE-12** | *Remove File, as Before This Commit* sposta il file nel Cestino, poi dice *failed*. Non si perde niente: il messaggio dice che il file è nel Cestino. A Cestino spento non si muove niente. | file non più tracciato, per esempio un `.env`, Cestino acceso | diverso, rifiuta e lascia il file | `ops/restore.rs:192` | 14¹ | rifiutare prima di toccare il file (S) | `prove/restorefile/` `verifica_rf__e12_remove_env` |
| **RESTOREFILE-13** | *Added … to .gitignore* è detto anche se non è stato scritto niente e il file resta non tracciato. Nessun contenuto perso. | la regola c'è già, ma una riga più sotto la annulla | — | `ops/gitignore.rs:20-33` e `:110` | 14¹ | guardare quale regola vale alla fine (S) | `prove/restorefile/` `verifica_rf__e13_gitignore` |
| **RESTOREFILE-W1** | *Restore* da Compare dice fatto, ma il file non è più sul disco. Non si perde niente: la versione è in stage, la modifica non committata va nel Cestino, un secondo *Restore* rimette il file. | solo Windows, rinomina di sole maiuscole | uguale | `ops/restore.rs:231` | 14¹ | se i due nomi sono lo stesso file, togliere prima e scrivere dopo (S) | `prove/restorefile/` `w1_a_rename_by_case_is_restored_and_the_file_is_there` |
| **SCIMMIA-2** | *Could not skip commit X* è detto quando X è già stato saltato, con la sua risoluzione. Si perde solo ciò che la domanda chiedeva di buttare, ma il messaggio è falso. Lo stesso con *Continue*. | *Skip commit*, e il commit dopo si ferma per un motivo che non è un conflitto | diverso, non dice che il salto è fallito | `ui/app/graph_tab.rs:84`, `ui/app/conflicts.rs:1649` | 14¹ | rileggere a che commit si è fermi e dirlo (S) | `prove/scimmia/` `caccia_scimmia__finding_skip` |
| **SETTINGS-8** | *Removed the global commit template* è detto mentre git usa ancora quel modello. *Could not set the commit signing* è detto con il formato della firma già cambiato. Nessun contenuto perso. | valore scritto in un file incluso da `~/.gitconfig`, o due chiavi di firma | diverso, esce con un errore | `commit_message.rs:127`, `ops/index.rs:1464-1484`, `ui/app.rs:4796` | 14¹ | rileggere il valore in vigore; scrivere la chiave prima del formato (S) | `prove/settings/` `removing_the_global_template_set_in_an_included_file_says_the_truth`, `signing_settings_refused_halfway_leave_nothing_changed` |
| **STASHSAVE-7** | *Stash completed* è detto per uno stash vuoto. Non si perde niente: il repository annidato resta sul disco. | nella lista delle modifiche c'è solo un repository annidato | uguale, ma scrive che lo ignora | `ui/app/git_autostash.rs:322`, `ops/stash.rs:80-87` | 14¹ | non contare i repository annidati, e dirlo (S) | `prove/stashsave/` `caccia_e1_stash_of_only_a_nested_repository` |
| **UIRACE-8** | *Clean Up Branches* dice che i commit restano nel reflog, ma a volte non sono in nessun reflog. Li trova solo *Find Lost Commits*, finché git non pulisce. Il messaggio finale non dà i codici. | ramo usato in un worktree poi tolto, cancellato con *-D* | diverso, stampa il codice di ogni ramo | `ui/app/branch_tools.rs:248` | 14 | frase vera e codici nel messaggio (S) | `prove/uirace/` `caccia_uirace__clean_up_says_the_commits_stay_in_the_reflog` |
| **UNDO-10** | *Undid the last commit; its changes are staged* è falso: il commit c'è ancora, con il messaggio di prima, e niente è in stage. Non si perde niente. | *Undo* dopo *Edit commit message…* sull'ultimo commit | — | `ops/undo.rs:794` | 14¹ | dire che è stata annullata la modifica del commit (S) | `prove/undo/` `undo_of_a_reword_says_what_it_did` |
| **EDITOR-7** | A ogni salvataggio dopo il primo appare *File Changed on Disk*, ma nessuno ha cambiato il file. *Reload from Disk* fallisce. Non si perde niente: il file è scritto intero e il testo resta nell'editor. | un testo che nell'editor supera 1 MB | — | `ui/inspector/code_editor.rs:402` | 15¹ | confrontare prima data e dimensione del file, o leggerlo fino alla lunghezza salvata (S) | `prove/editor/` `caccia_a_text_grown_past_the_limit` |
| **TESTI-2** | Il piano nuovo prende il posto di quello che si sta scrivendo, senza domanda. Si perdono messaggi, azioni, ordine ed *exec*, nessun commit. *Cancel* non riporta il piano di prima: va riscritto. | un altro *Interactive Rebase*, dal menu di un ramo o dalla palette, con un piano modificato e non avviato | diverso: il primo piano resta nell'editor | `ui/app.rs:3979`, `:4116`, `:4176` | 15¹ | tenere il piano modificato e dire di avviarlo o annullarlo prima (S) | `prove/testi/` `caccia_testi__plan_replaced` (stampa l'esito, non fallisce) |
| **SETTINGS-5** | Il repository perde la scheda all'avvio; con un clic esce anche dai recenti e dalla sua categoria. Il messaggio dà una causa falsa, *no longer a Git repository*, e non nomina la categoria. Si rimette a mano. | disco esterno o cartella di rete staccati per un momento | — | `ui/app.rs:1586`, `ui/app/repo_tabs.rs:906` | 16¹ | se manca anche la cartella madre, tenere tutto e dire che ora non è raggiungibile (S-M) | `prove/settings/` `repositories_on_a_disk_away_for_a_moment_keep_their_tab_and_category` |
| **ALTRUI-10** | non descritto: vedi [sicurezza](#fuori-dalle-fasi-sicurezza) | — | — | — | sicurezza | nelle prove | nelle prove |
| **RESTOREFILE-14** | non descritto: vedi [sicurezza](#fuori-dalle-fasi-sicurezza) | — | — | — | sicurezza | nelle prove | nelle prove |
| **COMMIT-9** | I rami impilati restano sui commit vecchi e il dialogo non lo dice: lo stesso lavoro esiste due volte. Nessun commit perso. | *Edit commit message…* su un commit vecchio, con `rebase.updateRefs=true` | diverso con quella impostazione, uguale senza | `ops/reword.rs:255-266` | riscritture¹ | spostare i rami, o almeno dirlo nel dialogo (S-M) | `prove/commit/` `c08_reword_and_a_stacked_branch` |
| **FUZZREFS-2** | *Fixed up commit…* è detto, ma il file cancellato è di nuovo nel ramo: la cancellazione non è in nessun commit nuovo. Nessun contenuto perso. *Undo* rifiuta; la vecchia punta è nel reflog, non detto. | *Squash* o *Fixup* trascinato oltre il commit che quello annullava | uguale | `interactive_rebase.rs:1603` | riscritture¹ | confrontare i file finali con quelli di prima e dirlo (S) | `prove/fuzzrefs/` `f2_a_fixup_past_the_commit_that_added_the_file_keeps_the_final_files` |
| **REBASE-11** | Le note di git non si vedono più sul commit cambiato e su quelli dopo. Non sono cancellate: restano legate ai commit vecchi. | *Edit commit message…* su un commit vecchio, con `notes.rewriteRef` impostato | diverso con quella impostazione, uguale senza | `ops/reword.rs:154` | riscritture¹ | copiare le note sui commit nuovi (S) | `prove/rebase/` `t07_reword_of_an_older_commit_carries_the_notes_as_git_does` |
| **REBASE-15** | Il rebase lascia fuori un commit e dice solo *Rebased onto 'main'*. La sua modifica sparisce dal ramo e dal disco; il commit resta nel reflog. | raro: `main` aveva già applicato e poi annullato quel commit | uguale, ma avvisa | `ops/replay.rs:173-214` | riscritture¹ | non indicata (S) | `prove/rebase/` `t14_a_commit_reverted_upstream_is_not_silently_left_out` |
| **COMMIT-12** | *Amend* cambia un messaggio che nessuno ha toccato: aggiunge una riga vuota dopo la prima, quindi il titolo si accorcia, e toglie il rientro alla prima riga della descrizione. *Undo* lo riporta. | titolo del commit scritto su due righe | diverso, lascia tutto com'è | `ui/inspector/panel_kit.rs:308-322` | codifica dei messaggi¹ | se la casella non è stata toccata, usare il messaggio originale (S) | `prove/commit/` `c05_amend_keeps_a_message_whose_subject_takes_two_lines` |
| **COMMIT-14** | Il commit perde la fine del messaggio, tutto ciò che segue una riga di forbici (`# --- >8 ---`). Il testo intero resta nella cronologia dei messaggi. | `commit.verbose=true` e una riga di forbici nel messaggio | uguale | `ops/index.rs:1366` | codifica dei messaggi¹ | spegnere `commit.verbose` nel comando, come per REBASE-14 (S) | `prove/commit/` `c04_a_message_with_a_scissors_line_is_kept_with_commit_verbose` |
| **CONFIGURAZIONI-4** | *Continue Rebase* toglie in silenzio dal messaggio appena scritto le righe che iniziano con `#`. *Create Fixup* rifiuta con *Nothing is staged*, che è falso. | molto raro: `diff.external` con `diff.trustExitCode=true` e uno strumento che esce sempre con 0 | diverso, il fixup riesce | `ops/index.rs:1399`, `ops/operation.rs:1086` e `:1166` | codifica dei messaggi¹ | aggiungere `--no-ext-diff` nei tre punti (S) | `prove/configurazioni/` `c5_external_diff_trusted_exit_code` |
| **CONFIGURAZIONI-6** | *Revert* crea un commit che ha per titolo il segnaposto di git, *SAY WHY WE ARE REVERTING…*, senza chiedere. Il commit annullato resta nominato nel testo. Si corregge con *Reword*. | `revert.reference=true` | uguale con `--no-edit`; nel terminale apre l'editor | `ops/replay.rs:377` e `:460` | codifica dei messaggi¹ | spegnere `revert.reference` nel comando (S) | `prove/configurazioni/` `vc_6_revert_reference` |
| **CONFIGURAZIONI-7** | I commit riscritti perdono le righe del messaggio che iniziano con `#`, come `#12 closes`, e non è detto. I commit di prima restano nel reflog. | `commit.cleanup=strip`, poi *Drop*, *Rebase*, *Pull* con rebase o *Cherry-Pick* | uguale | `interactive_rebase.rs` (riga non indicata) | codifica dei messaggi¹ | usare `commit.cleanup=whitespace` dove non c'è un editor, tranne negli squash (S) | `prove/configurazioni/` `c3_cleanup_strip_takes_lines_out_of_messages_nobody_touched` |
| **REBASE-12** | CtrlGit rifiuta di cambiare il messaggio e manda all'editor del rebase interattivo, che però rovina gli accenti del messaggio nuovo. | molto raro: `i18n.commitEncoding=ISO-8859-1` | non confrontato | `ops/reword.rs:200-206`, `interactive_rebase.rs` | codifica dei messaggi¹ | imporre UTF-8 quando si riscrive il messaggio (S) | `prove/rebase/` `t20_reword_in_a_repository_whose_commits_are_latin1_keeps_the_accents` |
| **REBASE-14** | Un *Reword* perde la fine del messaggio, tutto ciò che segue una riga di forbici (`# --- >8 ---`). | molto raro: `commit.verbose=true` e una riga di forbici nel messaggio | uguale | `interactive_rebase.rs` (riga non indicata) | codifica dei messaggi¹ | spegnere `commit.verbose` nel comando (S) | `prove/rebase/` `t33_a_reworded_message_keeps_what_follows_a_scissors_line` |
| **SUBMODULE-5** | *Initialize* prende il clone che la cartella vecchia usa ancora. Si perde la versione in stage diversa dal file; un commit su nessun ramo resta solo nel reflog. I file restano, ma la cartella vecchia sembra pulita. | sottomodulo spostato fra due rami, con lavoro dentro durante il checkout | uguale | `ops/submodule.rs:55` | isolati | rifiutare se un'altra cartella usa ancora quel clone (S-M) | `prove/submodule/` `perde_07_initialize_at_the_new_path_takes_the_clone_the_old_folder_uses` |
| **DOMANDE-9** (anche CHIUSURA-6) | Uscendo, il programma aperto nel terminale di CtrlGit è chiuso senza domanda: si perde il testo non salvato di un editor o il comando in corso. La guida dice che le shell finiscono; la scorciatoia *Quit* promette la domanda. | uscita con un programma in corso nel terminale interno | — | `ui/terminal.rs:388`, `ui/app/repo_tabs.rs:393`, `ui/settings/shortcuts.rs:81` | senza fase¹ | chiedere se una shell ha un programma in corso (M) | `prove/domande/` `caccia_domande__quit_with_a_program_in_the_terminal_drawer` |
| **FORMATS-8** | *Restore Version Before This Commit* dice *Removed*, ma il file è stato scritto; *Restore This Version* rifiuta dicendo a torto che il commit non ha il file. Non si perde niente: la versione sostituita è nel Cestino. | file con un nome che inizia per `:` | — | `ops/restore.rs:29` e `:297` | senza fase¹ | passare a git il nome alla lettera (S) | `prove/formats/` `f8_restore__a_name_starting_with_a_colon` |
| **MERGEPULL-8** | *Pull (rebase) completed*, ma un commit già pubblicato, con il suo file, non è più nel ramo locale. Resta nel reflog, che la vista *Reflog* elenca; il messaggio non lo dice. | *Pull (Rebase)* dopo che un force push ha tolto quel commit dal remoto | uguale, e altrettanto muto | `ops/remote.rs:881` | senza fase¹ | dire quanti commit locali non sono più nel ramo, o scriverlo nella scheda (S) | `prove/mergepull/` `sync_pull__a_rebase_that_drops_a_commit_by_fork_point_says_it` |
| **PUSH-6** | *Edit Remote URL*, salvato senza cambiare niente, toglie un secondo indirizzo di push mai mostrato: il backup smette di aggiornarsi in silenzio. In un altro ordine, i push continuano verso l'indirizzo vecchio. | remoto con due indirizzi di push | — | `git/parse.rs:365`, `git/inproc_state.rs:657`, `ops/remote.rs:2411-2429` | senza fase¹ | mostrare tutti gli indirizzi, o dire quanti ne vanno via (S) | `prove/push/` `PUSH_6_edit_url_salvato_senza_cambiare_niente_toglie_il_secondo_pushurl` |
| **STASHAPPLY-9** | Uno stash vecchio tolto oggi può sparire per sempre alla prima pulizia di git. La guida parla di due settimane e sembra contarle da quando lo si toglie. La domanda dice già *permanently*. | stash salvato da più di due settimane, tolto, poi `git gc` | uguale | `docs/USER_GUIDE.md:892` | senza fase¹ | correggere la frase della guida (S) | `prove/stashapply/` `sbagliato_lost_commits__uno_stash_vecchio_va_via_al_primo_gc` |
| **STASHAPPLY-11** | *Restore to Stash List* rimette lo stash con un messaggio generico (*WIP on main…*) al posto di quello che la lista mostrava. Si perde solo quel testo: il contenuto torna. | stash creati a mano con `git stash store -m` | uguale, butta quel testo con lo stash | `ui/app/reflog_view.rs:1046`, `ops/lost.rs:46-61` | senza fase¹ | una riga nella guida (S) | `prove/stashapply/` `sbagliato_lost_commits__il_messaggio_dato_a_mano_e_perso_al_ripristino` |
| **UNDO-7** | *Undo* toglie due commit dicendo di toglierne uno, e *Redo* non torna alla punta. Si perdono messaggio e autore dell'ultimo commit, che resta solo in `ORIG_HEAD`, non detto. Le modifiche restano in stage. | molto raro, e non con git 2.56 di serie: amend come ultima azione, un mese fermi, poi `git gc` | uguale | `ops/undo.rs:740` e `:813` | senza fase¹ | rifiutare se l'ultima voce del reflog non è il commit attuale (S) | `prove/undo/` `undo_commit__after_an_amend_whose_entry_expired_is_refused` |

## Usciti durante le contro-verifiche

Incontrati mentre si controllava altro, poi provati da un altro agente. Il piano per radici non li ha: la fase è da scegliere.

| Difetto | Che cosa va storto | Quando | git | Dove | Gravità | Correzione | Prova |
|---|---|---|---|---|---|---|---|
| **CHECKOUT-X1** | La barra dà la colpa a file che ha scritto git stesso e non dice la causa vera, la rete. Dice anche *Your uncommitted changes are kept in the stash* quando non ce n'erano. Se c'erano, sono nello stash insieme ai file dell'altro ramo: *Pop* è rifiutato finché non si scartano quei file, poi riporta tutto mescolato. Niente è perso. | Doppio clic su un ramo remoto che non ha ancora il ramo locale, con il server LFS irraggiungibile. Con un ramo locale il messaggio è giusto. | diverso: dice la causa vera | `ops/branch.rs:161` | medio | riprovare senza `--track` solo se git dice che il remoto non si può seguire (S) | `prove/tardi/` `tardi_k1_lfs_offline`, con il vero git-lfs |
| **RESET-X1** | *Reset Local to Here* scrive sopra un file ignorato, come `.env`, o cancella una cartella ignorata dove il ramo remoto ha un file. Il dialogo dice *Uncommitted changes are kept.* Il contenuto di oggi è perso: niente Cestino, e *Undo* toglie anche il file nuovo. | Il file è ignorato qui e il ramo remoto lo contiene; dal menu del ramo remoto o con il doppio clic su un ramo divergente. Se il file non è ignorato, è rifiutato. | uguale (`git reset --keep`) | `ops/branch.rs:372`, `ui/app/prompt_modal.rs:4849` | medio | nominare il file nel dialogo e metterlo nel Cestino, insieme a UNDO-2 e MERGEPULL-4 (M; solo il testo del dialogo: S) | `prove/tardi/` `tardi_r1_reset_local_over_an_ignored_file` |
| **CONFLICT-X1** | *Restart Conflicts* è spento e la palette dice *Nothing resolved yet: no conflict to restart*, che è falso; il pannello dice *(none yet)*. Niente è perso: *Abort* e un nuovo merge riportano il conflitto, ma rifanno anche le altre risoluzioni. | Un file in conflitto è risolto uguale al lato A (*Take all of A*, poi *Save*) e in stage non c'è altro. Se il merge porta altri file, il pulsante c'è e funziona. | diverso: `git checkout -m` rimette il conflitto | `ui/app/conflicts.rs:811`, `ui/inspector/operation_panel.rs:798`, `ui/modals/command_palette.rs:1359` | basso | guardare i conflitti risolti che git ricorda, non solo i file in stage (S-M) | `prove/tardi/` `tardi_c1_after_taking_a` |
| **CONFLICT-X2** | *Save* scrive il file, poi dice *Could not save conflict resolution*, e il conflitto resta; *Mark all resolved* fallisce allo stesso modo. Se ne esce aggiungendo la cartella in *Choose Sparse-Checkout Folders…* o spegnendo lo sparse checkout, ma lo dice solo il testo grezzo di git. Niente è perso. | Il file in conflitto è fuori dalle cartelle scelte dello sparse checkout | uguale, ma suggerisce `--sparse` | `ops/conflict.rs:547` e `:663` | basso | passare `--sparse` a `git add`, dove git lo conosce (S) | `prove/conflict/` `v16_a_conflict_out_of_the_sparse_cone`; l'uscita in `prove/tardi/` `tardi_c2_turn_sparse_checkout_off` |
| **PICKAPPLY-X1** | *Test Patch Cleanliness* rimette su disco un file che l'utente aveva cancellato o rinominato a mano, senza dirlo. La scheda promette *without changing anything*. Si perde solo la cancellazione; poi *Apply Patch* può rifiutare la stessa patch, con un motivo che l'utente non riconosce. | La patch tocca quel file e il ripiego 3-way è acceso, come di fabbrica | uguale (`git apply --check --3way`) | `ops/patch.rs:1028` | basso | fare la prova solo sull'indice, dopo aver confrontato i file con l'indice (S) | `prove/pickapply/` `vpk_4b_a_rename_made_by_hand_and_the_test_button` |
| **RESTOREFILE-X1** | Il *Restore* si ferma per un errore interno, quindi non si può fare. Con il Cestino spento, e su Linux e macOS, la barra dice *CtrlGit hit an internal error*; dove la domanda legge prima il Cestino, come su Windows, il pulsante resta spento. Succede prima che il Cestino e git tocchino qualcosa: niente è perso. | Da Compare, un file rinominato a mano, con il nome nuovo segnato con `git add -N` e una lettera accentata fra le prime del nome vecchio (`età.txt` sì, `città.txt` no) | — | `ops/restore.rs:82` | basso | riconoscere la rinomina anche quando è solo nei file, non in stage (S) | `prove/tardi/` `tardi_f1_restore_of_a_rename`, `tardi_f2_restore_of_a_rename_bin_off` |
| **SETTINGS-X1** | `Ctrl+Q` chiude CtrlGit anche mentre si scrive in un campo o sotto un dialogo, contro la scheda `app.quit`. La perdita è quella già contata in SETTINGS-1 e SETTINGS-2: qui è solo il tasto che non doveva funzionare. | `Ctrl+Q` col cursore nel messaggio di commit, o con *Edit commit message...* aperto | — | `ui/theme.rs:1158` | basso | spegnere la scorciatoia di uscita di egui, la libreria della finestra; resta quella di CtrlGit (S) | `prove/settings/` `vg7_message_ctrl_q_while_typing`, `vg7_reword_ctrl_q_under_the_dialog` |
| **UNDO-V1** | *Find Lost Commits* dice *No lost commits* e rimanda al reflog, ma il commit tolto non è in nessuna lista di CtrlGit. Niente è perso: da terminale lo danno `HEAD@{1}` e `ORIG_HEAD`. | *Drop* o *Hard Reset* come prima mossa dopo che la pulizia di git ha svuotato il reflog, in un repository fermo da mesi | uguale: `git fsck` non lo nomina (con `--no-reflogs` sì) | `ops/lost.rs:29`, `ui/app/reflog_view.rs:652` | basso | mostrare anche il punto di partenza della voce più vecchia del reflog, con DOMANDE-7: stessa frase falsa (S) | `prove/undo/` `vu_undo9d_the_reflog_explorer_after_the_reflog_was_cleaned_up`; git da solo in `prove/tardi/git2.sh` |
| **WINDOWS-4** | Solo Windows: scartare un file nuovo dal nome che finisce con un punto (`odd.`) cancella il file con lo stesso nome senza punto (`odd`), con le sue modifiche. La domanda nomina solo il primo. Nessun recupero. Con il Cestino acceso, come di fabbrica, lo scarto è rifiutato e niente cambia. | Cestino spento e i due file nella stessa cartella; un nome così nasce di solito fuori da Windows, per esempio da WSL | uguale (`git clean`) | `ops/index.rs:739`; la finestra passa da `:1100` (letto) | basso | rifiutare quei nomi prima di `git clean`, con la stessa regola di WINDOWS-W1 (S) | `prove/windows/` `n1_discard_row__a_name_ending_with_a_dot_does_not_take_its_twin` |

## La matrice

Mancano sei voci: i casi di [sicurezza](#fuori-dalle-fasi-sicurezza) ancora aperti.

**Come si legge.** **provato**: un test ha girato in quello stato; "regge" vuol dire che non si perde niente oltre a ciò che la riga dice (anche un messaggio incompleto è scritto lì); altrimenti ci sono gli id dei difetti. **letto**: nessuna prova nuova, solo il codice; la riga dice perché è protetto. **non coperto**: nessuno ha guardato, e perché. Quando la prova viene da un'altra parte della caccia, la riga dice da quale cartella di `prove/`. Le prove sono su Linux con git 2.56.0, se non è scritto altro. "Mancano del tutto" elenca ciò che nessuna parte della caccia ha provato, per quanto risulta dai rapporti. Dove una riga ha più esiti, valgono per le parti nominate accanto. I doppioni portano già il numero della scheda che resta. I difetti sono stati riprovati su `5afaa25b`; una parte delle prove che reggono ha girato solo su `4ff03e2a`, di poco precedente.

### Scarto di file, cartelle e di tutto

| Stato | Esito | Perché / difetto |
|---|---|---|
| File ignorati, `.gitignore` già committato | **provato**: regge | Gli ignorati restano |
| File ignorati, `.gitignore` nuovo, cambiato, in stage o prima del primo commit | **provato**: DISCARD-1 (grave) | Riprodotto anche su Windows |
| Cestino pieno, di sola lettura, o che si ferma a metà sullo stesso disco | **provato**: regge | Ogni file è nella cartella o nel Cestino, e il messaggio lo dice |
| Cestino su un altro disco, o dentro il repository | **provato**: DISCARD-2, DISCARD-6 | Repository nella radice di un volume; cartella di sola lettura dentro una nuova |
| Versione solo in stage | **provato**: si perde | *Discard all changes* non la nomina. Già noto prima della caccia, non contato |
| File cambiato fra la domanda e il sì | **provato**: DISCARD-5 | Negli altri casi lo scarto è rifiutato |
| File salvato mentre lo scarto gira | **provato**: DISCARD-4 | |
| Nomi strani (spazi, a capo, simboli, maiuscole e accenti gemelli) | **provato**: regge | Tutti nel Cestino. Un caso rarissimo in `prove/formats`: FORMATS-2 |
| Collegamento al posto di una cartella | **provato**: DISCARD-8 | Va nel Cestino il collegamento, i file di là restano |
| File segnati con `git add -N` | **provato**: DISCARD-5, DISCARD-7 | *Discard all* regge |
| Filtro di git che toglie testo dal file (output dei notebook) | **provato**: DISCARD-3 | |
| Filtro obbligatorio che fallisce; cartella tracciata di sola lettura | **provato**: regge | A Cestino spento esce l'errore grezzo di git e non è detto che lo stage è già stato tolto |
| Merge o rebase in corso | **letto** | La domanda lo dice; ci sono test già nel progetto |
| *Skip Worktree*, *Assume Unchanged*, sparse checkout, repository annidati, cartella e file scambiati | **letto**; poi **provato** a caso in `prove/fuzzfiles` | Nessuna perdita nuova; un messaggio falso a Cestino spento: FUZZFILES-4 |
| `index.lock` di un altro git | **letto** | Rifiutato prima del Cestino; a Cestino spento git si ferma al primo comando |
| Cartella di lavoro altrove, nomi non UTF-8 | **letto**; poi **provato** in `prove/formats`: regge | Rifiuta prima di toccare i file |
| Pipe con nome (FIFO) | **letto** | Rifiutata prima di toccare i file |
| App chiusa o uccisa a metà | **letto**; poi **provato** in `prove/cancel` e `prove/chiusura`: regge | I file sono nel Cestino; dopo un'uccisione l'app non lo dice |
| File LFS con il server spento | **provato** in `prove/lfs`: LFS-3 | |
| Indice diviso, reftable, SHA-256, clone parziale | **provato** in `prove/formats`: regge | Tranne un sottomodulo in formato reftable: FORMATS-9 |
| File con `working-tree-encoding` | **non coperto** | Lo scarto non ha codice proprio per questo caso |
| Windows: rinomina in stage di sole maiuscole | **provato**: DISCARD-W1 | Con il Cestino di prova. La cartella rinominata allo stesso modo regge |
| Windows: repository nella radice di un disco | **non coperto** | Serve un disco virtuale creato da amministratore: DISCARD-2 lì resta da provare |
| macOS | **non coperto** | Le prove girano su Linux e Windows. Sospetto: il Cestino nella radice di un volume, come DISCARD-2 |

Mancano del tutto: file con `working-tree-encoding`; il Cestino vero di Windows; un repository nella radice di un disco Windows; macOS.

### Stage, unstage e scarto di righe e hunk

| Stato | Esito | Perché / difetto |
|---|---|---|
| Fine riga CRLF, misti, `autocrlf`, attributi `text` ed `eol` | **provato** (stage, scarto): regge; **letto** (unstage) | Un file LF con `autocrlf=true` diventa tutto CRLF, come con git; visto anche su Windows |
| File UTF-16 con `working-tree-encoding` | **provato** solo lo stage di un file nuovo: regge; **non coperti** unstage e scarto | Motivo non scritto nelle prove |
| File Latin-1 o Windows-1252 | **provato**: STAGELINES-1 | Tutte e tre le azioni |
| BOM, ritorno a capo isolato, salto pagina | **provato** (stage, scarto): regge; **letto** (unstage) | |
| File senza a capo finale | **provato**: STAGELINES-3 | Tutte e tre le azioni |
| Permesso di esecuzione cambiato insieme al contenuto | **provato** (stage, scarto): regge; **letto** (unstage) | Il permesso resta fuori dallo stage, il file lo tiene |
| Script o collegamento nuovo o cancellato | **provato**: STAGELINES-9; **non coperto** l'unstage di un collegamento | Lo script anche su Windows |
| Collegamento con altra destinazione | **provato** (stage, scarto): regge; **letto** (unstage) | |
| File diventato collegamento | **provato** (stage, scarto): regge; **non coperto** l'unstage | git rifiuta lo stage; scartare solo il secondo hunk lascia il file mancante |
| Rinomina in stage, `git add -N`, ramo senza commit | **provato**: regge; in parte **letto** | Unstage toglie il segno di `add -N`, il file resta |
| File cambiato dopo che il diff è stato letto; stessa patch due volte | **provato**: regge | git rifiuta la patch, tranne in un file di righe tutte uguali |
| Due hunk uguali nello stesso file | **provato**: STAGELINES-4 | *Discard Hunk* e *Unstage Hunk* |
| Righe scelte, poi il diff cambia | **letto** | La scelta è azzerata quando il testo cambia |
| Modifiche di soli spazi, nascoste nel diff | **provato** (scarto, senza finestra): regge; **letto** il resto | Restano dove sono |
| Impostazioni di git sul diff (11), colori, nomi tra virgolette | **provato** (stage, scarto): regge; **letto** (unstage) | Con `apply.whitespace=fix`: STAGELINES-10 |
| Diff con testo convertito (`textconv`) | **provato** (stage, scarto): STAGELINES-2; **letto** (unstage) | |
| Filtro di git che toglie testo | **provato** solo lo stage di un file nuovo: regge; **letto** il resto | Il contenuto passa dal filtro |
| Filtro obbligatorio che fallisce, disco pieno | **provato** (scarto): STAGELINES-7; **letto** il resto | Il disco pieno solo senza finestra |
| Cartella di sola lettura, `index.lock` rimasto, indice diviso | **provato** (sola lettura con lo scarto, il resto con lo stage): regge; **letto** il resto | Errore, file intatto |
| Hunk di 200 000 righe | **provato** (stage, scarto): regge; **letto** (unstage) | |
| Versione solo in stage | **provato** (unstage): STAGELINES-8; **letto** il resto | |
| Conflitti aperti, merge, cherry-pick o revert in corso | **provato** (stage, unstage): STAGELINES-5, CONFLICT-4; **letto** (scarto) | *Unstage* di file scelti tiene l'operazione |
| File LFS | **non coperto** qui; **provato** in `prove/lfs`: regge | Gli hunk del puntatore; una sola riga no |
| Sparse checkout, *Assume Unchanged* | **non coperto** qui | Lo scarto di hunk interi è passato nelle prove a caso di `prove/fuzzfiles` |
| Windows: file aperto in un altro programma | **provato**: regge | git rifiuta, o riesce senza toccare le altre modifiche |

Trovati altrove sulle stesse azioni: ALTRUI-11 (ordine delle righe nella vista affiancata) e ALTRUI-13 (file con una data in fondo al nome).

Mancano del tutto: unstage e scarto di hunk in un file UTF-16; stage e unstage di hunk in uno sparse checkout o su un file *Assume Unchanged*; una sola riga di un puntatore LFS; il disco pieno dalla finestra; macOS.

### Restore, file da uno stash, `.gitignore`, *Track with Git LFS*, *Repair Git's File Status*

| Stato | Esito | Perché / difetto |
|---|---|---|
| Fine riga CRLF, senza a capo finale, modifiche non committate | **provato** (stash, `.gitignore`, LFS): regge | git-lfs riscrive da sé CRLF in LF |
| UTF-16, Latin-1, BOM | **provato** (stash, `.gitignore`, LFS): regge | `.gitignore` è rifiutato; con LFS un file UTF-16 prende un a capo in più |
| File o cartella di sola lettura | **provato**: RESTOREFILE-9, RESTOREFILE-11 | `.gitignore` è rifiutato e resta intatto. Con lo stash il file resta, ma il motivo detto è falso (RESTOREFILE-7) |
| Disco pieno | **provato**: RESTOREFILE-7, EDITOR-6; **letto** il Restore | Nel Restore il Cestino viene prima |
| Una cartella dove va il file, o il contrario | **provato**: RESTOREFILE-2, RESTOREFILE-3, RESTOREFILE-4 | Sopra un sottomodulo il Restore è rifiutato; il file di uno stash e `.gitignore` anche |
| *Assume Unchanged*, *Skip Worktree* | **provato**: RESTOREFILE-2, RESTOREFILE-3 | Il file di uno stash li tiene o rifiuta; *Repair* e i segni reggono |
| Versione solo in stage | **provato**: RESTOREFILE-5 | Con le altre azioni resta |
| Rinomine | **provato**: regge | La controprova ha visto un errore interno su un nome accentato con `git add -N`: il Restore non riesce, niente si perde |
| Blocchi uguali nel file | **provato**: RESTOREFILE-1 | |
| Nomi strani | **provato**: RESTOREFILE-13, FORMATS-8; **letto** il file di uno stash | |
| Sparse checkout | **provato**: RESTOREFILE-10; **non coperto** il file di uno stash fuori dalle cartelle scelte | Il Restore regge; per lo stash è solo noto che git scrive il file |
| Permesso di esecuzione, collegamenti | **provato**: regge | Va via il collegamento, non il file a cui porta |
| Attributi e filtri | **provato**: RESTOREFILE-8, RESTOREFILE-9 | Il driver di diff dell'utente è ignorato, come deve |
| File cambiato fra la lettura e la scrittura | **provato** (Restore): RESTOREFILE-6; **letto** il resto | Con lo stash git rilegge; per `.gitignore` sono millisecondi |
| File che non è più tracciato | **provato**: RESTOREFILE-12 | |
| `index.lock` presente | **letto** (Restore, stash); **provato** (*Repair*): regge | Il Restore rifiuta prima del Cestino; il file di uno stash non usa l'indice; *Repair* lo dice |
| Undo dopo queste azioni | **letto** | Non c'è, e la scheda lo dice |
| SHA-256, reftable | **provato** in `prove/formats`: regge | Restore e file di uno stash |
| Windows: rinomina di sole maiuscole | **provato**: RESTOREFILE-W1, RESTOREFILE-W2 | Il secondo cancella lavoro non committato |
| Windows: file aperto in un altro programma | **provato**: RESTOREFILE-7, RESTOREFILE-9 | Il contenuto è salvo, il motivo detto è falso |
| App uccisa a metà di un Restore | **non coperto** | Motivo non scritto nelle prove |
| Sottomoduli cambiati dentro uno stash | **non coperto** | Motivo non scritto nelle prove |
| git più vecchi della 2.56, macOS | **non coperto** | Provata solo la 2.56.0, su Linux e Windows |

Mancano del tutto: app uccisa a metà di un Restore; file di uno stash fuori dalle cartelle di uno sparse checkout; sottomoduli cambiati dentro uno stash; git più vecchi; macOS, con i suoi nomi accentati.

### Commit, *Amend*, *Commit and push*, *Edit commit message…*

| Stato | Esito | Perché / difetto |
|---|---|---|
| Hook che rifiuta, che riscrive messaggio o file, o che fallisce a commit fatto | **provato**: regge | Il messaggio torna nel box |
| *Cancel* durante il commit | **provato**: COMMIT-8 | |
| Firma che fallisce, autore con caratteri strani | **provato**: regge | Messaggio, spunta *Amend* e stage restano |
| Messaggio con `#`, righe di forbici, titolo su due righe | **provato**: COMMIT-12, COMMIT-14; **letto** `commit.cleanup` | Le righe con `#` restano |
| `i18n.commitEncoding` diverso da UTF-8 | **provato**: COMMIT-7 | Anche su Windows |
| *Amend*: vecchio commit Latin-1 | **provato**: COMMIT-1 | Anche su Windows |
| *Amend*: autore, data, genitori di un merge, note | **provato**: regge | |
| *Amend*: commit firmato | **letto** | Come git: senza *Sign* il nuovo non è firmato, e non è detto |
| *Amend* a operazione in corso | **provato** (rebase): COMMIT-6; **letto** il resto | git rifiuta l'amend durante merge e cherry-pick; con il revert vale lo stesso difetto |
| Stage cambiato dal terminale prima del clic | **provato**: come git | Entra anche il file nuovo in stage; la barra non lo dice |
| File in stage in parte, niente in stage, ramo senza commit, `index.lock` | **provato**: regge | |
| Il messaggio dopo un rifiuto | **provato**: COMMIT-4 | Negli altri rifiuti il messaggio torna |
| Il messaggio, la spunta e il push quando si cambia scheda | **provato**: COMMIT-2, COMMIT-3, COMMIT-15; **letto** il rifiuto a scheda lasciata | Il messaggio rifiutato è tenuto; a scheda chiusa va nella cronologia |
| Il messaggio quando si chiude la scheda o l'app | **provato** altrove: SETTINGS-1 | |
| Il messaggio quando si toglie *Amend* o c'è un modello | **letto** | Una bozza scritta non è mai sostituita; ci sono test già nel progetto |
| Bozza e palette durante un merge; cronologia dei messaggi | **provato**: COMMIT-11, COMMIT-13 | |
| *Edit commit message…*: rifiuto di git o `Esc` | **provato**: COMMIT-5 | |
| *Edit commit message…*: file in stage diversi dal disco, modifiche, file nuovi | **provato**: regge | Stage, file, autori e date uguali |
| *Edit commit message…*: SHA-256, reftable, worktree collegato | **provato**: regge | Su Windows, in un worktree o in un sottomodulo, non riesce mai: COMMIT-W1 |
| *Edit commit message…*: rami impilati, tag, note | **provato**: COMMIT-9, REBASE-11; **letto** i tag | Il tag resta sul commit vecchio, come con git |
| *Edit commit message…*: storia con merge, clone shallow | **provato** da test già nel progetto; REBASE-9 | |
| *Edit commit message…*: ramo cambiato a dialogo aperto | **provato**: COMMIT-10 | |
| Disco pieno | **provato**: regge | Niente si muove, repository sano |
| App uccisa durante *Edit commit message…* | **letto**; poi **provato** in `prove/cancel`: regge | Il ramo si sposta solo all'ultimo passo |
| git 2.39.5 e 2.45.4 | **non coperto** qui; **provato** a caso in `prove/fuzzrefs` | 300 sequenze, niente di diverso segnalato |

Mancano del tutto: su Windows le prove di hook, firma, `index.lock` e disco pieno, scritte solo per Linux; la firma con una chiave vera; macOS.

### Undo e Redo

| Stato | Esito | Perché / difetto |
|---|---|---|
| Undo di un commit con file modificati o messi in stage dopo | **provato**: regge | |
| Undo di un amend con altro in stage, poi Redo | **provato**: regge | Con *Amend* ancora spuntato: UNDO-6 |
| Undo di un amend sparito dal reflog | **provato**: UNDO-7 | |
| Undo di un merge, o di un merge con amend | **provato**: regge | Il primo è rifiutato, nel secondo torna il merge |
| Primo commit; ramo senza commit | **letto** il primo, con test già nel progetto; **provato** il secondo: regge | Rifiutati |
| Undo due volte; Redo dopo un commit nuovo | **provato**: regge | Rifiutati |
| Redo dopo *Unstage all*; Undo di *Edit commit message…* | **provato**: UNDO-10, UNDO-11 | |
| Commit fatto nel terminale; Undo dopo un push | **provato**: regge | Annulla quello, o dice che è già pubblicato |
| Undo di un cambio di ramo con file modificati | **provato**: regge | git rifiuta, file intatti |
| Undo di un cambio di ramo, ramo cancellato o rinominato | **provato**: UNDO-1 (grave), UNDO-4 | UNDO-1 riprodotto anche su Windows |
| Ramo estratto in un altro worktree; worktree collegato; `HEAD` staccato | **provato**: regge | Rifiutato, o tocca solo il suo worktree |
| Undo di un reset o di un drop sopra file ignorati o cancellati a mano | **provato**: UNDO-2, FUZZREFS-3 | UNDO-2 anche su Windows; con *Soft Reset* non provato |
| Undo di un reset o di un drop, stage fatto dopo | **provato**: UNDO-3 | *Soft Reset* non tocca lo stage |
| Undo di un reset sul posto, o di *Abort Revert* | **provato**: UNDO-5 | |
| Undo di *Mixed Reset* con file eseguibili e `git add -N`; commit in un sottomodulo dopo un *Hard Reset* | **provato**: regge | |
| Undo di un rebase sparito dal reflog | **provato**: regge | Rifiutato |
| Reflog spento o vuoto | **provato**: UNDO-9 | |
| Operazione in corso, bisect | **provato** (merge): regge; reftable: UNDO-8; **letto** il resto | Rifiutato; ci sono test già nel progetto |
| Drop con rami impilati mossi nel frattempo | **letto** | Test già nel progetto |
| Repository reftable e SHA-256 | **provato**: regge | |
| `index.lock` o `HEAD.lock` rimasti | **provato**: regge | Errore, `HEAD` fermo; con `HEAD.lock` un reset misto lascia i file in stage |
| Messaggio del commit annullato; commit dal terminale durante la lettura | **letto** | Il messaggio resta in *Previous Commit Messages*, non detto; nel secondo caso si può annullare un passo sbagliato, come in UNDO-7 |
| App uccisa a metà Undo | **non coperto** qui; **provato** in `prove/cancel` solo per il drop | Il ramo impilato resta indietro e non è detto |
| Sparse checkout | **non coperto** qui; **provato** in `prove/fuzzfiles`: FUZZFILES-1 | |
| git 2.39.5 e 2.45.4 | **non coperto** qui; **provato** a caso in `prove/fuzzrefs` | 300 sequenze, niente di diverso segnalato |

Mancano del tutto: disco pieno durante un Undo; app uccisa durante l'Undo di un reset o di un cambio di ramo; macOS.

### Cambio di ramo, *Branch*, *Reset Local to Here* e autostash

| Stato | Esito | Perché / difetto |
|---|---|---|
| File non tracciato dove il ramo ha un file | **provato**: regge; **letto** dentro una cartella | L'autostash lo tiene nello stash e lo dice; dentro una cartella git rifiuta. In uno sparse checkout: FUZZFILES-1 |
| File ignorato dove il ramo ha un file o una cartella | **non coperto** | Già noto: si sovrascrive, come con git. Deciso il 24/12: si chiederà, con i nomi e il Cestino (fase 9, con MERGEPULL-4 e UNDO-2) |
| File tracciato diventato cartella, o il contrario | **provato**: regge | Torna, o resta nello stash ed è detto |
| Sottomodulo modificato, con commit suoi o in stage | **provato**: regge | Con `submodule.recurse`: CHECKOUT-2. Se il sottomodulo non è estratto: CINQUEB-2 |
| *Skip Worktree*, *Assume Unchanged* | **provato**: regge | Il segno si perde se il file era in stage |
| Versione solo in stage, stage scelto a mano | **provato**: CHECKOUT-7 | |
| `git add -N`; ramo senza commit | **provato**: regge | Rifiutato, niente cambia |
| Rinomine, collegamenti, permessi, nomi strani, file binari, vuoti o speciali | **provato**: CHECKOUT-11 | Il contenuto torna; con `git rm --cached` c'è un falso allarme |
| Repository annidato, worktree dentro la cartella | **provato** (sani): regge; **letto** (rotti o bare) | Test già nel progetto |
| Le modifiche tornano in conflitto | **provato**: regge | Stash tenuto e nominato. Con un driver di merge `ours`: CHECKOUT-9 |
| Hook `post-checkout` che fallisce o cambia file | **provato**: regge | I messaggi dicono il vero |
| Filtro di git che toglie testo | **provato**: CHECKOUT-5 | |
| Filtro che fallisce a metà, file in uso | **provato**: CHECKOUT-6 | Su Windows con *Skip*; con *Retry* regge |
| Disco pieno a metà | **provato**: CHECKOUT-6 | Modifiche salve o nello stash; i file lasciati a metà da git sembrano modifiche dell'utente |
| *Cancel* a metà, app uccisa | **letto**; poi **provato** in `prove/cancel` e `prove/operation`: CANCEL-3, OPERATION-11 | |
| Stesso nome di ramo in due remoti | **provato**: regge | |
| `HEAD` staccato con commit su nessun ramo | **provato**: CHECKOUT-8 | |
| Ramo estratto in un altro worktree | **provato**: regge | Rifiutato |
| Ramo che non c'è più; tag, commit, voce del reflog | **provato**: UNDO-1 (grave); **letto** il resto | Un tag sparito ha lo stesso difetto; un codice di commit completo no |
| Merge, cherry-pick, revert o rebase in corso | **provato**: CHECKOUT-3 (grave), CHECKOUT-4 | Cherry-pick e revert con git da solo |
| Bisect o patch (`git am`) in corso | **non coperto** | Per il tempo. Il bisect è passato solo nei gesti a caso di `prove/scimmia` |
| *Reset Local to Here* con un file in mezzo | **provato**: CHECKOUT-10 | |
| Sparse checkout | **provato**: regge; in `prove/fuzzfiles`: FUZZFILES-1 | Qui solo la forma a cartelle; l'altra è in `prove/fuzzfiles` |
| Due schede insieme | **non coperto** qui; **provato** in `prove/chiusura`: CHIUSURA-3 | Due worktree dello stesso repository |
| Indice diviso, reftable, SHA-256, clone parziale | **non coperto** qui; **provato** in `prove/formats`: regge | In reftable: FORMATS-1 |

Mancano del tutto: cambio di ramo con una patch (`git am`) ferma, e una prova mirata con un bisect in corso; macOS.

### Rami e tag

| Stato | Esito | Perché / difetto |
|---|---|---|
| Ramo mosso fra la domanda e il sì | **provato** in `prove/uirace`: UIRACE-5; **letto** *Delete Branch* normale | git ricontrolla che il ramo sia unito |
| Ramo estratto in un altro worktree | **letto** | git rifiuta; *Clean Up Branches* lo elenca a parte; test già nel progetto |
| Ramo unito solo alla sua copia remota | **provato**: REFS-4 | |
| `HEAD` staccato | **provato**: REFS-3 | |
| Nomi simili a opzioni; ramo e tag con lo stesso nome | **letto**, con test già nel progetto | In reftable: FORMATS-1 |
| Nomi che cambiano solo per maiuscole | **provato** su Linux: regge; su Windows: REFS-W1 | Vale anche per i tag; la rinomina di sole maiuscole regge |
| Nome in conflitto con una cartella di rami; rinomina su un nome preso | **provato**: regge | Ramo e reflog restano, o la rinomina è rifiutata |
| Ramo fuso con *squash* | **letto** | Detto non unito; test già nel progetto |
| *Create Tag*: messaggio con `#`; firma o hook che rifiuta | **provato**: REFS-1, REFS-2 | |
| Tag sostituito a forza, o cambiato da un fetch | **letto** il primo; **provato** il secondo: regge | Nessuna azione forza un tag; git rifiuta il cambio |
| *Delete Tag* e ritorno del tag dal remoto | **provato**: REFS-7 | Ripristinare un tag regge anche con la potatura accesa |
| Tag che esiste solo sul remoto | **letto** | La domanda non dice che è l'ultima copia; non contato come difetto |
| Impostazioni del ramo dopo rinomina o cancellazione | **provato**: REFS-8 | Dopo una rinomina seguono |
| File `config.lock` rimasto | **provato**: regge | La rinomina riesce, il remoto resta legato al nome vecchio e l'errore lo dice |
| Riferimenti simbolici (un ramo che è un alias) | **provato**: REFS-9 | Cancellare l'alias non tocca il ramo |
| Ramo remoto collegato sparito; collegarlo o scollegarlo | **letto** | Nessun commit si muove |
| Fast-forward di un ramo non estratto | **provato**: regge | Se i rami divergono è rifiutato |
| *Reset Local to Here* con modifiche in corso | **provato**: UNDO-3, CHECKOUT-10 | Sopra un file ignorato: stessa causa di UNDO-2 (`prove/reset/VERIFICA.md`) |
| Più rami, uno bloccato da un lock | **provato**: regge | *Clean Up Branches* non ne cancella nessuno, ma non dice il motivo |
| Ramo remoto andato avanti | **provato** in `prove/push`: PUSH-2 | |
| Clone parziale o shallow | **non coperto** qui; **provato** in `prove/formats`: regge | Solo *Delete Branch* |
| App uccisa durante una rinomina o una cancellazione | **non coperto** | È una sola chiamata a git |
| Due schede sullo stesso repository | **non coperto** qui; **letto** in `prove/uirace` | Non è possibile aprirle |
| Server veri | **non coperto** | Provati solo remoti su disco |
| macOS | **non coperto** | REFS-W1 lì è dedotto |

Mancano del tutto: server veri; app uccisa durante una rinomina o una cancellazione; rinomina e creazione di rami in un clone parziale o shallow; macOS.

### *Soft Reset*, *Mixed Reset*, *Hard Reset*

| Stato | Esito | Perché / difetto |
|---|---|---|
| Soft durante un merge | **provato**: regge | git rifiuta, ed è detto |
| Mixed durante un merge; Soft o Mixed durante un cherry-pick | **provato**: RESET-3 | Un messaggio scritto a mano nel merge resta |
| Mixed durante un rebase fermo, poi *Continue* | **provato**: regge | git non continua, la risoluzione resta |
| Mixed con versioni solo in stage | **provato**: RESET-2 | |
| Mixed con `git add -N`, file nuovi, *Assume Unchanged*, *Skip Worktree* | **provato**: regge | Il segno *Assume Unchanged* cade, come con git |
| Mixed in uno sparse checkout | **provato**: RESET-9 | |
| Hard con versioni in stage, file nuovi o ignorati in mezzo, sottomodulo modificato, ramo senza commit; reset con `HEAD` staccato | **provato** da test già nel progetto: regge | Nominati e, se sono file, nel Cestino; la versione solo in stage è nominata ma persa. Con `HEAD` staccato la voce è spenta |
| Hard con nomi strani | **provato**: RESET-1 | Reggono tutti tranne i nomi non UTF-8 |
| Hard con *Assume Unchanged* e forme particolari dell'indice | **provato**: regge | |
| Hard con file fuori dalle cartelle di uno sparse checkout | **provato** (8 casi): regge | Nel Cestino, lasciati o rifiutati |
| Hard con una cartella tracciata sostituita da un collegamento | **provato**: regge | |
| Hard con soli fine riga cambiati | **provato**: regge | Riscritti, come git |
| Hard con un filtro che toglie testo | **provato**: RESET-4 | |
| Hard fermato a metà da un filtro, da `main.lock` o da un nome rifiutato | **provato**: RESET-8, LFS-3; **letto** `index.lock` | Con `index.lock` è rifiutato prima del Cestino |
| Hard con il disco pieno, o il Cestino che rifiuta | **provato**: regge; **letto** il Cestino che si ferma a metà | Il lavoro è nel Cestino ed è detto, o niente è toccato |
| Hard in un clone parziale senza remoto, o in un worktree collegato | **provato**: regge | |
| Lista o ramo cambiati dopo la domanda | **provato**: UIRACE-10 | Se è cambiata la lista è rifiutato |
| File salvato mentre il Cestino lavora | **provato**: RESET-6 | |
| Reset dal reflog; Undo e Redo dopo | **provato**: UNDO-2, UNDO-3, UNDO-5 | Il reset dal reflog segue la stessa strada del grafo |
| File ignorati messi da parte durante un rebase: permessi, collegamenti, sola lettura, disco pieno, app uccisa | **provato**: regge | Alla riapertura tornano (`prove/cancel`) |
| Gli stessi, con un'altra operazione ferma o senza permesso di scrittura | **provato**: RESET-5, RESET-10 | |
| Hard con l'app uccisa fra Cestino e git | **letto**; poi **provato** in `prove/cancel`: regge | I file sono nel Cestino; alla riapertura niente lo dice |
| Windows: maiuscole, nomi riservati, file aperto | **provato**: DISCARD-W1, RESET-W2, RESET-8; **non coperto** il file aperto | Con il Cestino di prova |
| git 2.39.5 e 2.45.4 | **non coperto** qui; **provato** a caso in `prove/fuzzrefs` | 300 sequenze, niente di diverso segnalato |
| *Lost commits* | **letto** | Legge soltanto |

Mancano del tutto: *Hard Reset* su Windows con il Cestino vero, e con un file aperto in un altro programma; macOS.

### Merge, *Pull*, *Pull From*, fast-forward

| Stato | Esito | Perché / difetto |
|---|---|---|
| Le modifiche messe da parte tornano in conflitto, o non tornano | **provato** (pull): MERGEPULL-3, MERGEPULL-6; **letto** (merge, pull con rebase) | |
| File in stage prima del pull | **provato** (pull): MERGEPULL-5; **letto** (merge) | |
| Impostazioni di autostash e di `pull.rebase` | **letto** | Test già nel progetto |
| File non tracciato in mezzo | **provato** (pull, 5 versioni di git): regge; **non coperto** il pull con rebase | Rifiuta e rimette tutto. In uno sparse checkout: FUZZFILES-1 |
| File o cartella ignorati in mezzo | **provato**: MERGEPULL-4 | Se il file tracciato è stato cancellato, l'app chiede già |
| Opzioni `--squash` o `--no-commit` sul ramo | **provato**: MERGEPULL-7 | |
| Solo fast-forward, mai fast-forward | **letto** | git rifiuta prima di scrivere |
| Più rami remoti insieme | **provato** con git: regge | Il rebase rifiuta prima |
| Hook `pre-merge-commit` e `commit-msg` | **provato** con git il primo: regge; **letto** il secondo | Il merge si ferma; che le modifiche tornino al commit o all'abort è dedotto |
| Driver di merge che si interrompe | **provato** con git (pull): regge; **non coperto** il rebase | Modifiche rimesse |
| Filtro che fallisce, file in uso | **provato**: MERGEPULL-2 | Se un rebase non riesce a partire: CANCEL-1. Su Windows con *Skip*; con *Retry* regge |
| Strategia `ours`, rinomine | **provato** con git: regge | Come git; la rinomina è seguita |
| `HEAD` staccato | **provato** con git (*Pull From*): regge; **non coperto** il rebase | Va avanti sull'`HEAD` staccato |
| Storia riscritta sul remoto | **provato** (pull con rebase): MERGEPULL-8 | |
| Sottomodulo modificato | **provato** con git (pull): regge; **non coperto** qui il merge | Altrove: SOTTOMODULI2-1 con `submodule.recurse`, CINQUEB-1 con un sottomodulo in stage |
| *Abort Merge* dopo un pull con autostash | **provato**: MERGEPULL-1 | Se l'abort riesce le modifiche tornano. Su Windows basta un file aperto altrove |
| *Discard all* o *Hard Reset* durante la fermata | **provato** con git: regge | git mette le modifiche in STASHES; la finestra non lo dice (letto) |
| *Cancel*, app chiusa o uccisa | **provato**: MERGEPULL-2; **letta** l'uccisione forzata | |
| Storie senza antenato comune, clone shallow | **provato** con git (pull): regge; **non coperto** il rebase | |
| *Assume Unchanged*, *Skip Worktree* | **provato** con git (pull): regge; il merge in `prove/fuzzfiles`: FUZZFILES-2 (grave) | Qui il merge era solo letto e dato per protetto: non è vero |
| `git add -N` | **provato** con git (pull): regge; **non coperto** il rebase | *Cannot autostash*, niente cambia |
| Permesso di esecuzione, collegamenti, file CRLF con `autocrlf=input` | **provato** con git: regge | Il file CRLF torna con LF, come con git |
| Sparse checkout, file modificato fuori dalle cartelle scelte | **provato** con git (pull): regge | Con un merge che git rifiuta: FUZZFILES-2 |
| Anteprima del merge; pull a passi | **letto** | La prima non tocca i file; il secondo ha gli stessi difetti MERGEPULL-1, 2 e 3 (dedotto) |
| Repository annidati e sottomoduli in arrivo | **non coperto** qui; **provato** in `prove/cinqueb`: CINQUEB-1, CINQUEB-2, CINQUEB-3 | |

Mancano del tutto: *Pull (Rebase)* con file non tracciato in mezzo, driver che si interrompe, `HEAD` staccato, storie senza antenato, clone shallow e `git add -N`; molti casi del merge semplice sono solo letti; macOS.

### Rebase, rebase interattivo, *Drop Commit*, *Squash* trascinato

| Stato | Esito | Perché / difetto |
|---|---|---|
| Merge fra i commit da spostare | **provato**: REBASE-4; **letto** *Edit commit message…* e squash | *Drop* e squash rifiutano |
| Commit che diventano vuoti | **provato**: REBASE-1; **letto** il rebase semplice e lo squash | Senza *Reword* regge |
| Modifica già presente in `main` | **provato**: REBASE-15; **letto** l'interattivo | Fuori dal piano, e la guida lo dice |
| Fermate `edit`, `exec`, `break` | **provato**: regge; **letto** `break` | L'editor di CtrlGit non scrive `break` |
| Piano e impostazioni di git; ramo mosso fra piano e avvio | **provato**: regge; **letto** in parte | Il piano è eseguito com'è; se il ramo si è mosso è rifiutato |
| *Drop* con un conflitto dopo; squash trascinato | **provato**: regge il primo; **letto** il secondo | *Abort* rimette tutto. Squash oltre il commit che aggiunse un file: FUZZREFS-2 |
| Rami impilati | **provato**: REBASE-5, REBASE-6, REBASE-13; **letto** il resto | |
| Ramo in un altro worktree, tag sul commit tolto | **provato** (*Drop*, interattivo): regge; **letto** il resto | Restano dove sono |
| Le modifiche messe da parte non tornano | **provato**: REBASE-7; **letto** lo squash | Se il rebase non riesce a partire: CANCEL-1 |
| Versione solo in stage | **provato** (*Drop*): UNDO-3 | |
| *Assume Unchanged* con autostash | **provato** (interattivo): regge; **letto** il resto | |
| Messaggi con `#`, `;` o righe di forbici | **provato**: REBASE-14; **letto** *Edit commit message…* | Le righe con `#` restano; nello squash è cosa nota |
| Messaggio scritto nel pannello a una fermata | **provato**: REBASE-8 | |
| Codifica dei messaggi | **provato**: REBASE-12 | |
| Autore, data, commit vuoti di partenza | **provato** (interattivo): regge; **letto** il resto | |
| Note di git | **provato**: REBASE-11 | L'interattivo le porta |
| Commit firmati | **non coperto** | Nessuna chiave di prova. In *Edit commit message…* la firma tolta è una scelta già presa |
| Primo commit del repository | **letto** | Test già nel progetto |
| Clone shallow | **provato**: REBASE-9 | Il rebase semplice regge, ma in una sola prova di `prove/formats` |
| `HEAD` staccato; hook `pre-rebase` e `prepare-commit-msg` | **provato** (interattivo): regge; **letto** il resto | Rifiuta e rimette le modifiche |
| *Cancel* mentre git applica un commit | **provato**: REBASE-2 | Anche su Windows; l'app chiusa lì fa lo stesso |
| App uccisa negli altri passi | **provato** con git: regge; **letto** il resto | Si esce con *Abort* |
| Editor o programma di aiuto ucciso | **letto** | git si ferma prima di muovere il ramo |
| File ignorato al posto di un file del commit | **provato** (*Drop*): REBASE-3 | Per il rebase semplice è noto e scritto in guida |
| reftable, SHA-256, clone parziale | **non coperto** qui; **provato** in `prove/formats` e `prove/fuzzrefs`: regge | Il clone parziale solo per rebase semplice, *Drop* e *Edit commit message…* |

Mancano del tutto: rebase di commit firmati con una chiave vera; macOS.

### *Cherry-Pick*, *Revert*, bisect, patch, esportazioni

| Stato | Esito | Perché / difetto |
|---|---|---|
| Cherry-pick di un merge, o di commit già presenti | **provato**: regge; **letto** il bottone del primo | Si ferma, poi *Skip* o *Continue* |
| Cherry-pick con modifiche in corso o in stage | **provato**: PICKAPPLY-10, REBASE-7 | |
| Cherry-pick sopra un file non tracciato | **provato**: regge | Rifiutato. In uno sparse checkout: FUZZFILES-1 |
| Cherry-pick, revert e *Apply as Commit* sopra un file ignorato | **provato**: PICKAPPLY-2 | Anche su Windows, con le sole maiuscole diverse |
| Revert di un merge, o che non cambia niente | **provato**: regge | Niente resta in corso |
| Revert con file in stage o modificati | **provato** con git: regge con un commit; con due o più: ALTRUI-3b (grave) | git rifiuta, ma con più commit *Abort* poi cancella lo stage |
| *Abort Revert* dopo un commit fatto a mano | **provato**: regge | Il commit resta; la frase della barra è falsa: OPERATION-8 |
| Bisect con un file modificato o non tracciato in mezzo | **provato**: regge | Rifiutato, ed è detto |
| Bisect con un file ignorato in mezzo | **provato**: PICKAPPLY-1 | Anche su Windows |
| Commit fatti durante il bisect; bisect già attivo | **provato**: CHECKOUT-8 | Con un bisect già attivo si torna al ramo giusto |
| Bisect durante un merge o un cherry-pick fermo | **provato**: PICKAPPLY-6, PICKAPPLY-7 | |
| *Apply as Commit*: file CRLF | **provato**: PICKAPPLY-9 | |
| *Apply as Commit*: contenuto Latin-1, binari, permessi, collegamenti | **provato**: regge | File identici |
| *Apply as Commit*: messaggio in Latin-1 | **non coperto** | CtrlGit non esporta così |
| *Apply as Commit* con una patch già ferma, o fermato da un file modificato | **provato**: regge | La prima patch e la modifica restano |
| *Apply Patch* fermato a metà | **letto**, con test già nel progetto; file che non si può scrivere: **provato**, PICKAPPLY-3 | Su Windows basta un file della patch aperto in un altro programma |
| Patch applicata a pezzi (`--reject`), o da una sottocartella | **letto** | CtrlGit non usa la prima; per la seconda git parte sempre dalla cima |
| Patch sopra un file non tracciato | **provato**: PICKAPPLY-4 | Un file nuovo è rifiutato; il difetto è con una rinomina |
| Esportare sopra un file, disco pieno | **provato**: EDITOR-5 | Se riesce, la sovrascrittura è nota |
| *Export Working Changes as Patch* | **provato**: PICKAPPLY-12 | |
| Esportare dentro `.git` scrivendo il percorso a mano | **non coperto** | Lo sceglie l'utente |
| Patch esportate: codifiche, permessi, collegamenti, nomi cambiati | **provato**: regge | |
| *Cancel* o app uccisa durante una patch o un bisect | **non coperto** | Rimandato a `prove/cancel`, che non l'ha fatto |
| Repository annidati | **non coperto** qui; **provato** in `prove/cinqueb`: CINQUEB-2, CINQUEB-4 | Il bisect è solo letto |

Trovato nella controprova: *Test Patch Cleanliness* può rimettere un file che l'utente aveva cancellato (`prove/pickapply/VERIFICA.md`).

Mancano del tutto: *Cancel* o app uccisa durante un bisect, *Apply Patch* o *Apply as Commit*; patch con il messaggio in Latin-1; esportazione dentro `.git`; macOS.

### Operazioni ferme: *Continue*, *Skip*, *Abort*, lock

| Stato | Esito | Perché / difetto |
|---|---|---|
| *Abort Merge* con modifiche non in stage | **provato**: regge | Restano |
| *Abort* e *Skip* con lavoro in stage | **provato**: OPERATION-1 (grave) | Merge, revert, patch e rebase |
| *Abort Merge* con un file ritoccato dopo la fusione, o cancellato e riscritto | **provato**: regge | git rifiuta. Dopo un pull con autostash: MERGEPULL-1 |
| *Abort Rebase* con modifiche, commit a mano o un file ignorato in mezzo | **provato**: OPERATION-2 | Il file ignorato è sovrascritto, come con git |
| *Abort Rebase* con un file non tracciato in mezzo | **provato**: regge | Rifiuta, il rebase resta |
| *Abort Revert*, o di una patch, dopo un commit fatto a mano | **provato**: OPERATION-8 | |
| *Abort* e *Continue* con le modifiche messe da parte | **provato**: REBASE-7 | Tornano, ma non la versione solo in stage, come con git |
| *Abort* di un cherry-pick avviato dal terminale | **letto** | Stesso codice del revert |
| *Stop Bisect* con modifiche o con commit | **provato**: CHECKOUT-8 | Le modifiche restano |
| *Continue* con segni di conflitto rimasti | **non coperto** qui; **provato** in `prove/conflict`: CONFLICT-1 (grave) | |
| *Continue* con modifiche non in stage, senza niente da committare, o a merge già finito altrove | **provato**: regge | Mai perse; il rebase rifiuta |
| *Continue* o *Skip* di un passo mai partito | **provato**: OPERATION-4, SCIMMIA-3; ALTRUI-3b (grave) | |
| *Continue without hooks*; messaggio scritto nel pannello | **provato** (merge): OPERATION-5, OPERATION-6; **letto** il resto | |
| *Skip* a una fermata *Edit* | **provato**: OPERATION-3 | |
| *Skip* di un passo vuoto | **provato** (revert): regge | Va avanti e tiene le modifiche non in stage |
| Patch (`git am`) ferma dentro un rebase | **provato**: OPERATION-10 | |
| Revert, cherry-pick o merge dentro una fermata *Edit* | **provato**: regge | git rifiuta di continuare cherry-pick e merge |
| Conflitto di uno stash, senza operazione | **letto** | *Abort* e *Skip* non sono offerti |
| *Undo* dopo un *Abort* | **provato**: regge | Dopo un merge annullato toglie l'ultimo commit, e lo dice |
| Worktree collegato | **provato**: regge | Ognuno annulla solo la sua operazione |
| Lock ancora in uso, o di rami e configurazione | **provato**: regge | Rifiutato, o mai offerto. Su Windows non si riesce a togliere quello di un git vivo |
| Lock tolto mentre un commit aspetta nell'editor; `index.lock` più nuovo dell'indice | **provato** il primo: regge; **letto** il secondo | I file restano; si può perdere solo lo stage non ancora attivo |
| App uccisa a metà | **provato** (cambio di ramo): OPERATION-11 | Le altre azioni sono in `prove/cancel` |
| Repository reftable | **non coperto** qui; **provato** in `prove/undo`: UNDO-8 | Revert e cherry-pick fermi non sono visti |
| Windows: *Abort* o *Skip* con un file aperto altrove | **provato**: OPERATION-W1 | Il file aperto da solo regge; il difetto nasce con un `git status` esterno |

Mancano del tutto: *Skip* e *Abort* in un repository reftable con una prova mirata; l'app uccisa durante *Abort*, *Skip* o *Continue*; macOS.

### Risolvere i conflitti: merge tool, lati, *Mark resolved*, *Restart Conflicts*, strumento esterno, rerere

Cartella `conflict`.

| Stato | Esito | Perché / difetto |
|---|---|---|
| *Save* di file con CRLF, a capo misti, BOM; bit di esecuzione | **provato**: regge | Con *Overwrite* e il Cestino acceso il bit invece si perde: CONFLICT-8 |
| File senza a capo finale | **provato**: regge | A e B guadagnano un a capo, come nei marcatori di git |
| File in UTF-16 o Latin-1 | **provato**: CONFLICT-2 | Se lo è il file su disco, lo strumento offre solo i due lati e li scrive giusti. Se lo è solo il lato B, B viene rovinato |
| File oltre 50 MB | **letto** · **provato**: CONFLICT-13 | Oltre il limite l'Output non si apre, quindi non si salva mai un file troncato. Se il file cresce dopo l'apertura, è sovrascritto senza domanda |
| Disco pieno durante *Save* | **provato**: CONFLICT-7 | |
| File cambiato da fuori, indice bloccato | **provato**: regge | Chiede; con l'indice bloccato le scelte restano (prove che c'erano già) |
| Righe che sembrano marcatori nel testo, stile diff3 e zdiff3; un marcatore dimenticato a mano | **provato**: CONFLICT-3, CONFLICT-1 | |
| `conflict-marker-size` diverso da sette | **non coperto** | Difetto già noto prima della caccia (si apre come un conflitto unico con A scelto), non rifatto |
| Scelte non salvate: aggiornamento della lista, cambio scheda, chiusura della finestra | **letto** | Chiede, oppure le tiene. Le strade che le perdono sono più sotto e in SCIMMIA-1, STATUSREAD-2, DOMANDE-6 |
| Scelte non salvate e file risolto da fuori, *Mark all resolved*, *Stage All* | **provato**: CONFLICT-9, CONFLICT-6, CONFLICT-4 | Se il terminale passa al commit dopo, lo strumento si riapre sul nuovo conflitto (letto) |
| Lato cancellato, base, cartella o repository al posto del file, sottomodulo, collegamento | **letto** · **provato** per i collegamenti: regge | Il file va nel Cestino, o l'azione è rifiutata se c'è lavoro. Per i sottomoduli vedi SOTTOMODULI2-4 e SOTTOMODULI2-7 |
| Rinomina da due parti, aggiunto da due parti, cancellato da due parti; più file insieme con uno che fallisce | **letto** | Si può tenere o cancellare; con un errore riprova un file alla volta e nomina i falliti |
| `core.fileMode=false` (com'è su Windows) | **provato**: CONFLICT-W1 | Il bit di esecuzione dato da B si perde, come con git |
| File cifrato da un filtro | **provato**: CONFLICT-14 | |
| *Restart Conflicts* | **provato**: CONFLICT-10, FORMATS-4 | A un passo di rebase già superato non rimette niente in conflitto: regge. Anche CONFLICT-X1: dopo una risoluzione uguale ad A il comando è spento, e dice *Nothing resolved yet* |
| Strumento esterno | **provato**: CONFLICT-5 · **letto** | Uscita con errore: CONFLICT-5. I file `.orig` e di backup li fa lo strumento, CtrlGit non li crea e non li toglie (letto). *Save* mentre lo strumento è aperto: il secondo fallisce e lo dice (letto) |
| rerere; risposte dell'AI | **provato**: CONFLICT-12 · **letto** | Le risposte dell'AI sono scartate se l'Output è cambiato e non toccano il disco; mai provate con risposte vere |
| Conflitto fuori dalle cartelle scelte dello sparse checkout | **provato**: CONFLICT-X2 | *Save* scrive il file e poi dice *Could not save*. Niente si perde; se ne esce aggiungendo la cartella |
| CtrlGit ucciso fra la scrittura e lo stage | **letto** | Il file è scritto e resta in conflitto; alla riapertura si vede com'è su disco |
| Windows: file aperto in un altro programma; finestra vera; macOS | **provato** su Windows: regge · **non coperto** | *Save* e *Restart* sono rifiutati e il file resta intatto. La finestra vera e macOS non sono stati provati |

Mancano del tutto: l'attributo `conflict-marker-size`, le risposte vere dell'AI, macOS e la finestra vera.

### Salvare uno stash: tutto, solo ciò che è in stage, file scelti

Cartella `stashsave`. I tre modi sono indicati dove l'esito cambia.

| Stato | Esito | Perché / difetto |
|---|---|---|
| Versione solo in stage | **provato**: regge; solo stage: STASHSAVE-4 | È nello stash. Il ritorno col *Pop* è un'altra cosa: STASHAPPLY-3 |
| File segnati con `git add -N`, bit di esecuzione, collegamenti | **provato**: regge | Con `git add -N` git rifiuta prima di toccare; in *solo stage* si perde soltanto il segno |
| Sottomodulo con modifiche, aggiunto o spostato | **provato**: regge | La cartella e il lavoro restano |
| *Skip Worktree*, *Assume Unchanged* | **provato**: STASHSAVE-2 | I contenuti restano o git rifiuta; il messaggio dopo il rifiuto può essere falso |
| File ignorati, cartelle vuote, file non tracciati illeggibili | **provato**: regge | Le cartelle vuote spariscono, come con git. File scelti con un non tracciato illeggibile: solo letto |
| CRLF, UTF-16 | **provato**: regge | Un file CRLF con `text=auto` torna con LF, come con git. CRLF con i file scelti: solo letto |
| Filtro che fallisce | **provato**: STASHSAVE-2 | In entrata git rifiuta prima; in uscita la frase è falsa. Solo stage: letto |
| Disco pieno | **provato**: STASHSAVE-2 | Mentre salva non si perde niente; mentre ripulisce i file la frase è falsa. Solo stage e file scelti: letti |
| Un altro programma scrive intanto | **provato**: STASHSAVE-5 | Gli altri due modi hanno la stessa finestra: letti |
| Nomi con parentesi, spazi, accenti, trattino davanti; messaggio con a capo o virgolette | **provato**: regge | git unisce le righe del messaggio |
| File rinominati, cancellati, in parte in stage | **provato**: STASHSAVE-6 | Solo per i file scelti. La rinomina negli altri due modi è letta |
| Ramo senza commit | **provato**: regge | git rifiuta e niente cambia. Solo stage e file scelti: letti |
| Durante merge, rebase, cherry-pick | **provato**: STASHSAVE-3 | Con i file scelti il merge resta: regge |
| Sparse checkout, indice diviso, SHA-256, worktree collegato | **provato**: regge | Solo stage e file scelti: letti per l'indice diviso, SHA-256 e il worktree |
| Repository in formato reftable | **provato**: FORMATS-1 | Solo stage e file scelti: letti, stessa funzione |
| *Cancel* a metà | **provato**: STASHSAVE-2 | Gli altri due modi: letti, git salva prima di togliere |
| Processo ucciso; `index.lock` rimasto | **letto** · **provato**: regge | git registra lo stash prima di cancellare; non provato uccidendolo. Col lock git rifiuta prima e tutto resta com'era |
| Stash detto salvato senza ciò che contava | **provato**: STASHSAVE-7 | Capita se c'è solo un repository annidato |
| Nomi che cambiano solo per le maiuscole | **provato** su Windows: STASHSAVE-6, il resto regge | Su Linux non ha senso. Lo stash intero e il *Pop* reggono |
| Windows: file aperto altrove; nome riservato come `aux.h` | **provato**: STASHSAVE-2, WINDOWS-W1 | Il file aperto lì è il caso di tutti i giorni |

Mancano del tutto: uccidere davvero git a metà dello stash, macOS.

### Applicare, togliere e ritrovare gli stash: *Pop*, *Apply*, *Drop*, *Clear*, *Branch from Stash*, *Find dropped stashes*

Cartella `stashapply`.

| Stato | Esito | Perché / difetto |
|---|---|---|
| Lista degli stash spostata da un altro stash o drop | **letto** | Il commit è cercato prima di agire, e i menu sono legati al commit. Resta la finestra fra la lettura e il comando: con due worktree è CHIUSURA-3 |
| Più *Drop* insieme con uno che manca; *Drop* con un lock | **provato**: regge | Il messaggio *K of N; not done* è solo letto |
| *Clear All Stashes* con uno stash arrivato intanto | **provato**: UIRACE-10 | |
| *Apply* su file modificati, con altro in stage, con stage diverso dal disco | **provato**: regge | git rifiuta e niente cambia |
| Divisione fra in stage e non in stage | **provato**: STASHAPPLY-3 | |
| File non tracciato già sul disco | **provato**: STASHAPPLY-6 | |
| File ignorato o cartella ignorata al posto di un file dello stash | **provato**: STASHAPPLY-4 | |
| *Assume Unchanged*, *Skip Worktree* | **provato**: regge | git rifiuta |
| *Pop* in conflitto; secondo *Pop* | **provato**: regge; STASHAPPLY-8 | Il primo tiene lo stash e lo dice. Il secondo fa sparire *Undo Stash Apply…* |
| *Undo Stash Apply* con file cambiati o creati dopo, o dopo un commit | **provato**: regge | I file creati dopo restano |
| *Apply This File from Stash*: bit, collegamento, CRLF | **provato**: regge; STAGELINES-10 | Il difetto c'è solo con `apply.whitespace=fix` |
| *Branch from Stash* con modifiche, non tracciati, hook; ramo che esiste già | **provato**: STASHAPPLY-7, FUZZFILES-3 · **letto** | Col nome di un ramo esistente il pulsante è spento e git rifiuta |
| *Restore to Stash List*: messaggio, file non tracciati, stash fatti con `-a` | **provato**: regge; STASHAPPLY-11 | Il difetto c'è solo se il messaggio era dato a mano con `git stash store -m` |
| *Find dropped stashes* in reftable, SHA-256, worktree collegato, senza reflog | **provato**: regge | |
| La stessa ricerca con un riferimento rotto | **provato**: STASHAPPLY-1 | |
| La stessa ricerca in un clone shallow o parziale, dopo `gc`; reflog scaduto | **provato** solo con git: regge; STASHAPPLY-9 | Uno stash in lista resta anche dopo un anno; uno tolto e vecchio può sparire al primo `gc` |
| Lista e *Stash* in reftable | **provato**: FORMATS-1 | L'autostash del checkout regge |
| *Cancel* a metà di un *Pop*; disco pieno, cartella in sola lettura, filtro che fallisce | **provato**: regge; STASHAPPLY-6 | Dopo *Cancel* dice quanti file ha cambiato. Gli altri tre solo con git: lo stash resta, il messaggio è quello di STASHAPPLY-6 |
| Sparse checkout, indice diviso, `git add -N`, sottomoduli con modifiche; CtrlGit ucciso a metà | **non coperto** | Mancato il tempo. Lo sparse checkout è stato preso altrove (FUZZFILES-1, FUZZFILES-6). Letto: git tiene lo stash fino all'ultimo passo |
| Windows: file aperto, maiuscole diverse, CRLF | **provato**: STASHAPPLY-6, STASHAPPLY-W1, STASHAPPLY-4 | Reggono il non tracciato con altre maiuscole e il file CRLF |

Mancano del tutto: *Pop* con l'indice diviso o con file segnati con `git add -N`, e il processo ucciso a metà di un *Pop*.

### Sottomoduli: aggiungere, aggiornare, spostare, scartare, togliere

Cartella `submodule`.

| Stato | Esito | Perché / difetto |
|---|---|---|
| *Update* con commit su nessun ramo, anche dal remoto e nell'annidato | **provato**: SUBMODULE-1 | |
| *Update* con rebase o merge in corso, in conflitto, con `update=none` | **provato**: SUBMODULE-2, SUBMODULE-3 | Con conflitti ancora aperti git rifiuta |
| *Update* con file modificati o non tracciati | **provato**: regge | git rifiuta e il file resta |
| *Update* con un file ignorato dove il commit ha un file | **provato**: scritto sopra senza dirlo | Difetto già noto prima della caccia; *Discard* invece lo nomina |
| *Update* o *Open and initialize* con file nella cartella non estratta | **letto** | Rifiutato prima (ci sono già prove). *Checkout* e *Pull* invece li cancellano: CINQUEB-2 |
| *Sync* | **letto** | Riscrive gli indirizzi come git; *Sync all* non dice quali |
| *Edit*: spostare con versione in stage, file nuovi, commit su nessun ramo, `.git` come cartella | **provato**: regge | Se il sottomodulo ha un worktree collegato va riparato a mano, come con `git mv` |
| *Edit*: indirizzo e ramo con commenti e CRLF | **provato**: regge | Byte per byte come git |
| *Edit* e *Delete* con `.gitmodules` cambiato e non in stage; `.gitmodules` in conflitto | **provato**: regge · **letto** | Rifiutati prima. In conflitto: solo letto, *Delete* rifiuta |
| *Discard* con commit su nessun ramo o operazione in corso | **provato**: regge | Nominati, e rifiutato |
| *Discard* di un sottomodulo non registrato in `.git/config` | **provato**: SUBMODULE-3 | |
| *Discard* con un annidato modificato o a un altro commit | **letto** | È nell'elenco, e l'altro commit è lasciato e detto. In reftable no: FORMATS-9 |
| *Deinitialize* con ignorati, versione in stage, rebase, cartella che non si cancella, `config.lock` | **provato**: SUBMODULE-9, SUBMODULE-8, SUBMODULE-2, SUBMODULE-6 | Con `config.lock` risponde fatto e la cartella è vuota: stessa causa di SUBMODULE-6 |
| *Delete* con un lock; clone con worktree o stash; nome diverso dal percorso | **provato**: SUBMODULE-7, SUBMODULE-4, SUBMODULE-10 | |
| Due sottomoduli con lo stesso clone; sottomodulo spostato fra due rami | **provato**: regge; SUBMODULE-5 | Il clone dell'altro resta |
| Sottomodulo fuori dalle cartelle dello sparse checkout | **provato** solo con git: regge | |
| *Add Submodule* con `.gitmodules` già in stage; *Add nested as submodule* | **provato**: SUBMODULE-11 · **letto** | Il secondo non clona niente e il lavoro resta |
| *Push first*; processo ucciso fra i due passi di *Delete* | **letto** | Il primo rifiuta i commit su nessun ramo e dice che cosa è già partito. Per il secondo basta riprovare |
| Windows: file aperto dentro il sottomodulo | **provato**: SUBMODULE-6; lo spostamento regge | *Delete* si ferma a metà cartella |
| Disco pieno durante *Update*; `submodule.<nome>.gitdir` (git 2.52 o dopo); macOS | **non coperto** | Mancato il tempo |

Mancano del tutto: *Push first* con prove nuove, il disco pieno, `submodule.<nome>.gitdir`, macOS.

### Worktree, *Clone*, *Create New Repository*, categorie

Cartella `worktree`.

| Stato | Esito | Perché / difetto |
|---|---|---|
| *Remove* con file nuovi, solo in stage, `git add -N`, merge in conflitto, repository annidato | **provato**: regge | git rifiuta e lo stato è identico |
| *Remove* con ignorati, repository in una cartella ignorata, *Assume Unchanged*, *Skip Worktree* | **provato**: WORKTREE-3 | |
| *Remove* con `status.showUntrackedFiles=no` | **provato**: WORKTREE-4 | |
| *Remove* con sottomoduli | **provato**: WORKTREE-1 | Senza `--force` git rifiuta già perché il sottomodulo c'è |
| *Remove* con HEAD staccato, rebase fermo, bisect, riferimenti del solo worktree | **provato**: WORKTREE-2 | Gli ultimi due solo con git |
| *Remove* con uno stash fatto lì, bloccato, ramo non unito | **provato**: regge | Lo stash è comune e resta; se è bloccato rifiuta anche con `--force`; il ramo resta, detto |
| *Remove* di una cartella sostituita da un collegamento, o con dentro una cartella collegata | **provato**: regge; WORKTREE-5 | Va via solo il collegamento. Se la cartella è spostata e collegata a sé stessa, è svuotata e detta come errore (solo con git) |
| *Remove* con file messi da parte da un rebase; worktree aperto in un'altra scheda | **letto** | I primi hanno già prove. La domanda non dice che c'è la scheda; resta il messaggio in bozza, fino alla chiusura di CtrlGit |
| *Remove* con un terminale dentro | **provato**: su Linux regge, su Windows WORKTREE-5 | |
| Ramo locale e remoto cancellati insieme al worktree | **provato**: WORKTREE-7 · **letto** | Se intanto si sono mossi, git rifiuta il locale e il remoto è controllato (letto) |
| *Prune* con disco staccato o cartella rinominata; bloccato | **provato**: WORKTREE-6 · **letto** | Se è bloccato git lo tiene (letto) |
| *Clone* in una cartella con file, anche con *Cancel* subito | **provato**: regge | Rifiutato, file intatti |
| *Clone* annullato mentre si scrive nella cartella | **provato**: WORKTREE-8 | |
| *Clone* fallito; app chiusa o uccisa | **provato**: regge · **letto** | Resta la cartella vuota. Chiudendo chiede; dopo un'uccisione resta una cartella a metà, con niente dell'utente (letto) |
| *Create New Repository* su cartella con file, README, repository annidato o già esistente | **provato**: regge | Niente sovrascritto, in stage solo i file di CtrlGit |
| *Add Worktree* con file già lì, *Copy* e *Link folders* | **letto** | git rifiuta una cartella non vuota |
| Categorie: eliminare, rinominare, spostare | **letto** | I repository passano alla prima categoria e la domanda lo dice |
| Windows: terminale o file aperto, cartella collegata al worktree principale | **provato**: WORKTREE-5; il resto regge | |

Mancano del tutto: macOS; *Clone* fermato con un clic vero (il segnale è lo stesso, il clic è solo letto).

### *Push*, *Force Push*, *Fetch*, rami e tag remoti, remoti

Cartella `push`. Server finti sul disco, mai un server vero.

| Stato | Esito | Perché / difetto |
|---|---|---|
| Il fetch in sottofondo porta un commit fra la domanda e *Force Push*; il collega invia intanto | **provato**: regge | Il push è legato al commit mostrato, quindi rifiuta. Con `--force` cancella, come dice |
| Commit del collega creduto già riapplicato | **provato**: PUSH-3 | |
| `push.default` matching o upstream | **provato**: PUSH-7, PUSH-4 | |
| `pushRemote` e flusso con fork; ramo e tag con lo stesso nome; hook `pre-push` | **provato**: regge | Guarda il fork giusto. L'hook può rifiutare o fare un fetch senza danni |
| Due indirizzi di push | **provato**: PUSH-6, PUSH-7 | |
| Regole di push proprie, mirror | **provato**: PUSH-4, PUSH-10, CONFIGURAZIONI-2 | Un *Push* semplice può cancellare i commit dei colleghi, come con git |
| *Delete Remote Branch* con commit nuovi | **provato**: PUSH-2 | |
| Due remoti con un nome dentro l'altro | **provato**: PUSH-11 | |
| *Integrate and Replace* in conflitto, con modifiche non in stage | **provato**: regge | Rifiuta o riprende; dopo un annullo dal terminale resta un file in `.git`, senza danni visti. Con lavoro in stage è ALTRUI-3b |
| *Integrate and Replace* sopra un file ignorato | **provato**: scritto sopra senza dirlo | Difetto già noto prima della caccia, come git |
| *Fetch* che scrive sui rami locali, `--prune-tags`, `fetch.pruneTags` | **provato**: PUSH-1 | Sul ramo estratto git rifiuta |
| Tag spostato dal collega | **provato**: regge | git rifiuta di sostituirlo |
| *Remove Remote* con commit che ha solo lui | **provato**: DOMANDE-8 | I rami locali restano |
| Rinominare un remoto; cambiare l'indirizzo con due `url` | **provato**: regge | `remote.pushDefault` tiene il nome vecchio, come git. Con due `url` git rifiuta |
| Un riferimento rifiutato, l'altro no | **provato**: PUSH-7 | |
| *Cancel* a remoto già cambiato | **provato**: PUSH-9 | |
| *Commit and Push*, *Push To*, *Push Tag* | **provato** l'ultimo: regge · **letto** gli altri | *Push Tag* rifiuta un tag già presente. Per *Commit and Push* con cambio di ramo vedi UIRACE-1 |
| *Push Submodules First* con mirror; sottomoduli col `--prune` | **letto** il secondo · **non coperto** il primo | Stesso codice di PUSH-1 |
| reftable e SHA-256; server veri (ssh, HTTP); Windows, macOS | **non coperto** | I passi per Windows sono scritti ma non eseguiti |

Mancano del tutto: server veri, Windows, macOS, *Push Submodules First* con un mirror.

### Editor nell'app, esportazioni, `.gitignore`

Cartella `editor`.

| Stato | Esito | Perché / difetto |
|---|---|---|
| Testo UTF-8 con BOM, LF, CRLF, misti, soli CR, tabulazioni, senza a capo finale | **provato**: regge; EDITOR-4 | 20 000 testi generati tornano uguali. Il difetto è solo nei misti, con una modifica |
| UTF-16, Latin-1, Shift-JIS, byte non validi | **letto** | L'editor non li apre, quindi non può rovinarli |
| Bit di esecuzione, collegamento fisico o interno, attributi, proprietario | **provato**: regge | Il proprietario è letto: scrive nello stesso file |
| File o cartella in sola lettura | **provato**: regge · **letto** la cartella | *Could not save*, disco intatto, testo ancora nell'editor |
| Collegamento fuori dal repository, file speciali | **letto** | Rifiutati; c'è già una prova |
| Disco pieno | **provato**: EDITOR-3 | |
| File cambiato, cancellato o sostituito da una cartella | **provato**: regge · **letto** il cancellato | Chiede prima; il cancellato è riscritto; con la cartella non scrive e il testo resta |
| Oltre 1 MB | **provato**: EDITOR-7 | Non si apre. Se cresce dopo, è salvato intero ma la domanda è falsa |
| *Save* durante un checkout | **provato**: EDITOR-1 | Durante pull, merge, rebase, stash, Hard Reset: solo letti |
| Checkout sotto l'editor aperto, poi *Save* | **provato**: regge | Le modifiche sono tenute, e chiede |
| Altro file, aggiornamento, cambio di repository, chiusura della scheda, uscita | **provato**: regge | Il clic sulla ✕ non è stato rifatto |
| Finestra uccisa | **letto** | Il testo non salvato va perso: non c'è una copia di recupero |
| `Ctrl+Z` dopo il salvataggio; editor di Compare | **provato**: regge · **letto** il secondo | Compare usa lo stesso codice |
| *Overwrite* con il file cambiato ancora a domanda aperta | **letto** | Scrive senza rileggere; la domanda dice già che la versione su disco va persa |
| *Save This Version As*, *Export Patch* | **provato**: EDITOR-6 | Script e collegamenti sono salvati come fa `git show` |
| *Export Archive*: file già lì; *Cancel* a metà, archivio grande a disco pieno | **provato**: EDITOR-5 · **non coperto** | L'archivio di prova era troppo piccolo per riempire il disco |
| *Add to .gitignore* con CRLF, BOM, senza a capo finale, altre codifiche | **provato**: regge; EDITOR-6 | Le altre codifiche sono rifiutate |
| *Add to .gitignore* in un caso particolare | **provato**: RESTOREFILE-13 | Esito detto a torto |
| Esportare le impostazioni, `known_hosts`, i file di `.git/info` | **letto** | File nuovo e poi scambio; quelli di `.git/info` CtrlGit li legge soltanto |
| Windows: file tenuto da un altro programma | **provato**: EDITOR-5, EDITOR-6 | Con un blocco esclusivo regge; con uno condiviso `.gitignore` è svuotato |

Mancano del tutto: *Export Archive* annullato, macOS, il *Save* dell'editor su Windows con un file bloccato.

### Impostazioni, bozze, uscita da CtrlGit

Cartella `settings`.

| Stato | Esito | Perché / difetto |
|---|---|---|
| Due CtrlGit che salvano insieme | **provato**: regge | Nessun repository perso o doppio; al più una categoria vuota |
| File di una versione più nuova, chiavi sconosciute; versione più vecchia | **provato**: regge · **letto** la vecchia | Le vecchie sono convertite con una copia; provato nella 0.34 |
| File rovinato, tolto o più vecchio all'avvio | **provato**: SETTINGS-3 | Copia e avviso ci sono; il token del server proprio va perso |
| File rovinato mentre CtrlGit gira | **provato**: SETTINGS-6 | Se è vuoto o tolto è riscritto intero |
| Disco pieno; CtrlGit ucciso durante il salvataggio | **provato**: regge | Il file è sempre intero |
| `config.json` in sola lettura o collegamento, permessi | **non coperto** | Difetto già noto prima della caccia, non rifatto |
| *Import settings* di un file estraneo, parziale | **provato**: SETTINGS-7 · **letto** il parziale | |
| *Reset*, *Clear recent*, temi personali | **letto** | Chiedono e dicono che cosa va |
| Repository su un disco staccato | **provato**: SETTINGS-5 | |
| `~/.gitconfig`: collegamento, commenti, CRLF, permessi, cartella in sola lettura | **provato**: regge | Lo scrive git; il rifiuto è detto |
| `~/.gitconfig` con file inclusi o valori doppi | **provato**: SETTINGS-8 | |
| `known_hosts`, chiavi SSH | **letto** | Scambio in un colpo solo; una chiave non è mai sostituita |
| Messaggio di commit in bozza | **provato**: SETTINGS-1 | Cambiare scheda lo tiene; chiuderla o uscire no |
| Pull request in bozza | **provato**: SETTINGS-2, SETTINGS-4 | |
| Messaggio di un'operazione in corso | **provato**: SETTINGS-2 | Chiudere e riaprire la scheda lo tiene |
| Uscita con git in corso | **letto** | Chiede; non conta un *Create New Repository* in corso |
| Terminale di CtrlGit con un programma aperto | **provato**: DOMANDE-9 | |
| Rinominare o cancellare una categoria | **letto** | Nomi doppi rifiutati |
| Credenziali HTTPS | **letto** in parte | *Forget* è un gesto chiesto. Il portachiavi vero non è stato provato |
| Windows | **provato**: SETTINGS-3, SETTINGS-6, SETTINGS-7, SETTINGS-8 | Il resto regge come su Linux. Non provati un disco di rete staccato e il Gestore credenziali |

Mancano del tutto: il portachiavi vero del sistema, il disco di rete staccato su Windows, macOS.

### Fermare un'azione a metà: *Cancel* e CtrlGit ucciso

Cartella `cancel`. Ogni azione è stata fermata prima di ogni suo comando git, in tutti e due i modi; «dentro» vuol dire mentre git scrive.

| Stato | Esito | Perché / difetto |
|---|---|---|
| Checkout con autostash | **provato**: CANCEL-3 | 26 comandi, e dentro lo stash; dentro il checkout ci sono già prove |
| *Reset Local to Here* con autostash | **provato**: CANCEL-3 | 31 comandi: tutto è nello stash. Dentro un comando: non coperto |
| *Pull* con autostash | **provato** dentro: CANCEL-1 (rebase), MERGEPULL-2 (merge) | Fra i comandi: non coperto |
| *Stash* di tutto, dei file scelti, solo stage | **provato**: regge | Le frasi sbagliate sono in STASHSAVE-2 |
| *Discard* e *Hard Reset*, Cestino acceso | **provato**: regge | Dopo un'uccisione i file sono nel Cestino e la lista li dà cancellati, senza dirlo. Dentro un comando: non coperto |
| Gli stessi, Cestino spento | **provato**: regge | Si perde solo ciò che la domanda nomina. Dentro un comando: non coperto |
| *Drop*, *Squash*, rebase interattivo | **provato**: CANCEL-1, REBASE-2, CANCEL-4 | |
| *Abort* dopo un *Cancel* a metà commit | **provato**: REBASE-2 | È rifiutato per i file che git stesso stava scrivendo. Si esce con *Discard* di quei soli file |
| *Reword* di un commit vecchio; *Reword* nell'editor annullato | **provato**: regge | Il ramo si sposta con un solo passo, alla fine; *Continue* tiene il messaggio. *Cancel* nelle ultime letture: CANCEL-4. Dentro un comando: non coperto il primo |
| *Integrate and Replace*, *Restart Conflicts* | **provato**: regge | Del primo resta un file innocuo in `.git`. Dentro un comando: non coperto |
| Sottomoduli: *Delete*, *Deinitialize*, *Discard* | **provato**: regge; CANCEL-4 | Le modifiche sono nel Cestino, i commit nel clone. Il difetto è solo un motivo falso. Dentro un comando: non coperto |
| *Remove Worktree* con `--force` | **provato**: regge | Dice che cosa ha già tolto. Dentro un comando: non coperto |
| *Export Patch* | **provato**: regge | Dopo un'uccisione resta in `.git` una copia dell'indice che nessuno toglie. Dentro un comando: non coperto |
| *Undo* di un *Drop* | **provato**: CHIUSURA-5 | Ucciso prima dell'ultimo passo, un ramo appoggiato sopra resta indietro e niente lo dice. Dentro un comando: non coperto |
| File messi da parte da un rebase; segni, riferimenti e file temporanei | **provato**: regge | I file tornano alla riapertura. *Discard all* ucciso a metà può togliere un segno *Assume Unchanged*; il contenuto resta |
| Configurazione cambiata; finestra chiusa durante un'azione | **letto** | Solo le azioni sui sottomoduli la scrivono. La chiusura chiede sempre; che cosa succede dopo è in *Chiudere CtrlGit* |
| Windows | **provato**: CANCEL-1 | Prima arriva la domanda *File in Use*: *Retry* salva tutto, *Skip* porta al guasto. Provato anche dalla finestra vera |
| Patch via mail, bisect, *Clone*, LFS; disco pieno; due CtrlGit insieme | **non coperto** | *Clone* è in WORKTREE-8, due finestre sono in *Chiudere CtrlGit* |

Mancano del tutto: *Cancel* in un bisect, nell'applicazione di una patch via mail e nei comandi LFS.

### Repository molto grandi: sparse checkout, clone parziale, cache, LFS

Cartella `bigrepo`.

| Stato | Esito | Perché / difetto |
|---|---|---|
| Scegliere le cartelle con file modificati, in stage, solo in stage, `git add -N`, non tracciati | **provato**: regge | Restano. L'avviso di git non è riportato |
| Scegliere le cartelle con file ignorati, repository o worktree ignorati | **provato**: BIGREPO-1 | |
| Con file *Skip Worktree* | **provato**: BIGREPO-2 | Se lo sparse checkout era già acceso git li tiene, ma il segno sparisce |
| Con file *Assume Unchanged* | **provato**: regge | Tenuto e nominato |
| Regole scritte a mano | **provato**: BIGREPO-7 | Nella forma non a cartelle la finestra avvisa (letto) |
| `index.lock` presente | **provato**: BIGREPO-5 | |
| Fermato a metà | **provato** solo con git: regge | Il messaggio dell'app non è stato visto |
| Sparse checkout in un worktree collegato | **provato**: regge | Le cartelle scelte valgono solo lì |
| Spegnerlo con un file al posto di un altro | **provato**: BIGREPO-6 | Niente è sovrascritto; è falso *every file is back* |
| Clone parziale senza rete: accendere o spegnere, checkout con autostash, *Hard Reset* | **provato**: regge | Si ferma, e le modifiche ci sono o sono nel Cestino |
| Clone parziale senza rete: *Restore*, *Discard* a Cestino spento | **provato**: BIGREPO-8 | A Cestino acceso si ferma senza toccare niente |
| Cache dei file non tracciati: *Remove Worktree* | **provato**: BIGREPO-3 | Su Linux serve anche `core.trustctime=false` |
| Cache dei file non tracciati: *Deinitialize*; *Discard*, *Stash*, stage | **provato**: regge · **letto** gli altri | La finestra legge da sé e chiede *Force* |
| fsmonitor e azioni che cancellano | **letto** | Spento per ogni comando; c'è già una prova |
| Manutenzione, commit-graph, *Unshallow* | **letto** | Non toccano file né rami. *Stop* toglie anche un `maintenance.auto=false` dell'utente |
| Pulizia LFS | **provato**: BIGREPO-4 | Il resto è nella tabella LFS |
| *Pull LFS Files*, *Lock*, *Unlock*, *Fetch* | **letto** qui, **provato** dopo per il primo: regge | I file modificati restano |
| *Untrack* a disco pieno | **provato** una volta: regge | |
| Windows | **non coperto** | Prove pronte, mai eseguite. Sparse checkout con un file aperto altrove: neanche preparato |

Mancano del tutto: Windows (qui conta: BIGREPO-3 lì potrebbe essere più facile), macOS, git-lfs più vecchio della 3.5.

### Che cosa mostra CtrlGit contro che cosa vede git

Cartella `statusread`. «Uguale» vuol dire che la lista di CtrlGit e `git status` coincidono.

| Stato | Esito | Perché / difetto |
|---|---|---|
| Fine riga, attributi, BOM, filtri che funzionano | **provato**: regge | Uguale |
| Filtro obbligatorio che fallisce, o senza comando | **provato**: STATUSREAD-2 | Senza comando CtrlGit mostra di più di git |
| Modifica nello stesso secondo, orari futuri o rimessi, `core.trustctime`, `core.checkStat`; anche con indice diviso o sparse checkout | **provato**: regge | Uguale |
| Lo stesso con lo sparse index | **provato**: STATUSREAD-1 | |
| Indice riscritto con lo stesso orario o uno più vecchio | **provato**: STATUSREAD-4 | |
| Solo permessi, collegamenti, file e cartella scambiati, illeggibili, file speciali | **provato**: regge | Per i file speciali cambia solo la lettera |
| Indice diviso, versione 4, assente | **provato**: regge | |
| *Skip Worktree*, *Assume Unchanged*, `git add -N` | **provato**: regge | |
| Tutti i tipi di conflitto; rinomine e copie | **provato**: regge | Con un sottomodulo spostato c'è SOTTOMODULI2-7 |
| Non tracciati e ignorati, regole negate, `core.excludesFile` | **provato**: regge | Con un percorso relativo mostra un file in più |
| `status.showUntrackedFiles=no` | **provato**: regge | La lista li nasconde come git; *Discard all* li nomina lo stesso |
| `core.ignoreCase`, accenti scomposti | **provato**: regge | Su Linux può esserci una riga doppia, innocua |
| Nomi non UTF-8, con a capo, virgolette, caratteri speciali | **provato**: regge | |
| Repository annidati; reftable; SHA-256; variabili `GIT_*` | **provato**: regge | |
| Worktree collegato con configurazione propria | **provato**: regge; STATUSREAD-3 | Il difetto è solo con una forma rara di `includeIf` |
| Avanti e indietro; elenco degli stash | **provato**: regge | In reftable vedi FORMATS-1 |
| Contenuto degli stash nelle domande, reflog, stato «unito», controllo dei file cambiati | **letto** | Li legge git; il controllo avvia solo una lettura |
| Windows | **provato**: STATUSREAD-1, STATUSREAD-4 | Su NTFS |
| Disco che ignora le maiuscole, exFAT, disco di macOS; altre versioni di git; filtro con il vero git-lfs | **non coperto** | Non c'era il disco. Le versioni di git erano state provate per la 0.33; per LFS c'era un sostituto |

Mancano del tutto: exFAT e FAT32 veri, macOS.

### La finestra che agisce sulla cosa sbagliata

Cartella `uirace`. Lo stato cambia mentre la domanda è aperta, o mentre un'altra azione gira.

| Stato | Esito | Perché / difetto |
|---|---|---|
| *Discard* di file, blocchi o righe con il file rimodificato | **provato**: UIRACE-10 | A Cestino acceso il file va nel Cestino. File nuovi non nominati: rifiutato (letto) |
| *Discard all* con un merge cominciato intanto | **provato**: regge | Il merge resta |
| *Drop* di uno o più stash; *Clear All Stashes* | **letto** · **provato**: UIRACE-10 | *Drop* è legato al commit |
| *Delete Branch*, *Force Delete*, *Delete Tag*, *Clean Up Branches* | **letto** il primo · **provato**: UIRACE-5, UIRACE-8 | Senza forzare git rifiuta i rami non uniti. *Delete All N* è letto, stesso codice |
| *Hard Reset* con un altro ramo estratto | **provato**: UIRACE-10 | File nuovi: rifiutato (letto) |
| Merge, rebase, *Mixed Reset* con un checkout in coda | **provato**: UIRACE-2 | *Soft Reset* letto, stessa funzione |
| *Reset Local to Here* con commit nuovi | **letto** | Conta quelli veri, e *Undo* li riporta |
| *Remove Worktree*, *Delete Submodule*, *Discard Submodule Changes* | **letto** | Rileggono, o git rifiuta. A Cestino spento il caso del sottomodulo era già noto |
| *Delete Remote Branch* con un commit del collega | **provato**: UIRACE-10, PUSH-2 | |
| *Force Push* con ramo o remoto cambiati | **letto** | Controlla il ramo e il commit del remoto |
| *Commit and push*, poi cambio di ramo | **provato**: UIRACE-1 | |
| *Amend* ancora spuntato dopo un checkout | **provato**: UIRACE-3 | |
| *Skip* e *Abort* a un'altra fermata; *Abort* a una fermata *Edit* | **provato**: UIRACE-6, OPERATION-2 | |
| *Restart Conflicts*, *Drop Commits*, piano di rebase, *Put Back* | **letto** | Rileggono, o rifiutano se il ramo è cambiato |
| Cambio di scheda con la domanda aperta; due schede sullo stesso repository | **letto** | La domanda si chiude; la seconda scheda non è possibile. Su Windows il caso era già noto |
| Due schede su due worktree | **non coperto** qui | Provato dopo: CHIUSURA-3 |
| Doppio clic sulla conferma; *Push* dopo un *Commit* in coda | **provato**: regge; UIRACE-9 | |
| `Enter`, `Esc`, `Canc`; selezione multipla; righe nascoste; menu aperto; azione in coda su un altro repository | **letto** | Vale la risposta sicura, le selezioni vanno per nome, ogni azione porta il suo repository |
| Scheda o finestra chiuse con testo scritto | **provato**: SETTINGS-1 | |
| Windows | **non coperto** | Le finestre di tempo lì sono più larghe (dedotto) |

Mancano del tutto: queste prove su Windows e su macOS.

### Le azioni comuni nei formati particolari di repository

Cartella `formats`. Provate 18 azioni: *Discard*, *Discard all*, *Hard Reset* con *Undo* e *Redo*, stash intero e di file scelti, checkout con autostash, *Drop*, *Reword*, *Delete Branch*, *Restore to Stash List*, file da uno stash,
*Restart Conflicts*, *Undo Stash Apply*, *Remove Worktree*, *Export Patch*, *Restore*, rebase con file ignorati, azioni sopra un sottomodulo.

| Stato | Esito | Perché / difetto |
|---|---|---|
| SHA-256 | **provato**: FORMATS-4 | Solo *Restart Conflicts*; il resto regge |
| reftable | **provato**: FORMATS-1, FORMATS-9 | *Discard*, *Hard Reset*, *Drop*, *Reword* e le altre reggono |
| Worktree collegato con configurazione propria | **provato**: regge | |
| Worktree di un repository bare | **provato**: UNDO-9 | |
| Indice diviso, indice versione 4, `core.worktree` altrove | **provato**: regge | |
| Sparse checkout e sparse index | **provato**: regge | Cambia solo che i file fuori dalle cartelle scelte non ci sono. I buchi dello sparse sono in BIGREPO e FUZZFILES |
| Clone shallow | **provato**: regge; REBASE-9 | Il difetto è nel *Drop* del commit più vecchio |
| Clone parziale | **provato**: regge | Senza rete si ferma prima. *Restart Conflicts* non coperto: il conflitto non nasce |
| Aperto da un collegamento, dentro un altro repository, sottomodulo come radice | **provato**: regge | |
| Nome non UTF-8 accanto | **provato**: regge; RESET-1 | *Discard all* rifiuta prima. RESET-1 riguarda *Hard Reset* con *Undo* |
| Nome non UTF-8 nel conflitto o in *Undo Stash Apply* | **non coperto** | Lasciato fuori per scelta |
| Nomi con a capo, virgolette, due punti davanti, spazio in coda, caratteri speciali | **provato**: FORMATS-2, FORMATS-8, FORMATS-4 | Il resto regge, anche con 9 000 file scelti insieme |
| Celle senza senso: *Reword* con nomi strani; *Delete Branch*, *Remove Worktree*, rebase e azioni su un sottomodulo con un nome non UTF-8 accanto; *Delete Branch* e azioni su un sottomodulo con nomi strani | **non coperto** | Il nome del file non entra in gioco (dedotto) |
| Repository annidati in ogni formato | **provato**: regge | Restano tutti. Un bare fa rifiutare lo stash |
| Prima del primo commit | **provato**: regge | |
| Windows, percorsi particolari | **provato**: FORMATS-1 | Sette azioni in undici forme: tutto il resto regge. *Reword* in un worktree: COMMIT-W1 |
| Finestra vera; git diverso da 2.56; `relativeWorktrees`; percorsi oltre 260 caratteri; condivisioni di rete | **non coperto** | Le funzioni sono quelle dei pulsanti; le frasi di FORMATS-9, 3, 4 e 8 sono state viste nella finestra di prova |

Mancano del tutto: altre versioni di git, `extensions.relativeWorktrees`, le condivisioni di rete.

### Ciò che è solo di Windows

Cartella `windows`, più i `WINDOWS.md` delle altre. Windows 11 e git 2.56.1 veri. Qui 25 file di prove hanno girato: checkout, commit, scarti, stage, stash, *Undo*, reset, *Restore*, rami, pull e merge, rebase, bisect e patch, operazioni ferme,
conflitti, sottomoduli, worktree, editor, impostazioni, *Cancel*, stato, formati, hook e altri casi sparsi.

| Stato | Esito | Perché / difetto |
|---|---|---|
| Percorsi oltre 260 caratteri | **provato**: regge | Neo: *Stage All* dice fatto e lascia fuori il file lungo |
| Nomi riservati (`aux.h`) | **provato**: WINDOWS-W1 | *Discard* e *Stage All* reggono |
| Nome che finisce con un punto | **provato**: WINDOWS-4 | A Cestino spento lo scarto può togliere un altro file, come con git |
| File aperto altrove: *Pull*, *Drop*, checkout, *Stash*, *Abort* | **provato**: MERGEPULL-1, MERGEPULL-2, CANCEL-1, CHECKOUT-6, STASHSAVE-2 | Con *Retry* reggono, con *Skip* no. Un *Abort* semplice regge |
| File aperto altrove: *Pop*, *Undo Stash Apply*, *Restore*, *Apply Patch*, worktree, sottomoduli | **provato**: STASHAPPLY-6, STASHAPPLY-W1, RESTOREFILE-9, PICKAPPLY-3, WORKTREE-5, SUBMODULE-6 | *Discard* di un blocco, *Save* e *Restart* dei conflitti sono rifiutati senza danni |
| File illeggibile durante un `git status` esterno; lock tenuto da un git vivo; ref tenuto aperto | **provato**: OPERATION-W1; regge; ALTRUI-14 | Il lock di un git vivo non si toglie |
| Attributo di sola lettura | **provato**: regge | Il file è nel Cestino o nello stash |
| Solo maiuscole diverse: scarto, reset, *Restore*, rami e tag | **provato**: DISCARD-W1, RESET-W2, RESTOREFILE-W1, RESTOREFILE-W2, REFS-W1 | I gemelli `README` e `Readme` reggono. UNDO-1 non si allarga alle maiuscole |
| Solo maiuscole diverse: sottomodulo contro file | **non coperto** | Prova pronta, mai eseguita |
| Bit di esecuzione | **provato**: STASHAPPLY-3, CONFLICT-W1, STAGELINES-9 | L'esportazione non è coperta |
| CRLF | **provato**: CHECKOUT-11 | Scartare un blocco porta tutto il file a CRLF, come con git |
| Chiusura forzata con *Cancel* | **provato**: WINDOWS-5, FORGEHOOKS-1, REBASE-2 | |
| Worktree collegato o sottomodulo: *Edit commit message…* di un commit vecchio | **provato**: COMMIT-W1 | |
| Nomi 8.3, accenti composti o scomposti; limiti del Cestino (rete, spento, piccolo) | **provato** i nomi 8.3 come percorso del repository: regge · **letto** gli altri | Il Cestino rifiuta prima. DISCARD-2 (repository nella radice di un volume) non provato lì |
| Flussi alternativi e attributi; segnaposto di OneDrive | **letto** | L'editor riscrive lo stesso file, git ne crea uno nuovo. Scarto di un segnaposto: non coperto |
| I difetti di Linux rifatti lì (commit, hook, impostazioni, pull, *Undo*, bisect e altri) | **provato**: riprodotti | Fra gli altri UNDO-1, DISCARD-1, FORGEHOOKS-1, COMMIT-1, UNDO-2, PICKAPPLY-1, ALTRUI-9 (passi solo nelle prove) |

Mancano del tutto su Windows: push, repository grandi, finestra che agisce sulla cosa sbagliata, i due generatori casuali e tutte le ricerche del secondo giro (uscite, domande, configurazioni, gesti a caso, repository annidati,
LFS, sottomoduli con `recurse`, chiusura). Per molte c'è una prova pronta, mai eseguita.

### Hook, ripetizioni dopo un errore, pull request, `difftool`

Cartella `forgehooks`. Hook e `gh` sono controfigure.

| Stato | Esito | Perché / difetto |
|---|---|---|
| *Commit and push* con il push fallito, poi *Push* | **provato**: regge | Il commit è uno solo |
| *Commit without hooks* dopo aver cambiato lo stage; fermato da un lock | **provato**: regge | Prende anche il file nuovo, come git; il messaggio torna |
| *Amend* rifiutato e cambio di ramo | **provato**: FORGEHOOKS-6 | |
| *Force Push* rifiutato, fetch, di nuovo | **provato**: regge | *Nothing pushed* |
| Ripetere su un'altra scheda o un altro ramo; *Drop* a metà; dopo un accesso | **letto** | C'è una nota per repository; a metà operazione si offre *Continue*; per l'accesso risponde lo stesso git |
| Checkout con autostash fallito e ripetuto | **provato**: FORGEHOOKS-9 | |
| *Cancel* durante `pre-commit` | **provato**: FORGEHOOKS-1 | Con lint-staged la copia è in STASHES: regge |
| *Cancel* durante `post-merge` | **provato**: MERGEPULL-2 | |
| *Cancel* durante `post-checkout` | **provato**: regge | Dice *cancelled* a ramo già cambiato, ma lo stash è tenuto e detto |
| `post-checkout` che fallisce: checkout, *Hard Reset*, *Clone* | **provato**: regge | Il *Clone* è detto fallito, la cartella resta |
| `post-checkout` che fallisce: conflitti, scarti, *Restore*, stash, worktree | **provato**: FORGEHOOKS-3, FORGEHOOKS-4, FORGEHOOKS-7, STASHAPPLY-7 | |
| `post-merge` e `post-rewrite` che falliscono | **provato** con git: regge | git risponde comunque riuscito |
| Pull request con commit propri o modifiche | **provato**: FORGEHOOKS-5, FORGEHOOKS-8 | Commit e lavoro restano |
| Pull request aperta in un altro worktree | **provato**: regge | |
| Pull request con `glab` o `az` | **non coperto** | Solo `gh` ha una controfigura |
| `difftool --dir-diff`: file cambiato fuori, strumento che si stacca | **provato**: regge | Il salvataggio tardivo si perde, come con git |
| Alias di git, ambiente di avvio | **letto** | Un alias non sostituisce i comandi; CtrlGit aggiunge solo in fondo al PATH |
| Bozza di pull request | **provato**: SETTINGS-2, SETTINGS-4 | |
| Windows | **provato**: FORGEHOOKS-1, MERGEPULL-2, FORGEHOOKS-3 | Lì nessun hook può rimettere le modifiche |

Mancano del tutto: `glab`, `az`, `gh` e i framework di hook veri, macOS.

### File a caso: un generatore che prova azioni su alberi di lavoro inventati

Cartella `fuzzfiles`. Il generatore controlla che ogni contenuto di prima ci sia ancora, o sia stato nominato. Decine o centinaia di volte per azione.

| Stato | Esito | Perché / difetto |
|---|---|---|
| Checkout con autostash, *Create Branch*, *Reset Local* | **provato**: FUZZFILES-1, FUZZFILES-6, FUZZFILES-5, CHECKOUT-7 | |
| Checkout senza autostash | **provato**: regge | |
| *Stash* di tutto, solo stage, file scelti | **provato**: STASHSAVE-2 | |
| *Pop*, *Apply*, *Undo Stash Apply*, *Branch from Stash* | **provato**: FUZZFILES-3, FUZZFILES-6, STASHAPPLY-3, STASHAPPLY-6 | |
| *Discard* di file, cartelle, blocchi, tutto | **provato**: FUZZFILES-4, STAGELINES-8 | |
| *Discard* di singole righe | **non coperto** | Il generatore fa solo blocchi interi |
| *Restore* di uno o molti file | **provato**: regge | Con file e cartella scambiati l'errore è quello grezzo di git |
| *Soft*, *Mixed*, *Hard Reset* | **provato**: RESET-2 | |
| Merge, fast-forward, *Pull* | **provato**: FUZZFILES-1, FUZZFILES-2, MERGEPULL-3, MERGEPULL-5 | |
| Rebase, editor, *Squash*, *Drop*, *Reword* | **provato**: FUZZFILES-5, FUZZFILES-6, UNDO-3 | |
| Cherry-pick, revert | **provato**: FUZZFILES-1, PICKAPPLY-2, PICKAPPLY-10 | |
| *Abort*, *Skip*, *Continue* | **provato**: OPERATION-1, OPERATION-2 | |
| Conflitti: lati, base, *Mark resolved*, *Restart* | **provato**: regge | Poche volte, meno di 20 per i lati |
| Conflitti: *Save* del merge tool | **non coperto** | Si fa solo dalla finestra; vedi la tabella dei conflitti |
| *Undo* e *Redo* | **provato**: FUZZFILES-1, UNDO-2, UNDO-3 | |
| Alberi inventati: rinomine, collegamenti, permessi, CRLF, attributi, file marcati, `git add -N`, worktree collegato, indice diviso | **provato** | Sono dentro tutte le righe sopra |
| Ramo senza commit, sparse checkout | **provato** poco | 2 e 3 casi su 100 |
| Cartella tracciata sostituita da un collegamento | **provato**: regge | Niente si perde fuori dal repository |
| Sottomoduli, LFS, altre codifiche, SHA-256, reftable, processo ucciso | **non coperto** | Sono nelle altre tabelle |
| Altre versioni di git; Windows | **non coperto** | FUZZFILES-1, 2, 3, 5 e 6 sono confrontati con git da solo su più versioni. Il generatore ha girato solo con la 2.56 |

Mancano del tutto: il *Discard* di singole righe a caso, il generatore su Windows e con altre versioni di git.

### Commit, rami e *Undo* a caso: un generatore che prova storie inventate

Cartella `fuzzrefs`.

| Stato | Esito | Perché / difetto |
|---|---|---|
| Commit e *Amend* | **provato**: regge | Messaggio, autore e contenuti tenuti |
| Commit *fixup!* e *squash!* | **provato** poco | Senza niente in stage sono rifiutati, e capitava quasi sempre |
| *Reword* dell'ultimo e di uno vecchio, con merge, codifiche, firme | **provato**: REBASE-11 | Si perdono solo le note |
| *Drop* con conflitto, *Continue*, *Skip*, *Abort* | **provato**: regge | Via solo i commit chiesti; se intanto arriva un commit, rifiuta |
| *Squash* e *Fixup* trascinati | **provato**: FUZZREFS-2 | |
| Rebase interattivo, autosquash, cherry-pick, rebase su un altro ramo | **provato**: regge | La versione solo in stage si perde: già noto |
| Merge, *Pull*, fast-forward, reset sul remoto | **provato**: regge | |
| Revert e cherry-pick puliti, anche di un merge | **provato**: regge | |
| Revert e cherry-pick con lavoro in stage | **provato**: ALTRUI-3b | |
| *Undo* e *Redo* di commit, *Amend*, reset, checkout, *Drop* | **provato**: FUZZREFS-3, UNDO-3, UNDO-5 | |
| Rami e tag: creare, cancellare, rinominare, pulizia | **provato**: regge | *Lost Commits* ritrova tutto; per i tag annotati no: DOMANDE-1 |
| Stash: salvare, *Pop*, *Apply*, ramo | **provato**: regge | |
| *Push*, *Force Push* con controllo, *Integrate* | **provato**: regge | Nessun commit remoto tolto senza mostrarlo |
| Reflog scaduto | **provato** poco | Una decina di volte |
| git 2.39.5 e 2.45.4 | **provato**: regge | 300 casi |
| Due schede o due azioni insieme | **non coperto** | Il generatore fa un passo alla volta; vedi UIRACE e CHIUSURA-3 |
| Hook, sottomoduli, sparse, shallow, disco pieno, processo ucciso; `--force` semplice, cancellare un ramo remoto | **non coperto** | Sono nelle altre tabelle |
| Windows | **non coperto** | Una prova pronta, mai eseguita |

Mancano del tutto: azioni contemporanee a caso, Windows.

### Le vie d'uscita dopo un errore, un rifiuto o un *Cancel*

Cartella `uscite`. In ogni stato c'era lavoro di 14 tipi, nato prima o durante la fermata (28 casi): circa 8 000 coppie fra lavoro e uscita.

| Stato | Esito | Perché / difetto |
|---|---|---|
| Merge in conflitto, rifiutato, con autostash o fermato da un hook | **provato**: OPERATION-1, USCITE-8 | |
| *Pull* con merge o rebase | **provato**: OPERATION-1, OPERATION-2 | Il fallimento a metà è in MERGEPULL-1 e 2, non rifatto |
| Rebase in conflitto, fermata *Edit*, comando fallito | **provato**: OPERATION-2, OPERATION-3, DOMANDE-10 | Con l'hook del *Reword* solo 7 casi su 28 |
| *Drop*, *Squash*, cherry-pick in conflitto | **provato**: OPERATION-2 | *Drop*: 9 casi su 28 |
| Revert di uno o due commit | **provato**: ALTRUI-3b, OPERATION-4, DOMANDE-2, USCITE-6 | |
| Patch via mail, una o tre, rifiutata o in conflitto | **provato**: USCITE-4, USCITE-6 | |
| *Integrate and Replace* rifiutato o in conflitto | **provato**: ALTRUI-3b, DOMANDE-2 | |
| *Pop* e *Apply* in conflitto | **provato**: regge | |
| Checkout, *New Branch*, *Reset Local* con autostash, anche in conflitto | **provato**: regge | Lo stash è tenuto e detto |
| Gli stessi annullati: *Put Back* e *Finish* | **provato**: USCITE-5 | Vale anche per *Branch from Stash*. Il checkout semplice regge |
| *Commit*, *Stage all*, *Pull* annullati | **provato**: USCITE-2 | |
| Commit rifiutato da un hook e altro messaggio scritto intanto | **letto** | Il messaggio rifiutato è aggiunto, non sostituito |
| Azione fermata da `pre-rebase`, poi ripetuta | **letto** | Rifiuta se il ramo si è mosso |
| Bisect | **provato**: PICKAPPLY-1, PICKAPPLY-6, PICKAPPLY-7, CHECKOUT-8 | Niente di nuovo |
| *Remove lock file* | **letto** | Ricontrolla che il lock sia di git e vecchio di 30 secondi |
| *Push* rifiutato | **provato** solo *Integrate* | *Pull* e *Force Push* sono nella tabella del push |
| Sottomoduli, worktree, sparse checkout, *Clone*: pulsanti dopo l'errore | **non coperto** | Mancato il tempo; le altre tabelle li hanno in parte |

Mancano del tutto: i pulsanti dopo un errore di sottomoduli, worktree, sparse checkout e *Clone*; Windows.

### Le frasi delle domande e dei messaggi, messe alla prova

Cartella `domande`. Dove c'è il numero di un'altra ricerca, la frase era già stata provata lì.

| Stato | Esito | Perché / difetto |
|---|---|---|
| *No lost commits: every commit is on…* | **provato**: DOMANDE-1, DOMANDE-7 | |
| *Discard all and end the revert*, *the merge*, *the cherry-pick* | **provato**: DOMANDE-2 | Il merge finisce davvero. Cherry-pick di più commit: solo se avviato da terminale, provato con git |
| *Discard all*: *the rebase stays in progress* | **provato**: DOMANDE-3 | |
| *Discard the unstaged changes*; *Put Back*; *Finish Checking Out*, *Leave As Is* | **provato**: DOMANDE-4 | La prima è nelle ricerche DISCARD e STAGELINES; le ultime due erano già note |
| *Hard Reset*: *nothing uncommitted is thrown away*; annullato a metà; *Undo puts those commits back* | **provato**: regge; DOMANDE-10 | I cambi di permessi sono nominati; la barra nomina il Cestino |
| *Reset Local*: *Undo brings them back*; *uncommitted changes are kept* | **provato**: regge; UNDO-3 | |
| *Drop*: *Undo puts them back* | **provato**: UNDO-9, UNDO-3 | |
| *Delete Tag*: *the next fetch brings it back* | **provato**: DOMANDE-11, REFS-7 | |
| *Delete Branch*, *Force Delete*, *Clean Up*, *Delete All N* | **provato**: REFS-3, REFS-4, REFS-8, UIRACE-5, UIRACE-8 | *Delete All N* era già noto: non dice quali commit restano senza nome |
| *Delete Remote Branch*, *Remove Remote* | **provato**: PUSH-2, DOMANDE-8 | |
| *Force Push*, *Integrate and Replace* | **provato**: PUSH-3, PUSH-4, PUSH-9 | Un merge fra i commit dei colleghi toglie l'offerta (letto) |
| Sottomoduli: *nothing is lost*, *its clone is kept*, non tracciati nascosti | **provato**: regge; SUBMODULE-4 | La storia di un annidato finisce nel clone |
| *Remove Worktree*: *kept if its commits are on no other branch* | **letto** | Conta rami, remoti e tag prima di cancellare |
| *Undo Stash Apply*; *Drop* e *Clear* degli stash | **letto** · **provato**: STASHAPPLY-9, UIRACE-10 | Rifiuta se lo stash non è più in lista |
| *Abort*, *Skip* | **provato**: OPERATION-1, OPERATION-2, OPERATION-3, UIRACE-6 | |
| *Restart Conflicts*, *Overwrite*, *Mark resolved*, *Restore*, *Create Pull Request* | **provato** altrove | Vedi CONFLICT, RESTOREFILE, SETTINGS-4 |
| *Quit when finished*; *Quit*: *work that would be lost is asked about first* | **provato**: DOMANDE-5, DOMANDE-6, DOMANDE-9, SETTINGS-1, SETTINGS-2 | |
| *Reset every preference*, *Import settings*, *Initialize*, *Reset* delle risposte AI | **letto** | Tengono ciò che dicono; un file esistente non è mai sovrascritto |
| Suggerimenti brevi, frasi su LFS e pull request, finestra vera, Windows, macOS | **non coperto** | Mancava git-lfs in questa ricerca (vedi la tabella LFS); i suggerimenti non sono stati letti uno per uno |

Mancano del tutto: i suggerimenti brevi al passaggio del mouse, le frasi delle pull request.

### Le configurazioni di git, una alla volta

Cartella `configurazioni`. Cestino spento, una chiave per volta.

| Stato | Esito | Perché / difetto |
|---|---|---|
| `apply.*` | **provato**: CHECKOUT-7, STAGELINES-10 | *Stage Hunk* con `error` rifiuta e lo dice |
| `core.autocrlf`, `eol`, attributi di fine riga | **provato**: CONFIGURAZIONI-1 | Con `core.safecrlf` git rifiuta prima di toccare |
| Filtri, strumenti di merge e di diff | **provato**: CHECKOUT-5, CHECKOUT-9, STAGELINES-2 | Se lo strumento muore le modifiche sono nello stash, ed è detto |
| `commit.*`, carattere dei commenti, codifiche | **provato**: CONFIGURAZIONI-7 | |
| Firma che fallisce, nome mancante | **provato**: MERGEPULL-2 | Si ferma e lo dice; il difetto è nel *Pull* a metà |
| `diff.*` | **provato**: CONFIGURAZIONI-4, CONFIGURAZIONI-8 | Le altre chiavi non toccano stage e scarto dei blocchi |
| `fetch.*`, `remote.*` | **provato**: CONFIGURAZIONI-2, PUSH-1 | `fetch.output=porcelain` ferma ogni fetch, e lo dice |
| `push.*` | **provato**: CONFIGURAZIONI-5 | |
| `pull.*`, `merge.*`, `rerere.*`, `rebase.*`, `notes.*` | **provato**: regge | Nessuna perdita nuova |
| `revert.reference` | **provato**: CONFIGURAZIONI-6 | |
| `stash.*`, `status.*` | **provato**: FUZZFILES-3, FUZZFILES-6, WORKTREE-4 | |
| `submodule.*` | **provato**: CHECKOUT-2, SUBMODULE-3 | |
| Indice, cache, `feature.*` | **provato**: FORMATS-1 | `feature.experimental` crea repository reftable |
| `gc.*`, manutenzione | **provato**: regge | La pulizia dopo settimane vere non è coperta |
| `log.*`, colori, colonne, `format.*`, `tag.*`, `init.*`, `worktree.*` | **provato**: regge | |
| Hook che riescono e scrivono molto | **provato**: regge | |
| `http.*`, `credential.*`, `sendemail.*`, `gui.*`, `trace2.*` e simili | **non coperto** | Servono la rete, o sono comandi che CtrlGit non lancia |
| Coppie di chiavi; Windows | **non coperto** | Coppie solo dove servivano. CONFIGURAZIONI-1 su Windows è più facile da incontrare |

Mancano del tutto: le chiavi di rete, le coppie di chiavi, Windows.

### Gesti a caso nella finestra

Cartella `scimmia`. Clic e tasti a caso sull'app intera, con controllo di ciò che sparisce.

| Stato | Esito | Perché / difetto |
|---|---|---|
| Stage e unstage di file, cartelle, blocchi, righe | **provato**: STAGELINES-5, CONFLICT-4, STAGELINES-8 | Niente di nuovo |
| *Discard*, Cestino acceso e spento, con e senza operazione | **provato**: regge | La versione solo in stage non va nel Cestino: già noto |
| Stash, *Pop*, *Apply*, *Drop*, *Clear*, *Undo Stash Apply* | **provato**: STASHSAVE-3, STASHAPPLY-3, STASHAPPLY-6 | |
| Checkout di rami, tag, commit; *Create Branch* | **provato**: CHECKOUT-3, CHECKOUT-4, CHECKOUT-7, CHECKOUT-8 | |
| Commit, *Amend*, *Reword*, fixup, squash | **provato**: regge | Il commit prende esattamente ciò che è in stage (provato davvero solo nel terzo giro) |
| Merge, rebase, cherry-pick, revert, *Drop* | **provato**: solo difetti già trovati | *Undo* del *Drop* torna |
| *Continue*, *Skip*, *Abort* | **provato**: SCIMMIA-2, SCIMMIA-3, OPERATION-1, OPERATION-2, OPERATION-3 | |
| Conflitti e merge tool | **provato**: SCIMMIA-1, SCIMMIA-4 | |
| *Restore*, *Take File from Branch*, file da uno stash | **provato**: RESTOREFILE-5 | |
| Bisect | **provato**: regge | Un commit detto buono e cattivo lascia il segno, come git |
| Worktree e sparse checkout | **provato**: regge | Si perde solo ciò che la domanda nomina |
| *Undo* e *Redo* dopo ogni gesto | **provato** a campione: regge | |
| Editor, campi dei messaggi, cambio di scheda | **provato**: SETTINGS-1 | |
| Reset dal grafo | **provato** poco | Poche volte |
| Rete, impostazioni, LFS, hook, sottomoduli, strumenti esterni, *Cancel* | **non coperto** | Lasciati alle altre ricerche |
| Due schede insieme, riavvio, Windows, macOS | **non coperto** | Non era nel compito |
| Terzo giro: altre 1 160 sequenze, con commit, riavvii, due schede e remoti `file://` | **provato**: FUZZFILES-6, SCIMMIA2-2 | Nel secondo giro il gesto «scrivi il messaggio e fai il commit» non trovava la casella: i commit a caso sono coperti solo da qui |
| Terzo giro: editor con testo non salvato; un gesto in una scheda che cambia l'altro repository; *Push completed* detto a torto | **provato**: regge | |

Mancano del tutto: i gesti a caso con sottomoduli, LFS e strumenti esterni.

### Repository annidati e sottomoduli sopra cui passa un'altra versione

Cartella `cinqueb`: il controllo nuovo, che deve impedire a git di cancellare un repository quando il commit in arrivo ha un file al suo posto. Azioni: checkout, *Reset Local*, merge, *Pull*, rebase, *Drop*, cherry-pick, revert, *Pop*, *Skip*, *Abort*,
*Update Submodule*.

| Stato | Esito | Perché / difetto |
|---|---|---|
| Sottomodulo estratto, niente in stage: tutte le azioni | **provato**: regge | Rifiuta. Rebase interattivo, revert, *Pop* e *Update* hanno già prove loro |
| Commit nuovo del sottomodulo in stage: merge, *Pull* | **provato**: CINQUEB-1 | |
| Lo stesso stato: checkout, rebase, cherry-pick | **provato**: regge | Rifiuta |
| Lo stesso stato: *Drop*, *Pop*, *Skip*, *Abort* | **letto** | Il primo rilegge, il *Pop* va in conflitto |
| Sottomodulo tolto dall'indice: merge, *Pull*, rebase, *Drop*, *Skip* | **provato**: CINQUEB-1 | Checkout e cherry-pick reggono |
| Sottomodulo tolto dall'indice: *Pop* | **non coperto** | |
| Sottomodulo non estratto con file dell'utente | **provato**: CINQUEB-2 | *Update Submodule* rifiuta. *Drop*, *Skip* e *Abort* letti |
| Repository in una cartella tracciata: checkout, merge, *Pull*, rebase, cherry-pick | **provato**: CINQUEB-3 | *Drop* e *Update* letti: hanno lo stesso buco. *Pop* letto. *Skip* e *Abort* non coperti |
| Sottomodulo che compare a metà di una serie di commit | **provato**: CINQUEB-4 | Rebase e *Drop* letti: il primo va in conflitto. *Skip* e *Abort* non coperti |
| Nome non UTF-8: checkout, merge | **provato**: CINQUEB-6 | *Pull* e rebase letti: stesso buco. *Drop*, cherry-pick, *Pop*, *Skip* e *Abort* letti. *Update* non coperto |
| Repository con `.git` rotto, o a due livelli | **letto** | Basta che ci sia un `.git`, a ogni profondità |
| Worktree collegato, letture interne spente | **provato**: regge | Merge e rebase; le altre lette |
| Sottomodulo che diventa una cartella di file | **provato** con git: regge | git rifiuta. *Pull*, rebase interattivo, *Pop*, *Abort* letti |
| `submodule.recurse` acceso | **provato** con git: regge | Solo checkout e *Reset Local*; il resto è nella tabella dopo LFS |
| *Update Submodule* con strategia rebase | **provato**: CINQUEB-7 | |
| Pull request dalla riga di comando; bisect | **letto** | Il controllo parte prima; git rifiuta un indice diverso |
| Windows, macOS; pull request con una controfigura di `gh` | **non coperto** | Una prova per Windows è pronta |

Mancano del tutto: *Abort* quando il sottomodulo è stato riempito durante la fermata (visto solo con git: scrive sopra), Windows e macOS.

### Git LFS

Cartella `lfs`. git-lfs 3.8.1 vero, server finto.

| Stato | Esito | Perché / difetto |
|---|---|---|
| Server irraggiungibile: *Discard*, *Restore*, *Hard Reset* | **provato**: LFS-3 | |
| Server irraggiungibile: checkout, *Pull* | **non coperto** qui | Già in CHECKOUT-6 e MERGEPULL-2 |
| Server irraggiungibile: merge e rebase trascinati, cherry-pick | **non coperto** | Stessa causa di MERGEPULL-2 e CANCEL-1 |
| Blocchi del puntatore: stage, unstage, *Discard* | **provato**: regge | Dalla finestra un puntatore si apre in esadecimale, senza blocchi (letto). Una sola riga: non coperto |
| Versione solo in stage, poi pulizia | **provato**: regge | Tenuta |
| *Stash*, *Pop*, file da uno stash | **provato**: regge; LFS-2 | Il difetto c'è se i file non si scaricano da soli |
| Checkout con autostash e conflitto sul file LFS | **provato**: regge | Lo stash è tenuto e detto |
| *Undo* di *Hard Reset* dopo la pulizia | **provato**: BIGREPO-4 | Con il server giù ma l'oggetto qui: letto, niente da scaricare |
| Conflitto: lati, base, *Restart*, *Mark resolved* | **provato**: regge | |
| Conflitto: merge tool; strumento esterno | **provato**: LFS-8 · **letto** | Lo strumento esterno riceve i contenuti veri (letto) |
| Pulizia con operazione ferma, worktree staccato, oggetti mai caricati | **provato**: LFS-1, LFS-4 | |
| Pulizia con `fetchexclude`, commit non pubblicati, stash; insieme a un'altra azione | **provato**: regge · **letto** | Insieme a un'altra azione la finestra di tempo è stretta: non riprodotto |
| `git-lfs` mancante con filtro obbligatorio | **provato**: LFS-3, STATUSREAD-2 | Stage, stash e checkout rifiutano senza toccare niente |
| Filtro mai installato; *Fetch All LFS Objects* | **letto** | I file vanno interi in git, e la pagina LFS lo dice. Il fetch non tocca i file |
| *Track* con file già committati | **provato**: LFS-7 | |
| *Untrack* con file già committati | **non coperto** | Provato nel giro della 0.34, 15 forme |
| *Pull LFS Files* con file cambiati o cancellati | **provato**: regge | |
| Lock rifiutato; push fermato da un lock; push con un oggetto mancante | **provato**: regge · **letto** il secondo | Con un oggetto mancante niente è pubblicato |
| *Push* con un `pre-push` che non è di LFS; *Push without hooks* | **provato**: LFS-6 | Nel primo caso gli oggetti non partono, come con git: pesa in LFS-4 |
| Esportare una patch, *Save This Version As*; Windows | **provato**: LFS-9 · **non coperto** Windows | Una prova è scritta, mai compilata lì |

Mancano del tutto: un server LFS vero, git-lfs più vecchi della 3.8.1, Windows.

### Sottomoduli attraverso tutte le altre azioni, anche con `submodule.recurse`

Cartella `sottomoduli2`. Diciotto stati del sottomodulo (modificato, in stage, nuovo, ignorato, commit su nessun ramo o su un ramo, stash, file marcati, merge o rebase in corso, annidato, commit in stage nel padre).

| Stato | Esito | Perché / difetto |
|---|---|---|
| Checkout, anche con autostash; ramo senza sottomodulo; *Create Branch* | **provato**: regge; con `recurse` CHECKOUT-2, SUBMODULE-2 | |
| *Reset Local*, *Drop* dell'ultimo, *Undo*, *Redo*, bisect | **provato**: regge; con `recurse` CHECKOUT-2 | |
| Fast-forward, merge riuscito, rebase, *Drop* in mezzo, fixup | **provato**: regge | Con git 2.35.8 e `recurse` no |
| Merge o *Pull* rifiutato | **provato**: SOTTOMODULI2-5; con `recurse` SOTTOMODULI2-1 | |
| *Abort* e *Skip* di merge, cherry-pick, revert | **provato**: regge; con `recurse` SOTTOMODULI2-1 | |
| *Abort* e *Skip* di un rebase | **provato**: regge | Con git 2.35.8 e `recurse` no |
| *Pull* riuscito | **provato**: regge; con `recurse` SUBMODULE-1, SUBMODULE-2 | |
| Conflitto sul sottomodulo: lati e base; un lato lo elimina | **provato**: SUBMODULE-1, SUBMODULE-2, SOTTOMODULI2-4, SOTTOMODULI2-7 | |
| *Mark resolved*, *Restart Conflicts* | **provato**: regge | |
| Stash in ogni forma, *Pop*, *Branch from Stash* | **provato**: regge; STASHAPPLY-3 | Il commit in stage torna non in stage |
| *Discard*, *Hard Reset*, *Mixed Reset*; commit e *Undo*; sparse checkout | **provato**: regge | Dice perché lascia stare il sottomodulo |
| *Update Submodule* | **provato**: SUBMODULE-1, SUBMODULE-2, SUBMODULE-3 | Con `update=merge` o `rebase` e `recurse`: non coperto. `none` e comandi propri: letti |
| *Deinitialize* senza *Force* | **provato**: regge | Ignorati e *Assume Unchanged* sono nominati |
| Spostare il sottomodulo, *Restore* di un file accanto, worktree nuovo | **provato**: regge | |
| Ramo dove la cartella ha file normali | **provato** con git: regge; con `recurse` SOTTOMODULI2-1 | git rifiuta ovunque; il merge con `recurse` perde |
| *Add Submodule*, eliminare, spostare, non ancora committati | **provato** con git: regge | Con `recurse`: non coperto |
| `ignore=all` o `dirty`, `diff.ignoreSubmodules` | **provato**: regge; con `recurse` CHECKOUT-2 | L'ultima chiave solo letta |
| *Remove Worktree*; *Clone*, *Initialize* | **letto** | Il primo è WORKTREE-1, non rifatto. *Initialize* rifiuta una cartella con file |
| Windows, macOS; *Clone* dei sottomoduli annullato; `gh` e `glab` con `recurse` | **non coperto** | Su Windows non si aspettano differenze (dedotto) |

Mancano del tutto: `submodule.<nome>.gitdir` di git 2.52, il *Clone* con sottomoduli fermato a metà.

### Chiudere CtrlGit mentre lavora: *Quit now*, *Quit when finished*, fine sessione, crash

Cartella `chiusura`. Programma vero, finestra vera su uno schermo finto, solo Linux.

| Stato | Esito | Perché / difetto |
|---|---|---|
| Commit con un hook lento | **provato**: CHIUSURA-5 | *Quit now* e uccisione. Il messaggio è nella cronologia. La chiusura chiesta dal sistema: letta |
| *Pull* con merge | **provato**: MERGEPULL-2 | *Quit now* e chiusura chiesta dal sistema; uccisione letta |
| *Pull* con rebase | **provato**: MERGEPULL-2 | *Quit now*; il resto letto |
| Rebase | **provato**: REBASE-2 | *Quit now* e chiusura chiesta dal sistema; uccisione letta |
| Checkout con autostash | **provato**: CHIUSURA-5 | *Quit now*; il resto letto. Lo stash c'è, niente dice che il lavoro è lì |
| *Stash*; *Discard* col Cestino | **provato**: regge | *Quit now*: git finisce da solo. Il resto letto |
| *Hard Reset* | **non coperto** dalla finestra | Con git da solo finisce |
| *Clone*, *Update Submodule* | **non coperto** | Letto per il primo: CtrlGit lo ferma, e git toglie il suo |
| *Quit when finished* con l'azione fallita, o con testo scritto intanto | **provato**: DOMANDE-5, DOMANDE-6 | |
| Testo non salvato e *Quit now* | **letto** | Chiede; è già in prova altrove |
| Testo non salvato e fine sessione o crash | **letto** | Perso: non c'è una copia di recupero |
| Terminale di CtrlGit | **provato**: DOMANDE-9 | *Quit now*; il resto letto |
| Due finestre sullo stesso repository | **provato**: regge | Provato in un solo istante. La seconda chiama *All conflicts resolved* un rebase che sta girando, ma il suo *Abort* fallisce senza danni |
| Due worktree in due schede | **provato**: CHIUSURA-3 | |
| Un editor che salva durante le azioni | **non coperto** qui | È in EDITOR-1, DISCARD-4, STASHSAVE-5, RESTOREFILE-6 |
| Windows, macOS | **non coperto** | I passi sono scritti; lì git senza chi lo legge può comportarsi in altro modo (dedotto) |

Mancano del tutto: la chiusura durante *Clone*, *Update Submodule* e *Hard Reset*; Windows, dove la fine sessione è un'altra cosa.

### Testo e scelte non salvati, per ogni gesto comune

Cartella `testi`. 7.770 celle: ogni lavoro scritto e non salvato contro clic, tasti, trascinamenti, voci di menu e comandi della palette, con le impostazioni di fabbrica.

| Stato | Esito | Perché / difetto |
|---|---|---|
| Merge tool a schermo: scelte e Output | **provato**: SCIMMIA-1, CONFLICT-4 | `Esc` sullo strumento butta le scelte: è deciso. Cambio di repository, chiusura e *New Tab* chiedono |
| Merge tool lasciato per *Reflog* | **provato**: TESTI-1 | |
| Merge tool lasciato per *Compare* o *Settings* | **provato**: regge; SCIMMIA-1 | `Esc` lascia le scelte. Il difetto c'è se si torna con la scheda *Graph* |
| `Esc` in un campo accanto al merge tool | **provato**: TESTI-1 | Filtro della barra laterale e messaggio del merge |
| Messaggio di commit, titolo e descrizione | **provato**: regge; SETTINGS-1 | Cambiare scheda e tornare lo tiene; chiuderla no |
| Testo di *Amend* | **provato**: regge | Come il messaggio di commit |
| Messaggio precedente scelto, bozza messa via con la freccia | **provato**: TESTI-3 | |
| Risposta dell'AI sopra il testo scritto | **provato**: TESTI-3 | Con un servizio finto |
| Messaggio nel pannello di un'operazione ferma | **provato**: OPERATION-6, SCIMMIA-4 | Il primo anche cancellando il ramo che si sta unendo |
| Piano del rebase interattivo | **provato**: TESTI-2 | Cambio di repository e chiusura chiedono. `Esc` due volte lo butta: è scritto nella scheda |
| Editor nell'app: dal diff, dalla vista del file, da *Compare* | **provato**: regge | Il testo resta anche se la vista si chiude; cambio di repository e chiusura chiedono |
| Dialoghi *Reword*, *Create Tag*, *Stash Changes* | **provato**: regge; COMMIT-5 | Aggiornamenti e cambi sul disco non li toccano; `Esc` e *Cancel* li chiudono senza domanda |
| Campi delle impostazioni | **provato**: regge · **letto** in parte | Provata la pagina *Git & Identity*, lette le altre |
| Testo di una pull request | **letto** | Tenuto alla chiusura. Per un secondo ramo: SETTINGS-4 |
| Righe scelte in un diff | **letto** | `Esc` toglie la scelta: niente da perdere |
| Un'azione che finisce intanto: fetch, pull, push, stash, checkout, commit | **provato** | Con ogni lavoro qui sopra: nessun difetto oltre a quelli nominati |
| File o repository cambiati da un terminale | **provato**: CONFLICT-9 | Sette cambi |
| Windows, macOS | **non coperto** | Nessuna differenza attesa: è tutto stato della finestra (dedotto) |

Mancano del tutto: catene lunghe di gesti (in parte in *Gesti a caso nella finestra*), un'AI vera, un servizio di pull request vero.

### Dieci giornate di lavoro normali

Cartella `giornata`. L'app intera senza schermo, solo clic e tasti, impostazioni di fabbrica, un collega finto su un remoto su disco. In 23 sessioni nessun contenuto è andato perso senza modo di riaverlo.

| Stato | Esito | Perché / difetto |
|---|---|---|
| *Pull* con modifiche locali e conflitto, poi commit | **provato**: GIORNATA-1, MERGEPULL-3, MERGEPULL-5 | Le modifiche tornano dopo il commit; un file cambiato da fuori è fermato |
| Lo stesso, poi *Discard all and end the merge* | **provato**: regge | Le modifiche messe da parte vanno in STASHES; la barra non lo dice |
| Rebase interattivo con *Fixup* e conflitto, rebase sul lavoro del collega | **provato**: regge | Una riga del messaggio che inizia con `#` si perde: già noto |
| Dividere un commit a una fermata *Edit* | **provato**: GIORNATA-2 | Se il commit aggiunge solo file nuovi, *Continue* riesce e lo lascia fuori dal ramo: stesso effetto di DOMANDE-3 |
| Cambio di ramo con modifiche in stage e no, andata e ritorno | **provato**: regge | Lo stage è tenuto, lo stash è nominato |
| *Stash* dimenticato, poi *Pop* su un altro ramo | **provato**: STASHAPPLY-3, STASHAPPLY-6 | I rifiuti non toccano niente; con un conflitto lo stash resta |
| Stage di un blocco, commit, scarto del resto | **provato**: regge | Tutto nel Cestino; *Enter* annulla lo scarto |
| *Amend* dopo il push, push del collega in mezzo, *Integrate and Replace*, *Reword* | **provato**: regge | Il lavoro del collega resta |
| Revisione di un ramo con testo non salvato, *Take File from Branch*, ritorno | **provato**: regge | Il testo resta. *Stage* di quel file non avvisa: caso vicino a uno già noto. *Compare*: non coperto |
| *Undo* e *Redo* dopo ogni azione | **provato**: GIORNATA-4 | Rifiuta o fa ciò che dice. Dopo *Stash* o *Delete Branch* annulla un'altra cosa: già noto |
| Pulizia dei rami, rinomina e push | **provato**: regge | *-d* tiene i rami con commit propri; *-D* non eseguito qui: UIRACE-8, REFS-3 |
| Progetto nuovo fino al primo push; repository senza commit | **provato**: GIORNATA-5 | Un README che c'è già non è toccato |
| Cherry-pick, merge e *Drop* sopra modifiche locali | **provato**: GIORNATA-1 | La barra dice che le modifiche sono anche nello stash |
| Rami divergenti, *Reset Local*, *Undo*, *Pull (Rebase)* | **provato**: GIORNATA-3 | *Undo* riporta i commit tolti |
| Hook `pre-commit` e `pre-push` che rifiutano | **provato**: regge | Il messaggio è tenuto |
| *Enter* per sbaglio nelle domande incontrate | **provato**: regge | *Discard*, *File Changed on Disk*, *Push Rejected*, *Branch Has Diverged*: chiude e niente cambia |
| Finestra vera e tempi veri; altre versioni di git; Windows, macOS | **non coperto** | Le corse sono in *La finestra che agisce sulla cosa sbagliata* |

Mancano del tutto: *Compare*; bisect, patch, LFS, sottomoduli e worktree dentro una giornata normale (ognuno ha la sua sezione).

### Vuoti che si ripetono in tutta la matrice

- **macOS**: non provato da nessuna parte; al massimo letto o dedotto.
- **Windows**: mai eseguiti push, repository grandi e sparse checkout, errori della finestra, generatori casuali, LFS, sottomoduli con `recurse`, repository annidati, configurazioni, vie d'uscita, frasi delle domande e chiusura.
- **Servizi veri**: nessun server remoto vero, né ssh né HTTP; nessun `gh`, `glab` o `az` vero; nessun server LFS vero; nessun portachiavi vero; nessuna risposta vera dell'AI.
- **Processo ucciso a metà**: provato per la maggior parte delle azioni a più passi, ma non per *Stash*, *Pop*, bisect, patch via mail, LFS e *Update Submodule* mentre git scrive.
- **Dischi diversi**: niente exFAT, FAT32, condivisioni di rete, segnaposto di OneDrive; il disco pieno è provato solo per *Save* dei conflitti, editor, stash, impostazioni, esportazioni e *Untrack* di LFS.
- **Azioni contemporanee**: due finestre provate in un solo istante, due worktree in due schede in due casi. Il generatore casuale fa sempre un passo alla volta.
- **Versioni di git**: quasi tutto con la 2.56; le altre solo per i confronti dei singoli difetti e per 300 casi del generatore sui commit.

## I sospetti smentiti

Sospetti provati e caduti. «Letto» vuol dire controllato solo nel codice, senza una prova. Una sigla fra parentesi rimanda a una voce confermata di cui qui si corregge una parte.

**Checkout e autostash**
- L'autostash riprende per sbaglio uno stash dell'utente: no, il suo è cercato per codice, non per posizione.
- Un hook che stampa *would be overwritten by checkout* fa partire un secondo stash: no.
- `git stash -u` tocca un sottomodulo con `submodule.recurse` acceso: no, è il checkout che viene dopo.
- Senza rete, in un clone parziale, il checkout perde l'autostash: no. Può mancare dal disco un file pulito, che *Discard* riporta.
- `core.safecrlf=true` ferma l'autostash a metà: no, git rifiuta prima e le modifiche restano nei file.
- In un repository reftable l'autostash del checkout si ferma a metà: no, provato.
- Dopo il rifiuto per un repository annidato l'autostash resta fuori: no, il rifiuto arriva prima dello stash.
- L'autostash scrive sopra un file *Assume Unchanged*: no.
- Con LFS offline un clic su un ramo remoto dà sempre *both in the stash and in the files* (CHECKOUT-6): no, di solito esce un altro messaggio, fuorviante anche lui.
- L'avviso di git sui commit lasciati senza ramo è buttato (CHECKOUT-8, OPERATION-7): no, è nella *Git Console*, ma non è contato fra gli avvisi.
- Quel mancato conteggio è un difetto a sé: no, è parte di CHECKOUT-8. `git/exec.rs:27` cerca `warning:` minuscolo e git qui scrive *Warning:*; va cercato senza guardare le maiuscole.
- Creare un ramo con *Branch* durante un rebase fermo fa perdere commit, come il doppio clic (CHECKOUT-3): no. Anche *Abort* dopo il doppio clic rimette tutto.
- *Check Out Pull Request* fallisce appena il ramo della richiesta ha un commit solo locale (FORGEHOOKS-5): no, solo se ne ha anche il ramo `pr-7`.

**Stash**
- FORMATS-7, unica voce smentita per intero: *Stash* rovina un repository bare non tracciato. No, la finestra rifiuta prima con *Stash Can't Run* e lo nomina.
- *Stash* con un repository in stage dove `HEAD` ha un file lo cancella: no, la finestra lo rifiuta prima.
- Una lista di file vuota diventa uno stash di tutto: no, la finestra passa sempre almeno un file.
- Cambiando repository durante il controllo, la risposta vale per quello sbagliato: no, la risposta di un altro repository è scartata.
- Due stash identici nello stesso secondo ne perdono uno: no, il secondo è detto non creato e il contenuto è già tutto nel primo.
- Lo stash decide su una lista vecchia delle modifiche: no, la rilegge.
- Un file tolto con `git rm --cached`, ignorato e modificato, si perde nello stash: no, lo stash intero lo salva.
- Una cartella al posto di un file, fra i file scelti, fa perdere gli ignorati: no, git si ferma e gli ignorati restano.
- Uno stash con la sola riga di un sottomodulo dice fatto: no, dice che non ha creato lo stash.
- Il menu aperto passa a un altro stash dopo un aggiornamento: no, ogni voce è legata al codice dello stash (letto).
- Restituire uno stash già in lista lo mette due volte: no.
- *Undo Stash Apply* toglie i file creati dopo nelle cartelle dello stash: no, restano.
- Il conflitto di *Apply This File from Stash* tratta male le modifiche in stage: no, fa come `git stash apply`.
- I programmi di diff dell'utente entrano nella patch di *Apply This File from Stash*: no, sono ignorati.
- *Pop* della barra dopo uno stash nuovo perde qualcosa: no, applica quello nuovo.
- Chi butta lo stash creduto un doppione perde tutto (STASHSAVE-2): no, *Drop Stash* chiede e *Find dropped stashes* lo ritrova.
- Ciò che un programma scrive durante lo stash si perde solo con un filtro lento (STASHSAVE-5): no, succede anche senza alcun rallentamento.
- In uno sparse checkout il lavoro perso è solo un oggetto interno di git (FUZZFILES-6): no, è nello stash tolto e *Find dropped stashes* lo elenca, per ora.
- `stash.index=false` basta a correggere FUZZFILES-6: no, copre *Pop* e *Squash* ma non il checkout né *Branch from Stash*.

**Discard e Cestino**
- Un file che sembra modificato solo per la data è riscritto e perso: no, il controllo prima dello scarto rilegge lo stato vero.
- Scartare righe singole con un `.gitignore` fra loro cancella gli ignorati: no, i percorsi sono esatti (letto).
- A disco pieno il Cestino crea file da zero byte e perde le copie: no, nessuna copia persa.
- La cartella del Cestino già presente è spostata dentro sé stessa: no, è rifiutato.
- `status.showUntrackedFiles=no` fa cancellare a *Discard all* file non nominati: no, il caso è già gestito.
- `attr.tree` rovina i file con *Discard Hunk*: no, è `git apply` 2.56 che si interrompe, e i file restano com'erano.
- *Discard* di `a.txt` cancella anche il file con lo stesso nome in una sottocartella: no.
- Dopo una modifica esterna *Discard Hunk* applica il blocco di un'altra versione: no, git rifiuta la patch.
- *Discard all* chiude un merge iniziato a domanda aperta: no, il merge resta.
- *Discard all* o *Hard Reset* perdono l'autostash tenuto da git: no, finisce nella lista degli stash, salvo il caso di MERGEPULL-1.
- La protezione del `.env` manca anche con un `.gitignore` già committato (DISCARD-1): no, lì il file resta.
- Due blocchi uguali bastano a scartare quello sbagliato (STAGELINES-4): no, le righe aggiunte sopra devono spostarli di più di metà della loro distanza.
- Un file `git add -N` si perde solo per un istante sfortunato (DISCARD-5): no, il rischio dura finché la domanda resta aperta.
- Controllare i nomi prima del Cestino basta per FORMATS-2: no, un file con `�` nel nome già cancellato dal disco resta non ripristinabile.

**Stage di righe e di file**
- Un file nuovo CRLF, UTF-16 o con un filtro va in stage non convertito: no, il diff di git è già convertito.
- `diff.noprefix`, `diff.context`, `patience` o `suppressBlankEmpty` rovinano la patch dello stage: no, la patch non ne dipende.
- *Unstage Folder* e il bottone *Unstage all* portano via i conflitti: no, passano solo i file in stage.
- *Stage all* perde i file fuori dallo sparse checkout: no, non li mette in stage e lo dice; la causa che indica però è sbagliata.

**Hard Reset, Mixed Reset e Reset Local**
- *Hard Reset* senza rete cancella le modifiche e poi non trova il contenuto: no, git si ferma prima; i file sono nel Cestino, ed è detto.
- *Hard Reset* in un worktree tocca il ramo di un altro worktree: no.
- *Hard Reset* non nomina un file cambiato solo nei permessi: no, lo nomina.
- Un collegamento al posto di una cartella manda nel Cestino i file di fuori: no.
- Con l'indice diviso o in versione 4 un file *Assume Unchanged* modificato non è visto: no, è visto in tutti i casi provati.
- *Mixed Reset* durante un merge cancella il messaggio che si stava scrivendo: no.
- *Reset Local* scrive su un ramo diverso da quello nominato: no, domanda e azione usano lo stesso nome (letto).
- *Reset* soft durante un merge lo rompe: no, git rifiuta.
- Dopo un *Mixed Reset* *Undo* rifiuta sempre (RESET-2): no. Sul commit estratto dice *Undid the reset*, ma lo stage non torna.
- *Hard Reset* tace ogni modifica di un file con nome non UTF-8 (RESET-1): no, se è in stage la nomina.
- *Reset Local* rifiutato dice *Nothing was dropped* (FUZZFILES-5): no, lo dice solo *Drop*; *Reset Local* cancella il file e tace.
- Git rifiuta da solo il rebase di RESET-5, come dice un commento in `ops/set_aside.rs`: no, git parte e cancella.

**Merge, pull e fetch**
- Il pull a passi, usato con i sottomoduli, si comporta diversamente da `git pull`: no, uguale in altre 15 configurazioni.
- Il fetch automatico cambia ciò che il pull sta per unire: no, non tocca `FETCH_HEAD`.
- Pull con autostash e un file non tracciato di mezzo, con git 2.39-2.43, perde le modifiche: no, tornano.
- *Fast-forward* di un ramo aperto in un altro worktree lo sposta sotto i piedi: no, git rifiuta (letto).
- `git fetch .` con `fetch.prune` acceso cancella il ramo mosso: no, provato.
- Le modifiche sparite con un pull interrotto sono irrecuperabili (MERGEPULL-2, FORGEHOOKS-2, CHIUSURA-1): no, *Find dropped stashes* le trova, ma non è detto.
- Ogni pull che si ferma su un conflitto dice *Pull failed* (MERGEPULL-6): no, solo se fa un merge ed è lui a scaricare i commit.
- Un pull con autostash fermo su un conflitto, che non nomina le modifiche messe da parte, è un difetto a sé: no, è MERGEPULL-6. Lì va aggiunto che tace anche con i commit già scaricati e con *Pull (Rebase)*.
- Con un file CRLF non normalizzato le modifiche si riprendono solo una per volta (CONFIGURAZIONI-1): no, *Stage* di quel file e poi *Pop* le riporta tutte.
- `--no-overwrite-ignore` basta a proteggere i file ignorati nel merge (MERGEPULL-4): no, vale solo per il fast-forward.
- In un repository reftable solo CtrlGit unisce il tag al posto del ramo con lo stesso nome (FORMATS-1): no, `git merge` fa lo stesso.

**Conflitti e merge tool**
- *Restart Conflicts* rimette in conflitto il passo prima di un rebase: no, git ha già svuotato quei dati.
- *Restart Conflicts* butta la risoluzione: no, va nel Cestino, come è detto.
- L'Output troncato di un file enorme può essere salvato: no, in quel caso l'Output non si apre.
- Un file UTF-16 o Latin-1 esce rovinato dai pulsanti dei lati di un conflitto: no, i byte sono giusti.
- Scegliere un lato quando la cartella del file è diventata un collegamento scrive altrove: no, è rifiutato.
- Lo strumento esterno aperto su un altro file, o che non parte, fa perdere le scelte: no, restano.
- Lo strumento esterno scrive in una cartella che CtrlGit cancella uscendo: no, scrive nel file del repository (letto).
- *Mark all resolved* e poi *Keep resolving* basta a perdere la risoluzione (CONFLICT-1): no, serve riaprire o ricaricare il file.
- Un file binario segnato *Resolved* a torto si riprende con *Restart Conflicts* (CONFLICT-5): no, è spento; resta solo *Abort Merge*.
- Anche la palette (*View: Show the Graph*) nasconde il merge tool (SCIMMIA-1): no, solo la scheda *Graph* e la voce di menu.
- *Delete* di un solo ramo nasconde il merge tool (SCIMMIA-1): no, esce prima da quel codice.

**Rebase, Drop, Reword, Continue, Skip e Abort**
- Il messaggio di uno squash saltato con *Skip* resta pieno dei commenti di git: no, è pulito.
- Un piano di rebase vecchio toglie un commit fatto intanto dal terminale: no, è rifiutato.
- Un disco pieno a metà *Reword* lascia il ramo su dati mancanti: no.
- *Reword* di un commit vecchio tocca lo stage: no.
- Il *Drop* di un commit lascia indietro un altro ramo e ne perde i commit: no, il ramo tiene i suoi commit.
- Un hook `post-rewrite` che fallisce fa dire fallito il rebase: no.
- *Continue* perde una modifica lasciata fuori dallo stage: no, resta nel file.
- *Continue* dopo aver scartato tutto salta in silenzio un revert di due commit: no, fallisce e lo dice.
- *Skip* dopo un revert già finito cancella lo stage: no, git rifiuta se `HEAD` si è mosso.
- *Abort* nella cartella principale tocca l'operazione di un worktree collegato: no.
- *Abort Rebase* rifiutato per un lock perde le modifiche messe da parte: no, il secondo tentativo le rimette.
- Un merge fatto a una fermata *Edit* si perde con *Continue Rebase*: no, git rifiuta.
- I file messi da parte restano dimenticati se CtrlGit è ucciso: no, tornano alla riapertura.
- La cartella messa da parte non è protetta durante un bisect: no, la protezione c'è (letto).
- Le modifiche tolte da un rebase mai partito sono perse (CANCEL-1): no, *Find Lost Commits and Dropped Stashes* le ritrova, ma non è detto.
- Per perdere il commit interrotto serve anche *Discard all* (CANCEL-2, REBASE-2): no, se il commit aggiunge solo file basta *Continue Rebase*.
- Dopo quel *Cancel*, *Abort Rebase* rimette sempre tutto (REBASE-2): no, se il commit aggiunge file all'inizio è rifiutato: prima vanno scartati quei file.
- Quel rifiuto di *Abort Rebase* è un difetto a sé (CANCEL-5 nelle prove): no, è parte di REBASE-2. La sua correzione deve anche togliere i file nuovi uguali a quelli del commit fermo.
- Fermare git all'uscita basta a correggere CHIUSURA-2: no, serve guardare lo stato lasciato sul disco anche alla riapertura.
- `ORIG_HEAD` ritrova il commit sparito dopo *Discard all* e *Continue Rebase* (DOMANDE-3): no, a quel punto non lo nomina più.
- Lo spostamento dei rami di riserva non è scritto da nessuna parte (REBASE-6): no, lo dice la guida, e la barra nomina il ramo spostato.
- Il messaggio scritto a un *Reword* fermo su un conflitto non ha copie (REBASE-8, ALTRUI-5): no, è nel reflog, ma non è detto.
- *Skipped commit* è falso anche se il file non tracciato c'era già prima del rebase (SCIMMIA-3): no, lì CtrlGit lo mette da parte e lo *Skip* riesce.

**Cherry-pick, patch e bisect**
- Il cherry-pick di più commit con uno vuoto salta gli altri: no.
- *Start* applica i commit a un ramo cambiato intanto: no, rifiuta se il ramo mostrato è un altro.
- *Abort* di una patch ferma butta modifiche che non c'entrano: no.
- Una patch con *3-Way* scrive sopra un file non tracciato: no, git rifiuta.
- Un bisect che non riesce a partire resta a metà: no, git pulisce.
- Avviare due volte il bisect fa perdere il ramo di partenza: no.
- Ogni bisect cancella il `.env` ignorato (PICKAPPLY-1): no, solo se prova davvero un commit che traccia quel file.
- *Abort* di un cherry-pick con un bisect avviato in mezzo perde i commit (PICKAPPLY-6): no, il ramo torna intero.
- Il cherry-pick di due commit cancella sempre il clone nella cartella (CINQUEB-4): no, solo se il ramo ha già un commit suo.
- Solo il revert di più commit resta in corso dopo il rifiuto (USCITE-1): no, succede anche al cherry-pick; la correzione è una sola.

**Undo e Redo**
- *Undo* premuto due volte annulla due cose: no, il secondo rifiuta e indica *Redo*.
- *Undo* durante un'operazione in corso la rovina: no, rifiuta senza toccare niente. L'eccezione è reftable (UNDO-8).
- Correggere la lettura dei riferimenti reftable basta per UNDO-8: no, lì CtrlGit guarda dei file.
- *Undo* dopo *Abort* riporta indietro modifiche fatte dopo: no, le tiene.
- *Undo* di un *Reset Local* fatto da un altro ramo torna al checkout invece che al commit: no, riporta il commit.
- *Undo* di un *Hard Reset* butta i commit fatti in un sottomodulo: no, con o senza `submodule.recurse`.
- Con le voci vecchie del reflog scadute *Undo* salta un *Hard Reset* o un rebase: no, rifiuta. Il caso vero è l'amend (UNDO-7).
- Il difetto di UNDO-7 c'è con ogni git: no, con la 2.56 e i valori di partenza *Undo* rifiuta.
- *Undo* scrive sopra un file *Assume Unchanged*: no, git lo confronta prima (letto).
- *Undid the last commit* perde il messaggio: no, *Redo* lo riporta.
- *Undo* di un checkout verso un ramo cancellato rovina sempre i file (UNDO-1): no, se esiste ancora il ramo su `origin` git rifiuta.
- Un ramo appoggiato sopra, rimasto indietro se CtrlGit è ucciso durante l'*Undo* di un *Drop*, è un difetto a sé: no, è CHIUSURA-5: gli ultimi passi di CtrlGit non si fanno e niente lo dice.

**Commit e messaggi**
- L'AI o un messaggio precedente fanno perdere la bozza: no, `Ctrl+Z` nel campo la riporta, ma non è detto, tranne ciò che si scrive senza pause mentre l'AI risponde (TESTI-3).
- La risposta lenta di *Amend* scrive sopra ciò che si è battuto intanto: no, il campo è ricontrollato (letto).
- *Amend* di un merge perde un genitore o le note: no.
- *Commit without hooks* perde il messaggio se fallisce: no.
- *New Tab* o aprire un repository annidato perde la bozza: no, la bozza di ogni repository lasciato è tenuta (letto).
- Chiudere la scheda perde il messaggio di un'operazione in corso: no, è tenuto.
- *Retry without hooks* committa su un altro ramo: no, un controllo lo ferma.
- *Continue* con `commit.cleanup=whitespace` committa il testo modello di git: no, la finestra passa sempre il messaggio del pannello.
- Dopo un cambio di scheda la bozza messa via con la freccia non torna neanche con `Ctrl+Z` (COMMIT-15): no, torna se si era fermi da un secondo.
- Il testo di un *Reword* rifiutato è perso per sempre (COMMIT-5): no, riaprendo il dialogo `Ctrl+Z` lo riporta, ma non è detto.
- Spegnere la voce della palette basta a correggere ALTRUI-7: no, lo stesso controllo serve anche al commit con *Amend* già spuntato.
- Il messaggio di un merge rifiutato è senza recupero (ALTRUI-4): no, un clic nel campo e `Ctrl+Z` lo riportano, se ci si era fermati un secondo.
- Per COMMIT-4 e ALTRUI-6 il messaggio non ha recupero: no, `Ctrl+Z` in ogni campo lo riporta quasi sempre.
- Commit e push cliccati in fila partono spesso al contrario (UIRACE-9): no, serve qualcosa già in stage; se no il bottone aspetta.

**Rami, tag, push e remoti**
- Il fetch in sottofondo, o quello di un hook, inganna *Force Push with Lease*: no, CtrlGit rifiuta.
- *Remove Remote* cancella rami locali se il remoto scrive direttamente in quelli: no.
- *Restore* di un tag sovrascrive quello locale: no.
- La frase della guida smentita da CONFIGURAZIONI-2 è alla riga 568: no, alla riga 565, più *Never-Automatic Force Push* nel README.
- Un lock su un ramo fa perdere la configurazione degli altri rami cancellati: no, resta tutta.
- Rinominare un ramo in reftable, con un nome che è anche una cartella, perde il reflog: no.
- *Integrate and Replace* cancella dal remoto il commit di un collega saltato: no, la finestra lo nomina.
- Il testo di un tag rifiutato o tagliato è sparito ovunque (REFS-1, REFS-2): no, è nel comando della *Git Console* fino alla chiusura, ma non è detto.
- *Clean Up Branches* dice sempre il falso sui commit rimasti solo nel reflog (UIRACE-8): no, solo per un ramo usato in un worktree poi tolto.

**Worktree e clone**
- *Remove Worktree* può togliere un altro worktree dal nome simile: no, la finestra passa il percorso completo.
- *Remove Worktree and Delete* conta il ramo locale come copia di quello remoto: no, esclude tutti e due.
- Con un ramo che segue un ramo locale la rimozione manda qualcosa al remoto: no, non invia niente (letto).
- Annullare un clone cancella il contenuto di una cartella raggiunta da un collegamento: no, toglie solo il collegamento (letto).
- Un clone riuscito ma con un hook che fallisce è cancellato: no.
- Creare un repository con *Init* committa file non chiesti: no, solo quelli scritti da CtrlGit.
- Git rifiuta sempre di togliere un worktree con sottomoduli senza `--force` (WORKTREE-1): no, se non sono mai stati scaricati lo toglie.
- Togliere un worktree con un rebase fermo perde tutto il ramo (WORKTREE-2): no, il ramo resta; si perde solo ciò che era stato rifatto.
- *Remove Worktree* cancella un file non tracciato con la sola cache di git (BIGREPO-3): no, su Linux serve anche `core.trustctime=false`.

**Sottomoduli e repository annidati**
- *Delete Submodule* perde i commit del sottomodulo: no, il clone va intero nel Cestino.
- *Deinitialize* e *Delete Submodule* perdono la storia di un sottomodulo annidato: no, resta in `.git/modules`.
- Un sottomodulo annidato con la sua cartella `.git` dentro perde la storia quando un ramo lo elimina: no, git la sposta prima in `.git/modules`.
- *Discard Submodule Changes* cancella un file nascosto da `ignore=all` senza nominarlo: no, lo nomina.
- Un ramo che sostituisce il sottomodulo con file normali scrive sopra il lavoro: no, git rifiuta.
- *Restore* di un file dove ora c'è un sottomodulo con lavoro dentro lo cancella: no, è rifiutato.
- Un pull con autostash e `submodule.recurse` acceso cancella il lavoro nel sottomodulo: no. I casi veri sono CHECKOUT-2 e SOTTOMODULI2-1.
- `git reset --keep`, usato da *Reset Local*, rifiuta sempre se il sottomodulo è sporco: no, con `submodule.recurse` può perdere il lavoro (CHECKOUT-2).
- *Delete* fuori dalle cartelle dello sparse checkout si ferma a metà: no, git ci riesce.
- *Edit* con `.gitmodules` cancellato dal disco riscrive un file monco: no, il dialogo si chiude (letto).
- Il rifiuto per un repository annidato lascia il lavoro a metà: no, il controllo viene prima; il pull dice che ha fatto il fetch.
- Una modifica nascosta in un sottomodulo resta nascosta per sempre (STATUSREAD-1): no, riappare quando git riscrive l'indice del sottomodulo.
- Dopo *Update Submodule* i commit senza ramo si ritrovano solo nel reflog (SUBMODULE-1): no, anche *Undo* nel sottomodulo, subito dopo.
- Il pull di SOTTOMODULI2-1 passa da `ops/remote.rs:843`: no, con un sottomodulo scaricato passa da `ops/pull_steps.rs:162`.

**Restore di file e versioni**
- *Restore* di un file al cui posto c'è un collegamento verso fuori tocca il file di fuori: no, va via solo il collegamento.
- *Repair Git's File Status* dice fatto anche con il repository bloccato, o toglie segni e stage: no, dà errore e tutto resta.
- *Restore Version Before This Commit* di una rinomina perde un file: no, la voce non c'è (letto).
- *Restore Files* su una cartella sparita non dice che cosa tocca: no, la domanda la nomina.
- *Restore Folder* di Compare non nomina i file con un segno di git (RESTOREFILE-3): no, li nomina; tace solo quelli in una cartella al posto di un file.

**Sparse checkout e Git LFS**
- Lo sparse checkout in un worktree cambia gli altri: no.
- Spegnere lo sparse checkout sovrascrive un file non tracciato: no.
- Un file scritto fuori dalle cartelle scelte sopravvive sempre all'autostash: no, si perde se c'è altro in stage (FUZZFILES-6).
- *Prune Local LFS Objects* cancella ciò che è solo in stage o negli stash: no, provato con git-lfs 3.8.1. Con versioni prima della 3.5.0 non è provato.
- Con `lfs.fetchexclude` la pulizia LFS toglie i commit non pubblicati: no, toglie gli altri, che si riscaricano.
- La pulizia LFS rompe i commit già riapplicati di un rebase nella stessa cartella: no.
- *Pull LFS Files* scrive sopra un file modificato: no.
- Nello stato di LFS-7 un rebase senza autostash perde le modifiche: no, è rifiutato e tutto resta.
- Mettere in stage un blocco di un file LFS registra un contenuto che non c'è: no, è già stato salvato.
- Con lo scaricamento LFS spento il lavoro è perso (LFS-2): no, il commit pubblica il contenuto vero. Si perde solo con una pulizia prima del commit.
- `--verify-remote` e `--verify-unreachable` bastano a correggere la pulizia LFS (LFS-1, BIGREPO-4): no, con un remoto su disco il contenuto è cancellato lo stesso.

**Editor e file di configurazione**
- L'editor cambia i ritorni a capo antichi o un secondo segno iniziale (BOM): no, 20.000 testi di prova tornano uguali.
- Il salvataggio stacca un collegamento fisico o toglie il permesso di esecuzione: no, scrive sul posto.
- Una modifica esterna fatta fra lettura e controllo sfugge al salvataggio: no, confronta il contenuto e non la data.
- `known_hosts`, se è un collegamento, è sostituito da un file: no, CtrlGit scrive nel file vero.
- *Add to .gitignore* rovina un file non UTF-8: no, rifiuta prima di scrivere.
- *Add to .gitignore* non aggiunge mai un file riammesso con `!` (RESTOREFILE-13): no, scegliendo la voce del singolo file funziona.
- Dopo un salvataggio a disco pieno il testo è perso (EDITOR-3): no, *Overwrite* lo riscrive intero finché l'editor è aperto. *Reload from Disk* lo butta.
- Basta *Enter* dopo una riga di codice per cambiare i fine riga di altre (EDITOR-4): no, serve una riga vuota uguale a un'altra più in basso.

**Chiusura, due finestre e lock**
- Il messaggio di un commit rifiutato è perso con *Quit when finished* (DOMANDE-5): no, alla riapertura è fra i messaggi precedenti.
- *Commit and Push* con *Quit when finished* chiude prima del push: no, il push parte subito dopo il commit (letto).
- *Abort* da una seconda finestra rovina un rebase che sta girando: no, è rifiutato e il rebase finisce giusto. Provato in un solo istante.
- *Remove Git Lock File* può togliere il lock di un ramo o di un altro worktree: no.
- `Ctrl+Q` non chiude con un dialogo aperto o mentre si scrive (SETTINGS-2): no, chiude, e i testi si perdono anche così.
- La fine della sessione durante un pull fa sparire le modifiche (CHIUSURA-1): non provato. Se il sistema ferma anche git, è innocuo.

**Lettura dello stato**
- *Hard Reset*, *Discard all changes* e *Stash* tacciono la modifica nascosta dallo sparse index: no, la leggono con git e la nominano.
- CtrlGit avviato da un alias di git nasconde un file modificato: no, mostra al massimo un file ignorato in più.
- Un nome con virgolette o un a capo fa leggere il file sbagliato: no, quei nomi sono esclusi o trattati come diversi.
- Uno stato illeggibile durante un merge porta a un commit sbagliato (STATUSREAD-2): no, il commit fallisce e niente si muove.
- Un ramo con riferimento vuoto fa nascere una storia nuova al primo commit (ALTRUI-14): no, git rifiuta.

**Solo Windows, provati lì**
- Il disco che ignora le maiuscole allarga UNDO-1 e CHECKOUT-1 a `Docs` per la cartella `docs`: no, git rifiuta e il file resta.
- *Discard Hunk* di un file aperto in un altro programma lo rovina: no, git rifiuta e il file resta, o riesce se il programma lo permette.
- *Pop* scrive sopra un file non tracciato che differisce solo per le maiuscole: no, git rifiuta e tiene lo stash.
- *Abort* e *Skip* con un file aperto altrove dicono riuscito a torto: no, falliscono e lo dicono; a file chiuso riescono. Il caso a parte è OPERATION-W1.
- *Remove Git Lock File* toglie il lock di un git ancora al lavoro: no, Windows lo impedisce e git finisce bene.
- *File in Use* fa perdere le modifiche (CHECKOUT-6, CANCEL-1, MERGEPULL-2): no con *Retry* a file chiuso; il difetto è di *Skip*.
- *Cancel* di un pull toglie sempre il lock di un commit nel terminale (WINDOWS-5): no, solo con `commit -a` o `commit <file>`.

## Come è stata fatta

- **Il noto prima di tutto**: circa 250 voci raccolte da roadmap, revisioni, rapporti e specifica, date a ogni agente. Fuori ciò che correggeva il passo 5b.
- **Primo giro**: 29 famiglie, un agente per famiglia di operazioni; due di loro generavano casi a caso invece di leggere (circa 7 400 stati della cartella e 2 700 sequenze di commit e rami). Poi un secondo agente per famiglia, che
  provava a smentire. Più 15 casi letti da un'altra sessione ([`DIFETTI_DI_ALTRI_CLIENT_2026-12.md`](DIFETTI_DI_ALTRI_CLIENT_2026-12.md)): tutti confermati.
- **Secondo giro**: otto ricerche di traverso: le uscite dopo un errore, le frasi delle domande, le chiavi di configurazione di git, i clic a caso, la protezione nuova dei repository annidati, git-lfs vero, i sottomoduli con lavoro dentro, la chiusura
  vera della finestra. Un grave nuovo, SCIMMIA-1.
- **Terzo giro**, piccolo: ogni testo o scelta non salvata per ogni gesto comune (7 770 combinazioni), dieci giornate di lavoro normali, altre 1 160 sequenze di clic a caso. Nessun grave nuovo: qui la caccia si è fermata.
- **Windows**: un giro solo, 25 file di prove, letto e contro-verificato; una quindicina di difetti si vede solo lì, nessuno grave.
- **Le prove**: repository usa e getta, remoti `file://`, impostazioni finte, nessuna rete; il resto del disco era in sola lettura. Git 2.56, con confronti dalla 2.35.8 alla 2.56.1.
