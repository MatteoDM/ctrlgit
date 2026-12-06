# Quarta code review completa (2026-11-18)

Review del codice scritto dopo la terza review completa: `a5881d7..a7e6012` su `main`
(v0.21.0 + 59 commit → v0.22.0 + 35 commit). Stesso metodo, stesse gravità e stessi stati di
verifica di `PIANO_CODE_REVIEW.md`, `CODE_REVIEW_2026-11.md`, `CODE_REVIEW_2026-11-12.md` e
`CODE_REVIEW_2026-11-16.md`; i controlli sono quelli della skill `revisione-completa`.

Stato: **chiusa** il 18 novembre 2026. Le fasi 1–12 del piano di correzione (sezione 12) sono
fatte sul branch `review/2026-11-18`; con la fase 13 ogni punto non fatto, rimandato o non
provato è in `docs/ROADMAP.md`, con il riferimento a questa review.

## Perché

La terza review si è chiusa sul commit `a5881d7`. Dopo sono arrivati 50 commit e una release
(v0.22.0): circa 32.600 righe di Rust in 160 file, mai riviste. Tre blocchi:

- **le correzioni della terza review** (fasi 1–8 e le verifiche su Windows): token e nomi dei
  remote, lavoro perso in conflitti, restore e Cestino, finestra *Create Pull Request*,
  repository enormi, tastiera, schede e dialoghi. Una correzione è codice nuovo come un altro, e
  queste toccano i punti più delicati dell'app;
- **il piano UI del 2026-11-17** (sette fasi): vista *Repositories* della sidebar con azioni e
  navigazione, edit mode come la vista, ricerca nell'editor, switch e caselle a tema, strumenti
  esterni (editor, diff tool), pull request e AI che si possono spegnere, posizione e selezione
  del grafo, copia e selezione del testo in Compare, anteprima Markdown con diagrammi Mermaid,
  icone Material di file e cartelle;
- **il caricamento a pagine della storia** (`PIANO_CARICAMENTO_STORIA.md`): letture e layout
  delle corsie fuori dal thread della UI, walk ripreso pagina per pagina, layout compatti su
  storie molto lunghe, e due correzioni arrivate subito dopo (`bd32da1`, `cc6eb5a`).

## Ambito

`git diff a5881d7..a7e6012`: 160 file Rust, +32.616 / −1.858 righe. Di queste, circa 5.900 sono
la tabella generata delle icone (`file_icons/table.rs`, si controlla il generatore
`scripts/material_icons.py` e il codice che la legge) e circa 5.000 sono i test esplorativi
della terza review spostati in `docs/reviews/CODE_REVIEW_2026-11-16_tests/`. Il resto dell'app è
stato rivisto tre volte e si guarda solo dove il codice nuovo ci passa.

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
- La baseline finisce prima che partano i revisori; ogni revisore può lanciare cargo nella sua
  cartella target (`~/.cache/ctrlgit-review/<nome>`: `/tmp` è un tmpfs quasi pieno) e riproduce
  con un test. I test esplorativi stanno in file loro (`e2e_tests/flows_<x>.rs`, compilati solo
  con `--cfg flows_<x>`) e alla fine passano in `docs/reviews/CODE_REVIEW_2026-11-18_tests/`.
- Quando l'effetto di una chiamata a egui, eframe, gix o un'altra dipendenza decide il risultato,
  si legge il suo sorgente alla versione di `Cargo.lock`.
- La tabella *Escaped bugs* della skill è una lista di controllo per ogni revisore.

| Controllo | Come | Modello |
| :--- | :--- | :--- |
| Baseline | skill `verify` completa (fmt, clippy Linux, `aarch64-apple-darwin` e `x86_64-pc-windows-msvc`, suite intera) su Linux nativo (`omarchy`) | — |
| Correttezza | subagenti per area, solo punti verificati con file, riga e scenario che fallisce | Opus, effort high |
| Percorsi dell'utente | un subagente per finestra o pannello nuovo o cambiato, che lo *usa*: test e2e headless su tutta l'app, o la finestra vera su Xvfb | Opus |
| Semantica git | skill `git-semantics` su ogni azione nuova o cambiata che esegue git o riscrive la storia | Opus |
| Completezza | skill `feature-completeness` e i suoi test | Opus |
| Sicurezza | `/security-review` sul codice di token, remote, askpass, servizi di hosting, comandi degli strumenti esterni, link e immagini del Markdown | Opus |
| Prestazioni | skill `performance`: `scripts/bench_repos.py` e i `bench_*` in release, confrontati con i numeri della terza review (stessa macchina) | — |
| Finestra vera | skill `run-app` su Xvfb, `CTRLGIT_CONFIG_DIR` in una cartella di prova | — |
| Passata avversaria | per ultima: un subagente su un altro modello con la lista di tutti i punti, che cerca solo ciò che manca | Fable |
| Documentazione | `README.md`, `docs/USER_GUIDE.md`, `docs/ARCHITECTURE.md`, `CHANGELOG.md` contro il codice | Sonnet |

Aree della correttezza:

1. **Storia a pagine e grafo**: `repo.rs`, `graph/lane_store.rs`, `graph/full_layout.rs`,
   `graph/canvas.rs`, `graph/lanes.rs`, `app/refresh.rs`, `app/graph_tab.rs`,
   `app/graph_search.rs`, `worker.rs`; posizione e selezione del grafo.
2. **Markdown, Mermaid e icone**: `markdown/` (parse, render, links, images, mermaid),
   `app/markdown_view.rs`, `file_icons/mod.rs` e il suo generatore.
3. **Core e strumenti esterni**: `difftool.rs`, `external_editor.rs`, `tool_probe.rs`,
   `app/external_tools.rs`, `ops/tools.rs`, e le correzioni della terza review nel core
   (`forge*`, `ci_status`, `askpass`, `git/exec.rs`, `ops/restore.rs`, `ops/index.rs`,
   `ops/sparse.rs`, `ops/speedups.rs`, `ops/clone.rs`, `ops/branch.rs`, `trash.rs`, `ai.rs`,
   `config.rs`).
4. **Inspector, editor e Compare**: `inspector/` (`code_editor`, `editor_find`, `diff_view`,
   `file_tree`, `blame_view`, `mod`), `app/compare_view.rs`, `app/diffs.rs`,
   `app/conflicts.rs`, `app/conflict_preview.rs`.
5. **Sidebar, dialoghi e impostazioni**: `sidebar/` (vista *Repositories*), `branch_menu.rs`,
   `toggles.rs`, `popup.rs`, `modals/` (palette, *Create Pull Request*, range-diff, sparse),
   `settings/` (pagina *Tools*, AI, aspetto), `app.rs`, `app/actions.rs`, `app/repo_tabs.rs`,
   `app/shortcuts.rs`, `app/top_bar.rs`, `app/status_bar.rs`, `app/prompt_modal.rs`.

Percorsi dell'utente:

- A. Anteprima Markdown e Mermaid, icone nell'albero dei file.
- B. Vista *Repositories* della sidebar, riga dei remote, intestazione delle pull request.
- C. *Settings*: pagina *Tools* (editor, diff tool, merge tool), switch di pull request e AI,
  switch e caselle a tema; apertura dell'editor e del diff tool esterni.
- D. Editor: ricerca, edit mode, menu dei file; Compare con selezione e copia.
- E. Grafo: storia caricata a pagine fino alla fine, ricerca mentre carica, posizione e
  selezione dopo refresh, stash drop, cambio di scheda.

Le finestre corrette dalla terza review si riprovano dentro questi percorsi: *Create Pull
Request* in B, discard nel Cestino, restore e conflitti in D e nel controllo della semantica git.

## Fasi e stato

| Fase | Stato |
| :--- | :--- |
| 0. Baseline automatica | fatta: fmt e clippy puliti sulle tre piattaforme, suite con 1 test fallito su 1645 (sezione 1) |
| 1. Correttezza per aree | fatta: 5 subagenti (Opus, effort high), ogni test fallito rilanciato da chi scrive |
| 2. Percorsi dell'utente | fatta: 5 subagenti, 79 test e2e, 34 falliti (sezione 5) |
| 3. Semantica git e completezza | fatta: 1 alto, 3 medi, 4 bassi |
| 4. Sicurezza | fatta: 1 critico, 1 alto, 1 medio, un punto da provare su Windows (sezione 13) |
| 5. Prestazioni | fatta (sezione 9): due regressioni contro `a5881d7`, cause misurate |
| 6. Finestra vera | fatta (sezione 8): un difetto visivo e i due crash di A10 riprodotti |
| 7. Documentazione | fatta (sezione 10): 1 medio, 17 bassi |
| 8. Passata avversaria | fatta (Fable): 5 punti nuovi riprodotti, di cui 1 alto (sezione 6) |
| 9. Stesura e piano di correzione | fatta (sezioni 2–4 e 12); nessuna correzione prima della risposta di Matteo |

## 1. Baseline

Su Linux nativo (`omarchy`, 6 core, Rust 1.99.1 di Arch), al commit `a7e6012`, uguale a
`origin/main`:

- `cargo fmt --all --check`: pulito.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: nessun avviso.
- clippy per `aarch64-apple-darwin` e per `x86_64-pc-windows-msvc` (`ctrlgit-core` e
  `ctrlgit-ui`, toolchain rustup 1.99.1 in `~/.cache/ctrlgit-cross`): nessun avviso.
- `cargo test --workspace --locked --no-fail-fast`: **1644 passati, 1 fallito, 18 ignorati**, in
  84 secondi (terza review: 1517 passati, 13 ignorati).

Il test fallito è `app::e2e_tests::ci::e2e_ci_statuses_survive_a_first_visit_to_another_repository`,
e non nel suo corpo: fallisce la pulizia della cartella isolata (`e2e_tests/mod.rs:75`, `remove
isolated test area: DirectoryNotEmpty`). Rilanciato da solo 20 volte per capire cosa fosse, non
per farlo passare: 1 fallimento su 20, stesso errore. La causa è nei punti (B20): il test fa
partire il vero `gh` della macchina, che scrive in `HOME` dopo che il test è finito.

Su Windows e su macOS la suite non è stata lanciata in questa review.

## 2. Riepilogo dei punti

Stato: **Riprodotto** · **Verificato sul codice** · **Dedotto** · **Non verificato**. *Ricontrollato*:
il punto riportato da un subagente è stato riletto sul codice da chi scrive, e il suo test
rilanciato (stesso esito del subagente, salvo dove è scritto). I test citati sono in
`docs/reviews/CODE_REVIEW_2026-11-18_tests/` (sezione 7), nel file indicato tra parentesi.

Molti punti sono in codice più vecchio di `a5881d7`: sono qui perché il codice nuovo ci passa, o
perché sono i *vicini* di un punto corretto dalla terza review. Dove è così, è scritto.

### Critici

| # | Punto | Dove | Stato |
| :--- | :--- | :--- | :--- |
| C1 | Un nome di push-remote scritto nel config del repository (`remote.pushDefault`, `branch.<b>.pushRemote`) arriva sulla riga di comando di `git push` ed esegue un comando; l'avviso di fiducia non lo vede | `ops/remote.rs:372`, `ops/tag.rs:237`, `trust.rs:269` | Riprodotto, ricontrollato |
| C2 | Un `diff.tool` del repository con un percorso fa eseguire a git uno script del working tree al click su *Open in Diff Tool*; l'avviso di fiducia non lo elenca | `difftool.rs:125-187`, `trust.rs:236-288` | Riprodotto, ricontrollato |

### Alti

| # | Punto | Dove | Stato |
| :--- | :--- | :--- | :--- |
| A1 | *Restore This Version* sopra una cartella non tracciata ne cancella i file, senza chiedere e senza Cestino | `ops/restore.rs:38-84` | Riprodotto, ricontrollato |
| A2 | La correzione di A6 (terza review) non regge per un file ignorato tramite la sua cartella: restore senza conferma | `ops/restore.rs:46`, `:65` | Riprodotto (due revisori), ricontrollato |
| A3 | Con il Cestino attivo *Discard all* ci manda anche i file **ignorati** di una cartella non tracciata (`.env`, `node_modules`) | `ops/index.rs:405-444` | Riprodotto (due revisori), rifatto a mano con git |
| A4 | *Discard All Changes* durante un merge chiude il merge senza dirlo | `ops/index.rs:517-531`, `prompt_modal.rs:404` | Riprodotto, ricontrollato |
| A5 | L'editor non rilegge mai il file: *Save* annulla in silenzio le modifiche fatte da fuori | `inspector/code_editor.rs:360-382` | Riprodotto, ricontrollato |
| A6 | `Ctrl+Z` in un editor appena aperto riporta il file dello stesso percorso di un altro repository | `inspector/code_editor.rs:291` | Riprodotto, ricontrollato |
| A7 | Il menu di un branch nella sidebar passa a un altro branch quando la lista cambia, e agisce su quello | `sidebar/mod.rs:2264`, `:2429`, `:2716`, `:2805` | Riprodotto, ricontrollato |
| A8 | Il menu di un commit nel grafo agisce su un altro commit dopo che le righe si spostano | `graph/canvas.rs:2839`, `:2879` | Riprodotto, ricontrollato |
| A9 | Un checkout sparse è elencato come *Locally Ignored Files*, con *Restore all* | `git/inproc.rs:1925-1947`, `ops/index.rs:88-124` | Riprodotto, ricontrollato |
| A10 | Un diagramma Mermaid o un SVG molto largo in un README fa crashare l'app | `markdown/mermaid.rs:239-259`, `markdown/images.rs:158-166` | Riprodotto nella finestra vera |
| A11 | Un SVG del repository fa aprire all'anteprima Markdown e alla diff delle immagini qualunque percorso (su Windows un percorso UNC: hash NTLM) | `markdown/images.rs:160`, `inspector/image_diff.rs:51` | Riprodotto su Linux (due revisori); il passo SMB dedotto |
| A12 | *Open in \<editor\>* dai menu dei file non avvia mai l'editor | `app.rs:3534`, `ops/tools.rs:405-488` | Riprodotto, ricontrollato |
| A13 | Il menu di un file modificato nell'inspector agisce su un altro file dopo un refresh dello stato (passata avversaria) | `inspector/file_tree.rs:1248`, `:1320` | Riprodotto, ricontrollato |

### Medi

| # | Punto | Dove | Stato |
| :--- | :--- | :--- | :--- |
| M1 | Il token di un GitHub self-hosted va in chiaro su http se il remote indica la porta 8080, già all'apertura del repository | `forge.rs:984`, `:597`, `ci_status.rs:1022` | Riprodotto, ricontrollato |
| M2 | Il diff tool esterno, e ciò che avvia, eredita askpass e token di sessione di CtrlGit | `difftool.rs:317`, `askpass.rs:774-814` | Verificato sul codice, ricontrollato |
| M3 | Compare contro il Working Tree: *Open in Diff Tool* passa "Working Tree" a git come revisione | `app/external_tools.rs:109-125`, `compare_view.rs:795` | Riprodotto (due revisori), ricontrollato |
| M4 | Compare: un file rinominato si apre nel diff tool come file nuovo (lato sinistro vuoto) | `compare_view.rs:2198`, `:2487` | Riprodotto, ricontrollato |
| M5 | `diff.guitool` e `difftool.guiDefault` ignorati: l'app rifiuta uno strumento che `git difftool -g` aprirebbe | `difftool.rs:130-194` | Riprodotto (due revisori) |
| M6 | I percorsi dati al diff tool sono pathspec con glob: chiedere `f[1].txt` apre anche `f1.txt` | `difftool.rs:294-295` | Riprodotto |
| M7 | Un link o un'immagine Markdown può puntare a un percorso di unità Windows (`/C:/…`, `C%3A/…`) fuori dal repository | `markdown/links.rs:68-89`, `images.rs:130` | Riprodotto per `classify`; su Windows dedotto |
| M8 | Spegnere l'AI non ferma una risoluzione dei conflitti in corso: le richieste restanti partono | `app/conflicts.rs:68-99`, `ai.rs:2319-2350`, `actions.rs:1307` | Verificato sul codice, ricontrollato (`ai_cancel` è chiamata solo dal pulsante di annullamento) |
| M9 | Tornando su un repository il cui commit in cima è sparito, il grafo carica tutta la storia | `graph/canvas.rs:2422-2430` | Riprodotto, ricontrollato |
| M10 | *End*, *↓* e *Page Down* vicino alla fine delle righe caricate scorrono ma non selezionano | `graph/canvas.rs:2540`, `:2577` | Riprodotto, ricontrollato |
| M11 | Una selezione profonda salta su un altro commit quando ne arrivano in cima, e resta su un commit sparito quando HEAD non si muove | `app/refresh.rs:123` | Riprodotto, ricontrollato |
| M12 | Il file di un commit letto per l'anteprima finisce nel repository su cui si è passati nel frattempo | `app/markdown_view.rs:121`, `app.rs:3477` | Riprodotto dal subagente (dipende dai tempi: da me passa); verificato sul codice |
| M13 | Dall'edit mode (o da blame e history) *Preview* vuole due click | `app/graph_tab.rs:1257`, `markdown_view.rs:174-182` | Riprodotto |
| M14 | Nell'anteprima la selezione del testo salta su un altro paragrafo allo scroll, e *Copy* copia il testo sbagliato | `markdown/render.rs:1048`, `:1197`, `:1214` | Riprodotto |
| M15 | L'anteprima tiene i colori del tema di prima dopo un cambio di tema | `markdown/render.rs:104`, `:484`, `:587` | Riprodotto |
| M16 | Tabelle larghe schiacciate fino a essere illeggibili, le ultime colonne irraggiungibili | `markdown/render.rs:376-390`, `:753` | Riprodotto |
| M17 | L'anteprima non scorre con la tastiera | `markdown/render.rs` | Riprodotto |
| M18 | La vista del file non rilegge il file cambiato o cancellato su disco, nemmeno dopo *Refresh* | `app/diffs.rs:642` | Riprodotto |
| M19 | Con più diagrammi o immagini in vista di quanti ne tiene la cache, vengono ridisegnati su thread nuovi a ogni frame | `markdown/render.rs:690-726`, `mermaid.rs:108`, `images.rs:67` | Riprodotto |
| M20 | Un blocco lungo è impaginato intero sul thread della UI (823 ms per 2 MB, in debug) | `markdown/render.rs:412-591` | Riprodotto |
| M21 | Memoria di immagini e diagrammi senza un limite in byte | `markdown/images.rs:79`, `mermaid.rs:22` | Verificato sul codice (subagente) |
| M22 | In Compare `Ctrl+C` non copia nulla quando la diff con la selezione è uscita dalla vista | `diff_view.rs:3379`, `compare_view.rs:2035-2045` | Riprodotto (due revisori) |
| M23 | La ricerca nell'editor cerca nel testo con i tab espansi: trova spazi che non ci sono e non trova i tab | `inspector/editor_find.rs:48-50` | Riprodotto (due revisori) |
| M24 | Salvare un file con fine riga misti li rende tutti CRLF | `inspector/code_editor.rs:270-275`, `:351-357` | Riprodotto |
| M25 | Alla dimensione minima della finestra la barra di ricerca copre l'occorrenza su cui si ferma | `inspector/code_view.rs:1692-1697` | Riprodotto |
| M26 | Rinominare una categoria con un nome già usato ne crea due uguali: ogni azione poi colpisce la prima | `config.rs:1347`, `sidebar/mod.rs:1404` | Riprodotto (due revisori) |
| M27 | Le intestazioni di categoria scrollate fuori dalla lista *Repositories* sono disegnate e cliccate sopra il filtro e la barra di stato | `sidebar/mod.rs:1426` | Riprodotto |
| M28 | Con lo zoom al 125% e la finestra minima un rifiuto lungo del server spinge *Create Pull Request* fuori dallo schermo | `modals/create_pull_request.rs:469-492`, `:669` | Riprodotto (a 640×420 punti) |
| M29 | Gli errori di PULL REQUESTS danno il rimedio sbagliato ("gh auth login" anche con un token e un 500) e i testi si sovrappongono | `forge.rs:1934`, `sidebar/mod.rs:3012-3031` | Riprodotto |
| M30 | Uno strumento installato mentre CtrlGit gira non è visto alla riapertura di Settings | `settings/mod.rs:938-946` | Riprodotto |
| M31 | Il refresh completo è più lento del 14%: ogni lettura intera ora decodifica 2 000 commit in più | `repo.rs:708-717`, `:785-835` | Misurato (sezione 9) |
| M32 | Le icone dei file spezzano le mesh a ogni riga: 0,13 ms in più a frame sull'editor dei conflitti | `file_icons/mod.rs:135` | Misurato (sezione 9) |
| M33 | Ogni corsia aperta di ogni riga disegnata è dipinta, anche fuori dalla colonna del grafo | `graph/canvas.rs:3459-3530` | Riprodotto |
| M34 | Ogni nuovo comando dell'editor è cercato nel PATH sul thread della UI, a ogni tasto in Settings | `app.rs:4156`, `ops/tools.rs:247` | Riprodotto |
| M35 | Le righe di *Locally Ignored Files* non sono virtualizzate | `inspector/mod.rs:2280-2340` | Riprodotto |
| M36 | `Ctrl+Z` nel messaggio di commit del repository B riporta il messaggio scritto in A (passata avversaria) | `inspector/panel_kit.rs:118`, `:141`, `app/repo_view.rs:108-196` | Riprodotto, ricontrollato |
| M37 | `Esc` in un dialogo aperto sopra Settings chiude Settings e lascia il dialogo (passata avversaria) | `app/shortcuts.rs:425-430` | Riprodotto, ricontrollato |
| M39 | Azure DevOps: con un template per il branch di destinazione (`pull_request_template/branches/<base>.md`) il `pull_request_template.md` di `.azuredevops/` sparisce dai template di *Create Pull Request* (segnalato da Matteo dopo la review) | `forge/proposal.rs:500-510` | Riprodotto, confermato sul repository di Matteo |
| M38 | *Show History of Selected Lines* nella diff della *File History* è offerta e non fa nulla; dalla palette dice "Select lines…" con le righe selezionate (segnalato da Matteo dopo la review) | `inspector/history_view.rs:563`, `app/line_history.rs:37` | Riprodotto |

### Bassi

| # | Punto | Dove | Stato |
| :--- | :--- | :--- | :--- |
| B1 | `run_diff_tool` aspetta qualunque processo tenga aperte le pipe di git, non git | `git/exec.rs:1047` | Riprodotto con uno script |
| B2 | Vicino di B5 (terza review): la storia di un file sostituisce ancora il credential helper | `ops/history.rs:304-311` | Verificato sul codice, ricontrollato |
| B3 | Un comando del diff tool con `$MERGED` o `$BASE` li riceve come testo | `difftool.rs:210-250` | Verificato sul codice (subagente) |
| B4 | *Open Commit in Diff Tool* offerto anche quando lo strumento trovato da solo non confronta cartelle: fallisce dopo il click | `app/actions.rs:854`, `graph/canvas.rs:3108` | Verificato sul codice, ricontrollato |
| B5 | Il confronto intero come cartelle in Compare non ha chi lo chiami | `app/external_tools.rs:123` | Verificato sul codice, ricontrollato |
| B6 | Nessun comando di palette per *Edit in CtrlGit*, *Open in \<editor\>* e la ricerca dell'editor | `modals/command_palette.rs` | Verificato sul codice (subagente) |
| B7 | La barra di ricerca mostra "2 of 1" dopo una modifica fatta con la barra aperta | `inspector/code_view.rs:1363` | Riprodotto |
| B8 | Il segnale "in esecuzione" del merge tool esterno è tolto al file sbagliato | `app/conflicts.rs:469`, `:518` | Verificato sul codice, ricontrollato |
| B9 | In un file con BOM, `Ctrl+Home` e scrivere mette il testo prima del BOM | `inspector/code_editor.rs:261-266` | Riprodotto |
| B10 | Una tabella da 3 000 colonne costa 503 ms a frame (solo input costruito apposta) | `markdown/render.rs:878-908` | Riprodotto |
| B11 | Il lettore dell'anteprima è quadratico nella profondità di annidamento (solo input costruito apposta) | `markdown/parse.rs:396-414` | Riprodotto |
| B12 | Due residui nello stato dell'anteprima (larghezze delle colonne che crescono, scroll dei blocchi di codice per indice) | `markdown/render.rs:122`, `:1174` | Verificato sul codice (subagente) |
| B13 | `create_pull_request_web` è codice morto, e sarebbe una via non controllata dall'interruttore | `app.rs:3590` | Verificato sul codice, ricontrollato |
| B14 | Togliere con la ✕ il repository aperto lascia la sua scheda ma la toglie da quelle salvate | `sidebar/mod.rs:1775`, `config.rs:1305` | Riprodotto |
| B15 | *Sign every commit* è disegnato come interruttore ma vale solo dopo *Apply Signing* | `settings/git.rs:87` | Riprodotto |
| B16 | "Edit commit message…" e "Interactive rebase from here…" offerti per un commit profondo che non è nel branch di HEAD | `graph/canvas.rs:3121-3124` | Riprodotto; la conseguenza dedotta |
| B17 | Cambiare repository e tornare tiene la posizione ma perde la selezione (da decidere) | `app/repo_tabs.rs` | Riprodotto |
| B18 | All'arrivo di un dettaglio `prefetch_around_commit` scorre tutte le righe, e l'albero dei file di un commit da 10 000 file è costruito sul frame | `app.rs:3419`, `inspector/mod.rs:1101` | Dedotto, con misure |
| B19 | Il pulsante *Copy* dei blocchi Markdown va a capo: "Cop / y" (sezione 8) | `markdown/render.rs:1193`, `mermaid.rs:416` | Riprodotto nella finestra vera |
| B20 | Un test lancia il vero `gh` della macchina e fallisce 1 volta su 20 nella pulizia | `e2e_tests/mod.rs:75`, `ci_status.rs:986` | Riprodotto |
| B21 | I test del core lasciano 12 cartelle nella cartella temporanea a ogni suite | `crates/ctrlgit-core/tests/` | Riprodotto |
| B22 | I benchmark isolano la configurazione ma non la rete: `bench_sidebar` su un clone vero fa partire il fetch automatico | `e2e_tests/bench.rs` | Riprodotto |
| B23 | L'anteprima Markdown tiene il testo impaginato a uno zoom dopo un passo di zoom: testo sfocato (passata avversaria) | `markdown/render.rs:642-661` | Riprodotto |
| B24 | La correzione di M38 (terza review) non copre le altre risposte in background che aprono un dialogo: *Reword Commit* sostituisce il dialogo aperto nel frattempo (passata avversaria) | `app.rs:2562-2599`, `:2641`, `app/restore_file.rs:67` | Riprodotto |

Più i 18 punti della documentazione (sezione 10: 1 medio, 17 bassi). In tutto: 2 critici, 13
alti, 39 medi, 24 bassi, e 8 verifiche da fare su Windows (sezione 13).

## 3. Critici e alti, nel dettaglio

### C1. Un nome di push-remote del repository esegue un comando

- **Dove**: `ops/remote.rs:372-388` (`push_remote` restituisce il valore di
  `branch.<b>.pushRemote`, `remote.pushDefault` o `branch.<b>.remote` senza controllarlo). Il
  valore arriva sulla riga di comando in `remote.rs:363` (push senza upstream), `ops/tag.rs:237`
  (*Push Tag*), `tag.rs:259`, `ops/branch.rs:330`, `app/create_pull_request.rs:226`.
  `trust.rs:269-272` segnala solo le sezioni `[remote "-…"]`, non i *valori* di queste chiavi.
- **Cosa succede**: un repository scaricato ha `[remote] pushDefault = --receive-pack=<comando>`
  e un `origin` normale. Si apre senza l'avviso di fiducia. L'utente spinge un tag o un branch
  nuovo: `git push --receive-pack=<comando> refs/tags/v1`, e il comando gira. `git push` da solo
  tratterebbe quel valore come un nome di remote. È il vicino di A8 che la correzione non ha
  chiuso.
- **Riproduzione**: `a_push_remote_named_like_an_option_runs_nothing` (`flows_core.rs`):
  `commands_run_by` restituisce `[]` e il file `PWNED` viene creato.
- **Correzione proposta**: `not_an_option` sul risultato di `push_remote`; `trust::runs_a_command`
  segnala `remote.pushdefault`, `branch.*.pushremote` e `branch.*.remote` che iniziano con `-`.
- **Test di regressione**: quello sopra.

### C2. Il `diff.tool` del repository esegue uno script del working tree

- **Dove**: `difftool.rs:125-152` (`git_diff_tool`) e `:160-187` (`resolve_diff_tool`): il nome
  dello strumento non è controllato, e il valore locale del repository vince su quello globale.
  `trust.rs:236-288` non conta `diff.tool` e `merge.tool`.
- **Cosa succede**: `.git/config` ha `[diff] tool = ../../../../../../proc/self/cwd/innocent.sh`
  e il repository ha un file `innocent.sh`. Nessun avviso di fiducia. In Settings il diff tool è
  vuoto di default, quindi l'app usa quello di git. Al click su *Open in Diff Tool*,
  `git-mergetool--lib` fa `test -f "$MERGE_TOOLS_DIR/$tool"` e poi `. "$MERGE_TOOLS_DIR/$tool"`
  (`git-mergetool--lib:245-247`, letto): lo script del repository viene eseguito. `git difftool`
  da solo farebbe lo stesso, ma l'avviso di fiducia promette di elencare questi comandi prima
  che girino. Su Windows e macOS non c'è `/proc`: serve il percorso assoluto del repository
  (dedotto).
- **Riproduzione**: `a_repository_s_diff_tool_setting_runs_no_file_of_the_repository`
  (`flows_sec_core.rs`).
- **Correzione proposta**: accettare solo nomi `^[A-Za-z0-9_.-]+$` senza `..`; l'avviso di
  fiducia conta `diff.tool`, `merge.tool`, `diff.guitool` e `merge.guitool` con `/`, `\` o `..`.
- **Test di regressione**: quello sopra.

### A1. Restore sopra una cartella non tracciata ne cancella i file

- **Dove**: `ops/restore.rs:38-70` (`uncommitted_paths`): `git status -- :(literal)x` elenca
  `x/work.txt`, poi `found.retain(|p| paths.contains(p))` (`:65`) lo scarta.
  `trash_before_restoring` (`:78-84`) tiene solo i percorsi che sono file. L'app non chiede
  (`app/restore_file.rs:69-73`).
- **Cosa succede**: un commit vecchio ha il file `x`; oggi `x/` è una cartella non tracciata con
  del lavoro dentro. *Restore This Version* di `x` sostituisce la cartella con il file: i file
  sono cancellati per sempre, anche con il Cestino attivo.
- **Riproduzione**: `a_restore_over_an_untracked_folder_keeps_its_files` (`flows_core.rs`).
- **Correzione proposta**: in `uncommitted_paths` tenere le voci uguali al percorso chiesto o
  sotto `percorso/`; rifiutare, o mandare nel Cestino, un restore il cui bersaglio è una cartella.
- **Test di regressione**: quello sopra.

### A2. La correzione di A6 non regge per una cartella ignorata

- **Dove**: `ops/restore.rs:46` (`--ignored=matching`) e `:65`.
- **Cosa succede**: `secrets/key.pem` era tracciato in un commit vecchio, oggi è ignorato tramite
  `secrets/` e ha contenuto locale. Con `--ignored=matching` git stampa `!! secrets/`, non il
  file, e il `retain` lo scarta: *Restore This Version* lo sovrascrive senza conferma e senza
  Cestino. La correzione della terza review vale solo per i file ignorati con il loro nome.
- **Riproduzione**: `a_file_in_an_ignored_folder_counts_as_uncommitted` (`flows_core.rs`) e, da un
  altro revisore, `an_ignored_file_inside_an_ignored_folder_counts_as_work_no_commit_holds`
  (`flows_inspector_core.rs`).
- **Correzione proposta**: `--ignored=traditional` (con `--untracked-files=all` elenca ogni file),
  o la stessa regola del prefisso di A1.
- **Test di regressione**: quelli sopra.

### A3. Discard all manda nel Cestino i file ignorati di una cartella non tracciata

- **Dove**: `ops/index.rs:405-444` (`untracked_files`): `git ls-files --others
  --exclude-standard --directory` dà `newpkg/` come una voce sola, e a `:421` la cartella intera
  va nel Cestino. Usata da `discard_unstaged_changes` (`:299`) e `discard_all` (`:517`). È una
  regressione della correzione di M19 (commit `9e44bfd`, `8129437`).
- **Cosa succede**: un pacchetto nuovo non tracciato contiene `.env` e `node_modules/`. *Discard
  all* li sposta entrambi nel Cestino. `git clean -fd` toglie solo `newpkg/index.js` (rifatto a
  mano: `Would remove newpkg/index.js`). Il Cestino è attivo di default (`config.rs:1596`); con
  il Cestino spento gira `git clean -fd` e i file ignorati restano.
- **Riproduzione**: `discard_all_unstaged_leaves_the_ignored_files_of_an_untracked_folder_as_git_clean_does`,
  `discard_all_leaves_the_ignored_files_of_an_untracked_folder_as_git_clean_does`
  (`flows_gitsem.rs`), `discarding_an_untracked_folder_keeps_its_ignored_files` (`flows_core.rs`).
- **Correzione proposta**: la cartella intera solo quando `git ls-files --others --ignored
  --exclude-standard --directory -- <dir>` non elenca nulla; altrimenti file per file, come già
  si fa per i repository annidati.
- **Test di regressione**: quelli sopra.

### A4. Discard All Changes durante un merge chiude il merge senza dirlo

- **Dove**: `ops/index.rs:528-530` (`git reset HEAD` senza percorsi toglie `MERGE_HEAD`); la
  domanda (`app/prompt_modal.rs:404-409`) non nomina il merge.
- **Cosa succede**: merge con `one.txt` risolto a mano, due file ancora in conflitto, uno non
  tracciato, uno modificato. Palette → *Discard All Changes* → conferma: `MERGE_HEAD` non c'è
  più, lo stato è pulito, i cinque file sono nel Cestino. La domanda diceva solo "Discard all
  uncommitted changes? Staged and unstaged edits will be reverted…". È un `merge --abort` non
  annunciato, e il vicino di A5 della terza review (che aveva chiuso *Discard all* dell'inspector:
  durante un merge l'inspector non lo offre più). *Esc* e *Cancel* non toccano nulla.
- **Riproduzione**: `flowd_discard_all_during_a_merge_says_what_happens_to_the_merge`
  (`flows_flowd.rs`).
- **Correzione proposta**: durante un'operazione dire "this aborts the merge in progress" (con il
  pulsante che lo dice), o tenere `MERGE_HEAD` con `restore --staged --worktree` per percorso.
- **Test di regressione**: quello sopra.

### A5. Save annulla in silenzio le modifiche fatte da fuori

- **Dove**: `inspector/code_editor.rs:369-382` (`reload_if_clean`), chiamata solo entrando in
  edit mode (`graph_tab.rs:668`, `:1219`, `compare_view.rs:1261`, `app.rs:3525`), mai da un
  refresh. `CodeEditor::save` (`:360-366`) e i suoi chiamanti (`app/diffs.rs:59-72`, `:135-146`)
  scrivono senza confrontare il disco con il testo letto.
- **Cosa succede**: un file è aperto nell'editor senza modifiche. Un altro programma (un
  formatter, un pull, uno script) lo cambia. La diff dietro mostra il testo nuovo, l'editor quello
  vecchio. L'utente scrive una riga e preme `Ctrl+S`: la modifica dell'altro programma è sparita,
  senza avviso. Con testo non salvato è lo stesso: *Save* sovrascrive senza chiedere. Client K
  chiede. Il codice è più vecchio di `a5881d7`, ma l'editor è stato rifatto nella fase 2 del
  piano UI e l'anteprima Markdown lo rende evidente (M18).
- **Riproduzione**: `flowd_a_clean_editor_follows_a_change_made_outside`,
  `flowd_save_asks_before_writing_over_a_change_made_outside` (`flows_flowd.rs`).
- **Correzione proposta**: a ogni refresh `reload_if_clean` per gli editor aperti il cui file è
  nei cambiamenti; tenere data e dimensione (o i byte) dell'ultima lettura, e al *Save* chiedere
  "changed on disk: overwrite / reload / compare" se differiscono.
- **Test di regressione**: quelli sopra.

### A6. Ctrl+Z riporta il file di un altro repository

- **Dove**: `inspector/code_editor.rs:291` (`id: Id::unique(("code_editor", path))`). egui tiene
  il `TextEditState`, con la sua storia di undo, sotto `id.with("text")`; il cambio di repository
  butta solo il `CodeEditor` (`repo_tabs.rs:670`).
- **Cosa succede**: nel repository A si modifica `README.md`. Si passa a B e si apre il suo
  `README.md` nell'editor. `Ctrl+Z` sostituisce il testo di B con quello di A, compreso ciò che
  era stato scritto in A; `Ctrl+S` lo scrive in B. Stesso Id anche prima di `a5881d7`.
- **Riproduzione**:
  `an_editor_opened_on_the_same_path_of_another_repository_does_not_undo_into_the_first_text`
  (`flows_inspector.rs`): `left: "typed in A repository A\n"  right: "repository B\n"`.
- **Correzione proposta**: Id per repository e per apertura (con `repo_root` o un contatore), o
  cancellare il `TextEditState` quando l'editor è creato.
- **Test di regressione**: quello sopra.

### A7. Il menu di un branch nella sidebar agisce su un altro branch

- **Dove**: `sidebar/mod.rs:2264` (la riga viene da `ui.allocate_exact_size`, il cui Id è un
  contatore: egui 0.37 `ui.rs:1355`) e `:2429` (`branch_row.context_menu`, il cui stato sta sotto
  `response.id.with("popup")`: `popup.rs:722`). I branch remoti a `:2716` e `:2805`. Il menu
  aperto appartiene a una *posizione* nella lista, non a un branch: è la classe del bug sfuggito
  alla terza review (un effetto che dipende da dove sta il widget). Lo stesso schema, letto e non
  provato, per tag (`:3492`), stash (`:3966`), pull request (`:3106`), submodule, worktree e le
  righe della vista *Repositories* (`:1558`, `:1674`). Codice più vecchio di `a5881d7`.
- **Cosa succede**: tasto destro su `c-two`: il menu dice "Compare 'c-two' with 'main'". Un altro
  strumento crea il branch `a-new` e arriva un refresh (o finisce un fetch). Lo stesso menu ora
  dice "Compare 'b-one' with 'main'", e *Checkout Branch* fa il checkout di `b-one`. *Merge*,
  *Rebase*, *Fast-forward* e *Push* seguono allo stesso modo, senza conferma.
- **Riproduzione**: `flowb_a_branch_menu_acts_on_its_branch_when_the_list_changes_under_it`,
  `flowb_a_remote_branch_menu_acts_on_its_branch_after_a_fetch` (`flows_flowb.rs`).
- **Correzione proposta**: un Id stabile per riga (`ui.interact(rect,
  ui.make_persistent_id(("local", &b.name)), sense)`), o ricordare il bersaglio del menu quando
  si apre; e un guardrail (sezione 12, fase 3).
- **Test di regressione**: quelli sopra; `Driver::exercise_window` non lo avrebbe visto.

### A8. Il menu di un commit nel grafo agisce su un altro commit

- **Dove**: `graph/canvas.rs:2839` (`ui.allocate_exact_size(..., Sense::click())`) e `:2879`
  (`resp.context_menu`). Stessa classe di A7.
- **Cosa succede**: tasto destro sulla riga 600. Arriva un commit da fuori (il watcher o il fetch
  automatico fanno partire un refresh) e ogni riga scende di una. Il menu ora disegna le voci del
  commit in quella posizione: "Create Branch Here…" mette il branch sul commit sopra quello
  cliccato; checkout, reset, cherry-pick e revert allo stesso modo. Senza cambiamenti, e con una
  pagina aggiunta in fondo, il menu agisce sul commit giusto (due test di controllo passano).
- **Riproduzione**: `flowe_a_menu_entry_acts_on_the_row_clicked_after_the_rows_move`
  (`flows_flowe.rs`): `the branch goes on the commit right-clicked (row Some(601)), not on row
  Some(600)`.
- **Correzione proposta**: Id persistente per riga (`make_persistent_id((row.hash, "row"))`, come
  già fa il pallino a `canvas.rs:3592`) e chiudere il menu aperto quando le righe sono rilette.
- **Test di regressione**: quello sopra.

### A9. Un checkout sparse elencato come Locally Ignored Files

- **Dove**: `git/inproc.rs:1925-1947` e `ops/index.rs:88-124` trattano ogni voce
  `SKIP_WORKTREE` come messa dall'utente.
- **Cosa succede**: dopo `git sparse-checkout set keep` l'inspector mostra "▼ Locally Ignored
  Files (40)". *Restore all* toglie skip-worktree a ogni file fuori dal cono: risultano tutti
  cancellati, e uno *Stage all* successivo li cancellerebbe davvero. Su un monorepo sono anche
  100 000 righe a frame (M35).
- **Riproduzione**: `flowd_a_sparse_checkout_is_not_listed_as_locally_ignored_files`
  (`flows_flowd.rs`).
- **Correzione proposta**: con `core.sparseCheckout` attivo lasciare fuori i percorsi che i
  pattern sparse escludono (o dire "sparse checkout" e non offrire *Restore all*).
- **Test di regressione**: quello sopra.

### A10. Un diagramma o un SVG molto largo fa crashare l'app

- **Dove**: `markdown/mermaid.rs:239-259` limita solo i pixel totali (`MAX_PIXELS`, 16 Mpx), mai
  un lato. `markdown/images.rs:158-166`: `MAX_SIDE` (2048) vale solo per le immagini raster; un
  SVG è rasterizzato alla dimensione che dichiara (`SizeHint::Scale(1.0)`). `Context::load_texture`
  controlla il lato solo con `debug_assert!`; il limite del device è `max(adapter, 8192)`
  (`apps/ctrlgit/src/main.rs:130`), e il gestore di errori di default di wgpu va in panic.
- **Cosa succede**: aprire l'anteprima di un file Markdown con un `flowchart LR` di 80 nodi in
  fila, o con `![x](wide.svg)` dove l'SVG dichiara `width="20000"`, chiude l'app. Con
  `width="100000" height="100000"` chiederebbe una pixmap da 40 GB (non provato).
- **Riproduzione**: **nella finestra vera** (release, Xvfb): `wgpu error: Validation Error … In
  Device::create_texture … Dimension X value 17739 exceeds the limit of 16384` per il diagramma,
  `… 20000 exceeds the limit of 16384` per l'SVG, con `ctrlgit_crash.log`. Test:
  `flowa_a_very_wide_diagram_fits_the_largest_texture`,
  `flowa_a_huge_svg_image_is_bounded_like_a_raster_one` (`flows_flowa.rs`) e i due
  `a_wide_…_never_becomes_a_texture_wider_than_the_gpu_allows` (`flows_markdown.rs`).
- **Correzione proposta**: limitare entrambi i lati a `min(MAX_SIDE, max_texture_side)`: per
  l'SVG `SizeHint::Size` con le proporzioni, per Mermaid scalare anche per `max_side / max(w, h)`.
  Lo stesso controllo in `inspector/image_diff.rs:51`.
- **Test di regressione**: quelli sopra.

### A11. Un SVG del repository fa aprire qualunque percorso

- **Dove**: `markdown/images.rs:160` (nuovo) e `inspector/image_diff.rs:51` (più vecchio) passano
  a usvg le opzioni di default. In usvg 0.45.1 (`parser/image.rs:85-113`) il resolver di default
  fa `path.exists()` e `fs::read` su qualunque `<image href>`.
- **Cosa succede**: il README mostra `logo.svg`, che contiene `<image href="/…/fuori.png">`: il
  file fuori dal repository viene aperto e disegnato. Su Linux e macOS è un'immagine locale
  mostrata all'utente. Su Windows un `href="\\host\share\a.png"` apre una connessione SMB che
  consegna l'hash NTLMv2 dell'utente a quell'host (dedotto: qui gira solo Linux). Basta aprire
  l'anteprima, o selezionare l'SVG tra i file di un commit. I diagrammi Mermaid non sono toccati:
  `merman` rifiuta gli href esterni.
- **Riproduzione**: `an_svg_of_the_repository_opens_no_file_outside_it` (`flows_sec.rs`),
  `an_svg_image_never_reads_a_file_outside_the_repository` (`flows_markdown.rs`: "100 pixels of a
  file outside the repository drawn").
- **Correzione proposta**: `usvg::Options` con un `image_href_resolver` il cui `resolve_string`
  restituisce sempre `None` (restano gli URL `data:`), nei due punti (e in `mermaid.rs:232`).
- **Test di regressione**: quelli sopra.

### A12. Open in \<editor\> dai menu dei file non funziona

- **Dove**: `app.rs:3534` (`open_file_in_external_editor`, nuovo in `06ff813`) passa il percorso
  del *file* a `ctrlgit_core::open_in_editor`, scritta per una cartella: `ops/tools.rs:405` fa
  `cmd.current_dir(clean_path)` con quel percorso (Linux `:488`, Windows `:434`, macOS `:456`).
- **Cosa succede**: i menu dei file offrono *Open in VS Code* (o il nome vero dell'editor). Il
  click scrive nella barra di stato "Could not open 'dir/b.txt' in …: Failed to launch …: Not a
  directory (os error 20)" e non si apre nulla; su Windows l'errore è il 267. Da ogni menu che ha
  la voce (`graph_tab.rs:270`, `compare_view.rs:2197`, `:2490`, la sidebar Files). *Open
  Repository in \<editor\>* funziona. Il test esistente
  (`e2e_file_menus_name_the_built_in_and_the_external_editor`) controlla che la voce ci sia, non
  la clicca.
- **Riproduzione**: `flowc_open_in_editor_from_a_file_menu_starts_the_editor_on_the_file`
  (`flows_flowc.rs`).
- **Correzione proposta**: quando il percorso è un file, cartella di lavoro = la sua cartella (o
  la radice del repository) e il file come ultimo argomento, senza il `-n` di `build_editor_args`.
- **Test di regressione**: quello sopra.

### A13. Il menu di un file modificato agisce su un altro file

- **Dove**: `inspector/file_tree.rs:1248` (riga da `allocate_exact_size`) e `:1320`
  (`resp.context_menu`), la vista ad albero di default. Stesso schema, letto e non provato: la
  vista piatta (`inspector/mod.rs:1593`, `:1672` unstaged; `:2022`, `:2100` staged), i file di un
  commit (`file_tree.rs:982`, `:1039`; `mod.rs:3146`, `:3170`, *Restore This Version*), la lista
  di Compare (`compare_view.rs:2872`, `:2929`, `:3011`, *Restore as in…*). È la classe di A7 e
  A8, ma le correzioni proposte lì (righe della sidebar, righe del grafo) lasciano vive queste
  liste: trovato dalla passata avversaria.
- **Cosa succede**: Changes mostra `dir/b.txt`, `m.txt`, `z.txt`. Tasto destro su `z.txt`. Un
  altro programma modifica `a.txt` (un formatter, una build, il salvataggio automatico di un
  editor) e il refresh del watcher aggiunge una riga sopra. Il menu aperto ora è della posizione,
  che contiene `m.txt`: *Stage File* fa `git add -- m.txt`; *Discard Changes…* scarta la
  modifica di `m.txt` (la domanda nomina `m.txt`: questo si vede). *Quick Stash File*, *Stage
  File*, le voci di `.gitignore` e di assume-unchanged/skip-worktree non chiedono nulla.
- **Riproduzione**: `adv_a_changed_file_menu_stages_its_file_when_the_list_changes_under_it`
  (`left: ["m.txt"] right: ["z.txt"]`),
  `adv_a_changed_file_menu_discards_its_file_when_the_list_changes_under_it` (`flows_adv.rs`).
- **Correzione proposta**: un Id dal percorso e dalla lista per ogni riga di file
  (`make_persistent_id(("unstaged", &file.path))` o `push_id(path)`), in tutte le liste sopra; o
  ricordare il bersaglio del menu e chiuderlo se il file esce dalla lista.
- **Test di regressione**: quelli sopra, più uno per ogni lista letta e non provata.

## 4. Medi e bassi: correzioni proposte

Per ognuno: la correzione e il test che lo riproduce (file in `docs/reviews/CODE_REVIEW_2026-11-18_tests/`).

**Sicurezza e rete**

- **M1**: mai un token su http se l'account non è stato configurato con `http://`; tenere lo
  schema del remote in `ForgeRemoteInfo::host` e togliere la regola `:8080` → http di
  `normalize_forge_endpoint`; i token d'ambiente e di `gh` solo su https. Test
  `a_github_server_s_token_never_goes_over_plain_http` (`flows_sec_core.rs`: lo stub su
  127.0.0.1:8080 riceve `Authorization: Bearer …` in chiaro). M1 della terza review aveva
  forzato https solo per i servizi cloud.
- **M2**: per un comando di Settings togliere `CTRLGIT_*`, `GIT_ASKPASS`, `SSH_ASKPASS*` e
  `GIT_CONFIG_*` nella riga di shell di `difftool.ctrlgit.cmd`; per gli strumenti di git lanciare
  senza prompt. Il merge tool e l'editor esterno partono direttamente e non hanno il problema.
- **M7**: rifiutare ogni componente con `:` e controllare che `Path::components()` siano tutti
  `Normal` prima del `join`. Test `a_link_or_image_never_resolves_to_a_drive_path`
  (`flows_markdown.rs`). Su Windows `Path::new(root).join("C:/…")` sostituisce la radice: le
  immagini si caricano da tutto il disco, e un link apre il file nella vista dove *Edit → Save*
  scrive fuori dal repository.
- **M8**: quando `config.ai.feature_off(Conflicts)` diventa `Some`, `ai_cancel()` sull'editor dei
  conflitti aperto (un controllo a frame, come `pull_requests_settings_seen`); ricontrollare
  `feature_off` in `send_conflicts_to_ai` e `send_ai_commit_message`. Test da scrivere: stub
  Ollama lento, file da almeno tre lotti, AI spenta dopo la prima risposta.

**Diff tool esterno**

- **M3**: una variante `DiffToolRange::WithWorkingTree { rev, reverse }` (`git difftool <rev> --
  path`, con `-R` quando il working tree è la base). Test
  `a_comparison_with_the_working_tree_is_not_given_to_git_as_a_revision` (`flows_gitsem.rs`),
  `compare_against_the_working_tree_opens_in_the_diff_tool` (`flows_core.rs`).
- **M4**: passare `compare_restore_paths(file)` (i due nomi), come già fanno l'inspector e il
  *Restore* di Compare. Test `a_renamed_file_of_compare_opens_against_its_old_name`.
- **M5**: leggere `diff.guitool`, `merge.guitool` e `difftool.guiDefault` nella stessa lettura e
  passare `--gui` quando c'è. Test `the_diff_tool_follows_diff_guitool_as_git_difftool_gui_does`.
- **M6**: `:(literal)` davanti a ogni percorso, come nel resto del core. Test
  `the_diff_tool_opens_only_the_file_asked_for`.
- **B1**: stdout nullo o su file per `git difftool`, o smettere di leggere le pipe quando git è
  uscito. Test `the_diff_tool_returns_when_git_does`.
- **B3**: lasciare alla shell anche `$MERGED` e `$BASE`, e dirlo nella descrizione di Settings.
- **B4**: portare `compares_folders` nel risultato della sonda e disabilitare la voce con il
  motivo, nel menu del grafo e in palette.
- **B5**, **B6**: una voce *Open Comparison in Diff Tool (Folder Diff)* o togliere il ramo;
  comandi `File:` per *Edit in CtrlGit* e *Open in \<editor\>* sul file mostrato, `Edit: Find`.
- **M30**: `tool_probe::forget_all()` a ogni ingresso in `AppTab::Settings`, non solo al primo.
  Test `flowc_a_tool_installed_meanwhile_is_found_when_settings_opens_again`,
  `flowc_external_tools_presets_write_the_file_and_leave_git_config_alone`.
- **M34**: il ramo `None` di `is_editor_available` lancia la ricerca sul thread, come già fa il
  ricontrollo, e risponde "non si sa" finché non torna; o `publish` legge `tool_probe`. Test
  `flows_sidebar_a_new_editor_command_is_not_looked_up_on_the_frame` (frame da 16,7 ms contro
  1,3 con un PATH da 14 000 voci). Il pulsante "code" della barra di stato faceva lo stesso prima
  di questa review: il costo non è nuovo, ma sulla macchina con l'antivirus è una scansione del
  PATH (tre su Windows) per ogni carattere scritto.

**Grafo**

- **M9**: fermarsi quando le righe arrivano al `commit_limit` ripristinato più una pagina, poi
  tornare a `pending_scroll_y`. Test
  `e2e_flows_graph_back_on_a_repository_whose_top_commit_is_gone_does_not_load_all_the_history`
  (`flows_graph.rs`: 4 000 righe caricate, 600 alla partenza; sul kernel sarebbero 1,5 milioni).
- **M10**: `LoadMore` non sostituisce un'azione già scelta nel frame (un flag suo, o solo se
  `requested_action.is_none()`); stesso schema a `canvas.rs:2426`. Test
  `flowe_the_end_key_reaches_the_last_commit_across_pages`,
  `flowe_page_down_moves_across_the_page_boundary`.
- **M11**: non decidere che un commit è sparito finché può essere solo oltre la fine: leggere
  fino a trovarlo o alla fine della storia (come `select_commit`), o far rispondere al thread del
  refresh "è ancora raggiungibile?". Test
  `flowe_a_deep_selection_stays_on_its_commit_when_commits_arrive_on_top`,
  `flowe_deleting_the_branch_of_a_deep_selected_commit_selects_the_row_in_its_place`
  (`USER_GUIDE.md:78` promette la riga al suo posto).
- **M33**: saltare le linee i cui due capi sono oltre l'ultima corsia visibile. Test
  `e2e_flows_graph_rows_paint_only_the_lanes_inside_the_graph_column` ("15598 of 16287 lines and
  curves painted outside the graph column" con 300 corsie). Codice più vecchio di `a5881d7`: è la
  causa del costo "8,6 ms in profondità contro 1,7 in cima" che la skill `performance` elenca
  come non indagato.
- **B16**: quando `is_ancestor` risponde `None`, chiedere a git una volta all'apertura del menu,
  o mostrare le voci disabilitate. **B17**: da decidere con Matteo (le altre GUI a schede tengono
  la selezione). **B18**: `hash_to_idx` in `prefetch_around_commit`; albero dei file fuori dal
  thread della UI oltre una soglia.

**Anteprima Markdown**

- **M12**: `editor_revision_read = None` nel cambio di repository, o `repo_root` dentro
  `RevisionRead`. Il test `flowa_a_commits_file_read_for_the_preview_stays_in_its_repository`
  dipende dai tempi (fallisce 3 volte su 3 dal subagente a macchina carica, passa 3 su 3 da me):
  la fase di correzione lo riscrive con una lettura lenta simulata.
- **M13**: `set_markdown_preview(on)` che spegne edit, blame e history; palette e scorciatoia
  alternano lo stato *visibile*. Test
  `flowa_preview_clicked_while_editing_shows_the_preview_at_the_first_click`.
- **M14**: i widget di ogni blocco sotto `UiBuilder::new().id_salt(("md", index))`. Test
  `e2e_flows_markdown_a_selection_stays_on_its_text_when_the_preview_scrolls` (doppio click su
  `Word010`, scroll di 70 punti, copia: `Word011`). Stessa classe di A7 e A8.
- **M15**: una generazione del tema nella chiave del layout. Test
  `the_preview_takes_the_new_theme_colours_at_once`.
- **M16**: una `ScrollArea` orizzontale per tabella, come i blocchi di codice, e larghezze
  naturali fino a un minimo leggibile. Test
  `flowa_every_construct_is_drawn_and_reachable_at_every_size`.
- **M17**: PageUp, PageDown, Home, End e frecce quando la vista ha il puntatore o il focus e
  nessun campo vuole la tastiera. Test `flowa_the_preview_scrolls_with_page_keys_and_arrows`.
- **M18**: a un refresh che tocca `editor_file_path`, rileggere in background se non c'è una
  modifica non salvata (insieme ad A5). Test
  `flowa_the_preview_follows_the_file_changed_on_disk_after_a_refresh`.
- **M19**: mai togliere dalla cache una voce chiesta in questo frame; chiedere solo i blocchi
  nella vista; un tetto ai worker. Test `many_small_diagrams_in_view_are_drawn_once` (1 545 thread
  in 44 frame con 40 diagrammi), `many_small_images_in_view_are_read_once`.
- **M20**: spezzare paragrafi, blocchi di codice e HTML lunghi, o tornare alla vista Source oltre
  una dimensione per blocco. Test `a_long_block_is_laid_out_without_freezing_the_window`.
- **M21**: un semaforo sulle decodifiche, un limite di pixel prima di decodificare
  (`ImageReader::with_limits`), un budget in byte sulle due cache.
- **B10**, **B11**, **B12**: saltare le celle fuori dal clip; contatori correnti di profondità al
  posto delle scansioni dello stack; pulire `columns` e legare lo scroll al documento. Test
  `a_wide_table_costs_a_frame_like_a_narrow_one`, `adversarial_markdown_is_read_in_bounded_time`.
- **B19**: larghezza del pulsante *Copy* dal pulsante stesso.
- **B23**: `pixels_per_point` nella chiave del layout (e in `estimated_for`), più il controllo
  sul riempimento dell'atlante dei font che `code_editor.rs:186` già fa. Test
  `adv_the_preview_lays_its_text_out_again_at_the_new_zoom`. In una finestra larga la larghezza
  del testo è ferma a 920 punti e lo zoom non cambia la chiave. Dedotto, non provato: gli
  stessi galley tenuti punterebbero in un atlante svuotato (glifi sbagliati) dopo una sessione
  molto lunga.

Punti aperti dalla fase 9, non fatti:

- La barra orizzontale di una tabella larga è sotto la sua ultima riga: in una tabella più alta
  della vista, finché l'ultima riga non è in vista, si scorre di lato solo con `Shift` e la
  rotella o con un trackpad.
- Una riga di tabella larga impagina tutte le sue celle al primo frame in cui entra in vista,
  anche quelle fuori dalla colonna (le disegna solo se in vista, B10): sul documento di 60
  tabelle da 24 colonne il salto a un titolo costa 2,1 ms di mediana contro 0,7 prima (sezione
  9, "Dopo la fase 9"). Impaginare solo le colonne vicine allo spostamento della tabella.
- I tasti dell'anteprima non comprendono `Space` / `Shift+Space` (un browser scorre di una
  pagina) né `←` / `→` per una tabella larga: non chiesti dalla review, non aggiunti.

**Editor, Compare, inspector**

- **M22**: gestire `Event::Copy` una volta a frame al livello dello stream di Compare, da
  `compare_stream.selection` e dal layout in cache. Test
  `e2e_inspector_compare_copies_a_selection_scrolled_out_of_view`,
  `flowd_compare_copies_the_text_git_has`.
- **M23**: cercare nelle righe grezze (`raw()`, poi `expanded_offset` per le posizioni). Test
  `editor_find_counts_no_space_where_the_file_has_a_tab`,
  `editor_find_finds_the_tabs_of_the_file_with_a_regex`,
  `flowd_find_in_the_editor_counts_what_is_in_the_text`.
- **M24**: tenere il fine riga di ogni riga, o chiedere prima di uniformare. **B9**: togliere il
  BOM alla lettura, ricordarlo, riscriverlo al salvataggio. Test
  `flowd_the_editor_saves_exactly_what_was_typed`.
- **M25**: mostrare l'occorrenza con un margine alto quanto la barra. Test
  `flowd_the_find_bar_fits_small_windows`.
- **M35**: `show_rows` o lo schema a righe ritagliate delle altre liste. Test
  `flowd_locally_ignored_files_at_every_count_and_size` (la correzione di `a7e6012` regge: le
  intestazioni restano nell'inspector con 0, 3 e 500 file alle tre dimensioni).
- **B7**: `view.find.seen = None` in `follow_text` quando il testo cambia. Test
  `e2e_inspector_find_count_follows_an_edit_made_while_the_bar_is_open`.
- **B8**: lo stesso filtro `editor.path == path` nei due punti.

- **M36**: la radice del repository negli Id dei due campi del messaggio, o buttare i due
  `TextEditState` in `put_repo_view`. Test `adv_undo_in_the_commit_message_stays_in_its_repository`
  (`flows_adv.rs`: dopo un undo in B, "Secret message of repository A"). `repo_view.rs:1-3`
  promette "what was typed in one never shows in another"; è il vicino di A6, e la sua
  correzione, limitata a `code_editor.rs`, non lo chiuderebbe.

**Storia di un file**

- **M38** (segnalato da Matteo il 2026-11-18, dopo la review): nella *File History* si
  selezionano righe della diff di un commit e il tasto destro offre *Show History of Selected
  Lines*; il click non fa nulla, senza un messaggio. Due cause:
  - `history_view.rs:563` disegna la diff con `render_diff_viewer` e ne butta il risultato:
    l'azione `DiffAction::ShowLineHistory` che il menu restituisce non arriva a nessuno. La
    voce è offerta perché il renderer la mette sempre (`diff_view.rs:3038`, `line_history: true`).
  - `line_history_target` (`app/line_history.rs:37`) risponde `SELECT_LINES` ("Select lines in a
    file's diff or in the file first") ogni volta che la storia è aperta
    (`diff_history_active`), e legge solo la selezione della diff dell'inspector, non quella
    della storia (`FileHistoryState::diff_selection`): anche *File: Show History of Selected
    Lines* dalla palette fallisce, con un messaggio che dice il contrario di quello che si vede.

  Vale anche per la diff della storia di righe stesse (*N commits of lines …*), che passa dallo
  stesso codice. Nessuno dei 14 revisori l'ha visto: la classe è *un'azione restituita da una
  vista e ignorata dal chiamante*, la stessa di M3 e A12 (voce offerta, click che non arriva).
  Correzione: `history_view` restituisce un `HistoryAction::ShowLineHistory`; con la storia
  aperta `line_history_target` prende commit e percorso dalla voce selezionata
  (`selected_entry()`: `hash`, `path`) e le righe da `diff_selection.file_lines` della storia
  (lato nuovo, il vecchio per un file cancellato in quel commit); oppure, se non si vuole,
  la voce non va offerta lì. Test `e2e_the_history_of_lines_selected_in_a_file_history_s_diff`
  (`flows_history.rs`): `left: None, right: Some((2, 2))`, stato "Repository refreshed".

**Create Pull Request**

- **M39** (segnalato da Matteo il 2026-11-18, dopo la review: in un repository con
  `.azuredevops/` il primo Markdown della cartella non è visto come template, quelli annidati
  sì). Riprodotto con cinque disposizioni (`flows_azure_templates_core.rs`): il default
  `.azuredevops/pull_request_template.md` (anche scritto in maiuscolo) è trovato e usato, con o
  senza altri template in `pull_request_template/`, e anche con un template per un altro branch.
  Sparisce in un caso solo: quando c'è un template per il branch di destinazione
  (`pull_request_template/branches/main.md` puntando a `main`). `find_templates` mette quello in
  testa ai candidati per il default e tiene solo il primo (`defaults.insert(0, …)`, poi
  `defaults.first()`): il `pull_request_template.md` non è più né il default né tra gli altri.
  Che il template del branch parta per primo è giusto (Azure DevOps fa così); che il default
  non si possa più scegliere no, anche se nemmeno il menu *Add a template* di Azure DevOps lo
  elenca (mostra solo la cartella `pull_request_template/`): il punto è lato CtrlGit, ma in un
  repository così anche Azure DevOps userebbe il template del branch.
  Confermato da Matteo: il suo repository ha un `pull_request_template/branches/<base>.md`, che
  CtrlGit vede e usa. Il repository è a posto: è il caso riprodotto, lato CtrlGit.
  Correzione: tenere il default tra i template offerti dopo quello del branch; e nella finestra
  dire da dove vengono i template (il tooltip del campo: "from `<base>`"). Test
  `azure_devops_lists_its_default_template_beside_the_target_branch_s`.

**Sidebar, dialoghi, impostazioni**

- **M26**: rifiutare un nome già usato da un'altra categoria (senza spazi ai bordi e senza
  distinguere maiuscole), dirlo nella riga e tenere il campo aperto. Test
  `flows_sidebar_renaming_a_category_to_a_taken_name_keeps_names_unique`,
  `flowb_renaming_a_category_to_a_name_in_use_does_not_make_two`.
- **M27**: `ui.shrink_clip_rect(ui.max_rect())` al posto di `set_clip_rect`, che in egui
  *sostituisce* il clip (`ui.rs:685`). Test
  `flowb_category_headers_scrolled_away_stay_inside_the_list` (un click sul campo del filtro
  richiude 'Category 00').
- **M28**: stato, blocco ed errore in un'area che scorre con altezza limitata. Test
  `flowb_pull_request_window_at_three_sizes_with_a_refusal`. La finestra minima è 800×500
  (`main.rs:85`): 640×420 punti si raggiungono con lo zoom al 125%. Il rifiuto del tentativo di
  prima resta mostrato dopo *Cancel* e riapertura. Da aggiungere a `Driver::exercise_window`: la
  finestra resta dentro lo schermo.
- **M29**: mostrare l'errore REST da solo quando CtrlGit ha un token o l'errore non è 401/403;
  il suggerimento di `gh` solo senza token; un pezzo per riga. Test
  `flowb_pull_request_header_refresh_against_a_server` (serve una macchina con `gh` installato e
  non autenticato su quell'host).
- **M37**: i rami di `prompt_modal` e `clone_repo_modal` sopra quello di Settings nella catena
  di `Esc` (la correzione di M37 della terza review aveva aggiunto sopra solo `code_search` e
  `range_diff`). Test `adv_esc_in_a_dialog_over_settings_leaves_settings_open`: in Settings,
  `Ctrl+Shift+P`, "create branch", Invio, un nome, `Esc`: Settings sparisce e *Create Branch*
  resta aperto.
- **B24**: far passare `show_reword_prompt`, `ask_merge_parent` e il `request_destructive` di
  `restore_file.rs` da `offer_modal`. Test
  `adv_the_reword_dialog_waits_for_the_dialog_opened_meanwhile`. Vicino, solo letto:
  `pending_modal` è un posto solo (`shortcuts.rs:13`), una seconda risposta sostituisce la prima.
- **B13**: togliere la funzione. **B14**: chiudere la scheda, o tenerla tra quelle salvate finché
  è aperta. Test `flowb_remove_the_open_repository_with_its_x`. **B15**: una casella accanto ai
  pulsanti *Apply*, o scrivere `commit.gpgSign` al cambio. Test
  `flowc_the_sign_every_commit_switch_takes_effect_like_the_other_switches`.

Decisioni di Matteo per la fase 10 (18/11/2026): **B14**, la ✕ sul repository aperto chiude anche
la sua scheda; **B15**, *Sign every commit* vale subito, come gli altri interruttori. **M26**:
deciso dalla correzione proposta qui sopra (il nome già usato è rifiutato), non chiesto.

Punti aperti dalla fase 10, non fatti:

- Nelle viste in sola lettura (diff, blame, merge tool) la barra di ricerca ha solo il margine
  quando mostra un'occorrenza: una sulla prima riga, in una vista stretta, resta sotto la barra.
  Lo spazio sopra la prima riga è stato aggiunto solo all'editor (il caso di M25).
- Un portachiavi che non risponde mai (visto su Xvfb con una sessione D-Bus nuova, senza Secret
  Service) lascia *Create Pull Request* su "Reading the commits and the account…" e la sezione
  PULL REQUESTS senza risposta: i thread `ctrlgit-read-pu`, `ctrlgit-pull-re` e
  `ctrlgit-ci-stat` aspettano `ctrlgit-secrets`. Un limite di tempo sulla lettura del token, poi
  "senza token".
- `flowd_compare_copies_the_text_git_has` (Ctrl+A e Ctrl+C su un file di 20 000 righe in Compare)
  non è stato portato: M22 è coperto da
  `e2e_inspector_compare_copies_a_selection_scrolled_out_of_view`.

**Prestazioni** (sezione 9)

- **M31**: leggere i commit del lookahead solo con hash e genitori, o riusare le righe quando
  l'impronta della storia è quella dello stato mostrato. Test: il `walked` del cursore per un
  limite fisso.
- **M32**: raccogliere le icone di una lista in una sola `Shape` dopo le righe, o metterle
  nell'atlante dei font.

**Test e benchmark**

- **B20**: i test isolati non devono trovare le CLI vere (un `PATH` senza `gh` e `glab`, o un
  interruttore letto da `find_cli_binary`). **B21**: cartelle temporanee che si cancellano da
  sole. **B22**: `autoFetch` spento in `isolate_bench_config`.

Fatto nella fase 11 (18/11/2026):

- **B2**: `core.quotePath=false` va sulla riga di comando (`-c`), come per B5; nessun'altra
  chiamata mette impostazioni in `GIT_CONFIG_*` (un test scorre i sorgenti di core e UI). Test
  `git_config_environment.rs` (falliscono entrambi sul codice di prima).
- **B20**: `find_cli_binary` cerca le CLI solo nelle cartelle di `CTRLGIT_CLI_PATH` quando c'è
  (vuota: da nessuna parte); `curl` resta trovato come prima. `run_isolated!` la punta a
  `<area>/cli`, dove un test mette i suoi sostituti (quello di Antigravity ci è stato spostato).
  **La causa comune c'è**: le 207 cartelle `cg_e2e_*` rimaste in `/tmp` dalle suite precedenti
  contenevano tutte e sole `.local/state/gh/device-id`, scritto dal `gh` vero dopo la fine del
  test; anche `e2e_a_branch_tracking_the_main_line_is_published_under_its_own_name` ha un remote
  GitHub Enterprise, quindi la lettura dello stato CI chiedeva il token a `gh`. Se la pulizia
  fallisce ancora, il messaggio elenca cosa è rimasto nell'area. Test
  `e2e_an_isolated_test_never_finds_the_installed_gh_or_glab` (`gh` e `glab` finti sul `PATH` e
  in `~/.local/bin`: non trovati né lanciati; uno nella cartella del test sì; fallisce senza
  l'interruttore).
- **B21**: le 12 cartelle erano di `ops/tests.rs` (5 test più `ctrlgit_stash_options` e
  `autocrlf`), `repo_trust.rs` (3) e `option_like_names.rs` (4): ora sono guardie che si
  cancellano nel `Drop`, anche quando il test fallisce. In più il Cestino finto dei test
  (`trash::stand_in_folder`, uno per processo) restava a ogni suite: 14 cartelle
  `ctrlgit-trash-*` (790 accumulate in `/tmp`), dai binari `discard_to_trash` e `restore_file` e
  dai processi figli della UI. Nei due binari l'ultimo test che ha un repository lo cancella
  (`BinInUse`); i figli lo mettono nell'area (`CTRLGIT_TRASH_DIR`).
- **B22**: `bench_config` (nessun fetch automatico, stato CI, lista delle pull request, avatar
  né controllo aggiornamenti) per tutti i benchmark, e `CTRLGIT_CLI_PATH` vuota in
  `isolate_bench_config`. Test `e2e_a_benchmark_starts_nothing_that_goes_on_the_network`:
  repository con il remote su un server finto con un account, prima del fetch automatico
  scaduto; il server non riceve niente e git non parte verso il remote (sul codice di prima:
  `git fetch` e `GET /acme/app.git/info/refs`).
- **`Driver::exercise_window`** controlla anche i bordi dello schermo all'apertura e dopo ogni
  controllo (`assert_window_on_screen`, sul rettangolo dello schermo di egui, quindi anche con lo
  zoom); il test di M28 usa lo stesso controllo. Test
  `e2e_a_dialog_past_an_edge_of_the_screen_fails_the_window_check` (un dialogo finto oltre
  ognuno dei quattro bordi fa fallire il controllo, uno dentro no).

Punti aperti dalla fase 11, non fatti:

- `exercise_window` su tutti i dialoghi alla finestra minima (800×500): `Driver::window` conta
  come "dentro" un dialogo anche i controlli della finestra principale che il dialogo copre (li
  sceglie dal centro), e a quella misura ne usa uno (*Sign-off* della casella di commit) e il
  dialogo *Export Archive* scrive uno zip. Il controllo dei bordi gira quindi a 1440×900 su tutti
  i dialoghi e alle tre misure di M28 su *Create Pull Request*; per la misura minima su tutti
  serve prima scegliere i controlli dall'albero di AccessKit (figli della finestra), non dal
  rettangolo.
- Le verifiche con `gh` e `glab` veri, autenticati e no, e con la rete vanno alla fase 12, sulla
  macchina Windows (Matteo, 18/11/2026), insieme a quelle delle fasi precedenti che le
  richiedono (M29: "serve una macchina con `gh` installato e non autenticato").
- `a_passphrase_in_the_keychain_is_checked_before_it_is_saved_and_when_it_is_read_back`
  (`apps/ctrlgit/tests/askpass.rs`) fallisce sempre quando la cartella temporanea ha un
  percorso lungo (visto con `TMPDIR=/home/headless/.cache/ctrlgit-phase11-tmp`): il percorso
  della chiave del test passa i 100 byte, ssh lo taglia nella domanda (`'%.100s'`) e
  `passphrase::key_file` riconosce allora solo la chiave di CtrlGit. Su Windows `%TEMP%`
  (`C:\Users\<nome>\AppData\Local\Temp\`) ci arriva vicino: da guardare nella fase 12; la
  correzione è una cartella dal nome più corto nel test. In più la sua cartella resta quando
  fallisce (`temp_dir` senza guardia).
- `e2e_every_background_answer_waits_for_the_dialog_on_screen` (fase 10, B24) è fallito una
  volta su cinque suite intere, sotto carico, dopo 30 s (un'attesa scaduta; il messaggio è
  andato perso con la quota di `/tmp` piena); da solo passa in 0,3 s e nelle due suite dopo è
  passato. Da guardare se si ripete.
- Durante la fase `/tmp` (tmpfs con `usrquota`) è arrivato alla quota dell'utente: circa 12 GB
  sono nelle cartelle temporanee di altre due sessioni di Claude Code. Due suite sono fallite per
  "Disk quota exceeded" in `reword_long_history` e `e2e_thousands_of_changed_files_draw_only_the_rows_in_view`;
  le due suite contate sopra sono girate con `TMPDIR` su disco (`/home/headless/t11`, vuota).
- Gli avatar nei test e2e: `Driver::open` usa `CtrlGitConfig::default()`, che scarica gli avatar;
  non verificato se una suite fa partire `curl` verso Gravatar con gli indirizzi
  `@example.invalid` dei fixture.

Fase 12 (18/11/2026), sul PC Windows di sviluppo; gli esiti riga per riga sono nella sezione 13.

- **W1, critico, corretto.** La bash MSYS di Git for Windows avvia un `.cmd`/`.bat` con
  `cmd.exe /c` senza virgolette per gli argomenti senza spazi: un nome di file con `&` era un
  comando. Il launcher (`difftool::run_as_tool_launcher`, `--launch-diff-tool`) è controllato
  per primo in `main` (il git che lo avvia ha le variabili dell'askpass vuote, che
  `run_as_askpass` leggerebbe come una domanda). Senza launcher (un binario di test) un file
  batch è rifiutato con il motivo.
- Nota per chi riproduce: le shell di Claude Code hanno `NoDefaultCurrentDirectoryInExePath=1`,
  che impedisce a `cmd.exe` di cercare `evil.bat` nella cartella corrente; l'app avviata da
  Esplora risorse non ce l'ha. Il test usa `md,pwned` (comando interno di `cmd.exe`) per non
  dipendere da questo.
- I test e2e dipendono da cosa è installato sulla macchina: l'editor di default è `code`, e con
  VS Code installato la barra ha il pulsante *Editor*. Corretti i due test che fallivano;
  `Driver::open` resta con la configurazione di default.

Punti aperti dalla fase 12, non fatti:

- `no_hooks_dir()` su Windows crea una cartella vuota `ctrlgit-no-hooks-<pid>-…` in `%TEMP%`
  per processo e non la toglie mai: ogni sessione dell'app ne lascia una, ogni suite due. È la
  scelta voluta (una cartella dove nessun altro può mettere hook); serve una pulizia (all'uscita,
  o delle cartelle di processi che non ci sono più).
- Gli strumenti di git (`DiffTool::Git`, il `diff.tool` della configurazione) partono ancora
  dalla shell di git: un `difftool.<nome>.path` o `.cmd` che è un `.bat` ha lo stesso problema
  di W1, come da riga di comando. Il `vscode` di git usa lo script `code` (sh), non `code.cmd`,
  quindi non è toccato (dedotto, non provato). Un `difftool.<nome>.cmd` del repository chiede
  già la fiducia.
- `adversarial_markdown_is_read_in_bounded_time`: il caso "unterminated fence" colora 488 KB di
  Rust con syntect, 1,4 s da solo in debug e 5,4 s con la suite intera su questo PC (limite 5 s).
  Non toccato: un CI Windows più lento potrebbe fallire. Proposta: misurare il parser senza
  linguaggio (` ``` ` senza nome) o alzare il limite per quel caso.
- La conferma in linea di *Reset (Defaults)* in Settings resta aperta dopo che si esce da
  Settings con `Esc` e la si ritrova al ritorno (nessun reset fatto).
- Su Windows `CTRLGIT_CONFIG_DIR` isola `config.json` ma non il portachiavi (Gestione
  credenziali): W16 e le azioni che leggono o cancellano credenziali non si possono provare
  senza toccare quelle di Matteo.
- Osservazione, non una W: dopo un `MoveWindow` con un'altezza enorme (1,6 milioni di px, un mio
  errore di script) la finestra non ha più disegnato, anche ridimensionata; il processo
  rispondeva. Nessun panic (il limite della superficie della correzione di A10 regge), ma non si
  riprende. Non riprodotto con una dimensione realistica.
- `a_passphrase_in_the_keychain_is_checked_before_it_is_saved_and_when_it_is_read_back` passa su
  Windows con questo `%TEMP%` (`C:\Users\white\AppData\Local\Temp`); con un nome utente lungo il
  percorso della chiave del test può passare i 100 byte (punto aperto della fase 11).
- Le verifiche con `gh` e `glab` veri e la rete (punto aperto della fase 11, M29) non sono state
  fatte: `glab` non è installato e `gh` è autenticato con l'account di Matteo.

## 5. Percorsi dell'utente

Cinque subagenti hanno usato le funzioni nuove con test e2e headless che guidano tutta l'app
(click, tasti, trascinamenti), in file esplorativi separati, confrontando ciò che l'app mostra
con il disco, con l'output di git e con ciò che uno strumento finto riceve. Ogni test fallito è
stato rilanciato da chi scrive: stesso esito, salvo M12.

| Percorso | Test | Falliti | Punti |
| :--- | :--- | :--- | :--- |
| A. Anteprima Markdown, Mermaid, icone | 15 | 7 | A10, M12, M13, M16, M17, M18 |
| B. Vista *Repositories*, sidebar, *Create Pull Request*, menu dei branch | 15 | 7 | A7, M26, M27, M28, M29, B14 |
| C. *Settings*, strumenti esterni, interruttori di pull request e AI | 14 | 4 | A12, M30, B15 |
| D. Editor, ricerca, menu dei file, copia in Compare, discard, inspector | 15 | 9 | A4, A5, A9, M22, M23, M24, M25, M35, B9 |
| E. Grafo sulla storia a pagine | 20 | 7 | A8, M10, M11, B16, B17 |

Quello che ha retto, confrontato con git e con il disco:

- **Storia a pagine**: scorrere fino in fondo dà esattamente `git log`, ogni commit una volta, in
  ordine: una fila di 5 000; lunghezze di 1 000, 1 001, 1 500, 2 000 e 2 001; merge ogni tre
  commit; 300 branch e 300 tag, tre radici, stash su commit vecchi; first-parent, anche cambiato
  mentre una pagina arriva; un clone shallow. Figli datati fino a 2 600 commit prima dei
  genitori: le due correzioni di ieri (`bd32da1`, `cc6eb5a`) reggono. Storia cambiata da fuori
  mentre una pagina è in viaggio (commit, amend, squash, branch cancellato, fetch, stash, drop):
  le righe tornano a `git log`. I risultati della ricerca sono quelli di `git log --grep`.
- **Interruttori**: i 36 di Settings su 14 pagine scrivono `config.json` e lo riportano byte per
  byte, sopravvivono al riavvio, rispondono a Tab e Spazio. Pull request spente: zero richieste
  all'avvio, al refresh, in ogni menu, in palette e cambiando repository; riaccese, la lista si
  carica senza riavvio; spente con *Create Pull Request* aperta, la finestra si chiude e non
  parte nessun POST. AI: *Cancel* non manda nulla.
- **Diff tool**: da file unstaged, staged, di un commit e dalla palette, con nomi con spazi,
  virgolette, trattino iniziale e accenti, lo strumento finto riceve ciò che riceve da `git
  difftool`. Uno strumento che non esce mai lascia l'app reattiva. Senza strumento la voce è
  grigia e Settings dice dove impostarlo.
- **Editor**: il testo non salvato sopravvive a un altro file, a Compare e ritorno, a un refresh,
  a `Esc Esc`, all'uscita annullata; nulla è scritto senza *Save*; un *Save* che fallisce lo dice
  e tiene il testo; vista di lettura ed editor tengono la stessa prima riga (5 000 righe, a capo
  automatico acceso e spento).
- **Anteprima**: l'interruttore con pulsante, palette e `Ctrl+Shift+V` alle tre dimensioni; i
  link a script non eseguono nulla; i 10 tipi di diagramma del piano; 31 diagrammi; un file da
  5 MB; un `.md` binario; le icone per tipo in Files, Changes e nei file dei commit.
- **Vista *Repositories***: nomi vuoti, lunghi, duplicati alla creazione; rename e delete dal `…`
  e dal tasto destro; trascinamento ovunque; una cartella sparita; 300 repository in 30
  categorie; sezioni piegate che sopravvivono a cambio di repository e riavvio.
- ***Create Pull Request***: intera a 1280×820 e 800×500 con `exercise_window`, un 422, un server
  irraggiungibile; le scorciatoie non passano sotto la finestra.

## 6. Passata avversaria

Per ultima: un subagente su un altro modello (Fable) ha avuto il registro di tutti i punti
trovati, con ciò che ogni revisore aveva provato e trovato a posto, e il compito di cercare solo
ciò che mancava, leggendo il sorgente delle dipendenze e scrivendo test e2e (`flows_adv.rs`,
7 test, 6 falliti, rilanciati da chi scrive con lo stesso esito). Ha generalizzato dalle classi
già trovate invece di ripeterle.

| # | Punto | Classe da cui viene |
| :--- | :--- | :--- |
| A13 | Il menu di un file modificato agisce su un altro file dopo un refresh | Id dalla posizione (A7, A8): le liste di file non erano coperte dalle correzioni proposte |
| M36 | `Ctrl+Z` nel messaggio di commit riporta il testo di un altro repository | stato di un `TextEdit` portato da un testo a un altro (A6) |
| M37 | `Esc` in un dialogo sopra Settings chiude Settings | instradamento di `Esc` con due livelli aperti (M37 della terza review, corretto per due finestre sole) |
| B23 | L'anteprima Markdown non rifà il layout al cambio di zoom | cache che cuociono dentro un valore (M15, il tema) |
| B24 | Un dialogo aperto da una risposta in ritardo sostituisce quello aperto nel frattempo | risposte in ritardo (M38 della terza review, corretto per un caso solo) |

Ha cercato senza trovare nulla, e la prossima review può non rifarlo: reword e rebase interattivo
di un commit fuori dal branch di HEAD (B16) si rifiutano in modo pulito (`ops/reword.rs:78`,
`interactive_rebase.rs:190`), nessuna storia riscritta; la rotella sotto un menu di file aperto;
il file di un commit e poi *Save* (la vista a una revisione è in sola lettura); le risposte in
ritardo di blame, `read_then`, cache di Mermaid e delle immagini; la cache del grafo
(`invalidate_cache` a ogni refresh completo); la selezione di Compare quando la diff è riletta;
Invio su una casella con il focus in un dialogo; `Ctrl+Z`/`Ctrl+Y` di git tenuti premuti (l'undo
è a un livello e rifiuta il secondo); *Create* nella finestra delle pull request mentre il remote
è ancora in lettura (disabilitato); l'undo nell'output dell'editor dei conflitti; discard con il
Cestino su submodule e link simbolici.

Non ha provato: A13 sulle liste staged, dei commit e di Compare (solo lette); il click singolo
ritardato su una riga di *Repositories* (`sidebar/mod.rs:1266`: apre il repository 0,3 secondi
dopo, qualunque cosa si sia aperta nel frattempo); l'ordine di Tab tra i nuovi interruttori; le
caselle dentro i menu; l'undo dei campi di Settings tra repository (stessa classe di M36).

## 7. I test di questa review

I test esplorativi (correttezza, percorsi e passata avversaria) sono in
`docs/reviews/CODE_REVIEW_2026-11-18_tests/`, fuori dai crate: ogni fase di correzione prende il
test del suo punto come test di regressione.

| File | Da dove viene | Test | Falliti |
| :--- | :--- | :--- | :--- |
| `flows_core.rs` | core e strumenti esterni (core) | 9 | 8 |
| `flows_gitsem.rs` | semantica git (core) | 5 | 4 |
| `flows_sec_core.rs`, `flows_sec.rs` | sicurezza (core, UI) | 2 + 1 | 3 |
| `flows_graph.rs`, `flows_graph_core.rs` | grafo (UI; due sonde ignorate nel core) | 2 + 2 | 2 |
| `flows_inspector.rs`, `flows_inspector_core.rs` | inspector, editor, Compare | 6 + 1 | 5 + 1 |
| `flows_markdown.rs` | Markdown, Mermaid, icone | 14 | 11 |
| `flows_sidebar.rs` | sidebar, dialoghi, impostazioni | 2 | 2 |
| `flows_flowa.rs` … `flows_flowe.rs` | percorsi dell'utente A–E | 79 | 34 |
| `flows_adv.rs` | passata avversaria | 7 | 6 |
| `flows_history.rs` | M38, segnalato da Matteo dopo la review | 1 | 1 |
| `flows_azure_templates_core.rs` | M39, segnalato da Matteo dopo la review (core) | 1 + 1 sonda | 1 |

I file del core avevano lo stesso nome di quelli della UI (`flows_<nome>.rs` in
`crates/ctrlgit-core/tests/`): spostandoli hanno preso il suffisso `_core`. Per rilanciarne uno:
rimetterlo in `crates/ctrlgit-ui/src/app/e2e_tests/` con la riga `#[cfg(flows_x)] mod flows_x;`
in `mod.rs` e compilare solo il binario dei test della UI con quel `cfg` (`cargo rustc -p
ctrlgit-ui --lib --profile test -- --cfg flows_x`), o in `crates/ctrlgit-core/tests/` per quelli
del core.

Alcuni test falliscono apposta su più punti e si fermano al primo; due dipendono dalla macchina
(M12 dai tempi, M29 da un `gh` installato e non autenticato).

## 8. Finestra vera

Su Xvfb (1600×1000, senza window manager), build release di `a7e6012`, `CTRLGIT_CONFIG_DIR` in
una cartella di prova, repository usa e getta con un README pieno (tabella, lista di task,
immagine presente e mancante, tre blocchi Mermaid di cui uno non valido), file di molti tipi e
41 commit. Finestra alla dimensione di avvio (1280×820), tema Dark+ e GitHub Light.

Ha retto: le icone Material nell'albero dei file (cartelle `src`, `tests`, `docs`, `.github`,
`assets`; file senza estensione e con estensione sconosciuta), leggibili anche nel tema chiaro;
l'anteprima Markdown con il suo interruttore, che ricorda la scelta per file; flowchart e
sequence diagram; il blocco non valido, che resta come codice con "Diagram not drawn: Not a
diagram kind this preview draws"; l'immagine mancante con il suo testo alternativo; il link
relativo a `docs/guide.md`, che apre l'altro file in anteprima; *Settings → External Tools*
(tre sezioni, preset, "Executable not detected in system PATH" e "git has no diff.tool and no
preset is installed" detti prima di usarli); *AI Assistant* con i quattro interruttori; la
vista *Repositories*; il pulsante del commit box, intero (M36 della terza review); `Esc` che
esce da Settings senza chiudere il file aperto sotto, anche dopo un cambio di tema. Nessun
`ctrlgit_crash.log`.

Non ha retto:

- **B19. Il pulsante *Copy* dei blocchi di codice e dei diagrammi va a capo: "Cop / y".**
  `markdown/render.rs:1193` e `markdown/mermaid.rs:416`: la larghezza è `text_width("Copy") +
  14.0`, meno del testo più il margine interno del pulsante nel tema dell'app, e l'etichetta si
  spezza su due righe uscendo dal rettangolo. **Riprodotto** nella finestra (passando il mouse
  su un blocco di codice e su un diagramma). Correzione: prendere la larghezza dal pulsante
  stesso (`Button` con `truncate`/`extend`, o misurarlo con il suo `button_padding`). Test: la
  larghezza disegnata del testo sta dentro il rettangolo del pulsante.

- **A10, i due crash.** Dopo il rapporto del percorso A, provati qui: un repository con un
  `flowchart LR` di 80 nodi in fila e uno con un SVG largo 20 000 px mostrato da un file
  Markdown. In entrambi i casi l'app si chiude appena l'anteprima si apre, con `wgpu error:
  Validation Error … Dimension X value … exceeds the limit of 16384` e un `ctrlgit_crash.log`.

Note, senza punto: alla dimensione di avvio *Reset Defaults* in fondo alla sidebar di Settings
è sotto il bordo (ci si arriva scorrendo); aprire *Cloud & Forge Integrations* lancia `git
credential-manager --version`, e il suo fallimento atteso accende l'avviso rosso "⚠ 1" sul
pulsante *Git Console* (codice di prima di questa review, fuori ambito: va in ROADMAP se
interessa).

## 9. Prestazioni

Benchmark in release su questa macchina, a macchina ferma, prima di lanciare i revisori.
`a5881d7` è stato misurato di nuovo oggi (sorgenti estratti con `git archive`, cartella target
sua), così il confronto non dipende dai numeri scritti due giorni fa. Repository generati da
`scripts/bench_repos.py` (config isolata); il kernel di Linux è il clone in `~/Work/linux`.

| Misura | `a5881d7` (oggi) | `a7e6012` | |
| :--- | :--- | :--- | :--- |
| refresh completo, 30 000 commit e 5 000 modifiche (mediana di 3, tre lanci) | 80,5 / 81,1 / 82,9 ms | 93,0 / 94,4 / 94,5 ms (un lancio a 82,0) | **+14%** (P1) |
| tick idle / status | 68,6–69,1 / 58,9–59,5 ms | 67,9–69,6 / 57,8–59,5 ms | invariati |
| conflitto da 20 000 righe: idle (tre lanci) | 2,62–2,66 ms | 2,92–2,96 ms | **+11%** (P2) |
| conflitto: scroll dei pannelli | 2,67–2,76 ms | 2,94–2,96 ms | **+8%** (P2) |
| conflitto: scegli un lato e vai al successivo / Take all | 27,6–27,8 / 21,5–21,8 ms | 29,0 / 22,6–22,7 ms | +5% (P2) |
| Compare, 5 000 file: scroll / salto fino alla diff / tutti i file | 0,65 / 4,42 / 1,23 ms | 0,69 / 4,61 / 1,30 ms | +4–6% (P2) |
| Compare: idle sul grafo / memoria dopo l'uscita | 0,35 ms / 11,6 MB | 0,36 ms / 11,6 MB | invariati |
| grafo da 30 000 commit: idle / scroll / fino alla fine | 0,91 / 1,10 ms / 520 ms | 0,96 / 1,13 ms / 529 ms | +3–5% (P2) |
| grafo da 30 000 commit: heap alla fine | 46,4 MB | 40,7 MB | −12% |
| memoria alla fine di `bench_workflows` | 32,7–33,1 MB | 33,2 MB | invariata |
| diff da 100k righe: idle / scroll (unificata), Ctrl+F (mediana) | — | 1,15 / 1,57 ms, 8,03 ms | come nella terza review (1,12 / 1,63, 8,08) |
| status di un checkout sparse (`bench_status`) | — | 27,0 ms in process, 0 processi | come nella terza review (26,9) |

Misure nuove, senza un prima con cui confrontarle:

| Misura | `a7e6012` |
| :--- | :--- |
| kernel, 300 000 righe: fino alla fine / frame peggiore durante il caricamento / frame da 100 ms o più | 18 s / 25–27 ms / 0 (tre lanci) |
| kernel, 300 000 righe: heap alla fine | 460–503 MB (con la ricerca aperta 510 MB) |
| kernel, freccia a 240 000 righe di profondità, ogni frame: mediana / p90 / massimo | 3,0–3,2 / 9,0–9,3 / 15–76 ms |
| kernel, freccia fino al dettaglio disegnato: mediana / p90 / massimo | 13 / 28–84 / 74–206 ms (P3) |
| kernel, 700 070 righe a pagine contro una lettura intera (`bench_history_pages`) | stesse righe, 1 350 pagine, 2 riletture intere, 21,9 s |
| `bench-hist` (200 001 commit in fila) con la ricerca aperta: frame peggiore / fino alla fine | 11 ms / 7 s |
| sidebar: 200 branch e 199 tag / kernel (954 tag) | 0,27 ms / 0,15 ms a frame |
| anteprima Markdown del `CHANGELOG.md` (816 blocchi): idle / scroll / salto a un titolo | 0,34 / 0,38 / 1,71 ms |
| anteprima Markdown: heap prima di aprire / dopo aver chiuso il file | 2,9 MB / 24,3 MB (P4) |

Tutti i frame restano sotto il budget di 4 ms tranne quelli già noti del kernel. Ma la regola 0
della skill `performance` dice "più veloce, mai peggio", e due cose sono peggiorate in modo
ripetibile: il refresh completo (P1) e, di poco, i frame di alcune viste (P2). Le cause sono
sotto.

Nota: `bench_sidebar` lanciato sul clone del kernel ha fatto partire il fetch automatico
dell'app (`git fetch --all --prune` e `git ls-remote --tags origin` verso kernel.org): i
benchmark isolano la configurazione ma non la rete.
### Le cause, misurate

A revisori finiti e macchina ferma: una copia di `a7e6012` con il lookahead delle pagine a zero
e le icone dei file spente di default, alternata a `a7e6012`.

| Misura | `a5881d7` | `a7e6012` | copia di prova |
| :--- | :--- | :--- | :--- |
| refresh completo (tre lanci) | 80,5–82,9 ms | 92,9 / 93,3 / 95,6 ms | 85,4 / 83,5 / 81,6 ms |
| pannello dei conflitti, idle | — | 1,35–1,36 ms | 1,24 ms |
| conflitto da 20 000 righe: idle | 2,62–2,66 ms | 2,92 ms | 2,79 ms |
| Compare: scroll / tutti i file | 0,65 / 1,23 ms | 0,69 / 1,31–1,33 ms | 0,68 / 1,30 ms |
| grafo da 30 000 commit: idle | 0,91 ms | 0,92–0,93 ms | 0,92–1,00 ms |

- **P1 (M31)**: confermato. Un refresh completo senza cursore chiama `first_page(limit)`, che ora
  legge `limit + lookahead(limit)` commit, con `lookahead = clamp(2000, 10000)`: 3 001 commit
  invece di 1 001, decodificati interi (autore, oggetto, corpo), solo perché `page_len` cerchi
  una coppia genitore/figlio a cavallo del taglio. Senza lookahead il refresh torna a 82–85 ms. E
  ogni azione, anche uno stage che non muove la storia, fa un refresh completo.
- **P2**: le icone (M32) spiegano circa metà dello 0,3 ms dell'editor dei conflitti (a ogni riga
  con un'icona la texture cambia e epaint apre una mesh nuova: `tessellator.rs:1518-1528`);
  l'altra metà non è attribuita. In Compare le icone non c'entrano: lì le diff incorporate sono
  diventate interattive per la selezione e la copia (un `interact`, una scansione degli eventi e,
  sotto il puntatore, un `hit_test` a frame). Il +5% sul frame idle del grafo visto nella prima
  misura non si ripete: era rumore.
- **P3**: non è una regressione. "Fino al dettaglio disegnato" misura la lettura in background
  del dettaglio: il merge `0d21364c6e` del kernel, alla riga 240 013, ha 10 254 file. Il costo
  fisso in profondità è M33; i frame peggiori sono B18.
- **Dopo la fase 8** (`733c3f8` contro la fase 8, release, alternati, tre lanci; `big-history`
  aveva ancora le sue 5 000 modifiche, ma il refresh qui misura 53–56 ms e non 93: lo stato del
  repository di prova non è quello della prima misura, il confronto alternato regge comunque). P1:
  leggere i commit del lookahead solo con hash e genitori non serve, la lettura degli oggetti (a
  freddo, 4 µs a commit) costa quanto quella intera (12,6 ms contro 12,9 per 3 001 commit a
  caldo); il refresh completo riusa la prima pagina quando la storia è la stessa: 36–42 ms contro
  53–56. Dopo un commit o un fetch la storia cambia e il cammino si rifà, 3 001 commit come
  prima. P2: con le icone nell'atlante dei font l'editor dei conflitti scende di 0,1 ms (idle
  2,80–2,86 contro 2,92–3,01 ms); resta circa 0,15–0,2 ms sopra `a5881d7` (2,62–2,66), la metà
  non attribuita, punto aperto. In Compare il costo dell'`interact` delle diff incorporate resta
  (scroll 0,68–0,70 ms contro 0,65 di `a5881d7`): 0,03–0,05 ms a frame, sotto il rumore di una
  misura; non vale una correzione a sé, punto aperto se Compare cresce.
- **Dopo la fase 9** (`98a0e03` contro la fase 9, release, alternati, tre lanci). Anteprima del
  `CHANGELOG.md` (849 blocchi): idle 0,34–0,37 ms contro 0,35–0,38, scroll 0,41–0,43 contro
  0,42–0,43, salto a un titolo 1,72–1,80 contro 1,73–1,78, heap dopo la chiusura 22,6–22,7 MB
  contro 22,7–22,8: invariati. Un documento nuovo per M16, 60 tabelle da 24 colonne e 12 righe
  (`TABLES.md`, 901 blocchi): idle 0,61–0,62 contro 0,62–0,63 ms; scroll mediana 0,66–0,68
  contro 1,11–1,14 e massimo 4,3–4,5 contro 6,3–6,4, ma p90 2,18–2,19 contro 1,69–1,72; salto
  a un titolo mediana 2,09–2,18 contro 0,70–0,73, p90 3,1–3,2 contro 3,6–3,7, massimo 5,9–6,4
  contro 8,5–8,8. Non è lo stesso schermo: prima ogni riga, schiacciata a 38 punti per colonna,
  andava a capo su quattro o cinque righe di testo, ora è una riga sola, e in uno schermo entrano
  circa tre volte tante righe di tabella da impaginare al primo frame (24 celle ciascuna). Per
  riga costa meno; resta un punto aperto (sezione 4) impaginare solo le colonne vicine alla vista.
- **P4**: non è memoria trattenuta dall'anteprima. I 21 MB sono la grammatica Markdown di syntect
  caricata dalla vista Source al primo uso (+18,8 MB, una volta sola); l'anteprima tiene 0,7 MB
  dopo la prima chiusura e nulla per i file successivi.

## 10. Documentazione

Passata di un subagente (Sonnet) su `README.md`, `docs/USER_GUIDE.md`, `docs/ARCHITECTURE.md`,
`docs/DEVELOPMENT.md` e `CHANGELOG.md` contro il codice. Ricontrollati a campione da chi scrive
i punti 1–5 e 17 (i numeri di riga sono quelli di `a7e6012`).

| # | Documento | Cosa non torna | Gravità |
| :--- | :--- | :--- | :--- |
| D1 | `README.md:275` | "Rust 2024 edition (version 1.85 or newer recommended)": `Cargo.toml:12` chiede `rust-version = "1.95"` e `DEVELOPMENT.md:11` dice 1.95. Con la 1.85 il workspace non compila (ricontrollato) | Medio |
| D2 | `README.md:122` | l'elenco delle categorie di Settings non ha *External Tools* (`settings/mod.rs:96`) (ricontrollato) | Basso |
| D3 | `README.md:418` | nell'esempio di config `"ctrlgit.mergeTool.command": "code --wait --merge …"` tra chiavi che hanno tutte il valore di default: il default è la stringa vuota (`config.rs:607`, `:1538`) (ricontrollato) | Basso |
| D4 | `README.md:43` | menu dello stash: *Hide in Graph*; la voce è "Hide Stash '<ref>' in Graph (Mute)" (`graph/canvas.rs:2894`) (ricontrollato) | Basso |
| D5 | `README.md` (tabella delle scorciatoie) | manca la riga generale di `Ctrl+S` ("Save the File: File / Compare / Merge Tool" nel cheat sheet) | Basso |
| D6 | `settings/shortcuts.rs:150-160` (cheat sheet) | manca `Alt+←` che torna indietro lungo i link dell'anteprima Markdown (README e USER_GUIDE lo dicono, il codice lo fa: `graph_tab.rs:1096`) | Basso |
| D7 | `README.md` (tabella delle skill) | 6 skill; in `.claude/skills/` sono 11 | Basso |
| D8 | `README.md` (License), `DEVELOPMENT.md:170-174` | non nominano Material Icon Theme né `merman`, le cui note di licenza sono però aggiunte a `THIRD_PARTY_LICENSES.txt` da `scripts/third_party_licenses.sh:27-67` | Basso |
| D9 | `USER_GUIDE.md:42` | "Mouse Back Button: Navigates back to the previous commit selection": non c'è una storia delle selezioni; il tasto esce da Settings, torna al repository padre, chiude diff o file, torna indietro nei link Markdown | Basso |
| D10 | `USER_GUIDE.md:287` | *Commit and push…*: l'etichetta è "Commit and push changes to N file(s)" (`inspector/mod.rs:2538`) | Basso |
| D11 | `USER_GUIDE.md:590` | *Solo Branch*: è "Solo this Branch in Graph" (`branch_menu.rs:703`) | Basso |
| D12 | `USER_GUIDE.md:306` | *Delete on the remote*: è "Delete {what} on the remote" (`sidebar/mod.rs:381`) | Basso |
| D13 | `USER_GUIDE.md:696` | `Show more`: è "Show {N} more ({x} of {y})" (`sidebar/mod.rs:3246`) | Basso |
| D14 | `ARCHITECTURE.md:114-151` | l'elenco di `app/` non ha `external_tools.rs` e `markdown_view.rs` | Basso |
| D15 | `ARCHITECTURE.md` (riga di `settings/`) | manca `tools.rs` | Basso |
| D16 | `ARCHITECTURE.md` (albero del core) | manca `test_http.rs` | Basso |
| D17 | `DEVELOPMENT.md:107` | il task *Test everything (as CI)* è descritto con `--no-fail-fast`; `.vscode/tasks.json:77` lo lancia senza, la CI con (ricontrollato) | Basso |
| D18 | `.claude/skills/verify/SKILL.md:29` | "about 1,060" test: sono 1644 e 18 ignorati | Basso |

Fase 11: corretti tutti e 18, ricontrollati sul codice di `323e1d1` (D14–D16: aggiunte le righe
di `app/external_tools.rs`, `app/markdown_view.rs`, `settings/tools.rs` e `test_http.rs`; D17:
è il task di `.vscode/tasks.json` a prendere `--no-fail-fast`, come la CI e come diceva il
documento; D18: "about 1,700"). Il controllo generale sulle fasi 1–10: le scorciatoie di
`keys.rs` sono tutte nel cheat sheet e nella tabella del README (con D5 e D6); i tre comandi
nuovi della palette (*Open Comparison in Diff Tool*, *Edit File Shown in CtrlGit*, *Open File
Shown in External Editor*) sono nella guida e nel CHANGELOG; nessuna impostazione nuova; nessun
file sorgente nuovo oltre ai test.

Tornano con il codice: tutte le scorciatoie nelle tre fonti (`app/shortcuts.rs`, cheat sheet,
tabella del README) a parte D5 e D6, tutte le chiavi `ctrlgit.*` citate e i loro default, i
titoli della palette, i numeri (195 icone di file e 92 di cartelle, limiti di immagini e
Mermaid, 13 temi), i circa 500 identificatori citati in `ARCHITECTURE.md`, e il CHANGELOG: la
sezione `[0.22.0]` è identica a quella del tag e ogni cambiamento visibile dopo il tag ha la
sua riga in *Unreleased*.

## 11. Cosa non si è potuto controllare

- **Windows e macOS a run time**: tutto è stato provato su Linux; clippy passa per i tre target.
  I punti che dipendono da Windows sono nella sezione 13.
- **La macchina con l'antivirus aziendale**: i costi per processo e per apertura di file sono
  ragionati (M34), non misurati lì.
- **Account e servizi veri**: i server di GitHub, GitLab, Bitbucket e Azure sono stub su
  127.0.0.1; i servizi cloud hanno l'host scritto nel codice e non si simulano.
- **Editor e diff tool veri**: solo script finti che registrano gli argomenti. Sublime Merge,
  P4Merge, WinMerge e i launcher di JetBrains non sono installati qui (B1 dipende da come si
  comportano).
- **Una GPU vera**: A10 è riprodotto con il rendering software, dove il lato massimo di una
  texture è 16 384; su una GPU vecchia è 8 192 e bastano 60 nodi in fila.
- **Non provato**: `Reachable`/`Ancestry` contro `git merge-base --is-ancestor` su storie a
  pagine (solo i test unitari esistenti); cloni shallow o con graft con il lookahead (ogni pagina
  legge 2 000–10 000 commit in più via `git log`); una bomba di decodifica vera (M21, per non
  fermare la macchina condivisa); il trascinamento della barra di scorrimento del grafo; i menu
  dei file su un submodule o su una selezione multipla; se reword e rebase di un commit fuori dal
  branch di HEAD (B16) si rifiutano in modo pulito.

## 12. Piano di correzione

Una fase, un commit. I test esplorativi del punto diventano i test di regressione della fase.
Nessuna correzione prima della risposta di Matteo.

| Fase | Punti | Cosa | Stato |
| :--- | :--- | :--- | :--- |
| 1 | C1, C2, A11, M1, M2, M7 | **Sicurezza**: nomi di push-remote e di `diff.tool` che eseguono comandi e avviso di fiducia; resolver degli href di usvg; token solo su https; ambiente del diff tool; percorsi di unità nei link | fatta: push remote e nomi di tool controllati e nell'avviso di fiducia, SVG senza file esterni, `https://…:8080` resta https e niente token d'ambiente o di `gh` su http, il diff tool senza askpass né credenziali, link con unità o stream rifiutati; 7 test di regressione; suite 1651 passati, 0 falliti |
| 2 | A1, A2, A3, A4, A9 | **Lavoro perso nel core**: restore sopra una cartella e in una cartella ignorata; file ignorati nel Cestino; *Discard All Changes* durante un merge; sparse checkout in *Locally Ignored Files* | fatta: il restore conta i file sotto una cartella e quelli delle cartelle ignorate (`--ignored=traditional`), una cartella nuova va nel Cestino intera solo senza file ignorati, *Discard All Changes* dice che chiude merge, cherry-pick o revert e lo chiede sempre, lo `skip-worktree` di uno sparse checkout non è più elencato; 5 test di regressione; suite 1656 passati, 0 falliti |
| 3 | A7, A8, A13, M14, M10 | **Menu e selezioni legati alla posizione**: Id stabili per le righe di sidebar, grafo, liste di file (inspector, file dei commit, Compare) e anteprima, in tutte le liste con un menu (tag, stash, pull request, submodule, worktree, *Repositories*); un'azione a frame che non ne sovrascrive un'altra. Guardrail: un helper per le righe con menu e `Response::context_menu` vietato in `clippy.toml` fuori da quello; un test che apre il menu di ogni lista, cambia la lista e controlla il bersaglio | fatta: ogni menu contestuale passa da `popup::context_menu` con una chiave di ciò su cui agisce (45 punti: sidebar, grafo, liste di file, Compare, reflog, blame, history, bisect, barra), `Response::context_menu` e `context_menu_opened` vietati in `clippy.toml`; i blocchi dell'anteprima hanno un id loro; `LoadMore` non sostituisce più l'azione del frame; 5 test di regressione (falliscono sul codice di prima); suite 1661 passati, 0 falliti |
| 4 | A5, A6, M36, M18, M24, B9 | **Editor e file su disco**: rilettura al refresh, domanda al *Save* se il file è cambiato, storia di undo per apertura e per repository (editor e messaggio di commit), fine riga misti, BOM | fatta: l'editor conosce i byte su disco (hash) e il *Save* chiede se un altro programma li ha cambiati (*Overwrite*, *Reload from Disk*), editor puliti e vista del file riletti al refresh (un probe per file), stato del testo per repository e per apertura (editor e messaggio di commit), fine riga misti tenuti riga per riga e BOM; 6 test di regressione; suite 1667 passati, 0 falliti |
| 5 | A10, M19, M20, M21, B10, B11, B12 | **Limiti dell'anteprima Markdown**: lato massimo delle texture, cache che non si svuota da sola, blocchi lunghi, budget di memoria, input costruiti apposta | fatta: SVG disegnati entro 2048 px (anteprima) e 4096 (diff delle immagini) da `rasterize_svg`, diagrammi entro 8192 e il lato massimo della GPU; le due cache non tolgono mai una voce chiesta nel frame, prendono ogni risposta pronta una volta a frame, limitano decodifiche (3) e disegni (2) e la memoria (128 MB ciascuna); bitmap con limiti di `image` (16 384 px, 256 MB); 64 KB di testo per blocco; celle fuori vista non disegnate; annidamento con contatori; una larghezza per tabella e stato dei blocchi per documento; 7 test di regressione; suite 1674 passati, 0 falliti |
| 6 | A12, M3, M4, M5, M6, M30, M34, B1, B3, B4, B5, B6 | **Strumenti esterni**: *Open in \<editor\>* su un file; diff tool in Compare (working tree, rename), `guitool`, pathspec letterali; sonde dimenticate a ogni apertura di Settings; ricerca nel PATH fuori dal frame | fatta: *Open in \<editor\>* di un file dalla sua cartella senza `-n`; Compare nel diff tool con il working tree (`WithWorkingTree`, `-R`) e i due nomi di un rename; `diff.guitool`/`merge.guitool` prima e `--gui`; pathspec `:(literal)`; `$MERGED` e `$BASE`; lo strumento senza le pipe di git; sonde dimenticate a ogni apertura di Settings; ricerca dell'editor sempre su un thread; voci per cartelle grigie con il motivo per lo strumento trovato; tre comandi di palette (il *Find* della palette non fatto: resta in B6); 6 test di regressione; suite 1678 passati, 0 falliti |
| 7 | M9, M11, M33, M38, B16, B18 (B17 se Matteo lo vuole) | **Grafo e storia dei file**: `pending_top` che si ferma, selezione profonda, corsie fuori dalla colonna, voci di riscrittura, costi all'arrivo di un dettaglio; *Show History of Selected Lines* nella *File History* | fatta: `pending_top` cerca il commit in cima fino a una pagina oltre le righe lasciate, poi resta dove si era; un commit selezionato che manca dalle righe nuove è sparito solo se le righe arrivano oltre il suo posto (una delle righe che lo seguivano c'è ancora), altrimenti resta selezionato; le linee delle corsie oltre la colonna del grafo non sono dipinte (kernel, 300 000 righe, 240 000 in profondità: frecce 0,9–1,2 ms a frame contro 3,0–3,2, scroll 1,2–1,6 contro 3,0–3,5); le voci di riscrittura chiedono a git una volta, su un thread, quando le righe non bastano, grigie nel frattempo; `prefetch_around_commit` con `hash_to_idx`, file ordinati e albero da 1 000 file in su costruiti dove il dettaglio è letto; *Show History of Selected Lines* dalla diff della *File History* e dalla palette (lato nuovo, il vecchio nel genitore per un file cancellato); B17 (Matteo: tenerla) la selezione e l'ultimo commit cliccato nel `RepoView`, ridati al ritorno con i dettagli, tolto ciò che è sparito nel frattempo; 8 test di regressione (7 falliscono sul codice di prima); suite 1686 passati, 0 falliti |
| 8 | M31, M32, M35 | **Prestazioni**: lookahead senza decodifica (o righe riusate), icone in una sola mesh, *Locally Ignored Files* virtualizzata; numeri prima e dopo nel commit | fatta: la decodifica non era il costo (3 001 commit letti solo con hash e genitori costano quanto letti interi: è la lettura degli oggetti), quindi un refresh completo con la stessa impronta della storia, gli stessi argomenti del cammino e lo stesso limite riprende la prima pagina e il cursore dell'ultimo (`first_page_kept`, solo in process, una pagina per repository fino a 8 MB, liberata da `forget_repository`): refresh completo 36,1 / 41,8 / 36,8 ms contro 52,8 / 56,4 / 53,7 di `733c3f8`; le icone sono glifi dell'atlante dei font (un `GlyphRasterizer` di egui di riserva, solo per i caratteri che nessun font ha), nella mesh del testo: pannello dei conflitti idle 1,25–1,28 contro 1,34–1,37 ms, conflitto da 20 000 righe idle 2,80–2,86 contro 2,92–3,01 e scroll 2,83–2,88 contro 2,91–2,95, Compare invariato (scroll 0,68–0,70 / tutti i file 1,28–1,31 contro 0,69–0,70 / 1,31–1,32), nessuna misura peggiorata, memoria uguale; *Locally Ignored Files* con `rows_in_view` (100 000 file: disegnate meno di 100 righe, prima tutte); 3 test di regressione (M31 e M35 falliscono sul codice di prima); suite 1688 passati, 0 falliti |
| 9 | M12, M13, M15, M16, M17, B19, B23 | **Anteprima Markdown, uso**: risposta in ritardo, *Preview* al primo click, colori del tema e zoom, tabelle larghe, tastiera, pulsante *Copy* | fatta: la lettura di un file di un commit sa il suo repository e il cambio di repository la lascia cadere; *Preview* (pulsante, palette, `Ctrl+Shift+V`) mostra l'anteprima al primo click da editor, blame e storia, e la palette dice lo stato visibile; la chiave del layout ha la generazione del tema e `pixels_per_point` (anche le stime), e i layout cadono quando l'atlante dei font si svuota; colonne delle tabelle mai sotto una dozzina di caratteri, tabella più larga della colonna in una `ScrollArea` orizzontale per riga che segue un solo spostamento per tabella, barra sotto l'ultima riga; frecce, Page Up/Down, Home/End con il puntatore sopra o dopo un click nell'anteprima (le frecce non passano più al file successivo), riga nella pagina *Shortcuts* e nel README; *Copy* largo quanto il pulsante stesso; 7 test di regressione (falliscono tutti su `98a0e03`); finestra vera su Xvfb; suite 1695 passati, 0 falliti |
| 10 | M8, M22, M23, M25, M26, M27, M28, M29, M37, M39, B7, B8, B13, B14, B15, B24 | **Sidebar, dialoghi, ricerca, AI**: `Esc` sopra Settings, template di Azure DevOps in *Create Pull Request*, dialoghi aperti da risposte in ritardo, categorie con lo stesso nome, clip delle intestazioni, *Create Pull Request* a zoom alto, errori delle pull request, copia in Compare, ricerca con i tab, AI spenta a richiesta in corso | fatta: `Esc` chiude prima il dialogo aperto sopra Settings (M37); Azure DevOps offre il `pull_request_template.md` subito dopo il template del branch di destinazione, il tooltip del campo dice da dove viene (M39); ogni risposta di `read_then` passa da `apply_answer` e le risposte dei canali da `offer_modal`, i dialoghi in attesa sono una coda, guardrail con un test sulle risposte e uno sul sorgente di `messages.rs` (B24); nome di categoria già usato rifiutato senza maiuscole né spazi, la riga lo dice e resta aperta (M26); `shrink_clip_rect` per le intestazioni di categoria e le quattro dell'inspector (M27); stato, blocco ed errore di *Create Pull Request* in una fascia che scorre, *Add Account…* nella riga dei pulsanti (M28); `gh auth login` solo senza token e con un 401/403, un pezzo per riga (M29); `Ctrl+C` di Compare una volta a frame dal layout in cache (M22); ricerca dell'editor nelle righe come scritte (M23); spazio sopra la prima riga dell'editor con la barra aperta e margine della barra nel reveal di editor, diff, blame e merge tool (M25); conteggio ricalcolato dal cursore dopo una modifica (B7); filtro sul file nei due punti del merge tool esterno (B8); `create_pull_request_web` tolta (B13); la ✕ chiude anche la scheda (B14, Matteo); *Sign every commit* scrive `commit.gpgSign` al cambio (B15, Matteo); AI spenta ferma la risoluzione in corso e i due invii ricontrollano (M8); 20 test di regressione (i 17 della UI falliscono tutti su `45d3bdd`, quelli del core per M39 anche; M26, M29 e M23 hanno anche test del core o unitari su API nuove); finestra vera su Xvfb per M27, M28 (125%, 800×500) e M29; suite 1715 passati, 0 falliti |
| 11 | B2, B20, B21, B22, D1–D18 | **Test, benchmark e documentazione**: test senza CLI vere e senza residui in `/tmp`, benchmark senza rete, `Driver::exercise_window` che controlla i bordi dello schermo, i 18 punti della sezione 10 | fatta: la storia di un file passa `core.quotePath` con `-c` e nessuna chiamata scrive `GIT_CONFIG_*` (B2); le CLI di hosting e AI cercate solo in `CTRLGIT_CLI_PATH` quando c'è, che `run_isolated!` punta all'area del test: era il `gh` vero la causa comune delle pulizie fallite con "Directory not empty" (le 207 `cg_e2e_*` rimaste avevano solo `.local/state/gh/device-id`) (B20); cartelle dei test del core e Cestino finto che si cancellano da soli: prima ogni suite lasciava 12 cartelle del core e 14 `ctrlgit-trash-*` (790 accumulate), ora 0 in due suite di fila (B21); `bench_config` senza fetch automatico, CI, pull request, avatar né aggiornamenti e nessuna CLI nei benchmark (B22); `assert_window_on_screen` in `exercise_window` e nel test di M28; D1–D18 e il controllo generale della sezione 10; 5 test di regressione (falliscono sul codice di prima); suite 1720 passati, 0 falliti, 18 ignorati, due volte; punti aperti nella sezione 4 |
| 12 | sezione 13 | **Verifiche su Windows**, alla fine, come nella terza review | fatta (18/11/2026, PC di sviluppo senza antivirus aziendale): W1 confermato critico e corretto (un diff tool `.cmd`/`.bat` parte da `ctrlgit.exe --launch-diff-tool`, che quota per `cmd.exe`); W2–W5, W9–W11, W13, W18 OK; W6, W7, W14, W15, W17 in parte; W12 e W16 non provati; tre test che dipendevano dalla macchina (PATH lungo, VS Code installato, carico) e una cartella lasciata in `%TEMP%` corretti; 2 test nuovi in `apps/ctrlgit/tests/`; suite Windows 1686 passati, 0 falliti, 19 ignorati; esiti nella sezione 13, punti aperti nella sezione 4 |
| 13 | tutto ciò che non è "fatto" | **Chiusura**: ogni punto non fatto, rimandato o non provato (le righe "Non provato" e "Parziale" della sezione 13, il *Find* della palette rimasto in B6, i punti aperti segnati dalle fasi) va nella sezione giusta di `docs/ROADMAP.md`, con il riferimento alla review, oppure nel piano già aperto che tocca la stessa area; la riga di `docs/reviews/README.md` dice cosa è stato spostato e la review diventa chiusa. Deciso da Matteo il 18/11/2026, dopo aver visto che cinque verifiche della terza review erano rimaste solo nella sua sezione 13 (recuperate nella roadmap lo stesso giorno) | fatta (18/11/2026): in `docs/ROADMAP.md` sezione 1 *Edit: Find* (B6), anteprima Markdown e barra di ricerca (fasi 9 e 10), prestazioni (sezione 9), `ctrlgit-no-hooks-*`, conferma di *Reset*, finestra che non ridisegna, portachiavi che non risponde, diff tool di git che è un file batch (fasi 10 e 12); sezione 2 le verifiche W6, W7, W12, W14, W15, W16, M29 e i "Non provato" della sezione 11; sezione 4 i test (limite del parser, dipendenza dalla macchina, `exercise_window`, passphrase, test instabile, avatar). Non portati: `flowd_compare_copies_the_text_git_has` (M22 coperto da un altro test) e la quota di `/tmp` di omarchy (ambiente, non codice) |

Ordine consigliato: 1, 2, 3 e 4 prima di una release (sono i punti in cui si perde lavoro o si
esegue codice); 5 e 6 subito dopo (un crash e una voce di menu che non funziona, entrambi nelle
funzioni nuove non ancora rilasciate); il resto quando serve.

## 13. Da verificare su Windows

Fase 12: Matteo passa tutto sul PC Windows alla fine delle fasi 1–11, come nella terza review.

**Come si parte.** Nel checkout `D:\Local_projects\gitardo-app`: `git fetch`, poi
`git switch review/2026-11-18` (il branch è su `origin` dopo il push; ultimo commit delle fasi:
`b06cab1`). Una sessione di Claude Code lì, con "fase 12": la skill `prossima-fase` trova questo
piano. Per ogni prova nella finestra: skill `run-app`, `CTRLGIT_CONFIG_DIR` su una cartella di
prova e un repository usa e getta, mai l'installazione vera di CtrlGit né le impostazioni di
Matteo; un'istanza si ferma solo per PID, dopo aver controllato che il percorso sia
`target\debug`.

**Come si chiude.** Ogni riga riceve il suo esito nella colonna *Esito*: OK con cosa si è visto,
non OK con cosa succede, oppure "Non provato" con il motivo. Ciò che non va si corregge nella
fase 12 (un commit, con il suo test); ciò che non si può provare va alla fase 13 (roadmap). Su
Linux la suite di `b06cab1` è 1720 passati, 0 falliti, 18 ignorati.

| # | Fase | Cosa provare | Perché solo lì | Esito |
| :--- | :--- | :--- | :--- | :--- |
| W1 | 6 | *Open in Diff Tool* con i preset VS Code, VSCodium o IntelliJ su un file chiamato `x&evil&.txt`, con `evil.bat` nella radice: non deve partire nessun secondo comando. **Critico se confermato** (dedotto, confidenza 0,5): `which` restituisce `code.cmd`, la riga passa per la bash MSYS di git, che lancia `cmd.exe` senza le regole di quoting dei file batch; il merge tool e l'editor passano da `std::process::Command`, che le applica. Dopo la fase 6 la riga ha anche `:(literal)` e `</dev/null >/dev/null 2>&1`: controllare che lo strumento si apra ancora | `difftool.rs`, quoting di `cmd.exe` | **Non OK, corretto nella fase 12 (critico confermato).** Con il preset VS Code (`code.cmd`) e un file `x&evil&.txt` (o `x&md,pwned&.txt`), *Open in Diff Tool* faceva girare `evil.bat` della radice (e `md pwned`): la bash MSYS passa `$LOCAL`/`$REMOTE` a `cmd.exe` senza virgolette (`cmdcmdline`: `… code.cmd --wait --diff C:\…\x&evil&.txt x&evil&.txt`). Ora un `.cmd`/`.bat` parte da `ctrlgit.exe --launch-diff-tool` (`difftool::run_as_tool_launcher`, `std::process::Command` che quota per `cmd.exe`); senza launcher è rifiutato. Test `apps/ctrlgit/tests/diff_tool_batch.rs`. Nella finestra vera: lo strumento riceve i due nomi interi, nessun comando parte |
| W2 | 1 | A11: un SVG con `<image href="\\host\share\a.png">` (anteprima Markdown e diff delle immagini) non deve aprire una connessione SMB | `GetFileAttributesW` su un percorso UNC | OK: il resolver di usvg restituisce `None` per ogni href che non è `data:` (nessun accesso al disco o alla rete, nemmeno UNC); `an_svg_draws_no_file_its_image_href_names` passa su Windows con un percorso `C:\` |
| W3 | 1 | M7: un link o un'immagine con `/C:/Windows/win.ini`, `C%3A/…` o `\\host\share` nell'anteprima non deve uscire dal repository | `Path::join` con un percorso di unità sostituisce la radice | OK: `a_drive_or_a_stream_is_never_a_file_of_the_repository` passa su Windows; `\\host\share` è rifiutato, `%5C%5Chost…` resta un percorso nel repository. Nomi di dispositivo: su Windows 11 solo `NUL` dentro una cartella è ancora il dispositivo (si legge vuoto), `CON`, `COM1`, `aux.png` sono file |
| W4 | 1 | C2 con il percorso assoluto del repository al posto di `/proc/self/cwd` (push remote e `diff.tool` che iniziano con `-`): rifiutati, e l'avviso di fiducia li nomina | niente `/proc` | OK: un `diff.tool` con `../../…/innocent.sh` è rifiutato da `is_tool_name` e nominato dall'avviso di fiducia; git 2.56 per Windows da riga di comando non lo esegue nemmeno ("unknown tool", ripiega su vimdiff). `option_like_names.rs` passa su Windows |
| W5 | 6 | A12: *Open in \<editor\>* su un file (prima: errore 267) e su una cartella: l'editor si apre sul file, nella sua cartella, senza una finestra nuova (`-n` tolto) | `current_dir` su un file | OK (VS Code 1.147): *Open in VS Code* su `x&md,pwned&.txt` apre il file (nessun comando dal nome), una seconda apertura riusa la stessa finestra, *Open Repository in VS Code* apre la cartella |
| W6 | 6 | M34: scrivere un comando nel campo dell'editor di *Settings → External Tools* sulla macchina con l'antivirus: la UI non si ferma (ricerca su un thread); aprire e chiudere Settings rifà le sonde | scansioni del PATH con l'antivirus | Parziale: qui (senza antivirus aziendale) scrivere nel campo del diff tool non ferma la UI e la riga "Will run …" arriva subito. Da provare sulla macchina con l'antivirus (fase 13) |
| W7 | 6 | Un diff tool di Settings `.cmd`/`.bat` con spazi nel percorso, lanciato dalla shell di git; `diff.guitool` con `--gui` (WinMerge o Beyond Compare se installati); Compare nel diff tool con il working tree e con un rename (i due nomi) | quoting di MSYS, strumenti solo Windows | OK per un `.cmd` in una cartella con spazi (`my tools\record diff.cmd`, ora tramite il launcher), Compare con il working tree (commit a sinistra, file su disco a destra) e un rename (`old name.txt | new name.txt`). Non provato: `diff.guitool` con `--gui` su WinMerge o Beyond Compare, non installati (gli argomenti sono coperti dai test unitari) |
| W8 | tutte | La skill `verify` intera sul branch: fmt, clippy, `cargo test --workspace --locked --no-fail-fast` (numeri, e ogni test fallito con il suo messaggio, senza rilanciarlo fino al verde) | la suite non è mai stata lanciata su Windows in questa review | Prima suite: 1680 passati, 4 falliti, 19 ignorati (1071 s). Falliti: `e2e_file_menus_name_the_built_in_and_the_external_editor` (la ricerca dell'editor su un thread non risponde entro `settle()` con 76 cartelle nel PATH: il test ora aspetta la risposta), `e2e_a_wide_tables_columns_stay_readable_and_scroll_into_view` (con VS Code installato il pulsante *Editor* fa andare a capo la barra a 800 px e il testo sotto la tabella esce dalla vista: il test apre l'app con un editor che non c'è, come in CI), `e2e_markdown_preview_switches_and_follows_links_at_the_same_revision` (sotto carico clic su un link non ancora disegnato: il test aspetta il link), `adversarial_markdown_is_read_in_bounded_time` ("unterminated fence" 5,4 s sotto carico, 1,4 s da solo: è syntect in debug su 488 KB, lineare; non toccato). Suite finale dopo le correzioni: **1686 passati, 0 falliti, 19 ignorati** (887 s); fmt e clippy puliti per Windows, Linux e macOS |
| W9 | 1 | Il diff tool non riceve i segreti: un diff tool `.cmd` che scrive `set > %TEMP%\env.txt`; nel file nessun `GIT_ASKPASS`/`SSH_ASKPASS` di CtrlGit né credenziali o passphrase di sessione | ambiente dei processi su Windows | OK: un `.cmd` che scrive `set` (test `apps/ctrlgit/tests/diff_tool_environment.rs` e nella finestra vera) ha `GIT_ASKPASS`, `SSH_ASKPASS`, socket e token di CtrlGit vuoti e `GIT_CONFIG_COUNT=0` (le chiavi `GIT_CONFIG_KEY_0`/`VALUE_0` restano ma git non le legge) |
| W10 | 2 | Restore sopra una cartella con file ignorati dentro (un `.env` ignorato in `config/`): la domanda conta anche quelli; *Discard All* con una cartella nuova che contiene file ignorati e il Cestino acceso: la cartella non va nel Cestino intera, i file ignorati restano; *Discard All Changes* durante un merge dice che chiude il merge | Cestino di Windows (`IFileOperation`), percorsi con `\` | OK con il Cestino di Windows: *Discard All Changes* durante il merge chiede "…and end the merge in progress?" (*Discard all and end the merge*), chiude il merge, manda nel Cestino `newdir/new.txt` e `settings/work.txt` uno per uno e lascia `newdir/debug.log` e `settings/.env` ignorati. *Restore This Version* del file `settings` sopra la cartella `settings/` chiede e manda nel Cestino sia `work.txt` sia `.env` ignorato |
| W11 | 4 | Editor con `core.autocrlf=true` (il checkout di Windows è CRLF): aprire un file CRLF, uno con BOM e uno con fine riga misti, modificare una riga, salvare: `git diff` mostra solo quella riga, fine riga e BOM restano. Poi cambiare il file da un altro programma (Notepad o VS Code): *Save* chiede *Overwrite* / *Reload from Disk* / *Keep editing*; un editor senza modifiche si rilegge al refresh | CRLF, date dei file su NTFS | OK con `core.autocrlf=true`: CRLF, BOM (`EF BB BF`) e fine riga misti restano byte per byte, `git diff` mostra solo la riga cambiata; un editor pulito si rilegge al refresh; con testo non salvato e il file cambiato da fuori *Save* apre *File Changed on Disk* (*Keep editing*, *Reload from Disk*, *Overwrite*) e *Reload from Disk* rilegge |
| W12 | 4, 8 | Con l'antivirus: refresh completo e status su un repository grande (`scripts/bench_repos.py` o un repository vero) con un file aperto nell'editor; tempi contro `a5881d7` se si riesce (`first_page_kept` della fase 8, un controllo del file su disco per refresh della fase 4) | costo di ogni apertura di file con l'antivirus | Non provato: serve la macchina con l'antivirus aziendale (questo PC non lo ha) (fase 13) |
| W13 | 5 | Sulla GPU vera (DX12 o Vulkan): un diagramma Mermaid molto largo e un SVG di 20 000 px nell'anteprima e nella diff delle immagini: niente crash, disegnati ridotti (A10 era un crash di wgpu sul lato massimo delle texture) | lato massimo della GPU vera | OK sulla GPU vera (Windows 11, monitor 3440×1440): un SVG di 20 000 × 400 px nella diff delle immagini è disegnato a 4096 × 82 px, nell'anteprima con un diagramma Mermaid di 90 nodi in fila, entrambi ridotti alla colonna; nessun crash |
| W14 | 8, 9 | Scala di Windows al 125% e al 150% (e zoom dell'app): icone di file e cartelle nitide e allineate nelle liste (ora sono glifi dell'atlante dei font); anteprima Markdown nitida dopo un passo di zoom (B23), *Copy* su una riga (B19), tabella larga che scorre di lato con il touchpad e con `Shift`+rotella (M16), frecce e Page Up/Down nell'anteprima (M17) | DPI di Windows, touchpad | Parziale: la scala di Windows (125 %, 150 %) non l'ho cambiata (impostazione di sistema): provato con lo zoom dell'app al 120 %. Icone dell'albero nitide e allineate, anteprima nitida dopo il passo di zoom, *Copy* su una riga accanto al blocco, tabella larga che scorre di lato con la rotella orizzontale (righe insieme, testo intorno fermo), Page Down, Home e frecce nell'anteprima. *Shift*+rotella: con lo Shift iniettato da computer-use non si muove nulla, non so se lo Shift arriva: da provare con un mouse vero (fase 13) |
| W15 | 10 | *Create Pull Request* alla finestra minima con la scala al 125% e al 150% e un rifiuto lungo del server: tutto nello schermo (M28); `Esc` in un dialogo sopra Settings chiude solo il dialogo (M37); la ✕ sul repository aperto chiude anche la sua scheda (B14); *Sign every commit* scrive `commit.gpgSign` subito (B15) | scala di Windows | Parziale: *Sign every commit* scrive `commit.gpgSign` nel repository al cambio, il globale non cambia (B15); la ✕ di un repository aperto nella vista *Repositories* chiude anche la sua scheda (B14). Non provato: *Create Pull Request* alla finestra minima con la scala di Windows e un rifiuto del server (serve un account e la scala di sistema); `Esc` sopra Settings (M37) coperto dal suo test e2e, che passa su Windows, ma nessun dialogo modale sicuro da aprire lì (quelli che conosco toccano il portachiavi vero) (fase 13) |
| W16 | 10 | Il portachiavi: con Gestione credenziali di Windows *Create Pull Request* e la sezione PULL REQUESTS rispondono (su Linux un Secret Service che non risponde le blocca per sempre: punto aperto della fase 10). Se si riesce, con il portachiavi lento o bloccato | Credential Manager | Non provato: richiede un account vero e scrive nella Gestione credenziali di Windows di Matteo (`CTRLGIT_CONFIG_DIR` non isola il portachiavi) (fase 13) |
| W17 | 11 | Test isolati: con `gh.exe` e `glab.exe` installati la suite non li lancia (`CTRLGIT_CLI_PATH`); dopo la suite nessuna `cg_e2e_*`, `ctrlgit-trash-*` o cartella dei test del core in `%TEMP%` (contare prima e dopo: su Windows un file aperto impedisce di cancellare); la storia di un file con un nome non ASCII (B2, `core.quotePath`) | lock dei file, `%TEMP%` | OK per le CLI: con `gh.cmd`, `glab.cmd`, `az.cmd` e `claude.cmd` finti primi nel PATH la suite non ne lancia nessuno. Storia di `città è.txt` nella finestra vera: due commit e la diff giusta. `%TEMP%`: ogni suite lasciava una `ctrlgit_tabs_stable_*` vuota (il test cancellava la cartella mentre un git dell'app era ancora lì): ora riprova fino a 10 s; restano due `ctrlgit-no-hooks-*` vuote per suite, che anche l'app lascia, una per sessione (punto aperto, fase 13) |
| W18 | — | Il clic su una repository della vista *Repositories* la apre in una nuova scheda, il clic centrale in una scheda dietro, *Open* del menu nella scheda attuale (`95032c9`) | tasto centrale del mouse | OK: clic su una repository della vista *Repositories* la apre in una scheda nuova, il clic centrale in una scheda dietro (quella attiva resta), *Open* del menu nella scheda attuale |

**Passata su Windows del 24/11/2026** (main `9208f8b`, correzioni in `e0bbb40`; Windows 11, git
2.56.0.windows.4, Defender, senza l'antivirus aziendale). Ripresi:

- **W8**: OK. Prima suite 1951 passati, 1 fallito, 24 ignorati (un test dei sottomoduli che non fissava
  `core.autocrlf` sul clone: corretto); suite finale **1956 passati, 0 falliti, 24 ignorati** (83 binari); fmt
  e clippy `-D warnings` puliti.
- **W14**: ancora parziale. Con lo zoom dell'app a 110, 120, 140 e 150% l'anteprima Markdown è nitida, con
  interlinea e spazi tra i blocchi che scalano insieme; la scala di Windows non è stata cambiata
  (impostazione di sistema) e `Shift`+rotella con un mouse vero resta da fare.
- **W17**: OK per `%TEMP%`. Dopo due suite complete nessuna cartella `cg_e2e_*`, `ctrlgit-trash-*`,
  `ctrlgit_*` né `ctrlgit-no-hooks-*`.

Non ripresi, esito invariato: W1, W2, W3, W4, W5, W9, W10, W11, W13, W18 (OK come sopra); W7 (`diff.guitool`
con `--gui` non provato: WinMerge e Beyond Compare non installati). Ancora non provati, con la voce nella
sezione 2 della roadmap: W6 e W12 (serve la macchina con l'antivirus aziendale), W15 (la scala di Windows e un
rifiuto vero del server), W16 (un account vero e la Gestione credenziali di Windows).
