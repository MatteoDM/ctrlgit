# Roadmap: cosa resta da fare

L'unico posto per le voci aperte di CtrlGit. Quello che è fatto sta nel `CHANGELOG.md`; le
revisioni e i piani chiusi, con il dettaglio di ogni correzione, sono in
[`docs/reviews/`](reviews/README.md).

Come si tiene: una voce fatta si toglie da qui e va nel `CHANGELOG.md`; una voce nuova entra
nella sezione giusta, in ordine di utilità. Aggiornata al 2026-11-18 (le verifiche della review
2026-11-16 mai fatte, rimaste solo nella sua sezione 13; i punti rimasti aperti della review
2026-11-18, con la sua fase 13).

Sedici voci piccole delle sezioni 1 e 4 sono nel piano
[`reviews/PIANO_CORREZIONI_PICCOLE_2026-11-18.md`](reviews/PIANO_CORREZIONI_PICCOLE_2026-11-18.md), da fare dopo
la release: restano qui finché la loro fase non le chiude.

## 1. Funzionalità

**Come è stato fatto l'elenco** (2026-11-14, su v0.21.0): l'inventario di ciò che CtrlGit ha
(i circa 100 comandi della palette, le circa 210 funzioni pubbliche di `ctrlgit-core::ops`, le voci dei menu
di commit, file, branch e sidebar, le impostazioni di `AppConfig`) è stato confrontato con circa
110 funzioni di GitKraken, Fork, Sublime Merge, Tower, SmartGit, GitHub Desktop, VS Code con
GitLens e lazygit. Ogni voce qui sotto è stata cercata nel codice e nel `CHANGELOG.md` e non c'è.
Tra parentesi, i client che ce l'hanno.

### Alta priorità

Le tre voci di questa sezione (Bitbucket nelle PR e nella CI, creare la PR nell'app, status in
process sui repository enormi) sono fatte con il piano
[`reviews/PIANO_BITBUCKET_PR_REPO_ENORMI.md`](reviews/PIANO_BITBUCKET_PR_REPO_ENORMI.md) e stanno
nel `CHANGELOG.md`. Quello che il piano ha lasciato aperto è qui sotto e nella sezione 2.

Piano chiuso il 17/11/2026: 22 punti di interfaccia segnalati da Matteo (sidebar Repositories, edit mode, switch,
strumenti esterni, PR e AI configurabili, posizione e selezione del grafo, copia in Compare, anteprima Markdown con
Mermaid, icone dei file), tutti fatti in sette fasi, in
[`reviews/PIANO_UI_2026-11-17.md`](reviews/PIANO_UI_2026-11-17.md). Quello che ha lasciato aperto:
- [ ] **Prova dal vivo su Windows e macOS** delle sette fasi: lì sono passati solo clippy e i test di Linux (scala
  dello schermo 125%/150% per l'edit mode e le icone; antivirus per il rilevamento degli strumenti esterni).
- [ ] **Un test instabile sotto carico**, che da solo passa: `e2e_a_branch_tracking_the_main_line_is_published_under_its_own_name`
  (fase 2). L'altro, `e2e_ci_statuses_survive_a_first_visit_to_another_repository`, falliva perché il `gh` vero
  scriveva nella cartella del test dopo la fine: corretto con B20 della review 2026-11-18 (fase 11).
- [ ] **Anteprima Markdown**: un file di diversi MB compare dopo circa 430 ms (5 MB, letto in background): mostrare
  subito l'inizio e colorare i blocchi di codice solo quando entrano in vista; `Ctrl+A` nell'anteprima; la voce in
  Compare; le immagini remote a richiesta (oggi mai scaricate). Solo se servono davvero.
- [ ] **Mermaid**: i tipi oltre i 10 inclusi (mindmap, C4, sankey…) restano codice; merman pesa circa 25 MB nel
  binario release.
- [ ] **Icone dei file**: il salto a un file in Compare è passato da 4,2–4,6 a 4,7 ms nel benchmark, forse rumore:
  da rimisurare.

### Media priorità

- [ ] **Pull request spente mentre una lettura è in corso: la lista ricompare** (trovato il
  20/11/2026, fase 2 della revisione vista git). `app/messages.rs` accetta la risposta della
  lettura delle PR anche dopo lo spegnimento, e riempie di nuovo la lista appena svuotata.
  Correzione proposta: un'epoca delle letture che lo spegnimento incrementa, e le risposte
  vecchie scartate. È anche la causa di
  `e2e_pull_requests_off_send_nothing_and_load_only_when_asked` instabile sotto carico (4 su 10 a
  `97fee7c`, carico 11–19): il test spegne quando il server ha ricevuto la terza richiesta, non
  quando l'app ha la risposta.

- [ ] **Discard di un sottomodulo a un altro commit non lo rimette al commit registrato**
  (`GIT_SEMANTICS_AUDIT.md`, 42; fase 3 della revisione vista git, 20/11/2026). git esce con 0
  e non fa nulla (anche `checkout -- .` di *Discard all*); dalla fase 3 CtrlGit lo dice e
  rimanda a *Discard Submodule Changes*. Decidere se Discard debba farlo da solo (cosa fanno VS
  Code, GitKraken, Fork).

Repository enormi (dal piano Bitbucket, PR e repository enormi):
- [x] **Client fsmonitor in process**: chiuso il 21/11/2026. La fase 5 della revisione vista git
  (`REVISIONE_VISTA_GIT_2026-11-20.md` sezione 6.3) ha misurato su Windows che il monitor non
  accelera `git status` (lo fa `core.fscache`): parlare con il suo daemon non servirebbe. Quello
  che rallenta il refresh è la lettura in-process, due volte più lenta di `git status`: se ne
  decide nella fase 7 di quella revisione, con i numeri del PC aziendale.
- [ ] **Storia molto lunga** (piano [`reviews/PIANO_CARICAMENTO_STORIA.md`](reviews/PIANO_CARICAMENTO_STORIA.md)):
  il caricamento fino in fondo al kernel è passato da 261 s a 54 s (nel `CHANGELOG.md`). Restano: provare il
  walker di gix per un ordine nativo «figli prima dei genitori» (apertura sul kernel con e senza commit-graph
  sotto circa mezzo secondo), cercare chi lancia i `git log --no-walk %G?` (516 in una corsa di 700 000 righe) e
  il percorso con git, dove ogni pagina è `git log --skip=N` (566 ms a N = 1 000 000).

Pull request e CI (dallo stesso piano):
- [ ] PR da un fork su Azure DevOps (serve `forkSource` con l'id del repository); oggi rimanda a
  *Open on Web*. Template di Azure per branch con `/` nel nome (`release/1.0`).
- [ ] Fork della testa su un altro host o servizio come `head_repo`; scelta esplicita del remoto
  di destinazione nella finestra *Create Pull Request*.
- [ ] Gli scope di un token GitHub classico detti prima dell'invio (header `X-OAuth-Scopes`, che
  `curl_request` non restituisce: `%header{}` di curl 7.84+).
- [ ] Un remoto Bitbucket Data Center via SSH senza account: l'API si cerca su `https://host`
  senza porta né path, che dall'URL SSH non si sanno.
- [ ] Aprire la build esterna (Jenkins, Bamboo) dal segno della CI invece della pagina del commit:
  scelta da fare per tutti i servizi insieme.
- [ ] **Un portachiavi che non risponde** (review 2026-11-18, fase 10): su Linux senza Secret
  Service *Create Pull Request* resta su "Reading the commits and the account…" e la sezione PULL
  REQUESTS non risponde mai (`ctrlgit-read-pu`, `ctrlgit-pull-re` e `ctrlgit-ci-stat` aspettano
  `ctrlgit-secrets`). Un limite di tempo sulla lettura del token, poi "senza token".

Sicurezza e flusso:
- [ ] **Una sola finestra**: `ctrlgit <cartella>` (e *Open in CtrlGit* di Esplora risorse) con
  CtrlGit già aperto apre una seconda finestra, che riprende le schede dalle stesse impostazioni;
  Fork e GitKraken aprono la cartella in una scheda della finestra aperta (serve un canale tra i
  processi: named pipe o socket).
- [ ] **Diff tool di git che è un file batch** (review 2026-11-18, fase 12): un
  `difftool.<nome>.path` o `.cmd` che punta a un `.bat`/`.cmd` parte ancora dalla shell di git,
  che non mette le virgolette per `cmd.exe`: un nome di file con `&` diventa un comando, come da
  riga di comando. Corretto (W1) solo per gli strumenti di *Settings*, che passano dal launcher
  `ctrlgit --launch-diff-tool`. Il `vscode` di git usa lo script `code` (sh), non `code.cmd`:
  dedotto sicuro, non provato.

### Bassa priorità

- [ ] Testi con decine di spazi in mezzo (trovato dalla fase 6 della revisione della vista di
  git, 21/11/2026): una continuazione `\` di fine riga persa in `git/status_choice.rs:211` (il
  `log::warn!` del disaccordo), `app/prompt_modal.rs:2843` (la conferma *Deinitialize
  submodule*) e `modals/clone_repo.rs:862` e `902` (due tooltip del clone). Cercarne altri con
  una regex sulle stringhe (`[a-z] {10,}[a-z]`).
- [ ] File scritti dentro un sottomodulo da un `submodule update` annullato (fase 6, caso 46): la
  lista del repository non li vede (`--ignore-submodules=dirty`), quindi il messaggio resta
  "cancelled"; li segnala solo l'icona del sottomodulo al refresh dopo.
- [ ] Layout a scala 150% (review 2026-11-16, W2): con lo zoom dell'app al 150% e la finestra
  larga 800 px i pannelli si sovrappongono (inspector tagliato sui due lati) e in *Settings* il
  testo a destra è tagliato. Provato solo con lo zoom dell'app, non con la scala di Windows.
- [ ] *Conflict Preview* sotto la dimensione minima (review 2026-11-16, W21): a 400×300
  (ottenibile solo con `MoveWindow`) esce in alto e in basso, pulsanti compresi.
- [ ] Conteggio del menu *Restore* di una cartella con un rename (review 2026-11-16, B38): conta
  3 file, la conferma 4, perché non conta i due nomi del rename.
- [ ] Rami impilati detti prima del rebase (review 2026-11-16, B20): oggi la barra di stato
  nomina i rami spostati da `--update-refs` dopo il rebase. Dirlo prima chiede di leggere i rami
  sui commit da riapplicare (un processo git in più a ogni rebase), sul thread del rebase.
- [ ] Sonde che falliscono contate come errori (review 2026-11-18, fuori ambito): aprire *Settings →
  Cloud & Forge Integrations* lancia `git credential-manager --version`, e il suo fallimento atteso
  accende l'avviso rosso "⚠ 1" sul pulsante *Git Console*.
- [ ] Token usato come nome utente nell'URL (review 2026-11-18, fuori ambito):
  `without_url_password` nasconde `user:pass@` ma non `https://ghp_…@github.com/…` nella traccia
  della console.
- [ ] *Edit: Find* nella palette (review 2026-11-18, B6): la fase 6 ha aggiunto i comandi `File:`
  per *Edit in CtrlGit* e *Open in \<editor\>*, non quello della ricerca nel file mostrato.
- [ ] Anteprima Markdown (review 2026-11-18, fase 9): la barra orizzontale di una tabella larga è
  sotto la sua ultima riga, e in una tabella più alta della vista si scorre di lato solo con
  `Shift` e la rotella o un trackpad; `Space` / `Shift+Space` e `←` / `→` per una tabella larga
  non ci sono (non chiesti).
- [ ] Barra di ricerca nelle viste in sola lettura (review 2026-11-18, fase 10): in diff, blame e
  merge tool un'occorrenza sulla prima riga, in una vista stretta, resta sotto la barra; lo spazio
  sopra la prima riga c'è solo nell'editor (M25).
- [ ] Prestazioni (review 2026-11-18, sezione 9): una riga di tabella larga dell'anteprima
  impagina tutte le sue celle al primo frame in cui entra in vista (salto a un titolo 2,1 ms di
  mediana su 60 tabelle da 24 colonne, contro 0,7): impaginare solo le colonne vicine alla vista.
  L'editor dei conflitti resta 0,15–0,2 ms sopra `a5881d7`, metà non attribuita; l'`interact` delle
  diff incorporate in Compare costa 0,03–0,05 ms a frame (da guardare solo se Compare cresce).
- [ ] `ctrlgit-no-hooks-*` in `%TEMP%` (review 2026-11-18, fase 12): su Windows `no_hooks_dir()`
  crea una cartella vuota per processo e non la toglie: una per sessione dell'app, due per suite.
  Toglierla all'uscita, o pulire quelle dei processi che non ci sono più.
- [ ] La conferma in linea di *Reset (Defaults)* resta aperta uscendo da *Settings* con `Esc` e
  si ritrova al ritorno (review 2026-11-18, fase 12; nessun reset fatto).
- [ ] Dopo un `MoveWindow` con un'altezza enorme (1,6 milioni di px, per errore in una prova) la
  finestra non disegna più, anche ridimensionata, e il processo risponde (review 2026-11-18, fase
  12). Nessun panic: il limite della superficie di A10 regge. Non riprodotto con dimensioni
  realistiche.
- [ ] Scorciatoie personalizzabili: oggi *Settings → Shortcuts* è solo un promemoria.
- [ ] Dividere un commit in più commit (GitKraken, lazygit): oggi solo a mano, con *Edit*
  nell'editor del rebase.
- [ ] Controllo ortografico del messaggio di commit.
- [ ] Interfaccia in altre lingue (italiano per primo); tema ad alto contrasto.
- [ ] Pageant su Windows; app OAuth di CtrlGit con device flow per GitHub e GitLab (rimandati
  per scelta: oggi l'accesso dal browser passa da Git Credential Manager).
- [ ] **AI, da ripensare per ultima** (decisione di Matteo, 15/11/2026): spiegare un commit e
  scrivere la descrizione di una PR, ma prima rivedere tutto l'AI di CtrlGit insieme: se i limiti
  di contesto (quanto diff si manda) hanno ancora senso con i modelli di oggi; il controllo dei
  segreti prima dell'invio, che è fondamentale; e la finestra dei conflitti risolti dall'AI, oggi
  poco bella da usare. Nessuna funzione AI nuova finché non è deciso. Gli interruttori (AI accesa o
  spenta, per funzione) e l'avviso prima di ogni invio sono nel piano UI del 17/11/2026, punto 15:
  sono solo il controllo, la revisione resta qui.

Esclusi per scelta (15/11/2026, Matteo): **comandi personalizzati** (i task di VS Code
vorrebbero l'ambiente di VS Code, un'altra dipendenza esterna per poco guadagno); **più
repository insieme** (poco utile, e una vista sempre aggiornata vorrebbe fetch continui e
pesanti); **`git notes` e `git subtree`**. Prima ancora: git-flow, discussione e review delle PR dentro l'app, project management
(Jira, Kanban), funzioni cloud a pagamento (cloud patches, team view di GitKraken).

## 2. Verifiche dal vivo

Quello che i test automatici non vedono e che non si è potuto provare: servono account, token o
sistemi che mancavano. I passi dettagliati sono in
[`reviews/VERIFICHE_MANUALI.md`](reviews/VERIFICHE_MANUALI.md).

- [ ] **Windows: *Discard* con il Cestino su migliaia di file** (piano
  [`reviews/PIANO_CARICAMENTO_STORIA.md`](reviews/PIANO_CARICAMENTO_STORIA.md), sezione 5): *Discard all*
  con *Move discarded files to the Recycle Bin* su un clone con 1 000, 5 000 e 20 000 file modificati; il
  tempo, se il Cestino rifiuta per capienza e con quale messaggio. Su Linux la parte di git e dell'elenco dei
  file è lineare (20 000 file in 2,9 s); il Cestino di Windows (una `IFileOperation`, una voce per file) non
  è mai stato misurato.
- [ ] **Test Connection con un token valido** su GitHub, GitLab e Azure DevOps (soprattutto
  Azure: `_apis/connectionData` senza versione), anche su un Azure DevOps Server.
- [ ] **PR e MR di progetti privati** su GitLab e Azure DevOps: elenco, filtri, checkout.
- [ ] **CLI `glab` e `az`** autenticati: stesso elenco e stesso checkout delle API REST.
- [ ] **Servizi mai provati con un account reale**: Bitbucket.org, Bitbucket Data Center, Azure
  DevOps e Azure DevOps Server, GitHub Enterprise, GitLab Self-Managed (solo server finti).
  Per Azure: creazione con `project.id`, chiavi SSH solo RSA.
- [ ] **PR e CI di Bitbucket, creazione delle PR** (piano Bitbucket, PR e repository enormi): con
  account veri sui 5 servizi la creazione di una PR, la bozza, una PR già aperta, un fork (la
  creazione è provata da Matteo su Linux, il 16/11/2026, su GitHub e GitLab: restano Bitbucket,
  Azure DevOps e i casi *Publish and Create* da `origin/main` e *Cancel* durante il push); su
  Bitbucket Cloud che il consumer OAuth di Git Credential Manager abbia `pullrequest` in lettura e
  scrittura e legga gli statuses, che `/commit/{hash}/statuses` accetti l'hash di 12 caratteri, cosa
  risponde un secondo POST con gli stessi branch; su Data Center il ripiego di
  `/rest/build-status/1.0` e `draft` prima della 8.18; i testi d'errore di GitLab, Data Center e
  Azure presi dalla documentazione.
- [ ] **GitHub con organizzazioni**: il token di Git Credential Manager (`repo gist workflow`,
  senza `read:org`) potrebbe non vederle tutte.
- [ ] **macOS** (CtrlGit.app aperta dal Dock): trova git-lfs e `node` di Homebrew per gli hook;
  `echo $LANG` nel terminale integrato non è vuoto; selettore di cartelle, portachiavi,
  scorciatoie con `Cmd`.
- [ ] **macOS, cartelle sull'icona del Dock e *Apri con*** (filone D, voce 5): con
  `CFBundleDocumentTypes` per `public.folder` (ruolo Viewer, rango Alternate) CtrlGit deve
  comparire per le cartelle senza diventare l'app predefinita del Finder. Da provare su un Mac
  vero: che compaia, e cosa succede all'apertura. winit 0.30 non passa l'Apple Event che nomina la
  cartella (servirebbe un `NSApplicationDelegate` con `application:openURLs:`), quindi l'app si
  apre senza; AppKit potrebbe anche mostrare "impossibile aprire documenti di questo tipo". Poi:
  aprirla davvero (delegate) e il *Servizio del Finder* (`NSServices`), entrambi codice
  Objective-C da provare su un Mac.
- [ ] **Linux, *Apri con → CtrlGit*** (filone D, voce 5): `MimeType=inode/directory` nel
  `.desktop`; da provare su omarchy e su un GNOME che CtrlGit compaia e che i file manager restino
  i predefiniti per le cartelle.
- [ ] **Windows 10**: con *Local SSH agent* e *Ask*, un host mai visto apre il dialogo
  (correzione con `DISPLAY=:0` per l'ssh 8.1 di Windows 10, provata solo su Windows 11). Con
  l'OpenSSH 8.1 anche: un prompt del server che nomina `~/.ssh/…` non riceve la passphrase
  ricordata (review 2026-11-16, W4, M2).
- [ ] **Windows, trascinare una cartella da Explorer con un dialogo aperto** (review 2026-11-16,
  W7): niente cambio di repository, un messaggio nella barra di stato. Il computer-use ha
  Explorer senza trascinamento: va provato a mano.
- [ ] **Windows, aggiornamento dell'installer** (review 2026-11-16, W10 e W18, B8): togliendo il
  task *explorermenu* (*Open in CtrlGit*) in un aggiornamento le voci di Explorer spariscono. Su
  una macchina o una VM di prova, non sull'installazione vera di Matteo.
- [ ] **Windows, *Stop for This Repository*** della manutenzione in background (review
  2026-11-16, W15): con l'Utilità di pianificazione, `maintenance.auto` tolto e l'attività di
  quel repository non più eseguita. Registra attività di sistema: chiedere a Matteo prima.
- [ ] **macOS, *Discard* nel Cestino** (review 2026-11-16, W19, M16): nessun dialogo
  Automazione, anche con migliaia di file.
- [ ] **Windows con l'antivirus aziendale** (review 2026-11-18, W6, W12): scrivere un comando nel
  campo dell'editor di *Settings → External Tools* non ferma la UI (ricerca su un thread), e
  riaprire *Settings* rifà le sonde; refresh completo e status su un repository grande con un file
  aperto nell'editor, tempi contro `a5881d7` (`first_page_kept` della fase 8, un controllo del
  file su disco per refresh della fase 4). Sul PC di sviluppo, senza quell'antivirus, la UI non si
  ferma.
- [ ] **Windows, scala dello schermo al 125% e al 150%** (review 2026-11-18, W14, W15): icone di
  file e cartelle nitide e allineate, anteprima nitida dopo un passo di zoom, *Create Pull
  Request* alla finestra minima con un rifiuto lungo del server, tutto nello schermo (M28).
  Provato solo con lo zoom dell'app al 120%.
- [ ] **Windows, `Shift` + rotella** su una tabella larga dell'anteprima, con un mouse vero
  (review 2026-11-18, W14, M16): con lo `Shift` iniettato da computer-use non si muoveva nulla;
  la rotella orizzontale fa scorrere la tabella.
- [ ] **Windows, `Esc` in un dialogo modale sopra *Settings*** nella finestra vera (review
  2026-11-18, W15, M37): chiude solo il dialogo. Il test e2e passa su Windows; i dialoghi modali
  di *Settings* che si possono aprire senza rischi toccano il portachiavi vero.
- [ ] **Windows, Gestione credenziali** (review 2026-11-18, W16): *Create Pull Request* e la
  sezione PULL REQUESTS rispondono, anche con il portachiavi lento o bloccato. Serve un account
  di prova: `CTRLGIT_CONFIG_DIR` non isola il portachiavi.
- [ ] **Windows, `diff.guitool` con `--gui`** su WinMerge o Beyond Compare (review 2026-11-18,
  W7): gli argomenti sono coperti dai test, gli strumenti non erano installati.
- [ ] **`gh` installato e non autenticato su un host** (review 2026-11-18, M29): l'intestazione
  delle pull request suggerisce `gh auth login` solo senza token e con un 401/403, e mostra
  l'errore REST da solo altrimenti; lo stesso con `glab` vero.
- [ ] **Storia a pagine, casi non provati** (review 2026-11-18, sezione 11): `Reachable` e
  `Ancestry` contro `git merge-base --is-ancestor` su storie lette a pagine; cloni shallow o con
  graft con il lookahead (ogni pagina legge 2 000–10 000 commit in più via `git log`); il
  trascinamento della barra di scorrimento del grafo; reword e rebase di un commit fuori dal
  branch di HEAD (B16) rifiutati in modo pulito.
- [ ] **Altri casi non provati** (review 2026-11-18, sezione 11): una bomba di decodifica vera
  nell'anteprima Markdown (M21); i menu dei file su un submodule e su una selezione multipla.

## 3. Limiti noti

Accettati durante le revisioni, con il motivo. Si riaprono se diventano un problema reale.

- **Nomi di file non UTF-8**: i path sono stringhe UTF-8 in tutto il core. Il file si vede con
  `�` e le azioni sul singolo file danno un messaggio; *Stage All* lo prende.
- **Errori riconosciuti dal testo**: separare `set_error` da `set_status` toccherebbe circa 300
  chiamate.
- **Editor del rebase rifiutato**: il piano modificato non si tiene, l'editor si riapre sui
  commit di adesso.
- **Costi per frame della sidebar e dell'albero dei file**: con 9.399 ref la sidebar visita
  ancora tutte le righe aperte (1,8 ms); con 50.001 file l'albero confronta la lista a ogni
  frame (0,7 ms). La versione completa tocca sezioni, cartelle e drag and drop.
- **Letture al clic sul thread UI**: `file_at_revision`, `commit_message`, i piani di
  cherry-pick e rebase, il reflog, `reword_impact`; il controllo di fiducia all'apertura di un
  repository.
- **Annulla su Windows**: forzato (`taskkill /F`), può lasciare un lock che l'app poi propone di
  togliere.
- **Diff per righe**: CtrlGit usa l'algoritmo di git (`diff.algorithm`), non quello di VS Code.
- **Link a cartelle su Windows** senza modalità sviluppatore: non vengono copiati, il messaggio
  lo dice (la libreria standard di Rust non crea i junction).
- **macOS, hook**: il PATH prende le cartelle di sistema e di Homebrew, non quelle di nvm, mise,
  asdf o `~/.local/bin`.

## 4. Test e infrastruttura

- [ ] **GitHub Actions ferme per la fatturazione.** Finché lo sono: le release si fanno in locale
  (Windows e Linux in Docker), e clippy per Linux va lanciato in Docker `rust:1-trixie` prima di
  ogni release.
- [ ] **Installer macOS**: senza Actions non vengono prodotti, e il binario `ctrlgit` resta fuori
  da clippy per macOS (`mimalloc` vuole un compilatore C per macOS).
- [ ] **Firma del codice**: installer Windows e app macOS non firmati (SmartScreen e Gatekeeper
  avvisano al primo avvio).
- [ ] **Test instabile `inproc_setting`**: in un giro su tre, sotto carico, la lista dei ref
  passa a `git for-each-ref`. Il test ora dice il motivo nel messaggio; la causa va cercata la
  prossima volta che capita.
- [ ] **Test instabile `e2e_repository_management_connects_a_server_and_lists_its_groups`**: con
  altre sessioni che compilano in parallelo è andato in timeout (54 s, limite 30 s) il
  15/11/2026; da solo passa in 10 s. Il limite di 30 s di `wait_until` è stretto sotto carico.
- [ ] **Test instabile `e2e_compare_keeps_the_change_stepped_to_through_the_whole_file`**: con le
  sessioni dei filoni che compilavano è fallito (la modifica raggiunta non era nel mezzo della
  vista) il 15/11/2026; da solo passa in 1–8 s. Dipende dai tempi dei frame sotto carico.
- [ ] **Test casuali nel container Linux**: test di indice, conflitti e patch falliscono a caso,
  diversi a ogni giro (anche prima delle fasi Clone/SSH/Init).
- [ ] **Limite di tempo di `adversarial_markdown_is_read_in_bounded_time`** (review 2026-11-18,
  fase 12): il caso "unterminated fence" colora 488 KB di Rust con syntect, 1,4 s da solo in debug
  e 5,4 s con la suite intera su Windows (limite 5 s). Misurare il parser senza linguaggio, o
  alzare il limite per quel caso.
- [ ] **Test e2e e la macchina** (review 2026-11-18, fase 12): `Driver::open` usa l'editor di
  default `code`, quindi con VS Code installato la barra ha il pulsante *Editor* e va a capo a
  800 px; due test sono stati corretti, gli altri non sono stati cercati. Su Windows
  `CTRLGIT_CONFIG_DIR` non isola il portachiavi (Gestione credenziali).
- [ ] **`exercise_window` alla finestra minima** (review 2026-11-18, fase 11): `Driver::window`
  conta come "dentro" un dialogo anche i controlli della finestra principale che copre; per
  provare tutti i dialoghi a 800×500 servono i controlli presi dall'albero di AccessKit.
- [ ] **Test della passphrase con un percorso lungo** (review 2026-11-18, fase 11):
  `a_passphrase_in_the_keychain_is_checked_before_it_is_saved_and_when_it_is_read_back` fallisce
  quando il percorso della chiave del test passa i 100 byte (ssh lo taglia nella domanda); su
  Windows passa con `C:\Users\white\AppData\Local\Temp`, un nome utente lungo ci arriva. Una
  cartella dal nome più corto, e una guardia che la cancella anche se fallisce.
- [ ] **Test instabile `e2e_every_background_answer_waits_for_the_dialog_on_screen`** (review
  2026-11-18, fase 11): fallito una volta su cinque suite, sotto carico, dopo 30 s; da solo passa
  in 0,3 s.
- [ ] **Avatar nei test e2e** (review 2026-11-18, fase 11): `Driver::open` usa la configurazione
  di default, che scarica gli avatar; non verificato se una suite fa partire `curl` verso
  Gravatar con gli indirizzi `@example.invalid` dei fixture.
- [ ] **Copertura**: `forge.rs` è il file del core più scoperto, `app.rs` in assoluto.
