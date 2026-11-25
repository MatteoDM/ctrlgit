# Piano: Discard del sottomodulo, drop dei commit, hook che bloccano (2026-11-25)

Tre feedback degli utenti:

1. Il bottone **Discard Submodule Changes…** nella barra in alto del diff non fa nulla e sembra un
   doppione di quello sotto, che funziona.
2. Manca un modo comodo per **togliere commit** (drop), anche più d'uno insieme, come il
   cherry-pick multiplo: oggi c'è solo nell'interactive rebase, che funziona ma non è intuitivo.
3. Quando un **hook** blocca un'operazione (Continue rebase e altri casi) non c'è niente di evidente:
   l'utente non capisce che l'unica strada è saltare gli hook o toglierli. Serve un avviso evidente ma
   non invasivo.

| Fase | Contenuto | Dove | Stato |
|------|-----------|------|-------|
| 1 | Discard del sottomodulo nella barra del diff | questa sessione | fatta (`9c15591`) |
| 2 | Drop di uno o più commit dal grafo, multiselezione nell'editor di rebase | sessione in worktree | fatta (`9e4d401`) |
| 3 | Hook: quali ci sono, quale ha fermato cosa, la via d'uscita | sessione in worktree | fatta (`61a96e9`, integrazione `1beb405`) |
| 4 | Merge dei rami, verify completo, contro-revisione, checklist Windows | questa sessione | fatta, resta la prova su Windows |

Le fasi 2 e 3 sono indipendenti (file in comune: `CHANGELOG.md`, `docs/USER_GUIDE.md`,
`modals/command_palette.rs`, `app/graph_tab.rs`; i conflitti si risolvono nel merge della fase 4).

---

## Fase 1 — Discard Submodule Changes nella barra del diff

### Causa (verificata nel codice)

`app/graph_tab.rs`, vista del diff di un file della working tree:

- riga ~851, barra in alto: con `inside_only` (sottomodulo con sole modifiche interne) il click
  imposta `submodule_action = Some(DiscardSubmodulePrompt(path))`;
- riga ~990, corpo: nello stesso frame `submodule_action = render_work_inside_submodule(ui, sub, true, …)`
  **riassegna** la variabile con quello che ritorna il pannello, `None` se nel pannello non si è
  cliccato nulla. Il click della barra si perde sempre: il bottone non fa niente.
- Lo stesso schema per `nested_action` era già stato evitato ("Kept when None: the header's Open
  Repository may have set it"); per il sottomodulo no.

Il bottone è anche un doppione: il pannello subito sotto mostra la spiegazione e i due bottoni
*Open Submodule* e *Discard Submodule Changes…*, vicini al testo che li spiega.

### Correzione

- Togliere il bottone dalla barra quando `inside_only` (il pannello lo ha già, accanto alla
  spiegazione); la barra resta come per le altre righe senza azioni sul file.
- Nel corpo non riassegnare mai un'azione già decisa: `if let Some(a) = render_…() { submodule_action = Some(a) }`
  in entrambi i punti (~990 e ~1024), così un bottone futuro nella barra non si rompe di nuovo.
- Cercare lo stesso difetto altrove: variabili d'azione impostate nella barra e poi riassegnate dal
  corpo (`grep` delle assegnazioni `= super::…::render_…(` e `= render_…(` che ritornano `Option`).
- Test e2e: riga di un sottomodulo con sole modifiche interne selezionata → nel diff c'è **un solo**
  *Discard Submodule Changes…*, e il click apre il dialogo (`PromptModal::DiscardSubmodule`).
- `CHANGELOG.md` (Fixed).

---

## Fase 2 — Drop dei commit dal grafo

### Cosa fanno git e gli altri client

- git: `git rebase -i <parent del più vecchio>` con `drop` sulle righe scelte (`--autostash` se la
  working tree è sporca); un conflitto ferma il rebase come ogni altro. Se si tolgono **tutti** i
  commit da un punto fino a HEAD non c'è niente da ripetere: è `git reset --keep <base>` (tiene le
  modifiche locali e si rifiuta se andrebbero perse).
- GitKraken: *Drop commit* / *Drop N commits* nel menu del commit, anche con selezione multipla.
  Sublime Merge: *Edit Commit → Drop Commit*. Fork: dall'interactive rebase.

### Core (`ctrlgit-core`)

- `ops::drop_commits(root, hashes) -> AppResult<RebaseOutcome>` (o funzione in
  `interactive_rebase.rs`) che riusa `branch_rebase_plan` + `run_interactive_rebase`: i commit scelti
  `Drop`, gli altri `Pick`, piano controllato contro HEAD (`plan_out_of_date`).
- Casi:
  - commit non sul branch corrente → rifiuto con il motivo (come oggi `branch_rebase_plan`);
  - tutti i commit da base a HEAD tolti → `reset --keep` invece del rebase (oggi
    `validate_rebase_steps` rifiuta un piano tutto drop);
  - commit di merge nel tratto da riscrivere: oggi il piano li elenca e `rebase -i` senza
    `--rebase-merges` li appiattirebbe. Verificare con git cosa succede e decidere: rifiuto chiaro
    ("there is a merge after it: use the rebase editor") oppure `--rebase-merges`; mai appiattire in
    silenzio;
  - un merge tra i commit scelti → rifiuto (drop di un merge non è quello che l'utente si aspetta);
  - operazione in corso → rifiuto (già in `run_interactive_rebase`);
  - hook: valgono le regole di oggi (impostazione *Skip hooks when replaying commits*).
- Test core con git vero: drop di un commit in mezzo, di due non contigui, della punta, di tutti fino
  a HEAD con file modificati (reset --keep), con working tree sporca (autostash), conflitto (si ferma,
  operazione `rebase` in corso), commit pubblicato.

### UI

- Menu del commit nel grafo: **Drop Commit…** / **Drop N Commits…** (colore danger, icona
  `Codicon::Discard` o simile) quando tutti i commit selezionati sono sul branch corrente
  (`on_head_for_menu`, come *Edit messages of N commits*), anche non contigui. Con selezione mista
  la voce è grigia con il motivo nel tooltip.
- Dialogo di conferma (come i distruttivi esistenti, `request_destructive` o un `PromptModal`):
  - elenco dei commit tolti (hash corto + oggetto), virtualizzato se lungo;
  - quanti commit dopo di loro avranno un id nuovo;
  - avviso se uno è già pubblicato (servirà un force push, come `reword_impact.published`);
  - avviso se la working tree ha modifiche (vengono messe da parte e rimesse: autostash);
  - bottoni: **Drop N Commits** (danger), **Review in Rebase Editor…** (apre l'editor con quei
    commit già su Drop), Cancel.
  - Le letture (pubblicato, conteggi) su un thread all'apertura del dialogo, mai per frame.
- Tasto: `Delete` (e `Backspace` su macOS?) sul grafo con commit selezionati apre il dialogo; dal
  file unico delle scorciatoie (`keys.rs`), solo quando il focus è sul grafo e non in un campo di
  testo. Verificare che non collida con altri usi.
- Command palette: **Git: Drop Selected Commits…** con il motivo quando non si può (nessuna
  selezione, commit non sul branch, detached HEAD, operazione in corso).
- Dopo: messaggio "Dropped N commits" e *Undo* nella toolbar che riporta il branch dov'era
  (verificare che l'undo esistente lo copra; altrimenti aggiungerlo).
- Conflitto durante il drop: il pannello dell'operazione esistente; il titolo dice che è un drop.

### Editor di rebase più intuitivo

- Selezione multipla nelle righe (Ctrl/Cmd+click, Shift+click, Shift+↑/↓); i tasti azione
  (P R E S F C D) e il menu dell'azione valgono per tutte le righe selezionate.
- `Delete`/`Backspace` = Drop sulle righe selezionate.
- Riga in testa all'editor con il conteggio: "3 commits will be dropped".

### Completezza

- `feature-completeness`: palette, menu, prerequisiti detti prima; `git-semantics`: test che
  riproducono git; `CHANGELOG.md` e `docs/USER_GUIDE.md`.
- e2e: menu → dialogo → risultato; selezione multipla non contigua; *Review in Rebase Editor*; tasto
  Delete; palette; conflitto; undo.

---

## Fase 3 — Hook: renderli visibili quando bloccano

### Oggi

- *Continue without hooks* esiste (`ops::continue_operation_without_hooks`) ma nel pannello
  dell'operazione è un bottone senza cornice, piccolo e grigio (`inspector/operation_panel.rs` ~298):
  nessuno lo vede.
- Dopo un Continue fallito il motivo va solo nella barra di stato ("… if a repository hook stopped
  it, use Continue without hooks"), e solo per Continue.
- Commit: `commit_failure_hint` dice "A hook of this repository stopped the commit", ma non c'è
  *Commit without hooks* (`--no-verify`).
- Push: un `pre-push` che rifiuta non ha *Push without hooks* (`--no-verify`).
- `post-checkout`: il suo codice d'uscita diventa quello di `git switch`/`checkout`, quindi un
  checkout **riuscito** può essere riportato come fallito.
- `pre-rebase` blocca l'avvio di rebase, drop, reword e interactive rebase senza lasciare
  un'operazione in corso: solo un errore.
- L'impostazione *Skip hooks when replaying commits* esiste ma l'utente non sa che c'è.

### Core

- `hooks::active_hooks(root) -> Vec<ActiveHook>`: nome, percorso, gestore riconosciuto (husky,
  lefthook, pre-commit framework) — riusando la logica di `trust.rs::hooks_in` (`core.hooksPath`,
  `common_dir/hooks`, regole Windows). Letto nel refresh in background e tenuto in `RepoState` (una
  `read_dir`, solo quando cambia il config o la cartella), mai per frame.
- Quali hook git esegue per ogni operazione (tabella in un punto solo, da githooks(5)):
  commit → `pre-commit`, `prepare-commit-msg`, `commit-msg`; merge con commit → `pre-merge-commit`,
  `prepare-commit-msg`, `commit-msg`; avvio rebase → `pre-rebase`; ripetizione/continue di rebase,
  cherry-pick, revert → `prepare-commit-msg`, `commit-msg` (e `pre-commit` quando il continue
  committa); am → `applypatch-msg`, `pre-applypatch`; push → `pre-push`; checkout/switch →
  `post-checkout`. Verificare ogni riga con git vero.
- `hook_stop(operazione, errore, hook attivi, conflitti) -> Option<HookStop>`: dice quale hook ha
  probabilmente fermato l'operazione solo quando quell'hook c'è, non ci sono conflitti e l'errore
  non ha un'altra causa nota (lock, identità, firma). Le ultime righe dell'output dell'hook vanno nel
  `HookStop`.
- `commit --no-verify` e `push --no-verify`, solo su richiesta esplicita.
- `post-checkout` fallito: il checkout è avvenuto (HEAD è cambiato) → esito "Switched to X, but the
  post-checkout hook failed", non "Checkout failed".

### UI — evidente ma non invasivo

- **Avviso in linea**, colore warning, dove l'utente sta guardando (niente dialoghi modali):
  - pannello dell'operazione (rebase, cherry-pick, revert, am, drop): sopra i bottoni,
    "The 'commit-msg' hook (husky) stopped Continue", 2-3 righe del suo output (il resto nella Git
    Console), bottoni **Continue without hooks** (bottone vero, tinto), *Open Hooks Folder*, e un link
    "Always skip hooks when replaying commits" che porta all'impostazione;
  - pannello del commit: **Commit without hooks** (dice che salta `pre-commit` e `commit-msg`);
  - errore del push: **Push without hooks**;
  - avvio bloccato da `pre-rebase`: **Retry without hooks** nella nota d'errore.
- **Prima** che qualcosa fallisca, solo una riga discreta: nel pannello dell'operazione "Hooks run
  here: prepare-commit-msg, commit-msg" con tooltip; eventualmente un'icona nella barra di stato
  quando il repository ha hook attivi (click → elenco e cartella).
- *Continue without hooks* resta disponibile anche senza un fallimento riconosciuto, ma come oggi
  discreto; diventa evidente quando `hook_stop` lo indica.
- "Toglierli": *Open Hooks Folder* (per husky la cartella `.husky/`), con la spiegazione che gli hook
  appartengono al repository; CtrlGit non cancella e non rinomina file di hook da solo.
- Command palette: **Git: Continue Without Hooks** (quando c'è un'operazione ferma),
  **Git: Open Hooks Folder** (quando ci sono hook).

### Test

- core: ogni riga della tabella con un hook vero che esce con 1; `post-checkout` che fallisce dopo
  un checkout riuscito; `--no-verify` su commit e push (remote `file://`).
- e2e: rebase fermato da `commit-msg` → avviso visibile → *Continue without hooks* finisce il rebase;
  commit rifiutato da `pre-commit` → *Commit without hooks*; push rifiutato da `pre-push` → *Push
  without hooks*; repository senza hook → nessun avviso; conflitto vero → nessun avviso di hook.
- Windows: gli hook sono script `sh` eseguiti dal git di Git for Windows; i test devono girare anche lì.

### Completezza

- `git-semantics` (sezione Hooks da aggiornare), `feature-completeness`, `CHANGELOG.md`,
  `docs/USER_GUIDE.md` (sezione sugli hook: cosa fa CtrlGit quando un hook blocca).

---

## Fase 4 — Chiusura

- Merge dei rami delle fasi 2 e 3 su `main` (solo con l'ok di Matteo), conflitti in CHANGELOG e
  palette risolti a mano.
- `verify` completo (test, clippy `-D warnings`, fmt) con i numeri.
- Contro-revisione indipendente di ogni fase (agente revisore con il diff e cosa provare a rompere).
- Prova dell'app su Xvfb con repository usa e getta (`run-app`): drop multiplo, avviso hook.
- Voci per la checklist Windows (`VERIFICHE_MANUALI.md`): hook `sh` con Git for Windows, Delete sul
  grafo, `post-checkout`.

---

## Esito (2026-11-25)

- Merge su `main` (locale, nessun push): `8051201` (drop), `dea89bd` (hook), poi `1beb405`
  (correzioni d'integrazione trovate dalla contro-revisione: il drop non era riconosciuto dagli
  avvisi degli hook, Retry rilanciava l'azione sbagliata, lo stato dell'autostash veniva
  riscritto, un reword fermato da `prepare-commit-msg` perdeva il messaggio, Undo rifiutava un
  drop continuato).
- Prova dell'app su Xvfb: *Drop 2 Commits…* su due commit non contigui, fermato da un
  `prepare-commit-msg` in stile husky → nota nel pannello → *Continue without hooks* → commit
  tolti, reflog `ctrlgit-drop`, Undo li rimette con gli stessi id. Dalla prova: il titolo del
  pannello diceva *Drop Conflicts* senza conflitti; ora *Drop Stopped by a Hook* (anche per
  rebase, merge, cherry-pick, revert e am). La contro-revisione di questa rifinitura ha trovato
  che *Skip commit* lasciava la nota dell'hook del commit saltato: ora uno skip la toglie e,
  se l'hook ferma il commit dopo, ne mette una nuova.
- Da rifinire (minori): la barra di stato dice "stopped the rebase" dove il pannello dice "the
  drop" dopo un Continue o uno Skip; un `git rebase --continue` da terminale che arriva a uno
  stop senza conflitti lascia la nota precedente.
- Da fare: la prova su Windows (`VERIFICHE_MANUALI.md`, sezione 4).
