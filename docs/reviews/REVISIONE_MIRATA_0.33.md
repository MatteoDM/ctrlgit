# Revisione mirata della 0.33, 16/12/2026

Revisione mirata di ciò che entra nella 0.33.0 dopo la v0.32.0: il diff `v0.32.0..71254e73` su `main`, 26 commit e
284 file, +23.405 / −4.721 righe, di cui 162 file di codice (+17.678 / −3.756). Sono le fasi 1–9 di
[`PIANO_0_33.md`](PIANO_0_33.md) e una correzione dopo:
- le etichette di un commit e i menu (fase 1, `263a440b`);
- i modelli dell'AI chiesti al servizio (fase 2, `55c8bfad`);
- *Reset Output* e la fermata nello strumento di merge (fase 3, `034dc7ea`);
- i tag rispetto ai remoti e il menu del trascinamento (fase 4, `e5284c45`);
- il *Performance Report* e il thread della lettura dello stato (fase 5, `f09b4b70`);
- la revisione dell'interfaccia e le sue correzioni (fasi 6, 6b e 6c: `517da7a2`, `b4101cb4`, `c66720b7`);
- gli account veri e *Preview* per Bitbucket e Azure DevOps (fase 7, `b9f2d819`);
- il Cestino detto prima del clic, lo stash e le cartelle ignorate, lo stato ` T` (fase 8, `f14aae8d`);
- SmartScreen e `SHA256SUMS.txt` (fase 9, `780c75a8`, solo documenti più `packaging/release-notes.md` e una riga del
  workflow);
- la colonna dell'anteprima Markdown (`71254e73`).

È la fase 10 del piano, prima di `/release`. Nessuna correzione al codice in questa revisione: le sceglie Matteo (fase
10b).

## Come è stata fatta

- **Un seme di build** in `~/.cache/ctrlgit-wt/rr-0330-seed/target` (test del core, la libreria dei test della UI con
  `--cfg flows_x`, l'app), poi una copia reflink per ognuno dei nove agenti (memoria `review-reviewer-builds`).
- **Cinque lettori in parallelo** sul codice, un gruppo di fasi ciascuno, con test esplorativi (core ed e2e headless) e
  il git vero (2.56.0 di sistema, 2.39.5, 2.43.7), ognuno nel suo worktree staccato a `71254e73`:
  - A: fasi 1 e 4;
  - B: fasi 2 e 7;
  - C: fasi 3 e 8;
  - D: fasi 5 e 6b;
  - E: fase 6c, `71254e73` e i documenti della release (CHANGELOG, guida, README, schede, note della release).

  A ciascuno è stato chiesto di guardare soprattutto **dove i pezzi di fasi diverse si incontrano** (file toccati da
  due fasi, nomi cambiati in una fase e usati in un'altra, regole di una fase applicate ai comandi di un'altra).
- **Due agenti nella finestra vera**: F su Xvfb `:101` (12 percorsi), G su Xvfb `:102` e `:104` a 1000x700 (10
  percorsi) e sul nodo Windows con `win.sh shot` (3 percorsi). Binario di debug di `71254e73`, `CTRLGIT_CONFIG_DIR` e
  repository usa e getta, remoti `file://`, nessuna CLI di AI raggiungibile.
- **Un controllo continuo sui nodi** (memoria `director-stall-watch`) per tutta la durata: nessun allarme.
- **Due contro-revisioni indipendenti** (X e Y) dei punti importanti e di quello al limite: ognuno riprodotto da capo con
  un test scritto senza guardare quello del lettore, che fallisce sul codice di oggi (*Contro-revisione*, sotto).
- **Suite complete**: non lanciate. Il codice di `71254e73` è quello su cui sono già passate (Linux 3281 passati / 0
  falliti / 42 ignorati, Windows 3170 / 0 / 43, clippy pulito su tutti e due); la fase 9 ha cambiato solo documenti
  (memoria `no-redundant-full-suites`). I lettori hanno fatto girare circa 70 test esplorativi e circa 180 test
  esistenti dei moduli toccati (*Test esplorativi*, in fondo).
- `docs/spec/check.sh` su `71254e73`: *no problems* (335 schede, 178 comandi, 115 impostazioni).

## Riassunto

| Gravità | Quanti | Da v0.32.0 |
| :--- | ---: | :--- |
| **Bloccanti** | 0 | |
| **Importanti** | 4 | regressioni: I1 (fase 4), I2 (fase 8), I4 (fase 6c); I3 è una promessa nuova della 6b |
| **Minori** | 28 | |

**Ciò che la release promette regge** nelle parti che contano di più:
- **lo stato letto in processo** è uguale byte per byte a `git status` con e senza i thread della fase 5 (cartelle di
  63, 64, 65 e 200 file, ignorati e ri-inclusi, repository annidati, `core.ignorecase`, 12 sottomoduli, sparse
  checkout, cartella illeggibile) e nei 12 casi nuovi dello stato ` T` della fase 8, con git 2.56.0 e 2.39.5;
- **la correzione dello stash della fase 8** tiene: una cartella ignorata nominata dal `.gitignore` sopravvive a uno
  stash con i non tracciati e al pop, come con `git stash -u`; ogni percorso distruttivo passa dalla guardia;
- **il Cestino detto prima del clic** (Discard, *Undo Stash Apply*) dice *Trash* su Linux e *Recycle Bin* su Windows
  prima del clic;
- **i modelli dell'AI**: un nome scritto a mano arriva all'API com'è; aprire le Impostazioni non contatta nessuno; la
  chiave di Gemini va solo in un'intestazione; i redirect non si seguono; nessun segreto nei messaggi d'errore; un
  server o una CLI bloccati si chiudono a 30 s; OpenAI senza modello lo dice prima di inviare in tutte e quattro le
  strade (pagina, *Test Connection*, palette, *AI Generate*) e allo stub non arriva nulla;
- **la migrazione 3 → 4** di un `config.json` della 0.32 svuota il modello solo dove la fase l'ha deciso e lascia
  intatto il resto (provata anche nella finestra vera, con il file di backup identico all'originale);
- **i tag rispetto ai remoti**: nuvoletta, avviso, *Delete Tag* che dice *the next fetch brings it back* e lo fa; i
  messaggi di `fetch --all` letti per i remoti che falliscono sono uguali con 2.56.0 e 2.39.5; `ls-remote` dopo clone,
  pull e fetch non può chiedere credenziali e non gira sul thread della finestra;
- **il trascinamento** sull'upstream (indietro, divergente, `merge.ff=false`, `--no-ff`) e *Fast-forward Branch to Its
  Upstream* dalla palette e dal menu girano i comandi di git;
- **lo strumento di merge**: *Reset Output* spento senza modifiche, con la domanda, nessun git; D3 riapre lo strumento
  sullo stesso file; *Delete the file* 1 processo, *Keep modified version* al più 2;
- **le conferme di cancellazione** (X1, X2) passano da `request_destructive` su ogni strada (sidebar, etichetta,
  sottomenu del commit, palette, tasto Delete) e nominano il remoto giusto;
- **il *Performance Report*** non cambia il repository nemmeno in un merge in conflitto con uno stash (istantanea di
  tutti i file, `.git` compreso, identica), e sta nello schermo a 1600x1000, 1280x720, 1000x700 e su Windows;
- **i menu che nominano qualcosa** (fase 1) restano intorno ai 420 punti con le voci intere nel tooltip, senza
  ridisegni a riposo; una sola lista di etichette aperta;
- **i nomi della 6c**: una `config.json` della 0.32 si carica intera (nessuna chiave serde cambiata); le stringhe delle
  fasi 7 e 8 non riportano nomi vecchi; ogni rimando "Settings → Pagina → Sezione" esiste, tranne quelli del minore 20;
- **le note della release** (fase 9): i comandi di verifica corrispondono al `SHA256SUMS.txt` che la CI e la skill
  `release` producono.

I quattro importanti:
- **I1.** Con `push.followTags=true`, un push dal menu del trascinamento che il remoto rifiuta dice in rosso *Nothing
  pushed: …*, ma git ha già pubblicato il tag annotato nello stesso push. **Regressione** della fase 4. **S/M**.
- **I2.** *Stage* e *Stage All* mettono nell'indice senza la domanda solita un clone messo al posto di un file
  committato: il commit dopo registra un gitlink senza `.gitmodules`. **Regressione** della fase 8 con la configurazione
  di partenza. **S/M**.
- **I3.** `` Ctrl+` `` (il terminale) non si può premere su una tastiera italiana (né portoghese, norvegese,
  latinoamericana, ceca, slovacca, brasiliana; su quella ungherese diventa `Ctrl+0`, lo zoom), e con il terminale a
  fuoco quel tasto manda `Ctrl+\` (SIGQUIT) al programma in corso. Promessa nuova della 6b (X6). **S**.
- **I4.** *Lock LFS File* sparisce per i file che LFS segue da un `.gitattributes` di una cartella, e nell'app non resta
  altro modo di prendere un lock. **Regressione** della 6c nel menu di *Changes*. **M** (o **S** come ripiego).

Due punti che i lettori avevano detto importanti la contro-revisione li ha portati a minori: *Local Ignore* su una
selezione con un file nuovo (minore 28) e il modello della 0.32 che non si svuota senza portachiavi (minore 27).

## Consiglio

**Una fase 10b**, piccola: i quattro importanti (tre S o S/M, I4 M o S come ripiego) e i minori che costano poco e
toccano ciò che la release promette (CHANGELOG, guida, schede):
- 1 (i sottomenu del commit larghi più di 420 punti, promessa del CHANGELOG della fase 1);
- 3 (il tooltip del tag spostato nella lista del grafo, promessa della scheda `tag.remote-tags`);
- 5 (il *Fetch* di un remoto che non legge i suoi tag, e *Delete Tag* che dice di fare un Fetch);
- 7, 11, 16, 22, 24 (un motivo, una chiave, due nomi, una descrizione: righe singole);
- 14 (le frasi di rifiuto nella pagina *AI Assistant* a riposo);
- 20 (le frasi false o vecchie di guida, CHANGELOG, README e schede);
- 25 (↑ nella palette, che manda il testo nella ricerca dei file);
- 27 (il modello della 0.32 che va a Codex senza portachiavi);
- 28 (*Local Ignore* su una selezione con un file nuovo, contro la frase del CHANGELOG).

Tutti S. Gli altri minori (2, 4, 6, 8–10, 12, 13, 15, 17–19, 21, 23, 26) vanno in `docs/ROADMAP.md` con il loro *Fatto
quando*; la voce *Correzioni della revisione mirata della 0.33* li elenca già. I cinque punti *Fuori dal diff* sono nella stessa
voce; il primo (il menu di uno stash nel grafo) ha la domanda D4.

La 10b fa girare le suite complete sui due nodi (cambia codice); per I3 serve una prova a mano con una tastiera italiana
(Matteo, o `setxkbmap it` su Xvfb), perché i test simulano l'evento.

---

## Importanti

### I1. Un push rifiutato dal menu del trascinamento dice *Nothing pushed*, ma `push.followTags` ha mandato un tag

- **Dove**: `crates/ctrlgit-ui/src/app/submodule_push.rs:507-511` (il rifiuto di un push semplice diventa
  `push_rejected`) e `:581-588` (`push_rejected`: *Nothing pushed: '<remote>/<target>' has commits '<local>' lacks…*).
- **Git** (2.56.0 e 2.39.5): con `push.followTags=true` e un tag annotato non ancora pubblicato che punta a un commit
  del ramo, `git push origin main:main` rifiutato perché `origin/main` è andato avanti stampa
  `! [rejected] main -> main (fetch first)` e, nello stesso push, ` * [new tag] rel -> rel`: il tag è sul remoto.
- **Percorso**: `push.followTags=true`; `git tag -a rel -m rel` su `main`; qualcun altro fa avanzare `origin/main`;
  trascinare `main` su `origin/main` → *Push 'main' to 'origin/main'*.
- **Che cosa succede**: in rosso *Nothing pushed: 'origin/main' has commits 'main' lacks. Fetch, then merge or rebase
  'main' and push again.* Il tag però è sul remoto, e anche la cache dei tag del remoto (`tags_on_remotes`) dice di no:
  l'etichetta di `rel` resta senza nuvoletta fino al prossimo fetch.
- **Che cosa dovrebbe succedere**: *Nothing pushed* solo se git non ha aggiornato nessun ref; altrimenti, per esempio,
  *Pushed tag 'rel'; not done: 'origin/main' has commits…*, e il tag segnato come pubblicato.
- **Verifica**: lettore A (`flows_a__a_refused_drop_push_with_follow_tags_does_not_say_nothing_pushed`) e contro-revisione
  X (`flows_xx__a_refused_drop_menu_push_that_sent_a_tag_does_not_say_nothing_pushed`, `rr-0330-x/…/flows_x_xx.rs`),
  falliscono con 2.56.0 e 2.39.5.
- **Regressione**: sì, della fase 4 (`e5284c45`). Nella 0.32 lo stesso ramo mostrava l'errore di git, che conteneva
  ` * [new tag] rel -> rel` (X lo emula con `flows_xx__a_refused_branch_push_error_shows_the_tag_git_sent`, che passa).
- **Le altre strade** (X): il *Push* della barra apre *Push Rejected* (nessuna frase falsa); *Push To…* riporta le
  parole di git; il lease dice *Nothing pushed* solo dal controllo fatto prima che git parta (vero). Il *Force Push*
  della barra rifiutato per *stale info* (`push_refusal.rs:128`, `:133`) ha la stessa frase falsa con `followTags`, ma
  c'era già nella 0.32: da correggere con la stessa funzione.
- **Chi lo incontra**: chi ha `push.followTags=true` (diffuso), un tag annotato non pubblicato e il ramo remoto
  andato avanti. Nessuna perdita.
- **Correzione proposta (S/M)**: una funzione che legge il risultato del push (`--porcelain`, o le righe ` * [new tag]`)
  e dice *Nothing pushed* solo se nessun ref è cambiato; i tag mandati entrano in `tags_on_remotes`. Usata anche da
  `push_refusal.rs`. Non aggiungere `--no-follow-tags` né `--atomic` (cambierebbero ciò che fa git).

### I2. *Stage* di un clone messo al posto di un file committato non chiede più

- **Dove**: `crates/ctrlgit-ui/src/app/working_changes.rs:24-30` (e la strada di *Stage All*) chiedono
  (`ask_stage_nested`) solo per `nested_repositories_covered`; la lista la riempie `mark_nested_repositories`
  (`crates/ctrlgit-core/src/repo.rs:430-445`) solo dalle righe `?` che finiscono con `/`. Dalla fase 8 la lettura in
  processo dà ` T f` senza `?? f/` (`git/inproc.rs:~2457`), come `git status`.
- **Git** (2.56.0 e 2.39.5): `git status` dice ` T f`; `git add f` e `git add -A` escono con 0, scrivono `160000 f` e
  stampano solo l'avviso *adding embedded git repository*.
- **Percorso**: un repository con `f` committato; `rm f && git clone <altro> f`; *Stage* su `f` (o *Stage All*).
- **Che cosa succede**: nessuna domanda; la barra dice *Staged 2 file(s)* e l'avviso di git si perde; l'indice ha
  `160000 f`, e un commit registra un gitlink senza `.gitmodules` (chi clona poi ha una cartella vuota).
- **Che cosa dovrebbe succedere**: la domanda *StageNestedRepositories*, come per un `?? nested/`, che dice che si
  registra solo il commit del clone.
- **Verifica**: lettore C (`flows_c__stage_all_of_a_clone_where_a_file_was_asks_first`,
  `flows_c__stage_of_a_clone_where_a_file_was_asks_first`) e contro-revisione X (core
  `flows_xx__a_clone_where_a_committed_file_was_is_asked_before_staging`, e2e
  `flows_xx__stage_all_asks_for_a_clone_where_a_committed_file_was`), falliscono con 2.56.0 e 2.39.5. Regge la variante
  con un repository senza commit al posto del file (lasciato fuori, e detto).
- **Regressione**: sì, della fase 8, con la configurazione di partenza. X ha fatto girare lo stesso test sui sorgenti
  della v0.32.0: con le letture in processo accese le righe erano ` D f` + `?? f/` e la domanda c'era; con
  `CTRLGIT_NO_INPROC=1` era già ` T f`, senza domanda.
- **Gravità**: la contro-revisione la vede minore (nella 0.32 la domanda era un effetto della lettura di gitoxide
  diversa da git, non una promessa; la scheda nomina solo `?? nested/`; si recupera con *Unstage*). La tengo importante
  perché è una regressione della configurazione di partenza e il danno, un gitlink orfano nel commit, si vede solo dopo,
  da chi clona. Domanda D1.
- **Chi lo incontra**: raro (un clone dove c'era un file dello stesso nome).
- **Correzione proposta (S/M)**: in `mark_nested_repositories` contare come repository annidati anche le righe ` T`
  (e ` D`) il cui percorso è una cartella con `.git`; una sonda per riga così, solo quando lo stato cambia. In
  alternativa, o in più, mostrare nella barra l'avviso di git.

### I3. `` Ctrl+` `` non si può premere su una tastiera italiana, e nel terminale manda SIGQUIT

- **Dove**: `crates/ctrlgit-ui/src/app/shortcuts.rs:383-392` (`i.key_pressed(egui::Key::Backtick)`, il tasto logico);
  `crates/ctrlgit-ui/src/terminal.rs:434-436` (`window_keeps`: solo `key == Key::Backtick`), `:189` (`capture_input`),
  `:461` (`Key::Backslash => 0x1c`). Promesso in `docs/USER_GUIDE.md:650` e `:991`, `CHANGELOG.md:117-119`,
  `docs/spec/features/app.md:372`, `:392`, `:404`, `:420-421`.
- **Il meccanismo** (letto nei sorgenti di egui-winit 0.37.0 e winit 0.30.13, la mappatura provata con libxkbcommon):
  egui-winit (`lib.rs:1128`) prende il tasto logico se egui lo conosce, altrimenti quello fisico; winit calcola il
  logico con tutti i modificatori tranne Ctrl. Sul layout italiano il tasto a sinistra di 1 scrive `\`, quindi arriva
  `Key::Backslash` (fisico `Backtick`) e la scorciatoia non scatta.
  - **Non funziona** su: it, pt, no, latam (`|`), cz e sk (`;`), br (`'`); su **hu** diventa `Ctrl+0`, che rimette lo
    zoom a 100 %.
  - **Funziona** su: us, gb, de, fr, be, es, ch, se, fi, dk, pl, hr, gr, ru (tasto morto o carattere che egui non
    conosce, quindi si ricade sul fisico).
  - Su Windows winit dà anche lì il logico senza Ctrl: con il layout italiano lo stesso difetto (dedotto, non provato).
- **Percorso**: con il layout italiano, premere `Ctrl` + il tasto a sinistra di 1; poi aprire il terminale dalla barra di
  stato, lanciare un programma lungo e premere lo stesso tasto per chiudere il cassetto.
- **Che cosa succede**: il cassetto non si apre. Con il terminale a fuoco l'evento va alla shell come `Ctrl+\` (`0x1c`,
  come xterm): il programma in primo piano riceve SIGQUIT e si ferma (una build, un `git log`, uno script), e il
  cassetto resta aperto.
- **Che cosa dovrebbe succedere**: il tasto fisico a sinistra di 1, con Ctrl, apre e chiude il cassetto su ogni layout,
  e nel terminale resta alla finestra.
- **Verifica**: lettore D (`flows_d__ctrl_backtick_on_an_italian_keyboard_opens_the_terminal`) e contro-revisione Y
  (`flows_y__ctrl_backtick_on_an_italian_keyboard_opens_the_terminal`: `DE: opens=true closes=true; IT: opens=false`;
  `flows_y__ctrl_backtick_italian_in_the_shell_sends_sigquit`: un `python3` nella shell del cassetto riceve SIGQUIT).
  Il test che c'è passa perché `Driver::key` mette il tasto fisico uguale al logico, cioè simula solo il layout US.
- **Regressione**: no in senso stretto: nella 0.32.0 `` Ctrl+` `` apriva la console con lo stesso controllo, ed era già
  irraggiungibile in italiano. La promessa, la guida e il passaggio del tasto alla shell sono della 6b (X6). `Ctrl+J`
  (la console) funziona su ogni layout.
- **Chi lo incontra**: ogni utente con una tastiera italiana, Matteo compreso, e quelle elencate. Il cassetto si apre da
  *Terminal* nella barra di stato, da *View* e dalla palette.
- **Correzione proposta (S)**: accettare anche `physical_key == Some(Key::Backtick)` con Ctrl (senza Shift e Alt),
  scorrendo `i.events`, in `shortcuts.rs` e in `window_keeps`, e saltare l'altra lettura dello stesso evento (su hu,
  altrimenti, scatterebbe anche lo zoom). Effetto da accettare: con la tastiera italiana `Ctrl+\` non arriva più alla
  shell da quel tasto (domanda D2). Un aiuto di test `key_with_layout(logico, fisico)` e un test con l'evento italiano.

### I4. *Lock LFS File* sparisce per i file seguiti da un `.gitattributes` di una cartella

- **Dove**: `crates/ctrlgit-core/src/ops/lfs.rs:72-103` (`get_lfs_local_state` legge solo `<radice>/.gitattributes`;
  `has_lfs_objects` guarda solo `<radice>/.git/lfs/objects`, che in un worktree collegato non c'è) e `:109-145`
  (`lfs_tracks`, `lfs_tracked`: solo quei pattern); `crates/ctrlgit-ui/src/inspector/mod.rs:3918-3955`
  (`render_lfs_menu`: Lock e Unlock solo se `lfs_tracked` non è vuoto); `inspector/file_tree.rs:589`,
  `sidebar/mod.rs:2311-2313`; la palette `app/actions.rs:1093-1097`, `modals/command_palette.rs:1121-1122`.
- **Git**: `git check-attr filter game/assets/hero.fbx` dice `lfs` con il pattern in `game/.gitattributes`.
- **Percorso**: git-lfs installato; `*.fbx filter=lfs diff=lfs merge=lfs -text` in `game/.gitattributes` (nessun pattern
  nella radice, o solo altri); modificare `game/assets/hero.fbx`; tasto destro in *Changes* → *Git LFS*.
- **Che cosa succede**: niente *Lock LFS File*; c'è invece *Track '*.fbx' with Git LFS* per un file che LFS segue già.
  *Manage LFS Locks…* sblocca soltanto, quindi nell'app non c'è altro modo di prendere un lock (resta `git lfs lock` nel
  terminale). In un worktree collegato con i pattern solo in una cartella la palette dice anche *This repository does
  not use Git LFS*. Stesso codice: un pattern fra virgolette non è riconosciuto, una riga dopo con `-filter` è ignorata
  (il lock si offre lo stesso), una riga `[attr]lfs` diventa un pattern (lettore E).
- **Che cosa dovrebbe succedere**: il menu segue gli attributi che git applica a quel file.
- **Verifica**: lettore E (`flows_e__lock_lfs_file_follows_git_on_a_folders_gitattributes`, con 2.56.0 e 2.39.5) e
  contro-revisione Y (core `flows_y__lfs_pattern_of_a_folder_gitattributes_is_not_seen`,
  `flows_y__lfs_root_and_folder_patterns_only_root_seen`, `flows_y__lfs_linked_worktree_with_folder_patterns_reads_as_no_lfs`;
  e2e con uno stub di `git-lfs` `flows_y__lock_lfs_file_for_a_file_a_folder_gitattributes_tracks`,
  `flows_y__palette_lfs_in_a_linked_worktree_with_folder_patterns`). Tutti falliscono.
- **Regressione**: sì nel menu di *Changes*, della 6c (`c66720b7`, B6/X15): nella 0.32.0 (`inspector/mod.rs:3885-3894`)
  *Lock* e *Unlock* c'erano per ogni file quando il sottomenu si vedeva. Nella scheda *Files* no (la 0.32 voleva già i
  pattern della radice). Nella palette il blocco è nuovo della 6c, ma la scheda `lfs.md:88-89` dice il limite: minore.
- **Chi lo incontra**: i repository con i pattern LFS in una sottocartella (un progetto di un motore di gioco in una
  cartella, un monorepo), proprio quelli che usano i lock. `git lfs track` scrive sempre nella radice, quindi sono file
  scritti a mano o copiati.
- **Correzione proposta (M)**: chiedere gli attributi a gix (lo stack degli attributi, `filter` per i percorsi del
  menu), solo a menu aperto e in cache per radice e percorsi, così nessuna lettura per fotogramma; per il worktree
  collegato (S) cercare `lfs/objects` nella directory comune. **Ripiego (S)** per la release: se git-lfs c'è e nessun
  pattern della radice corrisponde, offrire *Lock LFS File* per il file cliccato come nella 0.32 (domanda D3).

## Contro-revisione

Due agenti nuovi, ognuno nel suo worktree, con le tesi dei lettori ma senza i loro test: ogni punto riprodotto da capo,
con il git vero (2.56.0 e 2.39.5), e la gravità e la regressione giudicate di nuovo.

| Punto | Lettore | Contro-revisione | Esito |
| :--- | :--- | :--- | :--- |
| I1 (*Nothing pushed* con `followTags`) | A, importante | X: confermato; la 0.32 emulata mostrava il tag nell'errore; la stessa frase falsa nel *Force Push* della barra c'era già | importante |
| I2 (clone al posto di un file) | C, importante | X: confermato con correzioni; regressione solo con le letture in processo (la partenza), provata sui sorgenti della v0.32.0; per X minore | importante (D1) |
| I3 (`` Ctrl+` `` italiano) | D, importante | Y: confermato con correzioni; non regressione in senso stretto; 7 layout che non funzionano, `Ctrl+0` su hu; SIGQUIT provato con un processo vero | importante |
| I4 (*Lock LFS File*) | E, importante | Y: confermato; regressione solo nel menu di *Changes*; la palette in un worktree collegato è un limite già scritto | importante |
| 27 (modello 0.32 senza portachiavi) | B, minore al limite | X: confermato; con `OPENAI_API_KEY` è giusto | minore |
| 28 (*Local Ignore* con un file nuovo) | E, importante | Y: confermato con correzioni; git è tutto o niente, `Ctrl+A` non c'è in *Changes*, gli aggiunti vanno | minore |

## Minori

Ognuno con il lettore che l'ha trovato, la riproduzione e la correzione proposta. Nessuno è una perdita di dati.

### Menu e larghezza (fasi 1, 4, 6c)

1. **I sottomenu *Branches on This Commit* e *Tags on This Commit* non tengono i 420 punti** (A2, F1). `graph/canvas.rs:3880`
   e `:3934` sono `ui.menu_button` dentro il menu del commit, e `popup::within_window` vale solo per il menu principale.
   Con rami di 80 caratteri il sottomenu è largo 538–594 punti, le voci *Rename/Delete Branch '…'* vanno a capo invece
   di essere tagliate con "…", e senza posto a destra il sottomenu copre metà del menu padre (schermata
   `f06-branches-submenu.png`). Rompe la promessa del CHANGELOG della fase 1; è nato dall'incontro con la 6c (X3 ha
   spostato quelle voci in un sottomenu). Test `flows_a__commit_submenus_keep_to_the_menu_width`. **Correzione (S)**:
   avvolgere il corpo dei due sottomenu in `popup::within_window`, come `sidebar/mod.rs:3600`, e un caso nel test dei
   420 punti.
2. **Il menu del trascinamento non segue la regola ed esce da una finestra stretta** (A3). `branch_menu.rs:1672`: a
   900x700 con un ramo di 100 caratteri le voci sono larghe 952 punti. Probabilmente già così nella 0.32.0 (non
   provato). Test `flows_a__the_drop_menu_keeps_inside_a_narrow_window`. **Correzione (S)**: `within_window`.
3. **Il grafo non mostra il tooltip dell'avviso ⚠ (e di *Also on <remote>*) di un tag quando il commit ha altre
   etichette** (F2). `graph/canvas.rs:842`: nella lista delle etichette aperta al passaggio (fase 1) ha il tooltip solo
   un nome accorciato; il testo c'è (`:307`, `:338`) ma non si vede. Il badge unico e la riga di TAGS lo mostrano
   (`f15-tags-sidebar-moved-tooltip.png`, `f16c-tooltips.png`). La scheda `tag.remote-tags` promette l'avviso con il
   commit del remoto anche nel grafo. Incontro fra fase 1 e fase 4. **Correzione (S)**: il tooltip anche ai tag con
   avviso o nuvoletta nella lista, con un e2e su un commit con due etichette.

### Tag e remoti, trascinamento (fase 4)

4. **La domanda a git oltre la pagina (il residuo di I1) è più lenta del necessario e non si ferma** (A4). Sul
   repository di Linux (1,5 M commit) `rev-list --left-right --count v2.6.12...master` costa 1,2 s con il
   commit-graph e 15,5 s senza; due `merge-base --is-ancestor` costano 54 ms con il commit-graph. Intanto il menu
   mostra solo *Reading…* e *Cancel*; chiuso il menu, il processo git continua, e ogni trascinamento ne lancia un altro.
   Niente gira sul thread della finestra. **Correzione (S–M)**: due `merge-base --is-ancestor` e lo stop del processo
   alla chiusura del menu.
5. **Il *Fetch* di un solo remoto dalla sidebar non legge la lista dei suoi tag** (A5). `ops/remote.rs:2125`
   (`fetch_remote_named`): subito dopo, *Delete Tag* dice ancora *not known… (a Fetch reads them)*. Test
   `flows_a__fetching_one_remote_reads_its_tag_list`, fallisce con 2.56.0 e 2.39.5. **Correzione (S)**.
6. **Un remoto con `remote.<r>.skipFetchAll=true` è contattato con `ls-remote` dopo ogni fetch, anche in background**
   (A6). `remote_tags.rs:130`. Era così anche nella 0.32. Test `flows_a__a_remote_fetch_all_skips_is_not_contacted_for_its_tags`.
   **Correzione (S)**: saltare i remoti che `git fetch --all` salta.
7. ***Fast-forward Branch to Its Upstream…* senza remoti dà come motivo "Fetch first", ma *Fetch* è spento** (D2).
   `command_palette.rs:1187`. Incontro fra fase 4 (il comando) e 6b (i motivi). **Correzione (S)**: prima il motivo
   `NO_REMOTE`, e un'asserzione nel test di C5.

### AI e account (fasi 2, 7)

8. **Tornare alla 0.32 e poi di nuovo alla 0.33 rimette i vecchi modelli di partenza, che non si svuotano più** (B2).
   La 0.32 apre un file a schema 4, tiene lo schema, riempie il modello vuoto con il suo `default_model()` e perde
   `model_of_an_older_version`; riaperto dalla 0.33 (`config.rs:1808`, `if version < 4`) non si migra più, e Antigravity
   riceve `--model gemini-3.8-flash-medium`, che `agy` non ha. Raro (chi torna indietro di versione). Test
   `flows_b__a_file_at_schema_4_written_by_032_keeps_the_old_default` (la metà della 0.32 è letta dal suo codice).
   **Correzione (S)**: migrare anche un file a schema 4 con `appVersion` minore di 0.33.
9. **I parser di `agy models` e di `codex debug models` sono fragili** (B3). `ai/models.rs:130` e `:175-176`: un `agy` che
   stampa una richiesta d'accesso con un link dà come modelli l'URL e `Done`; una riga `WARNING:` prima del JSON fa
   fallire la lista di Codex. Testi ipotetici (il vero "Error: Please sign in…" è già gestito). Test
   `flows_b__agy_that_asks_to_sign_in_with_a_link`, `flows_b__codex_with_a_warning_before_its_json`. **Correzione (S)**.
10. **Una lista a pagine con un cursore che non avanza fa 20 richieste e ripete i modelli** (B4). `ai/models.rs:262`
    (Anthropic) e `:290` (Gemini); con un server lento fino a 10 minuti di thread. Solo con un proxy difettoso. Test
    `flows_b__anthropic_paging_with_a_cursor_that_never_moves`. **Correzione (S)**: fermarsi se il cursore non cambia,
    togliere i doppioni per `id`.
11. **Il tooltip di *Model for Conflicts* dice la chiave del modello dei messaggi** (B5). `settings/ai.rs:548` passa
    `Key::App("ctrlgit.ai.model")` per tutti e due i campi; dovrebbe dire `ctrlgit.ai.conflict_model`. Incontro fra fase
    2 e 6c (D4). **Correzione (S)**.
12. ***Preview* manca in due posti dove si sceglie il servizio** (B7): la scelta dell'account quando si crea un
    repository sul servizio (`modals/init_repo.rs:920`) e gli account a cui aggiungere la chiave SSH
    (`settings/ssh.rs:1038`). Il CHANGELOG non li promette, ma creare un repository su un servizio mai provato è dove
    l'avviso serve di più. **Correzione (S)**: `fit::preview_badge` accanto alle voci `is_preview()`.
13. **La palette non trova *new merge request*** (B8), le parole del pulsante di GitLab, né *Toggle CI Status … Pull
    Requests* con *merge requests*. `command_palette.rs:754-759`. **Correzione (S)**: le parole di ricerca.
14. **La pagina *AI Assistant* mostra a riposo frasi scritte per un invio rifiutato** (G3). `settings/ai.rs:1558-1569`:
    con Copilot senza CLI dice *…is not installed: nothing was sent.* senza che nulla sia stato tentato; con OpenAI senza
    modello dice *choose one in Settings → AI Assistant* stando in quella pagina (`g10-openai-settings.png`). La frase
    del modello è della fase 2. **Correzione (S)**: togliere la coda di ogni rifiuto di `route` nella pagina, e il
    rimando a sé stessa.

### Strumento di merge, Cestino, stash (fasi 3, 8)

15. **La domanda di *Restart Conflicts* promette il Cestino anche quando il Cestino rifiuterebbe** (C2).
    `prompt_modal.rs:1786` e `:3547`: il rifiuto arriva solo dopo il clic, e nulla si perde. La fase 8 dice "said before
    every click", ma non copriva *Restart Conflicts*. Solo su Windows con un Cestino che rifiuta. Test
    `flows_c__restart_conflicts_question_with_a_bin_that_refuses`. **Correzione (S–M)**: leggere il Cestino all'apertura
    della domanda e spegnere il pulsante.
16. **Alla fermata di `git am` la palette dice *Skip the Commit the Patch Stopped At…*** (C3), mentre il dialogo della fase
    3 dice *Skip Patch*. `command_palette.rs:736-738`. Incontro fra fase 3 e 6c. Test
    `flows_c__the_palettes_skip_at_a_patch_speaks_of_a_patch`. **Correzione (S)**.
17. **D3: tornati alla scheda, lo strumento resta chiuso se il file che mostrava è stato risolto altrove** (C4).
    `conflicts.rs:1192-1215`: strumento aperto su `b.txt`, `b.txt` risolto da terminale, al ritorno lo strumento è
    chiuso con `a.txt` ancora in conflitto; la 0.32 mostrava la fermata. Test
    `flows_c__d3_back_after_the_file_shown_was_resolved_elsewhere`. **Correzione (S)**: aprire il conflitto dopo
    (`open_next_conflict`).
18. ***Stash Anyway* manda nel Cestino anche file non tracciati che lo stash di git salverebbe** (C5). `working_tree_guard.rs:4409`:
    con una cartella `x/` al posto del file `x`, con dentro `x/keep.log` (ignorato) e `x/mine.c` (non tracciato), il
    Cestino prende tutta `x/` e lo stash non ha `x/mine.c`, che `git stash -u` salva. La domanda lo dice (elenca
    `x/mine.c` fra ciò che si perde) e il file è nel Cestino. Non regressione. Test `flows_c_stash.rs`, fallisce con
    2.56.0 e 2.39.5. **Correzione (M)**, o una voce di roadmap.
19. **Il dialogo di Discard si contraddice quando il rifiuto è noto prima del clic** (G4). In alto *The files as they are
    now go to the Trash*, sotto, al passato, *Nothing was discarded: 'f/' stayed…*, con il pulsante spento
    (`g82-p9-discard-dialog.png`); e *untracked files among them will be deleted* accanto a *go to the Recycle Bin*
    (`gw06-discard-dialog-bin.png`). Testo già nella 0.32.0, che la fase 8 ha reso più visibile. **Correzione (S)**:
    quando la guardia rifiuta, una frase sola al presente al posto del primo paragrafo.

### Interfaccia, nomi e documenti (fasi 6b, 6c, 9)

20. **Frasi false o vecchie nei documenti** (E3, B6):
    - `docs/USER_GUIDE.md:358` rimanda a *Preferences: Confirmations* per il Cestino; la 6c l'ha spostato in *General*;
    - `CHANGELOG.md:227` usa tre nomi tolti dalla 6c (*Replace the Remote Branch*, *Force (--force)*, *Force with
      Lease*); `:139` dice *Checkout* invece di *Check Out*; `:151` promette "Title Case, with '…' only when they ask"
      per tutte le voci, ma ne restano circa 50 con "..." (già in `docs/ROADMAP.md:310`), per esempio *Squash {n}
      Commits...* (`graph/canvas.rs:2344`) e *Discard Changes in Folder...* (`file_tree.rs:1190`);
    - le schede `ai.md:83,106` e `commit.md:49` citano messaggi con "Settings >", che il codice scrive con "→";
      `diff.md:36-37` ha il nome vecchio *Settings → Diff & Blame*, spezzato su due righe (`check.sh` non lo vede);
      `graph.md:642` cita un messaggio di stato che non c'è più (*Unmuted all…*);
    - `README.md`: *Force* (il pulsante è *Force Push (--force)*), *Branch from…*, *working directory* (riga 55),
      *conflict editor* (righe 158 e 171).

    **Correzione (S)**: i testi, e il controllo di `check.sh` sui rimandi spezzati su due righe.
21. **Un'azione con due nomi, fuori dalla tabella *Action names*** (E4): *Open in Terminal* (menu, sidebar, barra)
    contro *Repository: Open in System Terminal* (palette), che si confonde anche con il *Terminal Drawer*; *Clean Up
    Branches…* contro *Git: Clean Up Merged and Gone Branches…*; *Sparse Checkout…* contro *Git: Choose Sparse-Checkout
    Folders…*; *Pull (merge)* contro *Git: Pull (Merge)*; "checkout" come verbo in *Create and checkout a new branch…*
    (`app/prompt_modal.rs:4867`) e *Failed to checkout…* (`app/actions.rs:2439`, `forge.rs:2504,2570`), che
    `tests/action_names.rs` non vede. Non regressione: è il resto di B1/B2 già in roadmap. **Correzione (S)** per i
    verbi; le coppie con la voce di roadmap.
22. **Il menu del ramo dice *Hide/Show Branch in Graph* senza il nome, e *Solo this Branch in Graph*** (G2).
    `branch_menu.rs:1032-1041` e `:2157-2172` sono letterali: il glossario vuole *Hide Branch 'x' in Graph* con
    `labels::hide_in_graph`, come già tag e stash, e *this* minuscolo viola R10.13 (`g58-p6-branch-menu.png`). La 6c ha
    tolto "(Mute)" e lasciato il letterale. **Correzione (S)**.
23. **Non ogni copia lo dice nella barra di stato** (E5): *Copy Commit Hash* nella storia di un file
    (`inspector/history_view.rs:244-247`) e *Copy Command* / stdout / stderr della console (`console.rs:738,896,946`) non
    scrivono niente, contro la promessa di X13 nel CHANGELOG e nella guida; le frasi di stato hanno sei forme.
    **Correzione (S)**.
24. **La descrizione della pagina *Diff, Blame & Merge* non nomina lo strumento di merge** (E6). `settings/mod.rs:126`.
    **Correzione (S)**.
25. **Nella palette ↑ porta il cursore prima di "> " e il testo scritto dopo cerca file** (G1).
    `command_palette.rs:1967-1983`: il `TextEdit` (`:2038-2059`) riceve la stessa freccia e la tratta come Home;
    `Ctrl+Shift+P`, ↑, `fetch` dà `fetch>` e *No matching results* (`g68-p7-up1-type.png`), riprodotto tre volte. Non
    regressione (stesso codice nella 0.32.0), ma è il fratello del cursore della palette riaperta che la 6b ha corretto.
    **Correzione (S)**: consumare ↑/↓/PagSu/PagGiù prima del `TextEdit`, con un e2e.
26. **F3 non vale quando il cherry-pick si ferma e poi si continua** (D3). `app.rs:3912` imposta `picked_commits` prima
    del job, `graph_tab.rs:45-60` esce senza azzerarlo: dopo *Continue* i commit nuovi non si selezionano e *Cherry-picked
    N commits onto …* non compare. Innocuo. Letto nel codice. **Correzione (S/M)**: azzerare allo stop; F3 anche dopo
    *Continue* ricordando il tip di partenza con l'operazione, o una riga di roadmap.

### Declassati dalla contro-revisione

27. **OpenAI senza chiave, su una macchina senza portachiavi: il modello della 0.32 non si svuota mai** (B1; X lo
    conferma). `config.rs:1144` (`answered = status() == Keychain`) e `ai.rs:297-309` (`settle_model_of_an_older_version`):
    con `secrets::status()` = `SessionOnly` (Linux senza Secret Service) il segno `model_of_an_older_version` resta per
    sempre, e `gpt-4o-mini` va a Codex come `-m` (`ai.rs:2236`) o a Copilot come `--model` (`ai.rs:2250`), che con un
    account ChatGPT possono rifiutarlo; l'errore della CLI dice dove cambiarlo. Con `OPENAI_API_KEY` è giusto (il modello
    resta, va all'API). Regressione della fase 2 (nella 0.32 Codex non riceveva un modello). Test
    `flows_b__openai_keyless_without_a_keychain_keeps_the_032_default_for_codex` e
    `flows_xx__an_openai_model_of_0_32_without_key_settles_without_a_keychain`. **Correzione (S)**: contare come
    risposta anche uno store senza portachiavi; aspettare solo con `Loading`.
28. ***Local Ignore: N Files* con un file nuovo nella selezione non marca nessun file** (E2; Y lo conferma e lo porta a
    minore). `inspector/mod.rs:3995-4068` conta e passa tutti i file della selezione; `ops/index.rs:306-323` fa un solo
    `git update-index --assume-unchanged -- …`, e git rifiuta tutto (`fatal: Unable to mark file new.txt`, uscita 128,
    nessun file marcato, con 2.56.0 e 2.39.5). Falliscono i non tracciati e, in *Staged*, le cancellazioni; gli aggiunti
    vanno. Il mix si ottiene con Shift+clic o Ctrl+clic (`Ctrl+A` in *Changes* non c'è). Nessuna perdita, l'errore è
    esplicito; rompe la frase del CHANGELOG *acts on every file selected, as the menu counts them*. Nuovo con la 6c
    (prima un file solo non tracciato falliva allo stesso modo). Test `flows_e__local_ignore_with_a_new_file_in_the_selection_marks_the_changed_ones`,
    `flows_y__local_ignore_on_a_selection_with_an_untracked_file`. **Correzione (S)**: tenere solo i file nell'indice,
    contarli nel titolo, nascondere il sottomenu se non ne resta nessuno.

## Fuori dal diff: ciò che si è visto e c'era già nella v0.32.0

Non sono rilievi di questa revisione (il codice non è della 0.33), ma nessuno li aveva scritti. Sono nella voce di
roadmap *Correzioni della revisione mirata della 0.33*, da dividere in voci proprie dopo la 10b.

- **Il menu di uno stash nel grafo offre *Fast-forward 'main' to this commit*, *Merge into 'main'*, *Rebase 'main'
  onto this* e *Reset 'main' to Here*** sul commit dello stash (G, `g61-p6-graph-stash-menu.png`, `graph/canvas.rs`). Un
  fast-forward o un merge porterebbe nel ramo il commit di merge dello stash, con l'indice come genitore. Da guardare
  con la skill `git-semantics`; non provato fino in fondo. È il più serio dei quattro.
- ***Confirm Force Delete Branch* dice "permanently discard"** anche quando un altro ramo ha ancora quei commit (F,
  `f78`).
- **Il trascinamento di un ramo sul suo upstream divergente offre una Pull Request del ramo verso sé stesso** (F, `f28`).
- **`ctrlgit.recentRepos` non prende i repository aperti dalla riga di comando** (F): *Recent* elenca solo quelli di cui
  si è cliccata la scheda.
- ***Saved in the system keychain …*** compare anche con *No token set*, e con la chiave presa da `OPENAI_API_KEY` (G).

## Domande per Matteo (decisioni, non difetti)

- **D1. I2, la gravità e la strada.** Tenerla fra gli importanti (regressione, gitlink orfano nel commit) o minore come
  propone la contro-revisione? E la correzione: la domanda di sempre (*StageNestedRepositories*) anche per un clone al
  posto di un file, o solo l'avviso di git nella barra? Consiglio la domanda, come per ogni repository annidato.
- **D2. I3, il tasto alla shell.** Con la correzione, sulla tastiera italiana `Ctrl` + il tasto a sinistra di 1 resta
  alla finestra anche con il terminale a fuoco, quindi quel tasto non manda più `Ctrl+\` (SIGQUIT) alla shell (si
  scrive ancora con `Ctrl+AltGr+…` dove il layout lo ha). Va bene?
- **D3. I4, quale correzione nella 10b.** Quella vera (gli attributi da gix, M) o il ripiego della 0.32 (*Lock* offerto
  quando git-lfs c'è e nessun pattern della radice corrisponde, S), con quella vera in roadmap?
- **D4. Il menu di uno stash nel grafo** (*Fuori dal diff*): offre fast-forward, merge, rebase e reset sul commit dello
  stash. Nella 10b (togliere quelle voci dal menu di uno stash, S) o in roadmap?
- **D5. Quali minori nella 10b**: la proposta è nel *Consiglio*.

## Nota per la release: *Known issues* della 0.33.0

Se non entrano nella 10b, un utente li può incontrare e vanno sotto `### Known issues` della 0.33.0:
- **I1**: *With `push.followTags`, a push from the drop menu that the remote refuses can say "Nothing pushed" although
  git sent a tag.* Il tag è sul remoto; il prossimo Fetch lo mostra.
- **I2**: *Staging a repository cloned where a committed file was records its commit (a gitlink) without asking.* Si
  toglie con *Unstage*.
- **I3**: *On Italian and some other keyboard layouts `` Ctrl+` `` does not open the terminal, and inside the terminal it
  reaches the shell as `Ctrl+\`.* Usare *Terminal* nella barra di stato, *View* o la palette.
- **I4**: *Lock LFS File is not offered for files that Git LFS tracks from a `.gitattributes` in a subfolder.* Usare
  `git lfs lock <path>` nel terminale.
- **Minore 27**: *On Linux without a Secret Service, a 0.32 OpenAI setting without a key keeps its old model, which goes
  to Codex or Copilot.* Svuotare il campo *Model* in *Settings → AI Assistant*.
- **Minore 25** (facoltativo): *In the command palette, ↑ can move the cursor before "> ", and what you type then
  searches files.*

I minori 1, 3 e 28 rompono una frase del CHANGELOG o di una scheda: se restano, la frase va corretta invece che
dichiarata.

## Percorsi nella finestra vera

Binario di debug di `71254e73`; schermate scelte in [`REVISIONE_MIRATA_0.33_schermate/`](REVISIONE_MIRATA_0.33_schermate/)
(8 bit), tutte le altre e le tracce git in `~/.cache/ctrlgit-review/rr-0330-f/` e `rr-0330-g/` (fuori dal repository).

| N | Che cosa | Esito | Schermate |
| :--- | :--- | :--- | :--- |
| 1 | Menu del commit con 3 rami locali e 2 remoti di 80+ caratteri, puntatore da un'etichetta tagliata all'altra | regge: voci di circa 416 punti, tagliate, intere nel tooltip, nessun cambio fra fotogrammi a 100 ms; a menu aperto e fermo nessun ridisegno continuo; il sottomenu *Branches on This Commit* no (minore 1) | `f02-commit-menu`, `f06-branches-submenu` |
| 2 | *Filter Graph by '…'* con un percorso di 179 caratteri | regge: 425 punti, percorso intero nel tooltip | |
| 3 | Tag pubblicato, solo locale, spostato sul remoto; *Delete Tag* su un tag pubblicato | regge: nuvoletta e avviso in TAGS e sul badge singolo, *the next fetch brings it back*, solo `git tag -d`, tag visibile come remoto e riportato dal Fetch; tooltip nella lista del grafo no (minore 3) | `f15-tags-sidebar-moved-tooltip`, `f16c-tooltips`, `f22-delete-tag-dialog` |
| 4 | Trascinamento sull'upstream: indietro, divergente, `--no-ff`, `merge.ff=false`; *Fast-forward Branch to Its Upstream* da palette e menu | regge: `git fetch … . <sha>:refs/heads/behind`; menu dei divergenti con la nota; *Merge … into …* con checkout + merge come git | `f28-drag-diverged` |
| 5 | Push rifiutato dal menu del trascinamento | regge: *Nothing pushed: …* in rosso (ma vedi I1 con `push.followTags`) | `f40-push-refused-red` |
| 6 | *Reset Output* (pulsante e palette) | regge: spento senza modifiche, Keep/Reset, nessun git | `f44-reset-output-question` |
| 7 | D3: strumento aperto sul file 2, altra scheda, ritorno; chiuso resta chiuso | regge | `f51-back-to-r6` |
| 8 | `git rebase --continue` da terminale rifiutato da un hook `prepare-commit-msg` | regge: il pannello lo mostra in circa 10 s | `f58-terminal-continue-refused-later` |
| 9 | Ctrl+T, Ctrl+W, scheda chiusa e riaperta (D5) | regge: prima schermata senza git, la scheda riaperta riparte da capo | `f59-ctrl-t-new-tab` |
| 10 | *Performance Report* a 1600x1000 e a 1000x650 | regge: alto quanto la finestra, con la barra; repository identico (`status`, `stash list`, `for-each-ref`) | `f69-perf-report-small-window` |
| 11 | Anteprima Markdown con tabella, riga di codice lunga, paragrafo largo, con e senza pannello | regge: colonna intera, centrata | `f70-md-preview` |
| 12 | X1 ramo remoto da un'etichetta con `origin` e `upstream`; X2 ramo locale dalla sidebar | regge: la domanda dice *upstream* e gira `git push upstream --delete …`; conferma rossa, `-d` rifiutato, poi `-D` dopo la seconda domanda | `f74-delete-remote-branch-confirm`, `f77-delete-local-confirm` |
| 13 | AI su uno stub Ollama: lista, *Refresh Models*, nome scritto; OpenAI senza modello | regge: aprire la pagina non chiama nulla, 1 GET alla prima apertura della tendina e 1 a *Refresh*; il nome va com'è; pagina, *Test Connection*, palette e *AI Generate* dicono che manca il modello, nulla allo stub; frasi della pagina a riposo (minore 14) | `g02-ai-dropdown`, `g10-openai-settings` |
| 14 | `config.json` della 0.32 a schema 3 con Copilot e un modello | regge: backup identico, schema 4 al primo salvataggio, solo `model` e `conflict_model` svuotati, chiave sconosciuta tenuta | |
| 15 | *Preview* di Bitbucket e Azure DevOps; palette *merge request* | regge in Impostazioni, tipi di server e *Repositories*; la palette trova i 4 comandi | `g23-bitbucket`, `g31-clone-preview-hover` |
| 16 | Colonna delle Impostazioni e chiave nel tooltip, a 100 %, 120 % e 1000x700 | regge: *ctrlgit.pull.mode in config.json* | `g34-key-tooltip` |
| 17 | B6: tre file (uno in una cartella, uno con uno spazio) → *Local Ignore* e *Add to .gitignore* | regge: un `git update-index --assume-unchanged -- …` con i tre percorsi; `.gitignore` una riga ciascuno, nessun doppione (ma vedi il minore 28 con un file nuovo) | `g45-p5-localignore-sub` |
| 18 | Nomi dei menu (commit, ramo, file, stash) contro *Action names* | regge tranne il minore 22 | `g58-p6-branch-menu` |
| 19 | Palette vuota su un repository pulito, voci spente dei menu | regge: le 99 spente in fondo con il motivo; ↑ nella palette no (minore 25) | `g64-p7-palette-bottom`, `g68-p7-up1-type` |
| 20 | Cartella ignorata `build/` nominata dal `.gitignore`, stash con i non tracciati, Pop | regge: `build/` intatta, come `git stash -u` / `pop` | `g78-p8-after-pop` |
| 21 | Un file sostituito da un clone annidato | regge: una riga ` T f`, *Discard* spento con il motivo; *Discard Hunk* fallisce e il clone resta; il testo del dialogo no (minore 19) | `g82-p9-discard-dialog` |
| 22 | Discard e *Undo Stash Apply* su Linux | regge: *Trash* prima del clic | `g87-p10-discard-file-dialog` |
| W1 | Windows: menu del commit con nomi lunghi, colonna delle Impostazioni | regge: menu di circa 470 px con il carattere di Windows, nomi tagliati | `gw04-commit-menu-long-names` |
| W2 | Windows: Discard e *Undo Stash Apply* (stash applicato con conflitto) | regge: *Recycle Bin* prima del clic | `gw06-discard-dialog-bin`, `gw07-undo-stash-apply-bin` |
| W3 | Windows: *Performance Report* dalla palette | regge: alto quanto lo schermo lascia, con la barra, tutte le misure *pass* | `gw01-perf-report` |

## Non controllato

- **Windows**: solo i tre percorsi qui sopra. Da provare lì: il Cestino che rifiuta (minori 15 e 19) dal vivo, i tempi di
  A4 con l'antivirus, il gestore delle credenziali con un remoto HTTPS che chiede la password dopo un pull (fase 4), `Ctrl+``
  con una tastiera italiana (I3).
- **macOS**: niente (nessun Mac).
- **La 0.32.0 in esecuzione**: le regressioni sono provate leggendo il codice della v0.32.0 o emulandone la regola.
- **Provider e CLI di AI veri**: esclusi di proposito; solo stub e CLI finte. La tendina dei modelli di OpenAI non è
  stata aperta nella finestra.
- **Git LFS dal vivo**: `git-lfs` non è sul nodo; i lock contro un server no.
- **D3** con due fermate di stash diverse che hanno la stessa chiave (`root:worktree::None`): letto, non provato.
- **F3** con il grafo filtrato o un cherry-pick vuoto; il colore rosso di X2 nei test (solo nella finestra).
- **Organizzazioni GitHub e `glab`**: non provati (come nella fase 7).

## Test esplorativi

Restano fuori dal repository, nei worktree dei lettori (`.claude/worktrees/rr-0330-*`, staccati a `71254e73`) e in
`~/.cache/ctrlgit-review/rr-0330-*/`:
- A: `crates/ctrlgit-ui/src/app/e2e_tests/flows_x_a.rs` (5 test, 3 falliscono: I1, minori 1 e 2),
  `crates/ctrlgit-core/tests/flows_a_remote_tags.rs` (4 test, 2 falliscono: minori 5 e 6, con 2.56.0 e 2.39.5); script
  `rr-0330-a/scripts/fetchall.sh`, `followtags.sh`;
- B: `crates/ctrlgit-core/tests/flows_b_ai_models.rs` (11 test), `flows_b_ai_migration.rs` (4),
  `e2e_tests/flows_x_b.rs` (1); falliscono i minori 8, 9 (due test) e 10;
- C: `crates/ctrlgit-core/tests/flows_c_typechange.rs` (12 casi, passa con 2.56.0 e 2.39.5), `flows_c_stash.rs`
  (minore 18), `e2e_tests/flows_x_c.rs` (6 test, 5 falliscono: I2 due volte, minori 15, 16, 17);
- D: `crates/ctrlgit-core/tests/flows_d_status_walk.rs` (7 test, verdi con 2.56.0, 2.39.5 e 2.43.7),
  `e2e_tests/flows_x_d.rs` (5 test, 1 fallisce: I3);
- E: `crates/ctrlgit-core/tests/flows_e_lfs_local_ignore.rs` (6 test, 4 falliscono: I4 tre volte e il minore 28, con 2.56.0
  e 2.39.5), `e2e_tests/flows_x_e.rs` (1, fallisce: minore 28); script `rr-0330-e/names_check.py`, `refs.py`;
- F e G: nessun test; script di click e stub in `rr-0330-f/scripts/` e `rr-0330-g/scripts/`;
- X e Y (contro-revisioni): X `crates/ctrlgit-core/tests/flows_xx_review.rs`, `e2e_tests/flows_x_xx.rs` (I1, I2, minore 27; sorgenti della v0.32.0
con il test di I2 in `rr-0330-x/v032/`); Y `crates/ctrlgit-core/tests/flows_y_lfs_local_ignore.rs` (4 test),
`e2e_tests/flows_x_y.rs` (5 test; I3, I4, minore 28), `rr-0330-y/scripts/xkb_probe.py` (i layout con libxkbcommon),
`e2_git.sh`, lo stub `rr-0330-y/lfs-stub/git-lfs`. Ogni test di contro-revisione fallisce sul codice di oggi, come
atteso.

Test esistenti fatti girare dai lettori (moduli toccati): circa 180, tutti verdi (A 38, B 24, C e D quelli dei loro moduli,
E 94).
