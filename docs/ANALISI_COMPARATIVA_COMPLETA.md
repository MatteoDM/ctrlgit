# CtrlGit: Audit Tecnico Iper-Dettagliato e Benchmark Globale delle GUI Git

*Data: 30 Ottobre 2026 — Versione di riferimento: CtrlGit v0.11.0+ (Commit `a1ccca8`)*  
*Target di riferimento confrontati: **CtrlGit**, **Sublime Merge**, **Fork**, **Tower**, **GitKraken**, **SmartGit**, **Lazygit**, **GitButler**.*

---

## 1. Stato Ingegneristico Attuale di CtrlGit

CtrlGit è un desktop Git workbench sviluppato in **puro Rust 2024**, con pipeline grafica hardware-accelerata su GPU (`wgpu` + `egui 0.37`) e un layer dati ibrido che unisce letture in-process ad alte prestazioni (`gitoxide` / `gix`) con l'affidabilità della CLI ufficiale di Git.

### Punti Salienti dell'Architettura Attuale (Verificati sul Codebase)

1. **Rendering Grafico & Commit Graph (`crates/ctrlgit-ui/src/graph/`)**:
   * **16 Corsie Bézier**: Algoritmo di convergenza topologica, curve cubiche morbide e trailing empty lane trimming.
   * **Avatar degli Autori sui Nodi (`avatars.rs`)**: Avatar circolari con bordo del colore della corsia (i merge commit restano nodi vuoti). Download asincrono multi-thread (`ctrlgit-avatars`) con batch `curl --parallel`, proxy Git e cache disco (7 giorni). Risolve Gravatar (`d=404`), GitHub noreply avatar e fallback su iniziali con colore univoco per autore.
   * **Topologia Dedicata per Stash & WIP**: Gli stash viaggiano su corsie viola tratteggiate indipendenti; il nodo delle modifiche non committate (WIP) è costantemente agganciato ad `HEAD`.
   * **Paginazione Incrementale ad Alte Prestazioni (`LogWalk`)**: Supporta fino a **50.000 commit** caricabili tramite slider logaritmico. Scorrimento continuo in background con estensione geometrica delle corsie (`GraphLanes::extend`). Benchmark reale su repository GIMP (71.002 commit): intera storia caricata in **2.0 secondi**, RAM live a 45.9 MB, frame time medio 5.4 ms.
   * **Data/Ora Configurabile**: Scelta tra ISO (`yyyy-mm-dd`), europeo (`dd/mm/yyyy`) e americano (`mm/dd/yyyy`), con orario a 24h o 12h AM/PM sincronizzato con la timezone locale.
   * **UI Scalabile Dinamicamente**: Scala vettoriale globale legata al font dell'interfaccia (base 16 px, zoom `Ctrl+`/`Ctrl-`/`Ctrl+0`), con framing cromatico layered simile a GitKraken.

2. **Diff Viewer & Code Editor Integrato (`crates/ctrlgit-ui/src/inspector/`)**:
   * **Allineamento Blocchi VS Code (`computeRangeAlignment`)**: Calcolo degli ancoraggi verticali nel diff side-by-side senza righe sfasate né spazi vuoti sfocati (`code_view::fill_crisp`).
   * **Staging Parziale Granulare**: Selezione riga per riga (mouse-drag, `Shift+frecce`, `Ctrl+click`) con generazione istantanea di patch unificate applicate tramite `git apply --cached` e `git apply --reverse`.
   * **In-Place Code Editor (`code_editor.rs`)**: Cliccando su *"File"* nel diff, il file sorgente diventa modificabile direttamente su disco con syntax highlighting per ~200 linguaggi, auto-indentazione, chiusura automatica parentesi e salvataggio con `Ctrl+S`.
   * **File History & Blame**: Blame interattivo con navigazione ai commit antenati; cronologia dedicata con tracciamento delle ridenominazioni (`git log --follow -M`).

3. **3-Way Merge Engine & Gestione Conflitti (`crates/ctrlgit-ui/src/inspector/conflict_merge.rs`)**:
   * **In-Process 3-Way Reader**: Estrae simultaneamente dall'indice Stage 1 (*Base*), Stage 2 (*Ours*), Stage 3 (*Theirs*) e il file working copy.
   * **Auto-Risoluzione Trivial**: Se una sezione è identica al *Base* su uno dei due rami, CtrlGit risolve automaticamente il blocco proponendo la parte modificata.
   * **Protezione delle Modifiche Manuali**: Se l'utente digita a mano del codice nell'output del merge, quel blocco entra in modalità *locked* per impedire che clic accidentali sui pulsanti A/B distruggano il testo inserito.
   * **Ripristino Conflitti Staged (REUC)**: Sfrutta i record **`REUC` (Resolve-Undo)** dell'indice Git per riaprire file già messi in stage allo stato di conflitto originale.
   * **Integrazione con 9 Merge Tool Esterni (`mergetool.rs`)**: Preset per *VS Code, VSCodium, Meld, KDiff3, Beyond Compare, P4Merge, Sublime Merge, IntelliJ IDEA, TortoiseGitMerge*.

4. **Terminale PTY Integrato Nativo (`crates/ctrlgit-ui/src/terminal.rs`)**:
   * Drawer scorrevole dal basso con shell pseudo-terminale nativa (`portable-pty` + parser ANSI `vt100`).
   * Scrollback buffer da 5.000 righe, selezione e copia testo, interrupt nativo con `Ctrl+C`, sincronizzazione istantanea con la cartella del repository o sottomodulo aperto.

5. **Sicurezza Semantica & Riscrittura della Storia (`crates/ctrlgit-core/src/ops.rs`)**:
   * **Reword Storico In-Memory**: Riscrive oggetti commit e messaggi via `hash-object` e `update-ref` senza toccare né sporcare working copy o indice.
   * **Undo / Redo Globale su Reflog (`Ctrl+Z`)**: Annullamento atomico con guardrail: rifiutato se c'è un merge/rebase in corso o se il commit è già stato inviato a un server remoto.
   * **Force with Lease Rinforzato**: Non passa mai `--force` cieco; verifica se il remoto si è mosso rispetto all'ultimo fetch e applica `--force-with-lease=<ref>:<sha>`.
   * **Askpass Server Privato (`askpass.rs`)**: Socket locale protetto con token casuale a 256 bit e persistenza opzionale nel portachiavi di sistema (`Secret Service`, macOS Keychain, Windows Credential Manager).
   * **Git Bisect Grafico**: Interfaccia visuale dedicata con scorciatoie `G` (Good), `B` (Bad), `S` (Skip).

---

## 2. Super-Matrice Comparativa Globale

Confronto dettagliato tra CtrlGit e i massimi client professionali sul mercato:

* **Sublime Merge** (C++, GPU, Fast)
* **Fork** (macOS Swift / Windows WPF, Re dell'UX)
* **Tower** (macOS/Win, client commerciale di fascia alta)
* **GitKraken** (Electron, Cloud, Project Management)
* **SmartGit** (Java/SWT, Power-user con Git plumbing completo)
* **Lazygit** (Go, Re indiscusso della TUI/Terminale)
* **GitButler** (Rust + Svelte, Pionere dei Virtual Branches)

### Tabella 1: Architettura, Performance & Risorse

| Caratteristica | **CtrlGit** | **Sublime Merge** | **Fork** | **Tower** | **GitKraken** | **SmartGit** | **Lazygit** | **GitButler** |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| **Stack / Runtime** | **Rust + wgpu** | C++ nativo | Swift / C# WPF | Swift / .NET | Electron (Chromium) | Java (SWT) | Go (TUI) | Rust + Tauri |
| **Consumo RAM (Idle)** | **~45 MB** | ~75 MB | ~110 MB | ~140 MB | ~1.2 GB | ~350 MB | **~25 MB** | ~320 MB |
| **RAM (100k commit)** | **< 160 MB** | ~220 MB | ~380 MB | ~450 MB | > 2.5 GB (Crash/Lag)| ~800 MB | **< 60 MB** | ~600 MB |
| **Avvio a Freddo** | **~75 ms** | ~90 ms | ~400 ms | ~650 ms | 4 – 7 s | 2 – 4 s | **~25 ms** | ~1.2 s |
| **Motore Git Principale**| **`gix` + CLI** | C++ Custom | Git CLI | libgit2 + CLI | NodeGit + CLI | Java Git + CLI| Git CLI | **`gix` + CLI** |
| **Licenza** | **MIT (Free)** | $99 una tantum | $50 una tantum | $69–$99/anno | $60–$220/anno | $79–$159/anno | **MIT (Free)** | Open Core |
| **Funzionamento 100% Offline**| **Sì** | Sì | Sì | Sì | No (Login obbl.) | Sì | **Sì** | No (Account) |

---

### Tabella 2: Commit Graph, Cronologia & Navigazione

| Caratteristica | **CtrlGit** | **Sublime Merge** | **Fork** | **Tower** | **GitKraken** | **SmartGit** | **Lazygit** |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| **Rendering Vettoriale GPU (Bézier)**| 🟢 (16 corsie)| 🟡 (Rette) | 🟢 | 🟢 | 🟢 | 🟡 | 🔴 (ASCII) |
| **Avatar Autori sui nodi del Grafo** | 🟢 (Cache/curl)| 🔴 | 🟢 | 🟢 | 🟢 | 🟢 | 🔴 |
| **Corsie dedicate Stash & WIP Node** | 🟢 | 🔴 | 🔴 | 🔴 | 🟡 | 🔴 | 🔴 |
| **Paginazione ad alte performance (50k+)**| 🟢 (`LogWalk`)| 🟢 | 🟢 | 🟡 | 🔴 (Lento) | 🟢 | 🟢 |
| **Selezione cronologica (`Shift+Click`)** | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟡 |
| **Filtro Grafo per File/Cartella (`-- path`)**| 🟢 (Bézier tratteggiati)| 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 |
| **Filtro Grafo per Intervallo Date / Regex** | 🟢 (`author:`/`since:`/`regex:`)| 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🔴 |
| **Opzione "Nascondi / Muta Branch" nel Grafo**| 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🔴 |
| **Visualizzatore Grafico del Reflog** | 🟢 | 🔴 | 🟢 | 🟢 | 🔴 | 🟢 | 🟢 |
| **Badge verifica firme GPG / SSH nel Grafo** | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 |
| **Indicatori stato CI (GitHub Actions checkmark)**| 🔴 | 🔴 | 🔴 | 🟢 | 🟢 | 🔴 | 🔴 |

---

### Tabella 3: Staging, Diff Viewer & Editing

| Caratteristica | **CtrlGit** | **Sublime Merge** | **Fork** | **Tower** | **GitKraken** | **SmartGit** | **Lazygit** |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| **Allineamento blocchi side-by-side (VS Code)**| 🟢 | 🟡 | 🟡 | 🟡 | 🟡 | 🟡 | 🔴 |
| **Staging parziale per singola riga** | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 |
| **Pulsante "Stage Hunk" 1-click sull'header** | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 |
| **Editor di Codice completo integrato (`Ctrl+S`)**| 🟢 (`code_editor`)| 🔴 | 🔴 | 🔴 | 🔴 | 🔴 | 🔴 |
| **Syntax Highlighting completo (~200 linguaggi)**| 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟡 |
| **Image Diffing (2-Up, Swipe, Onion skin)** | 🟢 | 🔴 | 🟢 | 🟢 | 🟢 | 🟢 | 🔴 |
| **Hex / Binary Diff Viewer** | 🟢 | 🔴 | 🟢 | 🟢 | 🔴 | 🟢 | 🔴 |
| **Menu rapido "Aggiungi a .gitignore"** | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 |
| **Supporto "Assume Unchanged / Skip Worktree"** | 🟢 | 🟢 | 🟢 | 🟢 | 🔴 | 🟢 | 🔴 |
| **File Blame interattivo con navigazione antenati**| 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 |
| **File History con tracciamento rename (`-M`)** | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 |

---

### Tabella 4: Merge, Conflitti & Riscrittura della Storia

| Caratteristica | **CtrlGit** | **Sublime Merge** | **Fork** | **Tower** | **GitKraken** | **SmartGit** | **Lazygit** |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| **Risoluzione 3-Way Merge (Base/Ours/Theirs)** | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 (Paywall) | 🟢 | 🔴 |
| **Auto-risoluzione modifiche non ambigue** | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🔴 |
| **Protezione modifiche manuali (Locking blocchi)**| 🟢 | 🔴 | 🔴 | 🔴 | 🔴 | 🔴 | 🔴 |
| **Ripristino conflitti staged via REUC** | 🟢 | 🔴 | 🔴 | 🔴 | 🔴 | 🔴 | 🔴 |
| **Supporto cache Git Rerere (`rr-cache`)** | 🟢 | 🟢 | 🟢 | 🟢 | 🔴 | 🟢 | 🔴 |
| **Integrazione con 9+ Merge Tool esterni** | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟡 |
| **Interactive Rebase (Pick, Reword, Edit, Exec)** | 🟢 | 🟢 | 🟢 (Miglior UI) | 🟢 | 🟢 | 🟢 | 🟢 |
| **Reword Storico In-Memory senza checkout** | 🟢 (`hash-object`)| 🟡 | 🔴 | 🔴 | 🔴 | 🔴 | 🔴 |
| **Drag & Drop commit su commit per Squash** | 🟢 | 🔴 | 🟢 | 🟢 | 🟢 | 🟢 | 🔴 |
| **Supporto Git Autosquash (`fixup! / squash!`)**| 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 |
| **Git Bisect visuale nativo (`G`/`B`/`S`)** | 🟢 | 🔴 | 🔴 | 🔴 | 🔴 | 🔴 | 🟢 |
| **Undo / Redo globale da Reflog (`Ctrl+Z`)** | 🟢 | 🟡 | 🟡 | 🟡 | 🟡 | 🟡 | 🟡 |

---

### Tabella 5: Remotes, Branch, Tag, Submoduli & Tooling

| Caratteristica | **CtrlGit** | **Sublime Merge** | **Fork** | **Tower** | **GitKraken** | **SmartGit** | **Lazygit** |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| **Terminale PTY interattivo integrato** | 🟢 (`portable-pty`)| 🔴 | 🔴 | 🔴 | 🟢 (xterm.js) | 🔴 | 🟢 (È shell) |
| **Cassetto diagnostico Git raw con tempi ms** | 🟢 | 🟢 | 🟢 | 🟢 | 🟡 | 🟢 | 🟢 |
| **Command Palette con fuzzy search (`Ctrl+P`)** | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 |
| **Gestione Remoti completa (Add, Edit URL, Prune)**| 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 |
| **Gestione Tag Annotati (-a) e Firmati (-s)** | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 |
| **Aggiunta e gestione Sottomoduli (Add/Deinit)** | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 |
| **Gestione Worktrees (Add, Lock, Prune)** | 🟢 | 🔴 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 |
| **Git LFS GUI (File tracking & Lock/Unlock)** | 🟢 | 🔴 | 🟢 | 🟢 | 🟢 | 🟢 | 🔴 |
| **Export / Import Patch (`format-patch` / `am`)**| 🟢 | 🟢 | 🟢 | 🟢 | 🔴 | 🟢 | 🟢 |
| **Export Archivio (`git archive` in .zip/.tar)** | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🔴 |
| **Multi-Repository Tabs (Più repo aperti in tab)**| 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🔴 |
| **Toggles Commit Box (GPG Sign, --signoff)** | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 | 🟢 |
| **Integrazione PR / Issue Tracker (GitHub/GitLab)**| 🟢 (`gh`/`glab` CLI) | 🔴 | 🔴 | 🟢 | 🟢 | 🟢 | 🔴 |

---

## 3. L'Audit delle Micro-Mancanze Invisibili

Oltre alle macro-aree note (come la Command Palette e l'Image Diffing), un'analisi chirurgica del codice sorgente di CtrlGit rivela una serie di **dettagli e micro-interazioni standard** presenti in client come Fork e Sublime Merge che attualmente mancano in CtrlGit:

1. **Staging a livello di Hunk (1-Click)**:
   * *Stato in CtrlGit*: **Completato (punto 1.5)**. Aggiunti pulsanti `+ Stage Hunk`, `Discard Hunk` e `- Unstage Hunk` direttamente nelle intestazioni degli hunk (`diff_view.rs`).
2. **Gestione dei Remoti nella Sidebar**:
   * *Stato in CtrlGit*: **Completato (punto 2.1)**. I remoti sono modellati come nodi espandibili raggruppati con badge conteggio branch e tooltip URL. Pulsante `+` nella testata della sezione e menu contestuale completo con:
     * Aggiunta nuovo remote con URL (`git remote add <name> <url>`).
     * Modifica URL Fetch/Push (`git remote set-url`).
     * Ridenominazione remote (`git remote rename <old> <new>`).
     * Prune dei branch remoti cancellati (`git remote prune <remote>`).
     * Rimozione remote con conferma di sicurezza (`git remote remove <name>`).
     * Copia URL del remote negli appunti e comandi dedicati in Command Palette.
3. **Menu Contestuale File: Regole `.gitignore`**:
   * *Stato in CtrlGit*: **Completato (punto 1.6)**. Sottomenu contestuale con opzioni per ignorare file specifici, estensioni `*.ext` o cartelle intere.
4. **Assume-Unchanged / Skip-Worktree**:
   * *Stato in CtrlGit*: **Completato (punto 2.5)**. Supporto completo in-process e tramite Git CLI con menu contestuale per `--assume-unchanged` e `--skip-worktree`, sezione dedicata e badge visivi `assumed` e `skipped` nell'Inspector, ripristino individuale o massivo, finestra modale di gestione `PromptModal::LocallyIgnoredFiles` e comandi rapidi in Command Palette.
5. **Creazione Tag Annotati e Firmati**:
   * *Stato in CtrlGit*: **Completato (punto 2.2)**. La finestra modale `PromptModal::CreateTag` supporta il messaggio multiriga per tag annotati (`git tag -a -m`) e la checkbox per la firma crittografica GPG/SSH (`git tag -s`). Aggiunta la modale di ispezione `TagDetail` con badge di verifica crittografica, visualizzazione di tagger, data, messaggio completo e opzione contestuale "View Tag Details...".
6. **Aggiunta e Rimozione Sottomoduli**:
   * *Stato in CtrlGit*: **Completato (punto 2.6)**. Gestione completa dei sottomoduli con sezione `SUBMODULES` sempre accessibile e pulsante rapido `+` sull'header per aggiungere sottomoduli (`PromptModal::AddSubmodule` con autocompletamento percorso da URL e opzione branch di tracking), menu contestuale con `Sync Submodule (git submodule sync)` e `Deinitialize Submodule... (git submodule deinit)` con conferma e opzione `--force`, pulsanti rapidi `Sync all` e `Update all` e integrazione con la Command Palette.
7. **Controlli nel Commit Box (GPG Sign & Sign-off)**:
   * *Stato in CtrlGit*: **Completato (punto 2.3)**. Il commit box include, accanto ad *Amend*, le checkbox dedicate per:
     * Aggiungere automaticamente il trailer `Signed-off-by: Autore <email>` (`--signoff` / `-s`).
     * Forzare la firma crittografica GPG/SSH del singolo commit (`-S`) con switch automatico `--no-gpg-sign` quando disattivata.
     * Azioni dedicate in Command Palette (`Toggle Commit Sign-off`, `Toggle Commit GPG Sign`) e persistenza della preferenza durante la sessione di lavoro.
8. **Operazioni su Patch ed Esportazione Archivio**:
   * *Stato in CtrlGit*: **Completato (punto 2.8)**. Supporto completo per esportazione/importazione patch e archiviazione repository:
     * *"Export Commit as Patch..."* (`git format-patch` con formattazione automatica nome file e modale interattiva `PromptModal::ExportPatch`).
     * *"Export Working Changes as Patch..."* per salvare patch unificate binary di modifiche unstaged o staged.
     * *"Apply Patch from File..."* (`PromptModal::ApplyPatch`) con scelta tra applicazione alla working copy (`git apply`), commit diretto (`git am`), opzione fallback `--3way`, opzione auto-staging (`--index`) e pulsante di collaudo preventivo pulizia patch (`git apply --check`).
     * *"Export Repository / Commit / Branch / Tag as Archive..."* (`git archive` con supporto formati `.zip` e `.tar.gz`, e prefisso radice personalizzabile).
     * Integrazione con menu contestuali su commit del grafo, righe del reflog explorer, nodi WIP delle modifiche in corso, sidebar branch/tag e Command Palette.
9. **Multi-Repository Tabs**:
   * *Stato in CtrlGit*: **Completato (punto 3.7)**. Barra delle schede multi-repository nella testata superiore con indicatori di branch attivo e modifiche locali (pallino ambra), chiusura scheda (`Ctrl+W`), apertura nuova scheda (`Ctrl+T`), navigazione ciclica (`Ctrl+Tab` / `Ctrl+Shift+Tab`), cache LRU in memoria (`REPO_CACHE_SIZE`) per switch istantaneo, isolamento dei canali asincroni per repository e protezione delle modifiche non salvate (`LeaveConfirm`).
10. **Hex & Binary Diff Viewer**:
    * *Stato in CtrlGit*: **Completato (punto 2.4)**. Quando viene modificato un file binario generico non-immagine (es. `.bin`, `.dat`, `.sqlite`, `.wasm`, `.exe`, `.so`, bytecode), CtrlGit attiva automaticamente il nuovo visualizzatore esadecimale (Hex Dump) affiancato (Side-by-Side) o unificato (Unified) con 16 colonne di byte esadecimali, colonna degli indirizzi di offset e colonna caratteri ASCII stampabili. I byte modificati, aggiunti e rimossi vengono evidenziati con colori dedicati. Include chips riassuntive per delta dimensioni e conteggio byte modificati, controlli di staging/discarding per file binari (`Stage Binary`, `Unstage Binary`, `Discard Binary`), pulsante di switch rapido Hex/Text nella toolbar e comando dedicato in Command Palette.
11. **Supporto Git Autosquash (`fixup! / squash!`)**:
    * *Stato in CtrlGit*: **Completato (punto 3.1 & 3.2)**. Menu contestuale sui commit del grafo con *"Create Fixup Commit (fixup!)"* (`git commit --fixup`) e *"Create Squash Commit (squash!)..."* (`git commit --squash`), Drag & Drop diretto di un commit su un commit antenato sul canvas (`PromptModal::CommitDropAction` con scelta tra Instant Fixup, Instant Squash o Interactive Rebase Plan), e pulsante **`✨ Autosquash`** nell'editor di Interactive Rebase (`apply_autosquash_reorder`) che riordina automaticamente i commit `fixup!`/`squash!` sotto i rispettivi commit target.
12. **Filtri di Ricerca Avanzati nel Grafo (Date, Autore, Regex)**:
    * *Stato in CtrlGit*: **Completato (punto 3.3)**. Parser strutturato `CommitSearchQuery` (con tokenizzazione quote-aware) condiviso tra ricerca in-memory e `Filter::Message` (`search_commits_universal`), con supporto combinabile per `author:`, `since:`/`after:`, `until:`/`before:`, `regex:` e `/pattern/`, oltre a pillole di inserimento rapido nella barra di ricerca del grafo.
13. **Opzione "Nascondi / Muta Branch" nel Grafo**:
    * *Stato in CtrlGit*: **Completato (punto 3.4)**. Supporto per silenziare/ripristinare singoli branch locali o remoti (`muted_branches`) dal menu contestuale della sidebar e dei chip nel grafo, con ricalcolo topologico (`esclusione` da `--branches`/`--remotes`), banner di stato con conteggio branch mutati e pulsante `Unmute All` (anche in Command Palette).
14. **Supporto Cache Git Rerere (`rr-cache`)**:
    * *Stato in CtrlGit*: **Completato (punto 3.5)**. Rilevamento automatico di `rerere.enabled` (da config locale/worktree/globale o presenza di `.git/rr-cache`), conteggio risoluzioni registrate, parsing dei file attivi in `.git/MERGE_RR` e `.git/rr-cache/MERGE_RR`, badge informativo nel pannello delle operazioni di conflitto con pulsante 1-click `Apply Rerere` (`git rerere`) e comandi `Run Git Rerere` / `Clear Git Rerere Cache` (`git rerere forget .`) in Command Palette.

---

## 4. Dove CtrlGit è Superiore a TUTTI i Concorrenti

Nonostante le mancanze sopra elencate, CtrlGit possiede un nucleo tecnologico che nessun altro client sul mercato è riuscito a combinare:

1. **Rapporto Prestazioni/RAM Ineguagliato**:
   * Consumo a riposo **< 50 MB** (contro 1.2 GB di GitKraken e 350 MB di SmartGit).
   * Framerate stabilmente ancorato al refresh del monitor (60–140 FPS) grazie a rendering immediato GPU puro in Rust.
   * La nuova paginazione `LogWalk` estende il grafo in tempo reale su 50.000 commit senza freeze della UI.
2. **In-Place Code Editing nel Diff Viewer**:
   * Nessun client concorrente (nemmeno Fork o Sublime Merge) consente di modificare e salvare il codice direttamente all'interno della vista diff con un click su *"File"*, auto-indentazione, chiusura parentesi e `Ctrl+S`.
3. **Ingegneria dei Conflitti con Supporto REUC**:
   * È l'unico client desktop ad implementare il ripristino dei conflitti staged tramite i record **`REUC`** di Git.
   * Il sistema di locking dei blocchi modificati a mano impedisce disastri da click accidentale.
4. **Reword Storico In-Memory**:
   * Riscrive i messaggi dei commit passati calcolando gli oggetti direttamente in processo senza passare per `git rebase -i`, eliminando il rischio di sporcare la working copy o provocare conflitti artificiali.
5. **Terminale PTY Nativo Integrato**:
   * A differenza di Sublime Merge e Fork (che non hanno terminale incorporato e delegano sempre ad app esterne) e di GitKraken (che usa il pesante xterm.js su Chromium), CtrlGit integra una vera shell PTY in Rust nativo ad impatto prestazionale zero.

---

## 5. Piano Operativo di Sviluppo Definitivo (MoSCoW)

Per trasformare CtrlGit nel client Git definitivo per la comunità degli sviluppatori, la roadmap viene strutturata rigorosamente per priorità:

### Milestone 1: MUST HAVE (Completamento Core & Parità Locale con Fork/Sublime Merge)
* [x] **1.1 Command Palette & Quick File Open (`Ctrl + P` / `Ctrl + Shift + P`)**:
  * Motore fuzzy search in-process per azioni e file tracciati. *(Completato: algoritmo fuzzy ranking in `ctrlgit-core::fuzzy`, finestra modale stile VS Code ancorata in alto con navigazione tastiera, apertura file integrata in editor, esecuzione comandi Git/UI, supporto switch automatico con prefisso `>`, e test unitari ed e2e)*
* [x] **1.2 Filtro del Grafo per Percorso File/Cartella**:
  * Isolamento della cronologia di singoli moduli con connettori Bézier tratteggiati per salti temporali. *(Completato: supporto `Filter::Path` integrato nella navigazione, banner di filtro attivo con dismiss rapido `Esc` / icona Close, rendering GPU con curve Bézier tratteggiate nei colori della corsia per indicare la discontinuità temporale, opzioni "Filter Graph by..." nel menu contestuale di file e cartelle sia nell'Inspector che in Working Changes, pulsante dedicato nella toolbar diff, comando in Command Palette, supporto per prefissi `path:` e `-- ` nella barra di ricerca, con test unitari ed e2e)*
* [x] **1.3 Badge & Verifica Firme GPG / SSH**:
  * Parsing di `%G?`, `%GS` e `%GK` nel log/show e rendering di scudi e chip visivi (*Verified / Warning / Unverified*) nel grafo e nella scheda dettagli del commit con tooltip esplicativo, firmatario e ID chiave. *(Completato: supporto GPG/SSH sia CLI che inproc con test unitari ed e2e)*
* [x] **1.4 Visual Image Diffing (GPU `wgpu`)**:
  * Modalità 2-Up (side-by-side), Swipe (divisore trascinabile interattivo) e Onion Skin (cross-fade alpha) per formati raster e vettoriali (PNG, JPG/JPEG, WebP, GIF, BMP, ICO, SVG). *(Completato: decodifica immagini pure Rust e rendering texture GPU, pattern a scacchiera per trasparenze, proporzioni e toggle Fit/1:1, badge metadati dimensioni e delta peso KB/MB, controlli interattivi di confronto, pulsanti Stage/Unstage/Discard Image in testata, gestione revisioni git index/revisions/disk con test unitari ed e2e)*
* [x] **1.5 Pulsante 1-Click "Stage Hunk" sull'intestazione del blocco diff**:
  * Esposizione grafica delle funzioni `stage_hunk()` già presenti nel core. *(Completato: aggiunti pulsanti `+ Stage Hunk`, `Discard Hunk` e `- Unstage Hunk` con verifica e2e)*
* [x] **1.6 Menu Contestuale File: "Add to .gitignore"**:
  * Aggiunta automatica del file, dell'estensione o della cartella al file `.gitignore`. *(Completato: sottomenu contestuale "Add to .gitignore" per file specifici, estensioni `*.ext`, directory singole o multiple in modalità flat e ad albero, con test unitari ed e2e)*

### Milestone 2: SHOULD HAVE (Produttività, Remoti & Plumbing)
* [x] **2.1 Gestione Completa dei Remoti nella Sidebar**:
  * Modali per *Add Remote*, *Edit URL*, *Rename Remote*, *Remove Remote* e *Prune Remote Branches*. *(Completato: albero remoti raggruppato con badge conteggio e tooltip URL, pulsante `+` nella sezione, menu contestuale con Fetch, Prune, Edit URL, Rename, Remove, Copy URL, modali dedicate in `PromptModal`, comandi `Add Remote...` e `Prune All Remotes` nella Command Palette, supporto inproc zero-process `remote_v_output`, con test unitari ed e2e)*
* [x] **2.2 Tag Annotati e Firmati**:
  * Espansione del form di creazione tag con box messaggio multiriga (`-a`) e checkbox firma GPG (`-s`). *(Completato: supporto nel core per creazione tag annotati e firmati con flag `-a` e `-s`, estrazione di stdout/stderr combinati via `git_exec_with_stderr`, lettura dettagli e verifica firma via `read_tag_detail`, modal `CreateTag` con anteprima dinamica dei pulsanti e supporto scorciatoie tastiera, modal `TagDetail` con badge di verifica e messaggio multiriga, azione contestuale "View Tag Details...", con test unitari nel core e test e2e)*
* [x] **2.3 Controlli Commit Box (Sign-off & GPG Toggle)**:
  * Checkbox per `--signoff` e forzatura firma crittografica. *(Completato: estensione `commit_changes_ext` nel core con gestione parametri `signoff` e `gpg_sign`, controlli checkbox `--signoff` e `GPG Sign` nell'Inspector accanto ad Amend, comandi rapidi di toggle nella Command Palette, preservazione dello stato di firma tra commit successivi e reset controllato di Amend, con test unitari ed e2e)*
* [x] **2.4 Hex & Binary Diff Viewer**:
  * Visualizzatore esadecimale affiancato o unificato (offset, 16 colonne di byte esadecimali, colonna caratteri ASCII/UTF-8) con evidenziazione dei byte modificati/aggiunti/rimossi per file binari generici (non immagini). *(Completato: motore diff a blocchi di 16 byte con algoritmo Myers in `ctrlgit-core::hex_diff`, componente UI ad alte prestazioni con virtual scrolling `ScrollArea::show_rows` in `ctrlgit-ui::inspector::hex_diff`, modalità Side-by-Side e Unified, badge di variazione dimensioni file e conteggio byte modificati/aggiunti/rimossi, controlli di staging dedicati `Stage Binary`, `Unstage Binary` e `Discard Binary`, switch rapido Hex/Text nella toolbar e comando in Command Palette, con test unitari ed e2e)*
* [x] **2.5 Assume-Unchanged / Skip-Worktree (`update-index`)**:
  * Voci nel menu contestuale dei file per marcare/smarcare file con `--assume-unchanged` o `--skip-worktree`, con badge visivo nella lista file e pannello per consultare e ripristinare i file ignorati. *(Completato: supporto `LocalIgnoreKind` e `LocalIgnoredFile` nei tipi e nello stato del repo, lettura in-process superveloce dall'indice senza spawn di processi e fallback `git ls-files -v -z`, comandi `set_assume_unchanged`, `set_skip_worktree`, `clear_all_assume_unchanged`, `clear_all_skip_worktree`, menu contestuale sia in lista che in albero sia per unstaged che per staged, sezione dedicata "Locally Ignored Files" nell'Inspector con pulsante rapido "Restore all" e icone di rimozione, finestra modale interattiva `LocallyIgnoredFiles` con ricerca/filtro e pulsanti di ripristino, comandi Command Palette dedicati, con test unitari nel core, compatibilità verificata su idle/full refresh e test e2e)*
* [x] **2.6 Aggiunta e Gestione Sottomoduli (Add / Deinit / Sync)**:
  * Pulsante `+` sull'header della sezione `SUBMODULES`, finestra modale per `git submodule add <url> <path>` e azioni di menu contestuale per `git submodule deinit` e `sync`. *(Completato: funzioni `add_submodule` con allow protocollo locale, `deinit_submodule` e `sync_submodules` nel core; sezione `SUBMODULES` visibile con header button `+` e azioni contestuali; finestra modale `AddSubmodule` con autocompletamento intelligente del path dal repository URL; modale `DeinitSubmoduleConfirm` con checkbox `--force`; pulsanti veloci `Sync all` e `Update all` nella sidebar; comandi dedicati in Command Palette; con test unitari e test e2e)*
* [x] **2.7 Reflog Explorer Dedicato**:
  * Scheda visiva del `git reflog` con ripristino ed estrazione branch in un clic. *(Completato: parser e runner `read_reflog` ad alte performance con formattazione a delimitatori null e unit separator nel core; scheda visiva `Reflog` nell'header e scorciatoia `Ctrl+H` / Command Palette; selettore ref tra `HEAD` e branch locali con icona cronologia dedicata; filtro di ricerca testuale in tempo reale; badge colorati per tipologia di operazione commit/checkout/rebase/merge/reset/cherry-pick; sincronizzazione selezione riga con l'Inspector diff/files e doppio clic per salto nel grafo; menu contestuale completo con View in Graph, Checkout commit, Create Branch, Soft/Mixed/Hard Reset, Revert ed opzioni di copia hash/selettore negli appunti; con test unitari e test e2e)*
* [x] **2.8 Export / Import Patch & Archive**:
  * Supporto a `format-patch`, `apply patch` ed esportazione repository in archivio `.zip`/`.tar.gz`. *(Completato: funzioni `export_commit_patch`, `export_working_patch`, `check_patch`, `apply_patch`, `am_patch`, `export_archive` nel core; modali `ExportPatch`, `ApplyPatch` con collaudo preventivo `apply --check` e selezione `apply`/`am`, `ExportArchive` per `.zip` e `.tar.gz`; canali per file dialog e campi editabili; menu contestuali in grafo, WIP, reflog, sidebar branch/tag; comandi dedicati in Command Palette; con test unitari e test e2e)*
* [x] **2.9 Bridge CLI & REST API GitHub (`gh` + REST v3) & GitLab (`glab` + REST v4)**:
  * Listing e checkout immediato delle Pull Request / Merge Request a zero dipendenze cloud. *(Completato: modulo `forge` nel core con rilevamento automatico forge da URL HTTPS/SSH/custom GitLab, listing PR/MR via CLI nativi `gh`/`glab` e fallback automatico alle REST API GitHub v3 / GitLab v4 autenticate anche tramite il `SystemKeychain` e la `CredentialCache` di CtrlGit senza richiedere `glab` o `gh`; checkout 1-click con fallback a refspec Git nativo `refs/pull/<id>/head` e `refs/merge-requests/<id>/head`; sezione collapsible `PULL REQUESTS` / `MERGE REQUESTS` nella sidebar con pulsante `↻ Retry` e apertura modale su clic singolo; finestra modale `PullRequests` con filtro di ricerca, selettore stato e pulsante `↻ Refresh`; test unitari nel core e test e2e dedicati)*

### Milestone 3: COULD HAVE (Esperienza Avanzata)
* [x] **3.1 Drag & Drop Commit per Instant Squash / Fixup**:
  * Trascinamento sul canvas per accorpare commit adiacenti. *(Completato: trascinamento dei nodi commit sul canvas con target highlight ambrato e tooltip dinamico; modale `PromptModal::CommitDropAction` con supporto a Instant Fixup, Instant Squash e apertura del piano Interactive Rebase; con test unitari ed e2e)*
* [x] **3.2 Git Autosquash (`fixup!` / `squash!`)**:
  * Azioni nel menu contestuale del commit per generare istantaneamente commit `fixup!` o `squash!`, con auto-accorpamento durante il rebase. *(Completato: funzioni `commit_fixup`, `commit_squash` e `rebase_autosquash` nel core; algoritmo `apply_autosquash_reorder` e `strip_autosquash_prefix` con supporto a prefissi annidati; menu contestuale del commit nel grafo; modale `CreateSquashCommit`; pulsante `✨ Autosquash` nell'Interactive Rebase editor; con test unitari ed e2e)*
* [x] **3.3 Filtri Grafo Avanzati (Data, Autore & Regex)**:
  * Estensione della barra di ricerca con sintassi `since:`, `until:`, `author:` e supporto a regex complete. *(Completato: parser `CommitSearchQuery` quote-aware in `ctrlgit-core` integrato sia nella ricerca in-memory del grafo sia in `search_commits_universal` / `Filter::Message`, con supporto a `author:`, `since:`/`after:`, `until:`/`before:`, `regex:` e `/pattern/`, e pillole cliccabili nella barra di ricerca; con test unitari ed e2e)*
* [x] **3.4 Opzione "Nascondi / Muta Branch" nel Grafo**:
  * Possibilità di silenziare singoli branch locali o remoti dal rendering topologico per ridurre il rumore visivo. *(Completato: insieme `muted_branches` sincronizzato con `LogWalk` e fallback CLI; azioni contestuali `Mute Branch in Graph` / `Unmute Branch in Graph` su sidebar e chip del grafo; chip di stato con conteggio branch mutati e azione `Unmute All` anche in Command Palette; con test unitari ed e2e)*
* [x] **3.5 Supporto Cache Git Rerere (`rr-cache`)**:
  * Riconoscimento ed evidenziazione grafica delle risoluzioni di conflitto registrate e riapplicate da `git rerere`. *(Completato: `get_rerere_info` con parsing di `.git/MERGE_RR`, `.git/rr-cache` e configurazione INI locale/worktree/globale, `rerere_run` e `rerere_clear`; banner e pulsante `Apply Rerere` con cache frame-safe in `operation_panel.rs`; comandi in Command Palette; con test unitari ed e2e)*
* [x] **3.6 Git LFS GUI & File Locking**:
  * Indicatori grafici per file LFS e pulsanti di lock/unlock. *(Completato: `get_lfs_local_state` zero-network per il rendering veloce dei menu e `get_lfs_state`, `lfs_track`, `lfs_untrack`, `lfs_lock`, `lfs_unlock`, `lfs_pull` nel core; sottomenu contestuale LFS completo sia nella lista flat che nell'albero file per file unstaged e staged; modale `PromptModal::LfsLocks` e comandi in Command Palette; con test unitari ed e2e)*
* [x] **3.7 Multi-Repository Tabs**:
  * Supporto all'apertura simultanea di più cartelle repo in schede della finestra. *(Completato: barra delle tab multi-repo con indicatori di stato e branch, scorciatoie `Ctrl+T`, `Ctrl+W`, `Ctrl+Tab` e `Ctrl+Shift+Tab`, comandi in Command Palette, cache LRU `repo_cache`, isolamento per-repo dei canali asincroni e reset completo dello stato al cambio tab; con test e2e)*
* [x] **3.8 AI Commit Assistant Locale & CLI Zero-Config (Antigravity / Claude Pro / Gemini / Ollama / BYOK)**:
  * Generazione di messaggi secondo convenzione *Conventional Commits* analizzando lo stage (con fallback automatico alle modifiche unstaged del working tree). *(Completato: modulo `ctrlgit-core::ai` con supporto nativo zero-config alle sessioni CLI locali già autenticate — `Antigravity` `agy` per Gemini Pro / Claude, `Claude Code` `claude` per abbonamenti Claude Pro/Max, `Gemini CLI` `gemini`, `Codex`/`Copilot` — oltre a `Ollama` e API HTTP/BYOK; auto-rilevamento del miglior provider installato e pillole Quick Presets dei modelli nella scheda `AI Commit Assistant` delle Impostazioni; pulsante `✨ AI Generate` nel Commit Box e comando in Command Palette; con test unitari ed e2e)*

### Won't Have (Deliberatamente Esclusi)
* ❌ Server SaaS cloud proprietari con abbonamenti ricorrenti.
* ❌ Moduli di Project Management (Jira, Trello, Gantt, Kanban board).
* ❌ Sistemi di chat o discussione PR interna pesanti (delegati al browser).

### Milestone 4: Raffinamenti di Stabilità, Layout e Precisione Grafica (Aggiornamento Finale)
* [x] **4.1 Centratura Assoluta delle Schede Principali nella Toolbar Orizzontale**:
  * Le schede di navigazione primaria (`Graph`, `Compare`, `Reflog`, `Changes`) sono ora ancorate e centrate rispetto alla larghezza complessiva della finestra (`avail_w * 0.5 - stable_tabs_w * 0.5`), rimanendo perfettamente fisse ed allineate indipendentemente dall'apertura/chiusura della sidebar, dell'inspector o dal cambio di scheda attiva. Con test di regressione dedicato `primary_tabs_keep_their_place_whatever_is_selected`.
* [x] **4.2 Eliminazione Completa delle Sovrapposizioni nel Reflog Explorer**:
  * Sostituzione dei layout con offset rigidi con un sistema di colonne dinamiche: calcolo automatico della larghezza `SELECTOR` in base al ref corrente (es. `HEAD` vs branch lunghi come `gimp-3-2`), larghezza badge `ACTION` estesa a 115px con allineamento a sinistra e riconoscimento semantico dei prefissi (`commit`, `checkout`, `merge`, `rebase`, `reset`, `cherry-pick`, `pull`, `branch`), e clipping isolato per ciascuna colonna (`SELECTOR`, `ACTION`, `COMMIT`, `MESSAGE`, `TIME`, `AUTHOR`) sia nell'header band che nelle righe virtualizzate.
* [x] **4.3 Isolamento Visivo dei Top Bar in Diff View e Blame View**:
  * Eliminazione dei conflitti grafici tra percorsi di file lunghi e barre di strumenti/pulsanti d'azione a destra (`Graph (Esc)` vs action buttons e file tools). Suddivisione in due zone fisiche non sovrapponibili (`left_rect` e `right_rect`) con clipping rigoroso tramite `top_bar_zone`, calcolo prioritario dello spazio per i controlli e troncamento morbido del percorso file tramite `crate::fit::elided` con tooltip completo al passaggio del mouse.
* [x] **4.4 Asincronicità Completa e Throttling Forge/AI**:
  * Test di connessione AI (`⚡ Test Connection`) eseguito interamente in background senza bloccare il thread di rendering della UI; throttling intelligente del reload delle Pull/Merge Request con flag atomico per azzerare le chiamate REST ridondanti su repository privi di PR/MR e fallback unauthenticated per repo pubblici.
* [x] **4.5 Git LFS Settings, Auto-Prune e Parità GitKraken**:
  * Aggiunta della nuova scheda dedicata `Git LFS` nelle Impostazioni (11 categorie): stato binario di sistema `git-lfs`, inizializzazione rapida del repository (`git lfs install --local`), gestione automazione auto-prune (`lfs_auto_prune`) con soglia di retention configurabile (`lfs_prune_older_than_days`, 1-180 giorni), operazioni manuali di manutenzione cache (`git lfs prune --recent`, `git lfs pull`, `git lfs fetch --all`), gestione completa dei pattern tracciati in `.gitattributes` con aggiunta interattiva e untrack 1-click, e visualizzatore/sblocco dei lock LFS attivi. Auto-prune agganciato automaticamente al completamento dei background fetch periodici.
* [x] **4.6 Preservazione Riga e Posizione Cursore al Passaggio in Edit Mode**:
  * Risolto il reset a riga 1 quando si passa alla modalità di editing del codice dal diff viewer, blame view o editor: calcolo dell'offset di riga target dalla selezione attiva o dal primo blocco visibile (`target_file_line`), posizionamento istantaneo del cursore `TextEditState` all'offset di caratteri esatto (`CCursorRange`) e auto-scroll dell'area (`ScrollArea::vertical_scroll_offset`) per mantenere centrata la riga su cui l'utente stava lavorando.
* [x] **4.7 Normalizzazione e Compatibilità Modelli AI CLI (Antigravity agy, Gemini, Claude)**:
  * Risolto l'errore di esecuzione con preset come `gemini medium` e modelli con effort specificato: rimozione del flag confliggente `--effort low` su modelli medi/alti e introduzione della funzione `normalize_agy_model` con mapping fuzzy bidirezionale tra alias utente (`gemini-2.5-flash`, `pro`, `sonnet`, `opus`) e identificatori formali dell'Antigravity CLI (`gemini-3.8-flash-medium`, `gemini-4-argon-medium`, `claude-sonnet-5-5-medium`, `claude-opus-5-5-medium`). Allineamento delle REST API Gemini con fallback automatico alla sessione CLI locale autenticata in assenza di API key esplicita.

* [x] **4.8 Audit Completo delle Skill del Repository & Conformità Standard (Performance, Git Semantics, Verify)**:
  * **Performance Skill**:
    * Risolto il bottleneck critico in `render_git_lfs_section`: `get_lfs_state` (che eseguiva il processo `git lfs locks` ogni frame sul thread UI) ora è memorizzato in cache in `SettingsState.cached_lfs_state` e viene rinfrescato solo all'apertura della categoria, al cambio di repository, dopo un'azione (install, track, untrack, unlock) o con pulsante manuale `↻ Refresh Status`.
    * Virtualizzazione `show_rows` e caching intelligente dei filtri nella `CommandPalette`: eliminato il fuzzy search per-frame sui file/comandi quando la query non è cambiata; rendering virtualizzato O(visibile) a 28px per riga.
    * Eliminazione di centinaia di migliaia di allocazioni per frame nel `ReflogView`: memorizzazione degli indici filtrati (`filtered_indices`) e indicizzazione zero-alloc diretta sulle entry quando il filtro è vuoto, garantendo 60 FPS fluidi.
  * **Git Semantics Skill**:
    * Sostituzione delle chiamate raw a `Command::new("git")` in `ai.rs` con `crate::git::exec::git_exec`, garantendo forzatura della lingua a `LC_MESSAGES=C`, rispetto del binario git personalizzato delle Impostazioni, occultamento della finestra console su Windows e tracciamento nel log diagnostico `[git]`.
  * **Add Setting Skill**:
    * Sanitizzazione e clamp di `lfs_prune_older_than_days` nel deserializzatore `AppConfig::sanitize()`.
    * Test di regressione di backward-compatibility per file di configurazione legacy privi di chiavi `ctrlgit.lfs` e `ctrlgit.ai`.
  * **Verify Skill & Documentazione**:
    * Aggiornamento completo del file `CHANGELOG.md` sotto `## [Unreleased]` con tutte le nuove funzionalità aggiunte da `main`.
    * Allineamento della matrice scorciatoie in `README.md` (`Ctrl+P`, `Ctrl+Shift+P`, `Ctrl+T`, `Ctrl+W`, `Ctrl+Tab`, `Ctrl+H`) con la cheat-sheet dell'app.
    * Estensione della guida utente `docs/USER_GUIDE.md` con sezioni dedicate per Multi-Repo Tabs, AI Assistant, Git LFS, Command Palette, Reflog ed Image/Hex Diffs.
    * Risoluzione di tutti i warning `clippy` sui file toccati e superamento del 100% dei test del workspace (475 passati, 0 falliti).

* [x] **4.9 Risoluzione Mute / Hide Branch nel Graph e Parità GitKraken (1-Click Eye Toggles & Scope Isolato)**:
  * **Root Cause & Fix dell'Engine Core**:
    * Identificato il difetto fondamentale per cui nascondere/mutare un branch non funzionava: in precedenza l'azione impostava un generico `Scope::Refs { refs }`. Tuttavia il loop di refresh asincrono del frame (`app.rs:5808`) verificava `solo_scope_refs(&state) != self.solo_ref`; poiché per un branch mutato `self.solo_ref` era `None`, la condizione `Some(...) != None` valutava permanentemente a `true`, scartando lo stato ricaricato a ogni frame e forzando cicli di refresh a vuoto infiniti senza mai applicare la vista filtrata.
    * Creazione della variante dedicata `Scope::Muted { visible_refs, muted_branches }` in `crates/ctrlgit-core/src/types.rs`, eliminando la collisione con il solo mode.
    * Integrazione in `repo.rs`: `assemble_repo_state_with_status`, `graph_walk_inproc` e `search_commits_universal` caricano i tip dei ref visibili + `--tags` + `HEAD` + stashes, escludendo i branch mutati sia dalla camminata topologica che dalla ricerca universale dei commit.
  * **Parità UX e Interattività 1-Click tipo GitKraken**:
    * **Sidebar Interattiva**: compare l'icona occhio (`Codicon::Eye`) al passaggio del mouse su qualsiasi riga di branch locale o remoto per nasconderlo con un solo clic; quando un branch è mutato, mostra permanentemente un'icona ambra di occhio sbarrato (`Codicon::EyeClosed`), attenua il testo del branch in grigio muto e permette di ripristinarlo con un clic.
    * **Menu Contestuale Reattivo**: etichette intelligenti "👁 Hide Branch in Graph (Mute)" quando visibile, e "👁 Show Branch in Graph (Unmute)" quando nascosto, sia per branch locali che remoti.
    * **Banner Notifica e Unmute Globale**: quando sono presenti branch nascosti, un banner in alto mostra `👁 {count} branch(es) hidden in graph` con il pulsante rapido `👁 Show All Branches (Unmute All)` per ripristinare tutti i rami con un solo clic.
    * **Graph Canvas & Cache**: aggiornamento dinamico dell'hash della vista del grafo con la lista dei branch mutati e rimozione automatica dei badge dei branch mutati sia da `branches_by_hash` che da `remote_branches_by_hash`.
  * **Verifica & E2E Test**:
    * Nuovo test end-to-end `e2e_muted_branches_and_rerere_info` in `ctrlgit-ui/src/app/e2e_tests.rs`: verifica la creazione di commit esclusivi su feature branch, l'azione di mute con scomparsa dei relativi commit e chip dal grafo, e il ripristino istantaneo tramite banner `Show All Branches`.
