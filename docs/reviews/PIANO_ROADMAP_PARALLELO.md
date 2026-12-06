# Piano: la roadmap in filoni paralleli

Stato: **concluso il 30/11/2026** (scritto il 15 novembre 2026): i filoni A–D sono fatti e uniti
in `main` il 15/11/2026, rilasciati entro v0.22.0; ciò che la sezione 1 mette *Dopo* è nella
roadmap, escluso lì per scelta di Matteo o già nel `CHANGELOG.md` (ripristino da Compare, `amend!`). Le voci della sezione 1 di `docs/ROADMAP.md`
(media e bassa priorità), divise in filoni che toccano parti diverse del codice, ognuno in una
sessione con il suo worktree e il suo branch. Le tre voci ad alta priorità sono del piano
[`PIANO_BITBUCKET_PR_REPO_ENORMI.md`](PIANO_BITBUCKET_PR_REPO_ENORMI.md), che la sessione
principale finisce su `main` nel frattempo.

## 1. Filoni

| Filone | Voci, in ordine | Dove lavora | Stato |
|---|---|---|---|
| A. Box di commit | `commit.template` → cronologia dei messaggi (↑ / ↓, anche di un commit fallito o annullato) → trailer `Co-authored-by` con gli autori completati | box di commit dell'inspector, `config.rs`, core per leggere template e autori | fatto |
| B. Storia e ricerca | vista first-parent del grafo → cercare nel codice a una revisione (`git grep`) → storia di una riga o funzione (`git log -L`) → `range-diff` | `ops/history.rs`, `graph/`, `app/graph_tab.rs`, `app/compare_view.rs`, letture in process | fatto |
| C. Branch e remoti | upstream senza push (`--set-upstream-to` / `--unset-upstream`) → pulizia dei branch (uniti, *GONE*) → `rebase --update-refs` → anteprima dei conflitti (`merge-tree --write-tree`) → commit sul servizio e link automatici (`#123`, `!45`, chiavi Jira) | `ops/branch.rs`, `ops/replay.rs`, `branch_menu.rs`, `sidebar/`, `forge.rs` (solo URL dei commit) | fatto |
| D. Finestra e sistema | riaprire le schede all'avvio → avviso di nuova versione → cartella trascinata sulla finestra e *Open in CtrlGit* in Esplora risorse → Discard nel cestino | `app/repo_tabs.rs`, `app/latest.rs`, `app/status_bar.rs`, `scripts/package.ps1` e installer, `ops/index.rs`, `ops/undo.rs` | fatto |

Dopo: comandi personalizzati e più repository insieme (toccano menu e sidebar di tutti: da soli),
le voci di bassa priorità (ripristino da Compare, AI, dividere un commit e `amend!`, `git notes`
e `subtree`), test e copertura. Per ultime e da sole, perché toccano tutta la UI: scorciatoie
personalizzabili, poi l'interfaccia in altre lingue. Pageant e le app OAuth restano rimandate per
scelta (roadmap).

## 2. Regole per ogni sessione di filone

- **Una voce = un commit** sul branch del filone, con `verify` verde prima di ciascuno (numeri nel
  commit). Niente push, niente merge su `main`: li fa la sessione principale.
- **Risorse**: tutte le sessioni compilano nella stessa cartella,
  `CARGO_TARGET_DIR=D:/Local_projects/gitardo-app/target`. Cargo la blocca, quindi le
  compilazioni e le suite delle sessioni si mettono in fila: *Blocking waiting for file lock* è
  normale, si aspetta, non si cambia cartella né si fa `cargo clean`. Mentre si lavora solo test
  mirati (`cargo test -p … nome`); la suite completa una volta per voce, prima del commit, con
  `-j 6` per lasciare spazio alle altre. Benchmark in release solo se la voce tocca un percorso
  caldo (skill `performance`).
- **Ogni sessione con i suoi crate** (trovato dal filone A): nella cartella condivisa cargo dà ai
  pacchetti del workspace lo stesso hash in ogni worktree (il percorso è relativo alla radice), e
  una sessione può compilare e testare il codice di un'altra. Ogni comando cargo (check, test,
  clippy, build; per la release `profile.release.package…`) porta un `codegen-units` suo:
  `--config 'profile.dev.package.ctrlgit-core.codegen-units=N'` e lo stesso per `ctrlgit-ui` e
  `ctrlgit`. N: sessione principale 250, filone A 197, B 252, C 253, D 254 (il 251 non si usa:
  l'hanno preso A e B insieme). In `cargo test` i `--config` vanno prima di `--`, altrimenti
  finiscono al binario dei test. Le dipendenze restano condivise.
- **Clippy in una cartella propria** (trovato dal filone B): clippy non genera codice, quindi il
  `codegen-units` non ne cambia l'hash, e due clippy in parallelo si riscrivono l'rmeta di
  `ctrlgit-core` (errori falsi, o lint saltati da un "Fresh"). Ogni sessione fa clippy con
  `CARGO_TARGET_DIR=D:/Local_projects/gitardo-app/target/clippy-<sessione>` (`clippy-main`,
  `clippy-filone-a`, …) e `-j 6`.
- **Worktree**: il tool Bash rifiuta i comandi composti che nominano `git` dentro
  `.claude/worktrees/`: separarli o metterli in uno script.
- **Conflitti attesi** al merge: `CHANGELOG.md`, `docs/USER_GUIDE.md`, `README.md`,
  `docs/ROADMAP.md`, `modals/command_palette.rs`, `app/actions.rs`, `app.rs`. Ogni sessione
  aggiunge in coda alle sezioni e non riordina né riformatta il codice altrui, così si risolvono
  in fretta.
- Ogni voce segue le skill del progetto: `feature-completeness` (palette, prerequisiti detti
  prima, menu), `git-semantics`, `add-git-operation` / `add-setting` dove servono, `write-tests`,
  `performance`, `verify`. Una voce fatta si toglie dalla roadmap e va nel `CHANGELOG.md`.
- Si chiede a Matteo solo ciò che cambia quello che l'utente vede e non ha un precedente chiaro
  nei client professionali; il resto si decide e si scrive nella sezione 3 del filone.

## 3. Decisioni prese

(Ogni filone aggiunge qui "Filone X, voce: …" con la data.)

- Filone C, upstream senza push (15/11/2026): *Set Upstream...* e *Unset Upstream* nel menu
  del branch locale (sidebar e grafo, lo stesso menu) e nella palette per il branch corrente. Il
  branch remoto si sceglie nel secondo passo della palette, come *Take File from Branch…*:
  si cerca per nome e la lista è virtualizzata, quindi regge migliaia di branch remoti; quello
  con lo stesso nome viene per primo, l'upstream attuale è segnato *upstream now*. Solo branch
  remoti (Client B e Client D fanno così; un upstream locale resta possibile con git). *Unset* non
  chiede conferma: non perde lavoro e si rimette in due clic, come in Client B e Client D.
- Filone C, pulizia dei branch (15/11/2026): *Clean Up Branches...* nel menu del titolo della
  sezione LOCAL (che prima non aveva menu) e nella palette. "Uniti" vuol dire uniti nel branch
  corrente (`git branch --merged`, il significato di git), non in un branch scelto come in Client D.
  `main`, `master`, `develop`, `trunk` e il branch di `origin/HEAD` compaiono non spuntati: da un
  feature branch sono "uniti", ma cancellarli sorprenderebbe. Un branch *GONE* non unito (PR
  chiusa con squash) richiede `-D`: si spunta solo dopo la casella esplicita *Also delete the …
  not merged*, che li spunta tutti. I branch di altri worktree sono nominati a parte. Nessuna
  conferma ulteriore: il dialogo con l'elenco è la conferma.
- Filone C, `rebase --update-refs` (15/11/2026): attivo per ogni rebase (menu, trascinamento,
  grafo, palette, editor interattivo) quando `rebase.updateRefs` non è impostato; se è
  impostato decide lui (`false` li lascia fermi). Impostabile in *Settings → Git & Identity*, nel
  repository o globale, come `core.autocrlf`. Niente casella per singolo rebase: Client D e
  Client A non chiedono ogni volta. Il rebase interattivo scrive da sé le righe `update-ref`
  nella todo, perché la sostituisce a quella di git. Con git < 2.38 si comporta come prima,
  senza avviso (il banner di git vecchio c'è già per < 2.35). Registrato come punto 34 di
  `GIT_SEMANTICS_AUDIT.md`.
- Filone C, anteprima dei conflitti (15/11/2026): una voce *Preview Merge and Rebase
  Conflicts...* nei menu dei branch (locali e remoti) che il branch corrente non contiene, e un
  comando di palette con il branch come secondo passo; apre una finestra con merge e rebase e i
  pulsanti *Merge* / *Rebase*. Non si calcola a ogni apertura di menu o ogni drop: costerebbe
  processi git per niente sui PC con antivirus. Il rebase si simula commit per commit
  (`merge-tree --merge-base=<parent>` con alberi, git 2.40), fino ai primi 20 commit (un
  processo l'uno); con git 2.38–2.39 si mostra solo il merge come guida. La versione di git si
  legge dal controllo all'avvio (nessun processo dal menu); prima di 2.38 la voce è grigia con il
  motivo. `merge-tree` che esce con 1 e ha scritto l'albero è una risposta, non un errore, anche
  nella console di git.
- **Filone A, `commit.template`** (15/11/2026): il template si legge con l'identità
  (`Identity::commit_template`, nessun processo git in più; il file solo se configurato, fino a
  64 KB) e riempie il box quando è vuoto, come Client K: all'apertura, dopo ogni commit riuscito,
  togliendo *Amend*. Un template non modificato vale come box vuoto e blocca il commit (*Edit the
  template to commit*), perché git rifiuta un messaggio uguale al template. Con
  `core.commentChar=auto` nessuna riga è un commento (git sceglie un carattere che il testo non
  usa). Un file che non si legge non blocca il commit (CtrlGit passa il messaggio con `-m`): lo
  dice una nota sopra il pulsante, con **Commit Template Settings…**. Impostazione nella pagina
  *Git & Identity*, accanto alla firma; il titolo della palette diventa *Preferences: Git
  Identity, Commit Signing and Template*.
- **Filone A, target condiviso** (15/11/2026): i pacchetti del workspace hanno lo stesso hash in
  ogni worktree, quindi una sessione può compilare e testare il codice di un'altra. Il filone A
  compila con `--config 'profile.dev.package.<pacchetto>.codegen-units=251'` per i tre pacchetti
  (prima di `--`), che separa solo i loro artefatti; nota nella cartella condivisa delle sessioni.
- **Filone A, cronologia dei messaggi** (15/11/2026): un file a sé, `commit-messages.json` accanto
  a `config.json`, non un'impostazione: è un dato scritto a ogni commit, può contenere testo
  riservato e non deve finire nell'export delle impostazioni. Per repository (la radice del
  working tree, quindi ogni worktree ha la sua), il più recente prima, un messaggio ripetuto
  sale invece di comparire due volte; 64 KB per repository e 1 MB in tutto, via i più vecchi.
  Letto una volta all'avvio, scritto da un thread suo (solo la copia più recente) dopo ogni
  commit chiesto, mai nel frame. Il messaggio si salva quando si chiede il commit, prima di git:
  così ci sono anche quelli rifiutati da un hook o annullati. ↑ / ↓ solo nel summary (una riga,
  dove le frecce non servono ad altro), come Client K; nella descrizione restano per muoversi tra
  le righe. Menu con il pulsante orologio accanto ad *Amend* (con *Clear History*) e il comando
  *Git: Use a Previous Commit Message…* con il secondo passo della palette.
- Filone B, vista first-parent (15/11/2026): `--first-parent` si applica ai punti di partenza
  che il grafo ha già (tutti i ref, *Solo*, i ref nascosti), come `git log --first-parent --all`
  e gitk: con tutti i branch si vede anche la linea propria di un branch non ancora unito; con
  *Solo* sul ramo principale resta solo quella. La scelta è per repository
  (`ctrlgit.graph.firstParent`, come `ctrlgit.graph.hiddenRefs`), dal menu *View* e dalla
  palette, con una barra sopra il grafo mentre è attiva. I merge restano disegnati come merge, senza
  linea verso il secondo genitore (non letto); `parents` della riga resta completo (`%P` lo
  stampa così). La ricerca per messaggio cerca in tutta la storia; il filtro per percorso segue
  i primi genitori.
- Filone B, build (15/11/2026): con la `target` condivisa cargo usa per `ctrlgit-core` /
  `ctrlgit-ui` lo stesso hash in ogni worktree e può linkare il codice di un'altra sessione
  (visto qui). Il filone B compila con `--config profile.<dev|release>.package.<crate>.codegen-units=251`
  sui tre crate del workspace: stessa cartella, nomi suoi. Nota per tutte le sessioni nelle note
  condivise (`target-condivisa-collisione.md`).
- Filone C, commit sul servizio e link automatici (15/11/2026): *Open Commit on <servizio>* e
  *Copy Commit Link* nel menu del commit, nella scheda del commit (riga *Links*) e nella palette
  (commit selezionato, altrimenti HEAD); il remoto è quello delle pull request (`origin`, poi
  `upstream`, poi il primo su un servizio), con i server degli account di Settings. I link del
  messaggio non sono dentro il testo ma nella riga *Links* sotto di esso: egui non ha link dentro
  un'etichetta che va a capo, e così il messaggio resta selezionabile e copiabile. `#123`: issue
  o PR su GitHub (un'unica numerazione), issue su GitLab, PR su Bitbucket (i suoi commit di merge
  dicono *pull request #12*), work item su Azure DevOps; `!45` solo GitLab. Regole Jira nel
  formato di Client H (prefisso e URL con `<num>`), in *Settings → Cloud & Forge Integrations*,
  confrontate senza maiuscole come Jira; una regola vince sul `#` del servizio.
- **Filone A, `Co-authored-by`** (15/11/2026): il trailer va scritto nella descrizione,
  visibile e modificabile (non aggiunto di nascosto al commit, come fa Client F), così
  resta nella cronologia dei messaggi e si toglie a mano; in coda al blocco di trailer se c'è
  (un ultimo paragrafo di righe `Chiave: valore` con almeno una chiave col trattino, come
  `Signed-off-by`), altrimenti in un paragrafo nuovo, mai due volte. Gli autori: un solo `git log
  --branches --remotes --max-count=5000 --format=%aN%x09%aE` (`.mailmap` applicato), su un thread,
  la prima volta che il menu si apre in un repository; uniti per email, più commit prima, senza
  l'utente stesso. Pulsante con la persona accanto ad *Amend* (menu con campo di ricerca, Invio
  prende il primo, `Nome <email>` scritto a mano si aggiunge) e *Git: Add Co-Author
  (Co-authored-by)…* nella palette.
- Filone B, cercare nel codice (15/11/2026): una finestra *Search Code* (risultati a sinistra,
  il file della riga scelta a destra, com'è nel commit), dal menu del commit e dalla palette (il
  commit selezionato, altrimenti HEAD), come Client C. `git grep -I -n --column -z` sul
  commit, testo (`-F`) o espressione regolare estesa (`-E`), maiuscole ignorate se non si chiede
  *Match Case*; le impostazioni `grep.*` dell'utente non cambiano il risultato. Al massimo 20 000
  righe per ricerca (si dice, e si può fermare prima). Ultima ricerca ricordata per repository solo
  nella sessione. Nessuna lettura in process: `git grep` è un comando solo, e gix non ha un grep.
- Filone B, storia di righe (15/11/2026): nella vista *File History* (stesso posto, stessi tasti),
  con l'intestazione "N commits of lines a–b" e la patch di `git log -L` di ogni commit come diff.
  Righe di un diff di commit: lato nuovo, in quel commit (file cancellato: lato vecchio, nel
  genitore). Diff del working tree: lato vecchio, HEAD, solo se il lato sinistro è HEAD (diff
  staged, o unstaged di un file senza nulla in stage), altrimenti il motivo detto prima. Blame:
  per riga, solo nel blame di un commit. La "funzione" è la selezione delle sue righe (niente
  `-L :funzione:`, che dipende dalle regole `diff=` di git per ogni linguaggio).
- Filone B, range-diff (15/11/2026): una finestra con le coppie a sinistra e l'interdiff a
  destra. Dal menu del branch locale (versione precedente `<branch>@{1}`, e upstream se c'è) e
  dalla palette (branch corrente). Base predefinita: la linea principale del repository (`main`,
  `master`, `trunk`, `develop`, locale poi remota), con la forma a tre argomenti `git range-diff
  <base> <vecchia> <nuova>`: con la forma simmetrica `vecchia...nuova` un rebase su un `main`
  avanzato mostrerebbe come "nuovi" tutti i commit di `main` saltati. Base vuota: forma
  simmetrica. I tre campi si possono cambiare. Il `creation-factor` resta quello di git.
- Filone B, build (15/11/2026): numeri assegnati dalla principale (B 252); clippy in
  `target/clippy-filone-b`, perché con clippy gli override di profilo non cambiano l'hash.

- Sessione principale, ripristino da Compare (15/11/2026, mentre il filone D aspettava il via):
  *Restore as in '<lato>'* nel menu di un file della lista di Compare e *Restore Folder as in
  '<lato>' (N files)* in quello di una cartella; i lati sono i commit del confronto con il nome
  chiesto (`HEAD~1`, `main`), mai il working tree. "Più file insieme" è la cartella: la lista
  di Compare non ha la selezione multipla e una nuova costerebbe più del caso. Un file del lato
  che manca si toglie (`remove_if_absent`), un rinominato porta anche il nome vecchio, così il
  lato torna intero. Un file solo segue la regola di sempre (chiede solo se ha modifiche); più
  file chiedono sempre, con i nomi. Core: `ops::restore_files_from`, a lotti
  (`command_line_batches`): `ls-tree`, `ls-files` per i file assenti, `restore`, al più 3 processi
  per lotto. Niente comando di palette: l'azione è su una riga scelta col tasto destro, come le
  altre del menu della lista.

- Decisioni di Matteo sulla prossima ondata (15/11/2026): *Open in CtrlGit* anche su Linux e
  macOS (da definire quanto, vedi i rischi di macOS); AI rimandata in fondo alla roadmap, da
  ripensare tutta insieme (limiti di contesto, controllo dei segreti, finestra dei conflitti
  risolti dall'AI); comandi personalizzati, più repository insieme, `git notes` e `subtree` esclusi.
  Prima della prossima ondata: una revisione completa con la skill `revisione-completa`, poi una
  release.
- Filone D, riaprire le schede all'avvio (15/11/2026): le schede si salvano in
  `ctrlgit.openRepoTabs` a ogni apertura o chiusura (non al frame, non all'uscita: un crash non le
  perde), quella attiva resta `ctrlgit.lastOpenedRepo`. Un repository dato da riga di comando si
  aggiunge alle schede e diventa quella attiva, come Client B e Client A che lo aprono in una scheda
  della finestra. Un repository sparito si salta e la barra di stato lo nomina, senza toglierlo
  da *Recent* (un disco di rete può tornare); la lista salvata si ripulisce alla prossima
  scheda aperta o chiusa. Un repository da fidare all'avvio lascia le altre schede al loro posto.
  Impostazione `ctrlgit.startup.reopenTabs` (accesa) in *Settings → General → Startup*; spenta,
  come prima, solo l'ultimo repository. Nessun comando di palette: è una preferenza, e
  *Preferences: Open Settings* porta alla pagina General.
- Filone D, avviso di nuova versione (15/11/2026): `GET /repos/MatteoDM/ctrlgit/releases/latest`
  con `curl` (`forge::curl_request`) su un thread, quando la finestra si apre se l'ultimo
  controllo ha più di un giorno e poi ogni 24 ore mentre resta aperta (un `Instant` confrontato
  nel frame, nessun disco né rete). Il repository è **privato**: senza token GitHub risponde 404,
  quindi la richiesta porta il token di github.com che CtrlGit usa già (account di Settings,
  `GH_TOKEN`, la CLI `gh`, come lo stato della CI); senza token il 404 dice di aggiungere
  l'account. Anche un controllo fallito conta per "una volta al giorno" (`ctrlgit.updates.lastCheck`);
  l'ultima versione letta resta in `ctrlgit.updates.latest`, così dopo un riavvio lo stesso
  giorno l'avviso c'è senza chiedere di nuovo. Avviso: *CtrlGit X.Y.Z* in blu a destra della barra
  di stato (solo la freccia se stretta), il clic apre la pagina della release; niente
  aggiornamento automatico né "salta questa versione". *File → Check for Updates* e *File: Check
  for Updates* in palette controllano subito anche con l'impostazione spenta e dicono il
  risultato. Solo la finestra di `CtrlGitApp::new` controlla da sé: i test mai (lettura
  sostituibile, `UpdateCheck::fetch`). Impostazione `ctrlgit.updates.check` (accesa) nella scheda
  *Startup & Updates* di *General*.
- Filone D, integrazione col sistema (15/11/2026): una cartella trascinata sulla finestra apre il
  repository in cui sta (anche da una sottocartella, come il selettore di cartelle), in una
  scheda; con più cartelle tutte diventano schede e si mostra la prima (le altre si aprono al
  clic, con il controllo di fiducia); un file o una cartella fuori da un repository si nominano
  nella barra di stato. Mentre si trascina, un velo dice *Drop a folder to open it as a
  repository*. Le cartelle si guardano solo nel frame del drop. Su Linux solo X11: winit 0.30 non
  riceve drop sotto Wayland (scritto nella guida). `ctrlgit <cartella>` apre ora il repository
  della cartella (prima la sottocartella stessa). Installer Windows: compito *Open in CtrlGit*
  spuntato di default, `Directory\shell\CtrlGit` ("%1") e `Directory\Background\shell\CtrlGit`
  ("%V") sotto la radice **`HKA`** di Inno (decisione di Matteo: HKCU con l'installazione per
  l'utente, HKLM con quella per tutti), tolti con `uninsdeletekey`; su Windows 11 sotto *Mostra
  altre opzioni* (il menu nuovo vuole un pacchetto MSIX firmato). Script compilato con ISCC; non
  installato qui per non toccare il CtrlGit installato di Matteo (stesso AppId). macOS e Linux:
  nessuna voce di menu, una nota nella guida (riga di comando, script di Nautilus, service menu di
  Dolphin); niente `MimeType=inode/directory` nel `.desktop`, che farebbe aprire le cartelle con
  CtrlGit in alcuni desktop. Resta aperto (roadmap): con CtrlGit già aperto si apre una seconda
  finestra.
- Filone D, Discard nel cestino (15/11/2026): come Client F, ogni Discard di file (la ✕,
  *Discard Changes...*, la selezione, *Discard* della lista Unstaged, *Discard all changes...*)
  sposta prima nel Cestino del sistema i file come sono adesso, poi git li ripristina; il
  Discard di righe o di un hunk no (Client F fa lo stesso). Nel cestino va solo ciò che git
  butterebbe: i file diversi da ciò a cui tornano (`git diff --name-only -z --no-renames
  --ignore-submodules=all --diff-filter=d`, contro `HEAD` o l'indice; prima del primo commit i file
  dell'indice) e i non tracciati che `git clean -fd` cancella (`ls-files --others
  --exclude-standard`, file per file: i file ignorati e i repository annidati restano, come con
  `clean`). Una cartella non tracciata finisce nel cestino file per file, non come cartella.
  Un'operazione sola del sistema, in process (crate `trash` 5.3: `IFileOperation` su Windows,
  `NSFileManager` su macOS, freedesktop su Linux), su un thread suo per il COM; al più 2 processi
  git in più per azione. Se il cestino rifiuta, git non parte (quelli già spostati restano nel
  cestino). Impostazione `ctrlgit.discard.moveToTrash` (accesa) in *Settings → Confirmations*: la
  domanda e il messaggio dicono dove vanno i file; spenta, "This cannot be undone." come prima.
  *Undo* resta senza Discard. Il cestino vero lo usa solo `main` (`trash::use_system_trash`): i
  test usano una cartella sostituta; un test `#[ignore]` prova il Cestino di Windows e toglie il
  suo file (eseguito qui: verde). Non provati: il Cestino di macOS e quello di Linux.
- Filone D, Open in CtrlGit su Linux e macOS (15/11/2026, voce 5 decisa da Matteo, rischio
  basso): Linux, `MimeType=inode/directory;` nel `.desktop` dei pacchetti (deb, rpm, Arch,
  AppImage: lo stesso file) ed `Exec=ctrlgit %f` (una cartella per processo, l'app ne apre una;
  prima `%F`). Questo supera la nota della voce 3 ("niente MimeType"): il rischio che un desktop
  senza predefinito per le cartelle scelga CtrlGit è scritto nella guida con il comando
  `xdg-mime` per rimediare. macOS, solo la parte dichiarativa nell'`Info.plist` di
  `scripts/package.sh`: `CFBundleDocumentTypes` per `public.folder`, ruolo Viewer, rango
  `Alternate` (il Finder resta il predefinito). winit 0.30.13 non espone l'apertura da Apple
  Event (serve un `NSApplicationDelegate` in Objective-C, non scritto): l'app si apre senza la
  cartella. Niente `NSServices`. Plist controllato con `plistlib`; prove dal vivo nella sezione 2
  della roadmap.

## 4. Merge su main

| Filone | Branch | Merge | Esito |
|---|---|---|---|
| C (voci 1–4) | `claude/branches-remotes-24a296` a `7b360d9` | `f448054` | senza conflitti |
| A (voci 1–2) | `claude/commit-box-2ee217` a `e32684d` | `35e6702` | conflitti con C tenendo entrambi; il template è il punto 35 di `GIT_SEMANTICS_AUDIT.md` |
| B (voce 1) | `claude/history-search-f5291d` a `abcc6ba` | `b07304b` | conflitti con A e C tenendo entrambi |

Dopo i tre merge (15/11/2026): suite 1445 passati, 2 falliti sotto carico che da soli passano
(`e2e_the_commit_box_asks_for_a_name_before_git_refuses_the_commit`,
`e2e_remote_management_in_sidebar_and_modals`), 13 ignorati; fmt pulito; clippy per macOS
fermo su `tests/replay_hooks_setting.rs` (solo Unix: `ops::rebase` del filone C ora restituisce i
branch spostati), corretto su `main`. Un test `#![cfg(unix)]` non si compila su Windows: solo
clippy per macOS o Linux lo vede.

| Filone | Branch | Merge | Esito |
|---|---|---|---|
| C (voce 5) | a `17df73f` | `86661a3` | conflitti con A tenendo entrambi |
| A (voce 3) | a `f4254f6` | `5597f2c` | conflitti tenendo entrambi |
| B (voce 2) | a `ad62c40` | `5b4a431` | conflitti tenendo entrambi |
| C (test Unix allineato) | a `f058c8a` | `f899937` | senza conflitti |
| B (voce 3) | a `a60cffd` | `f3a9e28` | senza conflitti |
| B (voce 4) | a `7a1e233` | `a0d78d0` | conflitti; "tenere entrambi" ha lasciato aperto un test di C in coda a `e2e_tests/branches.rs` e rimesso in roadmap le voci fatte da C: corretto in `505887c` |

Dopo tutti i merge (15/11/2026): suite 1470 passati, 0 falliti, 13 ignorati; fmt e clippy
(Windows, macOS) puliti. I filoni A, B e C sono finiti e tutto il loro lavoro è su `main`.
Lezione per i prossimi merge: quando entrambi i lati aggiungono un blocco in coda a un file (una
funzione, un test) "tenere entrambi" può spezzare la chiusura in comune; e un branch che non ha
mai preso `main` riporta in roadmap le voci tolte dagli altri. Dopo ogni merge: compilare e
rileggere la roadmap.

| D (voci 1–5) | `claude/friendly-bartik-5e4793` a `3f55fad` | questo merge | conflitti in roadmap (le voci fatte da D e quelle escluse da Matteo tolte, tenuta la nuova *Una sola finestra*) e nel piano |
