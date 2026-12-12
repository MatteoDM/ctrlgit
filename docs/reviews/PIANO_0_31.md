# Piano della 0.31

Stato: concluso il 12/12/2026 con la v0.31.0 (approvato da Matteo l'08/12/2026, da `main` a `ff3a5ee5`, la v0.30.1). Il seguito è in [`PIANO_0_32.md`](PIANO_0_32.md).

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
| 2b | Lo scorrimento lento e due errori dei menu | S–M | fatta, provata da Matteo su Windows l'08/12/2026 (va bene; Wayland resta in roadmap): pixel × 3 (× 1 su macOS) senza la divisione per lo zoom, righe per scatto di Windows, *Scroll Speed* in *Appearance*; *File* con una sola *Open Repository…* (`Ctrl+O`), *Check for Updates* in *Help*; misure e scelte in *Decisioni prese* |
| 3 | La misura di base sul nodo Linux e sul nodo Windows (criterio 3) | M | fatta: [`MISURA_BASE_0.31.md`](MISURA_BASE_0.31.md), cinque *Performance Report* per nodo in release sul repository di 100 001 file; passano apertura, scorrimento e clic; **la rilettura dello stato su Windows non passa** (1,46–1,49 × `git status`, senza antivirus); **il rebase con 800 e più commit già in "b" fallisce su Windows** (riprodotto anche nella finestra vera: ferma la 1.0 se Matteo considera realistica la storia); `index.lock` riprodotto in una finestra stretta; difftool fino a 834 percorsi; Hard Reset 9 processi, il guard il 10 %; trovato l'albero "toccato" (1,1 s per rilettura dello stato su Windows); contro-revisione fatta; le voci in roadmap |
| 4 | I minori della 0.30.1 che possono perdere un file (criterio 1) | M | fatta: il rebase con 800 e più commit già in "b" parte su Windows (`bench_rebase_onto` sul nodo: ogni `landed*` letto, `landed` da 1 500 commit in 681 ms, riga più lunga 189 caratteri; prima falliva da 800, 849 ms a 700; l'editor si apre nella finestra vera), cherry-pick, revert, stash, ricerca, grafo e sottomoduli con le liste su `--stdin`; minori 3, 4, 12, 16–18, la domanda del pull e il checkout ripreso, provati con git 2.45.4 e 2.56.1; finestra delle PR: segno del provider, filtri `!n`/`#n`/`n`, pulsanti con il loro spazio; contro-revisione fatta (onbranch del ramo del merge, opzioni brevi raggruppate, `--end-of-options` corretti); trovato sul nodo Windows lo stash di molti file scelti, ora rifiutato prima (*Limiti noti*); decisioni qui sotto |
| 5 | La revisione mirata `v0.30.1..main`, poi `/release` lanciata da Matteo | M | fatta: [`REVISIONE_RELEASE_0.31.0.md`](REVISIONE_RELEASE_0.31.0.md), 0 bloccanti, 2 importanti, 27 minori; Linux 3048/0/41, Windows 2939/0/42 su `0ab572c6`; Matteo ha scelto di correggere I1, I2 e i minori 1, 2, 3, 6, 11 e 20 (fase 5b), gli altri in roadmap |
| 5b | Le correzioni della revisione mirata, poi `/release` lanciata da Matteo | S–M | fatta: I1 (`hasconfig:` con un `onbranch:`), I2 (il fetch automatico aspetta il report), minori 1 e 2 (budget dello stash per sistema), 3 (la configurazione prima dei ref con "Git only"), 6 (`--autostash` in monospace), 11 (`^<base>^@`, provato con 2.39.5–2.56.1), 20 (l'avviso dice 2.37 per le conferme); i 21 minori rimasti in roadmap; Linux 3052/0/41, Windows 2943/0/42, clippy pulito su Linux, Windows e macOS (incrociato); contro-revisione fatta: tre punti corretti (budget di Linux, ref remoto senza `/`, test più leggero) |
| 6 | La release 0.31.0 | S | fatta il 12/12/2026: [v0.31.0](https://github.com/MatteoDM/ctrlgit/releases/tag/v0.31.0) sul commit `7638c07e` (`chore: release v0.31.0`, solo versione e data del `CHANGELOG.md` su `b64552b2`), senza Actions: 2 pacchetti Windows e 8 Linux costruiti sul nodo Windows, `SHA256SUMS.txt`, niente macOS (le note lo dicono); suite e clippy valgono quelli di `b64552b2`, Linux rieseguita (3052/0/41) e Windows fermata a metà su richiesta di Matteo perché inutile |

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

### Fase 2b: lo scorrimento lento e due errori dei menu

Aggiunta da Matteo l'08/12/2026: lo scorrimento è lento, "va poco", su ogni macchina e sistema dove
CtrlGit è installato, con la rotella e con il trackpad, in tutte le viste.

**Causa probabile, trovata dalla regia leggendo il codice:**
- `theme.rs` porta lo scatto della rotella a 100 punti (`line_scroll_speed`, `WHEEL_NOTCH_POINTS`), ma
  egui lo applica solo agli eventi "a righe" (`MouseWheelUnit::Line`, `wheel_state.rs` di egui 0.37);
- egui-winit traduce gli eventi "a pixel" (`PixelDelta`) in punti 1:1, divisi per la scala della finestra
  (`MouseWheelUnit::Point`);
- "a pixel" arrivano il trackpad e molte rotelle: Wayland/libinput, le rotelle ad alta risoluzione su
  Windows. Lì nessuno moltiplica, e lo zoom dell'interfaccia riduce ancora il movimento.

**Che cosa si fa:**
- si misura prima, sul nodo Linux (Xvfb e, se c'è, Wayland) e sul nodo Windows: quali eventi arrivano,
  di che unità, e quanti punti scorre la vista per uno scatto e per un gesto del trackpad, confrontati con
  un browser e con Esplora file / un file manager;
- si moltiplicano anche gli eventi a pixel, prima che egui li riceva (per esempio
  `eframe::App::raw_input_hook`), in modo che rotella e trackpad scorrano come nelle app di riferimento,
  in tutte le viste (grafo con il suo scroll in `graph/canvas.rs`, liste, diff, editor, terminale);
- un'impostazione *Scroll speed* (skill `add-setting`), come la sensibilità della rotella di VS Code;
- la morbidezza di egui resta (il problema è la distanza, non la morbidezza), a meno che le misure dicano
  il contrario: allora si chiede a Matteo;
- **due errori evidenti dei menu** (Matteo, 08/12/2026; la revisione completa dell'interfaccia resta nella
  candidata alla 1.0, voce di roadmap "Revisione dell'interfaccia"):
  - nel menu *File*, *New Repository Tab…* e *Open Repository…* chiamano la stessa funzione
    (`open_repository_dialog`, `app/top_bar.rs`), con due scorciatoie diverse: resta una voce sola, con
    il nome e la scorciatoia che usano i client git per aprire un repository in una scheda nuova. Si
    controlla dove la scorciatoia che sparisce è usata (palette, barra delle schede, pagina delle
    scorciatoie nelle Impostazioni, guida) e si sceglie che cosa fa, per esempio la stessa azione;
  - *Check for Updates* passa da *File* al menu *Help*, aggiunto dalla fase 2.

**Fatto quando:**
- il rapporto ha la tabella prima/dopo: unità e punti per scatto e per gesto, su Linux e Windows, accanto
  a quelli delle app di riferimento;
- uno scatto e un gesto scorrono come nelle app di riferimento, con *Scroll speed* al valore predefinito;
- un test e2e manda un evento a righe e uno a pixel e controlla di quanto scorrono il grafo e una lista,
  anche con lo zoom dell'interfaccia diverso da 100%;
- l'impostazione è nelle Impostazioni, nella guida e nel `CHANGELOG.md`;
- nel menu *File* c'è una voce sola per aprire un repository e *Check for Updates* sta in *Help*, con
  la palette, la guida, il `CHANGELOG.md` e i test di `feature-completeness` aggiornati;
- Matteo l'ha provato sulla sua macchina e dice che va bene.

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

Entra anche **il rebase con 800 e più commit già nel ramo di destinazione**, che su Windows non parte
(misurato dalla fase 3; Matteo, 08/12/2026: ferma la 1.0 e si corregge qui). Il suo *Fatto quando* è
quello della voce di *Alta priorità* "*Interactive Rebase 'a' onto 'b'* su Windows con 800 e più
commit già in `b`", con `cherry_pick_plan` compreso.

Entra anche un difetto segnalato da Matteo l'08/12/2026 (aggiunto alla fase dalla regia): **un clic su
una merge request di GitLab nella sidebar apre la finestra delle merge request filtrata con `#3095`
invece di `!3095`, e non trova nulla** (voce di roadmap "Il clic su una merge request di GitLab cerca
`#numero`").

Nella stessa finestra, segnalato da Matteo il 09/12/2026 con uno screenshot: **i pulsanti *Checkout*,
*Copy* e *Web* si sovrappongono al titolo di una PR lungo** (voce di roadmap "I pulsanti della finestra
delle PR coprono il titolo").

**Fatto quando:** ogni punto rispetta il *Fatto quando* della sua voce di roadmap ed esce dalla roadmap.

### Fase 5: la revisione mirata e la release

La revisione mirata di `v0.30.1..main` si fa come le altre:
- lettori in parallelo su una build seme;
- percorsi nella finestra vera;
- le due suite;
- la contro-revisione dei bloccanti.

Si correggono i bloccanti e gli importanti che toccano la release, poi Matteo lancia `/release`.

### Fase 5b: le correzioni della revisione mirata

La revisione ([`REVISIONE_RELEASE_0.31.0.md`](REVISIONE_RELEASE_0.31.0.md)) ha trovato 0 bloccanti, 2 importanti e
27 minori. Matteo ha deciso di correggere prima di `/release` gli importanti e i minori che costano poco, con le due
domande della revisione (11 e 20) risolte con la correzione proposta:
- **I1**, `hasconfig:` della configurazione globale non visto con un `onbranch:` (regressione della fase 4, con un
  file perso): `on_branch_config` (`git/inproc.rs`) carica i file senza include e poi li risolve tutti insieme
  (`includes::Options::no_follow()` e `resolve_includes`), come l'apertura di gix; test nel caso di
  `merge_autostash_in_an_included_file_or_an_onbranch_include_is_read_as_git_reads_it`, con ogni git di
  `gits_to_check` (la 2.35 non ha `hasconfig:`: lì solo la risposta di CtrlGit).
- **I2**, il fetch automatico durante il *Performance Report*: `maybe_start_auto_fetch` aspetta la fine del report,
  poi il fetch scaduto parte; e2e `e2e_the_performance_report_holds_the_background_fetch_until_it_ends` con un
  remoto avanti.
- **Minori 1 e 2**, `stash_paths_fit`: il controllo vale su ogni sistema, sulla riga dei processi che git lancia (su
  Windows Σ(spec + 12) ≤ 32 000, su Linux Σ(spec + 18) ≤ 1,5 MiB, altrove 768 KiB: la contro-revisione ha visto
  git 2.56.1 fare lo stash di 15 500 percorsi da 99 caratteri su Linux); test unitario (288 percorsi da 89 caratteri sì,
  301 no) e test core (26 000 file rifiutati su Linux, senza stash e con i file intatti); guida con il limite vero.
- **Minore 3**, `checkout_fast_forwards`: prima la configurazione, i ref solo con l'autostash acceso; un nome già
  completo (`refs/remotes/…`) non passa più da `branch_revision`; test che conta i processi con "Git only".
- **Minore 6**: `--autostash` e la chiave in monospace nella domanda (`git_autostash_question_job`); screenshot nella
  finestra vera su Xvfb al 100% (`~/.cache/ctrlgit-review/fase5b/minore6-zoom.png`).
- **Minore 11**: `^{base}^@` al posto di `--not` in `in_graph_order`; `replay_git_versions.rs` con 2.39.5, 2.42.4,
  2.45.4 e 2.56.1 (con 2.39.5 senza la correzione il cherry-pick si ferma in un conflitto).
- **Minore 20**: l'avviso, il README, la guida e il CHANGELOG dicono 2.37 per le conferme e 2.43 per il push.

I 21 minori rimasti sono in [`../ROADMAP.md`](../ROADMAP.md), ognuno nella voce che la cita, il 4 anche nei *Limiti
noti*.

Verifica: suite Linux **3052 passati, 0 falliti, 41 ignorati**; suite Windows (`win.sh test`) **2943 passati, 0
falliti, 42 ignorati**; clippy `-D warnings` pulito su Linux, Windows e macOS (incrociato); `cargo fmt --all --check` e
`docs/spec/check.sh` puliti. Ogni test nuovo è stato provato senza la sua correzione: fallisce.

Contro-revisione: un subagente indipendente, con il diff e non le conclusioni, ha trovato I1, I2 e i minori 2, 3, 11
(provato con 2.35.8, 2.39.5, 2.42.4, 2.43.7, 2.45.4 e 2.56.1) e 20 corretti. Tre punti reggevano e sono corretti: il
budget unico di 768 KiB rifiutava su Linux stash che git fa (git 2.56.1 ne fa uno di 15 500 file; ora Linux ha 1,5
MiB); un ref remoto senza `/` scritto per intero (`refs/remotes/git-svn`) non chiedeva più; il test dei 26 000 file
li scriveva tutti (ora tre, tracciati). Sistemati anche gli a capo del `CHANGELOG.md` e tolto `hasconfig:` dall'elenco
di ciò che prima non era visto (la 0.30.1 lo leggeva).

**Fatto quando:** le sette correzioni sono fatte con i loro test e la roadmap ha i 21 minori; poi Matteo lancia
`/release`.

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
- 08/12/2026, Matteo: lo scorrimento lento (rotella e trackpad, ogni macchina) è la **fase 2b**, dopo la
  fase 2; dentro entrano anche due errori evidenti dei menu (il doppione *New Repository Tab…* /
  *Open Repository…* e *Check for Updates* in *Help*). La revisione completa dell'interfaccia resta
  nella candidata alla 1.0.
- 08/12/2026, fase 2b, **le misure prima della correzione** (stesso repository di 400 commit,
  righe del grafo di 28 punti, zoom 100% = scala 1,1):

  | Dove | Input | Unità | CtrlGit prima | Riferimento |
  | :--- | :--- | :--- | :--- | :--- |
  | Windows (nodo, 96 DPI, 3 righe per scatto) | 1 scatto (desk agent, `mouse_event` 120) | righe | 109 px = 99 punti = 3,5 righe | Chromium: 100 px (sorgente, `lines × 100/3`); Esplora file: 3 righe |
  | Windows | 4 scatti | righe | 440 px = 400 punti | 400 px |
  | Linux, Xvfb (X11) | 1 scatto (XTest) | righe, contate due volte | 220 px = 200 punti | Chromium 120 px; Nautilus 59 px (finestra di 490 px) |
  | Wayland, trackpad | gesto | pixel | 1 pixel → 0,91 punti (÷ zoom; a 150%: 0,61) | GTK 4: 1 pixel per pixel; Chromium: ÷ 10 × 120, circa 12 |
  | macOS, trackpad | gesto | pixel | 1 punto → 0,91 punti (÷ zoom) | le app di Apple: 1 punto per punto |

  La causa della regia vale per i pixel (Wayland, macOS) e per lo zoom; **non per la rotella su
  Windows**, che winit manda sempre a righe (anche il touchpad di precisione e le rotelle ad alta
  risoluzione, come frazioni di scatto) e che scorreva già quanto Chromium. Su Windows però winit
  ignora le righe per scatto di sistema, che Chromium ed Esplora file seguono. Su Xvfb winit conta
  due volte lo scatto simulato (il pulsante e il valutatore di XTest): con una rotella vera X11
  marca il pulsante come emulato e winit lo scarta. Un trackpad vero non si può generare sui nodi:
  Wayland e macOS li prova Matteo.
- 08/12/2026, fase 2b, **la correzione**: `scroll.rs`, nell'`raw_input_hook` prima che egui legga
  gli eventi (il Performance Report aggiunge i suoi dopo, non scalati): i pixel × 3 (× 1 su macOS,
  come le app di Apple) × lo zoom di egui, che egui-winit aveva diviso; le righe × le righe per
  scatto di Windows ÷ 3 (*una schermata* diventa una pagina), lette all'avvio e quando la finestra
  torna davanti; tutto × *Scroll Speed*. Con `Ctrl`/`⌘` la rotella resta di egui (zoom) e non si
  tocca. La morbidezza di egui resta: le misure non dicono che conti (il problema era la distanza).
  Costo: qualche moltiplicazione per evento della rotella, niente nei frame senza. Un gesto del
  trackpad che winit manda senza `Start` (Wayland, dopo uno scatto della rotella) ne riceve uno, o
  egui lo spalmerebbe e ne perderebbe una parte alla fine del gesto. Non distinguibile da winit: una
  rotella ad alta risoluzione su Wayland arriva come pixel (circa 140 punti per scatto invece di 100),
  da guardare nella prova di Matteo (voce della roadmap).
- 08/12/2026, fase 2b, ***Scroll Speed***: `ctrlgit.ui.scrollSpeed`, 50–300% a passi del 10%,
  predefinito 100%, in *Appearance* (una scheda *Scrolling*, accanto a zoom e dimensione del testo);
  la palette la trova in *Preferences: Color Theme and Appearance (Zoom, Scroll Speed)*.
- 08/12/2026, fase 2b, **la scorciatoia**: in *File* resta *Open Repository…* con `Ctrl+O` (`⌘O`),
  la scorciatoia che i client git usano per aprire un repository; in CtrlGit un repository aperto
  va sempre in una scheda sua, quindi la voce fa già ciò che faceva *New Repository Tab…*.
  `Ctrl+T` non sparisce: resta il tasto del `+` della barra delle schede, come nei client git (dove
  `Ctrl+T` è la scheda nuova), e la pagina delle scorciatoie dice che fa la stessa cosa. Il doppione
  della palette, *Tabs: New Repository Tab…*, è tolto. *Check for Updates* è in *Help* (anche
  quando *Help* sta dentro *File*, con la barra stretta) e nella palette *Help: Check for Updates*.
- 08/12/2026, Matteo (dopo la fase 2b): ha provato la build su Windows, lo scorrimento va bene. Resta in
  roadmap la prova su Linux con Wayland ("Lo scorrimento: ciò che resta da provare").
- 08/12/2026, fase 3, **come si è misurato**: il repository di 100 001 file è lo stesso sui due nodi
  (stesso `.git`, su Windows `git init` del posto, `fetch` e `reset --hard`, poi le stesse 20 modifiche
  e i 2 non tracciati: stesso `HEAD` e stesso `git status`); cinque report per nodo invece di tre,
  ognuno con un avvio nuovo, il testo letto dagli appunti. Per Windows due strumenti piccoli:
  `win.sh shot --node-repo` (un repository già sul nodo, sotto `target\`) e il passo `clip` del desk
  agent. Per i quattro punti quattro test `#[ignore]` di `ctrlgit-core` (`bench_hard_reset`,
  `bench_rebase_onto`, `bench_difftool_paths`, `bench_cancel_diff_lock`) e la storia
  `bench_repos.py rebase-onto`. Nessun cambiamento all'app.
- 08/12/2026, fase 3, **i risultati che decidono**: la rilettura dello stato su Windows non passa
  la soglia già sul nodo senza antivirus (la voce di *Alta priorità* ha ora un *Fatto quando*); il
  rebase "a" onto "b" con 800 e più commit già in "b" fallisce su Windows (`os error 206`): per il
  criterio 3 **ferma la 1.0** se la storia è realistica (argomentato nel documento, la decisione è di Matteo), e la voce sale in *Alta priorità*. Hard Reset, `index.lock` e
  difftool non superano soglie: restano nelle loro voci, con i numeri.
- 08/12/2026, Matteo (dopo la fase 3): il rebase con 800 e più commit già nel ramo di destinazione, che
  su Windows non parte, **ferma la 1.0** (la storia è realistica) e si corregge nella **fase 4**.
- 09/12/2026, fase 4, **le liste di commit su `--stdin`**: piano del rebase (`empty_commits`),
  *Interactive Cherry-Pick* (`cherry_pick_plan`: un `cat-file --batch-check` al posto di un
  `rev-parse` per commit, poi `rev-list`/`log --stdin`), commit di merge e ordine del grafo del
  replay, ricerca e rami nascosti del grafo vanno sullo standard input di git (`--stdin` di
  `log`/`rev-list`, con `^HEAD` e `--not` nelle righe: da git 2.42, il minimo è 2.45);
  `merge-base --octopus`, che non legge lo standard input, va a lotti di 200. Il `cherry-pick` /
  `revert` finale usa `--stdin` (non documentato, provato con 2.45.4 e 2.56.1: tiene l'ordine dato)
  solo oltre `COMMAND_LINE_BUDGET` (24 000 caratteri): sotto, la riga resta quella di prima. Stash
  di file scelti con `--pathspec-from-file`, sottomoduli in stage con `command_line_runs`,
  Antigravity su Windows con l'elenco dei file tagliato. Le righe di comando rimaste che crescono
  con una lista, ma corte nell'uso normale, sono in roadmap (*Bassa priorità*).
- 09/12/2026, fase 4, **l'autostash letto come git**: le decisioni aprono il repository fuori dal
  pool (`unpooled_config`, nessun processo git) e il timbro del pool guarda anche i file inclusi e
  `HEAD` per `onbranch:`; un merge che git fa su un altro ramo (il checkout di un ramo remoto, di
  una PR) legge i file `onbranch:` di quel ramo (dalla contro-revisione). Le `mergeOptions` come
  `git merge` 2.56: `split_cmdline`, abbreviazioni univoche dall'elenco delle opzioni lunghe di
  2.56, `-m`/`-F`/`-s`/`-X` anche raggruppate (`-qm`), `--` e `--end-of-options`,
  `--allow-unrelated-histories`. Solo un testo che git non sa dividere conta come rifiuto: un'opzione
  sconosciuta o ambigua, o un valore su un'opzione che non ne ha, fanno fallire anche `git merge`
  (exit 129), ma contarli come rifiuto rischierebbe di non chiedere davanti a un'opzione che
  l'elenco di CtrlGit non ha: si chiede una volta di troppo.
- 09/12/2026, fase 4, **il checkout di un ramo remoto**: decide dal repository, sul thread della
  domanda (`checkout_autostashes`, la logica di `checkout`), mai dai rami letti dalla finestra; va
  diretto in coda solo un nome che la lista della finestra, dello stesso repository, dà come ramo
  locale. Un checkout chiesto prima che la finestra abbia letto i rami passa dalla lettura sul
  thread (0 processi git senza le impostazioni), poi parte. *Finish Checking Out* passa dalla
  stessa domanda.
- 09/12/2026, fase 4, **il numero delle PR**: `ForgeProvider::number_sign` (`!` su GitLab e Azure
  DevOps, che scrive le PR `!123`; `#` su GitHub e Bitbucket) per sidebar, finestra, suggerimenti e
  messaggi; i filtri con `pull_request_matches`: `!n` e `#n` (tutti e due, su ogni servizio) sono
  quel numero o un titolo che lo contiene ("Revert #12"), `n` anche parte di un numero. La sidebar e
  la finestra mostrano la stessa lista: una MR cliccata c'è sempre, e "Showing 0 of 50" veniva dal
  segno. Righe con i pulsanti a destra: i pulsanti allocati prima, il testo tagliato con "…" e
  intero al passaggio del mouse (finestra delle PR, *Locally Ignored Files*, *Recent Repositories*);
  le altre due righe trovate, con testi limitati, sono nella voce "Revisione dell'interfaccia".
