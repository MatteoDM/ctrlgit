# Revisione della release 0.30.0, 07/12/2026

Revisione mirata di ciò che entra nella release dopo la v0.29.1: il diff `v0.29.1..407d7284` su `main` (8 unioni e
commit di primo livello, 54 file, +8.977 / −724 righe). Chiesta dalla sessione regista, con i pieni poteri di Matteo
fino alla 0.30.0, prima di `/release`. Nessuna correzione al codice in questa sessione: le decide la regia.

## Riassunto

| Gravità | Quanti | Da v0.29.1 |
| :--- | ---: | :--- |
| **Bloccanti** | 0 | |
| **Importanti** | 3 | nessuna regressione: I1 è la promessa principale della release non mantenuta in un caso comune, I2 e I3 c'erano già |
| **Minori** | 36 | detto punto per punto; 6 sono regressioni piccole di questa release (5, 7, 15, 16, 18, 25; tre solo in parte) |

**La release può partire dopo I1** (S–M): è la protezione che il CHANGELOG mette in testa (*A pull … asks before it
deletes what the autostash does not save*) e nella finestra vera salta proprio nel gesto tipico, il clic su *Pull*
appena tornati da un terminale. Se la regia non vuole aspettare la correzione, la voce del CHANGELOG va ridotta e I1
va nei *Known issues*. Con I1 consiglio di correggere il titolo della stessa voce (I2, il testo: S) e i minori S che
toccano promesse nuove (1, 2, 5, 6, 12, 22). I2 nel codice (M) e I3 (S–M) possono aspettare la release dopo, con una
riga nei limiti noti per I2.

- **I1.** Il pull con autostash chiede solo in base alla lista delle modifiche già letta: con la finestra senza fuoco
  (lista riletta ogni 30 s), con il clic che ridà il fuoco, o entro ~2 s dal cambio, parte senza domanda e git
  cancella per sempre ciò che la domanda doveva nominare. Non è una regressione. **S–M.**
- **I2.** *Merge*, *Rebase onto* e i fast-forward con `merge.autoStash` / `rebase.autoStash` nella configurazione
  cancellano senza domanda nello stesso stato; il titolo del CHANGELOG ("A pull, rebase or drop … asks") promette di
  più. Già in roadmap. Non è una regressione. **M** (il titolo: S).
- **I3.** *Restart Conflict Resolution* dopo un *Apply file from stash* in conflitto rimette in conflitto (e nel
  Cestino) un file di un merge già committato, letto dal resolve-undo che git lascia. Non è una regressione. **S–M.**

Il resto di ciò che il `[Unreleased]` promette regge: lo dicono i 30 percorsi nella finestra vera (24 su Linux, 6 su
Windows con il Cestino vero del nodo), le cinque letture del diff e le due suite. Il cambio di `exec.rs` regge: niente
cicli a vuoto, annullamento entro 20 ms, da ~20 ms a ~2,4 ms per un comando breve in coda.

Suite su `407d7284`: Linux **2964 passati, 0 falliti, 37 ignorati**; Windows **2855 passati, 0 falliti, 38
ignorati**; clippy e `cargo fmt --check` puliti.

## Metodo

- **Parte A**, il diff come insieme: cinque revisori indipendenti in parallelo (guard, discard e Hard Reset;
  autostash, stash e dialoghi; conflitti, Cestino, coda e palette; `exec.rs`, prestazioni e Windows; I2, minore 10,
  palette dei file, CHANGELOG e documenti), ognuno con la sua copia di `407d7284` (`~/.cache/ctrlgit-wt/rr-0300-*/src`)
  e la sua cartella target, con prove su git 2.56 vero e test usa e getta. Il revisore del guard ha compilato anche
  v0.29.1 per i confronti di regressione.
- **Parte B**, 30 percorsi nella finestra vera: 24 su Linux (build debug di `407d7284` su Xvfb `:100`–`:102`, tre
  agenti in parallelo, `CTRLGIT_CONFIG_DIR`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME` e `GIT_CONFIG_GLOBAL` in cartelle di
  prova, repository usa e getta con remoti `file://`), 6 su Windows (`win.sh shot`, build debug di `407d7284`, il
  Cestino vero del nodo letto prima e dopo ogni job). Ogni percorso finisce con un controllo con git o del Cestino.
- **Parte C**, le suite su `407d7284`: Linux nella cartella target del worktree (girata alle 10:45, prima che i
  revisori compilassero), Windows con `win.sh test`; clippy e `cargo fmt --check` su tutti e due.
- **Contro-revisione**: un subagente indipendente ha riprodotto da zero, con test suoi
  (`~/.cache/ctrlgit-wt/rr-0300-verify/src/…/verify_rr0300.rs`, core ed e2e) e git a mano, le otto affermazioni
  proposte come importanti, senza le conclusioni dei revisori. Tre restano importanti, cinque scendono a minori
  (sezione *Contro-revisione*).
- In più, chiesta da Matteo: le voci rimandate (roadmap e decisioni della fase 4) giudicate sulla stessa scala, nella
  sezione *Rimandati: reggono per la 0.30?*.
- I test usa e getta sono nelle sandbox `~/.cache/ctrlgit-wt/rr-0300-*/src` (citati punto per punto); non sono nel
  repository.

## Bloccanti

Nessuno. Le tre perdite di dati senza avviso trovate (I1, I2 e il minore 3) c'erano già in v0.29.1 in forma uguale o
peggiore; nessuna nasce da questa release.

## Importanti

### I1. Il pull con autostash non chiede quando la lista a schermo è vecchia

- **Gravità:** importante: la promessa principale della release (*asks before it deletes what the autostash does not
  save*) non regge nel gesto più comune, e ciò che si perde è perso per sempre. **Non è una regressione**: in v0.29.1
  il pull cancellava sempre senza dire nulla. Già in roadmap come decisione della fase 4 "da rivedere", ma più largo di
  come è scritto lì (5 s): fino a 30 s.
- **Cosa succede.** Per l'autostash di git, ciò che può stare di mezzo si legge dalla lista delle modifiche già letta
  dalla finestra (`InTheWayRead::Nothing => return unasked(self)`): nessun processo in più quando la lista non ha file
  cancellati. La lista si rilegge ogni 5 s con il fuoco, ogni **30 s** senza (`UNFOCUSED_REFRESH_INTERVAL`), e quando
  il fuoco torna, su un thread: il clic che riporta l'utente dal terminale arriva mentre la lista è ancora quella
  vecchia. Il watcher guarda solo `.git`, non l'albero di lavoro, quindi la correzione scritta in roadmap (un `lstat`
  dei percorsi che il watcher ha visto cambiare) non funziona così com'è.
- **Passi.** *Pull with autostash* acceso, un commit da tirare sul remoto. Con la finestra senza fuoco:
  `rm x; mkdir x; echo log > x/build.log` (`*.log` ignorato) e un file tracciato modificato; clic su *Pull*.
- **Prova.** Finestra vera, percorso B-gui2-4: nessuna domanda, `git pull --no-rebase --autostash --prune`,
  `x/build.log` non c'è più e non è nel Cestino, *Pull completed* (`~/.cache/ctrlgit-wt/rr-0300-gui2/shots/p4c-*.png`);
  con il fuoco, un clic a 0,3 s e a 2 s non chiede, a 3 s e 6 s sì. e2e del revisore
  (`rr-0300-stash/…/flows_stash.rs`, `flows_stash_focus_regained_click`: `refreshing when the click landed: true`,
  `asked=false`, `x/build.log exists: false`) e della contro-revisione (`e2e_verify_a1_…`: `asked=false pulled=true
  x/build.log exists=false bin files=0`). `git pull --autostash` a mano nello stesso stato cancella il file (merge e
  rebase).
- **Dove:** `crates/ctrlgit-ui/src/app/git_autostash.rs:342`, `crates/ctrlgit-ui/src/app.rs:567`,
  `crates/ctrlgit-ui/src/app/messages.rs:116`.
- **Correzione:** quando la lista può essere vecchia (una rilettura in volo, il fuoco tornato da poco, la lista più
  vecchia di qualche secondo) leggere con git sul thread (`InTheWayRead::WithGit`, un `git diff`, che esiste già); il
  caso "a fuoco, lista fresca" resta senza processi. Aggiornare la frase "no extra git command" del CHANGELOG. Un e2e
  con il clic nel frame del fuoco ritrovato. Vale anche per la scorciatoia di *Stash Changes…* senza *Include
  untracked* (minore 9). **S–M.**

### I2. Merge, Rebase onto e fast-forward con l'autostash della configurazione cancellano senza domanda

- **Gravità:** importante: perdita di dati senza avviso, con una configurazione diffusa (`rebase.autoStash=true`) e
  lo stato "di mezzo" (raro). **Non è una regressione**; già in roadmap dalla contro-revisione della fase 4. Il titolo
  della voce del CHANGELOG ("A pull, rebase or drop with git's autostash asks…") si legge come se coprisse il rebase
  normale; il testo sotto dice "the interactive editor's rebase".
- **Cosa succede.** Con `merge.autoStash=true` (o `rebase.autoStash=true`), *Merge 'feature' into 'main'* dal menu del
  ramo, *Rebase current branch onto…*, i trascinamenti (*Merge*, *Rebase*, *Fast-forward*), il menu del grafo, e
  fuori dalla roadmap l'aggiornamento del ramo di una PR (`forge.rs:2511`, `merge --ff-only FETCH_HEAD`) e il
  checkout di un remoto seguito dal fast-forward (`branch.rs:197`) lanciano git senza passare dalla domanda. Git fa
  l'autostash e il suo reset cancella `x/build.log`, anche quando il rebase poi fallisce ("could not detach HEAD").
- **Passi.** Lo stato di I1, `git config merge.autoStash true`, *Merge 'feature' into 'main'*.
- **Prova.** Finestra vera, B-gui2-9: nessuna domanda, `git merge feature`, `x/build.log` cancellato e non nel
  Cestino. Core della contro-revisione (`verify_a2_…`): `ops::merge` (fast-forward e merge vero), `ops::fast_forward`,
  `ops::rebase` danno `Ok` e `x/build.log GONE`; senza la configurazione il file resta. A mano: `merge`,
  `merge --ff-only`, `rebase` cancellano; cherry-pick e revert non fanno autostash.
- **Dove:** `crates/ctrlgit-ui/src/app/actions.rs:318`, `:323`, `:338`, `:567`, `:712`, `:724`, `:2073`, `:2087`;
  `app/graph_tab.rs:1424`, `:1587`, `:1596`; `forge.rs:2511`; `crates/ctrlgit-core/src/ops/branch.rs:197`.
- **Correzione:** per la 0.30, il titolo del CHANGELOG ("A pull, the interactive editor's rebase, a drop, a squash or
  a fixup with git's autostash asks…") e una riga nei limiti noti (S). Dopo: queste azioni passano da
  `ask_git_autostash_then`, guardando prima la configurazione in processo come `pull_autostashes`, con un e2e per
  ciascuna. **M.**

### I3. *Restart Conflict Resolution* riporta in conflitto un file di un merge già committato

- **Gravità:** importante: lascia il repository in uno stato sbagliato (un conflitto già risolto e committato torna
  aperto, con le versioni del vecchio merge, e il file va nel Cestino). Raro. **Non è una regressione** (la scelta dei
  file da riavviare è la stessa; in v0.29.1 senza Cestino).
- **Cosa succede.** I record resolve-undo (REUC) di git sopravvivono al commit del merge e a `git apply --3way`; li
  azzerano checkout, merge, reset, stash e cherry-pick. *Apply file from stash* usa `git apply --3way`: se va in
  conflitto, *Restart Conflicts* prende `REUC ∪ unmerged` e rimette in conflitto anche il file del merge vecchio.
  Scegliere poi un lato su quel file annulla in silenzio la risoluzione committata.
- **Passi.** Merge con conflitto su `f.txt`, risolto e committato; uno stash che tocca `g.txt` in conflitto con
  `HEAD`; *Apply file from stash* su `g.txt` (conflitto); qualcosa in stage; *Restart Conflict Resolution*.
- **Prova.** `rr-0300-conflict/…/flows_conflict.rs`, `restart_all_after_an_apply_3way_revives_an_old_merge`:
  `RestartedConflicts { files: 2, binned: ["f.txt","g.txt"] }`, `unmerged after: ["f.txt","g.txt"]`; a mano
  `play/scripts/reuc3.sh`. Contro-revisione `verify_a5_…` con `stash_apply_file`: `files=2 binned=["f.txt","g.txt"]`.
- **Dove:** `crates/ctrlgit-core/src/ops/conflict.rs:113-133`.
- **Correzione:** prendere un percorso dal resolve-undo solo se la sua voce di stage 0 differisce da `HEAD` (una
  risoluzione non ancora committata), per esempio con un `git diff --cached --name-only` sui candidati. **S–M.**

## Minori

Ognuno con la prova citata; quelli segnati *letto* sono dimostrati sul codice e non riprodotti. "Reg." = regressione
da v0.29.1.

**Discard e repository di mezzo.**

1. ***Discard all changes* dice *Nothing was discarded* dopo aver buttato una versione in stage.** Cestino spento, una
   cartella `b/` dove il commit ha il file `b`, e `keep.txt` in `MM` con il disco riportato a `HEAD`: il `reset`
   toglie la versione in stage, ma il messaggio, in rosso come un rifiuto, dice *Nothing was discarded: 'b/' stayed:
   …*; la versione resta solo come blob irraggiungibile. La conferma diceva "Staged and unstaged edits will be
   reverted". `anything_else` conta solo le righe di `reset --no-quiet`. `working_tree_guard.rs:3722-3759`. Finestra
   vera B-gui3-3; `rr-0300-guard/…/flows_guard_staged.rs` (identico su v0.29.1); `verify_a3_…`. Proposto importante,
   **sceso a minore** dalla contro-revisione (la conferma avvisa; il caso `M ` non si riproduce). Correzione: la
   lettura `diff --cached --name-status HEAD` che `plan_changes_in` fa già, e una `Change` così nel generatore. **S.**
   Non reg.
2. **Il lato che cancella un sottomodulo in conflitto cancella un file *Assume Unchanged* modificato dentro.** Il
   controllo (`git status … --ignored` nel sottomodulo) non lo vede, `git rm` lo toglie, il Cestino resta vuoto. Il
   CHANGELOG promette che il lato rifiuta quando il sottomodulo ha lavoro. `working_tree_guard.rs:5405-5427`
   (`holds_work`). `flows_conflict.rs::the_side_that_deletes_a_submodule_with_an_assumed_change`, `verify_a4_…`.
   Correzione: contare anche `marked_with_changes_on_disk(inside)`, come *Delete Submodule*. Proposto importante,
   **sceso a minore** (raro, e v0.29.1 cancellava tutto). **S.** Non reg.
3. **Il checkout verso un ramo dove un gitlink di `HEAD` è un file cancella il repository.** `ops::checkout` dice
   *Checked out 'old'* e la cartella `a/` sparisce con `.git` e il lavoro dentro (un sottomodulo vero tiene
   `.git/modules/a`, ma perde il lavoro non committato). È ciò che fa `git checkout` a mano; il checkout non passa dal
   guard. `ops/branch.rs:76`. `flows_guard.rs::gitlink_in_head_file_in_older_commit`, `verify_a7_…`, `play/g3.sh`.
   Proposto importante, **sceso a minore** (git fa lo stesso, fuori dall'area della release): voce di roadmap, con un
   rifiuto come quello dell'Hard Reset. **M.** Non reg.
4. **Lo stash di un percorso dove sta un repository dice "in use by another program".** `git stash push -- c/a` con
   un repository al percorso del file: *The stash was saved, but git could not clean ''c/a' mode 100644' (in use by
   another program)…*: nome quotato due volte e causa falsa. Niente perso. `ops/stash.rs:51`. `flows_guard.rs`, righe
   "Stash paths c/a". **S.** Non reg.
5. **La frase "no list of changes shows it" anche quando la lista lo mostra.** Compare per `b/` con `b/notes.txt` in
   lista e per un file *Assume Unchanged* che è in *Staged* e in *Locally Ignored Files* (B-gui3-3, B-gui3-6,
   `s3-dac.png`, `s6-dac.png`). **S.** Reg. del testo nuovo della fase 5.

**Autostash e stash che chiedono.**

6. **Un pull già aggiornato chiede e mette nel Cestino per niente.** Con lo stato di mezzo e nulla da tirare,
   *Stash Anyway* sposta `x/` nel Cestino, poi git dice *Already up to date.* e l'app scrive *Pull completed; 'x/' is
   in the Trash*. `git pull --autostash` a mano, nello stesso stato, non cancella niente. Niente perso (è nel
   Cestino). B-gui2-3 (`p3-messages.png`, `s/p3git.sh`). In roadmap (decisioni della fase 4). **S.** Funzione nuova.
7. **Due clic su *Stash* fanno due domande uguali.** `GitAutostashRun::id` rende diversa ogni richiesta e
   `offer_modal` non riconosce più il doppione (M11): dopo *Cancel* la stessa domanda riappare e *Stash Anyway* stasha.
   `git_autostash.rs:86`, `open_dialog.rs:51`. e2e `flows_stash_double_click`. **S.** Reg. (prima il secondo clic era
   rifiutato).
8. **La domanda *Stash Would Delete Files* nomina sempre *Assume Unchanged*** ("…and the changes of a file marked
   Assume Unchanged" e "(or turn Assume Unchanged off)") anche senza file marcati. W4. **S.** Funzione nuova.
9. **La scorciatoia di *Stash Changes…* senza *Include untracked* sulla lista vecchia**: con solo non tracciati in
   lista parte senza lettura; un file *Assume Unchanged* cambiato nel frattempo si perde. Stessa radice di I1.
   *Letto.* **S.** Funzione nuova.
10. **Su Windows il nome nella domanda ha le maiuscole di git, non del disco**: `Notes/run.log` e *'Notes/' is in the
    Recycle Bin*, nel Cestino c'è `notes`. Il file è al sicuro. W6. **S.** Funzione nuova.
11. **La domanda dello stash lancia un `git ls-files` per ogni cosa di mezzo**, senza lotti (i discard della fase 5
    usano `command_line_batches`): 2+N processi. `working_tree_guard.rs:4083`. `flows_exec_processes_of_the_stash_question`.
    **S.** Non reg.
12. **Il benchmark del "15% / 9%" misura un'altra funzione**: `bench_stash_read.rs:121` misura
    `working_tree_preview(CheckoutWithAutostash)`, non `stash_preview`, che l'interfaccia chiama (stessi due
    processi). Su Linux, 5.000 file, la lettura vale ~50% dello stash. Il CHANGELOG parla di Windows; la cifra però
    non viene dalla funzione usata. **S.** Non reg.
13. **"Interactive rebase completed.; 'x/' is in the Trash"**: punteggiatura doppia dopo *Stash Anyway* del rebase
    dell'editor. B-gui2-7 (`p7-messages-crop.png`). **S.** Funzione nuova.

**Conflitti, coda e Cestino.**

14. ***Cancel* non ferma un lato o un *Restart* in coda.** I due job chiamano `past_cancelling()` per prima cosa:
    annullati prima di partire, partono lo stesso (file riscritto e nel Cestino), mentre la barra dice *Cancelled*.
    `app/conflicts.rs:601`, `:672`. e2e `flows_conflict_cancel_while_a_side_waits`, `e2e_verify_a6_…`. Correzione:
    fallire con `GIT_CANCELLED` se il flag è già alzato, poi `past_cancelling()`. Proposto importante, **sceso a
    minore** (niente perso: il file è nel Cestino). **S.** Funzione nuova.
15. ***Restart* di un file chiude le scelte non salvate di un altro file aperto nel frattempo**:
    `after_conflicts_restarted` chiude l'editor senza guardare cosa mostra (`after_conflict_kept` lo guarda).
    `app/conflicts.rs:629-645`. e2e `flows_conflict_restart_one_file_keeps_another_files_picks`. **S.** Reg. in parte
    (la finestra di tempo nasce con la coda).
16. **Un lato che arriva riporta l'utente sulla scheda Graph** (`open_conflict_file` imposta `active_tab`). Anche dopo
    un restart. `app/conflicts.rs:1091`, da `:717-749`. e2e `flows_conflict_a_side_landing_keeps_the_tab_shown`.
    **S.** Reg.
17. ***Restart* offerto con sole spunte non salvate, e i file mai toccati nel Cestino.** In un modify/delete basta
    spuntare un lato per accendere *Restart Conflicts*; la domanda è quella completa, la barra dice *Restarted
    conflict resolution for 1 file(s)* e niente cambia (B-gui1, `p3b-ticked.png`). E restart di tutto manda nel
    Cestino anche un file con i marcatori scritti da git (`restart_all_bins_a_file_git_left_untouched`): N file nel
    Cestino di Windows sono secondi. `working_tree_guard.rs:5533-5562`, `:5743-5747`. Già in roadmap ("*Restart*
    offerto prima di aver risolto qualcosa"). **M.** Funzione nuova.
18. **Errore rosso nella Git Console a ogni restart di un modify/delete**: `git checkout --conflict=merge` fallisce
    (*path 'a.txt' does not have all necessary versions*) prima del ripiego su `checkout-index`, che va. ⚠1 nella
    console. B-gui1-3 (`p3-errors-crop.png`). **S.** Reg. (la correzione è nuova).
19. **Il piè della palette tiene la ragione superata** "*A conflict is being resolved or restarted: wait until it is
    written*" dopo la fine del lavoro, a palette aperta. B-gui1-6 (`p6b-p4-after.png`). **S.** Funzione nuova.
20. **Il lato che cancella un sottomodulo non dice che lo cancella**: il pulsante è *Use incoming version (Commit
    0f78439 on feature)*. B-gui1-7 (`p7-start.png`). **S.** Non reg.
21. **`merge_save_queued` non porta la radice**: un *Save* confermato mentre un lato gira può scattare, dopo un
    cambio di repository, su un file con lo stesso percorso nell'altro. `app/graph_tab.rs:471-475`,
    `app/dialog_runs.rs:173`. *Letto*; poco realistico. **S.** Non reg.
22. **Sulla barra di stato il messaggio è tagliato prima della parte sul Cestino**: a 1920 px si legge *Used incoming
    version for 'logo.p…*; *'logo.png' as it was is in the Recycle Bin* solo in *Git Console → Messages*. Il CHANGELOG
    promette che la barra lo dica. `app/status_bar.rs` (`(rem_w * 0.45).clamp(80.0, 260.0)`). W1
    (`rr-0300-win/play/w1b-bars.png`). Correzione: il tooltip col testo intero, o la parte sul Cestino prima. **S.**
    Non reg. (il limite c'era), ma tocca una promessa nuova.
23. **Il testo dell'errore quando il Cestino di Windows rifiuta è grezzo**: *Error:*, "the Recycle Bin refused the
    files (the Recycle Bin refused them (…))" e il Debug di Rust `Os { code: -2144927705, … }` con le barre doppie.
    Il comportamento è giusto (niente scritto, git non parte). `trash.rs` (`describe`), non cambiato; strade nuove ci
    arrivano. W2, W5. **S.** Non reg.

**Comandi, `exec.rs`, palette.**

24. **Il commento di `PollPause` cita i lati di un conflitto**, che non passano più di lì (`past_cancelling()` toglie
    il flag e `git_exec_raw` prende `child.wait()`): il guadagno vero è per stage, commit, pull, push, fetch.
    `exec.rs:1295-1300`. *Letto.* **S.**
25. **La palette dice *No matching results* se la lista dei file arriva mentre c'è di nuovo il `>`**: all'arrivo della
    lista `filter_dirty` è consumato dal ramo dei comandi, e togliendo di nuovo il `>` si riusano i candidati calcolati
    sulla lista vuota (o vecchia: indici sbagliati, senza panic). Su Windows con 100.000 file la finestra di tempo è di
    secondi. `modals/command_palette.rs:1673-1677`, `:1700-1712`. e2e `rr-0300-docs/…/flows_docs.rs`. Correzione:
    `file_candidates = None` all'arrivo della lista. **S.** Reg. in parte (raggiungibile ora da Ctrl+Shift+P).
26. **Il prefisso della palette è `> ` con lo spazio**: un Backspace lascia `>` e la ricerca resta sui comandi
    (`>zebra` → *No matching results*); ne servono due per arrivare ai file. B-gui3-7. **S.** Non reg.

**I2 e i messaggi del rebase.**

27. **Con `commit.cleanup` = `scissors`, `whitespace` o `verbatim` lo squash tiene i commenti di git.** Con
    `scissors` CtrlGit dà byte per byte il messaggio di `GIT_EDITOR=true git rebase --continue` (*# This is a
    combination of 2 commits.* come soggetto); con `whitespace`/`verbatim` CtrlGit è più pulito di git ma tiene i
    commenti. Succede anche senza conflitto (`run_interactive_rebase`). Il caso di default è pulito. La voce di
    roadmap copre `verbatim` e `whitespace`, non `scissors`. `interactive_rebase.rs:1172`, `ops/operation.rs:658-661`.
    `rr-0300-docs/play/run_i2.sh cleanup`, `t8.sh`; B-gui3-5c; `verify_a8_…`. Proposto importante, **sceso a minore**
    (configurazione rara; la frase del CHANGELOG è falsa solo per `whitespace`/`verbatim`). **S–M.** Non reg.
28. **Un `#123` scritto nel pannello resta nel commit fermo ma sparisce dallo squash che lo combina**: il CHANGELOG
    dice "kept in the stopped commit", ed è vero per il commit intermedio; lo squash di git (`strip`) toglie la riga
    dal commit che resta sul ramo. È ciò che fa git con l'editor. B-gui3-5b (`s5b-msg.png`). Correzione: una frase nel
    CHANGELOG e nella guida. **S.** Funzione nuova.
29. **Un hook `prepare-commit-msg` che aggiunge righe `#`** le lascia nel passo fermo che CtrlGit committa
    (`--cleanup=whitespace`, senza `-e`), git le toglie. Solo quando il messaggio scritto ha righe `#`; coerente con
    gli altri commit di CtrlGit (audit 16). `run_i2.sh hooks`. **S.** Funzione nuova.

**Documenti.**

30. **La skill `git-semantics` e l'audit 16 descrivono il continue vecchio** (`-c commit.cleanup=scissors`,
    `.claude/skills/git-semantics/SKILL.md:384`, `GIT_SEMANTICS_AUDIT.md:57`); l'audit non ha una voce per I2; il
    commento di `without_conflicts_comment` dice "before 0.29.2" (`operation.rs:89-90`), la release è la 0.30.0. **S.**
31. **Il CHANGELOG del minore 10 promette una correzione che l'interfaccia non raggiunge**: "the discard of its folder
    no longer ends with *Unable to mark file*" è in `ops::discard_files`, che l'interfaccia non chiama (usa
    `discard_unstaged_files[_asked]`); il discard di cartella reale lascia il file in stage e lo dice. Stesso schema
    del minore 9 di ieri. `rr-0300-docs/play/m10.sh`. Correzione: togliere la frase o scriverla come cambio interno.
    **S.**
32. **Il CHANGELOG scrive ` T a` per un repository al percorso di un file**; con git 2.56 due agenti hanno visto
    ` M a` (un clone nella radice, B-gui2-6) e la lista dell'app conta due righe per un solo cambiamento ("Unstaged
    Files (2)", la forma nota in roadmap). Da precisare la frase. **S.**
33. **Un commento superato**: il restart "runs at the click, on the window's thread", ora gira in coda.
    `app/prompt_modal.rs:1573-1576`. **S.**

**Interfaccia, fuori dall'area della release** (visti nei percorsi).

34. **Un clic su una scheda con la palette aperta agisce solo dopo**: alla chiusura della palette con Esc l'app passa
    all'altro repository. B-gui1 (`palette-tabclick-*.png`). **S.** Non reg.
35. ***Cancel* della domanda del rebase dell'editor chiude l'editor e perde il piano** (lo *Squash* impostato).
    B-gui2-7 (`p7-cancel.png`). Già in roadmap (decisioni della fase 4). **S–M.** Funzione nuova.
36. **Il pull dopo *Stash Anyway* gira come lavoro in coda e salta `lfs_auto_prune()`** (`messages.rs:1061`). *Letto.*
    Parte della decisione 6 della fase 4. **S.** Funzione nuova.

**Fuori dalla numerazione** (già noti o solo dettagli):

- I menu contestuali dei rami larghi quasi quanto la finestra (B-gui2-9, B-gui3-5): già nella revisione del 06/12.
- Il minore 25 del 06/12 (cursore prima di `> `) non si è riprodotto nella finestra vera (B-gui3-7); il codice di
  `open()` non è cambiato.
- La palette dei file elenca l'indice (`ls-files --stage`): un file nuovo non tracciato non c'è, come con Ctrl+P.
- Un nipote di git che tiene aperti i pipe (`!(sleep 2 &)`) fa aspettare l'uscita dei lettori e un *Cancel* lì non
  si vede: uguale in v0.29.1.

## Rimandati: reggono per la 0.30?

Le voci della roadmap aggiunte o cambiate in `v0.29.1..main` e le scelte "da rivedere con Matteo" della fase 4 (piano
dei residui, *Decisioni prese per la fase 4*). Per ognuna: un utente normale la incontra tutti i giorni? perde o
sposta dati senza motivo? Gravità sulla stessa scala dei punti sopra.

| Voce | Tutti i giorni? | Dati | Gravità | Per la 0.30 |
| :--- | :--- | :--- | :--- | :--- |
| Fase 4, decisione 1 / roadmap: la lettura del pull viene dalla lista a schermo | sì, il clic su *Pull* tornando dal terminale; lo stato di mezzo è raro | **persi** senza avviso | importante (**I1**) | **sì**, o *Known issues* e CHANGELOG ridotto |
| Roadmap: *Rebase onto*, merge e fast-forward seguono `rebase.autoStash` / `merge.autoStash` senza domanda | il merge e il rebase sì; con la configurazione e lo stato di mezzo raro | **persi** senza avviso (provato in finestra e a mano) | importante (**I2**) | il titolo del CHANGELOG sì; il codice dopo, con una riga nei limiti noti |
| Roadmap: un pull già aggiornato chiede e mette nel Cestino per niente | no (stato di mezzo e niente da tirare) | spostati nel Cestino senza motivo, il messaggio non dice "già aggiornato" | minore (6) | no |
| Roadmap: i controlli del lavoro (ramo non più attivo, operazione in corso, conflitti) arrivano dopo il Cestino | no | spostati nel Cestino, poi il pull rifiuta (*letto*) | minore | no |
| Roadmap / decisione 4: il checkout con autostash rifiuta invece di chiedere | no | niente | minore | no |
| Roadmap / decisione 5: *Cancel* del rebase dell'editor perde il piano | sì per chi usa l'editor, ma solo con lo stato di mezzo | niente (il piano si rifà) | minore (35) | no |
| Roadmap: un cambio di scheda mentre la lettura gira lascia cadere l'azione senza dirlo | no | niente (l'azione non parte) | minore | no |
| Roadmap: falsi positivi (cancellazione in stage, file in stage nella cartella, non tracciati con `-u`) | no | spostati nel Cestino (recuperabili) | minore | no |
| Roadmap: un file *Assume Unchanged* diventato cartella nominato come `a` | no | niente | minore | no |
| Decisione 2: lo stash senza *Include untracked* chiede anche lui | — | protegge | regge | — |
| Decisione 3: stash di percorsi e `--staged` senza domanda | — | provato: si fermano con un errore, niente perso (revisori 1 e 2); il messaggio è sbagliato (minore 4) | regge | — |
| Decisione 6: il pull dopo *Stash Anyway* come lavoro in coda | no | niente; salta `lfs_auto_prune` (minore 36) | minore | no |
| Decisioni 7–10: *Assume Unchanged* intero nel Cestino, Cestino spento come git, cartella intera nel Cestino, `T` letto con `git diff` | — | recuperabili dal Cestino, o come git | reggono | — |
| Roadmap: con `commit.cleanup=verbatim`/`whitespace` lo squash tiene i commenti di git | no (configurazione rara) | messaggi sporchi nella storia | minore (27, aggiungere `scissors`) | no |
| Roadmap: un `edit` senza nulla in stage perde il messaggio cambiato nel pannello | no | il messaggio, come `git rebase --continue` | minore | no |
| Roadmap: *Save and mark resolved* e *Mark resolved* sul thread della finestra | sì per chi risolve conflitti su Windows | niente; la finestra si ferma 100 ms–1 s per clic | minore | no |
| Roadmap: *Restart* offerto prima di aver risolto qualcosa | sì in un merge con file uniti in stage | file mai toccati nel Cestino (rumore) | minore (17) | no |
| Roadmap: il divieto vede solo gli array letterali; `apply` e `stash apply` fuori dal guard | — | interno | minore | no |
| Roadmap: generatore ("and N more", sottomodulo dal `.git` rotto, nessun invariante per un file detto perso che resta) | no | niente (messaggi) | minore | no |
| Roadmap: residui della ristrutturazione (conferme di restore e *Undo Stash Apply*, `gitdir:` con `trim`, `~utente`, `worktree remove --force`) | no | niente (*Force* lo dice) | minore | no |
| Roadmap: la lista mostra un repository al percorso di un file come ` D` e `?? f/` | no | niente; conta due righe | minore (32) | no |
| Roadmap: un repository al percorso di un file, ciò che resta (sparse, detto due volte, `d/` clone in stage come gitlink in cui il discard scrive) | no | il discard scrive dentro il clone, ma la conferma lo nomina perso | minore | no |
| Roadmap: *Deinitialize Submodule…* con `.gitmodules` modificato dice una ragione falsa | no | niente | minore | no |
| Roadmap: Windows, il piano dei residui nella finestra vera | — | — | fatto oggi in parte: W1–W6 (lati, *Restart*, *Stash Anyway* nel Cestino vero, file in uso, maiuscole) reggono; restano l'Hard Reset con una cartella nel Cestino, la frase del file ignorato (classe 9) e il repository al percorso di un file su Windows | no |

**Per la 0.30**: I1 (correzione, o *Known issues* più CHANGELOG ridotto) e il titolo del CHANGELOG di I2. Tutto il
resto regge per la 0.30 così com'è.

## Percorsi nella finestra vera (parte B)

Esiti: **ok** = l'app fa ciò che dice e git (o il Cestino) lo conferma; **problema** = vedi il punto citato. Gli
screenshot sono in `~/.cache/ctrlgit-wt/rr-0300-gui{1,2,3}/shots/` e `target/win-shots/<id>/shots/` del worktree.

| # | Percorso | Dove | Esito |
| :--- | :--- | :--- | :--- |
| 1 | Merge con un binario in conflitto, *Use incoming version* | Linux | ok: *Used incoming version for 'logo.png'; 'logo.png' as it was is in the Trash*, resta dopo il refresh; `ls-files -u` vuoto; nel Cestino la versione com'era |
| 2 | *Use current version* quando il file è già il lato current | Linux | ok: niente nel Cestino |
| 3 | Modify/delete: il lato che cancella, poi *Restart Conflicts* | Linux | ok: `git rm -f`, il file com'era nel Cestino; dopo il restart `UD a.txt`, il file com'era dopo il merge; minori 17 e 18 |
| 4 | Conflitto risolto a metà, *Git: Restart Conflict Resolution…* dalla palette, Cestino acceso e spento | Linux | ok: la domanda nomina il Cestino o dice che il lavoro è perso; marcatori tornati |
| 5 | Comandi della palette per il conflitto aperto (testo, poi binario) | Linux | ok: spenti con la ragione per un testo; *Use Current* e *Incoming* accesi per un binario, *Keep Base* spento |
| 6 | Due binari con un filtro `clean` lento: secondo clic, *Mark all resolved* e cambio di scheda durante il lavoro | Linux | ok: pulsanti spenti, "wait until…", il conflitto successivo solo nel repository del clic; minore 19 |
| 7 | Sottomodulo in conflitto con un non tracciato dentro, poi pulito | Linux | ok: rifiuto con il motivo, `lib` intatto; pulito va, `.git/modules/lib` tenuto; minore 20 |
| 8 | Modify/delete, *Git: Keep Base Version of the Open Conflict* | Linux | ok |
| 9 | Pull con autostash e lo stato di mezzo: *Cancel*, poi *Stash Anyway* | Linux | ok: *Pull completed; 'x/' is in the Trash*, la modifica tracciata riapplicata |
| 10 | Autostash spento, `pull.rebase` + `rebase.autoStash` | Linux | ok: chiede lo stesso |
| 11 | Pull già aggiornato con lo stato di mezzo | Linux | problema: minore 6 |
| 12 | Lista vecchia: finestra senza fuoco o clic entro 2 s | Linux | problema: **I1** |
| 13 | *Stash* della barra con *Assume Unchanged* e un ignorato `d` dove il commit ha `d/`, poi *Pop* | Linux | ok: nomina `d` e `g.txt`, nel Cestino; il pop riporta il resto come detto |
| 14 | *Quick stash all changes* con un clone al percorso di un file | Linux | ok: *Stash Can't Run*, pulsante spento, niente toccato |
| 15 | Rebase dell'editor con uno *Squash* e lo stato di mezzo | Linux | ok: domanda, *Stash Anyway*, `base\n\nsecond`; minori 13 e 35 |
| 16 | Domanda aperta, cambio di repository | Linux | ok: la domanda è modale, nessun comando parte |
| 17 | `merge.autoStash`, *Merge 'feature' into 'main'* con lo stato di mezzo | Linux | problema: **I2** |
| 18 | Repository al percorso di `c/a`: discard della riga, *Discard All Unstaged*, *Discard all changes*, Hard Reset | Linux | ok: nominato una volta, tenuto; Hard Reset rifiuta col pulsante spento |
| 19 | Lo stesso clone in stage, Cestino spento | Linux | ok: "is a Git repository and stays", non "as a submodule"; la riga in stage non ha un *Discard* (provato con *Discard all*) |
| 20 | *Discard all changes* con `b/` di mezzo a Cestino spento e `keep.txt` in `MM` | Linux | problema: minore 1 |
| 21 | Un ignorato `build` dove il commit ha la cartella `build/` | Linux | ok: la frase esatta della fase 5, `build/` tornata, il file nel Cestino |
| 22 | I2: rebase su un ramo con conflitto e *Squash*; con `#123`; con `commit.cleanup=scissors` | Linux | ok il caso di default (messaggio pulito); minori 28 e 27 |
| 23 | Minore 10: *Discard all* con *Assume Unchanged* in stage e un nuovo in stage marcato | Linux | ok: la frase nuova, modifica in stage andata, nuovo nel Cestino; minore 5 |
| 24 | Palette dei file dopo aver tolto `>`, file nuovo, cursore dopo un comando a due passi | Linux | ok (il minore 25 del 06/12 non si riproduce); minore 26 |
| W1 | Binario in conflitto, *Git: Use Incoming Version of the Open Conflict* dalla palette | Windows | ok: `logo.png` com'era nel Cestino del nodo; minore 22 |
| W2 | Lo stesso con `--hold logo.png` | Windows | ok: *Nothing was changed: the Recycle Bin refused the files…*, git non parte, conflitto aperto; minore 23 |
| W3 | *Restart Conflict Resolution…* dopo una risoluzione a mano in stage | Windows | ok: la domanda nomina il Recycle Bin, `notes.txt` risolto nel Cestino, marcatori tornati |
| W4 | *Stash* della barra con un ignorato `d` dove il commit ha `d/` | Windows | ok: *Stash completed; 'd' is in the Recycle Bin*; minore 8 |
| W5 | Come W4 con `x/build.log` tenuto aperto | Windows | ok: rifiuto intero, niente nel Cestino, nessuno `stash push`; minore 23 |
| W6 | Il commit ha `Notes`, su disco la cartella `notes/` con un ignorato (anche `core.ignorecase=true`) | Windows | ok: stash fatto, la cartella nel Cestino; minore 10 |

Su Windows il job cancella la sua cartella alla fine: lo stato finale è letto dagli screenshot, dal trace `[git]` e
dal Cestino del nodo, non con git. Nessun panic e nessun `ctrlgit_crash.log` in nessun percorso.

## Le suite (parte C)

| | Risultato | Tempo |
| :--- | :--- | :--- |
| Linux, `cargo test --workspace --locked --no-fail-fast` su `407d7284` | **2964 passati, 0 falliti, 37 ignorati** (120 binari) | 3 min 30 s (dopo la build) |
| Linux, `cargo fmt --all --check` | pulito | |
| Linux, `cargo clippy --workspace --all-targets --locked -- -D warnings` | pulito | 35 s |
| Windows, `win.sh test` (121 binari) | **2855 passati, 0 falliti, 38 ignorati** | 37 min 1 s |
| Windows, `win.sh clippy` | pulito | 3 s |

Nessun test fallito, nessun test rilanciato. La suite Linux è girata prima che i revisori compilassero e prima della
finestra vera; quella Windows sul nodo Windows, che il carico del nodo Linux non tocca.

## Contro-revisione

Un subagente indipendente ha riprodotto da zero, con test suoi (`~/.cache/ctrlgit-wt/rr-0300-verify/src/…/verify_rr0300.rs`,
core ed e2e) e git a mano (`play/scripts/a*.sh`), le otto affermazioni proposte come importanti.

| Affermazione | Esito | Gravità dopo la contro-revisione |
| :--- | :--- | :--- |
| Pull che non chiede con la lista vecchia | regge (e2e e git a mano) | importante (I1) |
| Merge, rebase e fast-forward con l'autostash della configurazione | regge (core su `ops::merge`, `fast_forward`, `rebase`; git a mano) | importante (I2) |
| *Restart* che riapre un merge committato | regge (con il vero *Apply file from stash*) | importante (I3), raro |
| *Nothing was discarded* dopo una versione in stage buttata | regge in parte (sì con `MM`, no con `M `) | **scende a minore** (1) |
| Lato che cancella un sottomodulo con *Assume Unchanged* dentro | regge | **scende a minore** (2): raro, v0.29.1 perdeva di più |
| *Cancel* che non ferma un lato in coda | regge | **scende a minore** (14): niente perso |
| Checkout che cancella un repository dove `HEAD` ha un gitlink | regge, ed è ciò che fa git | **scende a minore** (3) |
| Squash con `commit.cleanup` non di default | regge in parte (`scissors` uguale a git; `whitespace`/`verbatim` diversi ma con commenti) | **scende a minore** (27) |

## Cosa non è stato coperto

- macOS: niente.
- I test di `exec.rs` su Windows (risoluzione dei timer, CPU, albero di processi): pronti nella sandbox
  `rr-0300-exec` (`exec_flows_exec.rs`), non lanciati sul nodo; su Linux reggono.
- Su Windows: l'Hard Reset con una cartella messa nel Cestino, la frase del file ignorato della classe 9, il
  repository al percorso di un file, un percorso oltre 260 caratteri nel Cestino, i tempi sotto antivirus delle
  letture nuove (oltre alla misura della fase 4).
- La risoluzione con un merge tool esterno; *Interactive Rebase* per trascinamento (fatto dal menu); *File → Open
  Repository…* durante un lato in coda (usate le schede).
- *Discard Submodule Changes*, *Undo Stash Apply* e *Put Back* con un repository al percorso di un file.
- Due squash davvero in coda dietro un dialogo (letto: l'`id` li distingue).

## Correzioni del 07/12/2026

Un commit sul ramo `worktree-agent-ae2faf9c411566e77` (base `2b88ed77`). Ogni correzione ha un test che fallisce senza
di lei (provato togliendo la correzione: i test di I1 e del minore 9 vanno in timeout senza domanda, quelli dei
minori 1, 2, 7, 15, 16, 18, 22 e 25 falliscono) e passa con lei.

**Corretti.**

- **I1 e minore 9.** Il pull con autostash e la scorciatoia di *Stash Changes…* leggono con git sul thread quando la
  lista a schermo può essere vecchia: finestra senza fuoco, rilettura in volo, fuoco tornato dopo l'ultima lettura,
  lista più vecchia di 3 s (`shown_list_may_be_old`, `FRESH_LIST` in `app/git_autostash.rs`; l'ora della lettura
  accettata è `working_read_at`). A fuoco con la lista fresca resta senza processi. Per lo stash sulla lista vecchia
  un `git status` dice prima se lo stash salverebbe qualcosa (`ops::stash_saves_something`). Processi git prima del
  `git pull` (e2e `e2e_a_pull_reads_with_git_only_when_the_list_may_be_old`): lista fresca **0**, lista vecchia **1**
  (`git diff --raw … --diff-filter=DTU HEAD -- .`); lo stash sulla lista vecchia ne aggiunge uno (`git status`). e2e
  con il clic nel frame del fuoco ritrovato (`e2e_a_pull_clicked_as_the_window_comes_back_…`) e a finestra senza
  fuoco (`…_in_a_window_without_the_focus_…`). Il costo del `git diff` è misurato solo per eccesso (con l'`ls-files`
  dello stash: 146 ms su 5 000 file, 233 ms su 50 000 sotto Windows). Finestra vera Linux (Xvfb, B-gui2-4): senza
  fuoco, clic 3 s dopo lo stato di mezzo → domanda, 1 `git diff`; clic che ridà il fuoco → domanda (la lista
  riletta in processo nel frattempo, 0 processi); a fuoco con la lista di 2–7 s → domanda, 1 `git diff`; *Stash
  Anyway* → *Pull completed; 'x/' is in the Trash*, `x/build.log` nel Cestino, `f.txt` riapplicato. Windows (`win.sh
  shot`): lo stato di mezzo fatto dal terminale dell'app, *Pull* 3,5 s dopo → domanda; Notepad in primo piano, lo
  stato di mezzo, poi il clic su *Pull* che riporta la finestra → domanda (*It goes to the Recycle Bin first…*).
  Resta il caso a fuoco con la lista di meno di 3 s cambiata da un processo in background: in roadmap.
- **I2 (testo).** Titolo della voce del CHANGELOG ("A pull, the interactive editor's rebase, a drop, a squash or a
  fixup with git's autostash asks…") e una sezione `### Known issues` sotto `## [Unreleased]`; il codice in roadmap.
- **Minore 1.** `plan_changes_in` legge `diff --cached --name-status HEAD` (non più solo gli aggiunti): una versione
  in stage buttata dal reset conta come scartata (`a_discard_of_everything_that_takes_back_only_a_staged_change_…`).
- **Minore 2.** Il lato che cancella un sottomodulo conta anche `marked_with_changes_on_disk` dentro, come *Delete
  Submodule* (passo *Assume Unchanged* in `the_side_that_deletes_a_submodule_keeps_its_work`).
- **Minore 5.** Le frasi dicono "the list of changes may not show all it holds" (una cartella) o "may not show it"
  (un file), e per *Assume Unchanged* "no list of changes shows its changes on disk".
- **Minore 7.** Lo stash rapido e il pull della barra hanno un `id` uguale per richieste uguali (`same_as_alike`):
  due clic, una domanda (`e2e_a_stash_clicked_twice_asks_once`).
- **Minore 12.** `bench_stash_read` misura `stash_preview`. Le cifre del CHANGELOG reggono: Windows 5 001 file
  lettura 145,7 ms, +14% su `stash_push` e +15% su `git stash push -u`; 50 001 file 233,4 ms, +9% e +9%. Linux: 10,7 ms
  (+17% / +18%) e 49,5 ms (+17% / +17%).
- **Minore 15.** *Restart* di alcuni file lascia stare l'editor aperto su un altro file
  (`e2e_a_restart_of_one_file_keeps_the_picks_of_another_file_opened_meanwhile`).
- **Minore 16.** Il lato che arriva e il conflitto successivo non cambiano la scheda mostrata
  (`e2e_a_side_that_lands_keeps_the_tab_the_user_went_to`); finestra vera: scheda *Reflog* tenuta.
- **Minore 18.** Il restart non tenta `checkout --conflict=merge` sui file senza i due lati: nessun comando fallito
  (`restarting_a_deletion_puts_the_side_with_the_file_back`).
- **Minore 22.** Un messaggio che nomina il Cestino ha fino al 60% della barra (720 px): intero a 1440 e 1920 px
  (`e2e_the_status_bar_shows_whole_what_the_bin_took`) e nella finestra vera a 1600 px; a 1280 px durante un merge
  resta tagliato (il tooltip lo ha intero): in roadmap.
- **Minore 25.** All'arrivo della lista dei file la palette butta i candidati vecchi
  (`the_file_list_arriving_during_a_command_search_is_searched_whole`).

**Non corretti.** Il minore 6 è più di una S (chiedere solo dopo il fetch divide il pull in due): resta nella voce di
roadmap dell'autostash. Il codice di I2, I3 e i minori 3, 4, 8, 10, 11, 13, 14, 17, 19–21, 23, 24, 26–36 sono in
`docs/ROADMAP.md`, ciascuno con il suo "Fatto quando" e il rimando a questo documento; con loro ciò che la
contro-revisione della correzione ha lasciato (il caso dei 3 s di I1, il cambio di scheda che lascia cadere più pull,
i resti dei minori 22 e 18).

**Verifica.** Linux: `cargo fmt --all --check` pulito, `cargo clippy --workspace --all-targets --locked -- -D
warnings` pulito, `cargo test --workspace --locked --no-fail-fast` **2974 passati, 0 falliti, 37 ignorati** (120
binari). Windows (`win.sh`): suite **2865 passati, 0 falliti, 38 ignorati** (121 binari, 41 min), clippy pulito.
Clippy incrociato macOS (`aarch64-apple-darwin`) e Windows (`x86_64-pc-windows-msvc`) pulito. Contro-revisione
indipendente: nessun bloccante; i punti confermati (la sezione qui citata dalla roadmap, ciò che resta di I1 e il
cambio di scheda in roadmap, la frase del minore 5 per un file) sono corretti o in roadmap.
Dopo la contro-revisione (la frase del minore 5 per un file, con il suo test in `discard_in_the_way`):
`discard_in_the_way` e `discard_invariants` rilanciati su Linux (10 e 29 passati) e su Windows (35 passati), fmt e
clippy di nuovo puliti.

**I2 e I3 corretti il 07/12/2026 dopo la v0.30.0** (ramo `claude/autostash-config-and-restart-reuc-a92159`, base
`b3a7554b`). I2: merge, *Rebase onto*, i fast-forward, il checkout di un remoto che fa il fast-forward e il checkout
di una PR passano da `ask_git_autostash_then` (`Autostashes` in `app/git_autostash.rs`; la regola in
`ops::setting_autostashes`, `ops::merge_autostashes` e `ops::merge_autostash_on`, in `ops/remote.rs`, che leggono
come git anche `merge.ff` e le `branch.<b>.mergeOptions` e non chiedono quando git rifiuta il merge prima dello
stash); la domanda nomina l'impostazione che accende l'autostash, letta sul thread. Il checkout di un remoto decide
se è dietro sul thread, con git, non dai conteggi letti dalla finestra. e2e in `e2e_tests/autostash_config.rs`,
test core `a_merge_or_a_rebase_autostashes_as_the_git_configuration_says` e
`a_merge_autostashes_as_the_branch_options_and_merge_ff_say`. I3: prima del proprio `git apply --3way` (*Apply file
from stash*, *Apply Patch*), senza un'operazione in corso e senza file in conflitto, CtrlGit azzera i vecchi record
resolve-undo (`git update-index --clear-resolve-undo`, `ops::conflict::forget_old_resolutions`), come fa già `git
stash apply`: due processi git in più su *Apply file from stash* (`ls-files -u` e `update-index`) e uno su *Apply Patch*, solo su quel ramo, e git riscrive l'indice solo se c'erano record (corretto il 07/12/2026 dalla
revisione della 0.30.1, minore 7, che era "un processo git in più"). *Restart*
resta com'era (tutti i record). Test core in `tests/conflict_sides.rs` (tre falliscono senza la correzione), e2e in
`e2e_tests/conflicts.rs`. Due contro-revisioni: la prima ha confermato otto punti; la regola provata allora per I3
(lo stage 2 del record uguale a `HEAD`) è caduta alla seconda, che ha mostrato un vecchio merge risolto con *ours* e
riavviato, e un apply su un file in stage non più riavviato; da lì l'azzeramento prima dell'apply, che non ha limiti
noti dentro CtrlGit. Corretti anche `merge.ff` letto come git (solo `only`), le `mergeOptions` del ramo della PR, il
testo della domanda per le `mergeOptions` e un'asserzione debole. Ciò che resta (la PR chiede prima del fetch,
l'anteprima rispetto a `HEAD` per un ramo non attivo, il checkout ripreso, `glab`/`az`, il pull e le
`mergeOptions`, un `git apply --3way` lanciato dal terminale) è in roadmap.
