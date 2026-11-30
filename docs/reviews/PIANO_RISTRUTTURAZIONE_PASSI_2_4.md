# Piano: ristrutturazione, passo 2 ridotto e passo 4 (le chiavi che eseguono, invarianti generati)

Stato: **in corso** (scritto il 30/11/2026, da `f1e84ec`; ridotto lo stesso giorno, vedi *Decisioni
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
| 3 | 2 | **Il generatore di invarianti** (scelta di Matteo: nostro, con seme): un generatore senza dipendenze nuove costruisce repository a caso con annidati, rotti, bare, embedded, worktree, sottomoduli spostati e nascosti, file *assume-unchanged* e *skip-worktree*, ignorati, in stage, cartelle al posto di file e viceversa; esegue le azioni con anteprima della fase 2, con il Cestino acceso e spento (un `Mutex` per il flag globale del Cestino). Invariante: nulla che l'anteprima non nomini come perso va perso (istantanea dei byte, `.git` annidati compresi), e il messaggio dice ciò che è successo. Al fallimento stampa il seme e minimizza il caso (toglie elementi finché fallisce ancora). In CI pochi casi (sotto i 30 s); `CTRLGIT_INVARIANT_CASES` e `CTRLGIT_INVARIANT_SEED` per le corse lunghe. Il test fisso di oggi resta | `tests/discard_invariants_generated.rs`, un modulo di costruzione dei repository in `tests/common/` | da fare |
| 4 | 3 | **Ciò che il generatore trova**: una corsa lunga (almeno 5000 casi su Linux, i numeri nel piano); ogni classe trovata ha il suo caso minimo come test di regressione e la sua correzione nel guard. Se le classi sono troppe per una fase, la fase si divide e Matteo sceglie | `ops/working_tree_guard.rs`, test | da fare |
| 5 | 4 | **Chiusura**: la review mirata del codice cambiato dal `f1e84ec` (Matteo la avvia con `/revisione-completa`), le sue correzioni, la suite Linux nativa su omarchy (push prima), la lista dei passi per Windows, la roadmap (la voce della ristrutturazione chiusa o con ciò che resta), la riga in `docs/reviews/README.md`, poi la release con `/release` | `docs/ROADMAP.md` | da fare |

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

### Da provare su Windows (nella lista della fase 5)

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

### Da fare dopo l'unione dell'ondata 1 (file della fase 2)

- `ops/nested.rs` (`head_of`, `read_or_git`, `working_status` nella cartella annidata) e
  `ops/submodule.rs` dove legge un sottomodulo: un `.git` rotto fa guardare a git la cartella
  stessa come bare e poi le cartelle sopra, e lì il `.git` c'è, quindi oggi niente `-c`. Avvolgere
  quelle letture in `git::exec::refusing_bare_repositories(|| …)`. Il test da copiare è
  `a_folder_with_a_broken_git_folder_is_refused_inside_refusing_bare_repositories`.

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

## Decisioni prese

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
