# Revisione mirata: quando CtrlGit e git vedono working tree diversi (2026-11-20)

Revisione mirata dopo il caso 37 di `GIT_SEMANTICS_AUDIT.md` (fsmonitor che perde una modifica in
un sottomodulo su Windows: `git add` esce con 0 senza aggiungere nulla). Domanda: dove la vista
del working tree che CtrlGit mostra può differire da quella di git, quali azioni git escono con 0
senza fare nulla, e quali sovrascrivono le modifiche dell'utente.

Stato: **analisi chiusa (due passate); fasi 1–4 fatte (`7308dfc`, `cc64d36`, `6b8a897`, `8b36216`, `3645b71`, 20/11/2026), fase 5 (passata su Windows) da fare**. Decisione di Matteo: CtrlGit ignora il monitor (sezione 6.1). Durante l'analisi nessun file di codice è stato toccato: le prove
sono script con `git` puro e un piccolo binario che chiama le funzioni vere di `ctrlgit-core`
(`ops::discard_files`, `ops::worktree_remove`, `repo::working_status`, …) su repository usa e
getta, sul codice di `main` a `a816f44`. Piano di correzione nella sezione 7.

Ambiente: Linux (omarchy), git 2.56.0, btrfs e tmpfs. Per simulare un monitor che perde eventi
si usa un hook fsmonitor (protocollo v2) che risponde sempre "nessun file cambiato", lo stesso
di `tests/fsmonitor_missed_change.rs`:

```sh
#!/bin/sh
printf 'tok%s\0' "$(date +%s%N)"     # un token nuovo, nessun percorso
```

Preparazione comune ("modifica persa"): repository con `a.txt` e `dir/b.txt` scritti due minuti
prima (niente racy git), `core.fsmonitor=<hook>`, due `git status` (salvano il token e marcano i
file "validi per il monitor"), poi `a.txt` modificato. Da lì `git status` dice *working tree
clean*, `git -c core.fsmonitor=false status` dice ` M a.txt`.

## In breve

| # | Caso | Gravità | Coperto oggi? |
| --- | --- | --- | --- |
| D1 | Discard con il Cestino: la modifica persa non va nel Cestino, poi viene scartata | **perdita di dati** | sì (fase 1) |
| D2 | *Remove Worktree*: rimuove un worktree con modifiche non salvate | **perdita di dati** | sì (fase 1) |
| D3 | *Update Submodules* (anche dopo un checkout): sovrascrive la modifica nel sottomodulo | **perdita di dati** | sì (fase 1) |
| D4 | *Delete Submodule* (`submodule deinit`): cancella il working tree del sottomodulo modificato | **perdita di dati** | sì (fase 1) |
| D5 | *Start Bisect*: il checkout del primo commit sovrascrive la modifica | **perdita di dati** | sì (fase 1) |
| S1 | Lo stato salta fra i due lettori (`status_choice`): file che sparisce e ricompare | azione sbagliata silenziosa (indiretta) | sì: il monitor (fase 1), l'untracked cache (fase 2) |
| S2 | Untracked cache non aggiornata: `git status` mostra un file che non esiste e nasconde quello vero | azione sbagliata silenziosa (Stage → errore, Discard → nulla) | sì (fase 2): CtrlGit mostra i file veri e lo dice; *Refresh Git's View* |
| S3 | Discard di una cartella non tracciata che è un repository: Ok, non succede nulla | azione sbagliata silenziosa | sì (fase 3): rifiutato prima, detto già nella conferma |
| S4 | "Staged N file(s)", "Discarded …" detti senza controllare l'esito | azione sbagliata silenziosa | sì (fase 3): Stage, Unstage, Discard controllati sul refresh che segue |
| S5 | Diff di un file non in stage e messaggio AI letti da `git diff` col monitor: vuoti | cosmetico | sì (fase 1: `git diff` non chiede più al monitor) |
| C1 | Stage di un file che i filtri rendono uguale: sparisce dalla lista, "Staged 1 file(s)" | cosmetico (come git) | come git, nessun avviso (fase 3) |
| W1 | Checkout di un branch con un file che git non può sostituire (su Windows: aperto in un altro programma): esce con 0 a metà, "Checked out", e la lista mostra una modifica che annulla il branch | **azione sbagliata silenziosa**, che diventa perdita se si fa Stage all e commit | sì (fase 3b): errore che nomina i file e dice cosa fare |
| W2 | Stash che non riesce a pulire il working tree: git esce con errore ma lo stash c'è | azione sbagliata silenziosa (CtrlGit dice "fallito", riprovando si fanno due stash) | sì (fase 3b): "The stash was saved, but …" |

W1 e W2 non dipendono dal monitor: li ha trovati la seconda passata (sezione 3.1), chiesta da
Matteo per provare anche ciò che la prima aveva lasciato fuori.

Tutto il resto del punto 1 (filtri, `autocrlf`/`eol`, `filemode`, `symlinks`, sparse, skip-worktree,
assume-unchanged, worktree, `core.worktree`, sottomoduli, split index, index v4, racy git, …) dà
**lo stesso risultato** nei due lettori, o la lettura in-process rinuncia e legge git (sezione 1).

La risposta alla domanda di Matteo ("fsmonitor è il problema principale e il solo? che benefici
ha?") è nella sezione 6.

## 1. Lettura in-process contro `git status`

Confronto di `inproc::status_porcelain` con `repo::working_status_with_git` (lo stesso `git
status --porcelain=v1 -z --untracked-files=all --ignore-submodules=dirty` del refresh), sullo
stesso repository, per ogni configurazione. "Uguale" vuol dire output identico byte per byte.

| Configurazione | Risultato |
| --- | --- |
| `assume-unchanged`, file modificato | uguale (nessuno dei due lo mostra) |
| `skip-worktree` senza sparse, file modificato o cancellato | uguale (nessuno dei due) |
| sparse checkout in cono, file fuori dal cono riscritto su disco | in-process rinuncia (`a skip-worktree file is on disk`), legge git: ` M dir/b.txt` |
| … con `sparse.expectFilesOutsideOfPatterns=true` | uguale (vuoto) |
| sparse index, modifica nel cono | uguale |
| CRLF nell'indice, `autocrlf=true`, file toccato | uguale (pulito) |
| `autocrlf=true`, CRLF → LF su disco | uguale (` M`) |
| `eol=crlf` aggiunto dopo il commit, LF su disco | uguale (pulito) |
| `text=auto` aggiunto dopo un commit con CRLF (serve `--renormalize`) | uguale (pulito) |
| filtro clean che toglie una riga | uguale (` M`: dimensione diversa, git non rilegge il contenuto) |
| filtro in `.gitattributes` senza driver configurato; attributi LFS senza git-lfs | uguale |
| `core.filemode=false` / `true` con `chmod +x` | uguale (pulito / ` M`) |
| `core.symlinks=false`, symlink come file di testo col target; poi cambiato | uguale (pulito / ` M`) |
| `core.ignorecase=true` su file system case-sensitive, rename solo di maiuscole | uguale (` D Readme.md`) |
| `core.ignorecase=true`, `.gitignore` con `new.txt`, file `New.txt` | uguale |
| split index, index v4, `index.skipHash`, `core.checkStat=minimal` | uguale |
| `core.excludesFile`, repository annidato, cartelle vuote e profonde | uguale |
| nomi con `\`, tab, UTF-8 | uguale |
| intent-to-add, nomi non UTF-8 | in-process rinuncia, legge git (voluto) |
| stessa dimensione, mtime rimesso (cambia solo il ctime, stesso secondo) | uguale: **entrambi ciechi** (git senza `USE_NSEC` confronta i secondi) |
| racy git: modifica della stessa dimensione subito dopo la scrittura dell'indice (5 prove) | uguale (` M`) |
| dentro un sottomodulo (file `.git`), superproject con sottomodulo sporco o spostato | uguale |
| worktree collegato; `--separate-git-dir`; `core.worktree` con file `.git` | uguale |
| **fsmonitor che ha perso una modifica** | **diverso**: in-process ` M a.txt`, git vuoto (caso 37) |
| **untracked cache non aggiornata** | **diverso**: in-process `?? dir/new.txt`, git `?? dir/old.txt` (S2) |

Quindi le divergenze vere vengono solo dalle **due cache di git** che gix non usa: il monitor
(`core.fsmonitor`) e l'untracked cache (`core.untrackedCache`, accesa anche da
`feature.manyFiles`). La lettura in-process guarda sempre i file; dove non sa riprodurre git
rinuncia e legge git, e in nessun caso ha dato un risultato sbagliato. Non è stato possibile
provare su Linux il file system case-insensitive vero e il ctime di Windows: sezione 8.

### 1.1 Untracked cache non aggiornata (S2)

git riusa l'elenco dei file non tracciati di una cartella finché i suoi dati di stat (mtime,
dimensione, inode e, con `core.trustctime`, ctime) non cambiano. Su Windows il ctime è la data di
creazione e NTFS riporta dimensione 0 per le cartelle: basta un programma che rimette l'mtime
della cartella (robocopy `/DCOPY:T`, l'estrazione di un archivio, `rsync -a`/`cp -a`, alcune
condivisioni di rete) perché la cache resti indietro.

```sh
git config core.untrackedCache true; git config core.trustctime false   # come su Windows
git config status.showUntrackedFiles all     # gli stessi flag di CtrlGit: la cache si usa
echo x > dir/old.txt; touch -d '2020-01-01 00:00:00' dir
git status; git status                        # la cache si scrive nell'indice (estensione UNTR)
mv dir/old.txt dir/new.txt; touch -d '2020-01-01 00:00:00' dir   # stessa lunghezza del nome
git status --porcelain -uall                  # ?? dir/old.txt   (non esiste)
git ls-files -o --exclude-standard            # dir/new.txt      (giusto)
git clean -n -d; git add -A --dry-run; git stash push -u     # tutti vedono dir/new.txt
```

Risultato importante: solo `git status` usa la cache (git la usa solo per una lettura di tutto
l'albero senza pathspec e con i flag di status). `add -A`, `clean`, `stash -u`, `ls-files -o`
vedono i file veri, anche con il monitor che perde un file nuovo (provato: `status` non lo mostra,
gli altri sì). Quindi niente perdita di dati, solo una vista sbagliata quando legge git.

CtrlGit oggi (binario di prova, `repo::working_status`): senza monitor legge sempre in-process e
mostra il vero (`?? dir/new.txt`); con il monitor acceso alterna i lettori e la lista passa da
`dir/new.txt` a `dir/old.txt` e ritorno. Sul file fantasma: **Stage** → `fatal: pathspec
':(literal)dir/old.txt' did not match any files` (errore incomprensibile per l'utente),
**Discard** → `Ok(())`, `git clean` non trova nulla e il file resta in lista (S2, silenzioso).

## 2. Azioni che escono con 0 senza effetto

Per stage, unstage, discard, stash e commit: cosa controlla CtrlGit dopo git.

- **Stage** (`ops::stage_files`, `stage_all`), **Unstage** (`unstage_files`, `unstage_all`),
  **Discard** (`discard_files`, `discard_unstaged_files`, `discard_unstaged_changes`): nessun
  controllo; la UI scrive "Staged N file(s)", "Unstaged N file(s)", "Discarded …"
  (`app/working_changes.rs`, `app/graph_tab.rs`) appena git esce con 0.
- **Stash** (`ops::stash_push_with_options`): controlla che `stash@{0}` sia cambiato
  (`latest_stash` prima e dopo) e lo dice. Non controlla, con dei percorsi, che *tutti* siano
  finiti nello stash: con il caso 37 corretto non si è trovato un caso che lo richieda.
- **Commit**: git esce con 1 se non c'è nulla in stage (*nothing to commit*), e CtrlGit fa
  `commit -m` senza `-a` né percorsi, quindi registra l'indice com'è. Va bene così. Da sapere:
  `git commit -a` e `git commit -- <file>` col monitor che ha perso la modifica escono con 1
  (*nothing to commit, working tree clean*); se un giorno CtrlGit li usasse, sarebbero ciechi.

Casi trovati (dopo la correzione 37, che ha sistemato `add`, `restore`, `stash`, `checkout`):

| Caso | git | CtrlGit |
| --- | --- | --- |
| S2: Discard del file fantasma della untracked cache | `clean -fd -- :(literal)dir/old.txt` esce con 0, nulla | `Ok(())`, il file resta in lista |
| S3: Discard di una cartella non tracciata che contiene un repository (`?? nested/`) | `clean -fd` salta i repository annidati (serve `-ff`), esce con 0 | `Ok(())`, "Discarded …", la cartella resta |
| C1: Stage di un file che il filtro clean rende identico all'indice | `add` esce con 0, l'indice non cambia, lo stat si aggiorna | il file sparisce, "Staged 1 file(s)": giusto, come git; il messaggio mente un po' |
| Unstage di un file senza nulla in stage | `reset HEAD -- f` esce con 0 | "Unstaged 1 file(s)": innocuo |

Proposta (fase 3): **controllo dopo l'azione senza nessuna chiamata a git in più**. Ogni azione
sui file è già seguita da un refresh, che legge lo stato in-process. Il job lascia nel
follow-up cosa si aspetta (`JobFollowUp::Expect { kind, paths }`: dopo Stage i percorsi non
devono essere più fra i non in stage; dopo Unstage non più fra quelli in stage; dopo Discard in
nessuna delle due liste), e quando arriva il `RepoState` nuovo la UI confronta. Se non torna,
il messaggio diventa un avviso: "Git reported success but 'a.txt' still has unstaged changes:
git may not be seeing this file (its file system monitor or untracked cache). Repository Health
can refresh git's view." Costo: un confronto su una lista già in memoria, solo dopo un'azione,
mai per frame (skill `performance`, regola 1). Il caso C1 non deve dare l'avviso (il file non è
più in nessuna lista: il controllo passa). S3 si previene prima: `split_tracked` sa già
riconoscere un repository annidato (`holds_a_repository` in `ops/index.rs`); CtrlGit dovrebbe
rifiutare con una frase ("'nested/' is a Git repository: CtrlGit does not delete repositories.
Delete the folder from the file manager.") invece di lanciare un `clean` che non farà nulla. Non
proporre `-ff`: GitHub Desktop e VS Code non cancellano repository annidati.

## 3. Perdita di dati quando la vista di git è sbagliata

La correzione 37 fa girare con `-c core.fsmonitor=false` i comandi in
`git/exec.rs` `compares_worktree_with_index` (`add`, `rm`, `mv`, `restore`, `checkout`,
`switch`, `stash`, `reset`, `merge`, `rebase`, `cherry-pick`, `revert`, `pull`, `am`, `apply`,
`clean`, `read-tree`, `checkout-index`). Provato con git puro e poi con le funzioni di CtrlGit:
`-c` passa ai processi figli (`GIT_CONFIG_PARAMETERS`), quindi `pull` → `merge`/`rebase`,
`rebase --autostash`, `stash` e `rm` di un sottomodulo sono coperti. Restano fuori comandi che
**guardano anche loro il monitor** e che CtrlGit esegue:

### D1. Discard con il Cestino (`ctrlgit.discard.moveToTrash`, acceso di default)

`discard_files`, `discard_unstaged_files` e `discard_unstaged_changes` decidono cosa mettere nel
Cestino con `git diff --name-only … [HEAD] -- <paths>` (`changed_files`), che **usa il monitor**;
poi scartano con `git restore`, che non lo usa più. Il file perso dal monitor non va nel Cestino
e viene scartato lo stesso.

```sh
# preparazione "modifica persa"
git diff --name-only -z --no-renames --ignore-submodules=all --diff-filter=d HEAD -- ':(literal)a.txt'
#   (vuoto)
git -c core.fsmonitor=false restore --source=HEAD --staged --worktree -- ':(literal)a.txt'
#   exit 0, a.txt torna a "one": la modifica è persa e non è nel Cestino
```

CtrlGit (`CTRLGIT_TRASH_DIR` su una cartella di prova, Cestino acceso): `discard_files` e
`discard_unstaged_files` → `Ok(())`, `a.txt` scartato, **0 file nel Cestino**. La conferma del
Discard dice all'utente che il file va nel Cestino: è proprio la rete di sicurezza che manca.
Il test `a_change_the_monitor_missed_is_discarded` non lo vede perché gira con il Cestino spento.

Hanno lo stesso difetto (git puro): `git diff`, `git diff HEAD`, `git diff --quiet`, `diff-files`,
`diff-index`, `ls-files -m`, `update-index --refresh` (tutti escono con 0 e non vedono nulla).
`ls-files -o` invece vede i file non tracciati (S2).

### D2. *Remove Worktree* (`ops::worktree_remove`, `remove_worktree_and_branch`)

`git worktree remove` controlla che il worktree sia pulito con un `git status` al suo interno.
Col monitor che ha perso la modifica il worktree sembra pulito e viene rimosso.

```sh
git worktree add -q ../wt -b side; cd ../wt; git config core.fsmonitor <hook>   # (config condivisa)
# preparazione "modifica persa" in ../wt
cd -; git worktree remove ../wt                         # exit 0, cartella rimossa con la modifica
git -c core.fsmonitor=false worktree remove ../wt       # fatal: '../wt' contains modified or untracked files, use --force
```

CtrlGit: `worktree_remove(root, wt, false)` → `Ok(())`, worktree sparito. La finestra di
*Remove Worktree* non legge lo stato del worktree prima (`app/submodules.rs`
`open_remove_worktree`): si affida al rifiuto di git, che qui non arriva.

### D3. *Update Submodules* e l'aggiornamento dopo un checkout

`git submodule update` fa `git checkout <commit>` dentro il sottomodulo, con il monitor del
sottomodulo. È il caso di Matteo: sottomodulo con `core.fsmonitor=true`.

```sh
# superproject che registra sub a v1, sub checked out a v2 con un'aggiunta persa dal monitor
git submodule update                         # exit 0: "checked out …", sub/a.txt torna a v1, MINE perso
git submodule update        # senza monitor: error: Your local changes … would be overwritten by checkout
git -c core.fsmonitor=false submodule update # stesso rifiuto: il -c arriva al checkout del figlio
```

CtrlGit: `ops::update_submodules(root, None, …)` → `Ok(())`, modifica persa. Passa di qui anche
`update_submodules_after_checkout` (l'opzione *Update submodules after checkout*), le azioni del
pannello sottomoduli (`app/actions.rs`) e `worktree_update_submodules`.

### D4. *Delete Submodule* (`ops::deinit_submodule`, `remove_submodule`)

`git submodule deinit` senza `-f` rifiuta un sottomodulo con modifiche locali; col monitor lo
svuota: "Cleared directory 'sub'", exit 0, la modifica non c'è più. Con `-c
core.fsmonitor=false`: "error: the following file has local modifications: sub". (La rimozione
completa di `ops/submodule.rs:325` usa già `deinit -f` dopo la conferma: lì perdere le
modifiche è la scelta dell'utente, ma la conferma dovrebbe saperlo, vedi fase 2.)

### D5. *Start Bisect* (`bisect::bisect_start`)

`git bisect start <bad> <good>` fa il checkout del commit in mezzo:

```sh
# a.txt: v1, v2, v3 nei tre commit; aggiunta persa dal monitor su v3
git bisect start HEAD HEAD~2                 # exit 0, a.txt = "v2": la modifica è persa
git bisect start HEAD HEAD~2   # senza monitor, o con -c core.fsmonitor=false: error: Your local changes … would be overwritten
```

CtrlGit: `bisect_start(root, "HEAD", Some("HEAD~2"))` → `Ok("Bisecting: …")`, `a.txt` = `v2`.
Anche `bisect good/bad/reset` fanno checkout.

### Verificati e a posto

- `git sparse-checkout set` / `reapply` con una modifica persa: git lascia il file e avvisa
  ("not up to date and were left despite sparse patterns"), con o senza monitor.
- `git reset --hard`: CtrlGit chiede sempre conferma, con un testo che non dipende dallo stato
  letto ("Uncommitted changes will be discarded"): nessuna conferma saltata per una vista
  sbagliata.
- stash apply/pop, merge, pull, rebase, cherry-pick, revert, checkout: nella lista, provati dal
  caso 37 o qui (`stash push -u` vede anche i file nuovi persi dal monitor).
- `commit`: registra l'indice; con la lista sopra l'indice è giusto.
- **Git LFS** (git-lfs 3.8.1, release ufficiale): `git lfs pull` sostituisce solo i file che
  sono ancora puntatori, e lascia stare un file `*.bin` modificato e perso dal monitor, con o
  senza monitor. Lettura in-process e `git status` concordano anche con il filtro LFS vero:
  file intatto, toccato con lo stesso contenuto (pulito per tutti e due: gix fa girare il
  filtro come git), cambiato con la stessa dimensione o un'altra, sostituito dal puntatore.
- **Azioni sui conflitti** con una modifica persa in un altro file, nel modo in cui CtrlGit le
  esegue: `merge --abort`, `reset --merge`, `checkout --ours`, `checkout --conflict=merge`,
  `rerere`. La modifica resta, come senza monitor. Il merge tool di CtrlGit salva il file e fa
  `git add`, già nella lista. Il ripristino di un sottomodulo in conflitto passa da
  `submodule update` (D3).
- **Il daemon vero nel layout di Matteo, su Linux.** git 2.56 ha il daemon anche su Linux
  (inotify). Superproject e sottomodulo con `core.fsmonitor=true`, gitdir in
  `.git/modules/sub`, file `.git` e `core.worktree`: 40 modifiche in quattro modi (scrittura in
  coda, file temporaneo e rename come fanno gli editor, cancella e ricrea, troncamento in
  un'altra cartella), ognuna seguita subito da `git status`. **Nessuna persa.** Quindi il caso 37
  non è un difetto del monitor in sé né del layout dei sottomoduli: dipende dal daemon di Git
  for Windows o da qualcosa di quella macchina (sezione 6).

### 3.1 File che git non può sostituire (W1, W2)

Su Windows un file aperto da un altro programma senza condivisione in cancellazione (Visual
Studio, Excel, un antivirus che lo sta leggendo) non si può né cancellare né sostituire. Git for
Windows in quel caso chiede "Unlink of file failed. Should I try again? (y/n)" solo se ha un
terminale (o un programma in `GIT_ASK_YESNO`); CtrlGit lo fa girare senza terminale, quindi git
risponde no da solo e prosegue come git su Linux. Su Linux lo stesso errore si ottiene con la
cartella del file in sola lettura (`chmod a-w dir`):

```sh
git checkout -qb other; echo other > dir/b.txt; git commit -qam o; git checkout -q main
chmod a-w dir                       # dir/b.txt non si può più sostituire
git checkout other                  # error: unable to unlink old 'dir/b.txt': Permission denied
echo $?                             # 0  ← HEAD è su other, dir/b.txt ha ancora il contenuto di main
git status --porcelain              #  M dir/b.txt   (la "modifica" annulla il commit di other)
```

`git switch` fa lo stesso. Le altre si fermano bene: `merge --ff-only` (1), `reset --keep`
(128), `cherry-pick` (128), `rebase` (1), `restore` (255), `reset --hard` (128), `clean` (1),
tutte senza aver spostato HEAD. CtrlGit (`ops::checkout` dal binario di prova): `Ok("Checked out
'other'")`, e la lista dei file mostra ` M dir/b.txt`. Chi a quel punto fa *Stage all* e commit
annulla il lavoro del branch senza saperlo (W1). Vale anche per i checkout fatti dentro altre
azioni (Undo di un checkout, apertura di un branch remoto, *Checkout* dal grafo).

`git stash push` nello stesso caso (W2): crea lo stash, poi non riesce a riportare i file a
`HEAD` ed esce con 128 (*Could not reset index file*). Lo stash c'è e i file sono ancora
modificati. CtrlGit (`stash_push_with_options`) vede l'errore e lo mostra, senza dire che lo
stash è stato salvato: chi riprova ne crea un secondo, e un pop dopo l'altro va in conflitto con
sé stesso. Niente si perde, ma il messaggio è falso. `stash pop` invece si ferma bene (lo stash
resta, *The stash entry is kept*).

Le frasi di git sono in inglese per CtrlGit (`english_messages`), quindi si possono
riconoscere: `unable to unlink old '…'`, `unable to create file …`, `failed to remove …`,
`unable to write file …`.

### La regola da cambiare

> **Superata dalla decisione della sezione 6.1:** CtrlGit spegne il monitor in *tutti* i suoi
> comandi, `status` e `commit` compresi. Quello che segue è la prima proposta, tenuta solo come
> ripiego se la passata su Windows trovasse il refresh troppo lento.

L'elenco dei comandi che spengono il monitor è una lista di inclusione, e ogni comando nuovo che
guarda i file (oggi `diff`, `worktree`, `submodule`, `bisect`) ne resta fuori finché qualcuno
non perde dati. Spegnere il monitor non cambia nulla nei comandi che non lo consultano (log,
config, rev-parse, fetch, push, …): proposta (fase 1) di **rovesciare la regola** e tenere il
monitor solo dove serve e non fa danni:

- `status` (il lettore cronometrato di `status_choice`, che è il solo motivo per cui CtrlGit
  trae beneficio dal monitor);
- `commit` senza `-a`/`--all`/`-i`/`-o`/percorsi (registra l'indice, e se gira col monitor ne
  salva il token: il `git status` dopo resta veloce, la ragione della scelta nel caso 37).

Ogni altro comando: `-c core.fsmonitor=false`. Costo misurato nel caso 37 (stage di un file
46 → 45 ms); per i comandi che non scrivono l'indice nessun costo, per quelli che lo scrivono il
`git status` successivo ricontrolla tutto una volta (37 → 57 ms su 100 000 file), come già oggi
dopo ogni azione sui file.

## 4. `status_choice`: i due lettori in disaccordo

> Con la decisione della sezione 6.1 il monitor non conta più per `status_choice`: i lettori
> si cronometrano solo con lo sparse index, e il disaccordo può venire solo dall'untracked cache.
> Il metodo sotto resta valido per quel caso (fase 2).

Oggi (`repo::working_status`): con il monitor acceso, o con `index.sparse`, ogni repository
cronometra i due lettori e usa il più veloce, ricronometrando l'altro ogni `PROBE_EVERY` (20)
letture. Nessuno dei due output viene confrontato. Con la modifica persa le prime tre letture
del binario di prova danno ` M a.txt`, `""`, ` M a.txt`: quando vince git (repository grande con
il daemon, il caso tipico su Windows) il file non c'è, e compare per una lettura ogni venti. Il
refresh legge `git status` con `GIT_OPTIONAL_LOCKS=0`, quindi non riscrive mai l'indice: la
vista sbagliata di git resta tale finché un altro comando non lo scrive.

**Di chi fidarsi.** Della lettura in-process, sempre, quando i due non concordano: guarda i file,
e nella sezione 1 non ha mai dato un risultato sbagliato (dove non sa, rinuncia e legge git). Le
due fonti di divergenza vista (monitor e untracked cache) sono cache di git, e una cache che
contraddice i file ha torto.

**Come riconoscerlo senza falsi allarmi.** Due letture diverse non bastano: i file possono
cambiare fra l'una e l'altra (una build, l'editor che salva). Proposta: quando `status_choice`
ricronometra l'altro lettore, la lettura diventa un panino *in-process → git → in-process*.
Se le due in-process sono uguali e git è diverso, nulla è cambiato nel frattempo e git ha torto:
nessuna corsa possibile. Costo: una lettura in-process in più ogni venti, mai per frame.

**Cosa fare quando git ha torto.**

1. `status_choice` smette di usare git per quel repository fino al riavvio (o finché un panino
   successivo non torna a concordare due volte di fila): lo stato non salta più.
2. Una nota in *Repository Health* (e nel palette, skill `feature-completeness`): "Git's view of
   the working tree is out of date (its file system monitor or untracked cache missed changes).
   CtrlGit shows the files as they are." con l'azione **Refresh Git's View**. Provato: dopo
   `git -c core.fsmonitor=false -c core.untrackedCache=false status` (con i lock, cioè
   *senza* `GIT_OPTIONAL_LOCKS=0`) il `git status` normale torna giusto in entrambi i casi;
   `update-index -q --refresh` basta per il monitor ma non per l'untracked cache; lo stesso
   status con `GIT_OPTIONAL_LOCKS=0` non ripara nulla. Con il daemon di Git for Windows
   l'azione potrebbe anche fermarlo (`git fsmonitor--daemon stop`; il primo comando dopo lo
   riavvia), da decidere dopo la prova su Windows.
3. Il log (`log::warn`) scrive i due output, per i bug da mandare a git.

Le conferme che dipendono dallo stato (D4 con `-f`, Discard all) vanno costruite sulla lettura
in-process, non sul lettore scelto.

## 5. Cosa si può verificare solo su Windows

Checklist per la passata su Windows (CI bloccata). Ogni riga: cosa fare e cosa aspettarsi.

- [ ] **Il caso di Matteo con il daemon vero.** Sottomodulo con gitdir in `.git/modules`, file
  `.git` e `core.worktree`, `core.fsmonitor=true`: modificare un file con l'editor di CtrlGit e
  con un editor esterno; `git fsmonitor--daemon status` nel sottomodulo; confrontare `git status`
  e `git -c core.fsmonitor=false status`. Capire se il daemon guarda davvero il sottomodulo.
  Su Linux lo stesso layout non perde nulla (sezione 3): controllare quindi anche dov'è la
  cartella (OneDrive, disco di rete, junction), e i due Git (sezione 6.2): con *ciascuno* dei due,
  il Git portable di CtrlGit e quello del terminale, `git --version`, `git --exec-path`,
  `git config --show-origin --show-scope core.fsmonitor` nel sottomodulo; quale daemon gira
  (`Get-Process *fsmonitor* | Select-Object Path`); se la casella dell'installer ha acceso il
  monitor nella config di sistema.
- [ ] **D1–D5 con il daemon vero** (dopo la fase 1): Discard col Cestino, Remove Worktree,
  Update Submodules, Delete Submodule, Start Bisect su una modifica persa (l'hook di prova gira
  anche su Windows, è uno script `sh` di Git for Windows).
- [ ] **Quanto rende il monitor**: `bench_status` su un repository di 100 000 e 600 000 file, con
  e senza daemon, con l'antivirus aziendale: in-process contro `git status` (sezione 6; servono per il testo della scheda, non per la decisione, già presa).
- [ ] **Case-insensitive**: rename solo di maiuscole (`Readme.md` → `README.md`) da Esplora risorse;
  `New.txt` con `.gitignore` che dice `new.txt`; checkout di un branch con due file che
  differiscono solo per le maiuscole (git avvisa "paths have collided"): in-process contro git e
  cosa mostra la lista.
- [ ] **`core.symlinks=false`** (il default senza modalità sviluppatore): symlink del repository
  come file di testo; stage, discard, diff.
- [ ] **`core.autocrlf=true`** dalla config di sistema di Git for Windows: file CRLF, LF, misti;
  `text=auto` aggiunto dopo; in-process contro git (su Linux sono uguali, ma qui la config di
  sistema è un'altra: verificare che la lettura in-process la legga).
- [ ] **Untracked cache su NTFS**: cartella copiata con `robocopy /DCOPY:T` o estratta da uno zip
  dentro il repository, con `feature.manyFiles`: compare il file fantasma di S2?
- [ ] **ctime = data di creazione**: modifica di stessa dimensione con mtime rimesso
  (PowerShell `(Get-Item f).LastWriteTime = …`): entrambi i lettori ciechi come su Linux, o no?
- [ ] **File bloccato da un altro programma** (Excel, Visual Studio, l'antivirus): riprodotto su
  Linux con una cartella in sola lettura (W1, W2, sezione 3.1). Su Windows verificare che Git for
  Windows senza terminale si comporti allo stesso modo (checkout che esce con 0 a metà), e che
  `GIT_ASK_YESNO` gli faccia chiedere "riprovo?" a un programma (fase 3b).
- [ ] **Percorsi oltre 260 caratteri** (`core.longpaths`): in-process contro git.
- [ ] **`core.fscache`** (solo Git for Windows): nessuna divergenza attesa, ma conta nei tempi di
  `status_choice`.
- [ ] **Annullare** un checkout o un discard lungo: resta un `index.lock`? Cosa dice CtrlGit dopo?

## 6. fsmonitor: problema principale, unico, e a cosa serve

**È il problema principale, non l'unico.** Delle divergenze trovate, il monitor è la sola che
porta a **perdere dati** (caso 37 e D1–D5): i comandi di git che lo consultano decidono cosa
fare su una lista di file sbagliata. La seconda è l'untracked cache (S2), che però sbaglia solo
`git status`: le azioni guardano i file veri. Tutte le altre configurazioni provate danno lo
stesso risultato nei due lettori. Restano da provare su Windows il file system case-insensitive
e i file bloccati (sezione 5), che non dipendono dal monitor.

**Cosa dà il monitor a CtrlGit.** Poco, e solo in un punto:

- il refresh di CtrlGit legge lo stato in-process, con gix, che **non usa il monitor**: guarda
  lo stat di ogni file;
- dopo la correzione 37 (e la fase 1 sotto) i comandi che toccano il working tree lo spengono;
- resta il `git status` del lettore cronometrato, che vince solo dove il monitor fa risparmiare
  più del costo di un processo.

Misure su questa macchina (Linux, btrfs, cache del sistema calda, 100 000 file in 1 000 cartelle,
mediana di 9 letture, binario release che chiama le funzioni del refresh):

| | in-process | `git status` |
| --- | --- | --- |
| nessuna cache | 56 ms | 60 ms |
| `core.untrackedCache=true` | 56 ms | 59 ms |
| monitor (daemon di git 2.56) + untracked cache | 56 ms | **41 ms** |

Su Linux il monitor fa risparmiare 15 ms a refresh su 100 000 file. Il numero che conta è quello
di Windows, dove ogni stat passa dal filtro dell'antivirus: lì la lettura in-process di 100 000
file può costare centinaia di millisecondi e il daemon la porta a decine. Il caso già misurato è
lo sparse index da 600 000 file (19 ms con `git status` contro 299 ms in-process, review
2026-11-16), che però dipende dallo sparse index, non dal monitor. Va misurato su Windows (sezione 5).

**Cosa fa CtrlGit con il monitor oggi.** Lo *propone*: *Repository Health* suggerisce
`core.fsmonitor=true` per i repository grandi, anche a livello globale (`ops/speedups.rs`,
`Speedup::FsMonitor`, insieme all'untracked cache). Una config globale accende il daemon in ogni
repository e sottomodulo, quindi anche il sottomodulo di Matteo potrebbe avercelo per questa
strada (da controllare con `git config --show-origin core.fsmonitor` sulla sua macchina).

**Prima raccomandazione** (superata dalla sezione 6.1).

1. **Supportarlo sempre**: è una configurazione dell'utente (regola "User configuration wins"),
   e chi usa git dal terminale su repository enormi ne ha bisogno. Con la fase 1 i comandi di
   CtrlGit non se ne fidano più, e con la fase 2 la vista non salta più: il rischio residuo è
   nullo per i dati e basso per la vista.
2. **Smettere di proporlo per default**, o proporlo solo oltre una soglia alta (ordine di
   300 000 file) dopo la misura su Windows, mai globale e mai nei sottomoduli, con la nota che
   aiuta soprattutto git dal terminale. L'untracked cache invece si può continuare a proporre:
   le azioni non la usano, e con la fase 2 la vista nemmeno.
3. Nota a margine: `fsmonitor_unavailable` dice che il daemon esiste solo su Windows e macOS, ma
   git 2.56 su Linux l'ha avviato e usato in queste prove. Va verificato da quale versione,
   prima di toccare quel testo.

**Prima decisione di Matteo (2026-11-20): non proporlo più, ma tenerlo.** CtrlGit continua a
rispettare il monitor configurato e a permettere di accenderlo e spegnerlo a mano dalle impostazioni,
ma non lo suggerisce più (fase 4).

### 6.1 Dopo la seconda passata: CtrlGit può ignorarlo del tutto

Matteo dubita che valga la pena tenerlo. Due fatti nuovi:

- **Non è dimostrato che sia un bug di Git for Windows.** Lo stesso daemon di git, su Linux, nel
  layout del sottomodulo di Matteo, non ha perso nessuna di 40 modifiche (sezione 3). La causa
  sta nel daemon di Git for Windows *o* in qualcosa di quella macchina: una cartella sincronizzata
  (OneDrive), un disco di rete, il filtro dell'antivirus, un junction nel percorso, due Git diversi
  (quello di CtrlGit e quello del terminale) con daemon diversi. Si capisce solo su Windows
  (sezione 5, prima riga).
- **Per CtrlGit "tenerlo" vuol dire una cosa sola:** usare `git status` come lettore quando con
  il monitor è più veloce (15 ms su 100 000 file su Linux; su Windows da misurare). Le azioni
  non lo usano già più, il refresh in-process non lo può usare.

Quindi c'è una terza strada, oltre a "fidarsi" e "proporlo": **CtrlGit lo ignora in tutti i
suoi comandi**, `status` e `commit` compresi (`-c core.fsmonitor=false` sempre), e non lo
propone più. La configurazione dell'utente resta com'è, git dal terminale continua a usarlo, e
la scheda di Settings permette ancora di spegnerlo o accenderlo.

| | Fidarsi a metà (la prima proposta) | Ignorarlo in CtrlGit (deciso) |
| --- | --- | --- |
| Perdita di dati da modifiche perse | eliminata | eliminata |
| Stato che salta per il monitor | riconosciuto ogni 20 refresh, poi corretto | **non può succedere**: `git status` non chiede al monitor |
| Codice | regola con eccezioni (`status`, `commit` senza percorsi), panino in `status_choice` per il monitor | una riga in `git_command`; `status_choice` resta solo per lo sparse index |
| Velocità del refresh su repository enormi con il monitor | il più veloce dei due lettori | sempre in-process (o `git status` senza monitor con lo sparse index): su Windows da misurare quanto si perde |
| git dal terminale dopo un'azione di CtrlGit | — | il primo `git status` ricontrolla tutto una volta (l'indice non ha più il token): 37 → 57 ms su 100 000 file, già oggi così dopo ogni stage |

Il rischio di "ignorarlo" è uno solo: su un repository enorme su Windows il refresh potrebbe
essere più lento di oggi, se oggi vince `git status` con il monitor. La passata su Windows lo
misura (sezione 5); se il costo fosse inaccettabile, si torna alla colonna di sinistra senza
buttare nulla (le fasi 1 e 4 restano uguali).

**Raccomandazione aggiornata:** ignorarlo in CtrlGit, non proporlo, lasciare la scheda di
Settings per accenderlo o spegnerlo.

**Decisione di Matteo (2026-11-20, seconda): CtrlGit lo ignora.** La scheda di Settings resta per
vedere se il repository ce l'ha e da dove viene, e per spegnerlo o accenderlo a mano, con un avviso
(fase 4). Sostituisce la prima decisione.

### 6.2 Due Git (quello di CtrlGit e quello del terminale) e gix

Domanda di Matteo: su Windows CtrlGit usa un Git portable scelto in Settings
(`git::exec::custom_git_executable`), il terminale un altro, e c'è gix: può venire da lì?

- **gix no.** Non scrive mai l'indice: nessuna scrittura dell'indice in tutto il codice
  (`status_porcelain` lo dice e il codice lo conferma), quindi non può né salvare né rovinare il
  token del monitor o i bit "valido per il monitor" dei file. Legge i file e basta.
- **Due Git diversi, forse.** Su Linux, con un solo git, il layout del sottomodulo non perde
  nulla. Con due Git for Windows le differenze possibili sono tre, tutte da guardare su Windows:
  1. **chi ha acceso il monitor**: l'installer di Git for Windows ha la casella *Enable
     experimental built-in file system monitor*, che scrive `core.fsmonitor=true` nella config di
     **sistema** di *quella* installazione (`<Git>\etc\gitconfig`). Il Git portable ha una sua
     config di sistema. Così il terminale può avere il monitor acceso e il Git di CtrlGit no, o
     viceversa, sullo stesso repository e sullo stesso indice;
  2. **quale daemon risponde**: il daemon è un processo del Git che l'ha avviato, e gli altri Git
     gli parlano attraverso una named pipe che dipende dal percorso del working tree. Due versioni
     diverse parlano allo stesso daemon;
  3. **la versione**: un Git più vecchio di 2.36 legge `core.fsmonitor=true` come il nome di un
     hook (il comando `true`, che non stampa nulla). git 2.56, provato qui con un hook che non
     stampa nulla, se ne accorge e ricontrolla tutto; le versioni vecchie non sono state provate.
- Con la decisione presa (CtrlGit lo ignora) nessuna delle tre cambia ciò che CtrlGit fa o mostra.
  Restano utili per spiegare il caso 37, e perché git dal terminale potrebbe continuare a
  sbagliare: la checklist della sezione 5 ha i comandi per capirlo.

## 7. Piano di correzione

Ogni fase è un commit, con `CHANGELOG.md` e `docs/USER_GUIDE.md` dove il comportamento visibile
cambia, il caso nuovo in `GIT_SEMANTICS_AUDIT.md` (38 e seguenti) e la regola nella skill
`git-semantics`. Le fasi 1, 3 e 3b si possono fare in parallelo (file diversi); la 2 dopo la 1.

### Fase 1 — I comandi di CtrlGit non si fidano più del monitor (D1–D5)

**Fatta** (`7308dfc`, 20/11/2026): ogni git che CtrlGit avvia ha `-c core.fsmonitor=false`
per primo, `status`, `commit` e clone compresi; `status_choice` solo per lo sparse index.

- `git/exec.rs`, secondo la decisione della sezione 6.1:
  - **ignorarlo (deciso)**: `-c core.fsmonitor=false` su ogni git che `git_command` avvia,
    e su ogni `Command::new(git)` che non ci passa (il clone, gli strumenti esterni: cercarli).
    `compares_worktree_with_index` sparisce. In `repo::working_status` il monitor non conta più
    per decidere se cronometrare (`fsmonitor_on`): resta solo `index.sparse`;
  - **fidarsi a metà** (solo se la passata su Windows trovasse il refresh troppo lento): sostituire `compares_worktree_with_index` con la regola rovesciata
    (`keeps_fsmonitor(args)`: `status`; `commit` senza `-a`/`--all`/`-i`/`--include`/`-o`/`--only`
    e senza percorsi). Tutto il resto con `-c core.fsmonitor=false`. Leggere il comando dopo i
    `-c` iniziali, come `git_subcommand`.
- Prima e dopo: `bench_status` e lo stage/stage all/commit su 100 000 file con il daemon (i
  numeri del caso 37), nel messaggio di commit.
- Test in `tests/fsmonitor_missed_change.rs` (stesso hook, stessa preparazione):
  - `a_discard_with_the_bin_keeps_a_change_the_monitor_missed`: Cestino acceso con
    `CTRLGIT_TRASH_DIR` su una cartella del test; `discard_files`, `discard_unstaged_files`,
    `discard_unstaged_changes`; il file è nel Cestino con il contenuto modificato;
  - `a_worktree_with_a_change_the_monitor_missed_is_not_removed`: `worktree_remove(…, false)`
    fallisce, la cartella e la modifica restano;
  - `a_submodule_update_never_overwrites_a_change_the_monitor_missed`: hook nella config del
    sottomodulo; `update_submodules` fallisce o lascia il file; il file ha ancora la modifica;
  - `a_submodule_deinit_refuses_a_change_the_monitor_missed`: `deinit_submodule(…, false)`;
  - `bisect_never_overwrites_a_change_the_monitor_missed`: `bisect_start` fallisce, il file resta;
  - unit test in `exec.rs`: ignorandolo, ogni comando ha `core.fsmonitor=false` (anche
    `status` e `commit`); fidandosi a metà, quali comandi tengono il monitor (`status`,
    `commit -m`) e quali no (`commit -a`, `commit -- f`, `diff`, `worktree remove`,
    `submodule update`, `bisect start`, `log` innocuo), con i `-c` davanti;
  - ignorandolo, in `tests/status_choice.rs`: con l'hook bugiardo `working_status` dà sempre
    ` M a.txt`, e non cronometra nulla senza `index.sparse`.
- Assert sul repository, non solo su `Ok` (skill `git-semantics` §3).

#### Decisioni prese per la fase 1 (20/11/2026)

- **`git config` resta senza il flag.** Provato con git 2.56: con `-c core.fsmonitor=false`,
  `git config --get core.fsmonitor` risponde `false` e `--get-regexp` elenca anche il `-c`, quindi
  *Repository Health* (il ripiego quando la lettura in-process non riesce) e la scheda di Settings
  leggerebbero il monitor spento. `git config` non consulta mai il monitor: escluderlo non toglie
  nulla. Il flag va in `git::exec::ignore_fsmonitor`, chiamata da `git_command` e dal clone.
- **Gli altri `Command::new(git)`**: il clone ha il flag (il suo checkout, e quello dei
  sottomoduli con `--recurse-submodules`). Restano senza: `git credential` di GCM (nessun working
  tree), `git --version`, `git config -l` delle config di sistema (`inproc::ask_system_files`),
  e i terminali e gli editor che CtrlGit apre (il git dell'utente, che deve continuare a usarlo).
  Il difftool e il merge tool passano già da `git_command`.
- Il `-c` passa anche agli hook e agli alias `!` (`GIT_CONFIG_PARAMETERS`): un hook che chiede
  `git config core.fsmonitor` legge `false`. Accettato. Il test del daemon e del Cancel
  (`a_cancelled_command_leaves_the_fsmonitor_daemon_running`, solo Windows e macOS) riaccende il
  monitor nel suo alias; provato anche su Linux, dove git 2.56 ha il daemon.
- `inproc::fsmonitor_on` tolto: non aveva più chiamanti.
- Il test di `working_status` con l'hook bugiardo è in `tests/fsmonitor_missed_change.rs`
  (`the_status_always_shows_a_change_the_monitor_missed`, anche con git cronometrato come il più
  veloce grazie a `index.sparse`); `tests/status_choice.rs` è rifatto sullo sparse index, con il
  monitor acceso che non fa cronometrare nulla.
- Numeri (100 000 file in 1 000 cartelle, daemon di git 2.56 e untracked cache, Linux, release,
  mediane): stato del refresh 40 → 58 ms (0 processi git), stage di un file 49 → 49 ms, Stage all
  di 10 file 93 → 93 ms, commit 54 → 73 ms, primo `git status` dal terminale dopo un commit
  48 → 70 ms. Su Windows il refresh va misurato (fase 5).
- Punto aperto (fase 4 o dopo): il controllo di fiducia (`trust.rs`) elenca ancora
  `core.fsmonitor` fra le chiavi che eseguono un programma, ma il git di CtrlGit non lancia più
  l'hook; il rischio resta per git dal terminale, quindi la domanda è prudente, non sbagliata.

### Fase 2 — Lo stato non salta più fra i lettori (S1, S2)

**Fatta** (`cc64d36`, 20/11/2026): ogni lettura che cronometra `git status` è un panino
in-process → git → in-process e mostra sempre la lettura in-process; git che contraddice due
letture in-process uguali non si usa più nel repository; nota sopra il grafo e *Refresh Git's
View* (nota, menu *Repository*, palette).

Ignorando il monitor (sezione 6.1) S1 non può più succedere, e la fase resta per l'untracked
cache dove `git status` è ancora cronometrato (sparse index): stesse parti, senza il test con
l'hook bugiardo, e *Refresh Git's View* serve per l'untracked cache e per git dal terminale.

- `git/status_choice.rs`: il panino *in-process → git → in-process* nelle letture di prova; un
  verdetto "git ha torto" per repository (con la soglia di due conferme per tornare a git);
  `times`/log con i due output.
- `ops::refresh_git_view` (Refresh Git's View): `git -c core.fsmonitor=false -c
  core.untrackedCache=false status --porcelain` *con* i lock opzionali.
- *Repository Health*: la nota e l'azione; voce nel palette con il titolo e quando si può usare
  (skill `feature-completeness`, i suoi test lo controllano).
- Test:
  - unit test di `Chooser` con gli output: un disaccordo stabile ferma git; un disaccordo con le
    due in-process diverse non conta (i file sono cambiati);
  - `tests/status_choice.rs`: con l'hook bugiardo, `working_status` dà ` M a.txt` per
    `PROBE_EVERY * 3` letture di fila, anche con git cronometrato come il più veloce
    (`status_choice::record` come nei test che ci sono);
  - `tests/status_choice.rs`: la untracked cache non aggiornata della sezione 1.1
    (`core.trustctime=false`, rename di stessa lunghezza, mtime rimesso con `File::set_modified`
    sulla cartella; su Windows e macOS da verificare) dà sempre `?? dir/new.txt`;
  - `refresh_git_view` ripara `git status` nei due casi;
  - e2e (`app/e2e_tests/changes.rs`): `e2e_a_file_the_monitor_missed_stays_listed` (il file resta
    in lista per molti refresh) e `e2e_repository_health_refreshes_gits_view`.
- Prima e dopo: `bench_status` (il panino costa una lettura in-process ogni venti).

#### Decisioni prese per la fase 2 (20/11/2026)

- Panino anche la prima volta che git si cronometra (repository appena aperto, git cronometrato
  come il più veloce): git non legge mai da solo prima che un panino l'abbia trovato giusto.
  Torna a leggere dopo due panini di fila d'accordo.
- Due letture in-process diverse fra loro (file che cambiano) non contano né contro git né a
  favore. Se la lettura in-process rinuncia, legge git senza verdetto.
- Il verdetto arriva alla UI in `WorkingState::git_view_out_of_date` (anche nel digest del
  refresh), non da `RepoHealth`, che si legge solo all'apertura.
- *Repository Health* è diventata la nota sopra il grafo (`app/git_view.rs`), non Settings →
  Large Repositories (fase 4). *Dismiss* vale finché git non torna giusto.
- *Refresh Git's View* (`ops::refresh_git_view`) è sempre disponibile con un repository aperto,
  perché serve anche a git dal terminale; dopo la riparazione rifà il confronto e dice se git è
  ancora diverso (un altro git con `index.lock`). `git_command` lascia vincere un
  `GIT_OPTIONAL_LOCKS` passato da chi chiama.
- Il log scrive il disaccordo come `warn` solo quando git passa da giusto a sbagliato.
- L'e2e del piano è diventato `e2e_a_file_the_untracked_cache_missed_stays_listed`; i test con
  l'hook bugiardo restano quelli della fase 1.
- Numeri (`bench_status`, sparse index, 2 cartelle su 50, Linux, release, macchina carica):
  mediana della lettura 31,8 → 31,3 ms (100 000 file) e 47,8 → 46,8 ms (600 000); media su 60
  letture con le prove 34,8 → 38,4 ms e 72,0 → 87,3 ms: la lettura di prova, una ogni venti,
  costa ora in-process + git + in-process (circa 800 ms su 600 000 file). Su Windows con
  l'antivirus va misurata (fase 5).
- Punti aperti: su NTFS e APFS va provato che rimettere l'mtime della cartella lasci indietro la
  cache (i test lo controllano come precondizione e falliscono se non succede); fermare il daemon
  di Git for Windows da *Refresh Git's View*, da decidere dopo la fase 5; le conferme che
  dipendono dallo stato (sezione 4) non toccate.
- `verify` su `main` dopo il merge: fmt e clippy puliti; 1803 test passati, 4 falliti, 19
  ignorati, con le sessioni delle fasi 3 e 3b che compilavano (carico 12). I quattro falliscono
  anche senza la fase 2 (provato a `97fee7c`, stesso carico): `e2e_pull_requests_off_…` per una
  corsa che c'era già (nella roadmap), `adversarial_markdown_…` e
  `e2e_every_background_answer_…` per i tempi sotto carico (già nella roadmap),
  `e2e_conflicts_go_to_the_ai_…` passa da solo.

### Fase 3 — Le azioni dicono quando git non ha fatto nulla (S2, S3, S4, C1)

**Fatta** (`6b8a897`, merge `27a019e`, 20/11/2026): Stage, Unstage, Stage All, Unstage All,
Discard e *Discard all* lasciano cosa si aspettano e il refresh che segue lo controlla, senza
git in più; se un file è ancora in lista il successo diventa un avviso. Il Discard di un
repository annidato è rifiutato prima di git, e la conferma lo dice già.

- `JobFollowUp::Expect { kind, paths }` per Stage, Unstage, Discard (file e Discard all),
  controllato all'arrivo del `RepoState` del refresh che segue; nessuna chiamata a git in più.
- Discard di una cartella non tracciata che è un repository: rifiutata prima, con la frase
  della sezione 2.
- Test:
  - core: `discard_files` su `nested/` (repository annidato) torna un errore che dice perché, e
    la cartella resta;
  - e2e: Discard del file fantasma di S2 (con la fase 2 non si vede più: usare un file che git
    non può scartare, per esempio un file `assume-unchanged` passato a mano a `discard_files`, o
    il repository annidato) dà l'avviso e non "Discarded";
  - e2e: Stage del file C1 (filtro clean) **non** dà l'avviso;
  - e2e: Stage normale non dà l'avviso (nessun falso allarme).

#### Decisioni prese per la fase 3 (20/11/2026)

- Il controllo (`app/action_check.rs`, `JobFollowUp::Expect`) si salva all'arrivo del risultato
  del job e si controlla solo sul refresh partito quando la coda dei job è vuota; un altro job
  locale (tranne il commit), un'azione git asincrona o un refresh fallito lo annullano: meglio
  perdere un avviso che darne uno falso. Copre anche Stage All e Unstage All; i duplicati in
  `graph_tab.rs` e `actions.rs` passano da `stage_paths`/`unstage_paths`/`stage_all_changes`/
  `unstage_all_changes`. C1 e l'Unstage di un file senza nulla in stage non danno l'avviso.
- Costo: un confronto con una `HashMap` dei percorsi attesi, sul thread della UI, solo dopo
  un'azione: 2 file attesi su 100 000 in lista 5 ms, 100 000 attesi tutti rimasti 30 ms, liste
  vuote (dopo Stage All o Discard all) uscita immediata.
- Testi dopo la decisione 6.1, senza il monitor: "Not staged: git reported no error, but 'a.txt'
  still has unstaged changes (another program may have changed it again)", "Not unstaged: …",
  "Not discarded: …". *Refresh Git's View* (fase 2) non è nominata nell'avviso: si può
  aggiungere ai casi generici.
- Repository annidato (`?? nested/`): rifiutato solo il percorso che è esso stesso un
  repository (`refuse_nested_repositories`, un `stat` per percorso, sul thread del job), con
  un errore nuovo `AppError::Refused` che si mostra senza "Git error:". *Discard all* (lista e
  grafo) non rifiuta: scarta il resto e nomina il repository rimasto. La conferma lo dice prima
  (`destructive_note`), dalla lista già letta: con `-uall` una cartella elencata con `/` è un
  repository; nessuna lettura del disco per frame.
- Se restano solo sottomoduli o repository annidati e il resto è andato, il messaggio resta di
  successo con ", but …"; altrimenti diventa un avviso.
- Caso 42 (Discard di un sottomodulo a un altro commit: git esce con 0 e non fa nulla): CtrlGit
  lo dice e rimanda a *Discard Submodule Changes*; il comportamento non cambia (decisione di
  Matteo), punto aperto nella roadmap.
- `verify` su `main` dopo il merge: fmt e clippy puliti, 1817 test passati, 0 falliti, 19
  ignorati.

### Fase 3b — File che git non può sostituire (W1, W2)

**Fatta** (`8b36216`, merge `940f710`, 20/11/2026): ogni checkout, switch e `git submodule
update` che git lascia a metà (esce con 0 ma non ha potuto aggiornare dei file) è un errore che
nomina i file e dice cosa fare; lo stash salvato ma non pulito dice che è salvato.
`GIT_ASK_YESNO` rimandato alla fase 5.

- `ops::checkout` (e ogni checkout/switch: Undo di un checkout, branch remoto, apertura di un
  worktree): se git esce con 0 ma su stderr ha scritto `unable to unlink old '…'`, `unable to
  create file …`, `unable to write file …` o `failed to remove …`, l'azione è un **errore** che
  nomina i file e dice cosa fare: "Switched to 'other', but 'dir/b.txt' could not be updated:
  another program may have it open. Close it, then use Discard on that file to bring the branch's
  version." Serve che `git_exec` restituisca anche lo stderr di un successo (oggi finisce solo
  nel log: `GitCommandLogEntry::has_warning` lo riconosce già).
- Meglio ancora su Windows: Git for Windows legge `GIT_ASK_YESNO` per chiedere "riprovo?". CtrlGit
  può fornire un programma (come per `GIT_ASKPASS`, `askpass::let_git_ask`) che apre il suo
  dialogo: "'dir/b.txt' is in use by another program. Close it and press Retry." È ciò che fa il
  terminale di Git for Windows, e risolve W1 prima che succeda. Da verificare su Windows.
- `stash_push_with_options`: quando git fallisce, confrontare comunque `stash@{0}` con quello di
  prima; se è nuovo, dirlo: "The stash was saved, but git could not clean 'dir/b.txt' (in use by
  another program): your changes are both in the stash and in the files."
- Test (cartella in sola lettura su Linux e macOS; su Windows un file aperto senza condivisione,
  `#[cfg(windows)]` con `OpenOptionsExt::share_mode(0)`):
  - core: `a_checkout_that_cannot_update_a_file_is_an_error_that_names_it`, con lo stato del
    repository dopo (HEAD, il file) verificato;
  - core: `a_stash_that_cannot_clean_the_files_says_it_was_saved`;
  - e2e: `e2e_a_checkout_with_a_file_in_use_says_so_and_does_not_report_success`.

#### Decisioni prese per la fase 3b (20/11/2026)

- Errore nuovo `AppError::PartlyDone`, il cui testo è il messaggio stesso; la UI lo riconosce
  dal testo (`ops::is_partly_done`, come "not fully merged"), lo mostra senza "Checkout failed:"
  davanti e come errore. `git_exec_env_with_stderr` per leggere lo stderr di un successo; gli
  altri chiamanti di `git_exec` non cambiano.
- Frasi di git riconosciute (`ops/partial.rs`): `unable to unlink old '…'`, `unable to unlink
  '…'` (un `warning:` per un file che il branch cancella, trovato provando: resta non
  tracciato, Discard lo cancella), `unable to create file …`, `unable to write file …`,
  `failed to remove …`; i percorsi dentro `.git` non contano. Fino a tre file per nome, poi
  "and N more files".
- Coperti: `ops::checkout` (branch, commit, tag, branch remoto), *Create Branch Here*, *Reset
  Local to Here* (si ferma prima di `reset --keep`: prima spostava il branch tenendo la falsa
  modifica), `checkout_with_autostash` (rimette le modifiche e lo dice), Undo e Redo di un
  checkout, bisect (start, good/bad/skip, reset), le pull request via git e via gh/glab/az (la
  CLI ora gira con i messaggi di git in inglese). Dopo un checkout a metà non partono il
  fast-forward, `reset --keep` e il secondo tentativo senza `--track`.
- Già a posto perché git fallisce davvero: `checkout -- .`, `checkout --ours`/`--conflict`,
  `merge`, `worktree add`, `stash branch`.
- Sottomoduli (risposta di Matteo): ogni `git submodule update` passa da
  `ops::submodule_update_step` (Update Submodule/All, dopo un checkout, *Update from Remote*,
  *Discard Submodule Changes*, *Use this version* su un conflitto, inizializzazione, worktree
  nuovi): il messaggio nomina il sottomodulo quando git ne ha aggiornato uno solo, altrimenti
  "in one of them". Con `submodule.recurse=true` è il checkout ad aggiornarli: il sottomodulo
  che git non ha potuto aggiornare prende il posto dei suoi file nel messaggio.
- Dopo un checkout a metà l'aggiornamento automatico dei sottomoduli parte lo stesso (HEAD si è
  spostato, risposta di Matteo) e il messaggio del checkout resta intero ("… The submodules were
  updated."), come errore (`submodules_after` in `app.rs`).
- Test: un file che git non può sostituire è una cartella in sola lettura su Linux e macOS (da
  root i test si saltano e lo dicono); su Windows `share_mode(FILE_SHARE_READ)`, come aprono i
  file Excel e simili (con `0` git non potrebbe leggerlo e lo stash fallirebbe prima): **non
  provato su Windows** (fase 5).
- `GIT_ASK_YESNO` (dialogo "riprovo?" di Git for Windows): rimandato alla fase 5, con la
  proposta nel suo brief.
- Punto aperto: con `submodule.recurse` la frase finale dice ancora "use Discard on that file"
  anche quando nomina un sottomodulo (Discard sul sottomodulo funziona, la parola è imprecisa).
- `verify` su `main` dopo il merge (con la fase 3, conflitto in `error.rs` risolto tenendo
  `Refused` e `PartlyDone`): fmt e clippy puliti, 1841 test passati, 0 falliti, 19 ignorati.
  Clippy per Windows e macOS l'ha fatto la sessione sul suo branch.

### Fase 4 — Il monitor: si vede e si gestisce a mano, non si propone (decisione di Matteo, sezione 6.1)

**Fatta** (`3645b71`, merge `9794136`, 20/11/2026): CtrlGit non propone più il monitor (né la
nota sopra il grafo, né *Speed Up*, né la palette, che ha *Git: Turn On Untracked Cache*); la
scheda *File System Monitor* mostra il valore e da dove viene, Turn Off senza domande, Turn On
dietro una conferma con l'avviso, offerto solo se il git in uso ha il daemon.

Con CtrlGit che lo ignora, la scheda serve a una cosa sola: **sapere se il repository ce l'ha e
da dove viene, e cambiarlo a proprio rischio**, perché vale per git dal terminale.

- `ops/speedups.rs`: `RepoHealth::suggestions` non dà più `Speedup::FsMonitor`, quindi
  spariscono la nota di Repository Health e la parte del monitor in `SpeedupAction::All`.
  L'untracked cache resta proposta.
- Palette: *Git: Turn On File System Monitor and Untracked Cache*
  (`PaletteCommand::EnableFsMonitor`, `app/large_repo.rs` `enable_fsmonitor`) diventa *Git: Turn
  On Untracked Cache*, con il suo "perché no" quando è già accesa. Nessun comando della palette
  accende il monitor.
- *Settings → Large Repositories*, scheda *File System Monitor*:
  - **stato**: acceso o spento, il valore (`true`, un hook come Watchman) e **da dove viene**
    (sistema, globale, repository, con il file: `git config --show-origin --show-scope`, letto
    quando la pagina si apre, mai per frame). "Sistema" va spiegato: lo ha acceso l'installer di
    Git for Windows, o la config del Git scelto in Settings (sezione 6.2);
  - **il testo**: "CtrlGit does not use the file system monitor: its status and its commands look
    at the files themselves. The monitor only speeds up `git status` run outside CtrlGit, on very
    large repositories. If its daemon misses a change, git outside CtrlGit does not see it (git
    adds nothing, a checkout may overwrite it) until a command refreshes the index; CtrlGit's
    actions do.";
  - **Turn Off for This Repository** (e *Globally* quando viene dalla config globale), senza
    avviso: spegnerlo non rischia nulla;
  - **Turn On for This Repository** / **Turn On Globally**, dietro una conferma con l'avviso
    sopra e la domanda "Turn it on anyway?" (skill `feature-completeness`: il prerequisito detto
    prima, non dopo);
  - se viene dalla config di sistema, Turn Off scrive `false` nel repository (o in globale) e lo
    dice, perché la config di sistema non è dell'utente.
- Si rispetta sempre un `core.fsmonitor` già configurato: CtrlGit lo legge per mostrarlo e non
  lo cambia mai da solo.
- `docs/USER_GUIDE.md` §23 (le righe sul monitor, su `status_choice` e sulla palette) e
  `CHANGELOG.md`.
- Test: in `tests/speedups.rs`, `the_file_system_monitor_is_never_proposed` (repository grande,
  Windows o macOS simulati dalla versione di git, monitor non configurato: niente `FsMonitor`
  nelle proposte), e l'origine letta per ogni scope; i test della palette sul comando rinominato;
  e2e di Large Repositories: Turn Off scrive `false` senza domande; Turn On chiede, Cancel non
  scrive nulla, la conferma scrive la chiave; la scheda mostra l'origine.

#### Decisioni prese per la fase 4 (20/11/2026)

- `Speedup::FsMonitor` tolto: `RepoHealth::suggestions`, `SpeedupAction::All`, la nota sopra il
  grafo e *Speed Up* propongono commit-graph, manutenzione in background e untracked cache.
  `PaletteCommand::EnableFsMonitor` è diventato `EnableUntrackedCache` (*Git: Turn On Untracked
  Cache*, non disponibile quando è già accesa, *Reading…* finché lo stato non è letto).
- L'origine (`ops::config_origins`: `git config --show-origin --show-scope -z --get-regexp`,
  sistema, globale, repository, worktree, con il file) e se il git in uso ha il daemon
  (`ops::builtin_fsmonitor`: `git version --build-options` elenca `feature: fsmonitor--daemon`)
  si leggono su un thread quando la sezione torna visibile, e l'origine dopo ogni lettura della
  salute: mai per frame, mai all'apertura del repository. Con git più vecchio di 2.26 la scheda
  dice che non ha potuto leggere da dove viene.
- Linux (risposta di Matteo): Turn On segue quello che dice il git in uso, non il sistema
  operativo: git 2.56 ha il daemon anche su Linux. Dove non c'è, i pulsanti non ci sono e la
  scheda dice perché.
- La conferma di Turn On è dentro la scheda (come *Force Unlock…* di LFS); i pulsanti finiscono
  con "…". Icona gialla d'avviso quando il monitor è acceso, spunta quando è spento.
- Turn Off scrive sempre `false`, non toglie la chiave; *Turn Off Globally* compare anche quando
  il valore viene dal sistema. Il file di sistema non si tocca mai: `write_fsmonitor` dice se un
  altro file decide ancora.
- `trust.rs` (risposta di Matteo): resta com'è. Chiede fiducia solo per un `core.fsmonitor` che
  è un hook (Watchman); il git di CtrlGit non lo lancia più, ma lo lanciano git dal terminale e
  i terminali che CtrlGit apre: la domanda è prudente.
- Provata anche nella finestra vera (Xvfb): la scheda mostra il file di sistema; Turn Off ha
  scritto `false` in `.git/config` e lasciato intatto il file di sistema.
- `verify` su `main` dopo il merge: fmt e clippy puliti, 1848 test passati, 0 falliti, 19
  ignorati; clippy per Windows e macOS pulito su `main` con le fasi 1–4.
- Il branch della fase è stato pushato su `origin` dalla sua sessione.

### Fase 5 — Passata su Windows

La checklist della sezione 5. I numeri del monitor su Windows non cambiano la decisione della fase 4, ma servono per il testo della scheda *File System Monitor*. I punti
che falliscono diventano casi nuovi qui e in `GIT_SEMANTICS_AUDIT.md`.

## 8. Cosa resta dopo il piano

Dopo le fasi 1–4, per i casi di questa revisione:

| Problema | Dopo il piano |
| --- | --- |
| Perdita di dati per una modifica persa dal monitor (caso 37, D1–D5) | **eliminata** in tutti i comandi che CtrlGit esegue, anche in quelli che verranno aggiunti (monitor spento ovunque, fase 1) |
| Stato che salta per il monitor (S1) | **non può più succedere**: `git status` di CtrlGit non chiede al monitor (fase 1) |
| File fantasma dell'untracked cache con lo sparse index (S2) | **eliminato**: CtrlGit mostra i file come sono e dice che git ha una vista vecchia (fase 2) |
| Azioni che dicono "fatto" senza aver fatto nulla (S2, S3, S4) | **dette** all'utente invece che taciute (fase 3) |
| CtrlGit che spinge gli utenti ad accendere il monitor | **eliminato** (fase 4) |
| Checkout a metà con un file in uso, stash salvato ma detto fallito (W1, W2) | **detti** all'utente, e su Windows evitati chiedendo "riprovo?" (fase 3b) |

Cosa il piano **non** può eliminare:

- **Il monitor che sbaglia, fuori da CtrlGit.** Se il daemon su quella macchina perde eventi
  (non è dimostrato che sia un bug di Git for Windows: sezione 6.1), continuerà a farlo. CtrlGit
  non se ne fida più, ma git usato dal terminale resta cieco su quella modifica finché qualcosa
  non riscrive l'indice: ogni azione di CtrlGit lo fa, e *Refresh Git's View* (fase 2) anche.
  Se la passata su Windows trova la causa ed è di git, va segnalata a Git for Windows.
- **Le modifiche che nessuno può vedere.** Un file della stessa dimensione, con l'mtime rimesso
  a mano nello stesso secondo, sfugge sia a git sia a CtrlGit (sezione 1). È un limite di git,
  non riguarda il monitor e nella pratica non succede da solo.
- **Il disaccordo che appare fra una verifica e l'altra** (solo fidandosi a metà, o per
  l'untracked cache con lo sparse index). La fase 2 se ne accorge alla lettura di prova (una ogni
  venti refresh). Fino ad allora la vista può essere sbagliata, ma nessuna azione è a rischio.
- **Ciò che si prova solo su Windows** (sezione 5): il file system case-insensitive, il daemon
  di Git for Windows, `core.symlinks=false` e `autocrlf` con la config di sistema di Git for
  Windows, l'untracked cache su NTFS, l'antivirus, i percorsi lunghi. Su Linux tutto quello che
  si poteva simulare è stato provato; questi casi possono ancora far uscire problemi nuovi, che
  diventano casi qui se la fase 5 li trova.
- **Un file aperto in un altro programma mentre git lavora** si può solo segnalare (W1) o far
  ritentare (fase 3b): né git né CtrlGit possono sostituire un file che Windows tiene bloccato.

## 9. Metodo e limiti

- Tutto su Linux. Il file system case-insensitive (serve un mount, cioè root), il ctime di
  Windows, il daemon di Git for Windows e l'antivirus non sono riproducibili qui: sezione 5. I
  file bloccati sono simulati con una cartella in sola lettura (sezione 3.1). Il daemon di git
  2.56 su Linux è stato usato per le misure e per il layout del sottomodulo; le perdite di dati
  sono riprodotte con l'hook che non segnala nulla, che è il comportamento di un daemon che ha
  perso un evento.
- La untracked cache non aggiornata è simulata (trustctime spento, mtime della cartella rimesso,
  rename della stessa lunghezza perché btrfs e tmpfs riportano la dimensione delle cartelle).
  Su NTFS la dimensione è 0 e il ctime non c'è: dovrebbe bastare rimettere l'mtime, da provare.
- Le funzioni di CtrlGit sono state chiamate da un binario fuori dal repository
  (`~/.cache/ctrlgit-review/vista/probe`, dipendenza per percorso da `crates/ctrlgit-core`), non
  dalla UI: la parte UI (messaggi, conferme) è letta dal codice, non provata nella finestra.
- Seconda passata (stesso giorno, chiesta da Matteo): Git LFS 3.8.1 dalla release ufficiale
  (checksum verificato), le azioni sui conflitti, il daemon vero nel layout del sottomodulo, i
  file che git non può sostituire. Il merge tool di CtrlGit non è stato aperto nella finestra:
  le sue azioni git (`add`, `checkout --ours/--theirs`, `checkout-index`) sono provate da riga di
  comando.
