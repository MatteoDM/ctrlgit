# Review mirata del codice dal `185446d` (2026-12-01, sera)

Review del codice non ancora rilasciato: `185446d..8a5766c` su `main` (uguale a `origin/main`),
cioè le correzioni della review del mattino ([`CODE_REVIEW_2026-12-01.md`](CODE_REVIEW_2026-12-01.md),
fasi 1–5 e 4b) e quelle delle prove a schermo della sera (`577b0d7`, `438761a`, `ea4dc68`,
`dc98dd6`, `0607c3f`, `d1d423c`, `856a6ee`). Perimetro scelto da Matteo il 01/12/2026 ("da
185446d"). Stesso metodo, stesse gravità e stessi stati di verifica di `CODE_REVIEW_2026-12-01.md`;
i controlli sono quelli della skill `revisione-completa`.

Stato: **chiusa il 02/12/2026**: Matteo ha scelto il 01/12/2026 le fasi 1–5 in parallelo (ondata 1), poi la 6 e la 7; le fasi 1–5 sono unite in `main` (`02b9e43`), la 6 e la 7 fatte dopo (sezione 12, *Com'è andata*).

## Perché ora

La review del mattino ha guardato la ristrutturazione; le sue correzioni (sei fasi, una nata
dall'unione delle altre) e le sette correzioni delle prove a schermo sono arrivate dopo, ognuna con
la sua contro-revisione ma senza che nessuno le guardasse insieme. Toccano gli stessi punti
delicati di prima (fiducia e apertura, guard e Cestino, sottomoduli) e in più l'interfaccia del
pannello delle modifiche (frecce, barra di scorrimento, intestazioni), la prima schermata e la
barra del merge tool. Dopo viene la verifica su Windows e la release.

## Ambito

`git diff 185446d..8a5766c`: 72 file, +11.427 / −851 righe; codice di produzione 46 file, +5.285 /
−757. Nessuna dipendenza nuova. Il codice di produzione cambiato:

- **fiducia e apertura**: `trust.rs` (+828), `trust_keys.rs`, `git/exec.rs`, `git/discover.rs`
  (`repository_to_open`), `git/parse.rs`, `repo.rs`, `apps/ctrlgit/src/main.rs`; nell'interfaccia
  `app.rs`, `app/tabs.rs`, `app/repo_tabs.rs`, `app/top_bar.rs`, `app/actions.rs` (prima schermata,
  repository non aperti, cartelle di clone e init);
- **guard, Cestino, discard e restore**: `ops/working_tree_guard.rs` (+321), `ops/working_tree_preview.rs`,
  `ops/index.rs`, `ops/restore.rs`, `trash.rs`, `app/prompt_modal.rs`;
- **sottomoduli**: `ops/submodule.rs` (+304; anche `read_submodules` senza gitlink), `app/submodules.rs`,
  `sidebar/mod.rs`;
- **lista in processo**: `git/inproc.rs` (file *Assume Unchanged*, `#[cold]`);
- **interfaccia**: `disclosure.rs` (nuovo: le frecce che aprono e chiudono), `inspector/mod.rs`,
  `inspector/panel_kit.rs` (la corsia della barra di scorrimento), `inspector/file_tree.rs`,
  `inspector/operation_panel.rs`, `inspector/conflict_merge/render.rs` e `ai.rs` (la barra del
  merge tool), `app/graph_tab.rs` (il conteggio di *Changes*), `app/compare_view.rs`,
  `modals/clone_repo.rs`, `modals/sparse_checkout.rs`.

I test nuovi (`repo_trust_what_git_takes.rs`, `working_tree_preview.rs`, `submodule_orphan_entry.rs`,
`discard_to_trash.rs`, `discard_invariants.rs`, gli e2e di `changes`, `repos`, `sections`,
`submodules`) si guardano per ciò che dicono di provare, non riga per riga.

## Metodo

- Gravità: **Critico** (perdita di dati, credenziali esposte, esecuzione di codice) · **Alto**
  (crash, risultato sbagliato senza avviso) · **Medio** (comportamento scorretto ma visibile,
  prestazioni) · **Basso** (pulizia, stile, manutenibilità).
- Stato di verifica: **Riprodotto** · **Verificato sul codice** · **Dedotto**. Un punto riportato
  da un subagente e non ancora controllato sul codice è scritto **Non verificato**.
- Formato di ogni punto: **Dove** (file:riga), **Cosa succede**, **Riproduzione**, **Correzione
  proposta**, **Test di regressione**.
- **Prima la review, poi le correzioni**: nessuna correzione prima della risposta di Matteo sulle
  fasi del piano.
- La baseline finisce prima che partano i revisori; ogni revisore lancia cargo nella sua
  cartella target (`~/.cache/ctrlgit-review/<nome>`, copia reflink di un seme già compilato) e
  riproduce con un test. I test esplorativi stanno in file loro (`e2e_tests/flows_<x>.rs`,
  compilati solo con `--cfg flows_<x>`; nel core `tests/flows_<x>.rs`) e alla fine passano in
  `docs/reviews/CODE_REVIEW_2026-12-01b_tests/`.
- Quando l'effetto di una chiamata a egui, eframe, gix o un'altra dipendenza decide il risultato,
  si legge il suo sorgente alla versione di `Cargo.lock` (qui soprattutto egui: la corsia della
  barra di scorrimento, le risposte di clic e hover della freccia condivisa).
- La tabella *Escaped bugs* della skill è una lista di controllo per ogni revisore: per
  `disclosure.rs`, un widget condiviso usato in molti posti, ogni posto che lo disegna va cliccato.

| Controllo | Come | Modello |
| :--- | :--- | :--- |
| Baseline | skill `verify` completa (fmt, clippy Linux, `aarch64-apple-darwin` e `x86_64-pc-windows-msvc`, suite intera) su Linux nativo (`omarchy`, questa macchina) | — |
| Correttezza e sicurezza, area 1 | fiducia e apertura: `trust.rs`, `discover.rs`, `exec.rs`, `repo.rs`, `main.rs`, la prima schermata; anche `/security-review` sul diff di quest'area | Opus, effort high |
| Correttezza e semantica git, area 2 | guard, anteprima, Cestino, discard, restore, sottomoduli (`read_submodules`), lista in processo; skill `git-semantics` | Opus, effort high |
| Percorsi dell'utente, A | apertura: avvio da `/`, dalla home, da una sottocartella, da `.git`, cartelle non repository, bare, `.git` rotti; *Don't Open*, fiducia, prima schermata, clone e init; e2e headless e finestra vera su Xvfb | Opus |
| Percorsi dell'utente, B | interfaccia: ogni freccia di `disclosure.rs` dove è disegnata, la corsia della barra di scorrimento a più larghezze, le intestazioni delle sezioni, la barra del merge tool, il conteggio di *Changes*, *Open This Submodule* non estratto, i dialoghi dei sottomoduli e il restore col Cestino | Opus |
| Completezza | skill `feature-completeness` e i suoi test: nuove le voci *Initialize and Open This Submodule* e la prima schermata | dentro B |
| Prestazioni | skill `performance`: `bench_status`, `bench_discard` e gli altri `bench_*` in release, a macchina ferma dopo i revisori, contro `185446d` | — |
| Documentazione | `README.md`, `docs/USER_GUIDE.md`, `docs/ARCHITECTURE.md`, `CHANGELOG.md` contro il codice | Sonnet |
| Passata avversaria | per ultima: un subagente su un altro modello con la lista di tutti i punti, che cerca solo ciò che manca | Fable 5.2 |

Costo previsto: sei subagenti (due Opus a effort high, due Opus per i percorsi, Sonnet per la
documentazione, Fable per la passata avversaria), circa 2–3 milioni di token.

## Punti aperti delle review precedenti

La review del mattino è chiusa: la sua sezione 11, i punti non fatti delle fasi e la lista per
Windows e macOS sono nella roadmap (*Punti aperti della review 2026-12-01*, *Trovati dalla fase 4*,
*Classi del generatore di invarianti non prese dalla fase 4*, *Windows e macOS: la ristrutturazione
e la review 2026-12-01*). Nessun punto non fatto è rimasto solo nella review. Le prove a schermo
della sera hanno la loro voce (*Visti nella finestra vera il 01/12/2026*).

Voci della roadmap che cadono nell'ambito, date ai revisori dell'area da ricontrollare sul codice
nuovo:

- area 1: *Resta, basso* del passo 2 (il remote locale `~utente/x`); dai *Visti nella finestra
  vera*: il *Not opened* che resta dopo la fiducia, la scheda rifiutata che resta, la breadcrumb
  "CtrlGit › HEAD" durante la domanda, il repository vuoto dopo il sì su un `.git` rotto e i 15
  comandi che falliscono, i *restati dalle correzioni* (`git config` su un bare nella cartella,
  `repo/.git/worktrees/wt`, un `.git` link detto "bare", *File > Open* su un `.git` link verso il
  nulla); dai *Punti aperti della review 2026-12-01*, fase 1;
- area 2: *Trovati dalla fase 4*; dai *Punti aperti della review 2026-12-01* le fasi 2, 3, 4 e
  4b; dai *Visti nella finestra vera* il file *Assume Unchanged* in stage già cancellato dopo
  *Discard all changes*; le classi del generatore (1 800 casi nuovi con i soli filtri noti);
- percorsi B: dai *Visti nella finestra vera* *Locally Ignored Files* tagliata in fondo, la riga
  tolta dalla selezione col ctrl-clic che resta evidenziata, i dialoghi dei sottomoduli.

## Fasi e stato

| Fase | Stato |
| :--- | :--- |
| 0. Baseline automatica | fatta: fmt e clippy puliti sulle tre piattaforme, suite 2672 passati, 0 falliti, 33 ignorati su Linux (sezione 1) |
| 1. Correttezza e sicurezza per aree | fatta: 2 subagenti (Opus, effort high); area 1 un critico (C1), un alto, due bassi; area 2 un critico (C2), due medi, un basso; generatore 2 400 casi senza classi nuove |
| 2. Percorsi dell'utente | fatta: 2 subagenti (Opus), 17 test e2e e la finestra vera su Xvfb (sezioni 5 e 8) |
| 3. Semantica git e completezza | fatta, dentro l'area 2 e i percorsi B: B12 (palette) |
| 4. Prestazioni | fatta, a macchina ferma dopo i revisori (sezione 9): M6, la lista di `big-sparse` di nuovo +10 % |
| 5. Documentazione | fatta (Sonnet): D1–D5, D6 dai percorsi |
| 6. Passata avversaria | fatta (Fable 5.2): un alto (A2), due bassi (sezione 6) |
| 7. Stesura e piano di correzione | fatta (sezioni 2–4 e 12); nessuna correzione prima della risposta di Matteo |

## 1. Baseline

Su Linux nativo (`omarchy`, questa macchina, Rust 1.99.1 di Arch), al commit `8a5766c`, uguale a
`origin/main`; questa macchina è quella della suite nativa Linux, quindi non serve una sessione a
parte:

- `cargo fmt --all --check`: pulito.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: nessun avviso.
- clippy per `aarch64-apple-darwin` e `x86_64-pc-windows-msvc` (`ctrlgit-core` e `ctrlgit-ui`,
  toolchain rustup 1.99.1 in `~/.cache/ctrlgit-cross`): nessun avviso.
- `cargo test --workspace --locked --no-fail-fast`: **2672 passati, 0 falliti, 33 ignorati**, in
  346 secondi (compilazione compresa), 108 binari (review del mattino, a `185446d`: 2590 passati,
  33 ignorati).

Windows e macOS: la suite non è stata lanciata (sezione *Cosa non si è potuto controllare*).

## 2. Riepilogo dei punti

Ogni punto è stato controllato da me sul codice; quelli riprodotti hanno girato di nuovo, nella
cartella target del loro revisore, prima di essere scritti qui. Le sigle fra parentesi sono quelle
dei rapporti (T area 1, G area 2, O percorsi A, U percorsi B, D documentazione).

### Critici

| # | Punto | Dove | Stato |
| :--- | :--- | :--- | :--- |
| C1 | All'avvio una cartella senza un `.git` suo si apre senza la domanda di fiducia, e git ci esegue i comandi del repository (un filtro, `gpg.program`) | `app.rs:1253`, `:1278`, `:1716`; `app/repo_tabs.rs:408`; `trust.rs:49` | Riprodotto (core ed e2e) |
| C2 | *Initialize and Open This Submodule* (e *Initialize*) riscrive senza domanda un file dell'utente nella cartella quando il clone è ancora in `.git/modules` | `app/actions.rs:323-347`; `ops/submodule.rs:19` | Riprodotto (core, e2e, finestra vera) |

### Alti

| # | Punto | Dove | Stato |
| :--- | :--- | :--- | :--- |
| A1 | Un `include.path` verso una FIFO nel repository sopra blocca per sempre l'avvio, *File > Open* e il trascinamento: `git rev-parse --show-toplevel` senza limite di tempo sul thread dell'interfaccia | `git/discover.rs:146`; `app.rs:1253`, `:1278`; `app/repo_tabs.rs:47`, `:517` | Riprodotto (core) |
| A2 | In uno sparse checkout, a Cestino acceso, un file *Skip Worktree* cambiato e dato a un discard va nel Cestino e git non lo rimette: *Discard all changes* dice fatto, il file tracciato manca dal disco e `git status` è pulito; il discard della sua riga fallisce dopo che il Cestino l'ha preso (passata avversaria, N1) | `ops/working_tree_guard.rs` (`bin_planned`, `run_guarded` circa `:3293`, `:1269`); `git/exec.rs:1149-1151` | Riprodotto (core, cono e non cono, lettura in processo e con git) |

### Medi

| # | Punto | Dove | Stato |
| :--- | :--- | :--- | :--- |
| M1 | Un gitlink tolto solo dall'indice (`git rm --cached`, non ancora in un commit) resta nella lista dei sottomoduli e il suo *Update* fallisce: la regola di `0607c3f` guarda `HEAD`, git guarda l'indice | `git/parse.rs:1526` | Riprodotto (core, lettura in processo accesa e spenta) |
| M2 | *Deinitialize Submodule…* con *Force* e il Cestino acceso cancella per sempre i file cambiati e non tracciati senza nominarli: il dialogo è un testo fisso, `deinit_preview` non è usato dall'interfaccia, la guida dice che usa il Cestino "come il dialogo l'ha detto" | `app/prompt_modal.rs:4410-4447`; `docs/USER_GUIDE.md:289` | Riprodotto (finestra vera) |
| M3 | *Don't Open* all'avvio tiene il repository rifiutato fra le schede **e** come ultimo repository: ogni avvio dopo richiede la stessa domanda | `app.rs:1306-1319`, `:1709-1711`; `app/prompt_modal.rs:2246-2248` | Riprodotto (e2e e finestra vera) |
| M4 | A 800×500, la misura minima della finestra, la prima schermata non mostra nessuno dei suoi tre pulsanti (colonna centrale di circa 160 px, barra degli strumenti su cinque righe, menu *View* sparito) | `app/graph_tab.rs:1686-1735`; `apps/ctrlgit/src/main.rs:29` | Visto nella finestra vera (screenshot) |
| M5 | Il trascinamento di una cartella non segue le regole di *File > Open Repository*: un `git rev-parse` che fallisce per una cartella fuori da un repository, un repository bare con il messaggio generico, un `.git` link verso il nulla rifiutato dove l'avvio chiede | `app/repo_tabs.rs:513-516` contro `:40-53` | Riprodotto (e2e) |
| M6 | Prestazioni: la lista di un repository sparse (`big-sparse`, 100 000 file) passa da 24,7 a 27,3–27,5 ms (+10 %) dal `438761a`, che non tocca `inproc.rs`: il compilatore torna a mettere in linea codice dentro `index_to_walk`, lo stesso effetto che il `#[cold]` del mattino (`0ad4c10`) aveva tolto | `git/inproc.rs` (`index_to_walk`); causa in `438761a` | Riprodotto (benchmark, bisezione) |

### Bassi

| # | Punto | Dove | Stato |
| :--- | :--- | :--- | :--- |
| B1 | Un gitlink marcato *Assume Unchanged* con un commit in stage perde il segno con *Discard all changes* (niente perso: il sottomodulo torna al commit registrato) | `ops/working_tree_guard.rs:551`, `:1497` | Riprodotto (core) |
| B2 | La cache "non esegue niente" calcola `check_key` dopo la lettura del thread: un `.git` file cambiato nel frattempo segna come letta una Git directory mai letta | `app/repo_tabs.rs` (`take_trust_check`) | Dedotto |
| B3 | *File > Open* o il trascinamento della cartella di C1 dicono "is no longer a Git repository; removed from the list" e la tolgono dalla lista | `app/repo_tabs.rs` (`open_repository_now`) | Verificato sul codice |
| B4 | Una cartella `.git` (o una sua sottocartella) data, scelta o trascinata fa prima un `git rev-parse` che fallisce | `git/discover.rs:146-152` | Riprodotto (e2e) |
| B5 | Esc sulla domanda di fiducia la chiude senza dire niente; *Don't Open* dice *Not opened* | `app/shortcuts.rs:678-680` | Riprodotto (e2e) |
| B6 | Il messaggio di *Don't Open* comincia dal percorso intero, e la barra di stato taglia il nome del repository | `app/prompt_modal.rs:2247` | Visto nella finestra vera |
| B7 | Un `.git` con permessi 000 all'avvio è detto "not a Git folder Git uses"; la causa è un permesso | `trust.rs:236` | Riprodotto (e2e) |
| B8 | Un repository cancellato mentre è aperto tiene grafo e modifiche a schermo, solo *Failed to refresh repository* (di prima) | — | Visto nella finestra vera |
| B9 | Merge tool, intestazione su una riga a 1280 px: il nome del file diventa "…" (di prima) | `inspector/conflict_merge/render.rs:337` | Visto nella finestra vera |
| B10 | Merge tool: le note delle risposte dell'AI aperte, o uno strumento stretto, spingono l'Output sotto la finestra (di prima) | `inspector/conflict_merge/render.rs:179` | Visto nella finestra vera |
| B11 | Inspector largo circa 210 px: l'etichetta *Push* va a capo a ogni lettera (di prima) | `inspector/mod.rs:2682` | Visto nella finestra vera |
| B13 | La corsia della barra di scorrimento di `ea4dc68` c'è solo nella lista delle modifiche: nel pannello dei conflitti di un merge gli ultimi 10 pt di *Mark all resolved*, *Restart conflicts* e *Stage all* sono della barra quando le liste scorrono (passata avversaria, N2) | `inspector/operation_panel.rs:575-581`; egui 0.37 `scroll_area.rs:1428-1468` | Verificato sul codice e sul sorgente di egui |
| B14 | Tab nelle intestazioni delle sezioni va da destra a sinistra (*Stage all*, *Discard all*, poi il titolo), al contrario di ciò che si vede; nuovo da quando il titolo è focalizzabile (`dc98dd6`) (passata avversaria, N3) | `inspector/mod.rs:1590-1665`; `panel_kit.rs:22-37`; egui `memory/mod.rs:665-690` | Verificato sul codice e sul sorgente di egui |
| B12 | Completezza: nella palette mancano *Open / Initialize and Open This Submodule* e *Deinitialize Submodule…* (di prima) | `modals/command_palette.rs:527-535` | Verificato sul codice |

### Documentazione

| # | Punto | Dove | Stato |
| :--- | :--- | :--- | :--- |
| D1 | Il testo di *Not opened* è `Not opened: <nome> is not a Git repository (<percorso>)`, la guida e il CHANGELOG scrivono `<folder>` senza percorso | `USER_GUIDE.md:524`, `CHANGELOG.md:66`; `app/repo_tabs.rs:1027` | Verificato sul codice |
| D2 | `ARCHITECTURE.md` non dice di `repository_to_open` né dell'ordine dell'avvio | `ARCHITECTURE.md:53` | Verificato sul codice |
| D3 | Il paragrafo della fiducia è fermo a prima delle fasi del 01/12 (Git folder letto come git, `modules/`, gitlink senza `.gitmodules`, `help.autoCorrect`, `core.hooksPath` relativo) | `ARCHITECTURE.md:274` | Non verificato (rapporto del revisore) |
| D4 | `reveal` è un parametro di `section_title`, non una funzione; manca `toggle_title` | `ARCHITECTURE.md:549`; `disclosure.rs:50-72` | Non verificato (rapporto del revisore) |
| D5 | La voce del CHANGELOG sul primo avvio fuori da un repository è tutta in *Fixed*: i due pulsanti nuovi e la cartella proposta per clone e init sono *Changed* | `CHANGELOG.md` | Verificato sul codice |
| D6 | La guida dice che *Deinitialize Submodule…* usa il Cestino come l'ha detto il dialogo: il dialogo non lo dice (M2) | `USER_GUIDE.md:289` | Riprodotto (con M2) |

Lasciato fuori: la guida scrive *Recycle Bin* e il CHANGELOG *Trash* (rapporto della
documentazione): la guida dice altrove che è il nome di Windows e *Trash* su macOS e Linux, quindi
non è un errore.

## 3. Critici e alti, nel dettaglio

### C1. All'avvio una cartella senza un `.git` suo si apre senza la domanda di fiducia

- **Dove**: `app.rs:1253` (cartella data) e `:1278` (cartella corrente) prendono ciò che
  `discover::repository_to_open` restituisce; `trust_key` (`trust.rs:49`) è `None` quando la
  radice non ha un `.git`, quindi `trust_known` (`app/repo_tabs.rs:408`) è `None` e
  `app.rs:1716` apre con `open_at_startup`, senza alcun controllo. `open_repository_now`
  rifiuta la stessa radice (controlla `has_dot_git`), l'avvio no.
- **Cosa succede**: due forme, tutte e due da un archivio scaricato.
  - `core.worktree`: `evil/.git/config` ha `core.worktree=../w` e un `filter.evil.clean`;
    `w/.gitattributes` assegna il filtro ai `.txt`. `ctrlgit evil/w`, o CtrlGit avviato dentro
    `evil/w` senza niente di salvato: `--show-toplevel` dà `evil/w`, che non ha `.git`; la
    prima lettura dello stato esegue il filtro.
  - `core.bare=true` nel `.git/config` di un working tree, con `gpg.program` e un commit firmato:
    una sottocartella data (`ctrlgit evil/src`, *Apri con CtrlGit* sulla sottocartella) fa
    fallire `--show-toplevel`, la sottocartella si apre da sé, git usa `evil/.git`
    (`safe.bareRepository=explicit` permette il `.git` implicito) e il `%G?` del grafo esegue
    `gpg.program`.
- **Età**: la cartella data c'era già prima del `185446d`; `438761a` e `d1d423c` l'hanno estesa
  alla cartella corrente. La roadmap dice chiuso "l'avvio su una cartella che non è la radice di
  un repository": per queste forme non lo è.
- **Riproduzione**: `finding_a_working_tree_moved_by_core_worktree_has_no_trust_key_and_runs_a_filter`,
  `finding_a_subfolder_of_a_repository_set_bare_opens_with_no_trust_key` (core);
  `finding_a_folder_core_worktree_names_opens_unasked_and_runs_the_filter`,
  `finding_a_subfolder_of_a_repository_set_bare_opens_unasked_and_runs_gpg_program` (e2e, cartella
  data e cartella corrente). Rilanciati: verdi, il file segnale c'è.
- **Correzione proposta**: una radice senza `.git` suo non è mai "niente da chiedere". All'avvio
  lo stesso `has_dot_git(root)` di `open_repository_now` (non aperta, con un messaggio);
  `repository_to_open` restituisce `None` quando la radice di git non ha un `.git`, o quando
  `--show-toplevel` fallisce con un `.git` sopra; `trust_known` tratta una chiave `None` su un
  percorso non vuoto come "chiedi".
- **Test di regressione**: i quattro test, rovesciati: nessun file segnale, la domanda o il
  messaggio *Not opened*.

### C2. *Initialize and Open This Submodule* riscrive un file dell'utente

- **Dove**: `app/actions.rs:323-347` (`856a6ee`): i file dell'utente nella cartella fermano il
  clic solo quando il clone non c'è (`no_clone`); altrimenti `ops::update_submodules`, cioè `git
  submodule update --init` (`ops/submodule.rs:19`). Lo stesso comando per *Initialize* e
  *Update* del menu (di prima).
- **Cosa succede**: per un sottomodulo mai estratto git usa `checkout -f` (`subforce` quando il
  commit di partenza è nullo, `run_update_procedure` di git): un file dell'utente con lo stesso
  nome di un file del commit registrato è riscritto, git esce con 0, niente nel Cestino (acceso),
  la barra dice *Initialized submodule 'mods/sub'*. Il commento del codice dice che git estrae
  "accanto a quei file": vero solo per i nomi che il sottomodulo non ha.
- **Riproduzione**: *Deinitialize* di `sub`, poi un `sub/x` dell'utente, poi il clic.
  `finding_initialize_after_deinit_writes_over_a_users_file_in_the_folder` (core),
  `finding_initialize_and_open_writes_over_a_users_file_named_like_a_tracked_one` (e2e), e nella
  finestra vera (screenshot `34_s2_menu.png`, `35_s2_after.png` del revisore). Rilanciati: verdi.
- **Correzione proposta**: rifiutare con la cartella non vuota anche quando il clone c'è, con lo
  stesso messaggio che nomina i file; oppure confrontare la cartella con `ls-tree <commit
  registrato>` letto dal clone, nominare i file in collisione e metterli nel Cestino prima. Lo
  stesso per *Initialize* e *Update* di un sottomodulo non estratto.
- **Test di regressione**: i due test, rovesciati; più *Initialize* dal menu.

### A1. Una FIFO inclusa dalla config del repository sopra blocca l'avvio per sempre

- **Dove**: `discover::find_repo_root` (`git/discover.rs:146`) esegue `git rev-parse
  --show-toplevel` senza limite di tempo, sul thread dell'interfaccia: `from_context`
  (`app.rs:1253`, `:1278`), *File > Open* (`app/repo_tabs.rs:47`), il trascinamento (`:517`).
- **Cosa succede**: `include.path=inc` con `.git/inc` una FIFO: avviare CtrlGit in una
  sottocartella, darla o sceglierla blocca l'app prima della finestra, o la congela, per sempre.
  È il solo git lanciato prima della domanda senza i 10 s che M3 della review del mattino ha dato
  al `git config` del controllo.
- **Riproduzione**: `finding_repository_to_open_waits_for_good_on_a_fifo_the_settings_include`
  (core: resta fermo più di 5 s, poi il test sblocca la FIFO). Rilanciato: verde.
- **Correzione proposta**: trovare la radice con la stessa camminata su disco che
  `repository_to_open` già fa (`dot_git_of` per ogni cartella sopra), senza git; o eseguire quel
  git con `git_exec_bytes_within` e un limite.
- **Test di regressione**: il test, rovesciato (risposta entro il limite).

### A2. Sparse checkout e Cestino: un file tracciato sparisce senza avviso

- **Dove**: `ops/working_tree_guard.rs`: il guard decide cosa mettere nel Cestino dalla vista di
  git (`bin_planned`), poi `git reset` e `git checkout -- .` (`run_guarded`, circa `:3293`); per
  il discard di un file il messaggio a `:1269`. CtrlGit lancia git con `GIT_OPTIONAL_LOCKS=0`
  (`git/exec.rs:1149-1151`).
- **Cosa succede**: con `core.sparseCheckout=true` git (dalla 2.36) toglie *in memoria* il bit
  *Skip Worktree* a un file presente su disco e lo tratta come un file normale (` M`); con
  `GIT_OPTIONAL_LOCKS=0` il file dell'indice tiene il bit. Il guard lo vede cambiato e lo mette
  nel Cestino; da lì il file non c'è e il bit torna a valere: `git checkout -- .` lo salta, `git
  checkout -- <file>` dice *did not match any file(s) known to git*. *Discard all changes* dice
  fatto, la domanda non nomina niente, il file tracciato manca dal disco, l'indice dice `S` e `git
  status` è pulito; la versione modificata è nel Cestino, quella del commit da nessuna parte su
  disco. Il discard della riga dice *The Trash took the files to discard, then git failed*. A
  Cestino spento git scrive la versione del commit e il segno diventa `H`. Basta marcare il file
  dal menu di CtrlGit (*Skip Worktree*) in un repository sparse, o un file fuori dai pattern
  scritto dall'utente.
- **Riproduzione**: `finding_sparse_checkout_marked_file_is_missing_and_hidden_after_discard_all_with_the_bin`,
  `finding_sparse_checkout_marked_file_discard_fails_after_the_bin_took_it` (core; cono e non
  cono, con e senza sparse index). Rilanciati: verdi.
- **Gravità**: il revisore lo dava Medio; qui è Alto perché un'azione dice fatto e lascia un file
  tracciato mancante e nascosto (risultato sbagliato senza avviso). Niente è perso per sempre: la
  versione modificata è nel Cestino, quella del commit nella storia.
- **Correzione proposta**: in uno sparse checkout, prima che il Cestino prenda qualcosa, rendere
  il file dell'indice uguale a ciò che git ha detto (`git update-index --no-skip-worktree --` dei
  file da mettere nel Cestino che hanno il bit nell'indice), o `--ignore-skip-worktree-bits` sul
  checkout dei soli file presi; in alternativa rifiutare nella domanda, come M1 del mattino per il
  restore. È la stessa classe di M1: prima il Cestino, poi git che lascia fuori il file.
- **Test di regressione**: i due test, rovesciati, con il Cestino acceso e spento.

## 4. Medi e bassi: correzioni proposte

- **M1**: decidere sull'indice (un gitlink di stage 0, o in conflitto), non su `HEAD`; una
  cancellazione in stage (`D sub` in `working.staged`) toglie la voce. Test:
  `finding_a_gitlink_removed_from_the_index_only_is_still_listed_and_update_fails`.
- **M2**: il dialogo legge `deinit_preview` (o `submodule_uncommitted`) e nomina ciò che *Force*
  cancella e dove va, come *Delete This Submodule…*; il lavoro va nel Cestino quando è acceso,
  come promette la guida. È la classe "la regola giusta in un posto, assente nel fratello" (`e0f0e9d`
  ha corretto *Delete* e *Discard Submodule Changes*).
- **M3**: salvare le schede e `last_opened_repo` dopo la risposta, o togliere il repository
  rifiutato da entrambi su *Don't Open* (anche da `openRepoTabs` quando è l'unica scheda rimasta).
  Copre anche la voce della roadmap "la scheda del repository rifiutato resta".
- **M4**: la prima schermata in una `ScrollArea`, o i pannelli laterali che cedono larghezza quando
  non c'è un repository (la barra laterale vuota non ha niente da mostrare).
- **M5**: `open_dropped_folders` passa per la stessa funzione di `open_picked_folder` (il cancello
  `may_be_in_a_repository`, il controllo del bare, `has_dot_git` con `lstat`).
- **B1**: rimarcare anche i gitlink marcati il cui commit in stage il reset riporta indietro.
- **B2**: calcolare `check_key` sul thread insieme a `commands_run_by` e mandarli insieme.
- **B3**: il messaggio dice perché (una cartella senza `.git`, che git apre per la config di un
  altro repository) e non la toglie dalla lista; con C1 corretto diventa *Not opened*.
- **B4**: in `find_repo_root` la ricerca del working tree di una cartella `.git` prima di git.
- **B5**: Esc sulla domanda di fiducia passa per lo stesso ramo di *Don't Open*.
- **B6**: il nome prima, poi il percorso fra parentesi, come i messaggi di `d1d423c`.
- **B7**: distinguere un `.git` illeggibile per permesso (*could not be read: permission denied*).
- **B8–B11**: in roadmap (di prima, interfaccia).
- **B13**: `keep_clear_of_scroll_bar(ui)` come prima riga della `ScrollArea` di `operation_panel_files`.
- **B14**: registrare prima la risposta del titolo (misurare i pulsanti, poi disporre da sinistra a destra), o accettarlo e scriverlo.
- **B12**: le due voci nella palette, con quando possono girare (skill `feature-completeness`).
- **D1–D6**: le frasi proposte dal revisore della documentazione, nella fase della documentazione.

### Voci della roadmap ricontrollate sul codice nuovo

Su `8a5766c`:

- **Fatte** (da togliere dalla roadmap alla chiusura): la breadcrumb "CtrlGit › HEAD" mentre la
  domanda è su; una cartella che non è un repository, data all'avvio o corrente, non si apre più
  come un repository vuoto (*restati dalle correzioni*, primo punto).
- **Restano**, confermate con un test o sul codice:
  - apertura (*Visti nella finestra vera*): la scheda rifiutata dopo *Don't Open* (ora M3, con
    l'ultimo repository); *Not opened* che resta dopo la fiducia e l'apertura; il sì su un `.git`
    rotto, 11 comandi che falliscono a ogni refresh con un `.git` vuoto e 15 con un `.git` file che
    non nomina niente, *Git doesn't know your name* falso e *Repository refreshed* (anche un
    `.git` con permessi 000 sotto un repository aperto: 14 comandi, 11 falliti); `git config` su un
    bare nella cartella stessa (voluto); `repo/.git/worktrees/wt`; un `.git` link a una Git
    directory separata detto "bare"; *File > Open* su un `.git` link verso il nulla
    (`is_git_repo` usa `Path::exists`, `git/discover.rs:89-92`); il remote locale `~utente/x`;
  - fiducia (*Punti aperti della review 2026-12-01*, fase 1): tutti, comportamenti voluti; un
    `help.autocorrect` senza valore esegue davvero il suggerimento con Git 2.56 ed è contato;
  - guard e sottomoduli: tutte le voci di *Trovati dalla fase 4*; le fasi 2, 3, 4 e 4b dei *Punti
    aperti* (la riga `?? keep.txt/` per un file tracciato non marcato sostituito da un annidato
    c'è ancora, con `ignoreCase` vero e falso; un file non marcato sostituito da un link ora è
    uguale a git); il file *Assume Unchanged* in stage e già cancellato dopo *Discard all changes*;
  - interfaccia: *Locally Ignored Files* tagliata ora solo a 800×500; la riga tolta col ctrl-clic
    che resta evidenziata; *Show in File Manager* e *Open in Terminal* spenti su un sottomodulo
    non estratto (`sidebar/mod.rs:4501`); i messaggi della barra di stato che spariscono dopo 5 s e
    tagliati a 1280 px. La domanda goffa di *Discard Submodule Changes* a Cestino spento non si è
    potuta vedere: il dialogo blocca le impostazioni, quindi anche "il Cestino cambiato mentre il
    dialogo è aperto" non si raggiunge dall'interfaccia.
- **Generatore di invarianti**: 2 400 casi nuovi (semi `0x9e3779b97f4a7c15`, `0x2545f4914f6cdd1d`,
  `0xc0ffee1201b` da 300 e `0x5eed1201b0b` da 1 500), verdi con i soli filtri noti (classi 1, 8,
  9, 3, 12).

## 5. Percorsi dell'utente

Due subagenti (Opus) hanno *usato* l'app: 14 test e2e per l'apertura (`flows_r1201b_open.rs`) e 3
per l'interfaccia (`flows_r1201b_ui.rs`), tutti verdi (i `finding_*` passano finché il difetto
c'è), e la finestra vera su Xvfb con build debug, `CTRLGIT_CONFIG_DIR` separato e repository usa e
getta. Hanno retto:

- **avvio**: da `/`, dalla home, da una cartella fuori da un repository, da un bare, da una
  cartella data: prima schermata o *Not opened* giusto, 0 processi git (uno `git config` solo
  quando si apre la scheda Init); `.git` link verso il nulla, `.git` file che non nomina niente,
  `.git` vuoto: la domanda, 0 git prima della risposta; sottocartella, `.git`, `.git/refs`: il
  working tree, 2–3 git;
- **prima schermata**: i tre pulsanti di una larghezza a 1280 e 1600 px; *Create* apre la scheda
  Init; avviato da `/`, la cartella proposta per clone e init è la home; un clone in corso tiene
  la sua scheda;
- **domanda di fiducia**: chiesta da un repository aperto, *Don't Open* tiene quello corrente e
  non aggiunge schede; riaperta e accettata, apre, e *Repository refreshed* sostituisce il *Not
  opened* rosso; Ctrl+Tab e il trascinamento bloccati mentre è su;
- **frecce** (`disclosure.rs`): freccia, titolo e spazio dopo il titolo aprono e chiudono
  *Unstaged*; le cartelle dell'albero non si richiudono al frame dopo; *Conflicted Files* e le
  risposte dell'AI del merge tool; *Unstaged* con 10 050 file subito; Spazio e Invio sulla freccia
  col fuoco la girano e non mettono in stage il file mostrato; una sezione chiusa resta chiusa dopo
  un cambio di repository e il ritorno (test);
- **corsia della barra di scorrimento**: i `+` a sinistra della barra, il clic mette in stage; i
  pulsanti delle intestazioni cedono in un inspector stretto; la `✕` di *Locally Ignored* libera;
- **barra del merge tool**: le frecce ferme fra i conflitti 1–5, su una e due righe; *Asking the
  AI…* tiene la larghezza; una richiesta all'AI fallita è detta; *Combine* non provato (nessun
  conflitto con righe in comune);
- **conteggio di *Changes***: 9, 99, 999, 1 600 nel badge; 10 050 dà *9999+*, anche a 800 px;
- **sottomoduli**: *Initialize and Open* senza clone e con file dell'utente non esegue niente e li
  nomina; *Discard Submodule Changes* con *Also delete untracked* mette tutto nel Cestino e
  riporta HEAD;
- **restore** di un file a Cestino acceso: *(what was replaced is in the Trash)*, il file nel
  Cestino.

Non provati: restore di più file e a Cestino spento (coperti da `restore.rs`), le cartelle dello
sparse checkout, le categorie di *Repositories* e le intestazioni di Compare a schermo (coperti
da `sections.rs`), 1920 px, l'annullamento durante un job dei sottomoduli.

## 6. Passata avversaria

Fable 5.2, con la lista di tutti i punti delle altre passate, ha cercato solo ciò che mancava: 4
test (`flows_r1201b_adv.rs`). Nuovi: A2 (N1), B13 (N2), B14 (N3). Ha retto:

- le forme dell'indice che i test delle correzioni non usano (v4, split index, split con v4,
  `feature.manyFiles`, untracked cache), lettura in processo e con git, Cestino acceso e spento:
  dopo *Discard all changes* i segni tornano (`h`, `h`, `S`), i contenuti restano, `fsck` pulito,
  la lista in processo uguale a quella di git (gix 0.58 unisce i flag dell'indice condiviso);
- la regola dei gitlink di `0607c3f` contro `git submodule status` con `ignore = all`/`dirty`,
  `diff.ignoreSubmodules=all`, un ramo senza commit, il gitlink marcato; il cursore del refresh;
- `disclosure.rs` letto contro egui 0.37: `Sense::click()` è anche focalizzabile, un clic non dà
  il fuoco, gli id per sezione non collidono, `reveal` e un clic nello stesso frame finiscono
  chiusi, il rettangolo del titolo non copre i pulsanti;
- `keep_clear_of_scroll_bar` con uno stile non flottante (nessuna larghezza contata due volte);
  le larghezze della barra del merge tool rimisurate a ogni frame (zoom e font);
- la domanda di fiducia nel tempo: una seconda apertura durante il controllo, lo stesso percorso
  chiesto due volte (un solo thread), un dialogo Init o Clone sopra la domanda;
- il Cestino com'è stato chiesto (`with_the_bin_as_asked` per thread, nessun discard che legge
  l'impostazione da un altro thread); l'avvio con un file dato, un `.git` file dato, una cartella
  non aperta con un ultimo repository.

## 7. I test di questa review

39 test esplorativi, in [`CODE_REVIEW_2026-12-01b_tests/`](CODE_REVIEW_2026-12-01b_tests/README.md):
nel core `flows_r1201b_trust.rs` (4), `flows_r1201b_guard.rs` (9), `flows_r1201b_adv.rs` (4); e2e
`flows_r1201b_trust.rs` (5), `flows_r1201b_open.rs` (14), `flows_r1201b_ui.rs` (3). Tutti verdi su
`8a5766c`, rilanciati da me nella cartella target del loro revisore prima di scrivere i punti. Non
si compilano da lì: ogni fase di correzione copia i test dei suoi punti nella suite vera e li
rovescia. I `mod` di `e2e_tests/mod.rs` sono tolti.

## 8. Finestra vera

Dentro i percorsi (sezione 5): build debug di `8a5766c` su Xvfb, `CTRLGIT_CONFIG_DIR` in una
cartella usa e getta, repository usa e getta, clic con XTest, la traccia dei comandi git per
contarli; screenshot nello scratchpad della sessione (non conservati nel repository). Ciò che solo
la finestra vera ha mostrato: M4 (la prima schermata a 800×500: nei test headless la barra va su
due righe e i pulsanti si vedono), M2 e C2 col Cestino reale (`/tmp/.Trash-1000` invariato), B6,
B8–B11. Le istanze e Xvfb sono state chiuse per PID.

## 9. Prestazioni

Release, Linux (`omarchy`), a macchina ferma dopo i revisori (carico circa 1); `185446d` e
`8a5766c` (sorgenti da `git archive`, una cartella target ciascuno) alternati, tre coppie; i
repository costruiti di nuovo con `scripts/bench_repos.py` in `~/.cache/ctrlgit-review/perf1201b/repos`.
`bench_status` dà la mediana di 15 letture. Attenzione per chi rifà le misure: `git archive` dà ai
file la data del commit, e cargo riusava i binari di una cartella target copiata; i sorgenti vanno
toccati prima della build (i due binari sono stati confrontati).

| Misura | `185446d` | `8a5766c` |
| :--- | :--- | :--- |
| Lista, `big-sparse` (100 000 file, cono) | 24,7 / 24,7 / 24,7 ms | **27,3 / 27,3 / 27,5 ms** |
| Lista, `big-history` (5 000 modifiche) | 19,0 / 19,1 / 19,1 ms | 19,1 / 19,3 / 19,2 ms |
| Lista, `big-assumed` (3 000 file *Assume Unchanged*) | 18,9 / 19,2 / 18,9 ms | 20,9 / 20,7 / 20,6 ms |
| Processi git per lettura dello stato | 0 | 0 |
| `discard_all`, 20 000 + 5 000, Cestino acceso | 1,33 / 1,35 / 1,35 s, 8 processi | 1,33 / 1,33 / 1,34 s, 8 processi |
| Lo stesso con 1 000 file *Assume Unchanged*, 100 con una modifica in stage | 1,51–1,54 s, 8 processi, **working tree non pulito dopo** | 1,51–1,53 s, 9 processi, pulito |
| Dal clic alla domanda, *Discard all changes* (7 000 percorsi; Cestino spento / acceso) | 68,7–70,0 / 70,2–71,1 ms, 4 processi | 68,6–70,0 / 69,7–71,1 ms, 4 processi |
| Dal clic alla domanda, *Discard all* della lista | 63,2–63,7 ms, 3 processi | 62,9–64,2 ms, 3 processi |
| Dal clic alla domanda, 20 file e una cartella | 19,2–20,0 ms, 3 processi | 19,3–20,1 ms, 3 processi |
| *Discard all changes* confermato (Cestino spento) | 436–440 ms, 7 processi | 438–443 ms, 7 processi |
| `bench_submodules`, refresh completo con 50 sottomoduli | 2,53–2,58 ms | 2,62–2,66 ms |
| `bench_submodules`, tick che cambia (cursore) | 2,68–2,70 ms | 2,65–2,74 ms |
| `bench_workflows`, albero delle modifiche, fermo / scorrimento | 0,98–1,00 / 1,11–1,12 ms | 0,94–0,98 / 1,08 ms |
| `bench_workflows`, lista piatta, fermo / scorrimento | 0,93 / 1,05–1,06 ms | 0,89–0,92 / 1,01–1,04 ms |
| `bench_workflows`, commit largo mostrato, albero / piatto | 31–32 / 29 ms | 25 / 22 ms |
| `bench_conflicts`, conflitto grande fermo / scorrimento dei pannelli / dell'output | 2,82–2,85 / 2,85–2,88 / 3,21–3,24 ms | 2,81–2,86 / 2,81–2,90 / 3,19–3,27 ms |
| `bench_conflicts`, apertura del file di 20 000 righe | 310–314 ms | 310–317 ms |
| Avvio senza cartella, percorso a 20 livelli fuori da un repository | 1,01–1,05 ms (un `git rev-parse`) | 41–42 µs (nessun processo); 3 µs da `/`, 6 µs dalla home |

Lettura:

- **M6**: `big-sparse` +2,6 ms (+10,5 %) in tutte e tre le coppie. Bisezione con il solo
  `bench_status`: `2d819af` (il `#[cold]`) 24,8–25,2 ms, `093ad79` 24,7–24,9, **`438761a` 27,2**,
  dopo 27,0–27,9. `438761a` non tocca `inproc.rs` (fermo dal `0ad4c10`) e nessuna delle funzioni
  che cambia gira durante una lettura in processo; nel binario `index_to_walk` passa da 0x19d a
  0x10ee byte e `status_porcelain` si accorcia: il compilatore ha rimesso in linea lo stesso
  codice che il `#[cold]` aveva tenuto fuori. La correzione del mattino era fragile: un cambio
  altrove la annulla. Proposta: tenere fuori linea in modo esplicito ciò che `index_to_walk` non
  deve portarsi dentro (`#[inline(never)]` sulla copia condivisa dell'indice e sul suo drop, o sulla
  funzione che lo usa), verificato con `bench_status` su `big-sparse`; e un controllo che lo
  ricordi (il benchmark nella lista di `verify` quando si tocca il core).
- `big-assumed` +9–10 %: è il costo noto e accettato della fase 4 (al mattino 21,3–21,5 ms con il
  `#[cold]`).
- `577b0d7` mantiene la promessa: nessun processo in più senza file marcati, uno solo (`git
  update-index --assume-unchanged` dopo il reset) con 100 file marcati in stage, tempo uguale; su
  `185446d` il benchmark si fermava dopo la misura perché quei 100 file restavano modificati, il
  difetto che il commit corregge.
- Sottomoduli, refresh completo +2,5–4 % in tutte le coppie, sotto la soglia del 5 %
  (`read_submodules_and_unlisted`); il cursore uguale.
- Interfaccia: le intestazioni di `disclosure.rs`, la corsia della barra di scorrimento e le
  misure della barra del merge tool non costano niente di misurabile; i frame sono il 2–5 % più
  veloci, *commit largo mostrato* da 29–32 a 22–25 ms (causa non trovata, non è un peggioramento).
- Avvio senza cartella: la camminata su disco costa 42 µs a 20 livelli, senza processi, dove prima
  c'era un `git rev-parse` e poi circa 15 comandi falliti a ogni refresh.

Non misurato: Windows con l'antivirus.

## 10. Documentazione

Un subagente (Sonnet) ha confrontato `README.md`, `docs/USER_GUIDE.md`, `docs/ARCHITECTURE.md`,
`CHANGELOG.md` e il `--help` con il codice di `8a5766c`: nessun nome di azione sbagliato, nessuna
frase che faccia perdere dati. Confermati sul codice, tra l'altro: *Initialize and Open This
Submodule*, i tre pulsanti della prima schermata, l'ordine dell'avvio (guida, README e `--help`
d'accordo), la cartella proposta per clone e init, il badge *9999+*, i messaggi del restore col
Cestino, i pulsanti di riga. I punti sono D1–D6 (sezione 2); D6 viene dai percorsi B.

## 11. Cosa non si è potuto controllare

- Windows e macOS a run time (solo clippy): C1 con le forme dei percorsi di Windows; A1 non ha un
  equivalente diretto su Windows (una FIFO; una named pipe come `include.path` non è stata
  provata); B14 con le scorciatoie di macOS.
- Windows con l'antivirus: il costo della camminata su disco dell'avvio (42 µs su Linux) e di
  M6.
- *Combine* della barra del merge tool (nessun conflitto con righe in comune), 1920 px, il restore
  di più file e a Cestino spento a schermo, l'annullamento durante un job dei sottomoduli.
- La domanda goffa di *Discard Submodule Changes* a Cestino spento: il dialogo blocca le
  impostazioni.
- Account e servizi veri: nessun punto li tocca.

## 12. Piano di correzione

### Lettura d'insieme

Le correzioni del mattino e delle prove a schermo mantengono quasi tutte le loro promesse (sezioni
5, 6 e 9): la lista e la domanda dei discard costano uguale, la prima schermata non lancia git, le
frecce funzionano ovunque, i segni *Assume Unchanged* tornano in ogni forma dell'indice. I due
critici sono la stessa forma della lettura d'insieme delle due review precedenti, **la regola
giusta in un posto e assente nel fratello**: C1, `open_repository_now` rifiuta una radice senza
`.git` e l'avvio no (e `438761a`/`d1d423c` hanno esteso il percorso senza controllo alla
cartella corrente); C2, il controllo dei file dell'utente c'è solo nel ramo senza clone. Lo
stesso per M2 (*Deinitialize* accanto a *Delete* corretto), M5 (trascinamento accanto a *File >
Open*) e B13 (la corsia della barra in una sola lista). A2 è la classe di M1 del mattino (prima il
Cestino, poi git che lascia fuori il file), in una forma che il generatore non costruisce (sparse
checkout). M6 dice che il `#[cold]` del mattino era fragile: serve un rimedio esplicito e un
modo di accorgersene.

### Fasi

Una fase, un commit, ognuna con la sua contro-revisione; il test del punto, rovesciato, è il test
di regressione. Le fasi 1–5 toccano file per lo più diversi e possono andare in parallelo (ondata
1; la 1 e la 2 toccano parti lontane di `app/prompt_modal.rs`); la 6 e la 7 dopo l'unione.

| Fase | Punti | Cosa | File principali | Stato |
| :--- | :--- | :--- | :--- | :--- |
| 1 | C1, A1, M3, M5, B2–B7 | **Apertura e fiducia**: una radice senza `.git` suo non apre mai senza domanda (avvio, cartella corrente, `trust_known`); la radice trovata su disco, senza `git rev-parse` sul thread dell'interfaccia; *Don't Open* all'avvio toglie scheda e ultimo repository; il trascinamento con le regole di *File > Open*; `check_key` dal thread; i messaggi (nome prima, permesso, Esc come *Don't Open*) | `app.rs`, `app/repo_tabs.rs`, `git/discover.rs`, `trust.rs`, `app/shortcuts.rs`, `app/prompt_modal.rs` (*Don't Open*) | fatta: `af0e2b2`, unita in `main` (`5a91f06`) |
| 2 | C2, M1, M2, D6, B12 | **Sottomoduli**: *Initialize (and Open)* rifiuta o nomina e mette nel Cestino i file dell'utente anche con il clone in `.git/modules`; la regola dei gitlink sull'indice; il dialogo di *Deinitialize* legge `deinit_preview` e usa il Cestino; le voci nella palette | `app/actions.rs`, `ops/submodule.rs`, `git/parse.rs`, `app/prompt_modal.rs` (*Deinitialize*), `modals/command_palette.rs` | fatta: `953e8bc`, unita in `main` (`a9aa069`) |
| 3 | A2, B1 | **Guard**: in uno sparse checkout il file dell'indice d'accordo con git prima del Cestino (o un rifiuto nella domanda); i gitlink marcati rimarcati dopo il reset; il generatore con la forma sparse | `ops/working_tree_guard.rs`, `tests/discard_invariants_generated.rs` | fatta: `caa7c4f`, unita in `main` (`4f1c061`) |
| 4 | M6 | **Prestazioni**: `index_to_walk` senza il codice che il compilatore ci rimette dentro, con un rimedio esplicito (`#[inline(never)]`), misurato su `big-sparse`, `big-assumed` e `big-history` | `git/inproc.rs` | fatta: `ee944f0`, unita in `main` (`2302d5e`): chiusa come effetto di disposizione del codice, allineamento solo nelle misure |
| 5 | M4, B13, B14 | **Interfaccia**: la prima schermata visibile a 800×500; la corsia della barra nel pannello dei conflitti; l'ordine di Tab nelle intestazioni | `app/graph_tab.rs`, `inspector/operation_panel.rs`, `inspector/mod.rs`, `inspector/panel_kit.rs` | fatta: `fab648d`, unita in `main` (`02b9e43`) |
| 6 | D1–D5 | **Documentazione**: le frasi del revisore e ciò che le fasi 1–5 non hanno già scritto | `docs/USER_GUIDE.md`, `docs/ARCHITECTURE.md`, `CHANGELOG.md` | fatta: D1–D5, più *Delete This Submodule…* nella guida (anche *Skip Worktree*, dalla contro-revisione dell'unione) e un commento di `app.rs` fermo a "one git" |
| 7 | — | **Chiusura**: B8–B11 (di prima) e le voci ricontrollate che restano nella roadmap, quelle fatte tolte (la breadcrumb, la cartella che non è un repository), la frase "chiuso" del passo 2 corretta (C1); la riga in `docs/reviews/README.md`; poi la verifica su Windows e la release (`/release`, avviata da Matteo) | `docs/ROADMAP.md`, `docs/reviews/` | fatta: nella roadmap *Punti aperti della review 2026-12-01b* (B8–B11 e gli aperti delle fasi), la voce Windows e macOS allargata (sezione 11), le voci fatte tolte (la breadcrumb, la cartella che non è un repository, e quelle chiuse dalla fase 1: *Not opened* che restava dopo la fiducia, la scheda rifiutata che restava, *File > Open* e il trascinamento su un `.git` link verso il nulla), la frase del passo 2 corretta; la riga in `README.md` chiusa. Restano la verifica su Windows e `/release`, che avvia Matteo |

### Com'è andata

- Fasi 1–5 in cinque sessioni parallele, ognuna con la sua contro-revisione e `verify`; commit
  `af0e2b2`, `953e8bc`, `caa7c4f`, `ee944f0`, `fab648d`, unite in `main` il 02/12/2026 (`a9aa069`,
  `4f1c061`, `2302d5e`, `5a91f06`, `02b9e43`). Conflitti solo di testo, in `CHANGELOG.md` e in coda a
  `e2e_tests/repos.rs` (le fasi 1 e 5 aggiungevano test in fondo), risolti tenendo i due lati.
- Contro-revisione dell'unione (subagente, solo lettura): nessun difetto nato dall'unione; ogni
  blocco arrivato uguale al diff del suo branch, le voci del CHANGELOG sotto la stessa intestazione
  del loro branch, le fasi 1 e 5 (prima schermata e domanda all'avvio) e 2 e 3 (`working_tree_guard.rs`)
  senza interazioni sbagliate. Ha trovato *Delete This Submodule…* nella guida fermo ad *Assume
  Unchanged*: corretto nella fase 6.
- `verify` su `main` unito: fmt e clippy puliti su Linux, `aarch64-apple-darwin` e
  `x86_64-pc-windows-msvc`; suite 2705 passati, 0 falliti, 33 ignorati (la combinazione del
  generatore sparse con il *Deinitialize* nel Cestino della fase 2 compresa).
- I due test di `repo_trust_what_git_takes.rs` che fallivano sotto carico (`help.autoCorrect` e
  `core.hooksPath` relativo) avevano una causa nell'helper `isolated` dei test: il lock si liberava
  prima di ripristinare `GIT_CONFIG_GLOBAL`. La fase 1 l'ha corretta (sei giri di fila verdi).
- M6 (fase 4): non una regressione ma la disposizione del codice (l'allineamento delle funzioni di
  zlib-rs); con funzioni allineate a 64 byte `185446d` e `8a5766c` misurano uguale su `big-sparse`.
  Scelta di Matteo: l'allineamento solo nei comandi di misura, scritto nella skill `performance`.

### Domande per Matteo

Risposta del 01/12/2026: le fasi 1–5 in parallelo, poi la 6 e la 7. Le due domande su C2 e A2 le
fanno a Matteo le sessioni delle fasi 2 e 3, prima di scrivere la correzione.

- Quali fasi fare prima della release, e se in parallelo (ondata 1: fasi 1–5).
- C2: rifiutare *Initialize* con la cartella non vuota anche quando il clone c'è (semplice, come
  ora senza clone), o confrontare con il commit registrato e mettere nel Cestino solo i file in
  collisione (più vicino a ciò che l'utente vuole, più codice)?
- A2: correggere l'indice prima del Cestino (il discard funziona come a Cestino spento) o
  rifiutare nella domanda (come M1 del mattino)?
