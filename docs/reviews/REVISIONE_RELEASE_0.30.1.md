# Revisione della release 0.30.1, 07/12/2026

Revisione mirata di ciò che entra nella 0.30.1 dopo la v0.30.0: il diff `v0.30.0..dbfd076b` su `main`. Il codice
nuovo è un solo commit, `169cd6c4` (merge `dbfd076b`), le correzioni di I2 e I3 di
[`REVISIONE_RELEASE_2026-12-07.md`](REVISIONE_RELEASE_2026-12-07.md): 15 file di codice, +1.528 / −188 righe, più i
test. Il resto del diff sono documenti (la proposta dei criteri della 1.0 e la roadmap). Chiesta da Matteo prima di
`/release`. Nessuna correzione al codice in questa revisione: le decide la regia.

## Riassunto

| Gravità | Quanti | Da v0.30.0 |
| :--- | ---: | :--- |
| **Bloccanti** | 0 | |
| **Importanti** | 1 | non è una regressione: c'era già nella 0.30.0 |
| **Minori** | 19 | una sola regressione piccola di questa release (il minore 1, un testo) |

**La correzione di I2 e I3 regge e non peggiora nulla per chi non ha l'autostash acceso**: nessuna domanda nuova e 0
processi git in più con le letture in processo (il default), verificato in 7 percorsi da test e in 8 nella finestra
vera. I2 e I3 fanno ciò che il CHANGELOG promette nei 27 percorsi provati nella finestra vera.

- **I1.** `pull.autoStash` (git ≥ 2.51), che git fa prevalere su `merge.autoStash` e `rebase.autoStash`, non è
  letto: con solo `pull.autoStash=true` un *Pull* fa l'autostash senza domanda e il file di mezzo si perde. C'era già
  nella 0.30.0 e non era in roadmap. **S**, 0 processi git.

Consiglio di correggere prima della release I1, il minore 2 (stessa funzione, stesso costo) e il minore 1 (l'unica
regressione, un testo). Il resto va in roadmap con il suo *Fatto quando*.

## Metodo

- **Quattro revisori indipendenti in parallelo**, ognuno nel suo worktree a `dbfd076b` e con la sua cartella target
  copiata da un seed costruito prima (`~/.cache/ctrlgit-wt/rr-0301-seed`, 4 minuti, nessun revisore ha ricompilato
  le dipendenze):
  - **A**, la parte core di I2: quando CtrlGit decide che git farà l'autostash. Una matrice di oltre 80 casi
    confrontati con git vero 2.35.8 e 2.56.0 (valori dei booleani, file globale, XDG, `include.path`, `includeIf`,
    `merge.ff`, `mergeOptions`, rami con punti e non ASCII, merge già aggiornato o rifiutato, rebase, worktree,
    submodule), più il conteggio dei processi git.
  - **B**, i flussi della UI di I2: tutte le strade verso merge, rebase, fast-forward, checkout di un ramo remoto e di
    una PR, la domanda, *Stash Anyway*, *Annulla*, gli hook, due azioni di fila; test e2e esplorativi.
  - **C**, I3: quando git stesso azzera i record resolve-undo (2.35.8 e 2.56.0), la condizione di CtrlGit, *Restart*
    dopo *Apply file from stash* e *Apply Patch* con file binari, worktree collegati, `git am --3way`, merge in corso.
  - **D**, 27 percorsi nella finestra vera (build debug di `dbfd076b` su Xvfb `:101`, `CTRLGIT_CONFIG_DIR` e `HOME`
    isolati, remoti `file://`), ognuno con uno screenshot e la traccia dei comandi git.
- **Le suite non sono state rilanciate**: erano passate sullo stesso codice (tree identico `187b1562`): Linux **2996
  passati, 0 falliti, 37 ignorati**; Windows **2887 passati, 0 falliti, 38 ignorati**; clippy (Linux, Windows,
  macOS) e `cargo fmt --check` puliti.
- **Contro-revisione**: due verificatori indipendenti hanno riprodotto da zero, con test e git propri, i tre punti
  proposti come importanti (I-A e I-B del revisore A, B-1 del revisore B), cercando di smontarli. Uno resta
  importante (I1 qui), due scendono a minori (3 e 4).
- I test esplorativi sono nei worktree dei revisori (`.claude/worktrees/agent-*/crates/…/flows_*`), gli script e gli
  screenshot in `~/.cache/ctrlgit-review/rr-0301-d/` e nella scratchpad della regia; non sono nel repository.

## Bloccanti

Nessuno.

## Importanti

### I1. Il *Pull* non legge `pull.autoStash`

- **Dove:** `crates/ctrlgit-core/src/ops/remote.rs:163`, `pull_autostashes`.
- **Git:** dalla 2.51 `builtin/pull.c` legge `pull.autoStash` prima di `rebase.autoStash` e passa `--autostash` o
  `--no-autostash` esplicito a `git merge` e `git rebase`; `Documentation/config/pull.adoc`: "If `pull.autostash` is
  set (either to true or false), `merge.autostash` and `rebase.autostash` are ignored". La 2.35.8 lo ignora.
- **Scenario:** git 2.56, `git config pull.autoStash true` senza le altre due impostazioni, *Pull with autostash*
  spento in CtrlGit, un file tracciato `x` cancellato e sostituito dalla cartella `x/` con `x/build.log` (lo stato di
  I1 della revisione della 0.30.0), *Pull*. CtrlGit non chiede, `git pull` fa l'autostash e `x/build.log` sparisce
  senza Cestino, in tutte e tre le modalità del pull.
- **Il contrario:** con `pull.autoStash=false` e `merge.autoStash=true` CtrlGit chiede e git non fa l'autostash
  (*Stash Anyway* mette nel Cestino un file senza motivo, si recupera).
- **Verifica:** revisore A, matrice caso K; verificatore indipendente, test
  `i_b_pull_autostash_wins_over_merge_and_rebase_autostash`, con 2.56.0 di sistema e della cache.
- **Regressione:** no, `pull_autostashes` è la stessa della 0.30.0.
- **Correzione:** se la versione di git (già in cache dal controllo della finestra) è almeno 2.51 e `pull.autoStash`
  è impostato, decide lui; altrimenti la regola di oggi. 0 processi git. Test con 2.35.8 e 2.56.0. **S.**

## Minori

1. **Il messaggio del rebase dopo *Stash Anyway* ha ".;"** (regressione di questa release: prima i rebase non
   passavano da `asked()`). `crates/ctrlgit-ui/src/app/git_autostash.rs:265`, `Ok(message) =>
   Ok(format!("{message}{note}"))` non toglie il punto finale come fa il ramo d'errore. Barra di stato: "Rebased onto
   'old'. The remote branch may need a force push.; 'x/' is in t…". Colpisce i messaggi di `actions.rs:2228`,
   `actions.rs:357` e del rebase del grafo. Riprodotto nella finestra (D, screenshot 17). **S.**
2. **Il *Pull* che fa merge ignora `branch.<b>.mergeOptions=--autostash`**: `git pull` lancia `git merge`, che li
   legge; CtrlGit non chiede e il file si perde (2.35.8 e 2.56.0). La correzione di I2 li legge per il *Merge*
   (`merge_settings`) ma non per il pull. Già in roadmap ("il pull e le `branch.<b>.mergeOptions`"). Riprodotto (A
   caso K, verificatore `i_b_bis_merge_options_autostash_in_a_pull`). Va corretto con I1, nella stessa funzione:
   per un pull che fa merge, `merge_settings(root, None, …)`. **S.**
3. **La configurazione letta in processo resta vecchia per i file inclusi e per `includeIf "onbranch:"`.** Il pool
   dei repository (`crates/ctrlgit-core/src/git/inproc.rs:75`, `:123`) si rinnova quando cambia il timbro
   (`config_files_stamp`, `:362`), che guarda `.git/config`, `config.worktree`, globale, XDG e sistema ma non i file
   inclusi né `HEAD`. Con `merge.autoStash` messo in un file incluso dopo che la finestra ha letto il repository, o
   un include `onbranch:` e un cambio di ramo, *Merge*, i fast-forward e *Rebase onto* non chiedono e il file si
   perde (l'inverso chiede senza motivo). Riprodotto con 2.35.8 e 2.56.0 (A casi I e J; verificatore, due test).
   Molto raro: `git config --global` scrive nel file del timbro. Non è una regressione (pool e timbro identici alla
   0.30.0, dove merge e rebase non chiedevano mai); vale per tutte le letture di configurazione in processo, non solo
   l'autostash. Correzione: le decisioni dell'autostash leggono da un'apertura gix fuori dal pool (0 processi, una
   manciata di file letti, solo sul thread della domanda); più tardi, i percorsi degli include e `HEAD` nel timbro.
   **S–M.** *Proposto importante dal revisore A, sceso a minore dalla contro-revisione.*
4. **Il checkout di un ramo remoto decide la domanda dai rami letti dalla finestra.** `local_tracking`
   (`crates/ctrlgit-ui/src/app.rs:4776`, `:4803-4820`) legge `repo.branches` sul thread della UI; il core
   (`ops/branch.rs:76-205`) rilegge il tracking da git e fa il fast-forward. Se il ramo locale ha preso l'upstream (o
   è stato creato) da terminale dopo l'ultima lettura, e il secondo click del doppio click arriva prima del refresh
   completo al ritorno del fuoco, non chiede e il file si perde. Il watcher ignora `.git/config`, quindi solo il
   refresh al fuoco o quello periodico se ne accorgono. Riprodotto da e2e con 0 ms tra i click; con 100 e 250 ms la
   domanda c'è (repository minuscolo, refresh di 15–30 ms: sui repository grandi e sul nodo Windows la finestra è più
   larga, non misurata). L'inverso (upstream tolto) chiede senza motivo. Non è una regressione (nella 0.30.0 non
   chiedeva mai). Correzione: per un ramo remoto passare sempre da `queue_asking_git_autostash` con una funzione del
   core che usa la stessa logica di `checkout` (0 processi git senza le impostazioni; al più un `rev-parse` con).
   **S–M.** *Proposto importante dal revisore B, sceso a minore dalla contro-revisione.* L'esempio del revisore
   (il commit nuovo aggiunge `x`) non era il caso giusto: lì git cancella l'ignorato anche senza autostash.
5. **I record resolve-undo vengono azzerati anche quando il `--3way` poi rifiuta.** `ops/stash.rs:1094-1098`:
   `forget_old_resolutions` gira prima di `git apply --3way`; con una risoluzione non committata e un file modificato
   che fa rifiutare l'apply, l'apply fallisce e il record della risoluzione è sparito (*Restart* e `git checkout -m`
   non possono più rimetterla in conflitto; nessun contenuto perso). Correzione: leggere la condizione prima e
   azzerare dopo un `--3way` che ha lasciato conflitti (`git apply` non scrive record REUC). Riprodotto (C, test
   `c4_…`). **S.**
6. **Un apply riuscito azzera anche il record di una risoluzione non committata**, come fa `git stash apply` e a
   differenza di `git apply --3way` da terminale. Accettabile; al più una riga nella guida. Riprodotto con 2.35.8 e
   2.56.0 (C, `c3_…`). **S** (documentazione).
7. **I3 costa 2 processi git in più su *Apply file from stash*, non 1** (`ls-files -u -z` e `update-index
   --clear-resolve-undo`), 1 su *Apply Patch*; solo sul ramo `--3way`, che è già di ripiego. La frase "un processo
   git in più solo su quel ramo" in `REVISIONE_RELEASE_2026-12-07.md` va corretta. Con `inproc::has_resolve_undo` e
   `inproc::unmerged_paths`, che esistono già, il caso comune (nessun record) costerebbe 0. Verificato che senza
   record `update-index` non riscrive l'indice. **S.**
8. **Errore di lettura dei conflitti gestito in due modi**: `patch.rs:1110-1111` (`unwrap_or_default`, azzera
   comunque) e `stash.rs:1096` (`is_ok_and`, non azzera). Irrilevante in pratica; da allineare al secondo. **S.**
9. **Sequencer fermo dopo un pick committato a mano**: *Restart* rimette in conflitto la risoluzione già committata
   (`ops/conflict.rs:96-144` con `gitdir.rs:452`). Nasce quasi solo da un `git commit` da terminale a metà di un
   `cherry-pick A B`; nulla si perde (il contenuto è in HEAD). Già nella 0.30.0. Riprodotto (C, `c5_…`). **S–M.**
10. **Il test e2e di I3 non passa dal clic**: chiama `ops::stash_apply_file` e non *Apply file from stash*
    (`app.rs:4283`); per *Apply Patch* c'è solo il test core. **S.**
11. **Con la modalità "Git only" (`inProcessReads` spento) o quando l'apertura in processo fallisce, ci sono 1–4
    processi git in più prima di ogni merge, rebase e fast-forward, anche senza le impostazioni**: merge 4 (`config
    merge.autoStash`, `merge.ff`, `symbolic-ref`, `branch.<b>.mergeOptions`), fast-forward 2–3, merge trascinato su un
    ramo non attivo 3, checkout di un ramo remoto 2, *Rebase onto* 1. Basta che la lista sia più vecchia di 3 s.
    Sul thread, non per frame; il pull lo faceva già. Correzione: `merge.ff` e `mergeOptions` letti solo con
    l'autostash acceso, o un solo `git config -z --get-regexp`; un test e2e anche per questa modalità. (A e B.)
    **S.**
12. **`branch.<b>.mergeOptions` letto più semplice di git** (`ops/remote.rs:283`, `split_whitespace`): falsi negativi
    con `'--autostash'` tra virgolette, un'abbreviazione come `--autos`, o `--allow-unrelated-histories --autostash`
    su storie senza commit comune (il `merge-base` della riga 258 dice false, git fonde e fa l'autostash). Riprodotto
    con i tre git (A caso D). Configurazioni rare. **S.**
13. **Falsi positivi rari, solo per chi ha già l'autostash acceso**: `pull.twohead=resolve`; worktree collegato con
    `includeIf "gitdir:<main>/.git"` (gix applica l'include, git no); `includeIf hasconfig:` con 2.35.8; con 2.35.8
    un `pull --rebase` che fa solo un fast-forward non fa l'autostash. Nessuna perdita. (A.) **S.**
14. **Due azioni uguali di fila aprono due domande**, la seconda vecchia (nomina file già nel Cestino; *Stash
    Anyway* poi rifà un merge che non cambia nulla e dice "Merged"). `git_autostash.rs:186`, `id: next_run_id()`.
    Nessun danno, `git_autostash_asked` rilegge tutto; nella 0.30.0 il secondo job partiva comunque. Correzione:
    `same_as_alike()` per merge, fast-forward e rebase, come per pull e stash. Riprodotto (B). **S.**
15. **Senza autostash, con la lista più vecchia di 3 s, merge, rebase e fast-forward passano da un thread prima della
    coda**: un'azione cliccata subito dopo (un *Push*) potrebbe entrare in coda prima. Sospetto da lettura del codice,
    non riprodotto (B e D). **S** da verificare.
16. **`--autostash` sembra un trattino solo** nel font dell'app (`git_autostash.rs:417`; D, screenshot 20 e
    `crop-dashes.png`): metterlo tra virgolette o in un riquadro. **S.**
17. **"Before the checkout" è impreciso**: nel checkout di un ramo remoto l'autostash parte nel `merge --ff-only` che
    segue (D, screenshot 14). **S.**
18. **`idle()` è vero mentre la lettura della domanda è in volo**: i test che aspettano `idle` devono aspettare anche
    `reads_pending == 0`, come fanno ora `branches.rs` e `hooks.rs`. Da scrivere nella skill `write-tests`. (B.) **S.**
19. **Se il repository cambia mentre la lettura della domanda è in corso, l'azione si perde senza un messaggio**
    (`apply_read_answers`), come per il pull. (B.) **S.**

## Percorsi nella finestra vera

27 percorsi (D), ognuno con screenshot in `~/.cache/ctrlgit-review/rr-0301-d/`:

- **Senza autostash** (01–08): pull pulito e con modifiche locali, merge dal menu e trascinando, *Rebase onto*,
  fast-forward dal menu dei rami e del grafo, checkout di un ramo remoto con il locale indietro. Nessuna domanda,
  nessun comando git nuovo nelle tracce.
- **`merge.autoStash=true`** (09–15): merge, fast-forward dai due menu, checkout del remoto chiedono e nominano i file
  e l'impostazione; *Annulla* non lancia nulla; *Stash Anyway* mette `x/` nel Cestino, l'azione va e le modifiche
  tornano. Git vero conferma che `git merge` avrebbe cancellato `x/`.
- **`rebase.autoStash=true`** (16–19): chiede anche sul ramo già aggiornato (git stasha anche lì); un merge con solo
  `rebase.autoStash` non chiede.
- **`branch.main.mergeOptions=--autostash`** (20, 21, 27) e **merge con nulla da unire** (22, nessuna domanda, come
  git).
- **I3** (23–26): dopo un merge risolto e committato, *Apply This File from Stash* in conflitto azzera i record; *Restart*
  rimette in conflitto solo il file dell'apply; il merge vecchio resta com'era.
- La palette dei comandi si comporta come i menu. Nessun blocco della finestra, nessun panic.

## Cosa non è stato coperto

- **Windows nella finestra vera**: saltato (`win.sh shot` avrebbe compilato sul nodo, un job alla volta, oltre il
  tempo). La suite Windows è verde sullo stesso codice.
- Il checkout di una PR con un forge vero, *Apply Patch* da file nel selettore nativo, il *Pull* con l'autostash della
  configurazione nella finestra (letti nel codice e coperti dai test, non provati a mano).
- Quanto dura il refresh completo al ritorno del fuoco su un repository grande e sul nodo Windows (decide quanto è
  probabile il minore 4).
- `GIT_CONFIG_COUNT`/`GIT_CONFIG_PARAMETERS`, `safe.directory`, la configurazione "portable" di Git for Windows,
  `submodule.<x>.update=merge|rebase` con l'autostash del submodule.

## Correzioni del 07/12/2026

Decise da Matteo prima della 0.30.1: I1, il minore 2 e il minore 1. Gli altri minori (3–19) sono in
[`ROADMAP.md`](../ROADMAP.md), voce *L'autostash della configurazione e I3: ciò che la revisione della 0.30.1 ha
lasciato*, ognuno con il suo *Fatto quando*.

- **I1, `pull.autoStash`.** `ops::pull_autostashes` (`crates/ctrlgit-core/src/ops/remote.rs`) legge prima
  `pull.autoStash` (`ops::pull_autostash_setting`): se è impostato, vero o falso, e la versione di git è almeno
  2.51 (`PULL_AUTOSTASH_GIT`), decide lui; altrimenti la regola di prima. La versione è quella già in cache dal
  controllo della finestra (`ops::git_version`), chiesta solo con `pull.autoStash` impostato: 0 processi git in
  più. Con una versione sconosciuta `pull.autoStash=true` conta e `false` no (meglio una domanda in più che un
  file perso).
- **Minore 2, il pull che fa merge e le `branch.<b>.mergeOptions`.** Senza `pull.autoStash`, un pull che fa merge
  usa ciò che `git merge` leggerebbe (`ops::merge_autostash_on`: `merge.autoStash`, poi l'ultimo
  `--[no-]autostash` delle `mergeOptions`); uno che fa rebase resta su `rebase.autoStash`. Provato con git vero
  2.35.8 e 2.56.0: con 2.56 `pull.autoStash=false` vince anche su `--autostash` nelle `mergeOptions` (`git pull`
  passa `--no-autostash` a `git merge`, dopo le opzioni del ramo) e `pull.autoStash=true` su `--no-autostash`; con
  2.35.8 `pull.autoStash` è ignorato e le `mergeOptions` decidono. `merge_settings` è divisa in tre funzioni, così
  `merge.ff` si legge solo con l'autostash acceso (un processo in meno con "Git only", minore 11). Tolta dalla
  roadmap la voce "il pull e le `branch.<b>.mergeOptions`".
- **Minore 1, ".;" dopo *Stash Anyway*.** `with_the_bin_note` (`crates/ctrlgit-ui/src/app/git_autostash.rs`) toglie
  il punto finale del messaggio come già quello dell'errore, prima della nota sul Cestino. Corregge anche *Interactive rebase
  completed.;* (minore 13 della revisione del 07/12 in roadmap: resta da scrivere il suo e2e).
- **Minore 7, la frase sui processi di I3** in [`REVISIONE_RELEASE_2026-12-07.md`](REVISIONE_RELEASE_2026-12-07.md)
  corretta (due processi su *Apply file from stash*, uno su *Apply Patch*).
- **Test.** Core: `a_pull_autostashes_as_pull_autostash_and_the_branch_options_say_with_each_git`
  (`crates/ctrlgit-core/tests/git_autostash.rs`), con il git del PATH e, dove ci sono, 2.35.8 e 2.56.0 di
  `~/.cache/ctrlgit-gits`: per ogni caso ciò che CtrlGit risponde, senza processi git, e ciò che il pull di quel git
  fa a `x/build.log`; fallisce senza la correzione. e2e (`e2e_tests/autostash_config.rs`):
  `e2e_a_pull_with_pull_autostash_asks_first` e `e2e_a_pull_without_the_autostash_settings_starts_no_git_process_first`;
  `stashed_anyway` controlla che il messaggio non abbia ".;" (merge, rebase, fast-forward, checkout). Unitario:
  `the_bin_note_follows_the_last_word_of_the_message`.
- **Contro-revisione** (un subagente indipendente: diff, `builtin/pull.c` di 2.56, git vero 2.35.8 e 2.56.0, la
  correzione tolta in una copia). Nessun difetto nelle tre correzioni; la divisione di `merge_settings` tiene
  l'ordine di git. Confermati e corretti: i test core dipendevano dalla configurazione globale della macchina (con
  `pull.autoStash=true` nel globale due test fallivano; ora `git_autostash.rs` isola `GIT_CONFIG_GLOBAL` e
  `GIT_CONFIG_NOSYSTEM` per tutto il processo); con "Git only" il pull lancia più processi (fino a 7 nel modo di
  git): detto nel CHANGELOG ("con le letture in processo") e nella voce del minore 11 in roadmap. Accolti due
  rilievi minori: la versione sconosciuta (sopra) e la frase della guida sul pull *Fast-forward only* che fa
  rebase. In roadmap: la domanda del pull che non nomina l'impostazione (era così anche prima).
