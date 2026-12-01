# Piano: ristrutturazione, passo 2 ridotto e passo 4 (le chiavi che eseguono, invarianti generati)

Stato: **concluso il 01/12/2026** (scritto il 30/11/2026, da `f1e84ec`; ridotto lo stesso giorno, vedi *Decisioni
prese*). È la prima voce di *Alta priorità* di [`docs/ROADMAP.md`](../ROADMAP.md), "Ristrutturazione:
le protezioni in un punto solo": i passi 1 e 3 sono fatti (fasi 2, 4, 5b e 9 del piano della review
del 26/11); qui il passo 4 e la parte del passo 2 che vale il suo costo.

## Perché

- **Le chiavi che eseguono comandi.** CtrlGit, a differenza di VS Code e JetBrains che spengono git
  finché il progetto non è fidato, apre senza chiedere un repository che il controllo all'apertura
  trova "che non esegue niente". La sua sicurezza dipende quindi tutta dalla completezza di quel
  controllo: `trust.rs` (`runs_a_command`, circa 50 modelli, alcuni con `*`) elenca le chiavi
  pericolose a mano, e le review le hanno trovate mancanti una alla volta (`credential.helper`,
  `core.worktree`, `pushurl`). Le CVE dello stesso tipo uscite nel 2025 e 2026 (Zed, TruffleHog,
  Eclipse Theia, GitLens prima della 14.0.0) sono tutte "git gira all'apertura con una config del
  repository che esegue un comando". In più CtrlGit non toglie `GIT_DIR`, `GIT_WORK_TREE`,
  `GIT_INDEX_FILE` ereditati dall'ambiente (la lettura in process e git vedrebbero repository
  diversi), e non usa `safe.bareRepository=explicit`, la mitigazione che git raccomanda per i
  repository bare nascosti in un altro repository.
- **Invarianti generati.** `tests/discard_invariants.rs` è un caso solo, fisso, scritto a mano: sei
  azioni con il Cestino acceso e spento, e "ciò che l'utente ha dato" viene da `git status`, non
  dalla conferma, perché la conferma legge ancora la lista sullo schermo e il `Guard`
  (`ops/working_tree_guard.rs`) è tutto `pub(crate)`. Mancano sottomoduli spostati e nascosti,
  *Undo Stash Apply*, restore, *Discard Submodule Changes*, `deinit`. Le review del 25 e del 26/11
  hanno trovato critici proprio nel guard, codice solo nostro: un generatore trova la classe, non
  l'esempio.

## Regole

- Una fase, un commit, nel suo worktree partito da `main`; il commit solo con l'OK di Matteo,
  nessun push. Le fasi della stessa ondata girano in parallelo e toccano file diversi del core
  (mai due insieme su `ops/index.rs`, `ops/submodule.rs`, `trust.rs`, `git/exec.rs`: regola della
  roadmap); la sessione regista le unisce, rilancia `verify` sul codice unito e fa una
  contro-revisione dell'unione.
- Ogni correzione ha un test che fallisce sul codice di prima e passa dopo (verificato rimettendo il
  codice di prima); ogni fase ha la sua contro-revisione con un subagente indipendente.
- Le skill: `verify` sempre; `git-semantics`, `write-tests`, `performance` (numeri prima e dopo su
  ogni percorso caldo: l'apertura di un repository, il lancio di git, la conferma dei discard),
  `feature-completeness` dove una fase cambia ciò che l'utente vede.
- Finché le fasi 2, 3 e 4 non sono unite, niente funzioni nuove su sottomoduli e repository annidati
  (regola della roadmap).
- `CHANGELOG.md` `[Unreleased]`: *Security* per la fase 1, *Changed* per le conferme; la guida
  utente (`docs/USER_GUIDE.md`, sezioni sulla fiducia e sui discard) nello stesso commit.
- Versioni di git: minima consigliata 2.35 (`ops/tools.rs`, `RECOMMENDED_GIT`); la fase 1 prova
  anche con Git 2.35 e con l'ultima (2.56) compilati in una cartella di prova.

## Fasi

| Fase | Ondata | Cosa | File principali | Stato |
| :--- | :--- | :--- | :--- | :--- |
| 1 | 1 | **Le chiavi che eseguono, complete, e l'ambiente di git pulito**: una tabella con ogni chiave che fa eseguire qualcosa a git o ai programmi che CtrlGit lancia e che leggono la config di git (git-lfs: `lfs.customtransfer.*.path`, `lfs.extension.*.clean/smudge`, `lfs.standalonetransferagent`…; Git Credential Manager: `credential.*`), con la sua classe: *non esegue*; *esegue un comando*, con la regola del valore dove serve (`credential.helper` nome semplice, i filtri LFS esatti, `protocol.*.allow`, `fsmonitor` booleano); *esegue solo se l'utente la chiama* (`alias.*`, tranne quelli che git chiama da solo). Una chiave che né git né quei programmi conoscono non esegue niente. `runs_a_command` diventa la lettura della tabella. Un test lancia `git help --config` del git installato e fallisce su ogni chiave non classificata: è un **pavimento**, non l'elenco completo (in 2.56 mancano `filter.<driver>.process`, `filter.<driver>.required`, `tar.<format>.command`; ci sono `alias.*`, `credential.<url>.*`, `extensions.*`, `bundle.<id>.*`): la tabella tiene a mano le chiavi che l'oracolo non stampa, normalizza i segnaposto (`<name>`, `<driver>`, `<friendly-name>`, `<key-alias>`) e ha righe con `*`; provato con 2.35 e 2.56. **In più**: all'avvio si tolgono dall'ambiente le variabili che spostano il repository (`GIT_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE`, `GIT_OBJECT_DIRECTORY`, `GIT_ALTERNATE_OBJECT_DIRECTORIES`, `GIT_COMMON_DIR`, `GIT_NAMESPACE`), non quelle di config che l'utente può volere; e si verifica dove CtrlGit lancia git in una cartella che potrebbe stare dentro un repository bare nascosto (annidati, cartelle non tracciate) e lì si passa `safe.bareRepository=explicit`, senza rompere l'apertura di un repository bare scelto dall'utente. `safe.bareRepository` passa solo da un aiuto in `git/exec.rs`: se servono cambi nei punti di chiamata di `ops/nested.rs`, `ops/submodule.rs` o `ops/index.rs` (della fase 2), aspettano l'unione dell'ondata 1 | `trust.rs`, una tabella nuova (`trust_keys.rs`), `git/exec.rs` (solo `safe.bareRepository`), `launch_env.rs` o l'avvio in `apps/ctrlgit/src/main.rs`, `tests/trust_keys_cover_git.rs` | fatta: vedi *Fase 1, fatta* sotto |
| 2 | 1 | **Il guard leggibile e la conferma dei discard dalla sua lettura**: un'anteprima pubblica, **senza effetti** (oggi il guard legge in parte dopo un `reset` e `before_discarding` sposta prima nel Cestino: l'anteprima calcola tutto prima del primo comando che cambia qualcosa), dice per ogni azione cosa andrebbe perso, cosa resta (repository annidati, rotti, bare, embedded, sottomoduli, file *assume-unchanged* e *skip-worktree*, ignorati) e cosa va nel Cestino. Le azioni con anteprima sono quelle che la fase 3 prova: ogni discard, *Discard All*, checkout con autostash, *Put Back*, *Undo Stash Apply*, restore, *Discard Submodule Changes*, `deinit`. Il dialogo si apre subito con la lista dello schermo, la lettura del guard su un thread aggiunge ciò che manca, il pulsante distruttivo si accende solo a lettura arrivata (scelta di Matteo; il modello è l'anteprima asincrona che c'è già in `app/submodules.rs`, `SubmoduleDiscardForm.preview`). L'azione rilegge prima del primo comando: se perderebbe qualcosa che l'anteprima non nominava, si ferma prima di toccare l'indice o il Cestino e lo dice (*changed since the question*). Il messaggio finale viene dalla stessa lettura. L'anteprima di *Discard Submodule Changes* smette di elencare i file di un repository rotto che il guard tiene (voce della roadmap) | `ops/working_tree_guard.rs` e chi lo chiama (`ops/index.rs`, `restore.rs`, `stash.rs`, `branch.rs`, `nested.rs`, `submodule.rs`); nella UI le conferme di discard in `app/prompt_modal.rs`, `app.rs` (13 punti), `app/graph_tab.rs` e i test e2e | **fatta** il 30/11/2026 (branch `worktree-ristr-fase2-guard`): vedi *Fase 2: com'è andata* |
| 3 | 2 | **Il generatore di invarianti** (scelta di Matteo: nostro, con seme): un generatore senza dipendenze nuove costruisce repository a caso con annidati, rotti, bare, embedded, worktree, sottomoduli spostati e nascosti, file *assume-unchanged* e *skip-worktree*, ignorati, in stage, cartelle al posto di file e viceversa; esegue le azioni con anteprima della fase 2, con il Cestino acceso e spento (un `Mutex` per il flag globale del Cestino). Invariante: nulla che l'anteprima non nomini come perso va perso (istantanea dei byte, `.git` annidati compresi), e il messaggio dice ciò che è successo. Al fallimento stampa il seme e minimizza il caso (toglie elementi finché fallisce ancora). In CI pochi casi (sotto i 30 s); `CTRLGIT_INVARIANT_CASES` e `CTRLGIT_INVARIANT_SEED` per le corse lunghe. Il test fisso di oggi resta | `tests/discard_invariants_generated.rs`, un modulo di costruzione dei repository in `tests/common/` | **fatta** il 01/12/2026 (branch `claude/ristr-fase3-generatore-58a806`): vedi *Fase 3: com'è andata*; 12 classi, 4 per la fase 4 e 8 nella roadmap; il generatore fuori dalla suite normale (`#[ignore]`, a mano) |
| 4 | 3 | **Ciò che il generatore trova, in piccolo** (ridotta il 01/12/2026, vedi *Decisioni prese*): le classi 10, 11, 2 e 7 di *Fase 3: com'è andata*, ognuna con un test fisso piccolo nello stile di `tests/discard_invariants.rs` (non il generatore) che fallisce prima della correzione, e la sua correzione; più i due compiti di *Da fare dopo l'unione dell'ondata 1* (le letture di `ops/nested.rs` e di `ops/submodule.rs` dentro `refusing_bare_repositories`). Niente corsa lunga. Le altre otto classi sono nella roadmap, *Bassa priorità* | `git/inproc.rs` (lettura della lista: 10, 11), `ops/submodule.rs` e `ops/working_tree_guard.rs` (2), `ops/restore.rs` (7), `ops/nested.rs`, test | **fatta** il 01/12/2026 (branch `claude/ristr-fase4-classi-6de8d9`): vedi *Fase 4: com'è andata*; le quattro classi corrette, i loro filtri tolti dal generatore |
| 5 | 4 | **Chiusura**: la review mirata del codice cambiato dal `f1e84ec` (Matteo la avvia con `/revisione-completa`), le sue correzioni, la suite Linux nativa su omarchy (push prima), la lista dei passi per Windows, la roadmap (la voce della ristrutturazione chiusa o con ciò che resta), la riga in `docs/reviews/README.md`, poi la release con `/release` | `docs/ROADMAP.md` | **fatta** il 01/12/2026: la review è [`CODE_REVIEW_2026-12-01.md`](CODE_REVIEW_2026-12-01.md), con le sue correzioni in `main` (fasi 1–5 e 4b del suo piano); la lista per Windows e i punti aperti sono nella roadmap (sezione 2, *Windows e macOS: la ristrutturazione e la review 2026-12-01*, e *Punti aperti della review 2026-12-01*); la release con `/release` la avvia Matteo |

Ondate: 1 (fasi 1 e 2: fiducia e avvio contro guard e conferme), 2 (3, che ha bisogno
dell'anteprima della fase 2), 3 (4), 4 (5). Stima, da prendere come tale: le fasi delle ultime
review sono durate da qualche ora a mezza giornata ciascuna; qui quattro fasi di lavoro, circa due o
tre giorni, più la review della fase 5.

Fuori dal piano, nella roadmap: le azioni che ricevono la radice del dialogo come argomento e il
tipo `OpenDialog` (resto del passo 3), *Hard Reset* e i lati di un conflitto fuori dal guard,
`submodule update` senza `--checkout`, *Deinitialize* con *Force* che non legge prima cosa perde
(resto del passo 1: la fase 4 li prende solo se il generatore ci trova una perdita), la passata su
Windows delle review precedenti, e ciò che è stato tolto da questo piano (sezione seguente).

## Tolto dal piano il 30/11/2026, e perché

Nella prima stesura c'erano altre quattro fasi. Matteo le ha tolte dopo una ricerca su cosa fanno
gli altri client: VS Code (Workspace Trust) e JetBrains (Safe Mode) spengono git finché il
progetto non è fidato; per Fork, Tower, Sublime Merge e GitKraken Desktop non risulta né un
controllo della config né una CVE pubblica di questo tipo; nessuno annulla le chiavi a ogni comando,
e le CVE note riguardano tutte l'apertura, che il controllo di CtrlGit già copre. Vanno nella
roadmap a bassa priorità, con quanto la contro-revisione del piano aveva trovato provando con Git
2.56, perché serve a chi le riprenderà:

- **Annullare le chiavi a ogni processo git** per un repository non fidato esplicitamente (contro
  una config cambiata dopo l'apertura). Un valore vuoto spesso non è neutro (`filter.x.clean` vuoto
  con `required=true` fa fallire il comando, `diff.x.textconv` vuoto dà *cannot run*); alcune chiavi
  non si annullano con un override (`core.worktree`, letta dal file prima dell'ambiente: serve
  `GIT_WORK_TREE`; un remoto con un nome che inizia con `-`; `url.<-base>.insteadOf`; i
  `remote.*.url`/`pushurl` multipli azzerati da un valore vuoto solo da Git 2.46);
  `askpass::withheld_secrets()` rimette `GIT_CONFIG_COUNT` al conteggio dell'utente; le letture
  `git config` non vanno annullate; la lettura va fatta con piena fiducia e deve coprire include,
  `includeIf` (`onbranch:`, `hasconfig:`) e la config dei sottomoduli, perché `GIT_CONFIG_COUNT` passa
  ai git che girano nei sottomoduli; `config_files_stamp` (`git/inproc.rs`) guarda solo `config` e
  `config.worktree`.
- **Gix e gli hook** per lo stesso caso: gix ha solo `open::Options::filter_config_section`, che
  toglie insieme remoti, upstream, sottomoduli, helper e filtri; i filtri girano sia nel diff
  (`diff_resource_cache(Mode::ToGit)`) sia nello status; annullare gli hook con un `core.hooksPath`
  vuoto toglierebbe anche quelli di Git LFS (un push senza gli oggetti LFS).
- **Stash dell'utente con i non tracciati, pull e rebase con autostash**: chiedere, nominando cosa
  perderebbero, solo quando qualcosa andrebbe perso (scelta di Matteo, valida quando si riprende).
  `pull` e `rebase --autostash` mettono da parte solo le modifiche tracciate (`stash create`): lì il
  rischio sono solo i file *assume-unchanged* e *skip-worktree*. Riusare
  `working_tree_guard::autostash_refusal`.
- **`--end-of-options` con un tipo e un controllo** che legge i sorgenti: oggi `not_an_option`
  (circa 104 chiamate) rifiuta già i valori che iniziano con `-`. Eccezioni da contare: `git
  submodule` (ancora uno script in 2.56, rifiuta `--end-of-options`: lì `--`), `git lfs`, `bisect`
  (uno script in 2.35), `mergetool`/`difftool`; `rev-parse` lo accetta dalla 2.30.

## Fase 1, fatta (30/11/2026)

- **La tabella**: `crates/ctrlgit-core/src/trust_keys.rs`, 800 righe generate dalle chiavi che
  `git help --config` stampa in Git 2.35.8 e 2.56.0 (1 025 chiavi, unite), più le righe a mano:
  le chiavi di git che l'oracolo non stampa (`filter.*.process`, `filter.*.required`,
  `tar.*.command`, `tar.*.remote`, `sendemail.sendmailCmd`, e due più larghe di git:
  `gpg.*.defaultKeyCommand`, `alias.*.*`), 62 di git-lfs (git-lfs-config(5)) e
  44 di Git Credential Manager (`docs/configuration.md`). Classi: *non esegue*, *esegue*, *esegue
  se* (una regola sul valore), *solo se chiamata* (`alias.*`, tranne quelle che git chiama da
  solo), *controllo suo* (`core.worktree`, `hook.*.event`, `hook.*.enabled`, giudicate in
  `trust.rs`). `advice.*`, `color.*`, `fsck.*`, `fetch.fsck.*`, `receive.fsck.*` hanno una riga
  con `*`; `credential`, `http`, `sendemail`, `sideband` sono sezioni con ambito (la chiave con
  `<url>` o `<identity>` vale come quella senza). `runs_a_command` in `trust.rs` è la lettura della
  tabella; tutti i test di `repo_trust.rs` e gli unitari di `trust.rs` restano verdi.
- **Trovate dalla tabella** (contavano come "non esegue" e il repository si apriva senza domanda;
  ognuna ha un caso nel test `keys_the_review_of_the_table_added_run_commands`, che sul codice di
  prima fallisce su tutti i 44 casi, 17 dei quali aggiunti dalla contro-revisione): `protocol.ext.allow=user` e `protocol.allow=user` (provato
  con Git 2.56: un fetch esegue l'URL `ext::`; test con git vero
  `sec_the_ext_transport_allowed_for_the_user_is_listed_and_runs_on_a_fetch`), `pager.<cmd>` non
  booleano, `remote.<name>.vcs` con un percorso, `submodule.<name>.url` che inizia con `-`,
  `submodule.<name>.gitdir` fuori da `.git/modules`, `init.templateDir`, `gc.recentObjectsHook`,
  `tar.<format>.command`, `sendemail.{toCmd,ccCmd,headerCmd,sendmailCmd}` e `smtpServer` con un
  percorso, `imap.tunnel`, `instaweb.httpd` e `modulePath`, `browser.<tool>.cmd/path`,
  `man.<tool>.cmd/path`, `guitool.<name>.cmd`, `lfs.customtransfer.<name>.args` con qualcosa che
  la shell eseguirebbe, `credential.plaintextStorePath`, `dpapiStorePath`, `gpgPassStorePath` e
  `cacheOptions` diverse da `--timeout=N` (come `store --file=`). In più `trust.rs` prendeva il
  `init.templateDir` anche dalla config del repository per riconoscere gli hook "dell'utente": un
  repository poteva nascondere i suoi hook (test
  `sec_a_template_folder_the_repository_names_does_not_hide_its_hooks`).
- **Chiavi messe tra quelle che eseguono senza che la documentazione lo dica chiaro**:
  `submodule.<name>.gitdir` (git lavorerebbe in una cartella Git che il controllo non legge;
  quella che Git 2.56 scrive, `.git/modules/<name>`, non conta), `init.templateDir` (è certo che
  `git init` copia gli hook del modello; non è stato provato se i cloni dei sottomoduli leggano la
  config locale), `instaweb.modulePath` (moduli di Apache caricati da una cartella scelta),
  `lfs.customtransfer.<name>.args` (solo quando la shell eseguirebbe qualcosa: git-lfs dà
  `path args` alla shell). **Messe tra quelle che non eseguono**, con il motivo nella tabella:
  `credential.trace` di GCM (un file di log; con `traceSecrets` sì, vedi la contro-revisione),
  `trace2.*Target`, `lfs.storage`, `lfs.standalonetransferagent` (nomina un
  agente il cui `path` è altrove), `help.browser`/`web.browser`/`man.viewer` (solo nomi di
  strumenti noti), `uploadpack.packObjectsHook` e `safe.*` (git le legge solo dalla config
  dell'utente e del sistema).
- **Il test** `tests/trust_keys_cover_git.rs` lancia `git help --config` del git installato e
  fallisce su ogni chiave non classificata, con l'elenco; provato con Git 2.35.8, 2.56.0 e quello
  di sistema (2.56.0), e provato che fallisce togliendo una riga solo di 2.35
  (`add.interactive.useBuiltin`) e una solo di 2.56 (`gc.recentObjectsHook`). Per un altro git:
  `PATH=<git>/bin:$PATH cargo test -p ctrlgit-core --test trust_keys_cover_git`.
- **L'ambiente**: `launch_env::forget_the_repository_of_the_environment` toglie `GIT_DIR`,
  `GIT_WORK_TREE`, `GIT_INDEX_FILE`, `GIT_OBJECT_DIRECTORY`, `GIT_ALTERNATE_OBJECT_DIRECTORIES`,
  `GIT_COMMON_DIR`, `GIT_NAMESPACE`, chiamata in `main` dopo i modi askpass/helper/difftool (li
  avvia git e non eseguono niente di un repository) e prima di ogni thread. `GIT_CONFIG_*`,
  `GIT_SSH_COMMAND`, `GIT_CEILING_DIRECTORIES` restano. Test `tests/repository_environment.rs`
  (in un processo figlio).
- **`safe.bareRepository=explicit`**: in `git_command` (`exec::refuse_hidden_bare_repositories`)
  quando la cartella in cui git gira (quella di `-C`, se c'è) non ha un `.git`; non per `git
  config`. Dentro `exec::refusing_bare_repositories` (ambito del thread, come `without_hooks`) lo
  aggiunge anche dove un `.git` c'è. Test `tests/hidden_bare_repository.rs`: un repository bare
  messo nell'albero di un altro, con un commit firmato e il suo `gpg.program`, fa eseguire quel
  programma a un `git log` qualunque; con CtrlGit git lo rifiuta. Provato con Git 2.56: radice,
  sottomodulo, worktree collegato, cartelle dentro `.git`, push e fetch verso un bare su disco
  invariati; Git 2.35 ignora la chiave.

- **Contro-revisione** (subagente indipendente, con prove su Git 2.56 e 2.35): ha trovato
  1. una regressione della prima versione della tabella, le chiavi con una sottosezione scritta
     vuota (`[diff ""] textconv`, `[filter ""] clean`, `merge..driver`, `hook..command`: git le
     esegue per l'attributo `diff=`/`filter=`/`merge=`), che il codice di prima contava e la
     tabella no: ora `split` distingue "nessuna sottosezione" da "vuota" (test
     `sec_a_driver_under_an_empty_subsection_and_a_conditional_include_are_listed`);
  2. `help.autoCorrect` che esegue l'ipotesi (`immediate`, `1`, un numero diverso da 0): un fetch
     di un remoto `foo::bar` esegue l'alias del repository più vicino a `remote-foo`, uno
     qualunque (test `sec_autocorrect_that_runs_an_alias_in_place_of_a_missing_helper_is_listed`,
     prova con git vero);
  3. `includeIf.*.path` (un `onbranch:` vale su un altro ramo e il listing ne lascia fuori il file)
     e `include.path` fuori dalla cartella Git (un file tracciato cambia con un pull): contate;
     `include.path` dentro `.git` no (il test esistente su `core.worktree` ne usa uno);
  4. `credential.traceSecrets` di GCM: contata se non falsa;
  5. `http.sslVerify=false`, `http.sslCAInfo`, `http.sslCAPath`: le credenziali dell'utente vanno
     a chi risponde (un proxy scelto dal repository). Scelta mia, come per `store --file=`: non
     eseguono un comando ma consegnano le credenziali; da togliere se Matteo non le vuole;
  6. le altre variabili di `git rev-parse --local-env-vars` (`GIT_IMPLICIT_WORK_TREE`,
     `GIT_GRAFT_FILE`, `GIT_SHALLOW_FILE`, `GIT_NO_REPLACE_OBJECTS`, `GIT_REPLACE_REF_BASE`,
     `GIT_PREFIX`, `GIT_INTERNAL_SUPER_PREFIX`), tolte anch'esse; non quelle di config;
  7. il test che git funzioni dentro `.git` sotto `explicit` vale solo da Git 2.45 (2.38–2.44 le
     rifiutano): ora ha il controllo di versione.
  Non corretti, nei punti aperti sotto: il `git credential-manager` di *Cloud accounts*
  (`hosting/gcm.rs`) e il clone partono fuori da `git_command`.

- **Seconda contro-revisione** (di `af8ba21`, dalla sessione regista; un secondo commit, non
  un amend):
  1. un remote che è una cartella locale fa girare, a ogni push, `receive-pack` là con i suoi
     hook (`pre-receive`, `update`, `post-receive`) e la sua config, mai letti dalla domanda
     (anche con `safe.bareRepository=explicit`). Scelta di Matteo: contano i percorsi relativi e
     quelli dentro il working tree (`remote.*.url`, `pushurl`; `remote.pushDefault`,
     `branch.*.pushRemote`, `branch.*.remote` solo quando sembrano un percorso; la base di
     `url.*.insteadOf`); non un percorso assoluto altrove né un `file://` là. Le regole ricevono il
     working tree (`runs_a_command_in`). Test
     `sec_a_remote_that_came_with_the_repository_is_listed_and_its_hooks_run_on_a_push`;
  2. `GIT_CONFIG` ereditato faceva leggere a `git config` solo quel file (ogni repository
     "could not be read") e ci mandava le scritture: tolto all'avvio con le altre;
  3. le chiavi di Git for Windows (`core.fscache`, `core.fscacheThreads`, `core.longpaths`,
     `core.useBuiltinFSMonitor`, `core.WSLCompat`, `http.sslAutoClientCert`) sono in una tabella
     loro, "non esegue";
  4. `http.cookieFile` (git riscrive quel file con `http.saveCookies`) e `credential.trace` di GCM
     quando è un percorso: contate. `credential.gitHubHelper`, `gitLabHelper`, `bitbucketHelper`:
     la documentazione di GCM di oggi non le nomina e il sorgente non era raggiungibile; contate
     come "esegue" per la regola del dubbio (versioni vecchie con gli helper della finestra di
     accesso per percorso);
  5. test: in `hidden_bare_repository.rs` l'asserzione su `find_repo_root`, che passava anche
     prima, è tolta; il rifiuto è provato su tutte le piattaforme, il danno (il `gpg.program` del
     bare) solo su Unix; `refusing_bare_repositories` ora è usata nelle due letture nella cartella
     di un sottomodulo (`git/parse.rs`, `read_submodules`), con il test
     `a_submodule_whose_git_folder_is_broken_is_not_read_as_a_bare_repository` (fallisce senza);
     `apps/ctrlgit/tests/startup_environment.rs` controlla che `main` chiami la pulizia
     dell'ambiente dopo i modi askpass/helper e prima di tutto il resto.

- **Contro-revisione del secondo giro** (subagente, prove con git 2.56): `branch.<b>.remote = .`
  (git lo scrive per un ramo che segue un ramo locale) veniva contato: escluso; un nome di
  destinazione di push che non è un remote configurato è un URL per git (`pushRemote = hooksrepo`
  raggiunge la cartella `hooksrepo`): conta se quella cartella c'è nel working tree (le regole
  ricevono i nomi dei remote di tutti gli scope); i file `.git/remotes/<nome>` e
  `.git/branches/<nome>` (git li legge ancora) contano tutti (`legacy_remote_files` in
  `trust.rs`); una base vuota di `url.<base>.insteadOf` conta; i percorsi si giudicano sul valore
  com'è scritto (`" /a"` è relativo per git); `<helper>::` solo all'inizio e con il nome di un
  helper (`./x::y` è un percorso); `file://` con l'host ignorato e i `%XX` decodificati; nessuno
  sguardo al percorso del remote (una condivisione di rete spenta farebbe aspettare l'apertura):
  il confronto con il working tree è sul testo, `.` e `..` risolti, contro il working tree com'è
  dato e com'è su disco. Test
  `sec_other_ways_to_push_to_a_repository_that_came_with_this_one_are_listed`.

- **Contro-revisione di `d249a4d`** (sessione regista): una chiave civetta
  (`remote.vendor.git.prune`, `remote.vendor.git.push`) faceva prendere `vendor.git` per il nome
  di un remote, mentre git, che riconosce un remote solo con `url` o `vcs` (`valid_remote`),
  spingeva nella cartella `vendor.git` e ne eseguiva gli hook: ora un nome è un remote solo con
  `url` (l'ultimo non vuoto) o `vcs` in qualche scope (`remotes_defined` in `trust.rs`; test
  `sec_a_decoy_remote_key_does_not_hide_a_push_to_a_repository_that_came_with_this_one`, i tre
  casi, che fallisce con la regola di prima). `~/x` e `~utente/x` sono percorsi altrove (git
  espande `~`), non relativi; `c:repo.git` è un'unità solo su Windows (altrove ssh verso l'host
  `c`); il percorso su disco del working tree si confronta senza il prefisso `\\?\`. La
  contro-revisione di queste correzioni (subagente, git 2.56 e 2.35) ha trovato ancora: un nome
  nudo raggiunge anche `<nome>.git` (git apre un repository locale con i suffissi di
  `enter_repo`: `branch.main.remote = vendor` spinge in `vendor.git`), e git ignora i remote il
  cui nome inizia con `/` (un `remote./percorso.url` non li rende remote): corretti, test
  `sec_a_push_destination_without_its_git_suffix_or_named_like_a_path_is_listed` (fallisce
  togliendo l'una o l'altra correzione). Resta, basso: `~utente/x` conta come "altrove" anche
  quando `utente` è l'utente stesso e il percorso è dentro il working tree (serve indovinare il
  percorso assoluto).

### Da provare su Windows (spostata nella roadmap, sezione 2, il 01/12/2026)

- `cargo test -p ctrlgit-core --test trust_keys_cover_git` con Git for Windows: le chiavi sue
  che `git help --config` stampa e la tabella non ha vanno aggiunte a `GIT_FOR_WINDOWS`.
- `tests/hidden_bare_repository.rs` e il remote locale di `repo_trust.rs` (il push e l'hook
  sono solo Unix; la lista sì).
- Un remote locale scritto in un'altra forma assoluta dello stesso posto: working tree su
  un'unità mappata (`Z:\repo`) e URL `\\server\share\repo\x`, o nomi brevi 8.3
  (`C:\PROGRA~1`). Il confronto è sul testo (con il working tree com'è dato e com'è su disco,
  senza `\\?\`): queste forme non combaciano e il remote non conta. Servono il percorso assoluto
  della vittima, quindi rischio basso; da provare e, se costa poco, risolvere (per esempio
  `GetFinalPathNameByHandle` sul working tree, mai sul percorso del remote).
- Fase 3: `cargo test -p ctrlgit-core --test discard_invariants_generated` con Git for Windows,
  e il suo tempo. Su Windows CI fa 15 casi (`CI_CASES`), stimati da 60 processi git a caso: se
  stanno ben sotto i 30 s se ne mettono di più, se no di meno. Da guardare: il link
  (`Kind::Link`) è lì un file che nomina la cartella, senza privilegi; `git submodule add` con
  un percorso `C:\…`; `core.autocrlf` (Git for Windows lo accende nella config di sistema: le
  fixture lo spengono nel repository e in ogni sottomodulo, le azioni di CtrlGit leggono la
  config di sistema come per l'utente); la cancellazione delle cartelle dei casi (oggetti in
  sola lettura, `remove_dir_all` può lasciare resti nella cartella temporanea). Poi una corsa da
  qualche centinaio di casi (`CTRLGIT_INVARIANT_CASES=300`) per le classi solo di Windows: i nomi
  dei casi sono tutti diversi anche senza maiuscole, quindi un file system che non le distingue non
  cambia niente, ma va visto. Lo stesso su macOS (50 casi in CI).

### Da fare dopo l'unione dell'ondata 1 (file della fase 2)

- `ops/nested.rs` (`head_of`, `read_or_git`, `working_status` nella cartella annidata) e
  `ops/submodule.rs` dove legge un sottomodulo: un `.git` rotto fa guardare a git la cartella
  stessa come bare e poi le cartelle sopra, e lì il `.git` c'è, quindi oggi niente `-c`. Avvolgere
  quelle letture in `git::exec::refusing_bare_repositories(|| …)`. Il test da copiare è
  `a_folder_with_a_broken_git_folder_is_refused_inside_refusing_bare_repositories`. **Fatto nella
  fase 4** (01/12/2026; le letture git, non quelle in processo).

### Punti aperti trovati dalla fase 1 (fuori dal suo compito)

- **All'avvio senza un repository**: senza argomento e senza schede salvate, la radice è la
  cartella corrente (`app.rs`, `std::env::current_dir()`); con una cartella data che
  `find_repo_root` non riconosce resta quella cartella. `trust_key` dà `None` (niente `.git` lì),
  quindi nessun controllo di fiducia, e `open_at_startup` lancia git in quella cartella: se è una
  sottocartella di un repository non fidato git usa la sua config (filtri compresi) senza la
  domanda. Il caso bare è chiuso da `safe.bareRepository`; quello non bare no. Proposta: non aprire
  una cartella che non è la radice di un repository (o fare il controllo sulla radice che git
  trova). Tocca `app.rs`, che la fase 2 cambia: dopo l'unione.
- Le letture in processo (gix) non conoscono `safe.bareRepository`: è nel ramo gix di *Tolto dal
  piano*.
- `hosting/gcm.rs` (il `git credential-manager` dell'accesso con GCM, nella cartella temporanea) e
  `ops/clone.rs` lanciano git fuori da `git_command`, quindi senza `safe.bareRepository`; git
  rifiuta comunque un repository di un altro utente (`safe.directory`), e il clone non cerca un
  repository. Da passare dall'aiuto se si vuole la regola senza eccezioni.
- Le righe con `*` che non eseguono (`advice.*`, `color.*`, `fsck.*`, e quelle che git stampa
  già con `*`: `extensions.*`, `feature.*`, `bundle.*.*`, `remotes.*`) non fanno fallire il test
  su una chiave nuova di quelle sezioni.

## Domande che le fasi fanno a Matteo invece di indovinare

- Fase 1: se una chiave ha un comportamento che la documentazione non dice chiaro (esegue o no), la
  si mette tra quelle che eseguono e lo si scrive qui; non serve chiedere. Se `safe.bareRepository`
  cambierebbe ciò che l'utente vede (un repository che prima si apriva), si chiede.
- Fase 4: se le classi trovate sono più di quante una fase ne regga, quali prima.
- Dalla fase 3, due classi che possono essere comportamento voluto (vedi *Fase 3: com'è
  andata*, classi 3 e 9): il checkout verso un ramo che scrive sopra un file ignorato
  dell'utente (com'è in git), e il file ignorato che sta dove git rimette una cartella e va nel
  Cestino, nominato dalla conferma ma in nessuna riga della lista. Fanno quello che fa git; la
  decisione di Matteo è rimandata (01/12/2026): sono nella roadmap, *Bassa priorità*.

## Fase 2: com'è andata (30/11/2026)

- **L'API per la fase 3**: `ops::working_tree_preview(root, &WorkingTreeAction) ->
  AppResult<WorkingTreePreview>`, senza effetti (nemmeno con il Cestino acceso). Le azioni:
  `DiscardFiles(paths)` (verso `HEAD`), `DiscardUnstagedFiles(paths)` (verso l'indice: il
  discard della lista), `DiscardUnstagedChanges(rows)` (*Discard All* della lista),
  `DiscardAll`, `PutBack { target, paths }`, `UndoStashApply`, `Restore { rev, paths,
  remove_if_absent }`, `CheckoutWithAutostash`, `DiscardSubmodule { path, remove_untracked }`,
  `Deinit { path, force }`. La risposta: `lost` (cosa sparisce o viene riscritto: un file, o una
  cartella con `/` finale che va con tutto ciò che contiene; è un soprainsieme: un file dato
  esattamente è nominato anche se non ha niente da perdere), `to_trash` (ciò che il Cestino
  prende prima di git; vuoto a Cestino spento), `aside` (ciò che sta dove git scrive un file e va
  nel Cestino), `kept` (`KeptPath { path, why: KeptWhy }`: `Repository`, `Worktree`,
  `BrokenRepository`, `BareRepository`, `Submodule`, `AssumeUnchanged`, `SkipWorktree`,
  `Ignored`, `Conflict`, `InTheWayRepository`, `InTheWay`, `ChangedSince`, `LeftUntracked`),
  `refusal` (il rifiuto che l'azione incontrerebbe prima di toccare qualcosa).
  `preview.loses(path)` dice se un percorso è coperto; l'invariante della fase 3 è "un file la
  cui istantanea cambia ⇒ `preview.loses(file)`", com'è scritta in
  `tests/working_tree_preview.rs` (`lost_only_what_it_named`) e in
  `tests/discard_invariants.rs`. Due cose che il generatore deve sapere: il contenuto di un
  sottomodulo (`KeptWhy::Submodule`) può cambiare quando il discard lo rimette al commit
  registrato, solo se non costa lavoro suo; l'anteprima dell'autostash non nomina perdite (lo
  stash salva tutto), ma il checkout che segue cambia i file.
- **Com'è fatta**: ogni azione del guard è una lettura che non cambia niente
  (`Guard::plan_discarding`, `Guard::plan_a_restore`, al posto di `before_discarding` e
  `before_a_restore`, che spostavano già nel Cestino mentre leggevano) seguita dai comandi; il
  Cestino prende ciò che la lettura ha deciso (`Guard::bin_planned`). *Discard All* legge i
  repository da tenere prima del `reset`, non più dopo (quelli i cui file erano in stage li
  trovava già `keep_repositories_holding`); i repository annidati del messaggio finale vengono
  dalla stessa lettura, non più da un `ls-files` dopo il clean (`repositories_left` tolta).
- **La conferma**: si apre con la lista dello schermo e legge su un thread
  (`app::prompt_modal::GuardRead`); le note dello schermo restano (repository annidati,
  sottomoduli) e la lettura aggiunge il resto; se la lettura trova un rifiuto il pulsante resta
  spento. `discard_files_asked`, `discard_unstaged_files_asked`,
  `discard_unstaged_changes_asked` e `discard_all_asked` rileggono prima del primo comando e si
  fermano (*Nothing was discarded: the working tree changed since the question*, con i nomi)
  quando perderebbero un percorso che la lettura mostrata non copre; un file già nominato e
  cambiato dopo la domanda non ferma niente. Con la conferma spenta nelle impostazioni il
  discard parte senza lettura mostrata, come prima. Il restore e *Undo Stash Apply* hanno
  l'anteprima ma la loro conferma resta quella che c'era (`uncommitted_paths`, il piano
  dell'undo con il suo controllo); *Discard Submodule Changes* tiene il suo `discards_as`, e il
  suo dialogo ora nomina il repository rotto o bare che tiene invece di elencarne i file.
- **I file *Skip Worktree***: provato con Git 2.56, `restore` (anche `--source=HEAD`),
  `checkout -- .`, `reset` + `checkout`, `stash -u` e `reset --hard` li lasciano com'erano; sono
  nominati come tenuti (solo quelli su disco, fino a mille, e non quelli di uno sparse checkout).
  Non provato con Git 2.35.
- **Numeri**: release, Linux, una copia di `discard-25k` (25 000 file) con 5 000 file
  cambiati e 2 000 non tracciati in 200 cartelle (`bench_discard_confirmation`; il codice di prima
  con una copia non committata dello stesso banco su `657a4b8`), tre corse per lato su una
  macchina carica, quindi intervalli. Dal clic alla domanda completa (la lettura sul thread; prima
  non c'era lettura e la domanda non nominava niente di ciò che la lista non mostra): *Discard all
  changes* 150–226 ms, 4 processi git; *Discard all* della lista 143–236 ms, 3; 20 file e una
  cartella 21–50 ms, 3–4. Il discard confermato rilegge: *Discard all changes* 1,32–2,15 s contro
  1,25–2,01 s senza domanda (Cestino spento), 1,24–1,88 s contro 1,16–1,99 s (acceso). Senza
  domanda, prima → dopo: *Discard all changes* 7 → 7 processi a Cestino spento (1,87–2,27 s →
  1,25–2,01 s), 10 → 8 a Cestino acceso; *Discard all* della lista 5 → 5 e 8 → 6; 20 file e una
  cartella 3 → 5 processi a Cestino spento (97–141 ms → 112–173 ms: le due letture della
  cartella non tracciata), 7 → 7 a Cestino acceso. Niente git né disco per frame nel dialogo: la
  nota è scritta una volta sul thread della lettura.
- **La contro-revisione** (subagente indipendente, senza build, prove con Git 2.56) ha trovato,
  corretti con un test ciascuno che fallisce senza la correzione: una cancellazione in stage
  ancora su disco (`git rm --cached`, un `.env` ignorato) riscritta dal restore verso `HEAD` e non
  nominata; un file *Assume Unchanged* o *Skip Worktree* con una modifica in stage nominato sia
  tenuto sia perso, che col Cestino acceso *Discard all changes* toglieva dalla cartella (difetto
  di prima: provato sul codice di `657a4b8`, il file spariva e il messaggio diceva
  *Discarded*); il checkout del sottomodulo al commit registrato di *Discard Submodule Changes*
  che riscrive file non nominati, un ignorato compreso; l'anteprima di *Undo Stash Apply* che
  poteva cancellare il record dell'apply; una lettura andata in panico che lasciava il dialogo in
  attesa. Lasciati: le risposte di una lettura arrivate a dialogo chiuso restano nella memoria di
  egui fino alla chiusura; un repository incorporato che diventa non tracciato solo dopo il
  `reset` non è più nominato da *Discard All* (lo dice `embedded_left`).
- **La seconda contro-revisione** (sessione regista, su `3407cef`), corretta in un commit dopo:
  il confronto della rilettura con la domanda era quadratico (`unnamed_in`, `exact_files` in un
  `Vec`): 50 000 percorsi 5,8 s, ora 6 ms (insiemi e una ricerca per cartella sopra il percorso;
  `bench_discard_many_paths`); il ricontrollo confrontava con la lettura mostrata, ma *Discard
  all changes* non mostra un elenco, quindi un file salvato dopo l'ultima lettura della lista era
  già nella lettura e andava senza che niente lo nominasse: ora la nota nomina per primo ciò che
  la lettura perderebbe oltre le righe della lista da cui l'azione è partita
  (`WorkingTreePreview::beyond`, senza ciò che sta in mezzo, già nominato, né le cartelle che non
  hanno file); `tests/discard_invariants.rs` torna ad avere l'oracolo indipendente di `git status`
  accanto all'anteprima (esito ⊆ anteprima, esito e anteprima ⊆ righe date); la risposta di una
  lettura arrivata a dialogo chiuso non resta nella memoria di egui; una cartella che la domanda
  nominava file per file e che ora andrebbe intera è detta come tale nel rifiuto. Il discard di
  20 000 file dati uno per uno: 12,5 s e 92 processi git sul codice di prima, 12,3–12,7 s
  confermato (con la rilettura); la sola lettura, sul thread prima della domanda, 4,0 s, quasi
  tutta nel confronto dei pathspec di `git ls-files` (`split_tracked`, che c'era già).
- **La terza contro-revisione** (sessione regista, su `37e1156`), corretta in un commit dopo:
  la lista dell'app elenca ogni file non tracciato (`--untracked-files=all`) mentre la lettura
  nominava una cartella non tracciata intera (`dir/`, come la dà `ls-files --directory`): la nota
  la diceva "non mostrata" in quasi ogni repository, e un file salvato in quella cartella (o in
  una vuota) dopo la domanda passava il ricontrollo e andava senza parola. Ora nel `lost` di
  un'anteprima del guard ogni cartella che va intera è nominata con i file che contiene, letti dal
  disco (una `read_dir` per cartella; il Cestino la prende ancora intera); solo `deinit` e un
  sottomodulo che torna a un commit non ancora scaricato nominano una cartella. I test usano le
  righe dell'app (`-uall`), la fixture degli invarianti ha una cartella non tracciata semplice
  (`drafts/`), e l'oracolo di `git status` non esenta più ciò che il guard dice in mezzo (`aside`).
  Numeri (release, Linux, `discard-25k`, due corse): dal clic alla domanda completa 141–156 ms per
  *Discard all* (7 000 percorsi persi: 5 000 file cambiati e 2 000 non tracciati), 23–32 ms per 20
  file e una cartella; confermato 1,18–1,24 s contro 1,17–1,26 s senza domanda.
- **La quarta contro-revisione** (su `4a39cc0`), ritocchi in un ultimo commit: la cartella
  che va intera era visitata due volte (la ricerca dei repository, poi i file): ora una visita
  sola (`files_unless_a_repository`) e l'anteprima riusa ciò che ha letto. Con 100 000 file non
  tracciati in una cartella sola (`CTRLGIT_BENCH_UNTRACKED_FOLDERS=1`, release, due corse): dal
  clic alla domanda completa 216–225 ms per *Discard all* (prima 230–355 ms, con più carico),
  99–109 ms per 20 file e la cartella (prima 121–147 ms); confermato 3,15–3,16 s contro
  3,09–3,18 s senza domanda a Cestino spento (è `git clean` dei 100 000 file), 1,25–1,36 s
  contro 1,21 s acceso. Su macOS i nomi letti dal disco sono composti (NFC) come git li elenca
  (`gix::utils::str::precompose`, già nel grafo); due nomi non UTF-8 nella stessa cartella si
  leggono uguali e sono nominati una volta (nota nel codice: il discard li rifiuta comunque). Un
  test nuovo, solo Unix: un link in una cartella che va intera è una voce e non è seguito, una
  sottocartella illeggibile è nominata intera.
- **Punti aperti**: un sottomodulo rimesso al commit registrato da un discard di file o da
  *Discard All* (`put_back_discarded_submodules_in`, solo senza modifiche non salvate) scrive
  sopra un file ignorato dove quel commit ha un file, senza dirlo: difetto di prima, nominato
  in `KeptWhy::Submodule`, per la fase 4. Un percorso che la domanda nominava file per file e che alla rilettura è una
  cartella intera (un file ignorato tolto nel frattempo, per esempio) ferma il discard anche se
  non c'è niente di nuovo: un falso positivo raro e prudente, ora detto come tale. I dialoghi di *Deinitialize* e
  *Delete Submodule* non usano ancora l'anteprima di `deinit`. Con il Cestino spento, una
  cartella non tracciata fra i percorsi scelti costa due `git ls-files` in più (la lettura di ciò
  che il clean cancella e di ciò che tiene).

## Fase 3: com'è andata (30/11/2026 – 01/12/2026)

- **Cosa c'è**: `crates/ctrlgit-core/tests/discard_invariants_generated.rs` e il generatore in
  `tests/common/random_repos.rs`, incluso solo da quel test (`#[path]`: gli altri binari di test
  non lo compilano). Per scelta di Matteo (01/12/2026) il test che costruisce e prova i casi è fuori
  dalla suite normale (`#[ignore]`): si lancia a mano prima di una release e dopo ogni cambio al
  guard (`ops/working_tree_guard.rs`, `working_tree_preview.rs`) o ai discard, con `cargo test -p
  ctrlgit-core --test discard_invariants_generated -- --ignored` e le variabili
  `CTRLGIT_INVARIANT_*` (`docs/DEVELOPMENT.md`). I due test del generatore stesso (stesso seme,
  stesso caso; la minimizzazione) restano nella suite: non costruiscono repository, 0,00 s. Nessuna dipendenza nuova, nessuna API nuova, il codice di produzione non è
  toccato. Il generatore è SplitMix64: un seme dà un caso, lo stesso su ogni piattaforma (solo il
  link è costruito diverso dove serve un privilegio). Un caso è un'azione (l'ultima cifra decimale
  del seme: i semi di una corsa la fanno girare, quindi dieci casi di fila provano le dieci
  azioni), il Cestino acceso o spento, da uno a otto elementi, più quello che serve all'azione per
  fare qualcosa (un sottomodulo per `deinit`, uno stash in conflitto per *Undo Stash Apply*…).
  Ogni elemento ha i suoi nomi (`e<id>…`) e contenuti suoi, in una di cinque cartelle (la radice,
  `a/`, `a/b/`, `c/`, `logs/` che è ignorata): toglierne uno lascia gli altri com'erano, e si
  incontrano nelle cartelle che condividono. Gli elementi: un file committato e cosa gli succede
  (modificato, cancellato, in stage, in stage e poi modificato, cancellazione in stage ancora su
  disco, *Assume Unchanged*, *Skip Worktree*, *Assume Unchanged* sopra una modifica in stage,
  diventato una cartella dell'utente o una cartella con un repository; cambiato dal secondo
  commit e/o dal ramo `target`), non tracciato, ignorato, nuovo in stage, ignorato in stage con
  `-f`, cartella non tracciata intera (con un ignorato e cartelle vuote), repository annidato,
  rotto, bare (anche senza `HEAD`), worktree, repository incorporato e sottomodulo (al commit
  registrato, a un altro commit, con lavoro dentro, con un non tracciato, con un ignorato dove il
  commit registrato ha un file, con il `.git` rotto, con un commit che solo il suo `HEAD`
  raggiunge; il sottomodulo anche nascosto, `ignore = all`, e spostato con `git mv`), cartella
  committata diventata un file, ciò che lascia un checkout fermato a metà (con un repository rotto
  accanto), stash applicato in conflitto, link a una cartella fuori dal repository.
- **Le azioni**: le dieci di `WorkingTreeAction`. Si legge l'anteprima come la legge la conferma,
  poi l'azione com'è chiamata: `discard_*_asked` con l'anteprima mostrata, `put_back_half_done`,
  `undo_stash_apply_asked` con il piano letto prima (come la UI), `restore_files_from`,
  `checkout_with_autostash` verso `target`, `discard_submodule_changes` con la sua
  `submodule_discard_preview`, `deinit_submodule`. Le righe date ai discard sono quelle che dà
  l'app: *Discard Changes in Folder…* dà le righe sotto la cartella, mai la cartella. Solo
  `DiscardFiles` (verso `HEAD`, che nessuna finestra chiama: `discard_files_asked` non ha
  chiamanti nella UI) riceve a volte una cartella intera, come permette l'API: le classi viste solo
  lì sono dette "solo API". Il flag del Cestino è globale: un `Mutex`, come negli altri test.
- **Gli invarianti**, ognuno con un nome che non cambia (la chiave dei filtri e del rapporto).
  Contro l'anteprima: `preview-changed-something`, `lost-not-named` (un file la cui istantanea
  cambia, `.git` annidati compresi, è in `preview.loses`; eccezioni: il file di un sottomodulo
  rimesso al commit registrato, solo se ciò che aveva era nel suo `HEAD` e ciò che ha è nel commit
  registrato; e l'autostash, che ha `autostash-lost`: ciò che ogni file cambiato conteneva deve
  essere raggiunto da un ref, un ramo, `HEAD` o uno stash della lista, non solo stare negli
  oggetti), `to-trash-not-lost`, `kept-and-lost`, `kept-changed`, `repository-named-lost`,
  `repository-changed` (anche un file comparso in un repository; i repository li conosce il
  generatore, non il guard), `outside-changed`. Contro l'oracolo: `beyond-what-it-was-given` e
  `index-beyond-what-it-was-given` (ciò che cambia, su disco e nell'indice, è sotto ciò che
  l'azione ha avuto: le righe, i percorsi, il sottomodulo, i file dello stash letti da `git stash
  show --include-untracked`), `staged-work-changed` (un discard delle modifiche non in stage lascia
  l'indice com'era), `refs-changed` (nessun ramo si muove, nessuno stash sparisce; il checkout
  muove `HEAD` e può aggiungere lo stash dove restano le modifiche), `submodule-refs-changed` e
  `submodule-commit-left` (il commit dove era un sottomodulo resta raggiungibile: *Discard
  Submodule Changes* lo dice nella sua domanda, `unreachable_commits`, ed è esentato per il suo
  sottomodulo), `preview-beyond-the-rows`, `app-list-differs-from-git-status`. Sul messaggio:
  `refused-but-changed`, `preview-refused-action-ran`, `failed-but-changed` (un errore semplice
  dopo aver cambiato qualcosa non dice ciò che è successo), `partly-but-nothing-changed`,
  `bin-used-while-off`, `bin-not-said`, `not-in-the-bin` (a Cestino acceso ciò che è andato è nel
  Cestino o in `HEAD`), `kept-repository-not-said`; un panic (di una fixture o del codice) è
  `panicked`, con il seme.
- **L'oracolo**: le righe di `git status --porcelain=v1 -z --untracked-files=all` lette dal parser
  dell'app (`git::parse::parse_status`): una rinomina è una riga con `old_path`, com'è nella lista
  (la prima versione dava l'origine come riga a sé e trovava un difetto che non c'era). Quando git
  rifiuta (un sottomodulo con il `.git` rotto: *gitfile does not point to a valid repository*) lo
  stesso con `--ignore-submodules=all`, più una riga per ogni gitlink dell'indice e di `HEAD`:
  ancora git, non il codice di CtrlGit. In più la lista dell'app (`repo::working_status`, letta in
  processo) deve avere le stesse righe di git, tranne quelle dei sottomoduli e dei repository
  incorporati, che l'app legge a modo suo; questo confronto salta quando la config della macchina
  ha `status.showUntrackedFiles=no` (l'app allora non elenca i non tracciati, com'è chiesto).
- **Minimizzazione e rapporto**: toglie un elemento alla volta finché il caso fallisce ancora con
  lo stesso invariante e la stessa classe nota (o nessuna), e ricomincia; azione, Cestino e nomi
  degli elementi restano. Il rapporto dà, per ogni invariante, azione e classe, il seme del primo
  caso (`CTRLGIT_INVARIANT_SEED=<seme> CTRLGIT_INVARIANT_CASES=1` lo rifà), quanti casi, il caso
  minimo con il suo `CTRLGIT_INVARIANT_ONLY=<id>` (lo rifà senza toccare il codice) e le sue
  violazioni. `CTRLGIT_INVARIANT_VERBOSE=1` stampa righe, anteprima, esito e Cestino;
  `CTRLGIT_INVARIANT_KNOWN=fail` fa fallire anche le classi note. Comandi in `docs/DEVELOPMENT.md`.
- **Tempo** (era "in CI" finché il test era nella suite): un caso lancia in media 59 processi git (costruzione, oracolo, azione,
  controlli; contati con un `git` che conta). Linux, debug: 100 casi da `CI_SEED` in 10,6 s, il
  binario intero (con gli altri due test) 11,0 s; dentro la suite completa, con gli altri binari in
  parallelo, 11,1 s. macOS 50 casi, Windows 15: stime, da provare
  (lista di Windows sopra); il generatore è lo stesso ovunque, quindi i loro casi sono i primi 50 e
  15 di Linux, che qui passano e provano ognuno tutte e dieci le azioni (il test lo controlla su
  ogni piattaforma; con 100 casi controlla anche che ogni azione sia stata eseguita, non solo
  rifiutata). Nessun tipo di repository tolto.
- **La corsa media** (generatore e test finali): 600 casi da cinque semi nuovi (`0x3A01`–`0x3A05`,
  120 ciascuno, cinque processi in parallelo), 14,1–14,7 s per processo, 15 s in tutto; verde con i
  filtri. Per azione (60 ciascuna; fatta / in parte / rifiutata / errore / anteprima
  illeggibile): *Discard All* 12/43/5/0/0, *Discard All Unstaged* 15/37/8/0/0, discard di file
  verso `HEAD` 26/14/20/0/0, discard di file non in stage 30/13/17/0/0, *Put Back* 60/0/0/0/0,
  *Undo Stash Apply* 60/0/0/0/0, restore 55/1/3/1/0, autostash 17/0/37/6/0, *Discard Submodule
  Changes* 50/0/0/0/10, `deinit` 46/0/0/13/1; Cestino spento 297, acceso 303; `git status`
  rifiutato in 37 casi. Violazioni delle classi note: 10 (lista dell'app, cancellazione in stage)
  34, 9 (ignorato in mezzo) 6, 12 (sottomodulo spostato col `.git` rotto) 4, 2 3, 1 2, 3 1, 8 1.
  Per arrivare ai filtri ci sono volute corse di esplorazione (lotti da 300–400 casi in cinque
  processi, più di 30 000 casi in tutto, con il generatore e i filtri che cambiavano): la corsa
  lunga da almeno 5 000 casi, prevista per la fase 4, è stata tolta (*Decisioni prese*, 01/12).
- **Visti fallire, difetti iniettati e tolti** (su `CI_SEED`, poi `git checkout` del codice di
  produzione, che alla fine è senza differenze). Prima della controrevisione e di nuovo sul test
  finale, insieme: l'anteprima pubblica che dimentica il primo percorso perso
  (`working_tree_preview.rs`): `lost-not-named` su *Restore*, *Put Back*, *Undo Stash Apply*,
  *Discard Submodule Changes*, `deinit`, `to-trash-not-lost` (i discard "asked" rifiutano da soli:
  la rilettura non combacia con l'anteprima mostrata); il Cestino dei test che cancella il primo
  file invece di spostarlo (`trash.rs`): `not-in-the-bin`, `bin-not-said`; il guard che non tiene
  più una cartella con un `.git` rotto (`working_tree_guard.rs`): `repository-changed`,
  `repository-named-lost`, `beyond-what-it-was-given`; l'orologio nel seme fa fallire
  `the_same_seed_gives_the_same_case`; una minimizzazione che si ferma alla prima rimozione fa
  fallire `the_minimization_keeps_only_what_the_failure_needs` (7 elementi invece di 2). Le tre
  mutazioni della controrevisione, che il test di prima non vedeva: l'autostash che butta lo stash
  invece di riapplicarlo (`branch.rs`): `autostash-lost`; il discard non in stage con `--staged`
  (`working_tree_guard.rs`): `staged-work-changed`; *Undo Stash Apply* che cancella lo stash
  (`stash.rs`): `refs-changed`.
- **La controrevisione** (subagente indipendente, su una copia privata, con build e prove) ha
  trovato, corretti: `autostash-lost` cieco (bastava che il contenuto fosse negli oggetti, anche
  di uno stash buttato); l'indice mai controllato (un discard non in stage che butta anche lo stage
  passava); i filtri delle classi sugli ignorati che decidevano dal nome (`logs/`, `*.log`) e
  avrebbero nascosto file tracciati: ora il test legge prima dell'azione cosa è ignorato
  (`ls-files --others --ignored`); filtri più larghi della classe (azioni, percorso del pathspec o
  del file in conflitto, ora legati all'elemento); l'ambito di *Undo Stash Apply* preso da tutte le
  righe invece che dallo stash; riferimenti, stash e commit dei sottomoduli mai guardati;
  l'oracolo che, con un `.git` rotto, usava la lista dell'app (il codice sotto prova); la cartella
  data intera, che l'app non manda mai; Windows che con i primi 15 casi non provava mai *Discard*
  di file (ora le azioni girano); la config della macchina che rompeva il confronto delle liste;
  contenuti uguali fra elementi che facevano trovare nel Cestino il file di un altro; i file
  comparsi in un repository; un panic che perdeva il seme; il caso minimo non rifacibile senza
  toccare il codice (`CTRLGIT_INVARIANT_ONLY`); il caso fissato debole (ora un hash di tre casi);
  il Cestino dei test lasciato nella cartella temporanea; *Undo Stash Apply* chiamato senza la
  domanda che la UI usa. Lasciati, detti qui: `lost-not-named` e `preview-beyond-the-rows` usano
  `preview.loses` e `preview.beyond`, che sono il contratto dell'anteprima (il controllo con
  l'ambito, indipendente, c'è accanto); la minimizzazione tiene invariante e classe, non lo
  scenario (il caso minimo può arrivarci per un'altra strada).
- **La seconda controrevisione** (01/12/2026, subagente indipendente sulle correzioni), corretta:
  il filtro della classe 3 assolveva la perdita di qualunque file ignorato durante l'autostash
  (provato: `git clean -fXq` prima dello stash passava la corsa di CI), ora vale solo dove `target`
  ha un file in quel percorso o sopra; la Git directory di un sottomodulo cancellata da un'azione
  non era vista (provato con `deinit`), ora `submodule-git-dir-gone`; il filtro della classe 9 ora
  chiede che il file stia davvero dove git scrive (`HEAD`, l'indice, `target` o la revisione
  ripristinata hanno file sotto, o un file sopra), quello della 8 che l'anteprima non nominasse
  niente come perso, quello della 6 che il file sia dato due volte, quello della 11 due file
  *Skip Worktree* nella stessa cartella; l'autostash può muovere `HEAD` solo su `target`;
  `case_seed` senza overflow. Le due mutazioni ora fanno fallire il test (`autostash-lost`,
  `submodule-git-dir-gone`); i 14 semi della tabella restano ognuno nella sua classe; corsa media e
  1 500 casi in più (`0x3B01`–`0x3B05`) verdi. Lasciato: la riserva dell'oracolo dà una riga a
  ogni gitlink, anche pulito (più larga, mai più stretta). Sulla lista di Windows va anche il confronto
  `dir != root/.git` in `gitlinks` (percorso di `--absolute-git-dir` contro quello canonico).
- **Le classi trovate**, ognuna con il suo filtro nominato e commentato in `KNOWN` (il nome è
  quello del filtro), un seme (generatore finale), il caso minimo che il test stampa
  (`CTRLGIT_INVARIANT_ONLY`) e cosa succede:

  | # | Classe (filtro) | Seme, elementi | Caso minimo | Cosa succede |
  | :--- | :--- | :--- | :--- | :--- |
  | 1 | `submodule-put-back-writes-over-an-ignored-file` | `0x4f105aa64dd59803`, `2` | discard non in stage (Cestino acceso) delle righe sotto `a/`: un sottomodulo al commit prima di quello registrato, con un `cfg` ignorato dove il registrato ha un file | Il punto aperto della fase 2: il ritorno al commit registrato riscrive `cfg`, non nominato e non nel Cestino. Anche *Discard All*, *Discard All Unstaged*, discard verso `HEAD` |
  | 2 | `discard-submodule-does-not-bin-the-ignored-file-it-writes-over` | `0x8d8e45bfdd0e5adc`, `1` | *Discard Submodule Changes* a Cestino acceso, lo stesso sottomodulo | L'anteprima nomina `cfg` come perso ma `to_trash` è vuoto: il file ignorato dell'utente sparisce del tutto anche a Cestino acceso |
  | 3 | `checkout-writes-over-an-ignored-file-the-target-has` | `0x5b7317ce61feb`, `0,2` | autostash; `logs/e0.txt` committato diventato una cartella (ignorata, in `logs/`), `a/b/e2.txt` modificato e cambiato da `target` | Lo stash `-u` non prende gli ignorati e il checkout di `target` scrive `logs/e0.txt` dove c'era la cartella: `notes.txt` va, nessun ref lo raggiunge. È ciò che fa `git checkout`: **domanda a Matteo** |
  | 4 | `a-skip-worktree-pathspec-fails-git-restore-after-the-rest` | `0x170fee68965a7194`, `0,2`; `0x3cc62b23625a33c8`, `2,3,4` | restore da `HEAD~1` di `e0.txt` (*Skip Worktree*) e `a/e2.txt` (in stage); discard verso `HEAD` della cartella `a/` (solo API) che ha come file tracciato solo uno *Skip Worktree* | `git restore` riscrive gli altri, poi fallisce (*did not match any file(s) known to git*): il risultato è solo l'errore di git. L'anteprima non rifiuta |
  | 5 | `the-autostash-goes-on-with-a-skip-worktree-change-the-target-touches` | `0x860b7016dedda19f`, `0,1` | autostash; `logs/e1.txt` *Skip Worktree* cambiato in locale e da `target`, `a/b/e0.txt` diventato una cartella | L'autostash non rifiuta, lo stash non prende la modifica *Skip Worktree*, il checkout rifiuta di nuovo, rimettere i non tracciati fallisce: errore, non "in parte", anche se il testo dice che i file sono nello stash |
  | 6 | `an-assumed-file-with-a-staged-change-given-twice-is-kept-and-lost` | `0x5ce97caccce26332`, `2,4` | discard verso `HEAD` (solo API) di `a/b/e4.txt` (modifica in stage, poi *Assume Unchanged* e cambiato) data con la sua riga e con la cartella `a/b/` | L'anteprima lo dice tenuto e perso, e va: la correzione della fase 2 per *Discard All* non arriva qui |
  | 7 | `restore-does-not-bin-a-skip-worktree-file` | `0xc87c83089d20879a`, `6` | restore da `HEAD~1` di `e6.txt`, *Skip Worktree* cambiato in locale, Cestino acceso | Nominato come perso, ma non nel Cestino (un *Assume Unchanged* sì) |
  | 8 | `everything-stayed-said-as-the-other-changes-discarded` | `0x812aaa4377cc131`, `0,3`; `0x45ff9af761f711d6`, `1` | discard non in stage delle righe di `a/e0.txt` diventato una cartella e di un repository incorporato `a/e3` a un altro commit; discard verso `HEAD` (solo API) della cartella `logs/` con un file diventato una cartella con un repository | Tutto resta, il messaggio dice *Discarded the other changes*: era *Nothing was discarded* |
  | 9 | `an-ignored-file-in-gits-way-goes-to-the-bin-with-no-row` | `0xdef67a5356d58fd`, `0` | *Discard All* a Cestino acceso; la cartella committata `logs/e0/` diventata un file (ignorato) | Il file va nel Cestino come `aside`, e la conferma lo nomina, ma nessuna riga lo mostra (è ignorato). È il disegno di R1/R2: **domanda a Matteo** |
  | 10 | `the-apps-list-leaves-out-a-staged-deletion-still-on-disk` | `0x2ed659721d9e7411`, `2` | una cancellazione in stage ancora su disco (`git rm --cached`) | Fuori dal guard: la lista dell'app (lettura in processo) ha `D  e2.txt` ma non `?? e2.txt`, che `git status` mostra |
  | 11 | `the-apps-list-hides-untracked-files-beside-skip-worktree-files` | `0xb0d4d75d8d969c03`, `0,4,6` | due file *Skip Worktree* in `c/`, un non tracciato in `c/` | Fuori dal guard: con due file *Skip Worktree* in una cartella, la lista dell'app perde i non tracciati lì, sotto o nella cartella sopra (con uno solo no). Forse la stessa radice di FD9 della review del 18/11 (ogni voce *Skip Worktree* letta come uno sparse checkout) |
  | 12 | `a-moved-submodule-with-a-broken-git-loses-its-files` | `0x35cd862575dca3bd`, `3` | *Discard All* a Cestino acceso; un sottomodulo spostato con `git mv` e il suo `.git` rotto | **Il caso del `.git` rotto** (*Da fare dopo l'unione dell'ondata 1*): annullare lo spostamento cancella i file alla nuova posizione, non nominati, non nel Cestino |

  Un file *Skip Worktree* fa da innesco a quattro classi (4, 5, 7, 11): due nella fase 4, due
  nella roadmap; chi le correggerà le può guardare insieme. La classe 12 e la riserva dell'oracolo vengono dal `.git` rotto in un sottomodulo o in
  un repository incorporato (`Inside::BrokenGit`, aggiunto per questo): con quel `.git` `git
  status` del repository intero fallisce, mentre l'anteprima e le azioni vanno avanti. Una classe
  vista prima della controrevisione è sparita: un discard non in stage di una cartella intera con
  dentro un file in conflitto falliva a metà; l'app dà le righe una per una e quella del conflitto
  non è fra le non in stage, quindi non è raggiungibile (nessun filtro).
- **Cosa resta**: le classi 10, 11, 2 e 7 con un test fisso ciascuna e i due compiti dopo
  l'unione (fase 4, fatta il 01/12/2026); le altre otto classi nella roadmap, *Bassa priorità*, con le due
  domande rimandate. Il generatore non
  fa ancora: nomi con spazi, maiuscole o non ASCII (su Windows e macOS due nomi che differiscono
  per le maiuscole sono lo stesso file), file grandi o binari, link dentro le cartelle che vanno
  intere, conflitti di merge (solo quello di uno stash applicato), repository annidati dentro un
  sottomodulo, `core.autocrlf` acceso, la conferma che rilegge dopo un cambiamento (*changed since
  the question*, che ha i suoi test fissi).

## Fase 4: com'è andata (01/12/2026)

- **Classe 10** (`the-apps-list-leaves-out-a-staged-deletion-still-on-disk`): `status_porcelain`
  (`git/inproc.rs`) toglieva dai non tracciati ogni percorso con una riga tracciata, per non dare
  due righe a un file in conflitto; così cadeva anche `?? f` di una cancellazione in stage ancora
  su disco. Ora toglie solo i percorsi in conflitto (`U`, `AA`, `DD`).
- **Classe 11** (`the-apps-list-hides-untracked-files-beside-skip-worktree-files`): non è FD9
  della review del 18/11 (quella era la lista *Locally Ignored Files* di uno sparse checkout, già
  corretta). La radice è in gitoxide (gix-dir 0.32, `resolve_file_type_with_index`): una cartella
  le cui voci dell'indice, due o più, sono tutte *Skip Worktree* e nessuna `UPTODATE` è presa per
  una cartella che uno sparse checkout non-cone lascia fuori, e il walk non ci entra. git elenca i
  non tracciati lì sempre, anche in uno sparse checkout vero (provato con git 2.56, cone e
  non-cone). Correzione in processo, senza git: `entries_to_walk_skip_worktree_folders` trova
  queste cartelle che su disco sono cartelle e marca `UPTODATE` una voce di ciascuna (un file non
  cartella su disco, sotto una cartella che lo è) in una copia dell'indice in memoria; `UPTODATE`
  non va mai su disco e gitoxide non confronta né le voci `UPTODATE` né le *Skip Worktree*. Una
  cartella così che su disco è un file o un link va a git (git elenca il file, gitoxide no):
  costa un processo solo in quel caso. Si corregge così anche uno sparse checkout con un file non
  tracciato in una cartella lasciata fuori (stessa radice, stessa riga di `git status`).
- **Classe 2** (`discard-submodule-does-not-bin-the-ignored-file-it-writes-over`): *Discard
  Submodule Changes* a Cestino acceso mette nel Cestino, prima di `submodule update --checkout`,
  i file ignorati che il ritorno al commit registrato riscrive (al percorso o a una cartella
  sopra): l'anteprima li ha in `to_trash` e `aside`, il risultato in `aside`.
- **Classe 7** (`restore-does-not-bin-a-skip-worktree-file`): `git restore --source --staged
  --worktree` riscrive un file *Skip Worktree* e gli toglie il segno, ma `git status` non lo
  elenca; `plan_a_restore` ora lo aggiunge a ciò che va nel Cestino, come un *Assume Unchanged*
  (`skip_worktree_given`).
- **Le letture dentro `refusing_bare_repositories`**: in `ops/nested.rs` `head_of` e tutta
  `read_nested_repository` (fiducia, `HEAD`, ramo, remote, status); in `ops/submodule.rs`
  `discard_preview` (quindi `submodule_discard_preview` e `why_a_discard_keeps_submodule`),
  `submodule_uncommitted`, `discard_submodule_preview` e la lettura dei file ignorati prima del
  Cestino. Le scritture no: il `-c` arriverebbe agli hook (decisione della fase 1). Le letture in
  processo (gix) prendono ancora il bare: il ramo gix di *Tolto dal piano*; per questo il test
  dell'annidato gira in un processo figlio con `CTRLGIT_NO_INPROC=1`.
- **I test**, visti fallire sul codice di `main` e poi passare: in `tests/discard_invariants.rs`
  `the_apps_list_shows_a_staged_deletion_still_on_disk_as_untracked_too` (mancavano `?? e2.txt` e
  `?? a/e3.txt`), `the_apps_list_shows_untracked_files_beside_skip_worktree_files` (5 righe su 6
  mancanti; il test controlla anche che la lettura sia in processo, e il caso della cartella
  diventata file che va a git), `discard_submodule_changes_bins_the_ignored_file_its_checkout_writes_over`
  (`to_trash` vuoto), `a_restore_bins_a_file_marked_skip_worktree_as_one_marked_assume_unchanged`
  (`e6.txt` non nel Cestino); in `tests/hidden_bare_repository.rs`
  `a_nested_repository_whose_git_folder_is_broken_is_not_read_as_a_bare_repository` (il `HEAD`
  del bare) e `a_submodule_whose_git_folder_is_broken_is_not_read_as_a_bare_repository_by_its_discard`
  (il bare letto, poi *must be run in a work tree*; ora *cannot use bare repository*). Il file ha un
  `Mutex` per il flag globale del Cestino.
- **Il generatore**: tolti i quattro filtri da `KNOWN`. Con i semi delle classi (`CASES=1`) i
  quattro casi passano; la corsa di CI (100 casi da `0x5EED0003`) è verde in 11,3 s, con la sola
  classe 1 ancora filtrata (4 violazioni).
- **Le misure** (`bench_status`, release, Linux; mediane, A/B alternato fra il binario di `main`
  e quello finale, tre coppie per repository): `big-sparse` (100 000 file, cone) 24,5–24,9 → 24,6–
  25,0 ms; indice sparse (100 000 file) 5,6–5,7 → 5,4–5,6 ms, `git status` scelto come prima;
  `big-history` (5 000 modifiche) 58,7–59,6 → 58,6–60,3 ms, e in altre quattro coppie 58,9–65,3
  → 58,3–59,5 (rumore); `discard-25k` 33,5–33,9 → 33,6–34,1 ms; 0 processi git ovunque. Un caso
  nuovo, una copia di `big-history` con i 30 000 file di `src/` *Skip Worktree* e 10 non tracciati
  lì: prima 7,5 ms ma sbagliato (`src/` saltata intera; il bench stesso fallisce sul confronto con
  git), dopo 20,0–20,1 ms e giusto (`git status` 38 ms): il costo di attraversare la cartella, che
  git paga anch'esso. Due cose trovate misurando: la prima versione della passata costava 1,9 ms su
  `big-sparse` (ora salta le voci sotto una cartella mancante con una ricerca binaria e divide con
  `skip_worktree_file_on_disk` le cartelle già guardate: 0,13–0,19 ms); e la copia dell'indice
  scritta dentro `status_porcelain`, anche senza mai eseguirsi, rendeva ogni status di `big-sparse`
  più lento del 10% (24,7 → 27,4 ms, trovato per bisezione: il binario di `main` ricompilato nel
  target della fase è identico byte per byte a quello di riferimento, e ogni altra parte della
  modifica da sola non costa nulla). È un effetto della compilazione attorno al walk di gix: la
  copia sta in una funzione sua, `#[inline(never)]`, con il perché nel commento.
- **`verify`** (sul codice finale, dopo le due controrevisioni): `cargo test --workspace --locked
  --no-fail-fast` 2 590 passati, 0 falliti, 33 ignorati; clippy `-D warnings` pulito su Linux e
  incrociato per Windows e macOS; `fmt --check` pulito; il generatore come sopra (semi delle
  quattro classi e corsa di CI, 11,2 s).
- **Decisioni prese qui** (01/12/2026, senza domanda a Matteo perché dentro le classi): la classe
  11 corretta in processo e non mandando a git (nessun processo in più, tranne una cartella di
  file *Skip Worktree* diventata un file); lo sparse checkout con un non tracciato fuori dal cono
  corretto con lei (stessa radice, ciò che mostra è la riga di `git status`).
- **Trovato, fuori dal compito** (non toccato, nella roadmap, *Trovati dalla fase 4*): il
  restore chiede prima solo quando `git status` elenca il file (`uncommitted_paths`), quindi un
  file *Skip Worktree* o *Assume Unchanged* cambiato in locale si ripristina senza domanda (con il
  Cestino acceso ora ci va; spento si perde); un link *Assume Unchanged* dato a un restore non va
  nel Cestino (`assumed_given`, che serve anche ai discard).
- **La controrevisione** (subagente indipendente, su una copia privata, con git 2.56 e un banco
  che confronta `status_porcelain` con `git status` su decine di script, anche sul codice senza la
  correzione): quattro difetti confermati, tre corretti, ognuno con un test visto fallire senza la
  correzione e passare con:
  - **una regressione della classe 11**: la voce marcata stava sotto un link a una cartella (un
    antenato della cartella *Skip Worktree*, o una cartella fra le due), e gitoxide attraversava il
    link: la lista dava `?? a/b/outside.txt`, un file fuori dal repository, invece di `?? a`. Ora
    ogni cartella sopra la voce marcata dev'essere una cartella su disco, non un link (guardata una
    volta, nella stessa cache); se nessuna voce va bene la lettura va a git.
    Test `the_apps_list_does_not_walk_through_a_link_to_a_folder_of_skip_worktree_files`;
  - **la classe 2 con una cartella dove il commit registrato ha un file** (il caso realistico: la
    cartella tracciata `a/` del `HEAD` del sottomodulo, con un `a/junk.log` ignorato dell'utente,
    e il commit registrato che ha il file `a`): git cancella la cartella con i file ignorati,
    l'anteprima non li nominava e non andavano nel Cestino (provato anche a mano con git 2.56).
    Ora sono nominati e vanno nel Cestino (un repository annidato lì dentro no: vedi la seconda
    controrevisione). Test `discard_submodule_changes_bins_the_ignored_files_of_a_folder_its_checkout_replaces`;
  - **la classe 7 con un link *Skip Worktree***: `skip_worktree_given` prendeva solo i file; ora
    anche i link, come il restore fa con un link non marcato. Test
    `a_restore_bins_a_link_marked_skip_worktree`;
  - **lasciato, domanda a Matteo** (roadmap): con il commit registrato non ancora scaricato
    l'anteprima nomina la cartella intera, ma il file ignorato riscritto non passa dal Cestino;
    correggerlo vuol dire scaricare prima di chiedere o rifiutare, cioè cambiare ciò che l'utente
    vede.
  Tenuto, provato dal revisore: la classe 10 con un ignorato, un gitlink, un link, un file
  diventato cartella, `core.ignoreCase`, un conflitto accanto; la classe 11 con cartelle
  annidate, sottocartelle mancanti, una voce sola, gitlink, cartelle ignorate o repository dentro,
  `.gitignore` *Skip Worktree* mancante, sparse cone, non-cone e con indice sparse, untracked cache,
  maiuscole diverse; nessuna lettura avvolta gira su un altro thread; un sottomodulo e un
  annidato normali si leggono come prima; il generatore con 300 casi da `0x4A01`, `0x1234` e
  `0xBEEF` verde con le sole classi note (la classe 10 dava 16 violazioni con `0x1234` sul codice
  senza correzione).
- **La seconda controrevisione** (subagente indipendente, sulle correzioni dopo la prima, con git
  2.56): la classe 11 confrontata con `git status` su 20 casi scritti a mano e 800 generati a caso
  (cartelle fino a 5 livelli, link, cartelle tolte o diventate file, `ignoreCase`, sparse): 647
  uguali, 127 a git, nessuna differenza. Tre difetti confermati:
  - **una regressione della classe 2, corretta**: il file ignorato va nel Cestino, poi `git
    submodule update --checkout` rifiuta (un repository annidato non ignorato in una cartella dove
    il commit registrato ha un file) e l'errore era quello di git, senza dire che il file era nel
    Cestino. Ora il messaggio lo nomina e dice dov'è (*Moved 'sub/cfg', which going back to … writes
    over, to the Trash, but its HEAD could not go back…*), e il messaggio con le modifiche scartate
    nomina anche i file messi da parte. Test
    `discard_submodule_changes_says_what_went_to_the_bin_when_git_then_refuses`, visto fallire.
    Meglio ancora sarebbe che l'anteprima prevedesse il rifiuto di git e non toccasse niente: nella
    roadmap;
  - **c'era già, domanda a Matteo**: un repository annidato *ignorato* (o in una cartella
    ignorata) dentro una cartella dove il commit registrato del sottomodulo ha un file: git lo
    conta come sacrificabile e `submodule update --checkout` lo cancella con la sua storia e il
    lavoro non salvato, senza che l'anteprima lo nomini (provato con git 2.56). Correggerlo vuol
    dire un rifiuto nuovo (come il restore rifiuta una cartella con un repository dove va un file),
    cioè cambiare ciò che l'utente vede oltre la classe;
  - **basso, nella roadmap**: con `sparse.expectFilesOutsideOfPatterns=true` in uno sparse
    checkout, la lettura in processo dei file marcati (`locally_ignored_files`) li lascia fuori
    tutti, quindi un restore di un file *Skip Worktree* non lo mette nel Cestino (con
    `CTRLGIT_NO_INPROC=1` sì).

## Decisioni prese

- 01/12/2026 (Matteo, alla fine della fase 3, riportato dalla sessione regista: "sì, fai così:
  generatore con ignore e fase 4 piccola, non ora"): il generatore esce dalla suite normale
  (`#[ignore]`, si lancia a mano prima di una release e dopo ogni cambio al guard o ai discard);
  la fase 4 diventa piccola e non si fa ora: le classi 10, 11, 2 e 7 con un test fisso ciascuna,
  più i due compiti di *Da fare dopo l'unione dell'ondata 1*, senza corsa lunga; le altre otto
  classi (1, 3, 4, 5, 6, 8, 9, 12) vanno nella roadmap, *Bassa priorità*; per la 3 e la 9, che
  fanno quello che fa git, la decisione è rimandata.

- 30/11/2026 (Matteo, alle domande della sessione che ha scritto il piano):
  - la conferma dei discard si apre subito e si completa con la lettura del guard, il pulsante
    distruttivo si accende a lettura arrivata ("Dialogo subito, poi completato");
  - il generatore è nostro, con seme e minimizzazione semplice, nessuna dipendenza nuova ("Nostro,
    con seme");
  - lo stash dell'utente con i non tracciati e pull/rebase con autostash, quando si faranno,
    chiederanno nominando cosa perderebbero ("Chiedi, nominando cosa perde");
  - la neutralizzazione a ogni comando, scelta in un primo momento ("Neutralizza a ogni comando"),
    è stata tolta subito dopo (punto seguente).
- 30/11/2026, dopo la contro-revisione del piano (subagente, con prove su Git 2.56): `git help
  --config` è un pavimento e non l'elenco; l'anteprima del guard è senza effetti; i file
  *skip-worktree* entrano nel guard e nel generatore.
- 30/11/2026 (Matteo, alla domanda della fase 2 sul dialogo durante la lettura, che nei client
  professionali non ha un precedente): sotto la lista una riga con la rotella, *Checking what
  else the discard reaches…*; il pulsante distruttivo c'è ma è spento finché la lettura non
  arriva, Cancel ed Esc funzionano subito; all'arrivo la riga diventa le note e il pulsante si
  accende, e se la lettura trova un rifiuto il pulsante resta spento ("Rotella + pulsante
  spento").
- 30/11/2026 (Matteo, "Sì, riducilo", dopo la ricerca sui concorrenti): il piano si riduce alle
  fasi che valgono il loro costo: la tabella completa delle chiavi (con l'ambiente di git pulito e
  `safe.bareRepository`), il guard leggibile, il generatore e ciò che trova. La neutralizzazione a
  ogni comando, gix e gli hook comparsi dopo, la conferma di stash e autostash e `--end-of-options`
  con un tipo vanno nella roadmap a bassa priorità (sezione *Tolto dal piano*): nessun concorrente le
  fa e le CVE note riguardano l'apertura, che CtrlGit già controlla.
- 30/11/2026 (Matteo, alla domanda della seconda contro-revisione della fase 1 su quali remote
  locali contare): "Relativi e interni": un percorso relativo o dentro il working tree conta, un
  percorso assoluto altrove o un `file://` là no (un backup su un altro disco).
- 30/11/2026 (Matteo, alla domanda della fase 1 su dove passare `safe.bareRepository=explicit`):
  "Senza .git": solo dove la cartella in cui git gira non ha un `.git` (un controllo del
  filesystem per ogni git lanciato), non sempre (arriverebbe agli hook dell'utente via
  `GIT_CONFIG_PARAMETERS`: un hook che fa `cd repo.git && git …` fallirebbe, provato) e non solo
  nei punti indicati. Ciò che l'utente vede: una cartella che è essa stessa un repository bare,
  data all'avvio, dà *cannot use bare repository* invece di aprirsi a metà.
