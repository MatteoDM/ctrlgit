# Revisione della prossima release, 06/12/2026

Revisione mirata di ciò che entra nella release dopo la v0.28.0: il diff `v0.28.0..3d9f537e` su `main` (44 commit,
117 file, +18.326 / −2.130 righe). Chiesta da Matteo il 06/12/2026, prima di `/release`. Nessuna correzione al codice
in questa sessione: le decide Matteo.

## Riassunto

| Gravità | Quanti | Da v0.28.0 |
| :--- | ---: | :--- |
| **Bloccanti** | 2 | regressioni tutti e due |
| **Importanti** | 3 | nessuna regressione: I1 è una promessa nuova del CHANGELOG non mantenuta, I2 e I3 c'erano già |
| **Minori** | 27 | detto punto per punto dove si sa |

**La release può partire dopo i due bloccanti**, tutti e due nella domanda *Trust This Repository?* e tutti e due
nati il 06/12 con `ccae6295` (taglie S e M). Consiglio di unire alle loro correzioni anche I1 (S) e I3 (S): sono
piccole e toccano promesse di questa release o dati su un remoto condiviso. I2 (M) può aspettare la release dopo, con
una riga nei limiti noti.

- **B1.** Una chiave di config con un carattere non ASCII al sesto byte (`diff.élan.textconv`) fa chiudere l'app
  appena il repository non fidato si apre. S.
- **B2.** Un comando che git esegue può finire fra gli alias, oltre i 50 mostrati, e la domanda di fiducia non lo
  mostra (basta un nome di sottosezione con `: alias.`). M (S nella forma minima).
- **I1.** L'Hard Reset butta via senza nominarla una versione solo in stage il cui file su disco è tornato com'è in
  HEAD; a conferma spenta parte invece di rifiutare. S.
- **I2.** Un rebase interattivo fermo su un conflitto e seguito da uno `squash`: dopo *Continue* il commit unito tiene
  i commenti `#` di git nel messaggio. C'era già, il rebase su un ramo lo rende più frequente. M.
- **I3.** *Delete branch 'origin/b' on its remote* cancella il **tag** `b` del remoto quando il ramo non c'è più lì.
  C'era già. S.

Il resto di ciò che il CHANGELOG `[Unreleased]` promette regge: lo dicono i 28 percorsi nella finestra vera (23 su
Linux, 5 su Windows), le cinque letture del diff e le due suite.

Suite: Linux **2877 passati, 0 falliti, 35 ignorati**; Windows **2771 passati, 0 falliti, 36 ignorati**; clippy e
`cargo fmt --check` puliti su entrambi.

## Metodo

- **Parte A**, il diff come insieme: cinque revisori indipendenti in parallelo (guard e discard; nomi dei rami, push e
  rebase; dialoghi; interfaccia; prestazioni e Windows), ognuno con la sua copia di `3d9f537e` e la sua cartella
  target, con prove su git 2.56 vero o con test usa e getta. Le prove le ho rilanciate io (i test dei punti B1, B2,
  I1, I3 e i minori 1–3, I2 e I3 riprodotti anche con git a mano).
- **Parte B**, 28 percorsi nella finestra vera: 23 su Linux (release `3d9f537e` su Xvfb `:100`–`:103`, quattro agenti
  in parallelo, `CTRLGIT_CONFIG_DIR`, `XDG_DATA_HOME` e `GIT_CONFIG_GLOBAL` in cartelle di prova, repository usa e
  getta con remoti `file://`), 5 su Windows (`win.sh shot`, build debug di `3d9f537e`, il Cestino vero del nodo).
  Ogni percorso finisce con un controllo con git di cosa è successo davvero.
- **Parte C**, le suite su `3d9f537e`: Linux nella cartella target del worktree, Windows con `win.sh`.
- **Contro-revisione**: un subagente indipendente ha riprodotto da zero i due bloccanti, i tre importanti e quattro
  punti proposti come importanti, senza le mie conclusioni. Tutti reggono; quattro sono scesi a minori (sezione
  *Contro-revisione*).
- I test usa e getta sono nelle sandbox `~/.cache/ctrlgit-wt/rr-*/src` (citati punto per punto); non sono nel
  repository.

## Bloccanti

### B1. La domanda di fiducia fa chiudere l'app con una chiave di config non ASCII

- **Gravità:** bloccante. **Regressione** di `ccae6295` (06/12).
- **Cosa succede.** `is_alias_line` taglia il nome della chiave al byte 6 (`key[..6]`) senza guardare il confine del
  carattere. Con `diff.élan.textconv`, `hook.<nome>.command` o qualunque chiave che esegue un comando con un carattere
  di più byte che attraversa il byte 6, la funzione va in panic. `trust_lines` gira a ogni frame sul thread
  dell'interfaccia: l'app si chiude appena il repository non fidato si apre, e (dal codice, non provato a schermo) a
  ogni avvio se era l'ultimo aperto. git accetta la chiave (`git config 'diff.élan.textconv' cat`).
- **Passi.** `git init r && git -C r config 'diff.élan.textconv' cat`, poi aprire `r` in CtrlGit.
- **Prova.** `panicked at crates/ctrlgit-ui/src/app/prompt_modal.rs:1677:48: end byte index 6 is not a char boundary;
  it is inside 'é' (bytes 5..7 of string)`, in tre test del revisore dell'interfaccia
  (`rr-ui/src/crates/ctrlgit-ui/src/app/e2e_tests/flows_ui.rs`, `rr_ui_trust_question_survives_an_accented_diff_driver`
  e `…_a_multibyte_filter_name`; test unitario `rr_ui_alias_check_on_a_multibyte_key_does_not_panic`) e in quello della
  contro-revisione. Il core usa già `key.get(..6)` (`trust.rs:597`).
- **Dove:** `crates/ctrlgit-ui/src/app/prompt_modal.rs:1672-1678`.
- **Correzione:** `key.get(..6).is_some_and(|p| p.eq_ignore_ascii_case("alias."))`, o quella di B2, che la rende
  inutile. Un test con una chiave non ASCII. **S.**

### B2. Un comando che git esegue può nascondersi fra gli alias non mostrati

- **Gravità:** bloccante: la domanda di sicurezza tace un comando che git esegue. **Regressione** di `ccae6295`
  (v0.28.0 mostrava tutte le righe in una lista che scorre).
- **Cosa succede.** La domanda mostra prima ogni comando e poi i primi 50 alias. Se una riga è un alias lo decide dalla
  stringa mostrata: l'ultimo pezzo dopo `": "` comincia con `alias.`. Una sottosezione può contenere `": "`, quindi
  `hook.x: alias.y.command` (un hook da config che git esegue al commit) o `diff.zz: alias.z.textconv` (un textconv che
  git esegue a ogni diff) vengono presi per alias e, con più di 50 alias o righe simili davanti, finiscono in "… and N
  more aliases". La contro-revisione ha visto che non serve `help.autocorrect`: bastano 60 chiavi
  `diff.dNN: alias.z.textconv = cat` innocue prima di quella che conta.
- **Passi.** In un `.git/config`: 60 alias (o 60 `diff.dNN: alias.z.textconv = cat`) e
  `[hook "x: alias.y"] command = touch ../HOOK-RAN` / `event = pre-commit`; aprire il repository. `git commit` lì crea
  `HOOK-RAN`.
- **Prova.** Test unitario `rr_ui_a_hook_named_like_an_alias_is_listed` (le ultime righe sono `alias.a48`,
  `alias.a49`, `… and 11 more aliases`) e i due test `claim2_*` della contro-revisione (`EVIL shown: false`); git 2.56
  esegue l'hook.
- **Dove:** `crates/ctrlgit-ui/src/app/prompt_modal.rs:1672-1678` e `:1685`. Stessa causa, già in v0.28.0: il
  riconoscimento di `core.worktree` in `trust_question` (`:1711-1720`) con la sorgente di un file `.git/remotes/x:
  core.worktree` (letto, non provato).
- **Correzione:** il core dice il tipo di ogni `RepoCommand` (alias, `core.worktree`, altro) dove lo produce
  (`crates/ctrlgit-core/src/trust.rs:479-490`) e l'interfaccia legge quel campo invece della stringa. Corregge anche
  B1. **M** (S nella forma minima: un alias è solo una sorgente che è esattamente `alias.<nome>` o
  `submodule <path>: alias.<nome>`).

## Importanti

### I1. L'Hard Reset perde senza dirlo una versione solo in stage

- **Gravità:** importante. Il CHANGELOG di questa release promette che "a reset that would throw away uncommitted work
  is refused" (a conferma spenta) e che la domanda nomina ciò che va; qui nessuna delle due cose. La perdita silenziosa
  c'era già in v0.28.0 (che faceva solo `git reset --hard` con un avviso generico); la promessa è nuova.
- **Cosa succede.** `plan_a_hard_reset` vede il lavoro da perdere con `git diff HEAD` (il disco contro HEAD) e, a
  parte, le versioni solo in stage **il cui file non è più su disco**. Una versione in stage con il file su disco
  tornato uguale a HEAD non cade in nessuna delle due: la domanda scrive "Nothing uncommitted is thrown away", e
  `hard_reset_unasked` parte. Il blob resta solo fra gli oggetti irraggiungibili fino al `gc`.
- **Passi.**
  ```bash
  echo committed > a.txt; git add -A; git commit -m target
  echo head > b.txt; git add -A; git commit -m head
  echo "staged work" > a.txt; git add a.txt
  echo committed > a.txt     # il file su disco torna com'è in HEAD
  ```
  poi *Reset current branch to this… → Hard* su `HEAD` (o su `target`), o lo stesso con la conferma spenta.
- **Prova.** `preview to HEAD: lost=[] lost_staged=[] to_trash=[] refusal=None`, `unasked: Ok(Discarded …)`,
  indice tornato a `d0fe822`, il blob `staged work` irraggiungibile (`rr-guard/…/tests/flows_guard.rs`,
  `rr_staged_version_with_the_disk_back_at_head`; `claim3_staged_version_back_to_head` della contro-revisione).
- **Dove:** `crates/ctrlgit-core/src/ops/working_tree_guard.rs:4249` (`lost.retain(a_file_on_disk)`) e `:4254-4258`
  (il filtro di `lost_staged`); il testo in `crates/ctrlgit-ui/src/app/prompt_modal.rs:263-268`.
- **Correzione:** mettere in `lost_staged` ogni versione in stage che non sta in `lost` dopo il `retain`; la nota dice
  "the staged version of 'a.txt' (the file on disk is the commit's)". `check_still` e `hard_reset_unasked` leggono già
  `lost_staged`. Nessun processo in più. **S.**

### I2. Dopo un conflitto, lo `squash` che segue tiene i commenti di git nel messaggio

- **Gravità:** importante: la storia viene scritta con messaggi sporchi senza avviso, nel flusso che questa release
  porta avanti (*Interactive Rebase 'a' onto 'b'*). **C'era già** (`fb2d3b13`, 08/11).
- **Cosa succede.** *Continue* del pannello passa sempre un messaggio (il riassunto è precompilato da quello di git e
  il pulsante è spento se è vuoto), quindi `typed` è sempre vero e CtrlGit lancia
  `git -c commit.cleanup=scissors rebase --continue`. La `-c` vale per tutto il `--continue`, anche per gli `squash`
  che vengono dopo: con `scissors` git non toglie le righe `#` del messaggio che compone.
- **Passi.** Un ramo `a` con `a2` in conflitto con `b` e `a3` dopo; *Interactive Rebase 'a' onto 'b'…*, `a3` in
  *Squash*, Start; risolvere, *Save and mark resolved*, *Continue Rebase*.
- **Prova.** Il commit risultante si chiama `# This is a combination of 2 commits.` (percorso 9,
  `gui2-p9r-02-done.png`, ripetuto due volte). Con git a mano, sullo stesso stato:
  `git -c commit.cleanup=scissors rebase --continue` dà il messaggio con `# This is a combination…`, `# Conflicts:` e
  `# This is the commit message #2:`; `git rebase --continue` dà `a2: change l2\n\na3: add a3`. Test
  `claim8_…` della contro-revisione.
- **Dove:** `crates/ctrlgit-core/src/ops/operation.rs:613` (`typed`) e `:620-623`.
- **Correzione:** per un rebase, se il messaggio è quello che git ha preparato (tolto il blocco `# Conflicts:`),
  continuare senza la `-c`; se l'utente l'ha cambiato, fare prima il commit del passo fermo
  (`git commit --cleanup=whitespace -F …`, come già il cherry-pick) e poi `rebase --continue` senza la `-c`. Un test:
  un conflitto seguito da uno squash. **M.**

### I3. Cancellare un ramo remoto sparito cancella il tag del remoto con lo stesso nome

- **Gravità:** importante: cancella dati su un remoto condiviso (un tag di release che ha il nome di un ramo, come
  `release-1.0`) e la barra di stato dice *Deleted remote branch 'origin/b'*. **C'era già.**
- **Cosa succede.** `delete_remote_branch` lancia `git push origin --delete b`. Quando il remoto non ha più il ramo `b`
  (un collega l'ha cancellato) ma qui resta `refs/remotes/origin/b`, git risolve `b` sul remoto come `refs/tags/b` e
  cancella il tag. Con ramo e tag tutti e due sul remoto, git rifiuta ("matches more than one").
- **Passi e prova** (git 2.56, rifatto da me):
  ```bash
  git init -q --bare -b main p.git; git init -q -b main p; cd p; git remote add origin file://$PWD/../p.git
  git commit -q --allow-empty -m i; git tag b; git switch -qc b; git commit -q --allow-empty -m x
  git push -q --set-upstream origin refs/heads/b; git push -q origin refs/tags/b
  git --git-dir=../p.git update-ref -d refs/heads/b
  git push origin --delete b       # " - [deleted] b"; ls-remote: refs/tags/b non c'è più
  ```
  Test `deleting_a_stale_remote_branch_deletes_a_remote_tag_of_its_name` (`rr-refs/…/tests/flows_refs.rs`) e
  `claim4_…` della contro-revisione.
- **Dove:** `crates/ctrlgit-core/src/ops/branch.rs:832`.
- **Correzione:** `git push <remote> --delete refs/heads/<branch>`. Un test con il tag. **S.**

## Minori

Ognuno con la prova citata; quelli segnati *letto* sono dimostrati sul codice e non riprodotti.

**Nomi dei rami (c'erano già; stessa famiglia della release, rimasta fuori dalla correzione).**

1. *Create Tag Here…*, *Create Branch Here…* ed *Export Branch as Archive…* nel menu di un ramo locale `b` con un tag
   `b`: il tag va sul commit del tag, il ramo fallisce ("ambiguous object name"), l'archivio è l'albero del tag.
   `crates/ctrlgit-ui/src/branch_menu.rs:1692-1699`, `:1744-1746`. Correzione: `branch_revision` in quei tre punti
   (provato: `git tag t refs/heads/b`, `checkout -b n refs/heads/b`, `archive refs/heads/b` prendono il ramo). Test
   `create_tag_here_on_a_branch_named_like_a_tag_tags_the_tag`, `create_branch_here_on_a_branch_named_like_a_tag`,
   `claim5_…`. **S.**
2. *Checkout tag 'b' (detached HEAD)* (grafo, doppio clic e Invio nella barra laterale) con un ramo `b` passa al ramo;
   il gruppo *Tags* di *Add Worktree* mette il ramo nel worktree. `graph/canvas.rs:962-964`, `sidebar/mod.rs:3598`,
   `:3605`, `app/actions.rs:237`, `ops/branch.rs:81-82`. Correzione: `refs/tags/<nome>` per un tag. Test
   `checkout_of_a_tag_named_like_a_branch`, `claim6_…`. **S.**
3. *Pull From…* `origin`/`b` con un tag `b` sul remoto scarica il tag (`* tag b -> FETCH_HEAD`, "Already up to date")
   e dice che è andato. `ops/remote.rs:182-185`. Correzione: `refs/heads/<branch>`. Test
   `pull_from_a_remote_branch_named_like_a_tag_pulls_the_tag`, `claim7_…`. **S.**
4. `branch_menu::revision_of` (Compare, selettore) guarda solo i tag, non `refs/<nome>`: con un ramo `heads/x` accanto
   a `x` Compare confronta `x` (provato con `git rev-parse heads/x`). Caso limite. **S.**

**Hard Reset e discard.**

5. A conferma spenta, il rifiuto per un file **ignorato** consiglia "stash it with the untracked files included", che
   non lo prende (serve `-a`): seguito il consiglio, lo stesso rifiuto. `ops/replay.rs:317-320`. Test
   `rr_unasked_refusal_advice_for_an_ignored_file`. **S.** Nuovo.
6. Costo dell'Hard Reset: da 1 processo git (v0.28.0) a 12 per un'azione con la domanda (5 per la lettura, rilette
   all'esecuzione, `rev-parse --show-toplevel`, il reset), e una `lstat` per file e fino a tre per cartella dei
   percorsi che il commit cambia, due volte. Misure Linux: `big-reset` (50.000 percorsi) 72.078 statx e 449–558 ms
   per lettura; `big-history` 111–118 ms per la domanda. Stima Windows a 30 µs per sonda: ~2 s per lettura, due
   volte, più 12 avvii di processo. In background e una volta per azione: minore, ma **da misurare su Windows** prima
   di dirlo accettabile. `working_tree_guard.rs:4020`, `:4168`, `:1678`, `:4514`; `replay.rs:283-340`. Correzione:
   l'esecuzione riusa la lettura dell'anteprima come base, leggere per cartelle (`read_dir`) invece che per file, unire
   i due `diff --cached`. **M.** Regressione (il prezzo del guard).
7. Hard Reset con più di 1.000 file *Skip Worktree* (`sparse.expectFilesOutsideOfPatterns`): una `lstat` per ognuno
   (96.118 su `big-sparse`, ~250 ms; ~2,9 s stimati su Windows), anche se il ramo finale non la usa.
   `working_tree_guard.rs:4270-4271`. **S.** Nuovo.
8. Su Windows, un Hard Reset con un file tenuto aperto da un altro programma (`--hold f1.txt`): il Cestino prende due
   file su tre, poi si ferma e il reset non parte; il working tree resta a metà (`base3.txt` e `s.txt` nel Cestino).
   Il messaggio lo dice ("Nothing was reset by git: the Recycle Bin took 2 of the files…; the rest is as it was. Put
   them back from the Recycle Bin…"), come per i discard (B1 del 27/11), e la fine voluta è comunque buttarli. Il
   rebase invece controlla prima i file in uso. Percorso W5, `win-w5-hard-reset-file-in-use.png`. Correzione: lo stesso
   controllo del rebase prima del Cestino. **S–M.**
9. Il CHANGELOG (*Discarding a folder takes back the staged change of a file marked Assume Unchanged in it*) e la User
   Guide promettono una correzione che l'utente non raggiunge: `0d48797b` corregge `ops::discard_files`, che
   l'interfaccia non chiama; l'unico discard di cartella (*Discard Changes in Folder…* della lista *Unstaged*) scarta
   solo le modifiche non in stage e lo dice. Percorso 6. Correzione: togliere la voce o riscriverla come cambio
   interno, correggere la frase della guida. **S.**
10. La conferma di *Discard all changes* dice di un file *Assume Unchanged* "it stays as it is", ma la sua modifica in
    stage va via (giustamente). `ops/working_tree_preview.rs:303-306`, `gui1-p6-10-discardall-confirm.png`. **S.**
11. *Discard all changes* in un repository con solo un commit `--allow-empty`: esito giusto, ma due
    `git checkout -- .` falliti restano come errori nella Git Console (⚠2). `working_tree_guard.rs:3529`,
    `gui1-p5-08-console-errors.png`. **S.**
12. Il dialogo *Deinitialize Submodule…* con `.gitmodules` modificato e non in stage dice "Its checked-out commit… is
    not the one recorded" e, con Force, "deinitializes it at another commit": falso, git rifiuta per `.gitmodules`.
    Il dialogo spinge a Force con una ragione inventata (niente si perde: il lavoro sarebbe nominato).
    `ops/submodule.rs:389` (`deinit_needs_force` prende ogni errore di `git rm -n`), `app/submodules.rs:1836-1856`.
    Riprodotto due volte, `gui3-p19b-03-deinit.png`. *Delete This Submodule…* ha già *Stage .gitmodules*. **S.** C'era
    già.

**Rebase su un ramo e set-aside.**

13. *Interactive Rebase 'a' onto 'b'* su Windows: `empty_commits` mette sulla riga di comando tutti gli hash dei commit
    che `b` ha già; oltre ~790 la riga supera 32.767 caratteri e CreateProcess rifiuta (37.010 caratteri con 900
    commit; su Linux passa). Caso raro (un ramo ribasato su una sua copia riscritta). `interactive_rebase.rs:387-403`.
    Correzione: `--stdin`. **S.** Nuovo.
14. Ogni rebase lancia 3 processi git in più (`tracked_on_the_way`) anche senza niente da mettere da parte: 740 → 926 ms
    su un `main` avanti di 5.000 commit. `set_aside.rs:690`, `:233`; `replay.rs:214`. Correzione: prima un
    `log --name-status --diff-filter=D` economico, il `--cherry-pick` solo se serve. **S–M.** Nuovo.
15. Il set-aside fa ~12 chiamate al file system per file (20.000 file: 140.356 statx, 40.008 mkdir; ~1 s su Linux,
    ~7 s stimati su Windows). `set_aside.rs:115`, `:362` (`create_dir_all` per file), `:308`. **S.** Funzione nuova.
16. Su Windows il messaggio di un ramo tenuto in un altro worktree mostra il percorso come `\\?\C:\…`
    (`canonicalize` invece di `git::discover::canonical_path`). `gitdir.rs:417`, `repo.rs:1813`,
    `interactive_rebase.rs:442-449`. *Letto.* **S.**
17. "Rebased onto 'main'. The remote branch may need a force push." anche su un ramo senza upstream.
    `app/actions.rs:2042-2046`. **S.** C'era già.

**Worktree e refresh.**

18. Con la lista dei worktree illeggibile (*Can't read the worktree list*), il menu del trascinamento offre di nuovo
    *Merge into*, *Rebase* e *Interactive Rebase* per un ramo in rebase in un altro worktree; git rifiuta il checkout.
    `gui4-p23-14-drop-unreadable-2.png`. Correzione: una nota "can't tell which branches other worktrees use". **S.**
19. Con la lista illeggibile, ogni refresh completo aspetta 50 ms e la rilegge. `repo.rs:1765-1768`. *Letto.* **S.**
20. Il refresh sonda anche il worktree corrente per un'operazione in corso, poi la scarta: +6–9 sonde per refresh.
    `repo.rs:1789-1796`. **S.**
21. Le anteprime di deinit e del discard di un sottomodulo lanciano un `git ls-files --others` in più per repository.
    `ops/submodule.rs:1576-1578`, `working_tree_guard.rs:2023`. *Letto.* **S.**

**Interfaccia.**

22. Domanda di fiducia: un valore con molti spazi va a capo e la sua seconda metà parte dal bordo come un'altra riga
    della lista (`filter.evil.clean = "cat" + 30 spazi + "hook pre-commit   .git/hooks/pre-commit"`). Il commento di
    `one_line` promette di più. `prompt_modal.rs:2566-2574`. Test `rr_ui_trust_value_can_still_draw_another_line_by_wrapping`.
    **S.**
23. Domanda di fiducia: i caratteri di formato (U+202E, U+200B, U+FEFF…) non diventano escape: `ssh -i key‮​txt.exe`
    si legge `ssh -i keytxt.exe`. egui non riordina il bidi, quindi niente si nasconde del tutto.
    `prompt_modal.rs:1649`, `gui4-p22-15-crop-bidi.png`. **S.** Nuovo.
24. Domanda di fiducia: "Git runs them while CtrlGit only reads the repository (when it opens, on every refresh)" anche
    per un hook `pre-push` o `pre-commit`, che git esegue solo al push o al commit. `prompt_modal.rs:1726-1736`. **S.**
    C'era già.
25. Palette: dopo un comando a due passi (*Interactive Rebase Current Branch onto…*), `Ctrl+Shift+P` mette il cursore
    prima di `> ` e quello che si scrive diventa una ricerca di file (`abc>`). Riprodotto due volte,
    `gui4-p21-26-crop.png`. `modals/command_palette.rs` (`open()` e il `TextEdit` che tiene il cursore vecchio). **S.**
26. Dopo un cambio di repository, la barra di stato di B mostra l'etichetta di un lavoro locale di A ("Committing…",
    "Force pushing…") senza dire di quale repository è, e la riuscita non viene detta (il fallimento sì, e il push
    normale dice "Push completed in A"). `app.rs` ~4021 (`queue_local_job_in`), `app/messages.rs:296-302`,
    `gui3-p18-commit-status.png`. **S.**
27. A 470 punti (zoom 180 %) l'area di commit dell'inspector non sta nel pannello: *Push* va a capo una lettera per
    riga, il pulsante di commit esce a destra, il campo *New message:* del Reword va a capo a metà parola.
    `gui4-p21-04-470pt-nomouse.png`. Il CHANGELOG non promette quell'area; il grafo e l'editor del rebase sì e reggono.
    **S–M.**

**Fuori dalla numerazione** (già noti o solo nei test):

- I menu contestuali dei rami sono larghi quasi quanto la finestra (`gui2-p12-02-menu.png`): c'era già in v0.28.0
  (`popup::within_window`).
- L'editor del rebase non è virtualizzato (6,5 ms a 500 righe, 61 ms a 5.000): uguale in v0.28.0.
- Range-Diff di un ramo con un tag dello stesso nome e i rami tenuti da un `--update-refs` in un altro worktree:
  riprodotti, già nella roadmap.
- I due test sui sorgenti non vedono alcune forme: `dialog_openings.rs` un `&mut` restituito da un metodo, una scrittura
  per indice nella coda, `clone_from`; `dialog_actions_root.rs` un `repo_root` preso con una destrutturazione
  (`let Self { repo_root, .. } = self`). Oggi nessun sorgente le usa; correggerli o scriverle fra i limiti. **S.**

## Percorsi nella finestra vera (parte B)

Esiti: **ok** = l'app fa ciò che dice e git lo conferma; **problema** = vedi il punto citato.

| # | Percorso | Dove | Esito |
| :--- | :--- | :--- | :--- |
| 1 | Hard Reset dal grafo, Cestino acceso: modificato, in stage, nuovo in stage, `add -N`, non tracciato di mezzo; poi *Undo* | Linux | ok: la conferma nomina i 5 file (`gui1-p1-05-confirm-read.png`), nel Cestino con il contenuto "as they are now", `-c submodule.recurse=false reset --hard`; *Undo* (`reset --keep HEAD@{1}`) rimette i commit e non le modifiche, come dice il testo. Con 100.000 non tracciati: "Checking what the reset throws away…" e pulsante spento, poi "… and 4 more" |
| 2 | Hard Reset con un repository di mezzo (sano, `.git` rotto, `.git` vuoto, al posto di un file) | Linux | ok: rifiuto nella conferma, pulsante spento, niente toccato (`gui1-p2-02-confirm.png`) |
| 3 | Hard Reset con la conferma spenta, prima con lavoro e poi pulito | Linux | ok: rifiuta nominando `a.txt` e come andare avanti; pulito parte senza domanda; minore 5 per un file ignorato |
| 4 | Hard Reset dal reflog; un file non nominato cambiato o creato dopo la domanda | Linux | ok: "the working tree changed since the question", niente toccato; un file nominato e cambiato va nel Cestino nella versione nuova |
| 5 | *Discard all changes* dopo un primo commit `--allow-empty`, e in un repository normale | Linux | ok (tutto nel Cestino, l'ignorato resta come con `git clean -fd`); minore 11 |
| 6 | Discard di una cartella con un file *Assume Unchanged* in stage | Linux | problema: minore 9 (la correzione del CHANGELOG non è raggiungibile) e minore 10 |
| 7 | Discard di un sottomodulo; *Deinitialize* con un `.git` rotto o vuoto e con un clone senza HEAD dentro | Linux | ok: nominati, nel Cestino con il loro `.git` |
| 8 | Rebase interattivo di `a` su `b` dal trascinamento, riordino e squash; cambio di repository con l'editor aperto | Linux | ok: stessa lista di `git rebase -i b a` (salta il commit già applicato, tiene quello vuoto); "Leave This Repository?" con Stay/Leave; risultato giusto |
| 9 | Rebase interattivo su un ramo con un conflitto e uno squash, *Continue*; cambio a metà | Linux | problema: **I2** (`gui2-p9r-02-done.png`); il cambio a metà è giusto |
| 10 | Rebase interattivo dalla palette con il ramo corrente `rel` e un tag `rel` | Linux | ok: rebasa il ramo, il tag resta |
| 11 | Primo push (`--set-upstream origin refs/heads/rel`) e secondo push con un tag `rel`; force push con un hook lento e cambio di repository | Linux | ok: il remoto ha il ramo al commit giusto, nessun tag; il fallimento dell'hook è detto in B come "Push failed in r11" |
| 12 | Merge e fast-forward verso `feat` con un tag `feat` | Linux | ok: `git merge refs/heads/feat`, "Merge branch 'refs/heads/feat'"; `--ff-only refs/heads/feat` |
| 13 | Force push dopo un amend; ramo locale `origin/feat` accanto al remoto: checkout e Compare | Linux | ok: lease giusto; tutto agisce su `refs/remotes/origin/feat` |
| 14 | Rebase con `build/` messa da parte, poi un rebase fermo e *Abort* (in CtrlGit e da terminale) | Linux | ok: sha256 e mtime identici, cartella di appoggio rimossa |
| 15 | *Create Branch* → commit → checkout con modifiche locali (autostash) → merge con conflitto → un lato intero per file → commit | Linux | ok |
| 16 | Dialogo *Stash Changes…* aperto, cambio di repository, stash, *Pop* | Linux | ok: il cambio aspetta la chiusura del dialogo ("… opens once the dialog is closed"); B intatto |
| 17 | *Force Push* con la conferma aperta, cambio a B, conferma | Linux | ok in git (A pushato, B e il suo remoto intatti); minore 26 |
| 18 | Push e commit con un hook di 8 s, cambio a B durante | Linux | ok in git; minori 24 e 26 |
| 19 | Sottomodulo: *Update*, *Edit Submodule* (ramo), *Deinitialize* con cambio a metà | Linux | problema: minore 12 |
| 20 | Righe scelte con Ctrl+clic, cambio a B con rami omonimi, `Delete`; `Ctrl+Z`/`Ctrl+H`/`Ctrl+,`/`Ctrl+F` dietro un dialogo e dopo | Linux | ok: niente offerto in B; niente agisce dietro il dialogo; dopo `Esc` tutte tornano |
| 21 | Finestra a 646 e 470 punti con zoom 180 %, editor del rebase usato fino in fondo (Autosquash, Reset, Drop, Reword), rilancio largo | Linux | ok per ciò che il CHANGELOG promette (`gui4-p21-07-editor.png`; le larghezze scelte tornano); minori 25 e 27 |
| 22 | Domanda di fiducia: a capo, bidi, cartella con un a capo nel nome, 3.000 alias; *Trust* e *Don't Open* | Linux | ok (escape di `\n`, comandi prima, 50 alias e "… and 2951 more", reattiva; rifiutato non esegue nulla: `gui4-p22-03-question.png`); minore 23 |
| 23 | Ramo in rebase in un altro worktree: menu del trascinamento; lista dei worktree illeggibile | Linux | ok (nota giusta e non spaziata, `gui4-p23-04-menu-main-on-x.png`; *Can't read the worktree list* col tooltip); minore 18 |
| W1 | Rebase dalla palette con un file da mettere da parte tenuto aperto (`--hold build/out.bin`) | Windows | ok: "Nothing was rebased: 'build/out.bin' is in the rebase's way…", ramo intatto (`win-w1-rebase-file-in-use.png`) |
| W2 | Rebase interattivo su `main` dalla palette, con uno squash | Windows | ok: messaggio pulito "feature 2 / feature 3" sopra `main ahead` (`win-w2-interactive-onto-squash.png`) |
| W3 | *Discard All Changes…* dalla palette, Cestino di Windows | Windows | ok: i 5 elementi (`s`, `udir`, `u`, `f1`, `base3`) nel Cestino del nodo |
| W4 | Hard Reset dal grafo, poi `Ctrl+Z` | Windows | ok: la conferma nomina i 3 file (`win-w4-hard-reset-confirm.png`), che vanno nel Cestino; i non tracciati non di mezzo restano; *Undo* rimette i commit (`win-w4-after-undo.png`) |
| W5 | Lo stesso Hard Reset con `f1.txt` tenuto aperto | Windows | problema: minore 8 |

Su Windows il job cancella la sua cartella alla fine: lo stato finale è letto dagli screenshot (grafo, liste) e dal
Cestino del nodo, non con git.

**Un limite trovato da tutti e tre gli agenti dei dialoghi:** con un dialogo modale aperto non c'è modo di cambiare
repository dalla finestra (schede, `Ctrl+Tab`, menu e palette bloccati; *File → Open Repository…* sceglie la cartella
e la apre solo a dialogo chiuso; una cartella trascinata è rifiutata). Quindi il messaggio "Closed '…' unanswered" delle
fasi 1b/1c non si vede mai a schermo: quella strada è una difesa, coperta dagli e2e (anche da due e2e usa e getta del
revisore dei dialoghi, una catena di dialoghi tagliata da un cambio e un lavoro che finisce dopo un cambio: passano).
Le azioni dei percorsi 15–20 non sono mai finite nel repository sbagliato.

## Le suite (parte C)

| | Risultato | Tempo |
| :--- | :--- | :--- |
| Linux, `cargo test --workspace --locked --no-fail-fast` su `3d9f537e` | **2877 passati, 0 falliti, 35 ignorati** | 3 min 27 s (dopo la build) |
| Linux, `cargo fmt --all --check` | pulito | |
| Linux, `cargo clippy --workspace --all-targets --locked -- -D warnings` | pulito | 1 min 4 s |
| Windows, `win.sh test` (118 binari) | **2771 passati, 0 falliti, 36 ignorati** | 31 min 48 s |
| Windows, `win.sh clippy` | pulito | 9 s |

Nessun test fallito, nessun test rilanciato. La suite Linux è girata prima che partissero i test usa e getta e la
finestra vera.

## Contro-revisione

Un subagente indipendente ha riprodotto da zero, con test suoi (`~/.cache/ctrlgit-wt/rr-verify/src/…/flows_verify.rs`
e `rr_verify_trust` in `prompt_modal.rs` della sua copia), le nove affermazioni proposte come bloccanti o importanti.

| Affermazione | Esito | Gravità dopo la contro-revisione |
| :--- | :--- | :--- |
| Panic con una chiave non ASCII | regge | bloccante (B1) |
| Comando nascosto fra gli alias | regge, e anche senza `help.autocorrect` | bloccante (B2) |
| Versione in stage persa dall'Hard Reset | regge | importante (I1) |
| Squash dopo un conflitto con i commenti | regge (`typed` è vero in pratica sempre) | importante (I2) |
| Tag del remoto cancellato | regge | importante (I3) |
| *Create Tag/Branch Here*, *Export* su un ramo come un tag | regge | **scende a minore** (1) |
| *Checkout tag* che passa al ramo | regge | **scende a minore** (2) |
| *Pull From…* che prende il tag | regge | **scende a minore** (3) |
| Hard Reset da 1 a 12 processi | regge (11 se il Cestino non prende nulla) | **scende a minore** (6) |

## Cosa non è stato coperto

- Il messaggio "Closed '…' unanswered" a schermo (sopra: non raggiungibile dalla finestra).
- Git LFS: nessun `git-lfs` sul nodo Linux e nessuna rete; l'upload prima del push con `refs/heads/…` è letto, non
  provato.
- I tempi reali sotto antivirus: le cifre per Windows dei minori 6, 7, 13–15 sono stime (30 µs per sonda); l'errore 206
  del minore 13 non è stato visto su Windows.
- DirectX 12 contro Vulkan/OpenGL su Windows: solo letto (`apps/ctrlgit/src/main.rs`); l'app di prova sul nodo è
  partita con il backend di default in tutti i percorsi W.
- macOS: niente.
- Il merge tool esterno nel percorso 9, *Interactive Rebase…* dal menu di un commit nella finestra stretta, il bordo di
  un pannello trascinato nella finestra stretta.
- Il generatore di invarianti con molti casi.
- Il comportamento di `git worktree remove`/prune da terminale con file messi da parte (limite già nella roadmap).
