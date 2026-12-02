# Verifica su Windows prima del rilascio 0.27.0 — 2026-12-02

Windows 11 Pro 10.0.26300, Git for Windows 2.56.0.windows.4, rustc 1.99.1; monitor principale
AW3423DWF 3440×1440 al 100%. Checkout `D:\Local_projects\ctrlgit`, `main` a `63410c4`. Nessun
antivirus aziendale: Windows Defender soltanto. Ogni prova a mano con la build debug
(`target\debug\ctrlgit.exe`), `CTRLGIT_CONFIG_DIR` in una cartella dello scratchpad della sessione,
repository usa e getta nello scratchpad; istanze fermate per PID dopo il controllo del percorso. Gli
screenshot citati sono nello scratchpad della sessione (`…\scratchpad\shots\`), non nel repository.

Legenda: **fatto** (provato e passato) · **corretto** (fallito, corretto, con il commit) · **aperto**
(fallito, non corretto: serve una tua scelta o tocca più aree) · **non provato** (con il perché).

## 1. Cosa blocca il rilascio, cosa può aspettare

**Aggiornamento, stesso giorno: i tre punti qui sotto sono corretti** (decisione di Matteo: "fai
1–3"; commit C7, sezione 9). Il discard si ferma prima di toccare qualsiasi cosa quando il Cestino
non terrebbe i file (unità rimovibile, *Remove files immediately when deleted*, il criterio di gruppo
*NoRecycleFiles*, file oltre la capienza contati a cluster di 4 KB); la domanda dice quanto ci vorrà
da 500 file in su; dopo che il Cestino ha preso i file, *Cancel* non ferma più il discard. Provato
dal vivo (sezione 9). Il testo che segue è quello trovato prima delle correzioni.

**Da decidere prima del rilascio** (sono scelte, non le ho fatte io):

1. **Il Cestino di Windows può perdere ciò che la domanda promette di tenere** (sezione 5.3). Con
   *Move discarded files to the Recycle Bin* (acceso di default) la domanda dice *The files as they
   are now go to the Recycle Bin, where you can restore them*. Se ciò che si scarta supera la capienza
   del Cestino di quell'unità, Windows **svuota il Cestino da sé** per fare posto, anche i file appena
   messi: 300 file da 20 KB con il Cestino di `I:` a 1 MB sono stati scartati, CtrlGit ha detto che era
   riuscito, e nel Cestino non c'era nessuna delle 300 versioni locali. Lo stesso, con ogni
   probabilità, per chi ha impostato *Non spostare i file nel Cestino* (non provato: era un'altra
   impostazione da cambiare). Proposte, da scegliere: leggere prima la capienza libera del Cestino
   dell'unità e la sua impostazione, e se non basta dirlo nella domanda (cancellazione definitiva, con
   un pulsante che lo dice) oppure rifiutare; in ogni caso non dire *where you can restore them* quando
   non è vero.
2. **Il Cestino di Windows è lento** (sezione 5.2): *Discard all* con il Cestino vero 23,7 s per 1 000
   file, 87 s per 5 000, 213 s per 20 000 (10–20 ms a file solo per il Cestino). L'interfaccia resta
   reattiva, ma per tutto quel tempo c'è solo una rotellina. È il default di una nuova installazione.
   Proposte: un avanzamento, una soglia oltre la quale la domanda dice quanto ci vorrà, o rinunciare al
   Cestino oltre N file con la domanda che lo dice. GitHub Desktop, che CtrlGit imita qui, ha lo stesso
   costo.
3. ***Cancel* durante il Cestino lascia l'albero a metà** (sezione 5.4): il Cestino non si interrompe;
   finito, il `git restore` è annullato e restano 1 000 file *cancellati* nel working tree (il lavoro è
   nel Cestino, le versioni committate non sono state rimesse), senza una parola nella barra di stato.
   Proposta: una volta che il Cestino ha preso i file, il `restore` parte comunque (o *Cancel* è spento
   durante il Cestino), e il messaggio dice dove sono i file.

**Può aspettare** (aperti, nessuno è una regressione di questo rilascio salvo il primo):

- La colonna *Date* di una nuova installazione è tagliata alla finestra iniziale (1280×820): si legge
  `2026-12-02…`, senza l'ora che `63410c4` voleva mostrare (sezione 4.6). Quale colonna deve cedere è
  una scelta di layout.
- *Deinitialize* e *Delete This Submodule* contano i file che si perdono (*1 changed and 1 untracked
  file(s)*) ma non li nominano, come invece fa *Discard Submodule Changes* (sezione 4.3). È la scelta U5
  della review 2026-11-26; la roadmap e la tua richiesta dicono "nominano": da confermare.
- `http.allowNTLMAuth=true` in un repository apre senza domanda (sezione 3.1): con `http.emptyAuth` e un
  remote HTTPS del repository, il fetch in background potrebbe mandare la risposta NTLM dell'utente
  Windows a quel server. Era già così (una chiave sconosciuta non esegue nulla); classificarla come
  `http.sslVerify` (che fa domandare) è una scelta.
- Prestazioni su Windows, molto peggio di Linux ma senza riferimento Windows precedente (sezione 6): la
  domanda dei discard 1,4–1,5 s per 7 000 percorsi (Linux 63–71 ms), *Discard all* 27 s con il Cestino
  sostitutivo (Linux 1,3 s), la lista dei cambiamenti di `big-history` 37 ms (Linux 19 ms).
- Lo stesso repository aperto da `C:\…` e da `\\localhost\C$\…` dà due schede (sezione 4.1): il
  confronto è sul testo, come già annotato in roadmap per i remote locali.
- Il generatore di invarianti: 15 casi in 59,5 s su Windows, l'obiettivo era sotto i 30 s (sezione 3.4).
- La domanda di fiducia: righe senza limite di numero (con `help.autocorrect` ogni alias è una riga) e
  valori con a capo non sostituiti (contro-revisione, punti B e C; più vecchi di questa verifica); un
  `core.worktree` che non porta a nessuna cartella mostra il percorso com'è scritto, e un riempimento
  `././…` può ancora spingere la frase oltre i 1 000 caratteri (Git lì non parte; si chiude con
  `components().collect()`, da fare con la prossima correzione del file).
- Nella Git Console la prova a vuoto `git rm -n` di *Deinitialize* compare come errore ⚠ (è attesa).

## 2. La verify completa

| Passo | Prima delle correzioni | Dopo le correzioni |
| :--- | :--- | :--- |
| `cargo fmt --all --check` | pulito | pulito |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | pulito | pulito |
| `cargo test --workspace --locked --no-fail-fast` | **2595 passati, 7 falliti, 34 ignorati** (36 min, build compresa) | **2620 passati, 0 falliti, 34 ignorati** (33 min; +25: i 7 di prima, i 16 casi della fiducia portati su Windows, 2 test nuovi di C4) |

I 7 fallimenti della prima suite (Linux: 2720 passati, 0 falliti); per ognuno se è di Windows o un
difetto vero:

| Test | Causa | Tipo | Esito |
| :--- | :--- | :--- | :--- |
| `discard_invariants::discard_submodule_changes_bins_the_ignored_file_its_checkout_writes_over` | il clone del sottomodulo non prende `core.autocrlf=false` della sorgente; con quello globale `true` scrive CRLF | Windows (CRLF), del test | corretto (C2) |
| `discard_invariants::discard_submodule_changes_bins_the_ignored_files_of_a_folder_its_checkout_replaces` | lo stesso | Windows (CRLF), del test | corretto (C2) |
| `discard_invariants::the_apps_list_shows_untracked_files_beside_skip_worktree_files` | il test voleva che la lettura in processo fallisse; con `core.ignoreCase` (Windows, macOS) gix legge e dà `?? f\0`, identico a `git status` | Windows (ignoreCase), del test | corretto (C2): ora controlla che, se legge, dia quello che dà git |
| `restore_file::many_files_are_restored_as_a_revision_has_them_in_a_few_processes` | un altro test del file accendeva il flag globale del Cestino e non lo spegneva; dipende dall'ordine dei thread | difetto del test (non di Windows) | corretto (C2): il lucchetto del flag lo spegne preso e lasciato |
| `submodule_management::the_ignored_file_written_over_is_named_without_case_where_git_ignores_it` | un clone su Windows mette da sé `core.ignorecase=true`; il test assumeva Linux | Windows (ignoreCase), del test | corretto (C2) |
| `trust_keys_cover_git::the_table_classifies_every_key_the_installed_git_knows` | 5 chiavi di Git for Windows 2.56 mancavano | tabella da completare | corretto (C1) |
| `e2e_tests::repos::e2e_a_git_folder_given_at_startup_opens_its_working_tree_through_the_trust_question` | il test confrontava con `\\?\C:\…` di `canonicalize`, l'app usa `C:\…`: la domanda c'era | Windows (percorsi), del test | corretto (C2) |

Nessuno era un difetto del prodotto. La contro-revisione ha controllato che la forma `\\?\` contro
`C:\…` non possa far riaprire senza domanda un repository rifiutato (le chiavi di fiducia sono sempre
canoniche e confrontate senza maiuscole: al massimo si chiede di nuovo).

## 3. I test che contano per Windows

### 3.1 `trust_keys_cover_git` — corretto (C1)

Git for Windows 2.56 stampa con `git help --config` cinque chiavi che la tabella non aveva:
`http.allowNTLMAuth`, `repo.structure.*`, `sendpack.sideband`, `survey.*`, `windows.appendAtomically`.
Dalla documentazione di Git for Windows nessuna esegue qualcosa (sì/no, un numero di percorsi per `git
repo structure`, `survey.*` ignorate da `git survey`): aggiunte a `GIT_FOR_WINDOWS` come `Nothing`.
Per l'utente non cambia nulla (una chiave sconosciuta era già trattata così). Aperto il dubbio su
`http.allowNTLMAuth` (sezione 1).

### 3.2 `hidden_bare_repository.rs`, `repo_trust.rs` — fatto

8 e 22 passati (1 ignorato: `bench_trust_check`, il benchmark).

### 3.3 `repo_trust_what_git_takes.rs` — corretto (C3)

Era `#![cfg(unix)]` per intero: su Windows **0 test**. Portato: gli script `#!/bin/sh` li avvia lo
`sh` di Git for Windows, i percorsi sono quelli di `canonical_path` (lo `sh` non prende `\\?\`), il
`hooksPath` globale si scrive con `/` (in un valore di git `\U` è un escape) e il filtro con `/` (git
lo passa alla shell). Solo le metà che vogliono una FIFO, un link o i permessi Unix restano
`cfg(unix)`. Su Windows ora **16 casi passano**, tra cui C1 (un `.git` vuoto o con un `HEAD` sbagliato
che nasconde un repository bare), il `.git` file che non porta a nulla, `git config` che non legge il
repository sopra (difetto 1 delle prove a schermo del 01/12), `help.autocorrect`, `hooksPath`
relativo, `core.worktree` verso una cartella, `core.bare` in una sottocartella. La contro-revisione ha
trovato un'asserzione vuota su Windows (il filtro con `\` non partiva mai, quindi "non è partito" non
provava nulla) e tre test spenti per intero: corretti, con un controllo positivo (il filtro parte
davvero con `git add`).

### 3.4 Il generatore di invarianti — fatto (tempo aperto)

- `cargo test -p ctrlgit-core --test discard_invariants_generated -- --ignored`: 15 casi dal seme
  `0x5eed0003` in **59,5 s** (Cestino spento 7, acceso 8), passato. L'obiettivo della roadmap era
  sotto i 30 s: con circa 4 s a caso servirebbero 7 casi.
- `CTRLGIT_INVARIANT_CASES=300`: **300 casi in 1 376 s**, passato (Cestino spento 153, acceso 147;
  `git status` rifiutato 18; *CheckoutWithAutostash* 17 fatti, 5 falliti, 8 rifiutati; *Deinit* 22
  fatti, 2 falliti, 3 errori della domanda, 3 rifiutati: esiti attesi, nessuna invariante violata).
  Girava insieme ad altre prove: il tempo per caso (4,6 s) è un po' gonfiato.
- Coperti così su Windows: link a cartelle, `git submodule add` con `C:\…`, `core.autocrlf`, la
  cancellazione delle cartelle dei casi (nessun residuo).

## 4. La finestra vera

### 4.1 Apertura e fiducia — fatto, una correzione (C4)

| Prova | Esito |
| :--- | :--- |
| `ctrlgit <repo>\sub\deep` | apre la radice `r-sub` |
| una cartella che non è un repository | prima schermata, *Not opened: inner is not a Git repository*, Git Console (0) |
| un `.git` file verso il nulla | *Trust This Repository?* con *its .git is not a Git folder Git uses*; `Esc` lo lascia chiuso (*Not opened*) |
| un hook e `core.pager` | la domanda li elenca; *Don't Open* lo lascia chiuso e non diventa l'ultimo repository; *Trust and Open* apre |
| `core.worktree` verso la cartella sopra | la domanda lo spiega; *Trust and Open* apre `repo` con il worktree in `above` — **ma la riga era tagliata**: corretto (C4) |
| `\\?\C:\…\r-sub\sub` | apre `r-sub`, percorso mostrato `C:\…` |
| `\\localhost\C$\…\r-sub\sub` | apre; con le schede riaperte, **due schede dello stesso repository** (aperto, sezione 1) |
| `C:\USERS\WHITE\…` in maiuscolo | una scheda sola, con le maiuscole vere |
| una named pipe come `include.path` (A1 su Windows) | nessuna attesa: *settings (could not be read)* e la domanda di fiducia |

**C4, la riga di `core.worktree`.** Ogni riga della lista era tagliata a 200 caratteri, a metà parola
e senza "…": con il percorso dello scratchpad la frase finiva in *…\above, not in the fold*
(`trust-worktree-prima.jpg`). La contro-revisione ha mostrato che alzare il limite non bastava: il
valore del repository veniva prima e un valore lungo (`././././…`) poteva nascondere di proposito dove
lavora Git. Ora la riga comincia con la cartella in cui Git lavora e finisce con il valore (*set to
…*); oltre 1 000 caratteri si taglia la fine, con "…" (`trust-worktree-dopo.jpg`). Test e2e nuovo
(fallisce con il vecchio formato, provato), test unitario del taglio, CHANGELOG.

Non provato: un remote locale scritto in un'altra forma dello stesso posto (unità mappata a una
condivisione, nomi 8.3), il kill del lanciatore `git.exe` dopo 10 s del controllo di fiducia e un
repository SHA-256 enorme: servono una condivisione e un repository che non avevo.

### 4.2 La prima schermata e la scala — fatto

- 800×500 e 1280×820 al 100%: tutto visibile; stretta, *View* passa dentro *File* (voluto, c'è un
  test e2e).
- 125%: avvio nitido, icone di file e cartelle nitide e allineate, prima schermata intera a 800×500
  (`prima-schermata-125-800x500.jpg`, `scala-125-grafo.jpg`).
- 150% cambiato con l'app aperta: si ridimensiona da sola, nitida; avvio nuovo al 150%: nitido, la
  finestra sta nello spazio di lavoro sopra la barra delle applicazioni
  (`prima-schermata-150-800x500.jpg`).
- Ridimensionamento rimesso al 100% (*scelta consigliata*), il valore di partenza.

Non provato: l'anteprima nitida dopo un passo di zoom, *Create Pull Request* alla finestra minima con
un rifiuto lungo del server (serve un account).

### 4.3 Discard e restore con il Cestino di Windows — fatto (un punto da confermare)

| Prova | Esito |
| :--- | :--- |
| *Restore This Version* di un file *Skip Worktree* con modifiche | chiede, nomina il file e il marchio, dice il Cestino; il file torna alla versione, il marchio va via (come git), il lavoro è nel Cestino |
| lo stesso con *Assume Unchanged* | lo stesso |
| *Discard Submodule Changes* (un file cambiato, uno non tracciato) | nomina `lib.txt` e, con la casella, `notes.txt`; il sottomodulo torna pulito, entrambi nel Cestino |
| *Deinitialize* con lavoro dentro | senza *Force* il pulsante è spento e lo dice; con *Force*: *What no commit holds goes with its folder, to the Recycle Bin first: 1 changed and 1 untracked file(s)*; cartella vuotata, i due file nel Cestino |
| *Delete This Submodule* con lavoro dentro | la stessa frase con il conteggio, il clone tenuto; cartella cancellata, `.gitmodules` e `lib` in stage, i due file nel Cestino |

*Deinitialize* e *Delete* contano e non nominano i file: è la scelta U5, da confermare (sezione 1).

### 4.4 *Discard all* con il Cestino — vedi sezione 5

### 4.5 W5: *Cancel* con *File in Use* aperto — fatto

Un processo tiene `held.txt` aperto con la sola condivisione in lettura; il checkout di `other` apre
*File in Use* per `held.txt`. *Cancel* (sotto la barra degli strumenti) con il dialogo aperto: il
dialogo si chiude, la barra dice *Checkout cancelled*, HEAD resta su `main`, nessun `index.lock`,
nessun `ctrlgit.exe` rimasto come client askpass.

### 4.6 Il grafo di una nuova installazione — aperto

Con `CTRLGIT_CONFIG_DIR` vuota la colonna *Date* scrive giorno e ora in 24 ore (a 1920×1080 si legge
`2026-12-02 14:08`). Alla finestra iniziale, 1280×820, la colonna è più stretta del suo testo e si legge
`2026-12-02…` (`date-tagliata-1280.jpg`); lo stesso al 125% e al 150%, dove la finestra iniziale ha la
stessa larghezza logica. `calculate_graph_columns` stringe Author e poi Date fino al minimo prima di
togliere spazio al messaggio. Quale colonna debba cedere è una scelta.

### 4.7 Altri punti della roadmap provati qui

- Il restore di file marcati e i discard dei sottomoduli nominano ciò che toccano (4.3).
- La UI durante un discard lungo resta reattiva (la scheda Compare si apre subito).

## 5. Il Cestino di Windows

### 5.1 Come è stato misurato

`bench_discard` aveva solo il Cestino sostitutivo (una rinomina). Gli ho aggiunto
`CTRLGIT_BENCH_SYSTEM_BIN=1` (solo per `bench_discard_all`, gli altri benchmark del file lo
rifiutano) e la durata di ogni comando git (C5). Repository `big-discard` (`bench_repos.py compare`, 25 000
file tracciati), release, macchina ferma (CPU 4%).

### 5.2 I tempi — aperto

Cestino vero di Windows, file modificati, nessun file nuovo:

| File | `discard_all` | di cui git | di cui `git checkout -- .` | fuori da git (letture e Cestino) | processi git |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 000 | 23,7 s | 2,3 s | 1,2 s | 21,5 s | 7 |
| 5 000 | 87,1 s | 5,0 s | 3,4 s | 82,1 s | 7 |
| 20 000 | 213,3 s | 16,8 s | 13,7 s | 196,5 s | 7 |

Nella finestra vera, 1 000 file: meno di 40 s, interfaccia reattiva, una rotellina con *Cancel*. A
metà, un refresh mostra i file come cancellati (il Cestino li ha già tolti, git non li ha ancora
rimessi). Il Cestino ha ora circa 28 000 file venuti dallo scratchpad di questa sessione: da svuotare a
mano.

### 5.3 Quando il Cestino rifiuta — aperto, **da decidere prima del rilascio**

Capienza del Cestino di `I:` abbassata a 1 MB per qualche minuto (`MaxCapacity` 97433 → 1 → 97433,
rimessa e controllata), repository usa e getta su `I:`.

- **File più grandi della capienza** (3 file da 2 MB, nella finestra vera): Windows apre un suo dialogo
  *Errore sconosciuto* con *Riprova / Ignora / Annulla* (`cestino-dialogo-windows.jpg`), anche se
  CtrlGit chiede l'operazione senza interfaccia. Con *Annulla*, e anche con *Ignora* per tutti e tre,
  CtrlGit dice *Discard failed: … Nothing was discarded: the Recycle Bin refus…* e i file restano
  com'erano. Sicuro, ma il dialogo di Windows non dice nulla di utile.
- **Molti file piccoli che insieme superano la capienza** (300 file da 20 KB, `bench_discard_all` con
  il Cestino vero): **585 s**, poi *riuscito*; i file sono tornati alla versione committata e nella
  cartella del Cestino di `I:` (`I:\$Recycle.Bin\<SID>`) non c'è nessun file `$R…`: le 300 versioni
  locali sono **perse**, mentre la domanda le dava nel Cestino (`cestino-domanda-discard.jpg`). È il
  comportamento del Cestino di Windows (svuota da sé i più vecchi per fare posto), lo stesso di
  Esplora file; ma CtrlGit promette *where you can restore them*.
- Non provato: *Non spostare i file nel Cestino* (`NukeOnDelete`), che con ogni probabilità cancella per
  sempre senza dialogo; era un'altra impostazione del sistema da cambiare.

La cartella usa e getta `I:\ctrlgit-verify-2026-12-02` è rimasta: lo strumento mi ha impedito di
cancellarla.

### 5.4 *Cancel* durante il Cestino — aperto, da decidere

1 000 file, *Cancel* 5 s dopo la conferma: *Cancelling…*; il Cestino finisce lo stesso, poi il `git
restore` risulta *Cancelled before it finished* e restano 1 000 righe ` D` (file cancellati) nel
working tree, senza messaggio (`cancel-durante-cestino.jpg`, `cancel-durante-cestino-console.jpg`).
Nulla è perso (il lavoro nel Cestino, le versioni in git), ma lo stato è a metà.

## 6. Prestazioni a confronto con Linux (review 2026-12-01b, sezione 9)

Release, Windows 11 senza antivirus aziendale (Defender attivo), macchina ferma; repository costruiti
con `scripts/bench_repos.py` nello scratchpad. `big-assumed` è `big-history` con i primi 3 000 file di
`git ls-files` marcati *Assume Unchanged* (su Linux quali 3 000 non è scritto).

| Misura | Linux (`8a5766c`) | Windows (`63410c4` + correzioni) |
| :--- | :--- | :--- |
| Lista, `big-sparse` (100 000 file, cono) | 27,3 / 27,3 / 27,5 ms | 27,3 / 26,8 / 27,3 ms |
| Lista, `big-history` (5 000 modifiche) | 19,1 / 19,3 / 19,2 ms | 37,1 / 36,6 / 37,7 ms |
| Lista, `big-assumed` | 20,9 / 20,7 / 20,6 ms | 37,7 / 37,5 / 36,9 ms |
| Processi git per lettura dello stato | 0 | 0 |
| `git status` da solo, `big-history` | — | 608–614 ms |
| `discard_all`, 20 000 + 5 000, Cestino sostitutivo | 1,33 s, 8 processi | 27,4 / 27,4 / 28,1 s (e 26,9 s), 8 processi: `git checkout -- .` 10,1 s, `git diff --raw` 2,4 s, fuori da git 13,3 s |
| Dal clic alla domanda, *Discard all changes* (7 000 percorsi; Cestino spento / acceso) | 68,6–70,0 / 69,7–71,1 ms, 4 processi | 1,4–1,5 / 1,5 s, 4 processi |
| Dal clic alla domanda, *Discard all* della lista | 62,9–64,2 ms, 3 processi | 1,4–1,5 s, 3 processi |
| Dal clic alla domanda, 20 file e una cartella | 19,3–20,1 ms, 3 processi | 248–249 / 318–330 ms, 3–4 processi |
| *Discard all changes* confermato (Cestino spento / sostitutivo) | 438–443 ms, 7 processi | 6,27–6,32 s, 7 / 8,9–9,2 s, 8 processi |

Lettura: la lista in processo di uno sparse checkout costa come su Linux; dove ci sono file da leggere
(`big-history`, 5 000 modifiche) costa il doppio, sempre senza processi. Tutto ciò che scrive o legge
migliaia di file (il checkout di git, le letture di CtrlGit per la domanda, le rinomine) costa 10–20
volte Linux: è il costo dei file su NTFS con Defender, da attaccare con la stessa misura per comando
che il benchmark ora stampa. Non misurati: il costo della sonda del `.git` prima di ogni processo git e
della camminata su disco all'avvio (servirebbe un benchmark apposta).

## 7. Correzioni (un commit ciascuna, in attesa del tuo OK)

| | Commit (proposto) | Cosa |
| :--- | :--- | :--- |
| C1 | `fix(trust): the keys Git for Windows 2.56 adds are in the table` | 5 chiavi in `GIT_FOR_WINDOWS` |
| C2 | `test: the suite's Windows-only failures` | i 6 test di 2 |
| C3 | `test: what the trust check reads is checked on Windows too` | il port di `repo_trust_what_git_takes.rs` |
| C4 | `fix: Trust This Repository? says in full where core.worktree takes Git` | `trust.rs`, `prompt_modal.rs`, test, CHANGELOG |
| C5 | `test: bench_discard times the system's bin and each git command` | lo switch e le durate |
| C6 | `docs: Windows verification of 2026-12-02` | questo documento e la roadmap |
| C7 | `fix: a discard to Windows' Recycle Bin never loses what it says you can restore` | i punti 1–3 della sezione 1 (sezione 9) |

Ogni correzione ha avuto una contro-revisione indipendente (un subagente nuovo con il diff, l'intento e
cosa provare a rompere); i punti trovati sono corretti sopra o elencati come aperti.

## 8. Non provato, e perché

- macOS: niente di questa verifica.
- Un antivirus aziendale: non c'è su questa macchina (solo Defender).
- Il remote locale in un'altra forma dello stesso posto, il kill del lanciatore `git.exe`, un repository
  SHA-256 enorme (4.1).
- *Combine* della barra del merge tool, 1920 px, il restore di più file e a Cestino spento a schermo,
  l'annullamento durante un job dei sottomoduli, il conteggio *N file(s), M of them in repositories that
  stay* e il pulsante spento del discard dei soli file di un repository tenuto: non c'era tempo.
- *Non spostare i file nel Cestino* (5.3).
- L'anteprima dopo un passo di zoom e *Create Pull Request* alla finestra minima (4.2).

## 9. Le correzioni del Cestino (C7)

Su tua scelta (punti 1–3 della sezione 1), con la stessa procedura: test che fallisce, correzione,
verify completa, contro-revisione (due), CHANGELOG e guida. Verify: fmt e clippy `-D warnings`
puliti (anche per Linux e macOS), suite **2623 passati, 0 falliti, 35 ignorati** (33 min).

1. **Rifiuto prima di toccare qualsiasi cosa** (`trash::system_trash`, come già per le unità di rete):
   unità rimovibile; *Remove files immediately when deleted* del volume o il criterio di gruppo
   *Do not move deleted files to the Recycle Bin* (`NoRecycleFiles`, utente o macchina); ciò che va nel
   Cestino oltre la sua *Custom size* (`MaxCapacity`), contato a cluster di 4 KB e solo finché non la
   supera. Legge soltanto: `GetDriveTypeW`, `GetVolumeNameForVolumeMountPointW`, `RegGetValueW` su
   `HKEY_CURRENT_USER` e `HKEY_LOCAL_MACHINE`; nessun diritto di amministratore. Dal vivo, sempre con il
   Cestino di `I:` cambiato per pochi minuti e rimesso (`MaxCapacity` 97433, `NukeOnDelete` 0):
   300 file da 20 KB con 1 MB, rifiutato, nulla toccato; 300 file da 1 KB con 1 MB (300 KB di byte, 1,2
   MB su disco), rifiutato in 0,4 s; gli stessi con 2 MB, discard fatto e i 300 file nel Cestino di
   `I:`; *Remove files immediately when deleted*, rifiutato con il motivo. Test unitario della
   decisione. Il costo del controllo (`bench_the_check_before_the_bin`, 20 000 file di `big-discard`
   su `C:`, tutti misurati, release): una apertura per file 1,2–2,5 s, poi un elenco per cartella
   **130–149 ms** (la seconda contro-revisione aveva segnalato l'apertura per file).
2. ***Cancel* dopo il Cestino** (`exec::past_cancelling`, chiamata appena il Cestino ha preso i
   file): il resto del discard va fino in fondo. Dal vivo: 1 000 file, *Cancel* dopo 5 s, poi
   *Working tree clean*. Test che fallisce senza la correzione (*Cancelled before it finished*). È una
   scelta: un hook o un filtro appeso dopo il Cestino (`post-checkout`, uno *smudge* di LFS) non si
   ferma più con *Cancel*; prima *Cancel* lasciava i file nel Cestino e il working tree senza.
3. **La stima nella domanda** da 500 file in su, solo su Windows: *Moving 1000 files to the Recycle
   Bin takes Windows 10 seconds to 25 seconds; the discard waits for it, and Cancel cannot stop it.*

Restano aperti, dalla contro-revisione:
- la domanda promette il Cestino anche quando il controllo poi rifiuterà (rifiuta senza toccare
  nulla, come per le unità di rete; dirlo già nella domanda vuol dire fare il controllo nella lettura
  in background);
- un'azione che chiama il Cestino più volte (*Discard Submodule Changes* con repository annidati) è
  controllata pezzo per pezzo, non nel suo insieme;
- un volume montato in una cartella si controlla con l'unità che lo contiene; il criterio di gruppo
  *RecycleBinSize* non è letto;
- il restore e *Undo Stash Apply* non danno la stima del tempo.

## 10. Correzioni prima del rilascio, seconda serie

Su tua scelta ("procedi con 1–5"), stessa procedura (test che fallisce o prova dal vivo, correzione,
verify completa, contro-revisione, CHANGELOG e guida). Verify: fmt e clippy `-D warnings` puliti
(Windows, Linux, macOS), suite **2626 passati, 0 falliti, 35 ignorati**. Una suite intermedia ha
fallito su un test e2e (`e2e_a_discard_confirmation_names_what_the_list_does_not_show_yet`) che
aspettava un file e ne controllava un altro mentre il Cestino di prova li spostava uno alla volta:
corsa nel test sotto carico (5 su 5 da solo), corretta aspettando tutti e tre.

1. **Il rifiuto del Cestino detto nella domanda.** `working_tree_preview` rifiuta, con il motivo e il
   pulsante spento, quando il Cestino non terrebbe ciò che la lettura gli manda
   (`trash::why_the_bin_would_not_keep_them`, lo stesso controllo di `move_to_trash`); la domanda non
   promette più *where you can restore them* (solo per un rifiuto del Cestino:
   `WorkingTreePreview::refused_by_the_bin`). Vale per *Discard*, *Discard all* e *Discard all
   changes*; il restore, *Undo Stash Apply* e i dialoghi dei sottomoduli si fermano al clic come
   prima, senza toccare nulla. Dal vivo su `I:` a 1 MB per un minuto (rimesso a 97433):
   `cestino-rifiuto-nella-domanda.jpg`. Test unitario della domanda.
2. **La colonna *Date* stretta.** I commit di quest'anno perdono l'anno (`12-02 14:08`), o mostrano il
   solo giorno dove nemmeno quello ci sta; quelli più vecchi mostrano il giorno con l'anno, senza
   l'ora. Dal vivo alla finestra iniziale: `12-02 16:56`. Test e2e che scorre le larghezze, a 24 e 12
   ore (falliva senza la correzione), e test unitario dei formati.
3. ***Deinitialize* e *Delete This Submodule* nominano i file** cambiati e non tracciati (i primi sei e
   quanti altri; un repository con la sua `/`; righe singole accorciate con "…", perché il dialogo
   stia nella finestra minima). I test e2e esistenti chiedono ora anche i nomi (fallivano senza).
   Resta: le cartelle con un `.git` rotto che portano via non sono né contate né nominate.
4. **`http.allowNTLMAuth=true` chiede la fiducia**, come `http.sslVerify=false` (test che falliva).
5. **Il generatore su Windows a 10 casi** (uno per azione, il minimo che le prova tutte; circa 40 s)
   e **la prova a vuoto `git rm -n` non più segnata come errore** nella Git Console (test).

La contro-revisione ha trovato e fatto correggere: una riga della guida rovinata da un mio script
(`\12` letto come escape), 7 casi che non provavano tre azioni, la data compatta ancora tagliabile
alla larghezza minima e a 12 ore, i repository elencati senza `/` e i dialoghi senza scorrimento, la
frase del Cestino tolta per qualsiasi rifiuto, e CHANGELOG e guida che promettevano l'avviso per
azioni che non lo danno.