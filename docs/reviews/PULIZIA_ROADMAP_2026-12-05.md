# Pulizia della roadmap, 05/12/2026

Le 104 voci aperte (`- [ ]`) di [`docs/ROADMAP.md`](../ROADMAP.md) a `bd5d44c8` controllate una per una
contro il codice di oggi e la storia di git: sezione 1 (6 di alta priorità, 23 di media, 31 di
bassa), sezione 2 (30 verifiche dal vivo), sezione 4 (14 di test e infrastruttura). La sezione 3,
*Limiti noti*, non è lavoro: qui sono segnalati solo i limiti che il codice ha nel frattempo tolto.
Le righe (R62, R290…) sono quelle della roadmap a `bd5d44c8`.

Come è stata fatta:
- **Lettura.** Sei lettori in parallelo, divisi per area, ognuno con la regola "*fatta* solo con
  commit, file:riga e test; in dubbio *ancora aperta*". Ogni prova di *fatta*, *superata* o
  *duplicata* è stata poi ricontrollata a mano nel codice e in git.
- **Riproduzioni**, sul binario di `bd5d44c8` in un target isolato:
  - un test core usa e getta, tolto subito dopo, su R290 (*Discard all* con un HEAD senza file) e
    su R546 (il discard di una cartella con un file *Assume Unchanged* in stage). Tutte e due le
    voci sono riprodotte: restano aperte. La seconda un lettore la dava per *fatta*;
  - i due test instabili R192 e R952, 25 giri ciascuno, con la macchina carica (load 4,7–5, la
    sessione della fase 1c al lavoro): 25 su 25 tutti e due.
- **Contro-revisione indipendente** (fase B). Ha ricevuto le 23 proposte di chiusura o di unione
  con le loro prove, senza le conclusioni. Ne ha tenute 14 e ne ha corrette 9 (sezione 3 di questo
  documento).

## 1. Riassunto

| Verdetto | Voci |
| :--- | ---: |
| Fatta | 4 |
| Fatta in parte | 4 |
| Superata | 1 |
| Duplicata | 1 |
| Da riformulare | 16 |
| Ancora aperta | 78 |
| **Totale** | **104** |

Più una voce già spuntata (`- [x]` *Client fsmonitor in process*, chiusa il 21/11/2026) che era
rimasta nel testo: tolta.

Tolte dalla roadmap: 6 (le 4 fatte, la superata e la duplicata). Le 98 che restano, con le
riformulate e le parti che restano di quelle fatte in parte, per taglia:

| Taglia | Voci |
| :--- | ---: |
| S (meno di mezza sessione) | 58 |
| M (una sessione) | 32 |
| L (un piano a fasi) | 8 |

Dove si fanno, in grande: 3 voci su 4 si fanno su Linux. Le verifiche dal vivo (Windows, macOS,
account veri) sono raccolte in un'unica lista nella sezione 6. Le decisioni che servono da
Matteo sono segnate *serve Matteo*.

Non sono contate a parte le unioni fra voci aperte: le voci restano, unite in una sola dove dicono
la stessa cosa (sezione 4).

La roadmap pulita ha **99 voci aperte**:
- sezione 1: 7 di alta priorità, 22 di media, 28 di bassa;
- sezione 2: 28 verifiche (17 Windows, 3 macOS, 7 account e servizi, 1 Linux);
- sezione 4: 14.

Il conto: 104, meno le 6 tolte, meno 3 unite nella finestra stretta, meno 3 passate ai limiti
noti, più 7 voci nuove. Le nuove sono:
- 4 sotto-punti estratti da voci-contenitore perché valgono più del resto: il discard di una
  cartella con un file *Assume Unchanged*, B25, `load_editor_file`, `GIT_NO_LAZY_FETCH`;
- 2 difetti trovati dalla pulizia: il 404, *Delete*/*Deinitialize*;
- 1 divisione: lingue e alto contrasto.

## 2. Le prossime 10

Fuori dal piano in corso ([`PIANO_RISTRUTTURAZIONE_RESIDUI.md`](PIANO_RISTRUTTURAZIONE_RESIDUI.md),
fase 1c al lavoro), le voci aperte che conviene fare per prime. Valore prima, poi costo. Sono
quasi tutte piccole e su Linux, così si possono fare in due o tre sessioni.

| # | Voce | Perché | Taglia | Dove |
| ---: | :--- | :--- | :---: | :--- |
| 1 | R290, ***Discard all* in un repository il cui HEAD non ha file** | Riprodotta oggi: `discard_all` fallisce con "pathspec '.' did not match", dopo aver tolto dall'indice il file in stage, e i non tracciati restano. Un discard che si ferma a metà senza dirlo. Correzione probabile: niente `checkout -- .` quando l'indice è vuoto dopo il `reset`. | S | Linux |
| 2 | R546, primo sotto-punto: **il discard di una cartella lascia in stage un file *Assume Unchanged*** | Riprodotta oggi: `discard_files(["dir"])` risponde `Ok`, ma `git diff --cached` elenca ancora il file. Il *Discard all* lo fa giusto (`577b0d76`); la cartella no, e il messaggio non lo dice. | S | Linux |
| 3 | R653, sotto-punto "*Delete* e *Deinitialize* non nominano le cartelle con un `.git` rotto" | Sospetto di lavoro perso: `work_deinit_deletes` (`ops/submodule.rs:1341`) conta `changed`, `untracked` e `kept_repositories`, non i repository rotti e bare trovati. Con *Force* se ne andrebbero senza essere nominati e senza passare dal Cestino. Prima riprodurre. Su Windows era solo "non provato": il difetto, se c'è, è di tutti i sistemi. | S | Linux |
| 4 | R676, **il rebase che mette da parte i file non tracciati, riprovato su Windows** | Il rebase che mette da parte è cambiato dopo l'ultima prova su Windows (`c388d01d` in `set_aside.rs`; `be154f88` e `a22b61c1` nel rebase e nei suoi test, 05/12). Il test del file tenuto aperto gira solo su Windows. È la funzione che protegge `build/` e `node_modules/` dalla cancellazione. | S | Windows |
| 5 | R712, **la domanda di fiducia: righe senza limite e valori con a capo** | `prompt_modal.rs:2314-2325` disegna una riga per comando, senza limite e senza virtualizzazione. `shown_trust_command` taglia a 1 000 caratteri ma non sostituisce gli a capo: un valore della config può sembrare due righe della domanda di sicurezza. | S | Linux |
| 6 | R784, **il 404 di un repository privato senza token** | Difetto probabile, trovato dalla pulizia. `list_failure` (`forge.rs:1648`) suggerisce `gh auth login` solo per 401 e 403, ma GitHub e GitLab rispondono 404 a un repository privato senza token. Nel caso più comune l'utente legge "Endpoint not found… verify the server domain". Si prova con un server finto. | S | Linux |
| 7 | R546, B25: **`Ctrl+Z`, `Ctrl+H` e `Ctrl+,` agiscono dietro un dialogo** | `app/shortcuts.rs` guarda solo `typing`, non `something_on_top` (`Ctrl+P` invece aspetta). Un Undo che riscrive la storia sotto una domanda aperta. | S | Linux |
| 8 | R473: **`GIT_NO_LAZY_FETCH` non impostato** | In un partial clone una lettura di CtrlGit può avviare un fetch dal remote promisor: rete e attesa su un'azione che dovrebbe solo leggere. Una variabile d'ambiente in `git/exec.rs`. | S | Linux |
| 9 | R302, **scansioni O(modifiche × sottomoduli) a ogni refresh** | `repo.rs` (`working_digest`, `hide_ignored_submodules`, `list_work_inside_submodules`, `submodule_digest`) scorre liste e fa `contains` lineari a ogni tick. Con 300 sottomoduli e 200 000 modifiche sono circa 60 milioni di confronti. Un `HashSet` e una misura prima e dopo. | S | Linux |
| 10 | R354 con R226, R230, R600: **finestra stretta e zoom alto** | Lo scenario di un portatile full HD al 150% con lo zoom al massimo (circa 646 × 414 punti): menu *Repository* tagliato, Settings che escono a destra, *Push* a una lettera per riga, `// WIP` tagliato. Il centro regge da `f41b1e4b`; i pannelli e le barre no. | M | Linux |

Subito dopo, perché valgono molto ma vogliono Matteo o una macchina:
- **R241**, la lettura in-process dello stato due volte più lenta di `git status` su Windows con
  Defender. È la decisione su `status_choice`, da prendere con i numeri del PC aziendale.
- **La sessione Windows** (sezione 6), che chiude R676, R190, R215 e il gruppo dell'antivirus.
- **R348**, *una sola finestra* (L).
- **R963**, il portachiavi isolato da `CTRLGIT_CONFIG_DIR` (S, Linux). Sblocca le prove di R776 e
  R779 senza toccare le credenziali vere.

## 3. Cosa ha cambiato la contro-revisione

Su 23 proposte di chiusura o di unione:
- **14 reggono**: R277, R946, R952 (prova debole da sola, rinforzata dai 25 giri di oggi), R192,
  R294, R915, R605, R597, il sotto-punto di R507 sul `git config` del bare, R961, il limite
  "Letture al clic sul thread UI", R354/R473 B11, R403/R414 contro il piano dei residui,
  R794/R812 sulle esclusioni su standard input.
- **9 corrette**:
  - **R190 torna aperta**, non duplicata. L'edit mode al 125/150% non è in R769 né nella verifica
    del 02/12. Le sette fasi del piano UI su macOS non sono in R733.
  - **R232 torna aperta intera**, non "fatta in parte". I due difetti citati erano già corretti
    prima che la voce nascesse (`f1409879` per il nome della scheda del tema, `e23b78a7` per il
    piede delle Impostazioni, lo stesso commit della voce): la voce parlava già solo del controllo
    nei test.
  - **R927 è da riformulare, non superata**. "Clippy per Linux prima di ogni release" non è scritto
    in nessuna skill. *Release without Actions* gira sul PC Windows, e la `verify` non fa mai il
    clippy di Linux da Windows.
  - **R614**: il sotto-punto dell'editor dei conflitti (0,15–0,2 ms sopra `a5881d7`, metà non
    attribuita) resta. È un punto aperto della review 2026-11-18 e va contro la regola "mai peggio"
    della skill `performance`.
  - **R230 non è duplicata di R354.** Il menu *Repository* tagliato sì, ma il "100%" dello zoom
    nella barra di stato a 606 punti c'è solo lì: il test di `3943008c` non prova 800 px al 120%.
    Resta, unita alla voce della finestra stretta.
  - **R546 e R330** (un unstage fatto da un discard che non conta come scartato): stesso
    meccanismo, ma R546 vale per ogni discard e R330 solo per i file di un repository rotto. Unite
    allargando R330.
  - **R718 e R784 non sono duplicate**: R718 parla solo di `glab` e `az` autenticati.
  - **Il gruppo antivirus** (R762, R669, R794, R812) non è un duplicato: sono misure diverse. Sono
    unite in una voce sola che le elenca tutte.
  - **R610 e R773 non sono duplicate**: R610 è un difetto di disegno, R773 la prova con un mouse
    vero.

Le due riproduzioni di oggi hanno corretto un lettore: R546, primo sotto-punto (un file *Assume
Unchanged* in stage dopo il discard della sua cartella), era data per *fatta* da `577b0d76`. Il test
di quel commit copre *Discard all*, non la cartella, e la cartella lascia il file in stage.

## 4. Voci tolte, unite o spostate

### Tolte, con la prova

| Riga | Voce | Verdetto | Prova |
| :--- | :--- | :--- | :--- |
| R192 | Test instabile `e2e_a_branch_tracking_the_main_line_is_published_under_its_own_name` | Fatta | B20 della review 2026-11-18 (il `gh` vero, già nella voce); `b3d83caa` (05/12): `repo_on_service` (`e2e_tests/pull_request_window.rs:128-133`, `:162`), che il test usa, rimanda il fetch in background e aspetta `auto_fetch_running`. Oggi 25 su 25 sotto carico, dopo il 48 su 48 del 21/11. |
| R277 | Il controllo prima del push in un clone shallow del padre | Fatta | `e2ce5a0c` (27/11, review 2026-11-26 A2), dopo la voce (26/11): un errore di `unpushed_submodules` apre la domanda o rifiuta il push (`crates/ctrlgit-ui/src/app/submodule_push.rs:257-270`), non lo lascia partire. Test `the_sentence_leaves_out_what_was_not_checked_and_says_a_check_that_failed` (stesso file, :795) e `a_submodule_that_cant_be_read_does_not_stop_the_check_of_the_others` (`ctrlgit-core/tests/submodule_push.rs`). Il ripiego con git in un clone shallow è voluto (`git/inproc_push.rs:237`, `walk_supported`) e dà la risposta di git (riprodotto con Git 2.56). Nessun test con un clone shallow vero: non serve per chiudere. |
| R946 | Test instabile `e2e_settings_say_when_the_keychain_cannot_keep_a_token` | Fatta | `a22b61c1` (05/12): la causa era il controllo di Git Credential Manager che aggiungeva una riga durante il clic, che così mancava "SSH (with keys)". Il test aspetta quel controllo e verifica il clic (`e2e_tests/remotes.rs`). Prima 66 fallimenti su 300 giri, dopo 0 su 1300. |
| R952 | Test instabile `e2e_no_hook_warning_without_a_hook_or_at_a_conflict` | Fatta | `5e2ef148` (26/11): `settle_until_still()` prima del clic su *Continue Rebase* (`e2e_tests/hooks.rs:366`). Nessun avvistamento dopo, e oggi 25 su 25 sotto carico: il criterio della voce ("da chiudere se non si rivede") è rispettato. |
| R961 | Test casuali nel container Linux | Superata | La suite Linux gira nativa su omarchy (`CLAUDE.md`, *Traps*), dove gli stessi test passano (`CODE_REVIEW_2026-11-12.md:851`: 1236 passati, 0 falliti, "erano del container"). Docker resta un ripiego con test instabili noti, come dice già `CLAUDE.md`. |
| R597 | Layout a scala 150% (W2) | Duplicata di R226 + R354 | I pannelli che si sovrapponevano sono corretti da `f41b1e4b` (05/12): `app/panel_widths.rs` stringe la barra laterale e l'inspector sotto gli 800 punti, fino a 140 e 200. Settings tagliato al 150% (485 punti) è R226. Il resto delle viste strette è R354. La scala vera di Windows al 150% è provata nella verifica del 02/12, §4.2. |
| — | `- [x]` Client fsmonitor in process | Già chiusa | Spuntata il 21/11/2026 e rimasta nel testo: il seguito è R241. |

### Parti tolte da voci che restano

- **R294**: il discard non parte più a metà. Da `97780cdc` (27/11), `refuse_a_clean_too_long`
  (`ops/working_tree_guard.rs:2711`, chiamata in `plan_discarding`, :658) rifiuta prima di ogni
  comando; test `a_clean_whose_excludes_do_not_fit_is_refused_before_anything_is_discarded`
  (`ops/tests.rs:1247`). Restano: il discard di quel percorso resta impossibile, e la misura di
  `kept_repositories` su Windows.
- **R605**: dal 26/11 (`3943008c`) il corpo di *Conflict Preview* sta in `dialog_body`
  (`prompt_modal.rs:1786`), con i pulsanti fissi in fondo. Resta la prova a 400×300.
- **R915**: `discard_protections.rs` (`ONE_AT_A_TIME`), `history_pages.rs` (`SETTINGS`),
  `working_tree_preview.rs` e `submodule_orphan_entry.rs` hanno il loro lucchetto;
  `commit_template.rs` spegne l'interruttore in un test solo. Restano `test_hooks.rs`
  (:355-377) e `test_conflict_ops.rs` (:879-895), che lo spengono senza lucchetto.
  `commit_template.rs` lo lascia spento alla fine (:72-73).
- **R769**: icone e prima schermata al 125% e al 150% sono provate il 02/12 (la voce lo diceva già).
- **R507**: tolto il sotto-punto "`git config` legge ancora un repository bare nella cartella
  stessa". È voluto (`CODE_REVIEW_2026-12-01b.md:344`, "voluto") e scritto nella guida
  (`USER_GUIDE.md:644-647`).
- **R403**: la parte "lo stash dell'utente con i non tracciati e pull/rebase con autostash che
  chiedono" è la fase 4 di `PIANO_RISTRUTTURAZIONE_RESIDUI.md`.
- **R414**: le classi 5, 6 e 8 sono la fase 5 dello stesso piano; restano qui 3, 4, 9.
- **R614**: tolti l'`interact` in Compare ("da guardare solo se Compare cresce") e il frame vuoto
  +3–4 µs (M29, "non fatto"), spostati nei limiti noti.
- **R215**: il bottone della toolbar che non segue `pushRemote` né un refspec ("per scelta e senza
  rischio", review 2026-11-25 §4) passa nei limiti noti; resta la prova su Windows.

### Unite

- **Finestra stretta e zoom alto**: R354 + R226 + R230 + R600 + B11 di R473. Lo stesso scenario e
  lo stesso `layout_problems()`.
- **Un unstage fatto da un discard non conta come scartato**: R330 allargata con il secondo
  sotto-punto di R546.
- **Percorsi equivalenti dello stesso repository**: R602 (`/` e `\` mescolati) + il sotto-punto
  Windows di R653 (`C:\…` e `\\localhost\C$\…`, unità mappate, nomi 8.3).
- **Antivirus aziendale**: R762 + il sotto-punto antivirus di R653 + *Undo Stash Apply* di R794 +
  il costo di *Discard all* di R812. Una sola sessione sulla macchina aziendale, con l'elenco
  intero delle misure.
- **Account per servizio**: R715, R717, R718, R719, R722, raccolte sotto un titolo (stesso
  account, stessa sessione), senza togliere nulla.
- ***Stage all* con 600 sottomoduli** (R794) = **esclusioni su standard input** (R812): una prova.

### Spostate

- Alla sezione 2, perché sono verifiche su Windows e macOS: R190 (da *Alta priorità*), R215 (da
  *Media*).
- Dalla sezione 2 alla sezione 1, perché sono difetti o scelte di codice e non verifiche:
  - R703, Cestino su Windows: restore, *Undo Stash Apply* e sottomoduli che lo dicono solo alla
    conferma; `RecycleBinSize`;
  - R712, la domanda di fiducia;
  - la parte di codice di R784 (il 404);
  - il sotto-punto *Delete*/*Deinitialize* di R653 (sospetto);
  - la parte Windows di R653 (percorsi equivalenti).

  Il *Delegate* e `NSServices` di R736 restano nella voce macOS della sezione 2, detti come codice da
  scrivere su un Mac: senza un Mac non si possono né scrivere né provare.
- Dalla sezione 2 alla sezione 4, perché sono test da scrivere su Linux: R787 (storia a pagine),
  R792 (bomba di decodifica, menu dei file su un submodule).
- Dalla sezione 1 alla sezione 4: R232, controllo delle icone nei test.
- Dalla sezione 1 ai limiti noti, perché la voce stessa dice che è una scelta già presa o un caso
  non realistico: R579 (menu di un annidato non fidato), R585 (cache di `read_submodules`), R622
  (`MoveWindow` alto 1,6 milioni di px). Ci va anche la decisione del force push sul merge annullato
  con un reset (dal paragrafo che introduceva R215).
- Cambi di priorità nella sezione 1:
  - in *Alta*: R290 e il discard della cartella (riprodotti), il sospetto su *Delete*/*Deinitialize*,
    R712 (dalla sezione 2), il 404, R241 (da *Media*);
  - in *Media*: B25, `load_editor_file`, `GIT_NO_LAZY_FETCH` (estratti dalle voci-contenitore), la
    finestra stretta con R354 (da *Bassa*), R703 (dalla sezione 2), i percorsi equivalenti con R602
    (da *Bassa*);
  - in *Bassa*: R197, R200, R202 (da *Alta*: valore basso per il loro stesso testo, "solo se servono
    davvero").
- I paragrafi che introducevano le voci del piano Bitbucket e del piano UI sono diventati una riga
  sola in testa alla roadmap, con i link ai due piani.

## 5. Tabella completa

Verdetti: **F** fatta, **P** fatta in parte, **S** superata, **D** duplicata, **R** da
riformulare, **A** ancora aperta. "Dove": L Linux, W Windows, M macOS, *Matteo* (decisione, account,
macchina). Per le voci-contenitore il verdetto è quello della voce. I sotto-punti già fatti o tolti
sono detti nella colonna della prova.

### Sezione 1, Alta priorità

| Riga | Voce | V | Prova o motivo | Taglia | Dove | Valore |
| :--- | :--- | :-: | :--- | :-: | :--- | :--- |
| R62 | Ristrutturazione: le protezioni in un punto solo | A | Non giudicata: segnato solo lo stato. Piano dei residui: fasi 1a (`c8131794`) e 1b (`e2aef664`) fatte il 05/12, 1c in corso. | L | L | Alto: è la classe di difetti che le review continuano a trovare. |
| R190 | Prova dal vivo su Windows e macOS delle sette fasi del piano UI | A | Il codice c'è tutto (edit mode, icone, `tool_probe.rs`, `markdown/`). Fatte su Windows le icone e la prima schermata (verifica 02/12, §4.2). Restano l'edit mode al 125/150%, External Tools con l'antivirus, i diff tool esterni; macOS tutto. → sezione 2. | S | W, M | Medio: funzioni rilasciate mai viste lì. |
| R192 | Test instabile `e2e_a_branch_tracking_…` | F | Sezione 4. | — | — | — |
| R197 | Anteprima Markdown: file di MB, `Ctrl+A`, Compare, immagini remote | A | Colorazione ancora nel parse (`markdown/parse.rs:851`), nessun select-all, niente in `compare_view.rs`, immagini remote "not loaded" (`markdown/images.rs:117`). | M | L | Basso: "solo se servono davvero"; le immagini remote vogliono una scelta (privacy). |
| R200 | Mermaid: tipi oltre i 10, peso di merman | R | `Cargo.toml:57`, 10 feature `diagram-*`. Descrive un limite. → "Provare mindmap, C4 e sankey in merman, misurare il binario release, decidere." | S | L | Basso. |
| R202 | Icone dei file: Compare 4,2–4,6 → 4,7 ms | R | Il confronto con `152ea0f` non ha più senso. → "Rimisurare `bench_compare_navigation` con `materialFileIcons` acceso e spento, stesso binario; chiudere se è rumore." | S | L | Basso. |

### Sezione 1, Media priorità

| Riga | Voce | V | Prova o motivo | Taglia | Dove | Valore |
| :--- | :--- | :-: | :--- | :-: | :--- | :--- |
| R215 | Force push, seconda fase su Windows; `pushRemote` | A | Nessuna prova su Windows nei documenti. `f41b1e4b` ha toccato *Force Push* per un ramo con il nome di un tag: un caso in più da provare. La parte `pushRemote` è una scelta → limiti noti. → sezione 2. | S | W | Medio: azione distruttiva. |
| R226 | Finestra minima con lo zoom sopra il 100% (Settings) | A | La colonna delle categorie passa da `panel_widths::left_width` (`app.rs:5343-5361`) ma a 606/485 punti non si stringe (centro > 220). Il test `e2e_every_settings_page_fits_the_narrowest_window` prova solo 800/`UI_ZOOM_BASE`. → unita alla finestra stretta. | M | L | Medio: portatili al 150% con zoom alto. |
| R230 | Barra del titolo e barra di stato strette | A | Menu *Repository*: lo stesso di R354. "100%" a 606 punti: `3943008c` (B17) allarga lo spazio (`status_bar.rs:8-19`), ma `fd_status_bar_zoom_percent_fits_its_slot_at_every_font_size` non prova 800 px al 120%: non verificato. → unita. | S | L | Basso-medio. |
| R232 | Sovrapposizioni con le icone | A | `IconHit` ha solo il centro (`e2e_tests/mod.rs:185`); `layout_problems` confronta solo testo. I due difetti citati erano già corretti quando la voce è nata. → sezione 4. | S | L | Basso: infrastruttura di test. |
| R241 | Lettura in-process dello stato due volte più lenta di `git status` su Windows | A | `repo.rs:1853-1895`: i due lettori si cronometrano solo con `index.sparse`; nessun commit su `status_choice` dopo il 21/11. → *Alta priorità*. | M | W, *Matteo* | Alto: 188 contro 94 ms e 695 contro 313 ms a ogni refresh sui repository grandi con Defender. |
| R250 | Storia molto lunga | A | Nessun walker gix in ordine topologico; `--skip=N` ancora in `repo.rs:1361`. Il sotto-punto "chi lancia i `%G?`" ha una risposta nel codice (`graph/canvas.rs:4160`, `app/messages.rs:681-705`, un processo per schermata con un commit firmato): riscritto come scelta. | M | L | Medio: il caso principale è già passato da 261 a 54 s. |
| R257 | Azure DevOps: PR da fork; template per rami con `/` | A | `forge/create_pr.rs:714-718` rimanda ancora a *Open on Web*; `forge/proposal.rs:497-505` confronta solo lo stem del file. | M | L, *Matteo* (account) | Basso. |
| R259 | Fork della testa su un altro host; remoto di destinazione | A | `head_repo_for` (`modals/create_pull_request.rs:260-271`) confronta solo il path. La scelta del remoto c'è già nella lista delle basi (`app/create_pull_request.rs:95-140`): seconda parte riscritta come domanda. | S | L | Basso. |
| R261 | Scope di un token GitHub classico prima dell'invio | A | `curl_request` (`forge.rs:1301`) non restituisce gli header; nessun `X-OAuth-Scopes`. | S | L | Basso: oggi il 403 lo spiega dopo. |
| R263 | Bitbucket Data Center via SSH senza account | R | `forge.rs:664-675`: dall'URL SSH l'indirizzo web non si sa. → "Senza account, chiedere nell'app l'indirizzo web del server." | S | L | Basso. |
| R265 | Aprire la build esterna (Jenkins, Bamboo) dal segno della CI | A | `ci_status.rs:155-183` tiene solo le pagine del forge. Serve la scelta. | S | *Matteo* | Basso-medio. |
| R271 | Il controllo dei sottomoduli prima del push legge `.gitmodules` dalla working tree | A | `unpushed_at` (`ops/submodule_push.rs:137`) usa `parse::declared_submodules`, che legge la working tree e l'indice, non il commit spinto. | M | L | Medio-basso: raro, ma il controllo passa senza dire niente. |
| R277 | Controllo prima del push in un clone shallow | F | Sezione 4. | — | — | — |
| R283 | Restati dalle correzioni del 02/12 (askpass, barra di stato, `marked_paths`) | A | `askpass.rs:657-663` (canale senza `wipe`), `app.rs:5088-5091` (l'ultimo messaggio vince), `ops/restore.rs:113` → `ls-files -v` di tutto l'indice. | S | L | Basso. |
| R290 | *Discard all* con un HEAD senza file | A | **Riprodotta oggi** con un test core: `Err("pathspec '.' did not match…")`, dopo il file in stage è `??`, i non tracciati restano. `run_guarded` (`working_tree_guard.rs:3462-3510`) non ha il caso dell'indice vuoto. → *Alta priorità*. | S | L | Medio: discard a metà. |
| R294 | Centinaia di repository rotti sotto un percorso | P | Il discard non parte più a metà (`97780cdc`, `refuse_a_clean_too_long`). Restano il discard impossibile (rifiutato) e la misura di `kept_repositories` su Windows. | M | L, W | Basso. |
| R302 | Scansioni O(modifiche × sottomoduli) a ogni refresh | A | `repo.rs:325`, `:386`, `:400`, `:463`: liste e `contains` lineari, nessun `HashSet`; non misurata. | S | L | Medio: monorepo con centinaia di sottomoduli, a ogni tick. |
| R309 | Repository embedded: quel che resta | A | `note_besides`/`kept_rows` non mostrano `KeptWhy::Submodule`; `hidden_submodules` (`repo.rs:370`) solo per i dichiarati; `HalfDone::written` invariato. | M | L | Basso: nulla si perde. |
| R324 | Il rifiuto di un hook da `hook.<nome>.command` non riconosciuto | A | `active_hooks` (`hooks.rs:561`, `:571`) legge solo la cartella; nessun commit dal 26/11. | M | L (Git ≥ 2.54) | Medio-basso. |
| R330 | *Discard all changes* e i file in stage di un repository rotto | A | `anything_else` nasce solo dalla lista di `reset`, dai gitlink e dai `clean` (`working_tree_guard.rs:3462-3510`). → allargata con R546 (ogni unstage di un discard). | S | L | Basso. |
| R337 | *Open in <tool>* per un link in conflitto | A | `FileChange` (`types.rs:400`) non ha i modi delle righe `u`. | M | L | Basso. |
| R343 | Marcatori di conflitto non visti (UTF-16, autocrlf) | A | `working_file_markers` (`mergetool.rs:409`) guarda ancora il file su disco. | S | L | Basso. |
| R348 | Una sola finestra | A | Nessun canale fra istanze; l'unico socket è quello di askpass. | L | L, W, M, *Matteo* (comportamento) | Medio-alto: *Open in CtrlGit* è un gesto frequente, e due istanze scrivono le stesse impostazioni. |

### Sezione 1, Bassa priorità

| Riga | Voce | V | Prova o motivo | Taglia | Dove | Valore |
| :--- | :--- | :-: | :--- | :-: | :--- | :--- |
| R354 | Le viste principali in una finestra stretta | A | Scritta con `f41b1e4b`; nessun commit dopo su quelle viste. `e2e_layout_survives_very_long_names` prova 646 e 470 solo per l'editor del rebase. → unita con R226, R230, R600, B11. | M | L | Medio. |
| R377 | Nomi ambigui rimasti fuori | A | `take_file_pick_items` (`app/restore_file.rs:226`) usa nomi brevi; `range_diff_base` (`app/range_diff.rs:20-53`) pure. | S | L | Basso. |
| R385 | Rami tenuti da `--update-refs` in un altro worktree | A | `held_branch_in` (`git/gitdir.rs:338-370`) non legge `rebase-merge/update-refs`; `repo.rs:1789` salta i *prunable*; `Worktree::held_branch` è un `Option` (`types.rs:215`). | M | L | Basso-medio. |
| R398 | Ramo `LOCAL` o con il nome di un remoto come bersaglio del drop | A | `branch_menu.rs:994`, `:1006`. | S | L | Basso. |
| R403 | Fiducia oltre il controllo all'apertura | A | Nessun annullamento per processo; `--end-of-options` solo in `ops/remote.rs:1057`. La parte stash/autostash è la fase 4 del piano dei residui: tolta da qui. | L | L | Basso: nessun concorrente lo fa. |
| R414 | Classi del generatore non prese dalla fase 4 | A | Tutte in `KNOWN` (`discard_invariants_generated.rs:154-275`). 5, 6, 8 → fase 5 del piano dei residui (tolte da qui); 3 e 9 → domande 7 e 8 a Matteo; 4 in nessun piano. | M | L, *Matteo* (3, 9) | Basso. |
| R440 | Punti aperti della review 2026-12-01 | A | Riconfermati dalla review 01b; nessun commit dopo li tocca. Il primo sotto-punto (fiducia, "da vedere nell'uso") è riscritto come osservazione. | M | L | Basso. |
| R473 | Punti aperti della review 2026-12-01b | A | B8–B11, `trust_key` per cartella comune, nessun `GIT_NO_LAZY_FETCH`, `Esc` = *Don't Open*, le regole da scrivere (in parte già nella skill: `SKILL.md:109-112`, `:137`). B11 va nella finestra stretta; `GIT_NO_LAZY_FETCH` diventa una voce sua (*Media*). | M | L, *Matteo* (fiducia, `Esc`) | Basso; `GIT_NO_LAZY_FETCH` medio. |
| R507 | Visti nella finestra vera il 01/12 | A | Tutti aperti tranne il `git config` sul bare (voluto: tolto). `ctrlgit repo/.git/worktrees/wt` riprodotto con git 2.56 (`rev-parse` fallisce lì, `discover.rs:138-160` ripiega). | M | L | Basso; il sì su un `.git` rotto medio. |
| R546 | Punti aperti delle correzioni della review 2026-11-26 | A | **Primo sotto-punto riprodotto oggi** (la cartella lascia il file in stage) → *Alta priorità*. B25 (`app/shortcuts.rs:251-408`) e `load_editor_file` (`app/diffs.rs:726`, `u64::MAX`) → voci loro (*Media*). Il secondo sotto-punto → R330. Il sottomodulo illeggibile che chiede la fiducia (`trust.rs:357`, "not read is not safe") e la storia assorbita che va con il clone (`ops/submodule.rs:2571-2577`, come git) sono scelte: *serve Matteo*. | M | L | Medio (B25, file enorme); il resto basso. |
| R569 | Il difftool con molti file su Windows | A | `diff_tool_arguments` (`difftool.rs:415-485`) senza lotti; `git difftool` non ha `--pathspec-from-file`. | S | W | Basso. |
| R571 | Il rifiuto di un percorso con `:` | A | `contained.rs:37` dice sempre "(a symbolic link)"; vale anche per `..` e `RootDir`. | S | L, W | Basso. |
| R574 | Push HTTP con la connessione caduta | A | Nessun filtro di "Everything up-to-date" dopo un errore. | S | L | Basso. |
| R579 | Menu di un annidato non fidato | R | Scelta già presa nel testo (`nested_blocked`, `inspector/mod.rs:3450-3458`); il clic rifiuta con il motivo. → limite noto. | S | — | Basso. |
| R585 | `read_submodules` senza cache per data e dimensione | R | Il testo stesso: "punto opzionale, nessun percorso per frame". → limite noto. | S | — | Basso. |
| R590 | Menu dei rami troncati | R | `popup::within_window` tronca tutto il menu (`popup.rs:79`), note comprese. → "Le note dei menu dei rami vanno a capo, solo le voci si troncano." | S | L | Basso. |
| R594 | Corsivo nell'anteprima Markdown | A | `markdown/render.rs:504-515` usa l'inclinazione sintetica; nessun font corsivo. | M | L, W | Basso. |
| R597 | Layout a scala 150% | D | Sezione 4. | — | — | — |
| R600 | `// WIP` tagliato nel grafo | A | `graph/canvas.rs:3153` disegna "// WIP" senza `paint_elided`. → unita alla finestra stretta. | S | L | Basso. |
| R602 | Percorsi con `/` e `\` mescolati | A | `normalize_repo_paths` (`config.rs:1306-1322`) toglie solo `\\?\`; confronti di stringhe. → unita ai percorsi equivalenti. | S | W | Basso. |
| R605 | *Conflict Preview* sotto la dimensione minima | P | `3943008c`: `dialog_body` (`prompt_modal.rs:1786`). Resta la prova a 400×300. | S | W | Basso. |
| R607 | Rami impilati detti prima del rebase | A | `stacked_note` (`branch_tools.rs:383`) solo dopo. | M | L | Basso. |
| R610 | Anteprima Markdown, tabella larga | A | Barra sull'ultima riga (`markdown/render.rs:1397-1408`); niente `Space`/`←`/`→`. | S | L | Basso. |
| R614 | Prestazioni (review 2026-11-18, §9, M29) | R | Restano la riga di tabella larga (`render.rs:1418-1422`) e l'editor dei conflitti sopra `a5881d7`. `interact` in Compare e M29 → limiti noti. | S | L | Basso. |
| R622 | `MoveWindow` alto 1,6 milioni di px | R | Non riprodotto con dimensioni realistiche, nessun panic. → limite noto. | S | — | Basso. |
| R626 | Scorciatoie personalizzabili | A | `settings/shortcuts.rs` è un promemoria; tasti scritti a mano in `app/shortcuts.rs`. | L | L, M | Medio. |
| R627 | Dividere un commit | A | Niente nel codice. | L | L | Medio. |
| R629 | Controllo ortografico | A | Nessuna dipendenza. | M | L, W, M | Basso. |
| R630 | Altre lingue; tema ad alto contrasto | A | Nessun i18n; nessun preset ad alto contrasto in `theme.rs`. Divisa in due voci. | L (lingue), S (contrasto) | L | Medio. |
| R631 | Pageant; OAuth con device flow | A | `settings/ssh.rs:614` "not supported yet"; nessun device flow. Rimandate per scelta. | L | W, *Matteo* | Medio. |
| R633 | AI da ripensare per ultima | A | Interruttori e avviso fatti (`ai.rs:231-241`); la revisione no. Decisione di Matteo. | L | *Matteo* | Medio. |

### Sezione 2, Verifiche dal vivo

Per ciascuna: il codice di cui parla c'è ancora (verifica necessaria) o è cambiato dopo (da
riprovare sul codice nuovo).

| Riga | Voce | V | Prova o motivo | Taglia | Dove | Valore |
| :--- | :--- | :-: | :--- | :-: | :--- | :--- |
| R653 | Windows e macOS: ristrutturazione e review 2026-12-01/01b | A | Windows fatto il 02/12; i sotto-punti restano. *Percorsi equivalenti* (`large_repo.rs:29`, `repo_tabs.rs:110`, confronto di testo) è un difetto → sezione 1, con R602. Il kill dopo 10 s si prova con un `include.path` su una UNC che non risponde (la named pipe non blocca). *Delete*/*Deinitialize* con un `.git` rotto: sospetto difetto di tutti i sistemi → sezione 1. Antivirus → voce unica. macOS tutto. | M | W, M | Medio. |
| R676 | Rebase con i file messi da parte: Windows e macOS | A | **Da riprovare**: cambiato dopo la prova (`c388d01d` in `set_aside.rs`; `be154f88`, `a22b61c1` nel rebase). NFC/NFD non gestiti (nessuna normalizzazione). | S | W, M | Alto: protegge `build/`, `node_modules/`. |
| R703 | Windows: *Discard* con il Cestino, ciò che resta | R | Non è una verifica: `guarded_action` (`prompt_modal.rs:249`) legge in anticipo solo i tre discard; nessun `RecycleBinSize` in `trash.rs`. → sezione 1. | M | W | Medio-alto: il Cestino è il default su Windows. |
| R712 | Trust, la domanda | R | Difetto: `prompt_modal.rs:2314-2325`, `shown_trust_command` (:1467). → sezione 1, *Alta*. | S | L | Medio. |
| R715 | Test Connection con un token valido | A | Codice uguale (`forge.rs:1842-1870`; forge fermo dal 26/11). | S | *Matteo* (account) | Medio. |
| R717 | PR e MR di progetti privati su GitLab e Azure | A | Codice uguale. | S | *Matteo* | Medio. |
| R718 | CLI `glab` e `az` autenticate | A | Codice uguale. | S | *Matteo* | Medio-basso. |
| R719 | Servizi mai provati con un account reale | A | Codice uguale; serve un'istanza per Bitbucket DC, Azure DevOps Server, GHE, GitLab self-managed. | M | *Matteo* | Medio. |
| R722 | PR e CI di Bitbucket, creazione delle PR | A | Codice uguale (`forge/create_pr.rs`, `hosting/bitbucket.rs`). I testi d'errore si controllano sulla documentazione, senza account. | M | *Matteo* | Medio. |
| R731 | GitHub con organizzazioni | A | `hosting/github.rs:4-5`: i repository si vedono senza `read:org`; la lista delle organizzazioni può mancare quelle private. | S | *Matteo* | Basso. |
| R733 | macOS dal Dock | A | Codice uguale (`launch_env.rs`). Prima serve una build macOS (R930). | S | M | Alto per chi usa hook Node su macOS. |
| R736 | macOS, cartelle sul Dock e *Apri con* | A | `scripts/package.sh:79-86`; winit 0.30.13 senza `openURLs`: il delegate e `NSServices` sono codice da scrivere su un Mac (restano nella voce). | S + M | M | Medio-basso. |
| R744 | Linux, *Apri con → CtrlGit* | A | `packaging/linux/ctrlgit.desktop:11`. Su omarchy da shell (`xdg-mime`, `gio mime`); GNOME in una VM. | S | L | Medio. |
| R747 | Windows 10, ssh 8.1 | A | Codice uguale (`askpass.rs:939-946`). Windows 10 fuori supporto da ottobre 2026. | S | W (VM) | Basso. |
| R751 | Windows, trascinare una cartella con un dialogo aperto | A | Codice uguale (`repo_tabs.rs:551-553`); lo script non ha un passo `drag`. | S | W, *Matteo* | Basso. |
| R754 | Windows, aggiornamento dell'installer | A | `packaging/windows/ctrlgit.iss:81-82`; scriptabile via SSH sulla macchina di prova. | S | W | Medio. |
| R757 | Windows, *Stop for This Repository* | A | Codice uguale; scrive attività pianificate: con l'OK di Matteo. | S | W | Basso. |
| R760 | macOS, *Discard* nel Cestino | A | Codice uguale (`trash.rs:127-136`). | S | M | Medio. |
| R762 | Windows con l'antivirus aziendale | A | Codice uguale. Unita con il sotto-punto antivirus di R653, *Undo Stash Apply* di R794, il costo di R812: una voce, l'elenco intero. | M | W, *Matteo* | Alto: è la macchina per cui il progetto è fatto. |
| R769 | Windows, scala 125% e 150% | P | Icone e prima schermata fatte (§4.2). Restano l'anteprima dopo un passo di zoom e *Create Pull Request* alla finestra minima con un rifiuto lungo. | S | W, *Matteo* | Basso. |
| R773 | Windows, `Shift` + rotella | A | Lo script ha solo `wheel N`: un passo `shiftwheel` la chiude. | S | W | Basso. |
| R776 | Windows, `Esc` in un dialogo sopra *Settings* | A | L'ostacolo citato non c'è: *Create Branch* dalla palette sopra Settings non tocca il portachiavi (come `adv_esc_in_a_dialog_over_settings_leaves_settings_open`). Dialoghi spostati in `open_dialog.rs` (`c8131794`): da provare su HEAD. | S | W | Basso. |
| R779 | Windows, Gestione credenziali | A | Aspetta R963 (portachiavi non isolato). | S | W | Medio. |
| R782 | Windows, `diff.guitool` con `--gui` | A | WinMerge da winget sulla macchina di prova. | S | W | Basso. |
| R784 | `gh` installato e non autenticato | A | Verifica aperta, più un difetto probabile: il 404 → sezione 1, *Alta*. | S | L (difetto), *Matteo* (CLI vere) | Medio. |
| R787 | Storia a pagine, casi non provati | R | Test da scrivere su Linux, non verifiche dal vivo. → sezione 4. | M | L | Medio. |
| R792 | Altri casi non provati | R | Test da scrivere (bomba di decodifica in un container con limite di memoria; menu dei file su un submodule). → sezione 4. | S | L | Basso. |
| R794 | Windows, passata della review 2026-11-25 | A | Il pannello e il menu dei sottomoduli sono molto cambiati dopo (`953e8bc4`, `0607c3f0`, `856a6ee4`, `8efba700`, `c8131794`): da riprovare su HEAD. *Stage all* = esclusioni di R812. *Undo Stash Apply* → antivirus. | M | W | Medio. |
| R805 | Casi non provati della review 2026-11-25 | A | Le animazioni d'avvio ora sono cinque (`splash/variants.rs:11-17`), da vedere su Linux; l'SVG enorme su una GPU vera con la macchina di prova. | S | L, W | Basso. |
| R812 | Windows e macOS, le correzioni della review 2026-11-26 | A | Costo di *Discard all* misurato due volte (27/11, 02/12): ridurlo è lavoro di prestazioni. Il resto invariato. | M | W, M | Medio. |

### Sezione 4, Test e infrastruttura

| Riga | Voce | V | Prova o motivo | Taglia | Dove | Valore |
| :--- | :--- | :-: | :--- | :-: | :--- | :--- |
| R915 | Il flag globale `inproc` spento dai test | P | Vedi sezione 4. Restano `test_hooks.rs` e `test_conflict_ops.rs`; un helper unico con lucchetto e rimessa a `true`. | S | L | Basso. |
| R920 | L'hook `rustfmt.sh` e le righe CRLF | A | Un solo commit (`64965faa`); sceglie lo stile dal file scritto. | S | W | Basso. |
| R924 | Due modi di spezzare la riga di comando | A | `ops/index.rs:12-31` (+16) e `git/exec.rs:809-813` (+3), stesso budget. | S | L | Basso. |
| R927 | GitHub Actions ferme | R | La condizione è in `CLAUDE.md` e nella skill `release`; il clippy per Linux prima di una release fatta da Windows non è scritto da nessuna parte. → "Scrivere quel passo nella skill `release`." | S | W | Basso. |
| R930 | Installer macOS | R | Gli installer sono una conseguenza di Actions (nota). Il binario `ctrlgit` fuori da clippy per macOS è lavoro: `mimalloc` solo fuori da macOS, o un compilatore C nel toolchain incrociato. | S | L | Basso; prerequisito della passata macOS. |
| R932 | Firma del codice | A | Nessun `signtool` né notarizzazione; solo la firma ad-hoc (`scripts/package.sh:93`). | M | *Matteo* (certificati) | Medio. |
| R934 | `chrono` → `jiff` | A | Eccezione in `deny.toml:21-25`; `jiff` 0.2.41 è già nell'albero. 37 riferimenti in 14 file. | S | L | Basso-medio. |
| R937 | Test instabile `inproc_setting` | R | Nessun avvistamento dopo il 21/11, causa non trovata. → "Da chiudere se non si rivede entro le prossime tre suite complete." | S | L, W | Basso. |
| R946 | Test instabile del portachiavi | F | Sezione 4. | — | — | — |
| R952 | Test instabile degli hook | F | Sezione 4. | — | — | — |
| R961 | Test casuali nel container Linux | S | Sezione 4. | — | — | — |
| R963 | Portachiavi nelle prove dell'app | A | Il servizio è sempre `"CtrlGit"` (`credential_cache.rs:103`); `use_keychain_service_for_tests` non è mai chiamata dall'app. Vale su ogni sistema. | S | L | Medio: sblocca R776, R779. |
| R965 | `exercise_window` alla finestra minima | A | `Driver::window` usa ancora `rect.contains(w.center)` (`e2e_tests/mod.rs:1016`). | M | L | Basso-medio. |
| R970 | Copertura | R | Nessuno strumento né obiettivo. → "Misurare con `cargo llvm-cov` (comando in `DEVELOPMENT.md`) e portare `forge.rs` sopra una soglia con test contro un server finto." | M | L | Basso. |

## 6. Lista unica per la sessione Windows

Da HEAD, con `CTRLGIT_CONFIG_DIR` in una cartella di prova. Prima cosa: aggiungere a
`scripts/windows-real-window.ps1` i passi `drag`, `shiftwheel` e `xbutton` (S).

**A. Suite, macchina di prova via SSH**
1. `rebase_untracked_in_the_way` e i test UI del rebase su HEAD, con il test del file tenuto aperto
   (solo Windows) (R676).
2. La `verify` completa: dentro ci sono anche il generatore a 10 casi e i test del Cestino (R653).

**B. Prove scriptate, senza finestra**
3. Il timeout della fiducia con `include.path` su una UNC che non risponde: kill del lanciatore e del
   figlio (R653).
4. 600 sottomoduli con percorsi lunghi: *Stage all*, *Discard all*, il push (R794, R812).
5. L'installer: installazione silenziosa, aggiornamento con `/MERGETASKS="!explorermenu"`,
   `reg query` (R754).
6. *Stop for This Repository* e `schtasks /query`, con l'OK di Matteo (R757).
7. WinMerge da winget, `diff.guitool` con `--gui` (R782).

**C. Finestra vera con lo script, macchina di prova**
8. Il rebase rifiutato per un file tenuto aperto (`-HoldOpen`) e la nota di *Remove Worktree* (R676).
9. `Esc` in *Create Branch* aperto dalla palette sopra *Settings* (R776).
10. *Combine* del merge tool, 1920 px, restore di più file a Cestino acceso e spento, *Cancel*
    durante un job dei sottomoduli, il conteggio "repositories that stay" (R653).
11. Il pannello e il menu dei sottomoduli e dei repository annidati (R794).
12. `shiftwheel` su una tabella larga dell'anteprima (R773); `xbutton` per il passo indietro (R794 W7).
13. Build release e l'SVG che dichiara un'altezza enorme (R805).
14. Force Push ↑N, *Integrate and Replace* con e senza conflitto, amend con *Commit and Push*, anche
    su un ramo con il nome di un tag (R215).
15. *Conflict Preview* a 400×300 con `MoveWindow` (R605).

**D. Bench con Defender acceso** (il PC della verifica del 02/12)
16. Il rebase con 20 000 file messi da parte (R676).
17. `bench_discard` e la domanda dei discard; un benchmark nuovo della sonda del `.git` (da scrivere
    prima, S su Linux) (R653, R812).

**E. A mano, Matteo, desktop vero**
18. Scala 125% e 150%: l'edit mode (Ctrl+F, scroll, matita nel diff), l'anteprima dopo un passo di
    zoom (R190, R769).
19. Trascinare una cartella da Explorer con un dialogo aperto (R751).
20. Il tasto indietro di un mouse vero, se il passo 12 lascia dubbi (R794 W7).

**F. Antivirus aziendale, macchina di Matteo** (stessi bench del passo 17)
21. La sonda del `.git`, la camminata all'avvio, la domanda dei discard (R653).
22. Il campo dell'editor in *Settings → External Tools*, la riapertura di *Settings*, *Open in Diff
    Tool* e il merge tool esterno; refresh e status di un repository grande con un file aperto
    nell'editor, contro `a5881d7` (R762, R190).
23. *Undo Stash Apply* (R794), *Discard all* (R812) e la tabella di `REVISIONE_VISTA_GIT_2026-11-20.md`
    §6.3, status in processo contro `git status`, per decidere R241.

**G. Separati, opzionali**
24. Gestione credenziali lenta o bloccata, con un utente Windows di prova, dopo R963 (R779).
25. Una VM Windows 10 per ssh 8.1 (R747).

### macOS (serve un Mac; prima R930)
1. La suite completa (non gira da nessuna parte da quando Actions è ferma): il generatore a 50 casi,
   `core.ignoreCase`, `rebase_untracked_in_the_way` con il `TMPDIR` dietro un symlink (R653, R676).
2. NFC/NFD con `core.precomposeUnicode`: i file messi da parte dal rebase, i nomi dei link senza
   maiuscole (R676, R812).
3. `.app` dal Dock: git-lfs e `node` di Homebrew negli hook, `echo $LANG`, selettore di cartelle,
   portachiavi, scorciatoie con `Cmd`, ordine di `Tab` nelle intestazioni (R733, R653).
4. Le sette fasi del piano UI: edit mode, icone, strumenti esterni, anteprima Markdown e Mermaid
   (R190).
5. *Discard* nel Cestino con migliaia di file, senza dialogo *Automazione* (R760).
6. La cartella sull'icona del Dock e *Apri con* (R736).

### Account e servizi veri (Matteo o account di prova)
1. GitHub: Test Connection; le organizzazioni senza `read:org` (R715, R731); `gh` non autenticato
   con un repository privato (R784).
2. GitLab, progetto privato: Test Connection, elenco, filtri, checkout `mr-N`; poi con `glab`
   autenticato e non (R715, R717, R718, R784).
3. Azure DevOps Services: Test Connection, PR private e checkout, `az`; creazione con `project.id`,
   chiavi SSH solo RSA; creazione delle PR (R715, R717, R718, R719, R722).
4. Bitbucket Cloud: consumer OAuth di GCM (`pullrequest`, statuses), hash a 12 caratteri, secondo
   POST, bozza, fork, *Publish and Create*, *Cancel* durante il push (R719, R722).
5. Istanze self-hosted, se ci sono: Bitbucket DC, Azure DevOps Server, GHE, GitLab self-managed
   (R719, R722).
6. *Create Pull Request* alla finestra minima con un rifiuto lungo del server, al 125% e al 150% (R769).

### Linux (omarchy, nessun account)
- *Apri con → CtrlGit*: `xdg-mime query default inode/directory` dopo l'installazione del `.desktop`
  (R744).
- Le cinque animazioni d'avvio una per una (R805).

## 7. Sezione 3: limiti tolti dal codice

- **"Letture al clic sul thread UI": tolto, tranne le sonde del file system della fiducia.** Il testo
  veniva da `adb9bf0d` (07/11) ed è entrato in roadmap il 14/11 già vecchio. Oggi ogni lettura citata
  gira fuori dal thread dell'interfaccia:
  - `commit_message`: `read_then` (`app/click_reads.rs:18`), `app.rs:3283`;
  - i piani di cherry-pick e di rebase: `app.rs:3434`, `:3521`, `:3602`;
  - `reword_impact`: un thread suo (`app.rs:3297-3302`) o dentro `read_then` (`:3533`, `:4186`);
  - `file_at_revision`: `app/diffs.rs:215`, `app/code_search.rs:236`;
  - il reflog: `app/reflog_view.rs:174`;
  - il controllo di fiducia: un thread (`app/repo_tabs.rs:436-457`, `aedb684d` del 13/11).

  Restano sul thread UI solo `trust_key` e `check_key` all'apertura (canonicalizzazione, nessun
  processo git). Nella roadmap il limite è ridotto a questo.
- Gli altri limiti sono ancora nel codice: SVG in un thread con lo stack grande, path UTF-8,
  `set_status` che classifica il testo (318 chiamate), l'editor del rebase rifiutato,
  `symlink_dir` senza junction, il PATH di macOS senza nvm/mise, la lista dei worktree che *Add
  Worktree* e il grafo non guardano. Il limite del rebase con i file messi da parte è stato
  riscritto oggi con `c388d01d`.
- Entrano nei limiti, dalla sezione 1: R579, R585, R622, la parte `pushRemote` di R215, due
  sotto-punti di R614.

## 8. Trovati durante la pulizia

Non erano nella roadmap, o non come difetti:
- **Il 404 di un repository privato senza token** (`forge.rs:1648`): manca il suggerimento di `gh
  auth login` proprio nel caso più comune. Probabile, non riprodotto. → *Alta priorità*.
- ***Delete* e *Deinitialize* con una cartella dal `.git` rotto dentro il sottomodulo**
  (`work_deinit_deletes`, `ops/submodule.rs:1341`): sospetto, da riprodurre. → *Alta priorità*.
- **`commit_template.rs` lascia spente le letture in processo** dopo il suo test (`:72-73`): gli
  altri due test del binario girano con git. Perdono copertura, non falliscono. → in R915.
- **Il test dello zoom nella barra di stato** non prova 800 px a zoom 120% (R230).
