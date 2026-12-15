# Prove dal vivo su Windows — piano 0.33, fase 8 (15/12/2026)

Il criterio 4 di [`PROPOSTA_CRITERI_1_0.md`](PROPOSTA_CRITERI_1_0.md) nella finestra vera, con la voce di codice
*Windows: Discard con il Cestino, ciò che resta* ([piano](PIANO_0_33.md), fase 8).

Nodo Windows (`headlesswin11`): Windows 11, Git for Windows 2.56.1.windows.2, monitor 1920×1080 al 100%,
Defender in tempo reale spento (la policy della macchina di prova). Albero: `main` a `b9f2d819` con le modifiche di
questa fase, sincronizzato con `scripts/win.sh`, build debug (`win.sh build`) per la finestra, release per il
pacchetto (`win.sh package --dry-run`). Ogni prova nella finestra vera con il desk agent (`win.sh shot`): una cartella
di configurazione nuova per ogni job (`CTRLGIT_CONFIG_DIR`), repository usa e getta in `target\fase8\` del nodo, il
**Cestino vero di Windows** (non quello finto dei test). Le schermate sono in
[`PROVE_WINDOWS_0.33_schermate/`](PROVE_WINDOWS_0.33_schermate/).

Legenda: **fatto** (provato e passato) · **corretto** (fallito, corretto in questa fase, con il test) · **annotato**
(un difetto o un costo trovato qui e messo in roadmap) · **non provato** (con il perché).

## 1. In breve

| Voce del criterio 4 | Esito |
| :--- | :--- |
| Cestino vero con discard, Hard Reset e stash | fatto; **corretti** due difetti trovati qui (sezioni 3.3 e 3.4) |
| *Discard con il Cestino, ciò che resta* (restore, *Undo Stash Apply*, dialoghi dei sottomoduli) | **corretto** e provato con il Cestino a 1 MB (sezione 2) |
| Correzioni delle review 2026-11-25, 2026-11-26, 2026-12-01 | fatte quelle della finestra (sezione 4); resta W7 (un mouse vero), con il perché (sezione 9) |
| Aggiornamento dell'installer | fatto (sezione 5) |
| Scala al 125% e al 150% | fatto (sezione 6); resta *Create Pull Request* alla finestra minima con un rifiuto del server |
| Gestione credenziali | fatto il portachiavi con un token finto (sezione 7); restano le PR con il portachiavi lento |

Trovati e corretti in questa fase:
- **lo stash dell'albero intero cancellava per sempre i file di una cartella ignorata** dove l'ultimo commit ha un
  file, quando il `.gitignore` nomina la cartella stessa (`gen/`, come `build/` o `node_modules/`): nessuna domanda,
  niente nel Cestino (sezione 3.3);
- **un repository clonato al percorso di un file committato** era letto in processo come ` D f` più `?? f/` (git dice
  ` T f`): la domanda del discard contava tre file, due "in repositories that stay" (sezione 3.4);
- le domande del restore, di *Undo Stash Apply* e dei dialoghi dei sottomoduli dicono il rifiuto del Cestino prima
  del clic (sezione 2).

## 2. Il Cestino che rifiuta, detto prima del clic — corretto

La voce di roadmap *Windows: Discard con il Cestino, ciò che resta*: il discard diceva già, prima del clic, quando il
Cestino di Windows non avrebbe tenuto i file (unità senza Cestino, *Remove files immediately*, *NoRecycleFiles*,
capienza); restore, *Undo Stash Apply* e i dialoghi dei sottomoduli no: si scopriva dopo il clic.

Ora:
- **Restore** (*Restore This Version*, *Restore Version Before This Commit*, *Restore Folder as in …*): con il
  Cestino acceso la domanda legge prima che cosa andrebbe nel Cestino (`ops::bin_read`) e, se il Cestino rifiuta, lo
  dice e spegne il pulsante; un file senza modifiche locali non chiede nulla, come prima.
- ***Undo Stash Apply***: la domanda legge il piano e il Cestino insieme (`undo_stash_apply_bin`); il rifiuto spegne
  *Undo Apply*.
- ***Discard Submodule Changes***, ***Deinitialize*** (con *Force*), ***Delete Submodule***: ogni dialogo legge il
  Cestino per ciò che getterebbe (per il discard, con e senza la casella dei non tracciati) e spegne il pulsante con
  la ragione.
- La lettura c'è solo dove il Cestino può rifiutare (Windows, e il Cestino dei test): con il Cestino di macOS e
  Linux, che non rifiuta mai, le domande non leggono nulla in più (sezione 10). Una lettura che fallisce spegne il
  pulsante e lo dice (*Could not check what the Recycle Bin would keep…*).
- Il testo della capienza dice "throw fewer files away at a time" invece di "discard fewer files": vale anche per il
  restore e gli altri.

Test (R11.1): `crates/ctrlgit-core/tests/bin_read.rs` (5), `crates/ctrlgit-ui/src/app/e2e_tests/bin_refusals.rs`
(5: `changes_restore__…`, `stash_undo_apply__…`, `submodule_discard__…`, `submodule_deinit__…`,
`submodule_delete__…`), il test unitario della nota di *Undo Stash Apply*, e il restore di un file in conflitto ora
con il Cestino acceso e spento (`e2e_tests/restore.rs`).

Prova dal vivo: Cestino di `C:` portato da 14 202 MB a 1 MB (`MaxCapacity` del volume, poi rimesso a 14 202 e
controllato), file di 1,6 MB. Rifiuto detto prima del clic e pulsante spento per:

| Azione | Schermata |
| :--- | :--- |
| Discard di un file | `07-cestino-1mb-discard-rifiutato.jpg` |
| *Restore Version Before This Commit* | `08-cestino-1mb-restore-rifiutato.jpg` |
| *Undo Stash Apply* dopo un apply binario in conflitto | `09-cestino-1mb-undo-stash-apply-rifiutato.jpg` |
| *Discard Submodule Changes* | `10-cestino-1mb-submodule-discard-rifiutato.jpg` |
| *Deinitialize* con *Force* (senza *Force* lo blocca già il rifiuto di git) | `11-cestino-1mb-submodule-deinit-rifiutato.jpg` |
| *Delete Submodule* | `12-cestino-1mb-submodule-delete-rifiutato.jpg` |

Con il Cestino rimesso com'era, il discard del sottomodulo e il restore sono passati e i due file da 1,6 MB erano nel
Cestino.

## 3. Il Cestino vero con discard, Hard Reset e stash

### 3.1 Hard Reset — fatto

Una cartella `gen/` (con `more.txt` e `work.txt`) dove il commit ha un file `gen`. La domanda nomina i due file e dice
che `gen/` sta dove git rimette un file e va prima nel Cestino (`01-hard-reset-domanda.jpg`); dopo il reset `gen` è di
nuovo un file e la cartella intera è nel Cestino (`02-hard-reset-dopo.jpg`).

### 3.2 Discard che nomina il file ignorato — fatto

Un file ignorato `d` dove git rimette una cartella `d/`: la domanda lo nomina ("'d' is an ignored file where git puts
back a folder… goes to the Recycle Bin first", `03-discard-file-ignorato.jpg`); dopo, `d/` è tornata e il file `d` è
nel Cestino.

### 3.3 Stash dell'albero intero e pull con autostash — corretto, poi fatto

Il caso del piano dei residui (fase 4): `.gitignore` con `gen/`, il file committato `gen` cancellato, al suo posto la
cartella ignorata `gen/out.log`, e `a.txt` modificato.

**Trovato**: *Stash* della barra (lo stash rapido, `git stash push --include-untracked`) non chiedeva nulla; dopo,
`gen` era di nuovo un file e `gen/out.log` **non c'era più, né nello stash né nel Cestino**. Git 2.56 lo perde allo
stesso modo (prova a mano: `reset --hard`, `stash push`, `stash push -u` con `gen/`, `*.log` o `gen`). La lettura del
guard chiedeva a git le cartelle ignorate con `ls-files --others --ignored --directory`: per una cartella il cui nome è
nell'indice git non lista nulla (`index_name_is_other`), quindi con un `.gitignore` che nomina la cartella stessa la
domanda non partiva. Con `*.log` la domanda c'era già (il caso dei test).

**Corretto**: per una cartella che sta dove l'indice ha un file la lettura elenca i file ignorati uno per uno
(`what_the_stash_would_delete`, `ops/working_tree_guard.rs`): solo una cartella di mezzo costa il processo in più.
Test `git_autostash.rs::stash_save__an_ignored_folder_its_gitignore_names_where_the_commit_has_a_file_is_asked_about`
(con `x/` e `x`: rosso prima, verde dopo). Lo stesso giro ora rifiuta anche il checkout con autostash con quella
cartella di mezzo, come faceva già con `*.log`.

Dopo la correzione, dal vivo:
- *Stash* della barra: *Stash Would Delete Files* nomina `gen/out.log` e il Cestino (`16-stash-cartella-ignorata-domanda.jpg`);
  *Stash Anyway* mette la cartella `gen` nel Cestino, lo stash si fa, `gen` torna file (`17-…-dopo.jpg`);
- pull con `pull.rebase=true` e `rebase.autoStash=true`: *Autostash Would Delete Files* nomina `gen/out.log`
  (`18-pull-autostash-domanda.jpg`); *Stash Anyway* la mette nel Cestino, il pull riesce, le modifiche tornano
  (`19-pull-autostash-dopo.jpg`). Questa domanda c'era già prima della correzione.

### 3.4 Un repository clonato al percorso di un file committato — corretto, poi fatto

Il caso della fase 6 dei residui: il file committato `f` cancellato e al suo posto un clone con un commit, più `a.txt`
modificato.

**Trovato**: la domanda del discard diceva "3 file(s), 2 of them in repositories that stay". La lettura in processo
(gitoxide) dava ` D f` e `?? f/`; git dice ` T f` e non lista mai `f/` (il nome è nell'indice).

**Corretto** (`git::inproc::status_porcelain`): un file dell'indice dove ora sta un repository è un cambio di tipo,
` T`, quando l'HEAD del repository risolve (`check_removed` di git), altrimenti ` D`; un `p/` non tracciato il cui nome
`p` è nell'indice non è mai listato. La camminata dei non tracciati dice già quali cartelle sono repository: nessuna
sonda in più nel caso normale; con `status.showUntrackedFiles=no` un controllo del `.git` per file cancellato. Test:
`inproc_vs_cli.rs` (repository con e senza commit, cartella normale, ogni valore di `showUntrackedFiles`, confronto con
git) e `discard_nested_repositories.rs::changes_discard__a_repository_cloned_where_a_file_was_stays_and_is_counted_once`.

Dopo la correzione, dal vivo: "2 file(s), 1 of them in repositories that stay", con la nota "'f/' is a Git repository
and stays" (`04-clone-al-posto-di-un-file-discard.jpg`); il discard mette `a.txt` nel Cestino e tiene `f` (` T f`).
*Hard Reset* rifiutato prima del clic (`05-…-hard-reset.jpg`); lo stash dice *Stash Can't Run* con *Stash Anyway*
spento (`06-…-stash.jpg`). La riga `f` mostra il diff del cambio di tipo, "-committed file f" e "+Subproject commit"
(`22-clone-al-posto-di-un-file-riga-e-menu.jpg`): *Discard Hunk* sulla parte del file fallisce con l'errore di git e
lascia il repository com'è, *Stage Hunk* mette in stage la cancellazione del file (provato con un test temporaneo).
Che la parte di testo di un cambio di tipo resti selezionabile è una scelta già presa (M24 della review 2026-11-25).

### 3.5 Conflitti nel Cestino — fatto

Merge con conflitti, `core.symlinks=false`:
- *Combine* della barra del merge tool a 1920 px, con e senza il pannello laterale (`13-merge-tool-combine-1920.jpg`);
- *Keep base version* su `c.txt` risolto a mano: `c.txt` com'era è nel Cestino, la barra lo dice (`14-keep-base-nel-cestino.jpg`);
- *Restart Conflicts* → *Put markers back* dopo un *Combine*: i marcatori tornano e il file com'era è nel Cestino;
- il link `l` scritto come file e modificato a mano, poi *Keep base version*: indice `120000 l` a stage 0, il file dice
  il target, la modifica a mano (20 B) è nel Cestino;
- il binario `b.bin` modificato a mano, poi *Use incoming version*: `b.bin` com'era (4 000 B) nel Cestino
  (`15-use-incoming-binario-nel-cestino.jpg`); *Use current version* su un binario non toccato non mette nulla nel
  Cestino.

*Restart Conflicts* si offre dopo una modifica o uno stage fatti nell'app, non dopo una modifica a mano sul disco:
è ciò che dice la scheda (`conflicts_restartable`). *Use current/incoming version* ci sono solo per i file binari.

### 3.6 Restore di più file, Cestino acceso e spento — fatto

Compare `HEAD~1` → `HEAD`, menu della cartella `dir`, *Restore Folder as in 'HEAD~1' (3 files)*, con lavoro non salvato
in due dei tre file:
- Cestino acceso: la domanda dice il Cestino (`20-restore-cartella-domanda.jpg`); i tre file tornano, in stage, e nel
  Cestino vanno solo i due con lavoro;
- Cestino spento (*Settings → General → Move discarded files to the Recycle Bin*): la domanda dice "This cannot be
  undone" (`21-restore-cartella-cestino-spento.jpg`); i file tornano e nel Cestino non va nulla.

## 4. Le correzioni delle review 2026-11-25, 2026-11-26 e 2026-12-01

| Prova | Esito |
| :--- | :--- |
| Conteggio "N file(s), M of them in repositories that stay" e pulsante spento sui soli file di un repository tenuto | fatto, dopo la correzione della 3.4 |
| *Combine* del merge tool a 1920 px | fatto (3.5) |
| Restore di più file a Cestino acceso e spento | fatto (3.6) |
| *Stage all* con 600 sottomoduli nascosti (`ignore = all`) dai percorsi lunghi, tutti spostati | fatto: un solo `git add -- :(literal)readme.txt`, nessun sottomodulo in stage |
| *Discard all* nello stesso repository | fatto: `git restore --no-recurse-submodules --worktree -- .`, `readme.txt` nel Cestino, i 600 sottomoduli restano dove sono |
| *Cancel* durante un job dei sottomoduli (*Update All Submodules* su 600) | fatto: fermato dopo 23 aggiornati, 577 com'erano, nessun processo git rimasto, nessun `index.lock`; la barra dice *Submodule update cancelled* (`23-sottomoduli-600-update-annullato.jpg`) |
| Il kill del lanciatore `git.exe` dopo 10 s del controllo di fiducia (review 2026-12-01), con un `include.path` su una condivisione UNC che non risponde (`\\10.255.255.1\share\cfg`) | fatto: dalla sessione SSH `git config --list --includes` da solo aspetta oltre 15 s; il controllo di fiducia (`trust::commands_run_by`, con un test temporaneo, poi tolto) ferma git a 10,0 s e dice *settings = (could not be read)*, cioè chiede la fiducia; dopo, nessun `git.exe` resta sul nodo. Copre anche il ripiego `git ls-files` del repository SHA-256, che passa per la stessa funzione. Nella sessione del desktop git risponde subito (Windows lì non aspetta la condivisione): la finestra apre *Trust This Repository?* con `include.path \\10.255.255.1\share\cfg` in pochi secondi |
| Pannello e menu dei sottomoduli e dei repository annidati | fatto: i menu e i dialoghi dei sottomoduli (sezione 2), la riga del repository clonato al posto di un file con il suo menu (3.4) |

Il repository dei 600 sottomoduli: un sottomodulo copiato 600 volte in
`modules/this-is-a-deliberately-long-folder-name-to-push-the-command-line-past-its-limit/sub-NNN` (i percorsi insieme
superano di molto i 32 767 caratteri di una riga di comando di Windows), `.gitmodules` con `ignore = all`, ogni
sottomodulo un commit avanti rispetto all'indice. Git a mano: `git submodule update --init --recursive` impiega 20 s
prima del primo checkout e 212 s in tutto.

## 5. Aggiornamento dell'installer — fatto

Sul nodo non c'era nessuna installazione di CtrlGit (controllato prima). Installazione per l'utente
(`/CURRENTUSER`, silenziosa):

| Passo | Voci di Explorer (`HKCU\Software\Classes\Directory\shell\CtrlGit` e `…\Background\shell\CtrlGit`) | Altro |
| :--- | :--- | :--- |
| 0.32.0 dalla release (SHA-256 controllato con `SHA256SUMS.txt`) | presenti, `"…\Programs\CtrlGit\ctrlgit.exe" "%1"` e `"%V"` | chiave di disinstallazione, task `explorermenu`, link nel menu Start |
| Aggiornamento al setup di questo albero (`win.sh package --dry-run`) con `/MERGETASKS="!explorermenu"` | **tolte** | `ctrlgit.exe` è quello del pacchetto (hash uguale), task vuoti |
| Di nuovo con `/MERGETASKS="explorermenu"` | rimesse | — |
| Disinstallazione (`unins000.exe /VERYSILENT`) | tolte | cartella, chiave e link tolti |

La versione nel `Cargo.toml` è ancora 0.32.0: l'aggiornamento è da 0.32.0 a questo albero con lo stesso numero, che
per l'installer è comunque un aggiornamento (stesso `AppId`).

## 6. Scala al 125% e al 150% — fatto

La scala dell'utente cambiata nel registro (`HKCU\Control Panel\Desktop`: `LogPixels` 120 e poi 144,
`Win8DpiScaling` 1), con un riavvio del nodo per ciascuna (dopo un logoff Windows non rientra da solo: il riavvio
l'ha scelto Matteo), poi rimessa com'era (`LogPixels` assente, `Win8DpiScaling` 0) con un ultimo riavvio, e
controllata. Ciò che restava dalla verifica del 02/12/2026 (icone e prima schermata erano già fatte):

| Prova | 125% | 150% |
| :--- | :--- | :--- |
| Edit mode di un file dal diff (la matita), *Editing*, scroll con la rotella, `Ctrl+F` ("2 of 16") | fatto (`24-scala-125-edit-ctrl-f.jpg`) | fatto (`26-scala-150-edit-ctrl-f.jpg`) |
| Anteprima del README (testo, tabella, SVG) dopo un passo di zoom (`+` della barra di stato, 110%) | nitida (`25-scala-125-anteprima-zoom-110.jpg`) | nitida (`27-scala-150-anteprima-zoom-110.jpg`) |

Visti, senza difetti di funzione: al 125% la barra stretta del diff nasconde la scritta *Working Tree*; al 150% la
barra va su due righe e *Stage File*/*Discard File* escono dalla barra (restano nei menu e nella lista). Il bottone
dell'intestazione *Unstaged* si chiama *Discard all* nel layout del grafo e *Discard* in quello con l'anteprima (la
scritta si accorcia con lo spazio): una nota per la review mirata della fase 10.

Non provato: *Create Pull Request* alla finestra minima con un rifiuto lungo del server (M28): serve un server che
rifiuti, cioè un account vero o un remote di rete, che il desk agent non usa per scelta (sezione 9).

## 7. Gestione credenziali — fatto il portachiavi

Come deciso da Matteo: solo il portachiavi, con un token finto. *Settings → Cloud & Forge Integrations*, scheda
*GitHub*, token `ghp_…` inventato:
- incollato e uscito da *Settings*: un processo nuovo, con una cartella di configurazione nuova (senza
  `config.json` di prima), mostra *Configured* e il token: viene dal Credential Manager di Windows (servizio
  `CtrlGit`, voce `forge:github.com`);
- *Test Connection*: "GitHub.com: the server did not accept the token (HTTP 401). Check that it is valid, not
  expired and has the scopes it needs. The server said: Bad credentials." (`28-credenziali-token-finto-test-connection.jpg`),
  nessun blocco;
- *Clear Token…*: la domanda in linea (*Clear the saved token? It is not revoked on GitHub.com…*), *Clear Token*;
  un processo nuovo dice *No token set*. La voce indice `settings:saved` si cancella quando la lista è vuota
  (`secrets::write_list`).

`cmdkey /list` dalla sessione SSH dice sempre *NONE*, anche con il token salvato (lì il vault dell'utente non è
aperto): il controllo che non resti nulla è quello dell'app, che rilegge il portachiavi in un processo nuovo.

Non provato: *Create Pull Request* e la sezione PULL REQUESTS con il portachiavi lento o bloccato. Servono un
account di prova (le PR vere sono state provate nella fase 7 su Linux) e un portachiavi che non risponde, che sul
nodo non si ottiene senza toccare il servizio di sistema; resta in roadmap.

## 8. Annotato in roadmap

Trovati qui, non corretti in questa fase (non sono del criterio 4 o toccano altre aree):
- **Un repository con 600 sottomoduli si apre in 25–30 s su Windows** (`git status` 0,9 s): all'apertura partono circa
  1 800 processi git, tre per sottomodulo (`config --list --show-scope --includes` del controllo di fiducia,
  `rev-parse` e `rev-list` per i commit avanti e indietro della sidebar), e la finestra resta su *Loading* fino alla
  fine. Va contro la regola dei repository grandi (*Alta priorità*).
- ***Update All Submodules* annullato** dice solo *Submodule update cancelled*, non quanti ne ha aggiornati (la
  sidebar lo mostra); l'annullamento a metà di un solo sottomodulo nomina già ciò che lascia.
- **La console conta come errore** la risposta negativa di `git rm -q -n` (aprire i dialoghi dei sottomoduli,
  `deinit_needs_force`: "Success (exit 1)" ma ⚠1 rosso nella barra) e lo stderr di un comando annullato.
- **Un esito parziale in verde**: il discard che tiene `f/` dice "Discarded the other changes …" con il colore del
  successo.
- **"(1 file(s))"**: la domanda di *Discard All Unstaged Changes* scrive "changes (1 file(s))?".
- ***Discard Hunk* sulla parte di file del cambio di tipo** riporta l'errore grezzo di git ("unable to write file 'f'
  mode 100644: Directory not empty").

## 9. Non provato, e perché

- **Windows 10**: nessuna macchina (decisione di Matteo del 15/12/2026; la voce resta in roadmap).
- **W7 della review 2026-11-25**, un clic del tasto indietro di un mouse vero fa un passo solo: il desk agent inietta
  la tastiera e i tasti sinistro e destro, non i tasti laterali; va fatto a mano su un desktop vero.
- ***Create Pull Request* alla finestra minima con un rifiuto lungo del server** (M28) e **le PR con il portachiavi
  lento o bloccato**: servono un server vero che rifiuti (il desk agent non usa remote di rete, per scelta) e un
  portachiavi che non risponde.
- **Una cartella del percorso scambiata con un link tra il controllo e l'apertura** (review 2026-11-26): su Windows il
  link è ancora seguito, come dice la voce; è un limite noto, non una correzione da provare.
- **Un volume montato in una cartella e il criterio *RecycleBinSize*** del Cestino: sul nodo non c'è un volume così,
  e il criterio è di dominio; la voce del Cestino in roadmap lo dice.
- ***Open in Diff Tool* con il merge tool esterno** (piano UI del 17/11/2026): non del criterio 4, resta nella sua
  voce.

## 10. Contro-revisione

Un revisore indipendente (subagente, sola lettura, con un binario suo che confronta la lettura in processo con
`git status --porcelain=v1 -z` in repository temporanei) ha trovato sei punti, tutti corretti:
1. **regressione**: un file cancellato dall'indice (`git rm f`) con un repository al suo posto perdeva la riga
   `?? f/`, perché il nome era cercato anche fra le cancellazioni in stage; ora solo nell'indice, come fa git
   (`index_name_is_other`). Test: `inproc_vs_cli.rs::working_tree_status_matches_git`;
2. un repository **ignorato** al posto di un file restava ` D f` (git: ` T f`, `check_removed` non guarda le regole
   di esclusione), e con i non tracciati nascosti diventava ` T`: ora ogni file cancellato è guardato una volta, in
   tutti e due i modi. Stesso test;
3. i dialoghi dei sottomoduli e il restore leggevano il Cestino anche su Linux e macOS, dove il Cestino non rifiuta
   mai (da 2 a 11 processi git per *Discard Submodule Changes*): ora la lettura c'è solo dove il Cestino può
   rifiutare (`trash::the_bin_may_refuse`: Windows e il Cestino dei test), e il discard del sottomodulo la ricava
   dalla lettura che il dialogo ha già fatto (`ops::submodule_discard_bin`), senza rileggerla due volte;
4. una lettura del Cestino fallita valeva "il Cestino li tiene" (pulsante acceso, nessuna nota); per *Undo Stash
   Apply* invece impediva alla domanda di aprirsi: ora in tutti e due i casi dice *Could not check what the Recycle
   Bin would keep…* e spegne il pulsante (`BinRead::not_checked`). Test:
   `bin_read.rs::submodule_deinit__a_bin_read_that_fails_says_so_and_promises_nothing`;
5. con i non tracciati nascosti, una sonda per file cancellato: ora una per cartella mancante, poi una per file solo
   dove la cartella c'è;
6. le due regole di git (`index_name_is_other`, `check_removed`) scritte nella skill `git-semantics` (R8.3).

Una seconda contro-revisione, sulle correzioni (38 casi confrontati con git), non ha trovato bloccanti; corretti:
- un link simbolico in una cartella sopra il file faceva leggere ` T` dove git dice ` D` (`has_symlink_leading_path`):
  ora ogni cartella sopra è guardata una volta, e un link vale "rimosso". Nello stesso test anche il repository con
  il nome in altre lettere (`F` dove l'indice ha `f`), che la suite Windows prova su un file system senza maiuscole;
- dopo una lettura fallita i dialoghi dei sottomoduli dicevano "the Recycle Bin would not keep": ora dicono che non
  si è potuto controllare (`BinRead::not_checked`, test `submodules.rs::submodule_delete__a_bin_read_that_failed_is_said_as_not_checked`);
- due commenti di documentazione fuori posto e la scheda del restore che nominava la funzione sbagliata.

In roadmap (*Bassa priorità*, con le piccole cose di questa fase): un sottomodulo sostituito da un file letto anche
come `?? sub`, di gitoxide, già prima di questa fase.

Le prove nella finestra vera sono state fatte prima di queste correzioni: su Windows le domande leggono il Cestino
come prima; le correzioni sono coperte dai test e dalle suite finali (Linux e Windows) sull'albero del commit.

Il controllo del Cestino per pezzi di *Delete Submodule* con il clone (lavoro e clone controllati insieme solo dalla
lettura, non dall'esecuzione) è già nella voce del Cestino in roadmap.

## 11. Pulizia del nodo

Controllato alla fine, dalla sessione SSH:
- **Cestino**: tolti i 14 elementi venuti da `target\fase8\` (letti dai file `$I` del Cestino dell'utente,
  confrontando il percorso d'origine); gli altri 16 elementi, non di questa fase, lasciati; `MaxCapacity` di `C:` a
  14 202 MB, com'era;
- **scala**: `LogPixels` assente e `Win8DpiScaling` 0, com'erano, dopo l'ultimo riavvio;
- **installazione**: nessuna cartella `%LOCALAPPDATA%\Programs\CtrlGit`, nessuna chiave di disinstallazione, nessuna
  voce di Explorer;
- **credenziali**: il token finto tolto con *Clear Token* e controllato da un processo nuovo (sezione 7);
- **cartelle di prova**: `target\fase8\` (repository, script, i setup dell'installer) cancellata; il test temporaneo
  della sonda UNC tolto prima del commit;
- **processi**: nessun `ctrlgit.exe` e nessun `git.exe` rimasti.

Resta sul nodo `dist\dry-run\` del pacchetto di prova, come dopo ogni `win.sh package --dry-run`: è di `win.sh`.
