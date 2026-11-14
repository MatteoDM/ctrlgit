# Roadmap: cosa resta da fare

L'unico posto per le voci aperte di CtrlGit. Quello che è fatto sta nel `CHANGELOG.md`; le
revisioni e i piani chiusi, con il dettaglio di ogni correzione, sono in
[`docs/reviews/`](reviews/README.md).

Come si tiene: una voce fatta si toglie da qui e va nel `CHANGELOG.md`; una voce nuova entra
nella sezione giusta, in ordine di utilità. Aggiornata al 2026-11-14 (v0.21.0).

## 1. Funzionalità

**Come è stato fatto l'elenco** (2026-11-14, su v0.21.0): l'inventario di ciò che CtrlGit ha
(i circa 100 comandi della palette, le circa 210 funzioni pubbliche di `ctrlgit-core::ops`, le voci dei menu
di commit, file, branch e sidebar, le impostazioni di `AppConfig`) è stato confrontato con circa
110 funzioni di GitKraken, Fork, Sublime Merge, Tower, SmartGit, GitHub Desktop, VS Code con
GitLens e lazygit. Ogni voce qui sotto è stata cercata nel codice e nel `CHANGELOG.md` e non c'è.
Tra parentesi, i client che ce l'hanno.

### Alta priorità

- [ ] **Stato della CI su commit, branch e PR** (GitKraken, GitHub Desktop, VS Code). Un ✓ / ✗ /
  ● accanto al commit nel grafo, al branch nella sidebar e alla PR nella lista, letto dalle
  check-run e dagli status dei servizi già collegati (GitHub, GitLab, Bitbucket, Azure DevOps).
  Oggi le PR si elencano e si fa il checkout, ma lo stato delle build non si vede.
- [ ] **Creare la PR dentro l'app** (GitKraken, GitHub Desktop, Tower). Titolo, descrizione,
  base, bozza; oggi `create_pull_request_web` apre il browser.
- [ ] **Ripristinare un file a una revisione** (Fork, GitKraken, Tower, SmartGit). Dal menu di
  un file in un commit, in Compare o nella History: *Restore This Version* (`git restore
  --source=<rev> -- <path>`), *Take File from Branch…*, *Save This Version As…*. Oggi in
  `ops` non c'è nessun `restore --source` né `checkout <rev> -- <path>`, salvo i lati di un
  conflitto.
- [ ] **Repository enormi: sparse-checkout e partial clone** (GitKraken, Tower, VS Code).
  `--filter=blob:none` e `sparse-checkout` nel Clone, e una pagina per cambiare le cartelle di
  un repository già clonato. Oggi CtrlGit legge un indice sparse (la lettura in process ripiega
  su git) ma non lo gestisce.
- [ ] **Repository enormi: `git maintenance`, commit-graph e fsmonitor** (Scalar, GitHub
  Desktop per il fsmonitor). Proporli quando un repository grande non li ha (rendono `git log` e
  `git status` molto più veloci) e un'azione per attivarli.
- [ ] **Recuperare commit e stash persi** (SmartGit, lazygit). Il reflog c'è, ma un commit
  irraggiungibile che non è nel reflog (uno stash eliminato con *Drop* o *Clear*) si ritrova solo
  con `git fsck --unreachable` / `--lost-found`: una vista che li elenca con il diff e li
  ripristina come branch o stash.

### Media priorità

Box di commit:
- [ ] **`commit.template`** (git, VS Code). Riempie il messaggio; oggi non si legge. È anche una
  differenza da git (skill `git-semantics`).
- [ ] **Cronologia dei messaggi** (VS Code con ↑ / ↓, Sublime Merge, Fork): riprendere un
  messaggio scritto prima, anche quello di un commit fallito o annullato.
- [ ] **Trailer `Co-authored-by`** (GitHub Desktop, GitKraken), con gli autori del repository
  completati mentre si scrive.

Storia e ricerca:
- [ ] **Storia di una riga o di una funzione** (`git log -L`; GitLens, Sublime Merge, SmartGit):
  da una selezione nel diff, nel file o nel blame.
- [ ] **Cercare nel codice a una revisione** (`git grep`; Sublime Merge, lazygit): oggi c'è il
  pickaxe (`-S` / `-G`) sui commit, non la ricerca nei file di un commit.
- [ ] **Vista first-parent del grafo** (Sublime Merge, `git log --first-parent`): solo i commit
  del ramo principale e i merge, utile su repository con molti branch.
- [ ] **`range-diff`** fra due versioni di un branch, dopo un rebase o un force push (GitLens).

Branch e remoti:
- [ ] **Branch impilati: `rebase --update-refs`** (GitKraken, Tower). Un rebase sposta anche i
  branch che stanno sopra; oggi restano indietro.
- [ ] **Anteprima dei conflitti prima di un merge o rebase** (GitKraken, Tower), con `git
  merge-tree --write-tree`, senza toccare la cartella di lavoro.
- [ ] **Pulizia dei branch** (Tower, SmartGit, GitKraken): eliminare in blocco i branch locali
  già uniti o il cui upstream non esiste più (*GONE* si vede già nella sidebar).
- [ ] **Impostare o cambiare l'upstream** di un branch esistente senza fare push (`git branch
  --set-upstream-to`, `--unset-upstream`; Fork, Tower, GitKraken). Oggi l'upstream si imposta
  solo con il primo push.
- [ ] **Aprire un commit sul servizio** e copiarne il link (GitKraken, Fork, GitLens); **link
  automatici** a `#123`, `!45` e alle chiavi di Jira nei messaggi (GitLens autolinks, Fork).

Sicurezza e flusso:
- [ ] **Discard nel cestino** (GitHub Desktop): le modifiche scartate vanno nel Cestino del
  sistema, così si possono riprendere. Oggi *Undo* non copre il Discard: il reflog non tiene i
  file (`ops/undo.rs`).
- [ ] **Riaprire le schede all'avvio**: oggi torna solo l'ultimo repository
  (`last_opened_repo`), non le schede aperte.
- [ ] **Comandi personalizzati** (Fork *Custom Commands*, SmartGit *Tools*, Tower): un comando
  dell'utente su repository, commit, branch o file, con le variabili (`${sha}`, `${file}`),
  nella palette e nei menu.
- [ ] **Più repository insieme** (GitKraken *Workspaces*, SourceTree): fetch e stato di tutti i
  repository di un gruppo della sidebar (avanti, indietro, modifiche) in una vista.
- [ ] **Avviso di nuova versione**: leggere l'ultima release su GitHub e dirlo nella barra di
  stato (senza aggiornarsi da sola).
- [ ] **Integrazione col sistema**: *Open in CtrlGit* nel menu contestuale di Esplora risorse
  (l'installer oggi non scrive nulla nel registro per questo) e una cartella trascinata sulla
  finestra che si apre come repository (Fork, GitKraken). Da riga di comando `ctrlgit <cartella>`
  c'è già.

### Bassa priorità

- [ ] Clone superficiale (`--depth`, `--single-branch`) e *Fetch Full History* (`--unshallow`).
- [ ] Scorciatoie personalizzabili: oggi *Settings → Shortcuts* è solo un promemoria.
- [ ] AI oltre al messaggio di commit e ai conflitti: spiegare un commit, scrivere la
  descrizione di una PR (GitKraken AI).
- [ ] Dividere un commit in più commit (GitKraken, lazygit): oggi solo a mano, con *Edit*
  nell'editor del rebase.
- [ ] `amend!` nell'autosquash e nell'editor del rebase (git lo fa diventare `fixup -C`, che il
  piano dell'editor oggi non sa dire; un commit `amend!` resta un *Pick*).
- [ ] Controllo ortografico del messaggio di commit.
- [ ] Interfaccia in altre lingue (italiano per primo); tema ad alto contrasto.
- [ ] `git notes` e `git subtree` (SmartGit).
- [ ] Pageant su Windows; app OAuth di CtrlGit con device flow per GitHub e GitLab (rimandati
  per scelta: oggi l'accesso dal browser passa da Git Credential Manager).

Esclusi per scelta: git-flow, discussione e review delle PR dentro l'app, project management
(Jira, Kanban), funzioni cloud a pagamento (cloud patches, team view di GitKraken).

## 2. Verifiche dal vivo

Quello che i test automatici non vedono e che non si è potuto provare: servono account, token o
sistemi che mancavano. I passi dettagliati sono in
[`reviews/VERIFICHE_MANUALI.md`](reviews/VERIFICHE_MANUALI.md).

- [ ] **Test Connection con un token valido** su GitHub, GitLab e Azure DevOps (soprattutto
  Azure: `_apis/connectionData` senza versione), anche su un Azure DevOps Server.
- [ ] **PR e MR di progetti privati** su GitLab e Azure DevOps: elenco, filtri, checkout.
- [ ] **CLI `glab` e `az`** autenticati: stesso elenco e stesso checkout delle API REST.
- [ ] **Servizi mai provati con un account reale**: Bitbucket.org, Bitbucket Data Center, Azure
  DevOps e Azure DevOps Server, GitHub Enterprise, GitLab Self-Managed (solo server finti).
  Per Azure: creazione con `project.id`, chiavi SSH solo RSA.
- [ ] **GitHub con organizzazioni**: il token di Git Credential Manager (`repo gist workflow`,
  senza `read:org`) potrebbe non vederle tutte.
- [ ] **macOS** (CtrlGit.app aperta dal Dock): trova git-lfs e `node` di Homebrew per gli hook;
  `echo $LANG` nel terminale integrato non è vuoto; selettore di cartelle, portachiavi,
  scorciatoie con `Cmd`.
- [ ] **Windows 10**: con *Local SSH agent* e *Ask*, un host mai visto apre il dialogo
  (correzione con `DISPLAY=:0` per l'ssh 8.1 di Windows 10, provata solo su Windows 11).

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
- [ ] **Test casuali nel container Linux**: test di indice, conflitti e patch falliscono a caso,
  diversi a ogni giro (anche prima delle fasi Clone/SSH/Init).
- [ ] **Copertura**: `forge.rs` è il file del core più scoperto, `app.rs` in assoluto.
