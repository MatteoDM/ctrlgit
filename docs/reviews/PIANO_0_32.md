# Piano della 0.32

Stato: concluso il 13/12/2026 con la v0.32.0 (approvato da Matteo il 12/12/2026, da `main` a `141d499d`, il merge della v0.31.0).

La 0.32 è il terzo passo del percorso verso la 1.0 in
[`PROPOSTA_CRITERI_1_0.md`](PROPOSTA_CRITERI_1_0.md). Copre:
- il criterio 3: la rilettura dello stato su Windows, l'ultima voce di *Alta priorità*;
- tre richieste di Matteo del 12/12/2026 sull'interfaccia: il *Performance Report* leggibile, il verso del
  trascinamento dei rami, lo stato aperto/chiuso degli alberi;
- la passata profonda sulla specifica in `docs/spec/` (skill `project-spec`), con le due roadmap ridotte a
  una sola lista di decisioni;
- la prima fase della candidata alla 1.0, le git di Debian 12 e Ubuntu 24.04 (criterio 2);
- la revisione mirata e la release.

**Come si lavora** (come nella 0.31):
- una fase alla volta, ognuna in una sessione sua, in un worktree tagliato da `main` dopo il merge della
  fase prima;
- ogni fase ha una contro-revisione indipendente;
- **ogni fase lancia la suite completa sul nodo Linux e quella sul nodo Windows** (skill `verify`,
  `windows-node`), anche quando cambia poco codice; una fase di soli documenti non lancia suite
  (memoria `no-redundant-full-suites`), e lo dice;
- un cambiamento che si vede aggiorna la sua scheda in `docs/spec/features/`, la guida e il
  `CHANGELOG.md` nello stesso commit (R2.7), e `docs/spec/check.sh` dice *no problems*;
- niente si lascia fuori in silenzio: ciò che una fase non fa va chiesto a Matteo o scritto in
  `docs/ROADMAP.md` nello stesso commit;
- il commit si fa sul sì di Matteo; la regia fa il merge `--no-ff`, confronta l'albero del merge con
  quello del ramo e chiede il push.

## Fasi

| Fase | Che cosa | Taglia | Stato |
| :--- | :--- | :--- | :--- |
| 1 | La rilettura dello stato su Windows entro 1,2 × `git status` (criterio 3) | M–L | fatta: la ricerca dei non tracciati su più thread (`git::untracked_walk`); nodo Windows da 1,64–1,71 × a 1,04–1,16 ×, Linux da 1,03–1,12 × a 0,88–0,91 × ([`MISURA_FASE1_0.32.md`](MISURA_FASE1_0.32.md)); resta in roadmap la misura del PC di lavoro |
| 2 | Il *Performance Report* come un rapporto: tabella, colori del tema, testo copiato allineato | S–M | fatta: la finestra è una tabella (misura, valore, soglia, esito *pass*/*near*/*FAIL* nei colori del tema) con il contesto in un blocco suo; il testo copiato ha le colonne allineate; entrano i minori 15, 16, 25 e 26 della revisione della 0.31; i `#[allow(non_snake_case)]` sono per file o modulo di test |
| 3 | Il trascinamento dei rami: ricerca sui client di riferimento e revisione di ogni combinazione | M | fatta: ricerca con le fonti in [`RICERCA_TRASCINAMENTO_0.32.md`](RICERCA_TRASCINAMENTO_0.32.md); il ramo indietro si porta avanti in tutti e due i versi (`main` su `origin/main` offre *Fast-forward 'main' to 'origin/main'*), il menu non offre ciò che non fa niente né i push che git rifiuta, il *Push* di un remoto su un locale avanti (era offerto quando il locale era indietro), la riga di un remoto come il ramo remoto del suo nome; Q13 → D25, il *Force Push* del menu apre **Confirm Force Push**; entra la voce del ramo chiamato `LOCAL`; restano in roadmap il ramo su un commit o un tag e `merge.ff=false` |
| 4 | Lo stato aperto/chiuso degli alberi e delle sezioni (*Files*, *Git refs*, *Changes*) | M | fatta: ricerca con le fonti in [`RICERCA_ALBERI_0.32.md`](RICERCA_ALBERI_0.32.md); l'albero di *Files* parte tutto chiuso, il resto aperto; ogni repository tiene ciò che si apre e si chiude finché CtrlGit è aperto (cartelle di *Files*, dei rami, dei *Changes*, sezioni dei *Changes* e del pannello dell'operazione); il filtro e *Reload Files* non cambiano più lo stato; le sezioni della sidebar restano una scelta sola salvata; resta in roadmap l'apertura della cartella su ciò che si è appena creato o raggiunto |
| 5 | Il conflitto e il rebase fermo: la vista che si apre da sola e lo scorrimento dell'*Output* | M | fatta: ricerca con le fonti in [`RICERCA_CONFLITTI_0.32.md`](RICERCA_CONFLITTI_0.32.md); ogni fermata su conflitti porta subito al grafo con la riga WIP, il pannello e il primo file nello strumento di merge, da qualunque vista; il rebase fermo su `edit`/`break` mostra il pannello con *Continue Rebase*; una fermata in un altro repository è detta nella barra di stato (non più come errore) e si apre al ritorno; nello strumento di merge numeri di riga, barre e spunte fermi a sinistra nei tre pannelli, fasce fino al bordo destro, l'*Output* segue A e B senza il salto indietro (scorrimento chiesto oltre i limiti, disegnato per un fotogramma); lo strumento di merge non mostra più un conflitto finito (aperto su uno stash, poi un merge o una patch sullo stesso file); un rebase da terminale fra un passo e l'altro non sposta la finestra; la tutta finestra come Client A va nella 5b; restano in roadmap il caso del video non riprodotto, il titolo del cherry-pick e i minori dello strumento |
| 5b | Lo strumento a tre vie a tutta finestra, il file cancellato/modificato con pulsanti espliciti, l'intestazione che si sovrappone | M | fatta: aprendo un file in conflitto sidebar e pannello destro si fanno da parte (*Merge Tool Fills the Window*, `ctrlgit.conflicts.fillWindow`, attiva, legge la vecchia `ctrlgit.conflicts.hideSidebar`); la barra con **Abort** resta; ✕, `Esc`, l'ultimo file risolto e **Abort** li riportano, `Ctrl+B`/`Ctrl+Shift+B` e **Resolve Conflicts (N)** per questa volta; il cancellato/modificato dice chi ha cancellato e chi cambiato, con **Keep modified version**, **Delete the file**, **Keep base version** e la versione modificata sotto; l'intestazione stretta manda i pulsanti a capo invece di scrivere il conteggio sopra; provati nella finestra vera merge, rebase, rebase interattivo, cherry-pick, revert, patch, stash pop e apply, con *Continue*, *Abort*, *Skip* ed `Esc`; i test e2e esistenti del pannello girano con l'impostazione spenta (`test_config`), `merge_tool_window.rs` prova quella accesa |
| 6 | La passata profonda sulla specifica e una sola lista di decisioni | L | fatta: [`PASSATA_SPECIFICA_0.32.md`](PASSATA_SPECIFICA_0.32.md); le 86 schede *Differs* controllate contro il codice (85 vere, `app.git-console` corretta), `branch.drag-and-drop` fuori da M1, M0 chiusa; `docs/ROADMAP.md` ha una voce per M1–M6 (*Le milestone della specifica*) e i doppioni sono tolti (B25, *Save/Mark resolved*, il titolo del cherry-pick sulle loro schede; RS14 rimanda alle voci di Windows); Q11 → D26 (*working tree*), Q12 → D27 (il cherry-pick resta un rebase e si chiama cherry-pick); `check.sh` *no problems*, `--tests` 275 schede su 330 senza test (debito di R11.1); l'ultimo `allow(non_snake_case)` su un test singolo spostato sul `mod tests`, R11.1 scrive la regola; restano in roadmap il confronto riga per riga delle altre 244 schede e la ricerca delle funzionalità senza scheda |
| 7 | Le git di Debian 12 (2.39) e Ubuntu 24.04 (2.43) (criterio 2, prima fase della candidata) | M | fatta: `RECOMMENDED_GIT` 2.39; tutti i test di `ctrlgit-core` passano con 2.39.5, 2.43.7, 2.45.4 e 2.56.1 (1682 passati, 0 falliti, 29 ignorati ciascuna), e con 2.42.4 e 2.44.4; corretti come git: il push con lease e la spiegazione del push rifiutato (`^<commit>` invece di `--not` su `rev-list --stdin`), una cartella in `.git/modules/<nome>` (2.38–2.44), il drop fermato da un hook e continuato (2.39; dalla contro-revisione: mai un pick fermato da un conflitto o che git non ha potuto avviare, 2 test nuovi in `rebase_rescheduled_step.rs`), `stash store` di un commit che non è uno stash, gli id di `range-diff`, il tag di un tag letto con git, `MERGE_TREE_TREES_GIT` 2.45 (la 2.44 vuole un commit come base); due test che davano per scontata una git nuova saltano dicendo perché; le git vecchie solo sul nodo Linux (`docs/DEVELOPMENT.md`); la voce di roadmap diventa "Le git più vecchie della 2.39" (con la 2.35.8 40 test falliti su 1682, erano 81); suite Linux 3112 passati, 0 falliti, Windows 3003 passati, 0 falliti, clippy pulito sui due nodi |
| 8 | La revisione mirata `v0.31.0..main`, poi `/release` lanciata da Matteo | M | fatta: [`REVISIONE_MIRATA_0.32.md`](REVISIONE_MIRATA_0.32.md), 0 blocchi, 9 importanti, 29 minori (cinque lettori, 25 percorsi nella finestra vera su Linux e 2 su Windows, due contro-revisioni); la fase 8b corregge I1–I9 e i minori 1, 7, 25 e 26, con un test che fallisce sul codice di prima per ognuno; la contro-revisione della 8b ha trovato due regressioni introdotte dalle correzioni (il passo rimesso con git 2.39 dopo il primo commit, il rebase di un ramo non attivo con un file non tracciato sulla strada) e un rifiuto di troppo, corretti e ricontrollati; gli altri minori e le domande D3–D7 in roadmap, il residuo di I1 e il minore 20 nei *Known issues*; suite Linux 3138 passati, 0 falliti, Windows 3029 passati, 0 falliti, clippy pulito sui due nodi; `/release` fatta il 13/12/2026: v0.32.0 (`f2ca2248`) |

### Fase 1: la rilettura dello stato su Windows

È la voce di *Alta priorità* "Lettura in-process dello stato due volte più lenta di `git status` su
Windows": sul nodo Windows, con Defender spento, 225–230 ms in processo contro 154–155 ms di `git status`
(1,46–1,49 ×, la soglia è 1,2 ×; [`MISURA_BASE_0.31.md`](MISURA_BASE_0.31.md)).

- Si parte dal nodo Windows, senza aspettare il PC di lavoro: il *Performance Report* sul repository di
  100 001 file (`bench_repos.py files`, `win.sh shot --node-repo`), prima e dopo, cinque report per lato
  come nella fase 3 della 0.31.
- La strada è della fase: per esempio `status_choice` che su Windows cronometra i due lettori anche senza
  sparse index, con il monitor spento, e tiene il più veloce; oppure un lettore in processo che legge le
  cartelle in blocco. La skill `performance` dice come si misura; i numeri prima/dopo vanno nel commit.
- Su Linux non deve peggiorare (oggi 0,94–1,11 ×).
- **Il PC di lavoro**: Matteo incolla il testo del *Performance Report* della v0.31.0 lanciato al lavoro (il
  "prima"); la fase prepara un pacchetto di prova dal nodo Windows che Matteo lancia al lavoro per il
  "dopo". Se il "dopo" non arriva entro la fine della fase, la voce di roadmap resta aperta solo per quella
  misura, e lo dice.
- La scheda del lettore dello stato in `docs/spec/features/` (e quelle che cita la scelta del lettore)
  si aggiorna nello stesso commit.

**Fatto quando:**
- il *Performance Report* del nodo Windows dà la rilettura dello stato entro 1,2 × `git status` sul
  repository di 100 001 file, con i report prima/dopo nel commit, e quello del nodo Linux non peggiora;
- il report del PC di lavoro "prima" è nel commit, e il "dopo" anche, oppure la voce resta aperta solo per lui;
- la voce esce dalla roadmap (o si riduce a ciò che manca) ed entra nel `CHANGELOG.md`.

### Fase 2: il *Performance Report* come un rapporto

È la voce di *Media priorità* "Il *Performance Report* si legge male". La finestra diventa un rapporto
ordinato: sezioni nell'ordine delle misure, una tabella allineata (misura, valore, soglia, esito), colori
sobri per l'esito presi dal tema (chiaro e scuro), niente di vistoso. Il testo copiato negli appunti
resta testo semplice con le colonne allineate, perché Matteo lo incolla nelle sessioni. Entrano anche i
minori della voce "Il *Performance Report*: ciò che la revisione mirata della 0.31 ha lasciato" che
toccano il testo mostrato, se sono S.

**Fatto quando** è vero il *Fatto quando* della voce, con le schermate della finestra vera nei due temi
date a Matteo prima del commit.

### Fase 3: il trascinamento dei rami

È la voce di *Media priorità* "Il trascinamento dei rami: quale ramo va su quale". Prima la ricerca (che
cosa fanno i client di riferimento per ogni coppia, documentazione e prove, nomi con i pseudonimi nei
documenti), con la tabella proposta a Matteo **prima** di cambiare il codice; poi ogni combinazione del menu
di CtrlGit rivista con quella tabella. Qui si risponde anche a Q13 (*Force Push* del menu senza conferma),
che serve a M1 della specifica. Skill `git-semantics` e `feature-completeness`.

**Fatto quando** è vero il *Fatto quando* della voce.

### Fase 4: lo stato aperto/chiuso degli alberi e delle sezioni

È il punto "lo stato aperto/chiuso degli alberi e delle sezioni" della voce "Revisione dell'interfaccia".
Prima la ricerca sulle app di riferimento (gli explorer degli editor e i client git), con la regola
proposta a Matteo **prima** di cambiare il codice; poi CtrlGit la segue in ogni albero e sezione: *Files*,
*Git refs*, la sidebar, il pannello dei *Changes*, al primo ingresso, al cambio di scheda e al cambio di
repository. Niente letture del filesystem per frame per sapere che cosa aprire.

**Fatto quando** è vero il *Fatto quando* del punto.

### Fase 5: il conflitto e il rebase fermo

Sono due voci di *Media priorità* nate da un video di Matteo del 12/12/2026: "Un conflitto o un rebase
fermo non porta alla vista dei conflitti" e "La vista dei conflitti: lo scorrimento orizzontale del
pannello *Output*". Per la prima, prima la ricerca sui client di riferimento e la regola proposta a Matteo
**prima** di cambiare il codice (skill `git-semantics`, `feature-completeness`); per la seconda, riprodurre
il difetto nella finestra vera (skill `run-app`) con un rebase fermo su un file con righe lunghe. Le vie
della vista dei conflitti non devono leggere git o il disco per frame (skill `performance`).

**Fatto quando** sono veri i *Fatto quando* delle due voci.

### Fase 6: la passata profonda sulla specifica

La specifica in `docs/spec/` (da Riccardo, in `main` dall'11/12/2026) si controlla tutta, con la skill
`project-spec`. Lo scopo è sapere se la documentazione è completa per lo standard di quella skill, e
renderla tale. Il risultato è un documento della passata in `docs/reviews/` (in italiano) con il verdetto,
e le correzioni ai documenti in inglese.

- **Le schede fedeli al codice**: ognuna delle 330 schede (funzione, punti d'ingresso, comandi git,
  pericolo, undo, test, accettazione) confrontata con il codice.
- **Le funzionalità senza scheda**: palette, menu, impostazioni e operazioni di `ctrlgit-core::ops` che
  non ne hanno una.
- **Le 88 schede *Differs***: ognuna ancora valida, o tolta con la prova.
- **`docs/spec/check.sh --tests`**: il debito di R11.1; il lint `non_snake_case` si spegne una volta per
  file o modulo di test, come dice la decisione qui sotto, e R11.1 lo scrive.
- **Una sola lista di decisioni** (decisione di Matteo del 12/12/2026, qui sotto): `docs/ROADMAP.md` ha una
  voce per ogni milestone M0–M6 che rimanda a `docs/spec/roadmap.md`; un difetto che è sia una voce della
  roadmap sia una riga *Differs* (o un rischio di `risks.md`) resta in un posto solo, e l'altro rimanda.
- **Le domande aperte Q11–Q12** di `docs/spec/decisions.md` (Q12 serve a M1; Q13 la chiude la fase 3): la fase le porta a
  Matteo, e la risposta diventa una decisione.

È una fase di documenti: niente suite, salvo che tocchi i nomi dei test (allora `verify` per intero).

**Fatto quando:**
- il documento della passata dice, per ogni punto qui sopra, che cosa è stato controllato, che cosa è
  cambiato e che cosa resta, con il verdetto sulla completezza;
- ogni scheda *Differs* rimasta è vera, ogni funzionalità ha la sua scheda, `check.sh` dice *no problems*;
- `docs/ROADMAP.md` ha le voci delle milestone e nessun difetto sta in due posti;
- Q11 e Q12 hanno una risposta di Matteo, o sono ancora aperte perché lui ha scelto così.

### Fase 7: le git di Debian 12 e Ubuntu 24.04

È la prima fase della candidata alla 1.0 (decisione di Matteo dell'08/12/2026): i punti della voce di
*Media priorità* "Le git più vecchie della 2.45" che toccano la 2.39 (Debian 12) e la 2.43 (Ubuntu 24.04);
il minimo provato scende a 2.39, sempre un avviso e mai un blocco.

- Le git vecchie sono solo sul nodo Linux (`~/.cache/ctrlgit-gits`, `scripts/test-guard-with-git.sh`): anche
  il test del minore 11 della revisione della 0.31 (`^<base>^@`, provato con 2.39.5–2.56.1) copre le git
  sotto la 2.45 solo lì. La fase dice se il nodo Windows deve avere una git vecchia o se basta Linux, e lo
  scrive in `docs/DEVELOPMENT.md`.

**Fatto quando:**
- tutti i test di `ctrlgit-core` passano con 2.39.5, 2.43.7, 2.45.4 e 2.56.1, con i numeri nel rapporto;
- `RECOMMENDED_GIT`, l'avviso, la guida e la scheda dicono 2.39;
- la voce di roadmap si riduce a ciò che resta sotto la 2.39, o esce.

### Fase 8: la revisione mirata e la release

La revisione mirata `v0.31.0..main` con i percorsi della finestra vera (memoria
`targeted-review-before-release`), le correzioni che Matteo sceglie (una fase 8b se servono), poi
`/release` lanciata da Matteo.

## Decisioni prese

- 13/12/2026, Matteo (fase 8, dalla regia): la **fase 8b** come proposta dalla revisione (I1–I9 e i minori 1, 7, 25,
  26; gli altri minori in roadmap, il residuo di I1 e il minore 20 nei *Known issues*), fatta nella sessione della
  revisione, con i subagenti su Opus e non su Fable.
- 13/12/2026, Matteo (fase 8): approvata la precisazione della **R9.8**: un controllo sotto la git minima provata
  resta quando serve solo a dire che cosa manca (D17), invece di un errore di git (`UPDATE_REFS_GIT`, `MERGE_TREE_GIT`,
  `MAINTENANCE_GIT`, `git init -b`, lo stash dei soli file in stage).

- 12/12/2026, Matteo (durante la fase 2): entra nella 0.32 la **fase 5**, il conflitto e il rebase fermo (la
  vista che si apre da sola e lo scorrimento dell'*Output*), dal suo video; la passata sulla specifica
  diventa la fase 6, le git vecchie la 7, la release l'8.

- 12/12/2026, Matteo (con la fase 1 già partita): entrano nella 0.32 il *Performance Report* leggibile, il
  verso del trascinamento dei rami con la revisione di tutte le combinazioni, e lo stato aperto/chiuso
  degli alberi secondo le app di riferimento; le fasi 2–4, prima della passata sulla specifica, così la
  passata controlla le schede già cambiate. Le voci sono in roadmap.

- 12/12/2026, Matteo: piano approvato in quest'ordine.
- 12/12/2026, Matteo: **R11.1 resta** (`area_azione__cosa`); il lint `non_snake_case`, che i nomi con
  `__` fanno scattare sotto clippy `-D warnings`, si spegne **una volta per file o modulo di test**
  (`#![allow(non_snake_case)]` in testa a un file di `tests/`, `#[allow(non_snake_case)]` su un `mod tests`),
  mai nel codice che non è di test; i quattro `#[allow]` test per test di oggi si spostano lì. Lo fa la fase 6 (la passata sulla specifica).
- 12/12/2026, Matteo: **le decisioni si prendono solo da `docs/ROADMAP.md`**, che ha una voce per ogni
  milestone della specifica con il link a `docs/spec/roadmap.md`; **ogni difetto sta in un posto solo**;
  il lavoro di togliere i doppioni si fa nella passata sulla specifica (fase 6).
- 12/12/2026, Matteo (decisione che vale da prima della 0.32): **la suite completa del nodo Windows gira in
  ogni fase**, non solo prima della release (in *Come si lavora*).
- 12/12/2026, fase 1: la strada è **la ricerca dei file non tracciati di gitoxide su un thread per
  processore**, non `status_choice` senza sparse index (che avrebbe usato `git status`, un processo a
  ogni refresh). I thread restano a priorità normale: a priorità *below normal* la finestra non si
  ferma più di prima, ma la rilettura va a 1,10–1,23 × (un report oltre la soglia). Il prezzo, la
  finestra ferma 5,9–14 ms invece di 4,9–9,8 ms durante il refresh di 100 000 file su Windows, è in
  `docs/ROADMAP.md` (*Media priorità*); la priorità normale è confermata da Matteo il 12/12/2026.
- 12/12/2026, Matteo (fase 2): la struttura del *Performance Report* è quella proposta: il titolo e la
  portata, la tabella (Measure, Value, Limit, Result) nell'ordine delle misure, con le parti (graph, lists;
  stage, discard, diff, refresh) rientrate sotto la loro misura e i dettagli sotto la riga, poi *Context*,
  *How it was measured*, *Notes*. Il contesto va **dopo** le misure. L'esito ha tre livelli: *pass*, *near*
  (passa, ma dal 90 % della soglia in su), *FAIL*; nella finestra solo la parola è colorata (`success`,
  `warning`, `danger` del tema).
- 12/12/2026, fase 2: l'area della tabella ha un'altezza fissa (lo schermo meno il resto della finestra):
  con un'area ristretta al contenuto egui lasciava la finestra più bassa del contenuto e *Close* finiva
  fuori. Una finestra riaperta riparte dalla cima della tabella.
- 12/12/2026, Matteo (fase 3): approvata la tabella di
  [`RICERCA_TRASCINAMENTO_0.32.md`](RICERCA_TRASCINAMENTO_0.32.md): ogni voce dice il ramo che cambia, il
  ramo indietro si porta avanti qualunque dei due si trascini, niente voci che non fanno niente né push che
  git rifiuta; **Q13**: il *Force Push (with lease)* del menu apre **Confirm Force Push** (D25); il ramo su
  un commit o un tag resta in roadmap.
- 12/12/2026, fase 3, dalla contro-revisione: il *Force Push* non c'è quando il ramo locale è solo
  indietro rispetto al remoto (il lease lo rifiuterebbe sempre: il ramo non ha mai avuto quei commit);
  il rifiuto del lease dal menu dice di fare merge o rebase, non di usare il `--force` che il dialogo
  lì non offre.
- 13/12/2026, Matteo (fase 4): approvata la regola di
  [`RICERCA_ALBERI_0.32.md`](RICERCA_ALBERI_0.32.md): l'albero di *Files* parte con tutte le cartelle
  chiuse, ogni altro albero e sezione aperto (TAGS e STASHES chiuse come prima); ciò che l'utente apre e
  chiude si ricorda **per repository**, e cambiare scheda o repository non lo cambia; il filtro non tocca
  lo stato. **Q1**: solo per la sessione, al riavvio si riparte dai valori di partenza (niente stato
  nuovo in `config.json`). **Q2**: le sezioni della sidebar restano una scelta sola per tutti i
  repository, salvata fra i riavvii.
- 13/12/2026, Matteo (fase 5): approvate le regole di
  [`RICERCA_CONFLITTI_0.32.md`](RICERCA_CONFLITTI_0.32.md): una fermata su conflitti apre la vista da
  qualunque vista, un dialogo aperto resta sopra; `edit`/`break` mostra la riga WIP e il pannello
  dell'operazione senza strumento di merge; una fermata in un altro repository non cambia repository, la
  dice la barra di stato e la vista si apre al ritorno; la fermata vista al refresh (da terminale) apre la
  vista una volta per fermata. Lo scorrimento: l'*Output* segue sempre A e B, i numeri di riga e le barre
  restano fermi; il salto verso sinistra che Matteo vedeva nel terzo editor era lo scorrimento chiesto
  oltre i limiti e disegnato per un fotogramma.
- 13/12/2026, Matteo (fase 5, dalla richiesta passata dalla regia): lo strumento a tre vie a **tutta
  finestra** come Client A, con **una sola impostazione** (*Merge tool fills the window*, attiva) e il
  cancellato/modificato con **pulsanti espliciti**; diventa la **fase 5b**, la 5 si chiude com'è
  ([`RICERCA_CONFLITTI_0.32.md`](RICERCA_CONFLITTI_0.32.md), sezione G).
- 13/12/2026, Matteo (fase 6): **Q11 → D26**, l'interfaccia dice *working tree*, mai "Working Copy" (i
  testi cambiano in M6); **Q12 → D27**, il cherry-pick resta `git rebase -i --autostash HEAD` e la finestra
  lo chiama cherry-pick; il confronto riga per riga di tutte le 330 schede, con la ricerca delle
  funzionalità senza scheda, diventa una voce di
  `docs/ROADMAP.md`, non una fase della 0.32.
- 12/12/2026, regia: il test del minore 11 della revisione della 0.31 copre le git sotto la 2.45 solo sul
  nodo Linux; si guarda nella fase 7.
- 13/12/2026, Matteo (fase 7, proposta della regia): **nessuna frammentazione per versione di git**, regola R9.8
  di `docs/spec/code-rules.md` (rimandata da D17): prima una sola strada che funzioni dalla git minima provata in
  su; un ramo per versione solo quando git non offre altra via, con la `git_version` in cache, la sua costante
  commentata (perché serve, quando si toglie) e le git vecchie dello script; quando le LTS salgono, il minimo sale e
  i rami sotto si tolgono. Nella fase 7 il controllo del passo rimesso nel todo è diventato una strada sola; restano
  due rami, `FOR_EACH_REF_PEELS_GIT` (2.44) e `MERGE_TREE_TREES_GIT` (2.45).
