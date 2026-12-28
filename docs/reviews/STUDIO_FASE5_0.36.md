# Studio della fase 5 della 0.36: le perdite che nessuno guarda

Stato: **fatta il 27/12/2026** nei sette passi, com'era stata decisa da Matteo lo stesso giorno ([le domande](#le-domande-per-matteo)); [com'è andata](#comè-andata) è in fondo. È la fase 5 del [piano per radici](PIANO_PER_RADICI.md); le schede dei difetti sono nella
[caccia](CACCIA_PERDITE_DATI_0.35.md). Codice letto e provato su `cc5456d4`. Prove e misure sono fuori dal repository, in `~/.cache/ctrlgit-review/fase5-036/`.
Una contro-revisione indipendente ha provato a smentirlo: ciò che ha trovato è già corretto qui ([in fondo](#che-cosa-ha-cambiato-la-contro-revisione)).

## In una pagina

**Il problema.** Alcune azioni fanno cancellare o riscrivere a git più di ciò che dicono, e nessuno guarda prima. La barra dice che è andata bene.

**Che cosa ho trovato.** Dei 35 difetti **33 ci sono ancora**. Ho rifatto le prove della caccia sul codice di oggi: nel nucleo, con i clic nella finestra, e su Windows per i cinque solo suoi.

| | Difetti |
| :--- | :--- |
| Già chiusi | RESET-5 (dalla fase 1: il rebase è rifiutato con un'operazione ferma), DISCARD-2 (dalla 0.35: dopo il Cestino non gira più `git clean`; provato su Linux) |
| Chiuso a metà | DISCARD-4: un file **nuovo** salvato durante *Discard all* ora resta; la modifica a un file che era pulito si perde ancora |
| Ci sono ancora | gli altri 32 |

**La strada consigliata**: sette passi, ognuno unibile da solo. Quasi tutto si aggancia a letture che ci sono già. In tutto è una fase **L**, non M–L: i difetti sono piccoli, ma sono tanti e diversi.

| Passo | Che cosa cambia per chi usa CtrlGit | Difetti | Taglia |
| :--- | :--- | ---: | :--- |
| 1 | Il fetch automatico non cancella più tag, rami e note che esistono solo qui | 1 | S–M |
| 2 | Il lavoro dentro un sottomodulo non sparisce con un checkout, un merge rifiutato o un *Abort* | 7 | M |
| 3 | *Discard all*, *Hard Reset* e *Restore* toccano solo ciò che hanno nominato | 7 | M |
| 4 | Con lo sparse checkout, e con *Apply Patch*, un file non tracciato non viene sovrascritto | 5 | M–L |
| 5 | Su Windows: nomi che cambiano per le maiuscole, o che Windows non accetta | 5 | M |
| 6 | La pulizia LFS tiene ciò che esiste solo qui | 3 | S |
| 7 | Quattro difetti piccoli e separati | 4 | S |

Resta fuori CINQUEB-4, e un pezzo di CINQUEB-3 ([perché](#che-cosa-resta-fuori)). Se il tempo stringe si rinuncia al 7, poi al 6.

## Gruppo per gruppo

### 1. Il fetch (PUSH-1)

**Oggi.** *Auto-Prune* è acceso di fabbrica e aggiunge `--prune` a ogni fetch e pull. Serve a togliere i rami `origin/...` spariti dal server. Ma se in git hai acceso
`fetch.pruneTags`, o il remoto scarica anche tag, note o rami locali, `--prune` cancella anche quelli che non hai mai pubblicato. Succede da solo, ogni 5 minuti.

**git**: `git fetch --all` con le stesse impostazioni tiene tutto. Cancella solo se hai acceso tu anche `fetch.prune`.

**Faremo**: CtrlGit chiede di potare solo ai remoti che scrivono soltanto in `refs/remotes/`, uno per uno, e da parte sua mai i tag. Per gli altri remoti decide la configurazione di git.
Resta da scegliere che cosa fa il fetch **automatico** quando sei tu ad aver chiesto a git di cancellare: [domanda 1](#le-domande-per-matteo). La stessa regola vale:
- per ogni sottomodulo, che ha i suoi remoti: oggi `--prune` passa anche a loro;
- per *Prune Stale Branches* e *Prune All Remotes*, che oggi cancellano gli stessi tag: toglieranno solo i rami `origin/...`.

**Provato** con git 2.35.8, 2.45.4 e 2.56.0, nelle cinque configurazioni che oggi perdono qualcosa: niente si perde più. Con due remoti, uno solo dei quali sicuro, basta un fetch solo.
Costo: in un remoto che scarica anche tag o note, i rami `origin/...` spariti restano finché non premi *Prune*.
**Superato il 28/12/2026** (rilettura mirata, I6): quel ramo rimasto fermava anche ogni fetch quando sul server `a` diventava `a/b`. Ora a quei remoti CtrlGit chiede prima quali rami non ci sono più e toglie solo quelli.
**Processi in più**: nessuno, la configurazione si legge già senza git.

### 2. I sottomoduli (SOTTOMODULI2-1, CHECKOUT-2, CINQUEB-2, -3, -6, -7, SOTTOMODULI2-4)

| Difetto | Che cosa faremo | Dove si aggancia |
| :--- | :--- | :--- |
| SOTTOMODULI2-1: con `submodule.recurse` un merge rifiutato, *Abort* e *Skip* azzerano ogni sottomodulo | `-c submodule.recurse=false` a merge, cherry-pick, revert, rebase e `am`, in un punto solo. **Non** al pull semplice: lì serve, se arriva il primo sottomodulo (provato) | dove parte ogni git |
| CHECKOUT-2: con `submodule.recurse` il checkout cancella le modifiche nel sottomodulo che si sposta | **rifiutare** e nominare sottomodulo e file, prima dell'autostash. Anche per il bisect, che oggi salta quel controllo (provato) | la lettura dei sottomoduli che si spostano, che c'è già |
| CINQUEB-2: file messi a mano nella cartella di un sottomodulo non scaricato | **rifiutare** e nominarli, come fa già *Update Submodule* | il controllo dei repository, che oggi guarda solo se c'è un `.git` |
| CINQUEB-6: sottomodulo con un nome non UTF-8 (Linux) | **rifiutare** | lo stesso |
| CINQUEB-3: `git init` in una cartella tracciata, dove arriva un file | **rifiutare** per checkout, *Reset Local* e fast-forward | la differenza fra i due commit, che si legge già |
| CINQUEB-7: *Update Submodule* con `update=rebase` | lo stesso controllo del rebase, dentro il sottomodulo | `over_repositories.rs` |
| SOTTOMODULI2-4: *Delete the file* guarda solo il primo livello | guardare ogni livello, come *Delete Submodule* | la sua lettura |

**git** in tutti questi casi cancella in silenzio. Rifiutare è più severo di git, ma è già la regola di CtrlGit per i repository (Matteo, 16/12/2026). Togliere `recurse` da quei comandi non toglie
niente di utile: dalla 2.39.5, la più vecchia che CtrlGit prova, git lì non porta avanti i sottomoduli. Con la 2.35.8 il rebase lo fa, e cancella ciò che hanno dentro.

**Processi in più**: nessuno con `submodule.recurse` spento, com'è di fabbrica. Acceso, un `git status` in ogni sottomodulo che si sposta.

### 3. *Discard all*, *Hard Reset*, *Restore* (DISCARD-4, -7, RESET-6, RESTOREFILE-2, -3, -4, -6)

- **DISCARD-4 e RESET-6, stessa causa**: il Cestino prende i file letti prima, poi git riscrive *tutto*. Ciò che salvi nel frattempo è perso. Faremo un'ultima lettura subito prima che git riscriva. *Discard all* lascia
  stare il file salvato dopo, e lo nomina; *Hard Reset* non può lasciarlo, quindi lo manda nel Cestino con gli altri. `git diff-files` da solo non basta (provato): non vede un file nuovo dove il commit ne ha uno, né uno marcato
  *Assume Unchanged*. Quei percorsi il piano li conosce già: per loro basta guardare il disco.
- **RESTOREFILE-6, la stessa cosa in piccolo**: il *Restore* aspetta in coda e tu salvi il file. Si riusa il confronto con ciò che la domanda aveva mostrato, che c'è già per *Discard*: se c'è qualcosa di nuovo rifiuta.
- **RESTOREFILE-2 e -3**: un file messo al posto di una cartella. I file marcati *Assume Unchanged* o *Skip Worktree* lì dentro entrano nella domanda e nel Cestino; *Restore Folder* nomina ciò che c'è nella cartella.
- **RESTOREFILE-4**: *Remove File* su un nome che oggi è una cartella **rifiuta**, come `git checkout`.
- **DISCARD-7**: un file aggiunto con `git add -N` esce dall'indice e va nel Cestino, come fa già *Discard All*.

**Processi in più**: uno, `git diff-files` senza sottomoduli, solo quando il Cestino ha preso qualcosa. Il resto usa letture che ci sono già.

| Mediana | La lettura in più | `git reset` e `checkout` di oggi |
| :--- | ---: | ---: |
| Linux, 300 000 file | 193 ms | 1 374 ms |
| Windows, 100 000 file | 91 ms | 451 ms |

Resta scoperto il tempo fra quella lettura e git, come con git da solo.

### 4. I file non tracciati (FUZZFILES-1, PICKAPPLY-4, PICKAPPLY-X1, BIGREPO-2, BIGREPO-7)

- **FUZZFILES-1**: in uno sparse checkout git scrive sopra un file non tracciato, mentre altrove rifiuta. La 0.35 ha chiuso checkout, *Undo*, *Redo* e due fast-forward. Mancano *Merge* (anche quando è un fast-forward), pull, rebase,
  cherry-pick, bisect, *Reset Local* e *stash apply*, e tre che la scheda non nomina: revert, *Branch from Stash* e *Apply as Commit*. Provato: si perde in tutti (bisect e gli ultimi tre con git da solo). **Rifiuteremo** con le parole
  che git usa fuori dallo sparse checkout, nel punto dove parte ogni git.
  Guardare i file *aggiunti* non basta: si perde anche con un file modificato di là e tolto di qua, e con una cartella rinominata (provato). Per merge, cherry-pick, revert e stash si chiede a git il risultato (`git merge-tree`, come
  fa già il controllo dei merge rifiutati). Per rebase, serie di commit e bisect vale ogni percorso toccato che l'indice non ha: una cartella rinominata durante un rebase resta scoperta, e va in roadmap.
- **PICKAPPLY-4**: quando la patch non entra, CtrlGit passa da solo all'unione a tre vie, che scrive sopra. Se il motivo è un file non tracciato **rifiuteremo**, come `git apply`. Anche *Test Patch* lo dirà.
- **PICKAPPLY-X1**: *Test Patch* farà la prova solo sull'indice, senza toccare il disco.
- **BIGREPO-2**: accendere lo sparse checkout **rifiuta** e nomina i file marcati che hanno modifiche e finirebbero fuori. La lettura c'è già (la usa *Deinitialize*).
- **BIGREPO-7**: le regole scritte a mano si riconoscono e si mostrano senza poterle modificare, come già quelle non a cartelle.

**Processi in più**: nessuno fuori dallo sparse checkout. Dentro, uno o due per ogni azione, e altri tre solo se un file è davvero lì. `git merge-tree` lì non l'ho misurato: lo faccio prima di scrivere il codice.

| Mediana, sparse checkout | Linux, 300 000 file | Windows, 100 000 file |
| :--- | ---: | ---: |
| Differenza fra due commit | 39 ms | 62 ms |
| 200 commit da riapplicare (Linux), 50 (Windows) | 36 ms | 388 ms |

I due numeri di Windows vengono da un repository con una storia diversa: non si confrontano con Linux. Il secondo è alto: prima di scrivere il codice provo a leggere quei commit senza git, come fa già il controllo dei repository.

### 5. I nomi su Windows (RESTOREFILE-W2, REFS-W1, WINDOWS-W1, WINDOWS-4, DISCARD-W1)

Provati tutti e cinque sul nodo Windows, con il Cestino di prova.

- **RESTOREFILE-W2 e DISCARD-W1**: dove il disco non distingue le maiuscole, `Readme.txt` e `readme.txt` contano come un file solo: nella domanda, nel Cestino e nell'ordine in cui si scrive.
- **REFS-W1**: un ramo o un tag che differisce solo per le maiuscole da uno che c'è già è **rifiutato**, dicendo quale, lettere accentate comprese. Solo dove il disco non le distingue, e non nei
  repository *reftable*, dove i due nomi convivono. Rinominare `feat` in `Feat` resta possibile. Se il primo è impacchettato git li accetta, ma poi cancellare uno toglie anche l'altro. Si prova anche su Linux, con una cartella che
  ignora le maiuscole.
- **WINDOWS-W1**: `aux.h`, `com1.log` e simili non possono entrare in uno stash. *Stash* li **nomina nella domanda** che c'è già per i file che andrebbero persi; il checkout con autostash **rifiuta**.
- **WINDOWS-4**: scartare `odd.` a Cestino spento cancella `odd`. **Rifiutare**.

**Processi in più**: nessuno. REFS-W1 vale anche per macOS, ma lì non è provato.

### 6. La pulizia LFS (BIGREPO-4, LFS-4, LFS-6)

**Oggi** `git lfs prune` guarda solo i commit raggiunti da un ramo. Cancella quindi il contenuto dei commit che esistono solo nel *Reflog* (quelli che *Undo* promette) o in un worktree staccato, e quello che il server non ha mai ricevuto.

**Faremo**: la stessa pulizia, che però chiede al server **ogni** contenuto prima di cancellarlo, anche quelli che nessun ramo raggiunge (`--verify-remote --verify-unreachable --when-unverified=continue`). Ciò che il server non ha resta.
Se il server non risponde, resta tutto. Provato con git-lfs 3.8.1 e il server spento: 3 contenuti su 3 rimasti, dove oggi ne resta uno. È un comando solo, e copre anche gli stash tolti che *Find Dropped Stashes* offre.

Due casi in cui non si pulisce, e si dice perché: un remoto **su disco**, dove git-lfs risponde sempre «c'è» e cancella (provato); e git-lfs prima della 3.5, che non ha quell'opzione.

**LFS-6**: *Push without hooks* userà la lettura delle regole che guarda anche le sottocartelle.

**Processi in più**: nessuno; una richiesta al server, solo durante la pulizia. Quella automatica è spenta di fabbrica, e non deve mai chiedere una password.

### 7. I piccoli (STASHSAVE-6, WORKTREE-8, RESTOREFILE-10, SETTINGS-7)

- **STASHSAVE-6**: *Quick Stash File* su un file rinominato mette via anche il nome vecchio. (Non si può: vedi [com'è andata](#comè-andata).)
- **WORKTREE-8**: *Cancel clone* toglie solo ciò che git ha scritto, e lascia i file messi da te.
- **RESTOREFILE-10**: *Add to .gitignore* e *Track with Git LFS* partono dalla versione nell'indice, se lo sparse checkout ha tolto il file dal disco.
- **SETTINGS-7**: *Import settings* rifiuta un file senza nessuna impostazione di CtrlGit.

**Processi in più**: uno per STASHSAVE-6 e WORKTREE-8, solo in quei casi.

## Il guardiano

Un test che legge i sorgenti e fallisce se un punto nuovo cancella o riscrive i file dell'utente senza il controllo. Oggi `working_tree_rewrites.rs` lo fa per `clean`, `restore`, `reset --hard` e simili. Mancano tre famiglie:

- i comandi che scrivono sui file per un'altra strada: `reset --keep`, `read-tree -u`, `apply --3way`, `sparse-checkout`, `stash branch`, `am --3way`, oltre a merge, rebase e gli altri che passano dal controllo in `git/exec.rs`;
- quelli che tolgono riferimenti od oggetti: `--prune`, `remote prune`, `lfs prune`;
- le cancellazioni fatte da CtrlGit stesso (`remove_file`, `remove_dir_all`): ogni file sorgente ha il suo conto e il suo motivo, e una in più fa fallire il test.

## I test

- **Per ogni difetto** uno visto fallire prima, con il nome della sua scheda. I primi: `sync_background_fetch__keeps_what_exists_only_here`, `branch_checkout__recurse_refuses_over_submodule_changes`,
  `operation_abort__leaves_the_work_in_the_submodules`, `changes_discard_all__keeps_a_file_saved_meanwhile`, `patch_apply__no_three_way_over_an_untracked_file`.
- **Quando non si chiede e non si rifiuta**: sottomodulo pulito con `recurse`; sottomodulo modificato che non si sposta; cartella vuota di un sottomodulo non scaricato; file non tracciato con lo stesso contenuto che arriva, o fuori dalle
  cartelle scelte; patch con conflitto aggiunta/aggiunta su un file tracciato; rami che differiscono per le maiuscole su Linux; `--prune` normale che toglie ancora i rami spariti.
- **Più versioni di git** (2.35.8, 2.39.5, 2.45.4, 2.56) per fetch, sottomoduli e sparse checkout.
- **DISCARD-2 e RESET-5** hanno il loro test, così non tornano.

## Che cosa può rompersi

- **Un rifiuto di troppo** nello sparse checkout: un commit aggiunge un file e il successivo lo toglie. Fuori dallo sparse checkout git si ferma lo stesso; per il rebase quei file CtrlGit li mette già da parte prima.
- **Chi conta su `submodule.recurse`** si vede rifiutare un checkout che prima passava: ma passava cancellando.
- **La pulizia LFS senza rete**, con un remoto su disco o con un git-lfs prima della 3.5 non pulisce più. È voluto, e va detto nella guida e nel pulsante.
- **Il passo 4** è quello con più casi: se rifiuta troppo si nota solo in uno sparse checkout, e il generatore di storie a caso della caccia va fatto girare anche lì, contro git.

## Che cosa resta fuori

- **CINQUEB-4** (basso): un clone non tracciato nella cartella dove, nella stessa serie di cherry-pick, un commit aggiunge un sottomodulo e quello dopo lo cambia in un file. Bisognerebbe cercare cloni sul disco a ogni serie di commit. In roadmap: **fatto quando**
  la serie è rifiutata, senza letture in più dove i commit non aggiungono sottomoduli.
- **CINQUEB-3 per merge, pull, rebase e cherry-pick** (basso): costa una lettura in più a ogni merge. Va con il *clone in una cartella ignorata*, già in roadmap e della stessa forma.
- **CINQUEB-5** e gli altri casi di sicurezza: nella loro voce, solo con il numero.
- I file **ignorati** (fase 9), e ciò che va via con un worktree (fase 6).

## Che cosa non è verificato

- macOS: solo letto. DISCARD-2 nella radice di un volume Windows, come già nella caccia.
- Un server LFS vero: qui è provato solo il server spento; la caccia ne ha usato uno finto. git-lfs prima della 3.8.1. `lfs.storage` condiviso fra due repository: la pulizia di uno tocca l'altro, e il server lo protegge solo in parte.
- Le correzioni sono provate con git da solo (fetch, LFS) o nella caccia (sottomoduli); le altre sono disegnate, non scritte.
- I difetti di Windows sono provati nel nucleo, non con i clic.

## Le domande per Matteo

1. **Il fetch automatico quando sei tu ad aver detto a git di cancellare** (`fetch.prune` con `fetch.pruneTags`, o un remoto che scarica i tag). Consiglio: il fetch **automatico** non cancella mai ciò che esiste solo qui; *Fetch* e *Pull*
   premuti da te seguono git, come dice la regola D15. L'alternativa è seguire git anche in automatico: più coerente, ma un tag mai pubblicato sparisce senza che tu abbia toccato niente.
2. **Un file salvato mentre *Discard all* lavora.** Consiglio: resta com'è, ed è nominato alla fine. L'alternativa è mandarlo nel Cestino con gli altri.
3. **La pulizia LFS chiede al server.** Consiglio: sì; se il server non risponde o non ha un file, quel file resta. L'alternativa è lasciarla com'è e scriverlo nella guida.
4. **Parto con i sette passi in quest'ordine?** Consiglio: sì.

## Che cosa ha cambiato la contro-revisione

I conti e le 33 presenze hanno retto. Quattro correzioni, com'erano scritte, non chiudevano il loro difetto, e una rompeva un caso buono. Ho riprovato io LFS, pull e fetch; per il resto mi baso sulle sue prove:
- **LFS**: mettere da parte i contenuti dei commit non pubblicati ne perdeva alcuni (merge risolti, stash tolti). Ora decide il server, con un comando solo;
- **fetch**: mancavano i sottomoduli, i due *Prune* e il caso di più remoti;
- ***Discard all* e *Hard Reset***: `git diff-files` da solo non vede tutto ciò che git riscrive;
- **sparse checkout**: tre azioni in più, e guardare solo i file aggiunti non bastava. Il passo passa da M a M–L;
- **pull**: togliere `submodule.recurse` anche lì lasciava vuoto il primo sottomodulo che arriva;
- **nomi con le maiuscole**: la rinomina va lasciata, e i repository *reftable* pure.

## Com'è andata

Fatta il 27/12/2026, nei sette passi e in quest'ordine, un commit per passo. Dei 35 difetti 34 sono chiusi e hanno un test; quasi tutti i test nuovi sono stati visti fallire sul codice di prima. Le eccezioni sono RESET-5 e
DISCARD-2, che erano già chiusi, WINDOWS-4, provato solo sul codice nuovo, e i test che controllano quando **non** si rifiuta. Resta CINQUEB-4, con un pezzo di CINQUEB-3, come deciso; CINQUEB-5 è fra i casi di sicurezza. RESTOREFILE-W1, della fase 14, si è chiuso da
solo. Che cosa è cambiato rispetto allo studio:

- **STASHSAVE-6**: a git non si può dare il vecchio nome: salva lo stash e poi si ferma. Si mette via il nome nuovo, poi il vecchio file torna com'è nell'ultimo commit; se lì c'è altro, si toglie solo la cancellazione dallo stage.
- **Sparse checkout**: una serie di commit si segue passo per passo con `git merge-tree`, fino al primo conflitto e per 50 commit al massimo. Lo stash si confronta con l'indice, non con `HEAD`. Il primo pull su un ramo senza commit è guardato anche lui.
- **Maiuscole**: decide il disco, non `core.ignoreCase`, che può venire da un'altra macchina.
- **Pulizia LFS**: si rifiuta anche con un agente di trasferimento proprio per lo stesso server, perché git-lfs può usarlo e lui risponde sempre «c'è».
- **Clone annullato**: si toglie ciò che git scrive, per nome e mai attraverso un collegamento, e git si ferma di colpo: se gli si chiede di finire svuota lui la cartella.
- **File salvati durante uno scarto**: vale anche per un file che era cancellato o pulito quando lo scarto è cominciato, e quando il Cestino non aveva niente da prendere. *Hard Reset* dava per noto tutto ciò che trovava alla fine delle letture: lo ha trovato la regia,
  provando a caso. Ora un salvataggio prima o dopo **ogni** comando git del piano resta o va nel Cestino, in 287 situazioni per ciascuna delle due azioni. Si perde solo ciò che arriva dopo l'ultima occhiata, mentre git sta già scrivendo: nelle prove a caso, da 1 a 24 ms su Linux.
- **Un file al posto di una cartella** tolta a mano: spariva senza essere nominato né passare dal Cestino, se ciò che la cartella aveva era *Assume Unchanged*, un sottomodulo o un file nuovo in stage. Succedeva con *Hard Reset*, con *Discard* della sua riga e con un ripristino. Era già
  nella 0.35: sugli stessi casi a caso perdeva 11 file negli scarti e 1 nei ripristini, ora nessuno.
- **Rinominare `feat` in `Feat`** non funzionava per un ramo non impacchettato, nemmeno con git da solo: ora sì.

**La contro-revisione** ha fatto più giri, con sei revisori e le prove della regia, e ogni giro ha trovato difetti veri nelle correzioni. Anche le ultime correzioni sono state rilette, e la rilettura è servita: una aveva fatto rifiutare ripristini e checkout che andavano bene, e *Hard Reset* perdeva ancora un file salvato dove mancava un sottomodulo. I più seri, nati in questa fase e mai pubblicati: *Prune* poteva riportare un ramo locale al commit del server; un clone annullato poteva
cancellare file che non erano suoi; un file salvato durante uno scarto si perdeva ancora in due casi; nello sparse checkout si perdevano ancora file in sei situazioni. Ciò che ha dimostrato è corretto con un test, o è in roadmap con il suo «fatto quando».

| Confronto con git, a casi generati | Casi | Persi | Rifiuti di troppo |
| :--- | ---: | ---: | ---: |
| Sparse checkout, 13 azioni, prima versione | 4 294 | 0 | 3 |
| ... versione finale, anche fuori dalle cartelle scelte e oltre il primo conflitto | 5 762 | 0 | 0 |
| *Restore*, sonda del revisore: falsi «salvato nel frattempo» | 5 778 | – | 0 |
| *Hard Reset* e *Discard all*, senza salvataggi: file persi e falsi «salvato nel frattempo» | 3 584 | 0 | 0 |
| *Discard* e *Restore* di righe a caso, senza salvataggi | 3 523 | 0 | 0 |

Il confronto dello sparse checkout è misurato su `9ed58de9`: dopo, lì è cambiato solo il modo di chiedere se il ramo ha un commit, e il giro lungo non è stato rifatto.

**I costi.** Fuori dallo sparse checkout merge, rebase e pull non hanno processi git in più. Nello sparse checkout, su Linux con 300 000 file, un merge, un fast-forward o un cherry-pick ne hanno 2 in più: 15–29 ms su 350–570. Una serie ha un `git merge-tree` per
commit: 136 ms su 10,9 s per un rebase di 50 commit. Su Windows ogni processo costa circa 48 ms, quindi circa 2,4 s in più per 50 commit: è una stima dal costo del singolo, il rebase intero lì non è misurato. **Contati dopo** (rilettura mirata del 28/12/2026, e3), sempre e solo nello sparse checkout: *Pull (Merge)* da 4 a 8 processi, anche
senza novità; *Pull (Rebase)* da 5 a 16 con due commit da riapplicare; *Rebase* da 7 a 12; *Pop* da 7 a 10; *Cherry-Pick* da 14 a 17. Su Windows un *Pull (Rebase)*
ha quindi circa mezzo secondo in più (stima, 48 ms a processo). Il controllo dei nomi doppi è una lettura del disco a ogni
aggiornamento della finestra. La pulizia LFS ha tre processi in più e una richiesta al server.
*Hard Reset* e *Discard* hanno un `git diff` in più quando il Cestino non prende niente: con 50 000 file, da 141 a 161 ms su Linux.

**Le suite complete**, sul codice finale (`5c378094`; dopo solo documenti e tre test):

- Linux: 4 207 passati, 0 falliti, 56 ignorati.
- Windows: 4 038 passati, 1 fallito, 57 ignorati, in 83 minuti. Il test caduto è `settings_autocrlf__e2e_a_choice_is_written_off_the_window_thread`: rileggeva `.git/config` con git mentre il git dell'app lo stava
  sostituendo, e Windows ha risposto «unable to access '.git/config': Permission denied». Provato a parte su Windows: 15 letture fallite su 17 087 con un git che scrive, 0 su 4 546 senza. È un difetto del test, non
  dell'app: corretto in `b0d9c8b3` con altri due uguali, che ora aspettano prima il messaggio dell'app. Su Windows sono stati rilanciati solo i gruppi toccati: 86 passati, 0 falliti.
- Clippy pulito, anche incrociato per macOS e Windows.

I giri prima avevano trovato tre difetti veri, corretti: due guardiani delle fasi prima (`c20b9d4b`), e su Windows un processo git in più per ogni tag o ramo nuovo (`c0f82276`). macOS è controllato solo da clippy: la suite la fa GitHub dopo il push.
