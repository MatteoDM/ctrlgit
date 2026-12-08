# Piano della 0.31

Stato: in corso (approvato da Matteo l'08/12/2026, da `main` a `ff3a5ee5`, la v0.30.1).

La 0.31 è il secondo passo del percorso verso la 1.0 in
[`PROPOSTA_CRITERI_1_0.md`](PROPOSTA_CRITERI_1_0.md). Copre:
- il criterio 2, il guard e le versioni di git;
- il criterio 3, le prestazioni: il *Performance Report* e la misura di base sui nodi;
- dal criterio 1, i minori della 0.30.1 che possono perdere un file.

**Come si lavora:**
- una fase alla volta, ognuna in una sessione sua, in un worktree tagliato da `main` dopo il merge della
  fase prima;
- ogni fase ha una contro-revisione indipendente e la suite Linux e Windows (skill `verify`,
  `windows-node`);
- niente si lascia fuori in silenzio: ciò che una fase non fa va chiesto a Matteo o scritto in
  `docs/ROADMAP.md` nello stesso commit;
- il commit si fa sul sì di Matteo; la regia fa il merge `--no-ff`, verifica e chiede il push.

## Fasi

| Fase | Che cosa | Taglia | Stato |
| :--- | :--- | :--- | :--- |
| 1 | Il guard e le versioni di git (criterio 2) | M | fatta: script delle due git (2.45.4 e 2.56.1, tutti i test di `ctrlgit-core` passano), minimo provato 2.45, riga delle estensioni sconosciute nelle conferme, avviso rivisto |
| 2 | Il *Performance Report* | L | fatta: *Help → Performance Report* e la palette; apertura, stato con i due lettori, frame dello scorrimento, blocco della finestra su diff, stage, discard e refresh dopo, con le soglie; antivirus su Windows; non cambia il repository (sette test e2e, e la prova in release sul repository di 100 001 file del nodo Linux: ogni file identico, `.git` compreso); `bench_repos.py files` per i 100 000 file |
| 3 | La misura di base sul nodo Linux e sul nodo Windows (criterio 3) | M | da fare |
| 4 | I minori della 0.30.1 che possono perdere un file (criterio 1) | M | da fare |
| 5 | La revisione mirata `v0.30.1..main`, poi `/release` lanciata da Matteo | M | da fare |

### Fase 1: il guard e le versioni di git

È la voce di *Alta priorità* "Dipendenza dalla versione di git del guard".

L'avviso all'avvio sotto Git 2.35 c'è già: `RECOMMENDED_GIT` in `crates/ctrlgit-core/src/ops/tools.rs`,
mostrato da `crates/ctrlgit-ui/src/app/git_check.rs`. Restano:
- i test del guard e della semantica girano con 2.35.8 e 2.56.0 (sul nodo Linux in
  `~/.cache/ctrlgit-gits/<versione>/bin`), con uno script;
- `docs/DEVELOPMENT.md` dice come si lanciano e che cosa si fa quando esce una git nuova;
- un'estensione `extensions.*` che CtrlGit non conosce aggiunge una riga alla conferma (l'elenco di ciò
  che va perso potrebbe essere incompleto), senza rifiutare; le estensioni note vanno come oggi;
- il testo dell'avviso sotto la 2.35 si ricontrolla: dice anche che le previsioni del guard sono provate
  dalla 2.35 in su?

**Niente blocchi legati alla versione di git** (Matteo, 06/12/2026).

**Fatto quando:**
- sono veri i tre punti della voce di roadmap;
- il rapporto ha il numero dei test passati con ciascuna delle due git;
- la voce esce dalla roadmap ed entra nel `CHANGELOG.md`, con la guida per l'utente se cambia qualcosa che
  si vede.

### Fase 2: il *Performance Report*

È la voce di *Alta priorità* "*Performance Report*: misurare CtrlGit sul PC di lavoro", e il suo *Fatto
quando* è quello della fase.

Il comando sta nella palette e nel menu *Help*. Misura sul repository aperto:
- l'apertura fino al grafo disegnato;
- la rilettura dello stato in processo e con `git status`;
- i frame più lenti dello scorrimento del grafo e delle liste;
- il blocco della finestra su stage, discard di un file e apertura di un diff.

Poi aggiunge i file tracciati, la versione di git, il sistema e l'antivirus attivo, e copia il rapporto
negli appunti.

Il punto delicato è misurare stage e discard senza toccare il lavoro dell'utente. La proposta della regia
è cronometrare solo ciò che gira sul thread della finestra fino alla coda dei lavori, senza lanciare
l'azione: la soglia del criterio 3 parla proprio del blocco della finestra. La sessione lo prova con la
contro-revisione, e chiede a Matteo se serve un'altra strada.

### Fase 3: la misura di base sui nodi

Viene dopo la fase 2, così i numeri dei nodi vengono dallo stesso report che Matteo lancia al lavoro, e
si possono confrontare.

Si misura su un repository di 100 000 file tracciati (`scripts/bench_repos.py`):
- con il report;
- con i `bench_` di `ctrlgit-ui`, in release;
- sul nodo Linux e sul nodo Windows, dove Defender resta spento.

Nella stessa sessione si misurano anche i quattro punti del criterio 3:
- il costo del guard dell'Hard Reset;
- l'*Interactive Rebase* con più di 790 commit già nel ramo di destinazione, su Windows;
- l'`index.lock` lasciato da un `git diff` fermato con *Cancel*;
- il difftool con molti file.

**Fatto quando:**
- `MISURA_BASE_0.31.md` ha la tabella delle soglie del criterio 3 per i due nodi, ognuna con "passa" o
  "non passa";
- il rebase oltre i 790 commit è riprodotto o escluso con una storia realistica;
- ciò che supera una soglia è in roadmap.

### Fase 4: i minori della 0.30.1 che possono perdere un file

Dalla voce di roadmap *L'autostash della configurazione e I3: ciò che la revisione della 0.30.1 ha
lasciato*, e da quella di I2:
- il minore 3: la configurazione inclusa e `includeIf "onbranch:"`;
- il minore 4: il checkout di un ramo remoto deciso dai rami letti dalla finestra;
- il minore 12: le `mergeOptions` lette più semplici di git;
- dalla voce di I2: il checkout ripreso dopo uno interrotto, che fa il fast-forward senza la domanda;
- nella stessa fase, perché toccano gli stessi file:
  - i testi dei minori 16 e 17;
  - la domanda del pull che non nomina l'impostazione;
  - la riga del minore 18 nella skill `write-tests`.

Gli altri minori (5–11, 13–15, 19) restano in roadmap: non perdono contenuto, o sono rari.

**Fatto quando:** ogni punto rispetta il *Fatto quando* della sua voce di roadmap ed esce dalla roadmap.

### Fase 5: la revisione mirata e la release

La revisione mirata di `v0.30.1..main` si fa come le altre:
- lettori in parallelo su una build seme;
- percorsi nella finestra vera;
- le due suite;
- la contro-revisione dei bloccanti.

Si correggono i bloccanti e gli importanti che toccano la release, poi Matteo lancia `/release`.

## Dopo la 0.31

Matteo lancia il *Performance Report* sul PC di lavoro e incolla il testo in una sessione. Con quei numeri
si sceglie il lettore dello stato sui repository grandi: è la voce di *Alta priorità* "Lettura in-process
dello stato due volte più lenta di `git status` su Windows". La scelta diventa una 0.31.x o la 0.32.

## Decisioni prese

- 08/12/2026, Matteo: piano approvato in quest'ordine.
- 08/12/2026, Matteo (fase 1): la git più nuova provata è l'ultima uscita, **2.56.1** (non la 2.56.0).
- 08/12/2026, Matteo (fase 1): il **minimo provato è Git 2.45**, la prima versione con cui passano
  tutti i test di `ctrlgit-core` (2.35.8: 81 falliti; 2.39.5: 44; 2.42.4: 35; 2.43.7 e 2.44.4: 4). Resta un
  avviso, mai un blocco. Le cause sotto la 2.45 sono la voce di *Media priorità* "Le git più vecchie
  della 2.45", ognuna con il suo *Fatto quando* e le LTS che tocca (Debian 12: 2.39; Ubuntu 24.04:
  2.43); se diventa una fase della 0.31 o della candidata lo decide la regia con Matteo.
- 08/12/2026, fase 1: i test "del guard e della semantica" sono **tutti i test di `ctrlgit-core`**
  (unità e integrazione) più i 100 casi del generatore: il guard e le regole della skill
  `git-semantics` stanno lì, e un elenco di file mancherebbe il test successivo. I test della UI
  controllano le finestre, che leggono ciò che dice il core.
- 08/12/2026, fase 1: la riga delle estensioni compare solo con `core.repositoryFormatVersion` ≥ 1
  (provato con git vero: con la 0 git ignora un'estensione che non conosce), nelle conferme che
  elencano ciò che va perso; a domanda spenta non si dice nulla; il rebase che mette da parte i file
  non ha una domanda e non cambia. Le estensioni note sono le dieci della 2.56.1.
- 08/12/2026, Matteo (dopo la fase 1): i punti della voce "Le git più vecchie della 2.45" che toccano
  Debian 12 (2.39) e Ubuntu 24.04 (2.43) sono la **prima fase della candidata alla 1.0**, non della
  0.31: la 0.31 resta sulle misure, così il *Performance Report* arriva presto al lavoro. Stima della
  regia: una fase M (il punto 1 è una correzione sola per circa 36 dei 44 test falliti con la 2.39).
- 08/12/2026, fase 2 (*Performance Report*): **stage e discard si cronometrano sul thread della
  finestra dal clic alla coda dei lavori, senza lanciarli** (la proposta della regia). Il discard
  passa dalla sua domanda vera: si apre, il guard legge su un thread (il suo tempo è nel testo, non
  nella soglia: la finestra non si ferma), si risponde *Discard* e ci si ferma alla coda
  (`CtrlGitApp::measure_only`, controllato in `queue_local_job_in`). In più, perché il costo vero
  di uno stage è anche nella lettura che il lavoro fa partire, il report misura **il refresh con
  cui finisce un'azione**, lanciato da solo (legge e basta): il tempo fino a quando è disegnato e il
  frame più lungo. Non serve chiedere a Matteo un'altra strada: la soglia è sul blocco della
  finestra, e il lavoro git di stage e discard gira sul worker in ogni caso.
- 08/12/2026, fase 2: **un frame** si misura come il tempo che eframe dà del frame
  (`frame.info().cpu_usage`: il codice, la tassellazione e il disegno, senza l'attesa dello
  schermo), o il tempo del codice della finestra se è più lungo; lo spazio più lungo fra due frame
  (attesa dello schermo compresa) è nel testo come informazione. **L'apertura** è la lettura
  completa che fa un'apertura, dopo aver rilasciato le maniglie gix e le cache del repository
  (`inproc::forget_repository`), fino al primo frame disegnato: tre volte, la mediana. **Lo stato**:
  `inproc::status_porcelain` contro `git status` (`working_status_with_git`), nove letture a
  turno dopo una di riscaldamento, mediane e massimi. Il testo non nomina file né repository.
- 08/12/2026, fase 2: il report sospende il refresh periodico e quello del watcher mentre misura
  (le letture cronometrate non si sovrappongono), e alla fine ne fa uno. Ciò che non misura è la
  voce di *Bassa priorità* "Ciò che il *Performance Report* non misura".
- 08/12/2026, fase 2, dalla contro-revisione: **un passo che aspetta più di un minuto è lasciato
  fuori** (una nota nel testo) e il report va avanti, sempre in avanti, fino alla fine: una domanda
  di discard aperta dal report si chiude senza risposta, mai lasciata a un clic. I tempi
  "fino a quando è disegnato" (apertura, diff, refresh dopo) si prendono alla fine del frame che
  applica il risultato, non di quello prima. **`git status` gira come lo fa girare CtrlGit**
  (`core.fsmonitor=false`, senza lock opzionali), e il testo lo dice: con un fsmonitor acceso, il
  `git status` del terminale può essere più veloce. Il testo non nomina percorsi: un valore che
  non è un booleano (un hook di fsmonitor) è detto *set*, e negli errori il repository e la home
  diventano `<repository>` e `~`.
- 08/12/2026, fase 2, **scelta di Matteo**: stage e discard fermati alla coda bastano per la soglia
  (il blocco della finestra), ma non dicono quanto aspetta l'utente: il lavoro di git sul worker
  (lettura e riscrittura dell'indice, sotto l'antivirus) e il refresh dopo una modifica vera.
  Matteo ha scelto di chiudere la fase così; la misura del lavoro vero, con la strada proposta (il
  vero `git add` su una copia dell'indice fuori dal repository), è nella voce di *Bassa priorità*
  "Ciò che il *Performance Report* non misura".
