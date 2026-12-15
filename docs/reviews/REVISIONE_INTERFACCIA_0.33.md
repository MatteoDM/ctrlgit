# Revisione dell'interfaccia della 0.33, 14/12/2026

La fase 6 di [`PIANO_0_33.md`](PIANO_0_33.md): la voce di *Media priorità* *Revisione dell'interfaccia: menu,
palette e impostazioni con gli occhi di un utente nuovo* (Matteo, 08/12/2026: "fondamentale nessuna dead road e
correttezza del tutto"), con le milestone **M4** e **M5** della specifica. È in sola lettura: nessuna riga di codice
cambia qui. Le correzioni che Matteo sceglie sono la fase 6b.

Base: `main` a `f09b4b70` (le fasi 1–5 della 0.33 unite). Dopo la 0.33 non entrano più funzionalità nuove: questa è
l'ultima occasione per cambiare ciò che si vede.

## Come è stata fatta

- **Due inventari dal codice**, fatti da due agenti, che coprono:
  - tutte le voci dei menu (barra, menu contestuali di commit, file, rami, tag, stash, sidebar, schede, barra degli
    strumenti), con file:riga, stato spento e motivo;
  - i 172 comandi della palette, le 30 scorciatoie di `keys.rs` e le 43 righe della pagina delle scorciatoie;
  - le 14 pagine delle Impostazioni riga per riga;
  - circa 60 azioni confrontate fra palette, menu, pulsanti, tooltip, guida e schede della specifica.
- **La finestra vera su Linux** (Xvfb `:99`, 1600×1000, build di debug del worktree, `CTRLGIT_CONFIG_DIR` su una
  cartella di prova):
  - un repository usa e getta con un remote, 4 rami (uno dal nome lungo), 3 tag, 2 stash e 12 commit da
    cherry-pickare;
  - un secondo repository senza remote;
  - la prima schermata senza repository.

  Le schermate sono in `~/.cache/ctrlgit-review/fase6/` (elenco in fondo).
- **La finestra vera su Windows** con `win.sh shot`, in due giri (`~/.cache/ctrlgit-review/fase6/win/` e `win2/`):
  - partenza e palette;
  - Impostazioni;
  - i quattro menu della barra;
  - i menu di commit, WIP, chip e ramo della sidebar;
  - il menu di un file non in stage;
  - la palette con "stash drop".
- **Una contro-revisione indipendente**: un agente ha guardato menu e palette senza le mie conclusioni. Ciò che ha
  trovato è nella sezione *Contro-revisione*.
- **Nessuna suite di test**: la fase non cambia codice (memoria `no-redundant-full-suites`).

**Gravità**: *alta* = l'interfaccia dice il falso su un'azione che cambia il repository, o lascia l'utente senza
strada; *media* = vicolo cieco o nome sbagliato su un percorso comune; *bassa* = incoerenza, testo, posizione.

**Misura**: *S* = meno di mezza giornata; *M* = circa un giorno; *L* = più giorni.

## Riassunto

| Area | Alta | Media | Bassa | Totale |
| :--- | ---: | ---: | ---: | ---: |
| A. Barra dei menu | 0 | 3 | 4 | 7 |
| B. Menu contestuali | 0 | 3 | 5 | 8 |
| C. Palette e scorciatoie | 0 | 3 | 5 | 8 |
| D. Impostazioni | 0 | 1 | 5 | 6 |
| E. Testi, nomi e documenti | 0 | 1 | 3 | 4 |
| F. Vicoli ciechi e disposizione | 0 | 2 | 1 | 3 |
| X. Contro-revisione (punti nuovi) | 1 | 8 | 7 | 16 |
| **Totale** | **1** | **21** | **30** | **52** |

Un punto *alto*, trovato dalla contro-revisione: **X1**, la conferma della cancellazione di un ramo remoto dal grafo
dice "origin" per qualunque remote. Nessun altro punto cambia il repository in modo diverso da come dice, e nessun
percorso resta chiuso (la palette arriva quasi ovunque). I più importanti per un utente nuovo:

- **X1.** La conferma di *Delete remote branch* nel grafo nomina il remote sbagliato, e salta le impostazioni di
  *Confirmations*.
- **F1.** La prima schermata, senza un repository: *Compare* e *Reflog* lanciano git e mostrano un errore
  ("Failed to start git process: No such file or directory"). *Terminal* si accende e non apre niente.
- **A5.** Un repository senza remote: *Pull*, *Push*, *Fetch All Remotes* e *Force Push…* restano accesi nel menu.
  Falliscono dopo con l'errore di git, mentre la palette li spegne già con il motivo.
- **C5.** Con la palette vuota, i comandi che non possono partire spariscono, senza un cenno che esistono.
- **A1.** *View* e *Help* finiscono dentro *File* sotto i 1375 e 1550 px, con la barra mezza vuota.
- **E1.** La pagina delle scorciatoie dice che Undo annulla "staging", e non lo fa.
- **B1.** Una stessa azione ha da 3 a 6 nomi fra menu e palette: *Checkout*, *Force Push*, *Apply/Pop/Drop* degli
  stash, *Reset*, *Reveal*, lo strumento di merge.
- **B5.** Il menu di 12 commit selezionati offre voci da un commit solo, senza dire quale.
- **F3.** Il minore 14 della revisione 0.31 c'è ancora a metà: dopo il cherry-pick di 12 commit la selezione resta su
  quelli vecchi, e manca un messaggio di fine.

Gli esempi della voce di roadmap:
- *View/Help* dentro *File* su una barra stretta: confermato (A1).
- Righe di testo sopra i pulsanti:
  - la barra dei rami nascosti: confermato a 700 px (F2);
  - il piede della palette: possibile con i motivi più lunghi (136 caratteri), non riprodotto con quelli provati
    (C2).
- Il minore 14 della 0.31: confermato a metà (F3).

## A. La barra dei menu

### A1. *View* e *Help* finiscono dentro *File* anche in una finestra normale

- **Dove**: `app/top_bar.rs:64-66` (`view_menu_on_bar = left_w >= ui_px(330.0)`,
  `help_menu_on_bar = left_w >= ui_px(390.0)`), `:175-184` (le due voci in fondo a *File*).
- **Prova**: Linux, 100 %, carattere 16, un repository aperto (`L03b-bar-1300…1550.png`, `L04-file-menu-1280.png`):
  - sotto circa **1550 px** *Help* lascia la barra;
  - sotto circa **1375 px** se ne va anche *View*;
  - sotto circa 1200 px sparisce il nome del repository accanto a *Repository*.

  Senza repository, a 1280 px, *Help* è già dentro *File* (`F01.png`). Su Windows, a 1920 px, la barra è intera.
- **Che cosa succede**: `left_w` è lo spazio fino alle schede *Graph/Compare/Reflog*, centrate sulla finestra, non lo
  spazio che i quattro titoli chiedono (circa 200 pt). Così *View* e *Help* si piegano con la barra ancora mezza vuota
  (`L03b-bars.png`). Un portatile con la finestra a metà schermo ha sempre il menu piegato. *Help* dentro *File* non lo
  cerca nessuno.
- **Gravità**: media. La strada è nascosta, non chiusa: la palette ha tutto.
- **Proposta**: piegare solo quando i titoli non entrano. Si misura la larghezza vera dei titoli, e il nome del
  repository e il ramo si accorciano prima dei menu. Un test e2e a 1280 e a 1024 px vuole i quattro titoli sulla
  barra. **S**.

### A2. *Keyboard Shortcuts* due volte, quattro con la barra piegata

- **Dove**: `app/top_bar.rs:878` (in *View*, apre la pagina direttamente), `:739-743` (in *Help*, attraverso
  `PaletteCommand::OpenShortcuts`).
- **Prova**: `win2/03`, `win2/04`. Con A1 il menu *File* ha *View ▸ … Keyboard Shortcuts* e *Help ▸ Keyboard
  Shortcuts*.
- **Gravità**: bassa.
- **Proposta**: lasciarlo solo in *Help*, dove le linee guida delle piattaforme mettono l'aiuto e i riferimenti (Apple
  HIG, *The menu bar*, <https://developer.apple.com/design/human-interface-guidelines/the-menu-bar>). **S**.

### A3. *Help* senza versione, guida, né "segnala un problema"

- **Dove**: `app/top_bar.rs:739-760`. *Help* ha *Keyboard Shortcuts*, *Performance Report* e *Check for Updates*. La
  versione si legge solo nel piede delle Impostazioni ("CtrlGit v0.32.0 · Schema v4", `S00.png`).
- **Che cosa succede**: chi deve dire quale versione usa, o leggere la guida, non ha una voce. Su Windows e su Linux
  non c'è il menu dell'applicazione.
- **Gravità**: bassa.
- **Proposta**: aggiungere a *Help* tre voci:
  - *About CtrlGit*: versione, git usata, cartella delle impostazioni e del log, con *Copy*;
  - *User Guide*: apre `docs/USER_GUIDE.md` del tag della versione;
  - *Report a Problem…*: apre le issue con la versione già scritta.

  Vanno anche nella palette. **M**.

### A4. Le voci di *View* che accendono e spengono non dicono se sono accese

- **Dove**: `app/top_bar.rs:823-846`. *Left Sidebar*, *Inspector Panel*, *Git Console*, *Terminal Drawer* e *Word
  Wrap* sono pulsanti semplici. *First-Parent History* e *Markdown Preview* (`:811`, `:855`) sono caselle con la
  spunta.
- **Prova**: `win2/03-crop.png`.
- **Gravità**: bassa.
- **Proposta**: tutte caselle con la spunta, come le due che lo sono già. *Terminal Drawer* riceve la sua scorciatoia
  da `keys.rs` (oggi `` Ctrl+` `` è gestito fuori, vedi C3). **S**.

### A5. Un repository senza remote: *Pull*, *Push* e *Fetch* accesi nel menu, falliscono dopo

- **Dove**: `app/top_bar.rs:241-289` (*Fetch All Remotes*, *Pull*, *Push*, *Pull From…*, *Push To…*, *Force
  Push…*), pulsanti semplici. La palette spegne gli stessi comandi con "This repository has no remote" o "HEAD is not
  on a branch".
- **Prova**:
  - `N02c.png`: tutte accese;
  - `N03s.png`: *Pull* scrive "Pull failed: Git error: There is no tracking information for the current branch…",
    il testo grezzo di git;
  - `N04s.png`: *Push* scrive "Push failed: Git error: No remote is configured; add a remote before pushing.";
  - Windows `win2/02`: la barra degli strumenti dice già *Publish*, il menu dice *Push*.
- **Che cosa succede**: il motivo arriva dopo un errore rosso, non prima. Per *Pull* è il messaggio di git, che parla
  di "tracking information" a chi non ha nemmeno un remote. È la milestone M5 (dire prima perché non si può) fuori
  dalla palette.
- **Gravità**: media.
- **Proposta**: i menu usano la stessa funzione `unavailable` della palette. Senza remote le sei voci sono spente con
  il motivo, e *Push* diventa *Publish…* come nella barra degli strumenti. **M**.

### A6. *Refresh* e *Refresh Git's View* nello stesso menu

- **Dove**: `app/top_bar.rs:330` (*Refresh Git's View*: riscrive l'indice senza la cache degli untracked e il monitor
  del file system), `:380` (*Refresh*, F5).
- **Prova**: `N02c.png`.
- **Che cosa succede**: due nomi quasi uguali per due cose molto diverse. La seconda è una riparazione che tocca
  l'indice, e lo dice solo il tooltip.
- **Gravità**: bassa.
- **Proposta**: chiamarla *Repair Git's File Status…* e spostarla vicino a *Large Repository Settings…*, nel gruppo
  della manutenzione. Stesso nome nella palette, nella nota sopra il grafo (`app/git_view.rs`) e nella scheda
  (`docs/spec/features/changes.md:642`). **S**.

### A7. Voci spente senza motivo

- **Dove**: dall'inventario, 94 su 143 `add_enabled`/`add_enabled_ui` senza un `on_disabled_hover_text` vicino (stima
  grezza: 12 righe intorno).
  - Nella barra:
    - *Redo* (`app/top_bar.rs:234`);
    - *Sparse Checkout…* senza commit (`:309`): ha solo `on_hover_text`, che egui non mostra su un widget spento;
    - *Open Recent* senza altri repository (`:143`);
    - tutto *Repository* senza un repository aperto (`:217`);
    - *Open Repository in VS Code* (`win2/02`, editor non trovato).
  - Nei menu contestuali:
    - *Stage/Unstage/Discard Selected Lines* e *Copy* nel diff (`inspector/diff_view.rs:2680`, `:2715`);
    - *Copy* nel blame (`inspector/blame_view.rs:686`);
    - *Mark as Good/Bad*, *Skip* nel bisect (`bisect_panel.rs:414`);
    - *Open in VS Code* e *Open in Diff Tool* nel menu dei file (`win2/09`).
  - Nelle Impostazioni:
    - *Test Connection*, *Copy Public Key* e le scelte di *Strict host key checking*;
    - *Refresh* dei lock LFS;
    - le schede AI con l'AI spenta.
- **Gravità**: media. È la parte di M5 che non sta nella palette.
- **Proposta**: un motivo per ogni voce spenta, preso dalla stessa funzione che la palette usa per `unavailable`. Un
  test che percorre i menu della barra e quelli di commit, file e ramo, e vuole un motivo per ogni voce spenta. **M**.

## B. I menu contestuali

### B1. Una stessa azione con molti nomi

- **Dove** (inventari, sezioni 9.2 e D):
  - **Checkout**:
    - "Checkout Branch" (`sidebar/branch_menu.rs:2013`);
    - "Checkout branch '{b}'" (`graph/canvas.rs:3418`);
    - "Check out '{local}' (tracking '{remote}')" (il menu del trascinamento, `branch_menu.rs:163`);
    - "Checkout Tag (detached)" (`sidebar/mod.rs:3757`) contro "Checkout tag '{t}' (detached HEAD)"
      (`graph/canvas.rs:1058`);
    - nella palette "Git: Switch to Branch…".
  - **Force push**, cinque nomi:
    - "Force Push Current Branch…" (palette);
    - "Force Push…" (menu e barra);
    - "Force Push branch..." (`branch_menu.rs:1996`);
    - "Force Push (with lease)" (pulsante della conferma);
    - "Replace the Remote Branch" (titolo della conferma, `app/prompt_modal.rs:2439`).
  - **Stash**:
    - Apply: "Apply '{ref}' (keep stash)", "Apply Stash (keep in list)", "Apply", "Apply Latest Stash (keep it)";
    - Pop: "Pop '{ref}' (apply & remove)", "Pop Stash (apply & delete)", "Pop", "Pop Latest Stash";
    - Drop: "Drop '{ref}' (delete stash)", "Drop Stash", "Drop";
    - "Quick stash all changes" (`app.rs:3222`) contro "Quick Stash uncommitted changes" (`graph/canvas.rs:3079`).
  - **Reset**: dal grafo "Soft (keep staged changes)" / "Mixed (keep unstaged changes)" / "Hard (discard all
    changes)" (`graph/canvas.rs:3754-3763`); dal Reflog "Soft Reset (--soft - keep changes staged)" … "Hard Reset
    (--hard - discard changes)..." (`app/reflog_view.rs:884-906`).
  - **Mostrare nel file manager**: "Reveal in File Manager" (`app/top_bar.rs:351`), "Show in File Manager"
    (`sidebar/mod.rs:4638`), "Open in Folder" (tutti i menu dei file), "Folder" (barra degli strumenti).
  - **Lo strumento di merge**: "merge tool" (palette e glossario), "Merge Editor" ("Open in Merge Editor",
    `inspector/mod.rs:1487`), "conflict editor" (`settings/appearance.rs:562`, `settings/git.rs:624`; il glossario
    lo evita).
  - **Bisect**: "Bisect: Start (the current commit is broken)" / "Start Bisect: It's Broken Here"; "Bisect: Stop and
    Go Back" / "Stop Bisect"; "Bisect: Show the Bisect View" / "Open Bisect".
  - **Copiare l'hash**: "Copy Commit Hash (SHA)" (`graph/canvas.rs:3958`) contro "Copy Commit Hash".
  - **Mostrare nel grafo**: "Show in Graph", "View in Commit Graph", "Select Commit in Graph".
  - **Tag**: "Delete Tag" contro "Delete tag '{t}' (local)"; "Export Tag as Archive..." contro "Export Archive
    (.zip/.tar.gz)...".
  - **Fetch**: "Fetch All Remotes" (menu) contro "Fetch All" (freccia di *Fetch*).
  - **LFS**: "Lock (Git LFS)" e "Lock LFS File"; "Manage LFS Locks..." e "Git LFS: View Locked Files…".
- **Prova**: `win2/05`–`09`, `L13c.png`, `L14c.png`.
- **Che cosa succede**: chi cerca nella palette o nella guida il nome visto in un menu non lo trova. La guida e le
  schede della specifica usano spesso un terzo nome. Il glossario non ha una tabella dei nomi delle azioni.
- **Gravità**: media.
- **Proposta**: una tabella "un'azione, un nome" nel glossario (`docs/spec/glossary.md`) e i nomi in costanti di un
  modulo `labels`, usate da menu, palette e guida. Poi il test che la voce di roadmap chiede: due voci di menu o
  palette che chiamano la stessa azione con nomi diversi fanno fallire un test. È il lavoro più grande della
  revisione:
  - in 6b i gruppi più visti: checkout, force push, stash, reset, file manager, merge tool (**M**);
  - il resto in roadmap (**L**).

### B2. Maiuscole, puntini e colori: tre regole non scritte

- **Dove** (inventari, 9.3, 9.4 ed E49):
  - **Maiuscole**: Title Case e Sentence case nello stesso menu.
    - Commit: "Edit commit message...", "Interactive rebase from here..." accanto a "Autosquash Rebase from Here…".
    - WIP: "Stage all changes", "Quick Stash uncommitted changes" accanto a "Export Working Changes as Patch...".
    - Chip dei tag: "Checkout tag", "Copy tag name" accanto a "View Tag Details...".
    - "Clear all stashes" nella sidebar (`L14c.png`).
    - "Pull (merge)" nel menu (`ctrlgit-core/src/ops/remote.rs:180-183`), "Git: Pull (Merge)" nella palette.
  - **Puntini**:
    - "…" (U+2026) e "..." anche nello stesso menu;
    - sottomenu con i puntini: "Reset current branch to this...", "Stashes...", "Git LFS...", "Reset to this
      Entry...";
    - voci che chiedono conferma senza puntini: "Delete Tag", "Drop Stash", "Delete Remote Branch", "Hard (discard
      all changes)", "Force Push (with lease) …" nel menu del trascinamento.
  - **Rosso del pericolo**:
    - "Delete Tag" non è rosso, "Delete Tag from Remote..." sì (`L13c.png`);
    - "Delete Branch" non è rosso nella sidebar, "Delete branch '{b}'" lo è nel grafo.
- **Gravità**: bassa.
- **Proposta**: tre regole scritte in `docs/spec/code-rules.md`, che seguono le linee guida delle piattaforme
  (Microsoft, *Menus*, <https://learn.microsoft.com/en-us/windows/win32/uxguide/cmd-menus>: i puntini solo se serve
  altro input prima dell'azione):
  - Title Case;
  - "…" solo se segue una finestra o una conferma, mai sui sottomenu;
  - rosso per ciò che chiede una conferma di pericolo.

  Un test legge i testi dalle costanti di B1 e li controlla. In 6b le stesse voci di B1 (**S** in più); il resto con
  B1 in roadmap.

### B3. Voci che dicono un'altra cosa da quella che fanno

- **Dove**:
  - **"Copy Commit Message"** copia solo il soggetto (`graph/canvas.rs:3962` → `CopySubject`; lo stato scrive
    "Copied commit message", `app/graph_tab.rs:1656`).
  - **"Copy Relative Path" di un sottomodulo** manda `SidebarAction::CopyBranchName(path)`
    (`sidebar/mod.rs:4661-4667`). Lo stato scrive "Copied branch name: {path}" (`app/actions.rs:372`).
  - **"Reset Column Widths"** riaccende anche le colonne spente (`graph/canvas.rs:2577`).
  - **"Quick Stash uncommitted changes"** prende anche i file untracked. Lo dice solo il tooltip
    (`graph/canvas.rs:3079`).
  - **"View Diff in Stage"** seleziona il commit e apre il suo primo file (`graph/canvas.rs:3577`,
    `app/graph_tab.rs:1392`). In git *stage* vuol dire l'indice.
  - **"Edit in CtrlGit"** e **"Open in {editor}"**, dal menu dei file di un commit, aprono il file del working tree,
    non la versione mostrata, anche per un file che il commit cancella (`inspector/file_tree.rs:727-735`).
  - **"Git: Export Repository / Commit as Archive (.zip / .tar.gz)…"** nella palette parte sempre dal ramo attivo
    (`app/actions.rs:2035-2041`), non da un commit scelto.
- **Gravità**: media. Copiare un messaggio intero e incollarne una riga sola è un errore che si scopre tardi.
- **Proposta**, **S** in tutto:
  - "Copy Commit Message" copia il messaggio intero; accanto c'è "Copy Subject";
  - il sottomodulo manda un'azione `CopyPath`;
  - "Reset Column Widths" fa solo quello, oppure si chiama "Reset Columns";
  - "Quick Stash (Include Untracked)";
  - "Open First Changed File";
  - dal commit, "Open This Version" (sola lettura) e "Edit Working-Tree File" con nomi distinti;
  - nella palette, "Git: Export Current Branch as Archive…", oppure il commit selezionato quando c'è.

### B4. Voci che cancellano senza chiedere

- **Dove**:
  - **"Delete Category"** (`sidebar/mod.rs:1165`, `:1931`): toglie il gruppo di repository subito, senza domanda e
    senza Undo;
  - **"Prune Stale Branches ('origin')"** (`sidebar/mod.rs:2832`, `app/actions.rs:440`, `L12.png`): parte subito;
  - nelle Impostazioni: *Remove* di un server, *Clear Token* e *Forget Host*, senza conferma.
- **Gravità**: bassa.
  - La categoria si ricrea a mano.
  - I rami remoti potati tornano con un fetch, se esistono ancora sul remote.
  - Il token cancellato va invece ricreato sul servizio.
- **Proposta**, **S**:
  - *Delete Category…* chiede, se il gruppo non è vuoto, e dice dove vanno i repository;
  - *Clear Token…* e *Remove…* chiedono;
  - *Prune* resta senza domanda, come `git remote prune`, ma dice nello stato quanti rami ha tolto.

### B5. Il menu di più commit selezionati offre voci da un commit solo

- **Dove**: `graph/canvas.rs:3570-3970`. Con 12 commit selezionati il menu ha *Checkout Commit*, *Merge into 'main'*,
  *Rebase*, *Reset current branch to this…*, *Compare with HEAD*, *Copy Commit Hash* e *Copy Commit Message*
  (`L08-menu-12.png`).
- **Che cosa succede**: il menu non dice su quale dei 12 agiscono: è quello cliccato col destro, che può non essere il
  primo né l'ultimo. Chi sceglie *Reset* con 12 righe blu fa un reset su un commit che non ha scelto davvero.
- **Gravità**: media.
- **Proposta**:
  - con più commit, le voci da un commit solo spariscono, oppure dicono il commit: "Reset current branch to
    fa02c55…";
  - le voci per più commit restano in cima: *Cherry-Pick*, *Revert*, *Squash*, *Copy Hashes*;
  - un test e2e lo controlla.

  **S**.

### B6. Voci al posto sbagliato

- **Dove**:
  - un sottomenu *Stashes...* su ogni riga di commit (`graph/canvas.rs:3874`): fa lo stash del working tree e dà
    apply o pop di qualunque stash, e non ha a che fare con quel commit;
  - il menu di una riga di pull request ha voci di tutta la lista: "Browse All…", "Refresh…", "… & Cloud Settings…"
    (`sidebar/mod.rs:3378-3406`);
  - "Prune Worktrees" sta nel menu di una riga di worktree (`sidebar/mod.rs:4718`);
  - "Reset current branch to this..." compare anche con HEAD staccato, quando non c'è un ramo attivo;
  - "Hide … in Graph (Mute)", l'azione più rara, è la **prima** voce dei menu di tag e stash (`L13c.png`,
    `L14c.png`);
  - due separatori di fila (`graph/canvas.rs:3133/3151`, `:3934/3936`);
  - *Local Ignore* e *Git LFS...* agiscono sul solo file cliccato, mentre il menu dice "{n} Selected Files"
    (`inspector/mod.rs:3880-4000`).
- **Gravità**: bassa.
- **Proposta**, **S** in tutto:
  - *Stashes* solo sulla riga WIP;
  - le voci della lista nell'intestazione della sezione;
  - *Prune Worktrees* nell'intestazione WORKTREES;
  - *Reset* spento con HEAD staccato, con il motivo;
  - *Hide* in fondo;
  - i separatori uniti;
  - *Local Ignore* e *LFS* su tutta la selezione, o spenti con il motivo.

### B7. Dove il clic destro non dà niente

- **Dove**: le schede dei repository (`app/repo_tab_bar.rs`: nessun menu), l'editor, lo strumento di merge,
  l'anteprima Markdown, le intestazioni delle sezioni della sidebar tranne LOCAL.
- **Gravità**: bassa. La strada c'è altrove.
- **Proposta**: un menu sulle schede dei repository: *Close*, *Close Others*, *Close to the Right*, *Reveal in File
  Manager*, *Copy Path*, *Open in Terminal*. Le schede sono il primo posto dove si clicca col destro. Il resto
  (editor, intestazioni) va in roadmap. **S** per le schede.

### B8. *Delete Tag from Remote…* solo se un remote si chiama `origin`

- **Dove**: `sidebar/mod.rs:3882`, `graph/canvas.rs:1163`. Un tag che esiste solo sul remote riceve la voce solo se
  uno dei remote ha proprio il nome `origin`.
- **Gravità**: bassa.
- **Proposta**: usare i remote che hanno il tag, come fa la fase 4 per i tag (`tag.remote_presence`). **S**.

## C. Palette e scorciatoie

### C1. Comandi che mancano nella palette (M4)

- **Prova**: Windows `win2/12`. "stash drop" dà "No matching results", "0 commands".
- **Dove**:
  - le 20 schede di M4 in `docs/spec/roadmap.md`;
  - tre pagine delle Impostazioni senza un comando *Preferences:*: *General*, *Graph View*, *Editor & Line
    Endings*;
  - *Quick Stash* senza comando.
- **Gravità**: media. È una milestone già pianificata, non un difetto nuovo.
- **Proposta**:
  - M4 per intero in roadmap, come milestone sua (**L**);
  - in 6b i comandi delle azioni che cancellano o riscrivono e che oggi si raggiungono solo col mouse (drop dello
    stash, delete del tag), più i tre *Preferences:* che mancano (**M**).

### C2. Il piede della palette e una riga con un motivo lungo

- **Dove**: `modals/command_palette.rs:1993-2016`:
  - il motivo è un'etichetta senza limite a sinistra, e il conto sta a destra in un `right_to_left` nella stessa
    riga, a `size(11.0)` fissa, in una finestra larga al più 680 px (`:1819-1821`);
  - il motivo più lungo ha 136 caratteri (`:1175`);
  - "1 commands" e "1 items" senza singolare;
  - il conto conta anche le righe spente;
  - una riga spenta nasconde la sua scorciatoia e il suo stato On/Off (`:2088-2104`).
- **Prova**: `L06-palette-reason-700.png`. A 700 px il motivo di *Fast-forward* entra accanto a "1 commands". Il
  titolo del comando, sopra, è tagliato in "Git: Fast-forward Branc…" perché il motivo prende la riga. Su Windows a
  1920 px tutto è in ordine (`win/03`).
- **Gravità**: bassa. Il piede coperto non si è visto, ma il codice lo permette; il titolo tagliato si vede.
- **Proposta**, **S**:
  - il piede misura il conto prima e dà al motivo solo il resto, troncato con il tooltip intero;
  - la dimensione viene dal tema;
  - "1 command";
  - nella riga il titolo e la scorciatoia hanno la precedenza sul motivo.

### C3. Tasti scritti a mano fuori da `keys.rs`

- **Dove**:
  - fuori da `keys.rs`, quindi assenti dalle etichette e dal test dei doppioni (`no_two_shortcuts_share_keys`,
    `keys.rs:231-239`): `` Ctrl+` `` (`app/shortcuts.rs:371`), Ctrl+Shift+Z (`:335`), Ctrl+= (`:351`), F7/Shift+F7,
    Space, G/B/S del bisect (`bisect_panel.rs:84-101`), le lettere dell'editor del rebase
    (`rebase_editor.rs:835-883`);
  - `app/top_bar.rs:160` `.shortcut_text("Esc")`;
  - "Clear Selection (Esc)" (`sidebar/mod.rs:428`) e "Deselect (Esc)" (`inspector/diff_view.rs:2736`);
  - "Ctrl" scritto a mano anche su macOS: `settings/shortcuts.rs:87`, `:105`, `:147`, `:160`, `:261`, `:273`;
    `inspector/mod.rs:3014`; `settings/appearance.rs:159`; `sidebar/mod.rs:4246`;
  - il commento a `app/top_bar.rs:438` dice Alt+Up, il tasto è Alt+Left (`keys.rs:117`).
- **Gravità**: bassa.
- **Proposta**: ogni tasto è un `Shortcut` e ogni testo con un tasto lo prende da lì (la regola c'è già). Un test
  cerca "Ctrl+" nei letterali di `ctrlgit-ui` fuori da `keys.rs`. **S**.

### C4. Doppioni e significati multipli delle scorciatoie

- **Dove**:
  - **Ctrl+T e Ctrl+O** aprono la stessa finestra di scelta della cartella (`app/shortcuts.rs:257` e `:316`). La
    pagina chiama Ctrl+T "New / Close Repository Tab".
  - **Ctrl+W** chiude prima la vista del file (`app/shortcuts.rs:243-244`). Menu, palette e pagina lo chiamano "Close
    Repository Tab".
  - **Alt+Left** ha tre o quattro significati: torna al repository padre, indietro nell'anteprima Markdown, chiude lo
    strumento di merge, esce dalle Impostazioni. La pagina lo mostra due volte (righe 22 e 25).
  - **Ctrl+F** è su due comandi della palette ("View: Find in Graph" e "Edit: Find in the File Shown") e su *View →
    Find in Graph* (`app/top_bar.rs:801`). Con un file aperto fa il secondo.
  - **Le scorciatoie che i menu non mostrano**: Ctrl+T, Ctrl+Tab, Ctrl+H (*Reflog*), Ctrl+Enter (*Commit*). *Quit*
    non ha una scorciatoia (Ctrl+Q su Linux e Windows).
- **Gravità**: bassa.
- **Proposta**, **S**:
  - Ctrl+T apre una scheda vuota (la prima schermata), come dice la pagina;
  - Ctrl+W ha un nome solo: "Close" (la vista o la scheda);
  - una riga per tasto nella pagina, con i suoi contesti;
  - *File*: *New Tab* (Ctrl+T) e *Quit* (Ctrl+Q fuori da macOS); *View*: *Reflog* (Ctrl+H) e *Terminal Drawer*
    (`` Ctrl+` ``).

### C5. Con la palette vuota i comandi che non possono partire spariscono

- **Dove**: `modals/command_palette.rs:1621-1624`, `.filter(|row| row.unavailable.is_none())` quando non si è scritto
  niente.
- **Che cosa succede**: in un repository vuoto o senza remote la palette aperta mostra una lista corta. Chi la apre
  per scoprire che cosa fa CtrlGit non vede *Push* né *Fetch*, e non sa perché. Il motivo si vede solo se si scrive il
  nome giusto. Il primo comando della lista è "Git: Amend Last Commit…" (`win/03`).
- **Gravità**: media. È il cuore di M5: dire perché un comando non può partire, invece di nasconderlo.
- **Proposta**: anche senza testo, le righe spente restano, in fondo, con il motivo. Oppure una riga "N more
  commands can't run here: type to see why". Sopra, i comandi usati di recente. **S**.

### C6. macOS: ⌘H e ⌘Tab sono del sistema

- **Dove**: `keys.rs:107` (`Shortcut::Reflog => (&[Command], "H")`); *NextTab* accetta anche `command` + Tab.
- **Che cosa succede**: su macOS ⌘H nasconde l'applicazione e ⌘Tab passa a un'altra applicazione: il sistema li
  prende prima di CtrlGit. *Non provato su un Mac.*
- **Gravità**: media su macOS (la scheda *Reflog* non ha più una scorciatoia che funzioni), nulla altrove.
- **Proposta**: su macOS il Reflog prende ⌘Y, come la cronologia di molte applicazioni del Mac, oppure ⌘⇧H. Le
  schede usano ⌃Tab. Da provare su un Mac prima della release. **S**.

### C7. Scorciatoie che passano sotto i dialoghi, e nessuna nel terminale

- **Dove**: `app/shortcuts.rs:348-415`, `:478-480`.
  - F5, Ctrl+B, Ctrl+Shift+B, Ctrl+J e lo zoom agiscono anche sotto un dialogo e mentre si scrive.
  - Alt+Z ignora i dialoghi sopra (`:378-391`).
  - Dentro il terminale **nessuna** scorciatoia globale funziona (`terminal.rs:178-199`), mentre la pagina le chiama
    "Global".
- **Gravità**: bassa.
- **Proposta**: una regola sola per le scorciatoie globali sotto un dialogo (aspettano, come Ctrl+H, Ctrl+, e Undo).
  Nel terminale passano almeno Ctrl+Shift+P e `` Ctrl+` `` per uscirne. La pagina dice "Global (not in the
  terminal)". **S**.

### C8. Gruppi e titoli della palette

- **Dove** (inventario palette, E4–E11):
  - "Preferences: Open Settings" chiude anche le Impostazioni (`app/actions.rs:1846-1851`); gli altri comandi così
    dicono "Toggle";
  - un motivo cita "Git: Retry Without Hooks", ma il comando si chiama "Git: Push Without Hooks"
    (`modals/command_palette.rs:1084`, `:622-632`);
  - *Reveal*, *System Terminal* ed *External Editor* stanno in "File:" nella palette e in *Repository* nei menu;
  - "Git LFS: Open Git LFS Settings…" è l'unico comando delle Impostazioni fuori da "Preferences:";
  - "Preferences: Confirmations (Discard to the Recycle Bin)" usa la parola di Windows su ogni sistema (`:765`);
  - "Type a command to run..." con i tre punti ASCII;
  - *Range-Diff with Upstream* con un upstream sparito non fa niente e non dice niente (`app/actions.rs:1193-1194`,
    `:2196-2204`).
- **Gravità**: bassa.
- **Proposta**: i gruppi seguono i menu (*Repository:* per ciò che è in *Repository*); titoli e motivi dalle costanti
  di B1; il motivo di *Range-Diff* esclude l'upstream sparito. **S**.

## D. Le Impostazioni

Le pagine sono **14**, non 12 come dicevano il piano e la roadmap: *General*, *Appearance*, *Git & Identity*, *Cloud &
Forge Integrations*, *SSH*, *Graph View*, *Submodules & Worktrees*, *Git LFS*, *Diff & Blame*, *Editor & Line Endings*,
*External Tools*, *Confirmations*, *AI Assistant* e *Shortcuts (Cheat Sheet)* (`settings/mod.rs:86-102`; `S00`–`S13`).

### D1. Nomi tagliati nella colonna

- **Prova**: "Cloud & Forge Integra…" e "Submodules & Worktr…" a 1600 px su Linux (`S00.png`) e a 1920 px su Windows
  (`win/04`). La colonna prende la larghezza della sidebar del repository (`app.rs:5620-5640`).
- **Gravità**: bassa.
- **Proposta**: la colonna delle Impostazioni ha una larghezza sua, misurata sul nome più lungo, oppure nomi più
  corti: *Cloud & Forges*, *Submodules & Worktrees*. **S**.

### D2. Impostazioni doppie, nella pagina sbagliata, o che non ci sono

- **Dove**:
  - **Doppie**:
    - `ctrlgit.conflicts.fillWindow` e `ctrlgit.diff.hideSidebar` hanno due righe ciascuna, in *Appearance* e in
      *Diff & Blame* (`settings/appearance.rs:198-209`, `:565-576`), con maiuscole e descrizioni diverse;
    - *Export…*/*Import…* nel piede e *Export Settings to File…*/*Import Settings from File…* in *General*
      (`settings/mod.rs:982-990`, `settings/general.rs:531-538`);
    - *Add SSH Key to {service}* in *Cloud & Forge Integrations* e in *SSH*. La chiave si genera con *Generate SSH
      Key…* in una pagina e con *Generate New Key…* nell'altra (`settings/ssh.rs:483`, `:813`);
    - *Download Them* e *Pull LFS Files* fanno la stessa cosa (`settings/lfs.rs:162`, `:232`).
  - **Al posto sbagliato**:
    - *Confirmations* ha *Move discarded files to the Trash*, che non è una conferma (`M_S09.png`);
    - *Git & Identity* ha Credentials, Hooks, Trusted Repositories, Stacked Branches e tutta *Large Repositories*
      (`app/large_repo.rs:221`). La sua descrizione promette "branch naming conventions", che non esistono
      (`settings/mod.rs:113`);
    - l'editor esterno è in *External Tools*, mentre *Editor & Line Endings* parla di caratteri e fine riga.
  - **Che non c'è**: la scelta della freccia di *Fetch* (Fetch, Fetch All, Pull rebase, Pull ff-only) si salva in
    `ctrlgit.toolbar.fetchAction`, ma non è in nessuna pagina (`docs/spec/features/settings.md:666`, "not shown"). La
    freccia non offre *Pull (merge)*.
- **Gravità**: bassa.
- **Proposta**, **M**:
  - una riga sola per impostazione: lo strumento di merge in una sezione *Merge Tool* di *Diff & Blame*, rinominata
    *Diff, Blame & Merge*;
  - *Export/Import* solo nel piede;
  - le chiavi SSH solo in *SSH*, con un collegamento da *Cloud & Forge*;
  - un solo pulsante LFS;
  - *Move discarded files to the Trash*, *Large Repositories* e la scelta di *Fetch* (con *Pull (merge)*) in
    *General*;
  - *Git & Identity* dice ciò che contiene.

### D3. La pagina *Shortcuts (Cheat Sheet)*

- **Dove**: `settings/shortcuts.rs`. Vedi E1 per Undo, C3 e C4 per i tasti. In più:
  - la pagina ha quattro nomi: "Shortcuts (Cheat Sheet)", "Keyboard Shortcuts" (menu), "Keyboard & Navigation
    Shortcuts" (intestazione), "Settings → Shortcuts" (README);
  - "Toggle Reflog Timeline" chiama in un terzo modo la scheda *Reflog* (il glossario dice *Reflog Explorer*);
  - "Repository Management" (`:51`) è una parola che il glossario evita;
  - "Up / Down" e "↑ / ↓", "Escape" e "Esc" sono mescolati; "center diff preview" non è un nome dell'interfaccia.
- **Gravità**: bassa.
- **Proposta**: la pagina si chiama *Keyboard Shortcuts* come la voce, con i nomi della tabella di B1. **S**.

### D4. Chiavi di configurazione in alcune descrizioni sì, in altre no

- **Dove**: "(ctrlgit.forge.pullRequests)", "(ctrlgit.ai.enabled)", "(ctrlgit.submodules.statusIntervalSeconds)"
  compaiono in alcune descrizioni (`S03`, `S06`, `S12`). Le altre impostazioni non le mostrano.
- **Gravità**: bassa.
- **Proposta**: la chiave in un tooltip, uguale per tutte, mai dentro la frase. **S**.

### D5. Descrizioni che non dicono il vero, e rimandi a posti che non ci sono

- **Dove** (inventario palette, E30–E32):
  - **Descrizioni**:
    - "Show Date Column … relative or formatted": le date relative non ci sono;
    - "Interface Zoom … at startup": lo zoom vale subito;
    - "Pull with autostash … before rebase": vale anche per il merge;
    - "Git Action Bar … below the main toolbar";
    - "Preview / Source switch" dell'anteprima Markdown;
    - il limite del diff per l'AI: "It goes with no confirmation".
  - **Rimandi**:
    - "(Editor → Font size)" (`settings/appearance.rs:181`, ripetuto nella guida);
    - "Check Out Pull Request" (`settings/integrations.rs:903`);
    - "(Git LFS… → Lock LFS File)" (`settings/lfs.rs:381`);
    - "(Remotes → Add Remote…)" (`app/branch_tools.rs:48`), mentre la sidebar dice REMOTE e "+ Add";
    - "Help > Check for Updates" (`settings/general.rs:381`);
    - sette testi con "Settings > …" (`ctrlgit-core/src/ai.rs:474`, `:1496`, `:1984`; `inspector/mod.rs:2618`,
      `:3032`, `:3036`; `app/prompt_modal.rs:2796`);
    - "untick GPG Sign" (`inspector/mod.rs:3036`), ma la casella si chiama *Sign* (`:2686`).
  - **La ricerca** delle Impostazioni non guarda *Cloud & Forge Integrations*, *SSH*, *Git LFS* e *Shortcuts*
    (`settings/mod.rs:1291-1313`).
- **Gravità**: media. Un rimando a un posto che non c'è è un vicolo cieco scritto.
- **Proposta**, **M**:
  - le descrizioni dicono ciò che il codice fa;
  - i rimandi usano "Settings → Page → Card" con i nomi veri, da costanti, e un test li confronta con i titoli delle
    pagine;
  - la ricerca copre le 14 pagine.

### D6. La finestra di preferenze morta

- **Dove**: `modals/preferences.rs` ("CtrlGit Preferences") ripete righe delle Impostazioni. Si disegna a ogni frame
  (`app.rs:5862`) ma si apre solo nei test (`app.rs:6940`).
- **Gravità**: bassa. Non si vede: è codice morto da togliere, con il lavoro che fa a ogni frame.
- **Proposta**: toglierla, con i suoi test. **S**.

## E. Testi, nomi e documenti

### E1. Undo descritto in tre modi, uno falso

- **Dove**:
  - `settings/shortcuts.rs:99`: "Revert the most recent staging, commit, or branch action";
  - tooltip del pulsante e della voce: "Undo the last commit, reset or checkout" (`app.rs:3039`,
    `app/top_bar.rs:223`);
  - la guida, `docs/USER_GUIDE.md:45`, dà un terzo elenco;
  - quello che Undo fa davvero (`ctrlgit-core/src/ops/undo.rs:490-503`): commit, amend, reset, checkout, drop dello
    stash.
- **Che cosa succede**:
  - la pagina delle scorciatoie promette l'annullamento dello *staging*, che non c'è;
  - usa *revert*, che in git è un'altra operazione (un commit nuovo che inverte);
  - il tooltip dimentica amend e drop.

  Chi mette in stage per sbaglio e preme Ctrl+Z annulla invece l'ultimo commit o checkout. Il dialogo di Undo lo dice
  prima di farlo, e questo evita il danno.
- **Gravità**: media.
- **Proposta**: una sola frase, dalla scheda `undo` della specifica, in una costante: "Undo the last commit, amend,
  reset, checkout or stash drop". **S**.

### E2. Parole che il glossario evita, e piccole incoerenze

- **Dove**:
  - nel README "Toggle Diagnostic Console" e "Repository Management";
  - la guida dà solo `` Ctrl+` `` per la console (`docs/USER_GUIDE.md:561`), mentre etichette e `keys.rs` dicono
    Ctrl+J;
  - la scheda della sidebar "Git Refs" (il glossario e `product.md` dicono *Refs*);
  - "Hide… (Mute)" e "Show All (Unmute All)": due parole per una cosa;
  - "Repository manager" (il tooltip del nome del repository, `app/top_bar.rs:502`, apre la vista *Repositories*
    della sidebar) e "Repository Management" (la finestra di Ctrl+Shift+O): due cose diverse con nomi quasi uguali;
  - "Copy Link" (`inspector/commit_info.rs:274`), "Git: Copy Link of Commit on Its Service" (palette), "Copy Commit
    Link" (guida).
- **Gravità**: bassa.
- **Proposta**:
  - le parole del glossario;
  - *Hide/Show* senza *(Mute)*, con *mute* solo come sinonimo di ricerca nella palette;
  - la finestra si chiama *Repositories* (Open, Clone, Init); il tooltip del nome dice "Show the repository list".

  **S**.

### E3. Il dialogo di fiducia elenca un URL relativo fra i comandi

- **Prova**: `L01-trust-relative-remote.png`. "Trust This Repository?" mette `remote.origin.url ../remote.git` fra le
  impostazioni che fanno partire un comando.
- **Dove**: `ctrlgit-core/src/trust.rs:1609`. È voluto: un URL che non è http, ssh o git può far partire un helper.
- **Gravità**: bassa.
- **Proposta**: accanto alla riga, una frase che dice perché: "a path or an unknown scheme can make git run a
  program". **S**.

### E4. I documenti non coincidono con il codice

- **Dove**:
  - `docs/spec/features/settings.md:182` dice "Schema v3" (il codice è a 4, `ctrlgit-core/src/config.rs:14`). Conta
    44 righe di scorciatoie (sono 43), e dice che la ricerca guarda ogni pagina (D5);
  - la guida porta a "Settings → General → **Startup**" (la scheda è *Startup & Updates*), "General → clone folder"
    (la riga è *Default clone directory*) e "Settings → Git Worktrees Storage" (manca la pagina). Dice anche che
    "each option is a switch";
  - due titoli della palette nelle schede: `docs/spec/features/app.md:406` "*Git: Create Branch…*" (il codice dice
    "Git: Create New Branch…"); `docs/spec/features/changes.md:642` "*Git: Refresh Git's View…*";
  - `docs/spec/product.md` descrive la barra in alto con "File and Repository menus" e le schede "Graph, Compare",
    senza *View*, *Help* e *Reflog*;
  - il piano e la roadmap dicevano 12 pagine delle Impostazioni (corretto con questa fase).
- **Gravità**: bassa.
- **Proposta**: correggerli in 6b insieme al codice che cambia; il numero delle pagine è già corretto qui. **S**.

## F. Vicoli ciechi e disposizione

### F1. La prima schermata: *Compare* e *Reflog* lanciano git senza un repository

- **Prova** (`F01.png`, `F234.png`, `F05s.png`, Linux, configurazione nuova):
  - *Compare* mostra "Could not compare 'HEAD~1' with 'HEAD' — Git error: Failed to start git process: No such file
    or directory (os error 2)" con un pulsante *Try Again*, e lo stato in rosso;
  - *Reflog* scrive "No reflog entries found for this reference." e insieme "Failed to load reflog: Git error: Failed
    to start git process…";
  - *Git Console* arriva a 4 errori;
  - *Terminal* in basso si accende e non apre niente;
  - i pulsanti spenti della barra degli strumenti non dicono perché.
- **Dove**: `app/compare_view.rs:778` (`start_compare`), `app/reflog_view.rs:288`. Partono senza controllare che ci
  sia un repository.
- **Che cosa succede**: è la prima cosa che vede chi installa CtrlGit. Un errore di git che parla di file mancanti, e
  un *Try Again* che non può riuscire.
- **Gravità**: media.
- **Proposta**:
  - senza repository, *Compare* e *Reflog* mostrano lo stesso stato vuoto della scheda *Graph* ("No repository open"
    con i tre pulsanti) e non lanciano git;
  - *Terminal* è spento con il motivo;
  - un test e2e parte senza repository, clicca le tre schede e vuole zero processi git.

  **S**.

### F2. La barra dei rami nascosti a 700 px

- **Dove**: `app.rs:5549-5585`.
- **Prova**: `L05-hidden-banner-700.png`. Il testo "…all stashes" passa sotto il pulsante *Show All (Unmute All)*. Il
  carattere `\u{E220}` nel testo e l'icona dipinta danno **due** occhi. A 800 e 1000 px entra appena (`L05-…800`,
  `…1000`).
- **Gravità**: bassa.
- **Proposta**:
  - il pulsante si misura per primo, il testo prende il resto e si tronca con il tooltip intero;
  - una sola icona;
  - *Show All*.

  **S**.

### F3. Il minore 14 della 0.31: dopo il cherry-pick la selezione resta sui commit vecchi

- **Prova**: `L07`–`L10`. 12 commit di `series` selezionati, *Cherry-Pick 12 commit(s)…*, la finestra *Interactive
  Cherry-Pick*, *Start Cherry-Pick*. I 12 commit arrivano su `main`. Ma:
  - la selezione resta sui 12 commit del ramo `series`;
  - l'ispettore dice ancora "12 Commits Selected";
  - nessun messaggio di fine nella barra di stato.

  Metà del minore è chiusa: `rev-list --no-walk=unsorted --min-parents=2` gira una volta sola (`app.log`).
- **Gravità**: media. Chi fa un secondo clic destro sulla selezione agisce di nuovo sui commit di partenza.
- **Proposta**:
  - alla fine, la selezione passa ai commit nuovi su `main`, o si svuota;
  - lo stato dice "Cherry-picked 12 commits onto main";
  - un test e2e.

  **S**.

## Contro-revisione

Un agente ha letto da solo menu, palette e scorciatoie, senza questo documento, e ha scritto 32 punti: 3 alti, 17
medi e 12 bassi.

Ne ritrova indipendentemente 16 già qui sopra:
- A5, con in più *Push To…* e *Force Push…* con HEAD staccato;
- A2, con in più la pagina filtrata e vuota aperta da *View*;
- A7, B1, B2, B3, B4, B6, B8;
- C1, C3, C4, C7, C8;
- E1 ed E2.

I punti nuovi sono X1–X16 qui sotto. Li ho verificati nel codice (file:riga); la gravità è la mia, e dove è diversa
da quella della contro-revisione lo dico.

### X1. Il grafo cancella un ramo remoto dicendo "origin" anche quando è un altro remote (alta)

- **Dove**: `app/prompt_modal.rs:4863`, "Are you sure you want to delete branch '{}' on the remote origin server?",
  per qualunque remote. Lo aprono il chip del ramo remoto (`graph/canvas.rs:910`) e il menu del commit (`:3497`).
  La stessa voce nella sidebar passa da `request_destructive` (`app/actions.rs:217-224`), con un altro testo
  (`app/prompt_modal.rs:1611`) e con le impostazioni di *Confirmations*.
- **Che cosa succede**: chi cancella `upstream/feature`, il ramo del progetto condiviso, legge che il ramo va via da
  *origin*. Il ramo giusto viene cancellato, ma la conferma dice il falso proprio sull'azione che nessuno può
  annullare per gli altri. Il testo è già nella riga *Differs* di `docs/spec/features/branch.md:433`; i due dialoghi
  diversi no.
- **Gravità**: alta (l'interfaccia dice il falso su un'azione che cambia un remote).
- **Proposta**: il grafo usa `DestructiveAction::DeleteRemoteBranches`, come la sidebar; il dialogo vecchio si
  toglie. Un test e2e con un remote `upstream`. **S**.

### X2. Il pericolo segnato e confermato in modi diversi per la stessa azione (media; alta per la contro-revisione)

- **Dove**:
  - *Delete Branch* è normale nella sidebar (`sidebar/branch_menu.rs:2180`) e rosso nel grafo
    (`graph/canvas.rs:3422`, `:1005`). Tutti e tre fanno `git branch -d` senza domanda (`app.rs:4782`), che chiede
    solo se il ramo non è unito. Gli stessi rami scelti nella sidebar e cancellati con *Delete* chiedono prima
    (`app/actions.rs:228-229`).
  - *Discard Changes...* è normale (`inspector/mod.rs:1898`), *Discard all changes...* è rosso
    (`graph/canvas.rs:3146`).
  - Sono normali anche se cancellano: *Delete This Submodule…* (`sidebar/mod.rs:4633`), *Discard Submodule
    Changes…* (`:4556`), *Remove Remote...* (`:2845`), *Clear all stashes* (`:4310`).
- **Gravità**: media. `git branch -d` rifiuta da sé un ramo non unito; il danno è l'abitudine sbagliata che insegna
  il colore.
- **Proposta**: un aiuto `danger_item(ui, label)` per ogni voce che cancella o scarta: rossa, e sempre attraverso
  `request_destructive`. Va con la regola del rosso di B2. **M**.

### X3. Il menu del commit comincia dalle cancellazioni, e i chip cancellano altri oggetti (media; alta per la contro-revisione)

- **Dove**: `graph/canvas.rs:3355-3540`.
  - Su un commit con stash, rami e tag, il menu comincia con il *Drop* dello stash, *Delete branch* di ogni ramo,
    *Delete all local branches…*, *Delete remote branch…*, *Delete tag* e *Delete tag from remote…*.
  - Tutto questo viene prima di *View Diff*, *Checkout Commit* ed *Edit commit message*.
  - Il menu di un **tag** finisce con "Delete local branch '…'" per ogni ramo dello stesso commit
    (`delete_local_branches_items`, `:1118`).
  - Il menu di un **ramo remoto** aggiunge le cancellazioni di rami locali e tag (`:913-950`).
- **Gravità**: media. Le cancellazioni chiedono (tranne `branch -d`, X2), ma il menu più usato dell'app si apre con
  una colonna rossa in alto.
- **Proposta**:
  - nel menu del commit, prima le azioni di ogni giorno (diff, checkout, nuovo ramo o tag, cherry-pick, revert,
    reset), poi i sottomenu *Branches on this commit ▸* e *Tags ▸* con le cancellazioni;
  - nei chip, solo le azioni di quel ref.

  Insieme a B6. **M**.

### X4. Undo sempre acceso, senza dire che cosa annullerà (media)

- **Dove**: `app/top_bar.rs:216-228`, `app.rs:3038`. `PaletteCommand::Undo` non ha un motivo in `unavailable`.
- **Che cosa succede**: Ctrl+Z, su uno strumento che riscrive la storia, non dice che cosa riscrive. Un merge, un
  pull o un'operazione in corso vengono rifiutati solo dopo il clic. E1 corregge i testi; questo è il passo dopo.
- **Gravità**: media.
- **Proposta**: la lettura di HEAD che il refresh fa già tiene l'ultima voce del reflog (una lettura in processo, non
  per frame). La voce dice *Undo Commit "msg"* o *Undo Checkout of main*, ed è spenta con il motivo del core quando
  non si può. **M**.

### X5. *Pull* senza upstream (media)

- **Dove**: la palette controlla remote e HEAD staccato, non `has_upstream` (`modals/command_palette.rs:993-1004`;
  `has_upstream` c'è, `:1047`). Lo stesso vale per il menu *Repository* (`app/top_bar.rs:251-255`) e la freccia di
  *Fetch* impostata su un Pull. Il menu del ramo lo nasconde già (`sidebar/branch_menu.rs:1980`).
- **Che cosa succede**: è il caso di ogni ramo locale nuovo. `git pull` risponde "There is no tracking information
  for the current branch" dopo il clic.
- **Gravità**: media.
- **Proposta**: il motivo "The current branch has no upstream: Pull From… or Set Upstream…" nella palette, nel menu
  (con A5) e nel tooltip della barra. **S**.

### X6. `` Ctrl+` `` apre la console, e due pulsanti si chiamano *Terminal* (media)

- **Dove**: `app/shortcuts.rs:369-377`: Ctrl+J **e** `` Ctrl+` `` aprono la *Git Console*.
  - Il cassetto del terminale non ha una scorciatoia (`keys.rs`, `app/top_bar.rs:840`).
  - *Terminal* nella barra di stato apre il cassetto (`app/status_bar.rs:353-391`).
  - *Terminal* nella barra degli strumenti apre il terminale di sistema (`app.rs:3278-3283`).
  - La *Git Console* ha la stessa icona.
- **Che cosa succede**: `` Ctrl+` `` è il tasto del terminale integrato negli editor che i professionisti usano, e
  qui apre un registro. Il glossario avverte già della confusione (*terminal drawer — not the system terminal*).
- **Gravità**: media.
- **Proposta**:
  - `` Ctrl+` `` apre il cassetto del terminale, con un `Shortcut` suo, in *View* e nella palette; la console tiene
    Ctrl+J;
  - il pulsante della barra degli strumenti si chiama *Open in Terminal*, come la voce di menu.

  **S**. Sostituisce la parte di A4 e C3 su `` Ctrl+` ``.

### X7. Ctrl+W con una scheda sola apre la scelta della cartella (media)

- **Dove**: `app/repo_tabs.rs:142-149`: con `len() <= 1`, `close_repo_tab_confirmed` chiama
  `open_repository_dialog()`. Il menu nasconde *Close Repository Tab* con una scheda sola, e la palette dice "Only one
  repository is open".
- **Gravità**: media. Un tasto "chiudi" che apre una finestra di sistema.
- **Proposta**: con una scheda sola Ctrl+W chiude solo la vista di un file; altrimenti non fa niente e lo stato dice
  perché. In *File* c'è *Close File Ctrl+W* mentre un file è aperto. Insieme a C4. **S**.

### X8. Il nome del repository in alto: un clic che non fa niente (media)

- **Dove**: `app/top_bar.rs:500-508`, tooltip "Open the repository manager". Il clic accende o spegne la vista
  *Repositories* della sidebar, ma non mostra la sidebar se è nascosta. *View: Toggle Repositories View* della
  palette invece la mostra (`app/actions.rs:1656-1661`).
- **Gravità**: media. Con la sidebar nascosta il clic non fa niente di visibile, e il secondo clic "apre" chiudendo.
- **Proposta**: il clic usa il codice della palette; il tooltip dice "Show the Repositories view" (E2). **S**.

### X9. Il menu *Repository* senza le azioni per cui lo si apre (media)

- **Dove**: `app/top_bar.rs:191-389`.
  - Il menu ha Undo/Redo, Fetch/Pull/Push, manutenzione, Reveal/Terminal/Editor e Refresh.
  - Non ha Commit, Stash/Pop, New Branch, New Tag, Merge, Rebase, Add Remote, Add Worktree/Submodule, Apply Patch:
    sono nella palette e nella sidebar.
- **Che cosa succede**: chi usa git cerca *Branch → New Branch…* o *Repository → Stash* nella barra. La skill
  `feature-completeness` vuole "a menu entry where users look for it".
- **Gravità**: media.
- **Proposta**:
  - un menu *Branch*: *New Branch…*, *Check Out…*, *Merge into Current…*, *Rebase onto…*, *Delete…*, *Clean Up
    Branches…*;
  - in *Repository*: *Commit…*, *Stash*, *New Tag…*, *Add Remote…*, *Apply Patch…*;
  - tutto costruito dai comandi della palette (un solo percorso di codice e lo stesso motivo quando non si può).

  Con A1 la barra deve poter tenere cinque titoli. **M**.

### X10. Il menu del sottomodulo comincia con *Discard Submodule Changes…* (bassa)

- **Dove**: `sidebar/mod.rs:4551-4562`, prima di *Update*, *Edit* e *Open*, e non rosso. L'ordine è voluto dal
  commento a `:4524`.
- **Proposta**: *Open*, *Update* ed *Edit* prima; *Discard* e *Delete* in fondo, rossi. **S**.

### X11. *View* senza *Graph*, *Compare* e *Reflog*; il Reflog ha quattro nomi (bassa)

- **Dove**: le schede non hanno un tooltip né un tasto (`app/top_bar.rs:682-693`). Ctrl+H è solo nella palette e
  nella pagina delle scorciatoie. Il Reflog si chiama:
  - "View: Open Reflog Explorer" (palette);
  - "Toggle Reflog Timeline" (pagina);
  - "Git Reflog Recovery Timeline" (guida, §16);
  - *Reflog Explorer* (glossario).
- **Proposta**: *Graph*, *Compare* e *Reflog Explorer Ctrl+H* in cima a *View*; il tasto nel tooltip della scheda;
  un nome solo. Insieme a C4 e D3. **S**.

### X12. *Force Push…* nel gruppo di *Push*, senza colore (bassa)

- **Dove**: `app/top_bar.rs:280-289`, fra *Push To…* e *Clean Up Branches…*, senza separatore.
- **Proposta**: un separatore prima, il colore di avviso come altrove. **S**.

### X13. Copie senza messaggio, e due significati di "File Path" (bassa)

- **Dove**:
  - *Copy Remote URL* (`sidebar/mod.rs:2852`) e *Copy File Path* (`inspector/mod.rs:1996`) non scrivono niente
    nello stato, mentre le copie di ramo, tag e hash sì;
  - *Copy File Path* copia il percorso relativo, mentre la scheda *Files* offre *Copy Relative Path* e *Copy Full
    Path* (`inspector/file_tree.rs:1529-1533`).
- **Proposta**: un aiuto `copy_with_status`; le due voci della scheda *Files* ovunque. **S**.

### X14. Lo stesso errore con tre messaggi (bassa)

- **Dove**: "Could not open a terminal: {e}" (`app/top_bar.rs:364`), "Failed to open terminal: {}" (`app.rs:3282`),
  "Error opening terminal: {}" (`app/actions.rs:306`). Per il file manager: "Opened repository in file manager" e
  "Opened '{root}' in file manager".
- **Proposta**: una funzione per azione, chiamata da ogni voce, come chiedono le schede (`repo.md:658`, `:692`).
  **S**.

### X15. LFS: *Lock LFS File* su qualunque file, e comandi senza motivo (bassa)

- **Dove**:
  - *Lock LFS File* compare per ogni file di un repository con git-lfs installato, tracciato o no
    (`inspector/mod.rs:3891-3900`);
  - i comandi LFS della palette non hanno un motivo in `unavailable` (noto, `lfs.md:92`);
  - *Manage LFS Locks...* contro "Git LFS: View Locked Files…".
- **Proposta**: `lfs_installed` e `uses_lfs` nel contesto della palette, letti con il refresh; *Lock* solo sui file
  di un pattern tracciato; un nome solo. **S**.

### X16. Altre parole del glossario (bassa)

- **Dove**:
  - "Git Console & Diagnostics" (`console.rs:356`, `app/status_bar.rs:331`);
  - "working directory" (`graph/canvas.rs:3096`, `:3100`, `app/prompt_modal.rs:4692`) e "Working Copy"
    (`app/prompt_modal.rs:893`, `:5393`), dove il glossario dice *working tree* (decisione D26);
  - "View: Toggle Pull Requests and Merge Requests" (`modals/command_palette.rs:823`), dove il glossario scrive *pull
    request* per tutti e due;
  - lo stato "Unmuted all branches, tags, and stashes in graph" (`app/actions.rs:2147`).
- **Proposta**: correggere i testi, e far guardare il controllo *Avoid* di `docs/spec/catalog.py` anche le stringhe
  di `crates/ctrlgit-ui/src`. Così il glossario resta una regola controllata. Insieme a E2. **S**.

## Le decisioni

Una proposta per punto, che Matteo conferma o corregge. I punti sono 52, troppi per una fase sola: la proposta divide
la correzione in due fasi.
- **6b**: vicoli ciechi e verità (gruppo 1), barra, palette e disposizione (gruppo 2).
- **6c**: nomi e coerenza (gruppo 3), con la tabella "un'azione, un nome" e i test che la tengono.
- **Roadmap**: ciò che è grande, nuovo o non provabile qui (gruppo 4).

| Punto | Che cosa | Gravità | Misura | Gruppo | Proposta | Decisione |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| X1 | conferma del ramo remoto con "origin" | alta | S | 1 | 6b | 6b |
| F1 | prima schermata: Compare e Reflog lanciano git | media | S | 1 | 6b | 6b |
| A5 | menu senza remote: Pull/Push accesi | media | M | 1 | 6b | 6b |
| X5 | Pull senza upstream | media | S | 1 | 6b | 6b |
| A7 | voci spente senza motivo | media | M | 1 | 6b | 6b |
| C5 | palette vuota nasconde i comandi spenti | media | S | 1 | 6b | 6b |
| E1 | Undo descritto in tre modi, uno falso | media | S | 1 | 6b | 6b |
| B3 | voci che fanno un'altra cosa | media | S | 1 | 6b | 6b |
| B5 | menu di più commit con voci da uno | media | S | 1 | 6b | 6b |
| F3 | selezione dopo il cherry-pick (minore 14) | media | S | 1 | 6b | 6b |
| X2 | pericolo segnato e confermato in modi diversi | media | M | 1 | 6b | 6b |
| X6 | `` Ctrl+` `` e i due *Terminal* | media | S | 1 | 6b | 6b |
| X7 | Ctrl+W con una scheda | media | S | 1 | 6b | 6b |
| X8 | clic sul nome del repository | media | S | 1 | 6b | 6b |
| A1 | View/Help dentro File | media | S | 2 | 6b | 6b |
| C1 | palette: comandi che cancellano + 3 *Preferences:* | media | M | 2 | 6b (il resto di M4 in roadmap) | 6b |
| A2 | *Keyboard Shortcuts* due volte | bassa | S | 2 | 6b | 6b |
| A4 | View senza spunte | bassa | S | 2 | 6b | 6b |
| A6 | *Refresh Git's View* | bassa | S | 2 | 6b | 6b |
| B4 | cancellazioni senza domanda | bassa | S | 2 | 6b | 6b |
| C2 | piede e righe della palette | bassa | S | 2 | 6b | 6b |
| C3 | tasti fuori da `keys.rs` | bassa | S | 2 | 6b | 6b |
| C4 | doppioni delle scorciatoie | bassa | S | 2 | 6b | 6b |
| C7 | scorciatoie sotto i dialoghi e nel terminale | bassa | S | 2 | 6b | 6b |
| C8 | gruppi e titoli della palette | bassa | S | 2 | 6b | 6b |
| F2 | barra dei rami nascosti | bassa | S | 2 | 6b | 6b |
| X10 | sottomodulo: *Discard* in cima | bassa | S | 2 | 6b | 6b |
| X11 | View senza Graph/Compare/Reflog | bassa | S | 2 | 6b | 6b |
| X12 | Force Push senza separatore | bassa | S | 2 | 6b | 6b |
| B1 | un'azione, molti nomi (gruppi più visti) | media | M | 3 | 6c (il resto in roadmap) | 6c |
| B2 | maiuscole, puntini, rosso (stesse voci) | bassa | S | 3 | 6c (il resto in roadmap) | 6c |
| X3 + B6 | ordine dei menu, voci al posto sbagliato | media | M | 3 | 6c | 6c |
| D5 | descrizioni false e rimandi morti nelle Impostazioni | media | M | 3 | 6c | 6c |
| D1 | nomi tagliati nella colonna | bassa | S | 3 | 6c | 6c |
| D2 | impostazioni doppie o al posto sbagliato | bassa | M | 3 | 6c | 6c |
| D3 | pagina delle scorciatoie | bassa | S | 3 | 6c | 6c |
| D4 | chiavi di configurazione nelle descrizioni | bassa | S | 3 | 6c | 6c |
| D6 | finestra di preferenze morta | bassa | S | 3 | 6c | 6c |
| E2 + X16 | parole del glossario, controllo sulle stringhe | bassa | S | 3 | 6c | 6c |
| E3 | URL relativo nel dialogo di fiducia | bassa | S | 3 | 6c | 6c |
| E4 | documenti diversi dal codice | bassa | S | 3 | 6c | 6c |
| X13 | copie senza messaggio | bassa | S | 3 | 6c | 6c |
| X14 | stesso errore, tre messaggi | bassa | S | 3 | 6c | 6c |
| X15 | LFS: Lock su ogni file | bassa | S | 3 | 6c | 6c |
| B8 | tag remoto solo su `origin` | bassa | S | 3 | 6c | 6c |
| A3 | *Help*: About, guida, segnala | bassa | M | 4 | roadmap | roadmap |
| B7 | menu sulle schede dei repository | bassa | S | 4 | roadmap | roadmap |
| C6 | macOS: ⌘H e ⌘Tab | media | S | 4 | roadmap (da provare su un Mac) | roadmap |
| X4 | Undo dice che cosa annulla | media | M | 4 | roadmap | roadmap |
| X9 | menu *Branch* e azioni in *Repository* | media | M | 4 | roadmap | roadmap |
| B1, B2, C1 (resto) | i nomi di tutte le voci, M4 per intero | — | L | 4 | roadmap | roadmap |

**Decisioni di Matteo, 14/12/2026**: tutte le proposte confermate, gruppo per gruppo.
- I gruppi 1 e 2 vanno nella **6b**.
- Il gruppo 3 diventa la fase **6c**.
- Il gruppo 4 va in roadmap: la voce *L'interfaccia: ciò che la revisione della 0.33 rimanda* in
  [`../ROADMAP.md`](../ROADMAP.md).

Le decisioni sono anche nelle *Decisioni prese* di [`PIANO_0_33.md`](PIANO_0_33.md).

Stima della proposta:
- **6b**: 25 S e 4 M, una fase **L**;
- **6c**: 12 S e 4 M, una fase **L**;
- **roadmap**: 5 punti e il resto di B1, B2 e C1.

In punti: 29 nella 6b, 18 nella 6c (16 righe: X3 + B6 ed E2 + X16 sono due punti ciascuna), 5 in roadmap; 52 in tutto.

## Esiti della 6b

Fase 6b, 15/12/2026: i 29 punti dei gruppi 1 e 2, ciascuno con un suo test che senza la correzione fallisce. Le
scelte lasciate aperte dalle proposte le ha fatte Matteo il 14/12/2026 (in *Le decisioni* di
[`PIANO_0_33.md`](PIANO_0_33.md)); le due mie sono segnate *(scelta mia)*.

**Gruppo 1**
- **X1**: il grafo fa la domanda della sidebar, con il nome del remote (*Delete branch 'feature' on remote
  'upstream'?…*). Test `remotes.rs::branch_delete_remote__e2e_the_graph_asks_as_the_sidebar_and_names_the_remote`.
- **F1**: *Compare*, *Reflog* e il terminale senza repository non lanciano git; dicono che serve un repository. Test
  `repo_first_screen__e2e_compare_reflog_and_terminal_start_no_git_without_a_repository`.
- **A5**: nel menu *Repository* *Fetch*, *Pull* e *Push* sono spenti con il motivo senza remote, come nella palette.
  *Push* diventa *Publish* (senza "…") per un ramo senza upstream, come la barra *(scelta mia)*. Test
  `menus.rs::sync_pull__e2e_the_repository_menu_says_why_fetch_pull_and_push_cant_run`.
- **X5**: *Pull* senza upstream è spento con "The current branch has no upstream: Pull From… or Set Upstream…" nella
  palette, nel menu e nel tooltip della barra. Stesso test di A5, più i test della palette.
- **A7**: le voci spente della barra e dei menu contestuali hanno il motivo al passaggio del mouse. Test
  `tests/disabled_reasons.rs::app_context_menus__no_entry_is_off_without_a_reason`, che legge il codice. Non coperti: i
  dialoghi (`prompt_modal` 17, `clone_repo` 6, `init_repo` 3, …), messi in [`../ROADMAP.md`](../ROADMAP.md).
- **C5**: a palette vuota i comandi che non possono partire sono in fondo, spenti, con il motivo (decisione *In fondo,
  spenti*). Cambia la regola §1 della skill `feature-completeness` e la scheda `app.command-palette`. Test
  `app_command_palette__lists_what_cannot_run_last_and_says_why`.
- **E1**: Undo è descritto in un modo solo: un commit, un amend, un reset, un checkout, un drop di commit. Il
  bottone, il menu e la pagina delle scorciatoie dicono la stessa cosa. La revisione parlava di "drop dello stash";
  il core e la scheda dicono drop di commit, e vale quello. Test
  `undo_undo__the_shortcuts_page_says_what_undo_undoes` e
  `menus.rs::undo_undo__e2e_the_button_the_menu_and_the_shortcuts_page_say_what_it_undoes`.
- **B3**: ogni voce fa quello che dice.
  - *Copy Commit Message* copia il messaggio intero, accanto a *Copy Subject*.
  - *Reset Columns* (decisione).
  - *Open This Version* nel menu dei file di un commit.
  - *Copy Path* del sottomodulo.
  - *Quick Stash (Include Untracked)*.
  - *Open First Changed File*.
  - L'archivio dalla palette prende il commit selezionato, e il titolo lo dice (decisione).
  - Test: `graph_commit_menu__e2e_copy_commit_message_copies_the_whole_message`,
    `graph_columns__e2e_reset_columns_shows_the_columns_turned_off`,
    `history_file_as_committed__e2e_open_this_version_from_the_file_menu_edits_nothing`, `patch_export_archive__e2e_the_palette_exports_the_commit_selected`,
    `submodule_status__e2e_copy_relative_path_copies_the_path_and_says_so`.
  - *Open in CtrlGit* del menu dei file di un commit resta com'è: non era chiesto.
- **B5**: con più commit selezionati restano solo le voci che agiscono su tutti (decisione *Spariscono*): in cima
  *Cherry-Pick*, *Revert*, *Squash N Commits…* (solo se consecutivi sul ramo, nell'editor del rebase) e *Copy N Commit
  Hashes*. Test `graph_commit_menu__e2e_several_commits_selected_offer_only_what_acts_on_them_all`.
- **F3**: dopo il cherry-pick sono selezionati i commit nuovi (decisione), e lo stato dice *Cherry-picked N commits
  onto <ramo>*. Test `pick_cherry_pick__e2e_the_commits_made_are_selected_and_counted`. Il cherry-pick di un merge
  (`-m`) non sposta la selezione: va in roadmap.
- **X2**: eliminare un ramo solo chiede, in rosso (decisione *Chiede, rosso*). C'è una nuova riga in *Settings →
  Confirmations* (`ctrlgit.confirm.deleteBranch`), accesa all'inizio. Sono rosse, con `danger_item`, le voci che
  distruggono: *Delete Branch…*, *Discard Changes…*, *Discard Changes in Folder…*, *Delete Tag*, *Remove Remote…*,
  *Clear all stashes*, *Remove Worktree…* (le tre), *Discard* e *Delete* del sottomodulo (le ultime quattro dopo la
  contro-revisione). Il colore non ha un test: il driver dei test non legge i colori. Test `branch_delete__e2e_one_branch_is_asked_first_from_the_sidebar_and_the_graph` e
  `config::older_config_files_ask_before_deleting_a_branch`.
- **X6**: `` Ctrl+` `` apre il terminale in basso e `Ctrl+J` la console. Dal terminale `Ctrl+Shift+P` e `` Ctrl+` ``
  arrivano alla finestra. Test `app_terminal_drawer__e2e_ctrl_backtick_opens_the_drawer_and_ctrl_j_the_console`.
- **X7**: `Ctrl+W` chiude il file mostrato, poi la scheda. L'unica scheda di un repository resta, e lo stato dice
  perché. *File* ha *Close File* / *Close Tab*. Test `repo_close_tab__e2e_ctrl_w_with_one_tab_closes_the_file_and_says_why_the_tab_stays`.
- **X8**: il nome in alto usa il codice della palette: mostra la vista *Repositories*, con la sidebar se è nascosta,
  e la nasconde al secondo clic. Il tooltip dice *Show/Hide the Repositories view*. Test
  `repo_repositories_view__e2e_the_name_in_the_title_bar_shows_it_with_the_sidebar`.

**Gruppo 2**
- **A1**: i quattro menu restano sulla barra finché ci stanno: il lato sinistro misura i titoli più 100 pt per il
  ramo. Test `app_menu_bar__e2e_the_four_menus_stay_while_they_fit_and_view_ticks_what_is_on` a 1280 e
  1024 px. È nuova la scheda `app.menu-bar`.
- **C1** (parte 6b):
  - *Git: Drop Stash…* e *Git: Delete Tag…*: si sceglie, poi la domanda del menu;
  - *Preferences: General*, *Graph View* ed *Editor & Line Endings*.
  - Test `palette.rs::stash_drop__e2e_the_palette_drops_a_stash_and_deletes_a_tag_asking_first`.
  - Trovato di passaggio e corretto: la palette riaperta dopo una scelta lasciava il cursore prima del `> `, e
    scrivendo cercava i file. Lo copre lo stesso test.
  - Il resto di M4 (e un comando per *Quick Stash*) va in roadmap.
- **A2**: *Keyboard Shortcuts* solo in *Help*; lo controlla il test del menu *View* (A1).
- **A4**: *View* spunta ciò che è acceso (sidebar, inspector, console, terminale, a capo). Stesso test di A1.
- **A6**: *Refresh Git's View* diventa *Repair Git's File Status*, senza "…" perché parte subito e non chiede niente
  *(scelta mia)*, nella palette e sopra il grafo. Test
  `palette.rs::e2e_the_palette_refreshes_gits_view_for_git_in_a_terminal`, che ora scrive il nome nuovo. Il messaggio del core "Could not refresh Git's View" resta: è un
  nome di 6c (B1).
- **B4**: le cancellazioni chiedono dove la proposta lo diceva.
  - *Delete Category…* di una categoria con repository chiede sotto la riga, e dice dove vanno; una vuota va subito.
  - *Clear Token…* e *Remove…* di un server chiedono.
  - *Prune Stale Branches* non chiede (come `git remote prune`), ma dice quanti rami e quali.
  - Test `repo_categories__e2e_deleting_a_category_with_repositories_asks_where_they_go`,
    `account_connect__e2e_clear_token_and_remove_server_ask_first`, `remote_prune__says_how_many_branches_went_and_which`.
  - *Forget Host* resta senza domanda: non era nella proposta, e l'host si riapprende alla prossima connessione.
- **C2**: il piede della palette conta al singolare (*1 command*), dice quanti non possono partire e il motivo della
  riga selezionata. Nella riga titolo e tasto vengono prima, e il motivo prende lo spazio che resta. Test
  `app_command_palette__the_footer_counts_in_the_singular_and_says_what_cant_run` e
  `palette.rs::app_command_palette__e2e_a_long_reason_leaves_the_title_whole_and_the_count_in_view` (700 px).
- **C3**: ogni tasto mostrato viene da `keys.rs`. Ci sono 20 varianti nuove: Redo e zoom alternativi, Esc, F7, Shift+F7,
  Shift+Enter, Space, bisect, editor del rebase. `KeyScope` controlla i doppioni per ambito, su tutte e due le
  piattaforme. Test `settings_shortcuts__no_text_writes_ctrl_by_hand`, che legge il codice. Le etichette *Cancel
  (Esc)* restano scritte a mano: Esc è uguale ovunque.
- **C4**:
  - `Ctrl+T` apre una scheda vuota *New Tab* con la prima schermata (decisione *Scheda vuota, M*), come il **+** e
    *File → New Tab*.
  - Il repository aperto da lì prende il suo posto.
  - *File → Quit* ha `Ctrl+Q`.
  - La pagina delle scorciatoie ha una riga sola per *Back*.
  - Dopo la contro-revisione: cambiare scheda (`Ctrl+Tab`, un clic sulla barra, la palette) lascia la scheda nuova
    dov'è (prima spariva); la sostituisce solo un repository che non ha già una scheda; *Tabs: Close Tab* della palette fa quello che fa `Ctrl+W`, di cui mostra il tasto (prima chiudeva
    sempre la scheda); sulla prima schermata senza schede *New Tab* dice che la prima schermata è già mostrata;
    `Ctrl+Q` su macOS solo con ⌘.
  - Test `repo_new_tab__e2e_ctrl_t_shows_the_first_screen_and_a_repository_takes_its_place`,
    `app_quit__e2e_ctrl_q_closes_the_window_as_file_quit`.
  - `Ctrl+F` in due contesti non era nella proposta: resta.
- **C7**: sotto un dialogo, la palette o un menu aspettano anche `Ctrl+B`, `Ctrl+Shift+B`, `Ctrl+J`, `` Ctrl+` ``, `F5`,
  lo zoom, `Alt+Z` e `Ctrl+Shift+V`. La pagina delle scorciatoie dice la regola. Test
  `layout.rs::app_menu_bar__e2e_the_window_keys_wait_under_a_dialog`. Mentre si scrive in un campo questi tasti
  restano attivi: la proposta parlava dei dialoghi, e i campi di testo non usano `Ctrl+B`, F5 o lo zoom, come nelle
  altre applicazioni (la contro-revisione l'ha notato). In roadmap, *Bassa priorità*.
- **C8**:
  - *Repository: Reveal in File Manager*, *Open in System Terminal*, *Open in External Editor* (decisione *Solo quei
    tre*).
  - *Preferences: Toggle Settings* e *Preferences: Git LFS*.
  - *Recycle Bin* su Windows, *Trash* altrove.
  - Il motivo di *Continue Without Hooks* nomina il titolo elencato.
  - *Range-Diff … with Its Upstream* è spento con il motivo quando l'upstream non c'è più.
  - Test `app_command_palette__groups_follow_the_menus_and_reasons_name_what_is_listed`.
- **F2**: la barra dei nascosti sta in 700 px. Il pulsante viene prima, la frase si tronca con "…" ed è intera al
  passaggio del mouse; un occhio solo, *Show All*, plurali veri. Test
  `branches.rs::graph_hide_ref__e2e_the_hidden_bar_fits_700_px_with_one_eye`.
- **X10**: il menu del sottomodulo comincia con *Open*, *Update* ed *Edit*; in fondo *Deinitialize* e poi *Discard* e
  *Delete*, rossi (*Deinitialize* no: git rifiuta da solo quando il sottomodulo ha lavoro non salvato). Test `submodule_status__e2e_the_menu_starts_with_open_and_ends_with_delete`.
- **X11**: *View* comincia con *Graph*, *Compare* e *Reflog Explorer* (`Ctrl+H`), e le schede hanno un tooltip. Il
  Reflog si chiama *Reflog Explorer* ovunque. Stesso test di A1.
- **X12**: *Force Push…* nel menu *Repository* viene dopo un separatore, nel colore dell'avviso. Test
  `menus.rs::sync_force_push__e2e_the_repository_menu_sets_force_push_apart`.

**La contro-revisione della 6b** (un revisore indipendente sul diff e su questo documento, 15/12/2026): nessun
blocco, sette rilievi.
1. La scheda nuova spariva al primo cambio di scheda: corretto, con il test della scheda nuova esteso.
2. X2 non colorava *Delete Tag*, *Remove Worktree…* (tre voci) e *Discard Changes in Folder…*: corretto.
3. *Tabs: Close Tab* mostrava `Ctrl+W` ma chiudeva sempre la scheda; *New Tab* senza schede diceva "This tab is a new
   one already": corretti, con il test di X7 e quello di F1 estesi.
4. C7 non ferma i tasti mentre si scrive: lasciato, perché la proposta parlava dei dialoghi (vedi C7).
5. `Ctrl+Q` chiudeva anche con Control su macOS: ora solo ⌘.
6. Sei commenti `///` rimasti sopra la funzione sbagliata: rimessi al loro posto.
7. La domanda di X1 per un nome senza remote diceva "on remote ''": ora "on its push remote", con un test.

Un secondo revisore sulle correzioni ha trovato che il segnale usato per il rilievo 1 (la scheda scelta) non copriva
la scelta dalla palette, la chiusura di una scheda con il controllo di fiducia e un valore rimasto dopo *Don't Open*.
La regola è diventata senza stato: la scheda nuova la sostituisce solo un repository che non ha già una scheda. Con
la scheda nuova mostrata, un repository della lista sparito non apre più un altro repository al suo posto; *Tabs:
Close Tab* usa lo stesso controllo del menu *File*.

## Esiti della 6c

Fase 6c, 15/12/2026: i 18 punti del gruppo 3, ciascuno con un suo test che senza la correzione fallisce. Le scelte
lasciate aperte le ha fatte Matteo il 15/12/2026 (tutte le consigliate, in *Decisioni prese* di
[`PIANO_0_33.md`](PIANO_0_33.md)); le mie sono segnate *(scelta mia)*.

**Un'azione, un nome**
- **B1**: i nomi dei gruppi più visti sono scritti una volta, in `crates/ctrlgit-ui/src/labels.rs`, con la tabella
  in `docs/spec/glossary.md`, sezione *Action names*.
  - *Check Out Branch / Tag / Commit*, *Create & Check Out*; nella palette *Git: Check Out Branch…*, che "switch"
    trova ancora.
  - *Force Push…*, e *Force Push 'x'…* nel menu del ramo; il dialogo ha *Force Push with Lease* e *Force Push
    (--force)*.
  - *Apply Stash*, *Pop Stash*, *Drop Stash…*, *Apply/Pop Latest Stash*, *Stash Changes…*, *Quick Stash
    (Include Untracked)*, *Clear All Stashes…*; "keep" e "remove" nel tooltip.
  - *Soft / Mixed / Hard Reset* nel sottomenu *Reset 'main' to Here* (nel Reflog *to This Entry*).
  - *Reveal in File Manager*, *Open in Merge Tool* / *Open in External Merge Tool*, *Lock LFS File*, *Unlock LFS
    File*, *Manage LFS Locks…*; *Hide/Show … in Graph* senza "(Mute)", che la palette trova ancora.
  - *Copy Commit Link* nel menu del grafo, nella scheda del commit e nella palette (E2).
  - La palette cerca anche le parole vecchie (`search_words`); una parola intera sale in cima come un titolo.
  - Test `tests/action_names.rs::app_menu_bar__one_action_has_one_name_in_menus_buttons_and_the_palette`: due voci
    che chiamano la stessa azione con nomi diversi lo fanno fallire (una lista di nomi vecchi, uno per riga).
    Poi `command_palette.rs::app_command_palette__the_old_words_of_a_renamed_command_find_it`.
- **B2**: i nomi di `labels.rs` sono in Title Case con le parole piccole minuscole, e hanno "…" solo se chiedono
  qualcosa prima di agire. Ciò che cancella è rosso, un force push ha il colore dell'avviso. Regole nuove
  R10.12 e R10.13 in `docs/spec/code-rules.md`. Test `labels.rs::app_menu_bar__the_names_of_actions_follow_title_case_and_the_ellipsis_rule`
  e `tests/action_names.rs::app_menu_bar__what_asks_before_deleting_is_red_and_a_force_push_in_the_warnings_color`.
  Il passaggio "..." → "…" di tutte le altre voci dell'app va in roadmap con il resto di B1/B2.

**Ordine dei menu**
- **X3**: il menu del commit comincia con le azioni di ogni giorno. Rinomine e cancellazioni stanno in fondo, nei
  sottomenu *Branches on This Commit* e *Tags on This Commit* *(scelta mia: i nomi)*. Test
  `branches.rs::graph_commit_menu__deletions_are_last_in_submenus_of_their_own`.
- **B6**:
  - *Stashes (n)* solo sulla riga delle modifiche;
  - *Reset 'x' to Here* spento con HEAD staccato, con il motivo;
  - *Hide … in Graph* dopo le altre voci di tag e stash, prima delle cancellazioni;
  - le voci della lista delle pull request nell'intestazione della sezione, *Prune Worktrees* in quella di
    WORKTREES (e ancora sulla riga di un worktree senza cartella);
  - i separatori doppi uniti;
  - *Local Ignore* e *Git LFS* su tutta la selezione (decisione *Su tutta la selezione*): "Local Ignore: N Files".
  - Test `branches.rs::graph_commit_menu__has_only_what_acts_on_the_commit` e
    `changes.rs::changes_mark_locally_ignored__local_ignore_acts_on_the_whole_selection`. Le intestazioni di
    PULL REQUESTS e WORKTREES non hanno un test loro: in roadmap.

**Impostazioni**
- **D1**: la colonna delle Impostazioni è larga quanto il nome più lungo, misurato (decisione), al più un terzo
  della finestra; nelle finestre strette i nomi si accorciano con "…". Test
  `settings.rs::settings_open__every_page_name_is_whole_in_the_column` (due larghezze della sidebar e il carattere
  più grande).
- **D2**:
  - una sola riga per impostazione: la sezione *Merge Tool* in *Diff, Blame & Merge* (il nuovo nome della pagina);
    le due righe doppie di *Appearance* tolte;
  - *Export/Import* solo nel piede;
  - le chiavi SSH solo in *SSH*: ogni account di *Cloud & Forge Integrations* ha un pulsante *SSH Key…* che porta
    lì, e la chiave si genera con *Generate SSH Key…*;
  - un solo pulsante LFS, *Pull LFS Files*;
  - *Move discarded files to the Trash* (sezione *Discarded Files*), *Large Repositories* e la scelta del
    pulsante *Fetch* (con *Pull (merge)*, anche nella freccia e nella palette) in *General*;
  - *Git & Identity* e le altre pagine dicono ciò che contengono;
  - l'editor esterno resta in *External Tools* *(scelta mia)*: *Editor & Line Endings* parla del testo.
  - Test: le chiavi di ogni pagina contro la colonna *Section* di `docs/spec/features/settings.md` (D4), più
    `settings.rs::lfs_pull__the_git_lfs_page_has_one_button_that_pulls` e il test di `ssh.rs` sulla chiave
    generata da un account, riscritto.
- **D3**: la pagina si chiama *Keyboard Shortcuts* come la voce di *Help*; via "Reflog Timeline", "Repository
  Management", "Up / Down", "Escape", "center diff". Test
  `settings/shortcuts.rs::settings_shortcuts__the_page_has_one_name_and_the_words_of_the_interface`.
- **D4**: la chiave è nel tooltip del titolo di ogni riga (decisione), "`ctrlgit.x` in config.json" o "git config x";
  nessuna descrizione la scrive più. Test
  `settings.rs::settings_open__every_setting_is_on_the_page_the_reference_names_with_its_key_in_a_tooltip`: disegna
  ogni pagina, raccoglie le chiavi dei tooltip e le confronta con la tabella di `settings.md`. Così ogni
  impostazione mostrata ha la sua chiave ed è nella pagina che la tabella dice.
- **D5**:
  - le descrizioni dicono ciò che il codice fa: la data non è relativa, lo zoom vale subito, l'autostash vale anche
    per il merge, *Ask before sending* mostra il diff;
  - i rimandi "Settings → Pagina → Sezione" usano i nomi veri, con "→" e mai ">". Un test li confronta con le
    pagine, le sezioni e le righe disegnate, non con costanti *(scelta mia)*: il core non può usare le costanti
    della UI, e il test vale anche per le frasi scritte a mano;
  - la ricerca copre le 14 pagine, comprese le righe disegnate senza un aiuto di `widgets.rs`.
  - Test `settings_open__every_reference_to_settings_names_a_page_and_a_card_that_exist`,
    `settings_open__the_search_finds_the_rows_of_every_page`,
    `settings_open__no_description_promises_what_the_code_does_not_do`.
- **D6**: `modals/preferences.rs` tolto, con i suoi test. Test `settings_open__there_is_one_page_of_preferences`.

**Testi e documenti**
- **E2**: le parole del glossario.
  - La scheda *Refs*, non "Git Refs".
  - La finestra di `Ctrl+Shift+O` si chiama *Repositories* (decisione), nel titolo, nella guida, nel README e
    nelle schede; il glossario la chiama *Repositories window*.
  - *Copy Commit Link* ovunque.
  - La guida dava già `Ctrl+J` per la console (6b, X6); il README chiamava la console "Diagnostic Console" e la
    pagina "Settings → Shortcuts": corretti.
- **X16**:
  - "Git Console", non "Git Console & Diagnostics";
  - *working tree* al posto di "Working Copy" e "working directory": il glossario le mette in *Avoid*, e la
    decisione D26 è chiusa;
  - *View: Toggle Pull Requests*;
  - il controllo: `docs/spec/catalog.py --strings` guarda le stringhe di `ctrlgit-ui` e `ctrlgit-core` fuori dai
    test (lo chiama `docs/spec/check.sh`); una riga che tiene un nome vecchio apposta, come parola di ricerca, lo
    dice con `// glossary: old name`. Test Rust con la stessa regola:
    `tests/action_names.rs::app_menu_bar__no_text_of_the_interface_uses_a_word_the_glossary_avoids`.
- **E3**: accanto all'indirizzo di un remote, il dialogo di fiducia dice perché è in lista: "(a path or an unknown
  scheme can make git run a program)" oppure "(read as an option, it makes git run a program)". Test
  `prompt_modal.rs::repo_trust__a_remote_address_on_the_list_says_why_it_is_there`.
- **E4**:
  - `settings.md`: lo schema, il numero delle righe delle scorciatoie, la ricerca;
  - la guida: *Startup & Updates*, *Default clone directory*, la pagina dei worktree che non c'era;
  - i titoli della palette in `app.md` e `changes.md`;
  - la barra in alto di `product.md`, con *View*, *Help* e *Reflog*.
  - Lo controlla `docs/spec/check.sh` per ciò che può (comandi, impostazioni, parole).
- **X13**: un aiuto `buttons::copy_with_status`. Ogni copia di un menu dice nello stato ciò che ha copiato: *Copy
  Remote URL*, il percorso di un repository e di un worktree, il ramo e il titolo di una pull request, i nomi
  scelti. Le altre lo dicevano già. La console, il diff e il blame copiano il testo selezionato come un Ctrl+C,
  senza messaggio. Ogni menu di file o cartella ha *Copy Relative Path* e *Copy Full Path*
  (`buttons::copy_path_items`): anche le tre cartelle dell'albero dei file, trovate dalla contro-revisione.
  Test `changes.rs::app_context_menus__a_files_menu_copies_both_paths_and_says_so`.
- **X14**: una funzione per azione: `reveal_path_in_folder` ("Opened in the file manager: …") e
  `open_system_terminal` ("Could not open the terminal: …", decisione mia). Le chiamano la barra, la palette, i
  menu e la sidebar. Trovato di passaggio: il pulsante della vista blame apriva la cartella due volte. Stesso test
  di X13.
- **X15**:
  - la palette sa se git-lfs c'è e se il repository usa LFS (`lfs_installed`, `uses_lfs`, letto al più ogni due
    secondi da `.gitattributes`, senza processi), e i quattro comandi LFS dicono perché non possono partire;
  - *Lock LFS File* solo per i file di un pattern tracciato (`ops::lfs_tracks`, con `gix::glob`);
  - un nome solo, *Manage LFS Locks…*;
  - test `command_palette.rs::lfs_pull__the_palette_says_why_the_lfs_commands_cant_run` e
    `rerere_and_lfs_tests.rs::lfs_lock__a_file_is_tracked_only_when_a_pattern_of_gitattributes_matches_it`.
- **B8**: un tag che ha solo un remote si cancella da ognuno dei remote che lo hanno, qualunque nome abbiano
  (*Delete Tag from 'upstream'…*). Test
  `remote_tags.rs::tag_delete__a_tag_only_a_remote_has_is_deleted_from_that_remote_whatever_its_name`.

**La contro-revisione** (un revisore indipendente sul codice, 13 rilievi, tutti corretti qui):
1. la palette: "push" metteva *Force Push…* in cima, perché ogni parte delle parole di ricerca contava come il nome
   vecchio intero. Ora conta solo una frase intera (`is_an_old_name`), e il test ha i casi contrari ("push",
   "view", "files", "branch", "to");
2. trascinare il bordo della colonna delle Impostazioni cambiava la larghezza della sidebar del repository: ora in
   Impostazioni il bordo è fermo (nel test di D1);
3. *Reset 'HEAD' to Here* era spento anche fermi in un rebase, dove `git reset HEAD^` è il modo di dividere un
   commit: con un'operazione in corso resta acceso, dal grafo e dal Reflog (nel test di B6, con un rebase fermo);
4. tre testi rimandavano ancora a dove le impostazioni stavano prima (*Move discarded files…* in *Confirmations*,
   *Large Repositories* in *Git & Identity*): corretti, e il test dei rimandi ora controlla anche che una riga
   nominata sia nella pagina nominata;
5. "usa LFS" si leggeva solo dal `.gitattributes` in cima: conta anche l'archivio `.git/lfs/objects`
   (`LfsState::has_lfs_objects`);
6. il motivo "git-lfs non c'è" diceva di riaprire il repository: ora dice di riavviare CtrlGit (il controllo vale per
   tutto il processo);
7. il menu LFS leggeva i pattern per ogni file a ogni frame anche a sottomenu chiuso: ora solo a sottomenu aperto,
   con i pattern letti una volta (`ops::lfs_tracked`); *Local Ignore* confronta con insiemi, non liste;
8. X13 diceva più del codice: le tre cartelle dell'albero dei file hanno ora *Copy Relative/Full Path*, e le copie
   di repository, worktree, pull request e nomi scelti lo dicono nello stato;
9. test più stretti: "Stashes" senza "(", una riga vera delle scorciatoie nella ricerca, gli spazi di "Up  /  Down";
10. il commento di `is_success_status` era finito su un'altra funzione;
11. la ricerca delle Impostazioni, disegnando la pagina Git LFS senza repository, buttava una lettura in corso: ora
    senza repository disegna solo le righe;
12. "repository window" in due punti diventa *Repositories window*; *Create Branch Here…* e *Create Tag Here…* senza
    i tre punti;
13. il pulsante *SSH Key…* durante una ricerca non mostrava nulla, e c'era anche per account che non possono
    prendere una chiave: ora toglie la ricerca, e c'è solo dove la pagina SSH elenca l'account.

Dal lavoro sui documenti, anche: il controllo delle parole del glossario (`catalog.py --strings` e il test Rust)
legge intera una stringa spezzata con `\`, e così ha trovato "working copy" in un messaggio del core
(`ops/patch.rs`), corretto; il suggerimento del force push dice *Force Push (--force)* come il pulsante.

**La revisione dei documenti** (un secondo revisore indipendente, sui documenti confrontati con il codice, 11
rilievi, tutti corretti): nomi di righe rinominate rimasti con il nome vecchio (*Merge Tool Fills the Window*,
*Check Out with Autostash*, *Show Stash and Pop*, *Drop Stash*, *Clear All Stashes*), i motivi LFS citati come
prima, il README con *Replace the Remote Branch*, *Checkout Branch* e le voci vecchie dello stash, rimandi a righe
del codice spostate, la regola della larghezza della colonna, *into* e *onto* nelle parole piccole, la riga *Copy
Commit Link* nella tabella dei nomi. Nel codice, uno solo: il menu di un submodule aveva *Copy Relative Path* senza
*Copy Full Path*, ora le ha tutte e due.

**Le verifiche**: la suite su Linux (3263 test) e su Windows (3152), nessuno fallito, sull'albero finale; clippy
`-D warnings` pulito su tutti e due; `cargo fmt --check`; `docs/spec/check.sh` senza problemi. Il primo giro su
Windows ha trovato due difetti dei test, non dell'app: il test dei rimandi non leggeva le stringhe continuate con
`\` sulle righe CRLF della copia Windows, e quello dell'ingranaggio buttava un frame con una texture nuova di egui
(un carattere disegnato la prima volta) senza scartarla.

**Trovati e non fatti** (in [`../ROADMAP.md`](../ROADMAP.md), voce *L'interfaccia: ciò che la revisione della 0.33
rimanda*, *Dalla 6c*):
- il passaggio "..." → "…" e il Title Case delle altre voci dell'app (il resto di B1/B2), con il test dei nomi
  esteso a ogni voce;
- un test e2e per le intestazioni di PULL REQUESTS e WORKTREES;
- i messaggi delle copie restano neutri nello stato, non verdi: da decidere.
- il menu LFS non vede i pattern di un `.gitattributes` dentro una cartella: per quei file *Lock LFS File* non c'è;
- un test e2e per l'eliminazione di un tag dal menu dell'etichetta nel grafo (`GraphAction::DeleteRemoteTagFrom`;
  quello della sidebar c'è).

## Su Windows

Ciò che si vede su Windows coincide con Linux:
- la palette e il suo piede;
- i nomi tagliati nelle Impostazioni (D1);
- i menu della barra e quelli contestuali (B1, B2);
- *Push* nel menu contro *Publish* nella barra (A5);
- "stash drop" che non trova niente (C1).

Ciò che `win.sh shot` non mostra:
- il **menu di sistema** (Alt+Space): lo scatto è vuoto, il menu non è catturato;
- le **scale al 125 % e al 150 %** dello schermo: l'agente gira a una scala sola, quindi le soglie di A1 su Windows
  non sono misurate;
- il **clic destro sulle schede dei repository**: lo scatto ha preso il pulsante *Undo* (la sidebar si era chiusa).
  Il codice conferma che il menu non c'è (B7).

## Percorsi nella finestra vera

| Schermata | Che cosa |
| :--- | :--- |
| `L01-trust-relative-remote.png` | dialogo di fiducia con l'URL relativo (E3) |
| `L03-bars.png`, `L03b-bars.png`, `L04-file-menu-1280.png` | la barra da 850 a 1550 px (A1) |
| `L05-hidden-banner-{700,800,1000}.png` | la barra dei rami nascosti (F2) |
| `L06-palette-reason-700.png` | palette stretta con un motivo (C2) |
| `L07`–`L10` | cherry-pick di 12 commit (F3) e il menu con 12 selezionati (B5) |
| `L11`–`L14`, `L1314.png` | menu di remote, tag e stash (B2, B4, B6) |
| `S00`–`S13`, `M_S*.png` | le 14 pagine delle Impostazioni (D) |
| `F01`–`F05` | la prima schermata senza repository (F1, A1) |
| `N01`–`N05` | il repository senza remote (A5, A6) |
| `win/`, `win2/` | Windows: palette, Impostazioni, menu (vedi sopra) |

## Non controllato

- macOS: nessuna macchina. Il menu dell'applicazione, ⌘ al posto di Ctrl (C3) e i tasti del sistema (C6) sono solo
  letti nel codice.
- Le scale di Windows oltre il 100 % (vedi sopra).
- I menu dei sottomoduli e dei worktree con dati veri (solo dal codice e dall'inventario).
- Le finestre dei flussi lunghi (rebase interattivo, bisect, merge): sono state riviste nelle revisioni 0.31 e 0.32.
