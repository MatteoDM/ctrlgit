# Revisione mirata della 0.34, 20/12/2026

Revisione mirata di ciò che entra nella 0.34.0 dopo la v0.33.0: il diff `v0.33.0..417e4fb1` su `main`, 53 commit e 330
file, +37.041 / −6.041 righe, di cui 256 file `.rs` (+31.362 / −4.609). Sono le fasi 1–8 di
[`PIANO_0_34.md`](PIANO_0_34.md). È la fase 9 del piano, prima di `/release`. Nessuna correzione al codice qui: le sceglie
Matteo per la fase 9b.

## Come è stata fatta

- **Un seme di build**, poi una copia reflink per ogni agente, ognuno nel suo worktree staccato a `417e4fb1`.
- **Cinque lettori in parallelo**, con test esplorativi e il git vero, soprattutto dove si incontrano fasi diverse: A il
  nucleo git, la fiducia e i sottomoduli; B le operazioni che scrivono; C la finestra, i thread e il cambio di repository;
  D i conflitti e le operazioni ferme; E impostazioni, AI e documenti.
- **27 percorsi nella finestra vera**: F e G su Xvfb (17), io sul nodo Windows con `win.sh shot` (10). I percorsi della
  fase 8, che non aveva provato niente a mano, per primi.
- **Cinque contro-revisori** (V, W, X, Y, Z), nuovi, per ogni bloccante e importante (*Contro-revisione*, sotto).
- **Le suite complete** una volta su ciascun nodo, e la CI di `main` (*Suite e CI*).

## Riassunto

| Gravità | Quanti | Dalla v0.33.0 |
| :--- | ---: | :--- |
| **Bloccanti** | 2 | nessuna regressione: c'erano già |
| **Importanti** | 12 | regressioni: I8 (fase 3), I9 (fase 1), I11 (fase 1c), I12 in parte (fase 8); I5 è una promessa nuova |
| **Minori** | 38 | regressioni: 8 (fase 1), 14 e 33 (fase 8), 21 (fase 2c) |

I due bloccanti fanno perdere lavoro in silenzio, nello strumento di merge:
- **B1.** Con delle scelte fatte e non salvate, **↓ o ↑ le butta** e rilegge il file. **S–M**.
- **B2.** Un file **già risolto sul disco** (in un altro editor, o da rerere) si apre con il lato A già scelto e *Save*
  acceso: `Ctrl+S` scrive A sopra la risoluzione. **M**.

I dodici importanti:
- **I1.** *Save* nello strumento di merge scrive sopra un file cambiato nel frattempo da un altro programma. **S–M**.
- **I2.** Riaprire il repository già mostrato butta editor, scelte e piano di rebase senza chiedere. **S**.
- **I3.** *Drop Stash* può eliminare uno stash diverso da quello scelto. **S–M**.
- **I4.** Tornati su un file con modifiche non salvate, `Ctrl+S` non fa niente e Spazio mette in stage la versione
  vecchia. **S**.
- **I5.** *Branch from Stash* e *Check Out Pull Request* possono ancora cancellare un repository annidato, contro la
  promessa del CHANGELOG. **S** lo stash, **M** il resto.
- **I6, I7.** Due strade attorno a *Trust This Repository?*, solo con una cartella preparata apposta. **S** sul fetch
  automatico, **M** il resto.
- **I8.** Da una 0.32 direttamente alla 0.34, il modello di OpenAI scelto si cancella a ogni avvio. **S**.
- **I9.** Undo di un reset misto rifiutato con un motivo falso, se il commit aggiungeva un link o un sottomodulo. **S**.
- **I10.** Con `log.showSignature=true` la firma entra nel messaggio di *Amend* e reword; *Drop* e rebase rifiutati. **S**.
- **I11.** Un checkout con modifiche locali in un grande sparse checkout lancia 359 processi git invece di 17. **S**.
- **I12.** Dopo un cherry-pick di più commit il pannello mostra i file di altri commit. **S**.

**Ciò che la release promette regge** nelle parti che contano di più:
- **la fiducia con centinaia di sottomoduli** (fase 7): in 800 giri casuali il controllo tutto insieme non ha mai
  perso un comando che quello uno per uno vede, e 41 preparazioni normali non fanno domande, salvo il remoto relativo scritto nella guida;
- **600 sottomoduli su Windows**: grafo a schermo nello scatto a 3 secondi, 5 processi git;
- ***Stash Anyway***: in 2.016 stati generati ogni contenuto finisce nello stash, nel Cestino, sul disco, o è detto prima;
- **niente git sul thread della finestra**: quasi tutta la palette, tutte le pagine di Settings e le azioni comuni;
- **le impostazioni fra più finestre**: tre istanze sulla stessa cartella, e niente si perde; importare il proprio export
  non cambia nulla; un file illeggibile non è sovrascritto prima di *Retry*;
- **reword** del primo commit, di un merge e di commit firmati; **LFS Untrack** su 15 forme di `.gitattributes` con git-lfs
  3.8.1 vero; **il controllo dei sottomoduli prima del push** d'accordo con git;
- ***Force Delete***: dice i commit che restano senza nome, e il comando che mostra riporta il ramo;
- **il Discard con un file tenuto aperto su Windows**: rifiutato, niente scartato;
- **chiudere la finestra o la scheda, o passare a un altro repository**, con scelte non salvate: chiede sempre;
- **la selezione dopo un drop sotto carico** (fase 8).

## Proposta per la fase 9b

**Decisione di Matteo, 20/12/2026: tutta la proposta**, i sei gruppi qui sotto.

**Non rilascerei la 0.34 con B1 e B2.** C'erano già nella 0.33, ma questa versione ha come primo criterio che niente si
perda, e `Ctrl+S` nello strumento di merge rende B2 più facile da incontrare.

**Nella 9b, in quest'ordine:**

1. **Lo strumento di merge: B1, B2, I1** e il minore 22 (la barra che taglierebbe proprio il messaggio di B1). **M**.
2. **Il resto del lavoro che si perde: I2, I3, I4** e il minore 13. **S–M**.
3. **Le regressioni: I8, I9** (link e sottomoduli), **I11, I12** e i minori 8, 14, 21 e 33. Tutte **S**.
4. **I10** (una riga), **I5 per lo stash** con le tre frasi corrette, **la riga sul fetch automatico di I6 e I7**. Tutte
   **S**.
5. **I minori che costano poco e toccano una promessa: 9, 23** (colonne e sezioni; la frase della guida sulle schede) **e
   24**. **S**.
6. **Il test della CI di Windows (35)** e i documenti che l'utente legge: **36 e 37**. **S**.

Ogni correzione con il suo test: quelli esplorativi, che oggi falliscono, sono il punto di partenza. Poi le suite complete
sui due nodi (cambia codice), e B1 e B2 di nuovo nella finestra vera su Windows.

**In `docs/ROADMAP.md`**, con il loro *Fatto quando* (voce *Correzioni della revisione mirata della 0.34*): i minori 1–7,
10–12, 15–20, 25–32, 34 e 38; *Check Out Pull Request* e *Update Submodule* (I5); i percorsi che il controllo non vede, e
*Fetch* e *Pull* (I6, I7); l'Undo misto in uno sparse checkout (I9); le schede dopo *Retry* (23).

**Nelle note della release**, *Known issues*: il testo è in fondo (*Nota per la release*).

---

## Bloccanti

I percorsi del codice senza radice sono in `crates/ctrlgit-ui/src/`; "core" è `crates/ctrlgit-core/src/`.

### B1. Nello strumento di merge, ↓ o ↑ butta le scelte non salvate senza chiedere

- **Dove**: `app/shortcuts.rs:212-226` → `step_inspector_file` (`app.rs:5352`) → `app/conflict_opening.rs:119`
  (`open_conflict_file`). La regola c'è già: `merge_tool_picks_not_saved` (`app/shortcuts.rs:86`) spegne le frecce
  dell'intestazione (*Save this file before going to another one*) e, dalla fase 1, protegge *Show Working Changes*
  (`app.rs:2849`). La tastiera la scavalca.
- **Percorso**: un conflitto qualsiasi, impostazioni di fabbrica; spuntare un lato; premere ↓ (o ↑, o Alt+↓ / Alt+↑).
- **Che cosa succede**: con un solo file in conflitto il "prossimo" è lo stesso file, che viene riletto: *0 of 1
  resolved*, *Save* spento, la stessa schermata davanti. Con più file si passa al seguente. Scelte e modifiche
  all'Output perdute, nessuna domanda, nessun messaggio, nessun undo. Provato con 12 conflitti già scelti. Il file sul
  disco non cambia (il conflitto resta da risolvere).
- **Altre strade con lo stesso effetto**: *Resolve Conflicts (N)* e poi un clic su un file in conflitto, anche lo stesso
  (`app/graph_tab.rs:232`), o su un file modificato (`:134`, `app/working_changes.rs:444`); Ctrl+Shift+B e un clic su un
  ramo (`app.rs:5148`); un commit dal *Reflog*; un file da *Files* o Ctrl+P (`app.rs:5030`, solo letto).
- **Che cosa dovrebbe succedere**: come le frecce dell'intestazione: il file resta aperto e la barra dice di salvarlo
  prima. `Esc` e ✕ che scartano sono voluti e scritti nella guida.
- **Verifica**: lettori C e D; contro-revisione X (`flows_xx__x2_*`: un file, due file, 12 conflitti, Alt+↓, gli altri
  clic); finestra vera su Windows (`win-b1-scelte-prima.png`, `win-b1-dopo-freccia-giu.png`).
- **Regressione**: no, stesso codice nella 0.33.
- **Gravità**: bloccante perché è lavoro perso in silenzio con un tasto che si preme per scorrere il file dopo averlo
  spuntato.
- **Correzione proposta (S–M)**: la guardia nei gesti dell'utente (`step_inspector_file`, `SelectConflictFile`,
  `select_working_file`, `open_listed_file`, `show_editor_file`, `select_commit`), non dentro `open_conflict_file` né
  `open_in_merge_tool`, che servono anche alle aperture automatiche. Il minimo, le frecce, è **S**.

### B2. Un file già risolto sul disco si apre con il lato A già scelto, e *Save* ci scrive sopra

- **Dove**: `inspector/conflict_merge/state.rs:24-48` (un conflitto costruito dai due lati, con A preselezionato), `:347`
  (`can_save`), `app/conflicts.rs:730`, core `ops/conflict.rs:693-732` (scrive senza confrontare).
- **Percorso 1, a mano**: un merge con `a.txt` e `b.txt` in conflitto; `b.txt` risolto in un altro editor, senza `git
  add`, mentre lo strumento è su `a.txt`; `Ctrl+S` salva `a.txt` e apre `b.txt` da solo; un secondo `Ctrl+S`. Vale anche
  per un file risolto prima di aprire CtrlGit, e per *Resolve Conflicts (1)* dopo `Esc`.
- **Percorso 2, rerere**: con `rerere.enabled=true` git riscrive da sé la risoluzione registrata e lascia il file non
  unito; lo strumento si apre da solo, e basta un `Ctrl+S`.
- **Che cosa succede**: A è tutto spuntato, *1 of 1 resolved*, *Save and mark resolved* acceso senza un clic. Il testo
  sul disco non si vede e nulla dice che è diverso. *Save* lo sostituisce con A: nessuna domanda, niente nel Cestino.
  Una risoluzione fatta a mano non torna più. Quella di rerere sì, con *Restart* e `git rerere` (provato con git 2.39.5 e
  2.56.0), ma niente lo dice.
- **Che cosa dovrebbe succedere**: l'Output mostra il file com'è sul disco, come promette la scheda
  `conflict.whole-sides` (*A file edited after git wrote its conflict is shown as it is on disk*).
- **Ciò che regge**: se lo strumento era già aperto sul file con i marcatori, *Save* resta spento e dice perché; *Mark
  resolved* e *Mark all resolved* tengono la risoluzione; *Keep base version* manda il file nel Cestino; con
  `rerere.autoUpdate=true` il caso rerere non c'è.
- **Verifica**: lettori D e F; contro-revisione Y (`flows_yy__the_next_file_resolved_elsewhere_is_lost`,
  `…hand_resolution_before_the_app_opens`, `…hand_resolution_lost_by_save`, `…rerere_resolution_lost_by_ctrl_s`); finestra
  vera su Linux (`b2-rerere-aperto.png`, il file riletto dopo il salvataggio) e su Windows
  (`win-b2-risolto-a-mano-aperto.png`: A spuntato e *Save* acceso all'apertura; il file dopo non riletto).
- **Regressione**: no, stesso codice nella 0.33. La 0.34 la avvicina: `Ctrl+S` salva nello strumento dalla fase 5, e la
  guida ora descrive rerere.
- **Gravità**: bloccante per la risoluzione a mano; da sola, la parte di rerere sarebbe importante.
- **Correzione proposta (M)**: preselezionare A solo se il disco è uguale ad A (il caso giusto esiste: `-merge` negli
  attributi); altrimenti l'Output parte dal testo sul disco. **Rete minima (S)**: prima di scrivere, mandare il file nel
  Cestino se non è uguale a nessuna delle versioni, come fa `keep_a_conflict_version`. Togliere solo la preselezione non
  basta: la risoluzione resterebbe invisibile.

## Importanti

### I1. *Save* nello strumento di merge scrive sopra un file cambiato da un altro programma

- **Dove**: core `ops/conflict.rs:28` (`check_same_conflict` confronta solo gli stadi dell'indice) e `:732` (la
  scrittura); `app/refresh.rs:629-681` non rilegge il file. L'editor di file invece controlla
  (`inspector/code_editor.rs:399`, `:475`, `:504`).
- **Percorso**: strumento aperto su un file; lo stesso file risolto e salvato in un altro editor; nello strumento *Take
  all of B*, *Save*.
- **Che cosa succede**: il testo dell'altro editor è sostituito, senza domanda e senza Cestino, e non torna.
- **Che cosa dovrebbe succedere**: la domanda dell'editor di CtrlGit (*File Changed on Disk*).
- **Verifica**: lettore D; contro-revisione Y (`flows_yy__save_over_a_file_changed_outside`).
- **Regressione**: no. **Chi lo incontra**: chi risolve con CtrlGit e un altro editor aperti sullo stesso file; serve
  una scelta nello strumento, altrimenti *Save* è spento.
- **Correzione proposta (S–M)**: con B2, perché è la stessa scrittura: confrontare il disco con il testo letto
  all'apertura e, se è diverso, non scrivere e chiedere. Attenzione a un *Save* il cui `git add` è stato rifiutato: il
  disco ha già l'Output, e va accettato.

### I2. Riaprire il repository già mostrato butta il lavoro non salvato senza chiedere

- **Dove**: `app/repo_tabs.rs:358`, `:944`, `:971`, `:981`; `sidebar/mod.rs:1855` (la riga del repository corrente si può
  cliccare).
- **Percorso**: un file modificato nell'editor di CtrlGit, o scelte nello strumento di merge, o un piano di rebase;
  clic sul nome del repository, poi sulla sua riga nella lista. Lo stesso trascinando la sua cartella sulla finestra,
  con Ctrl+O sulla stessa cartella e da *Clone… → Open*.
- **Che cosa succede**: il repository si rilegge e il testo dell'editor, le scelte e il piano spariscono. Nessuna
  domanda. I file sul disco non cambiano.
- **Che cosa dovrebbe succedere**: niente si perde; si è già in quel repository.
- **Verifica**: lettore C (che lo dava bloccante); contro-revisione X (`flows_xx__x1_*`). La sua scheda, la palette e
  *Open Recent* non hanno il difetto.
- **Regressione**: no, stessa condizione nella 0.33.
- **Correzione proposta (S)**: se il repository è quello già aperto e c'è lavoro non salvato, chiudere la lista e restare.
  Non usare *Leave This Repository?*, che direbbe il falso. Senza lavoro non salvato tenere la rilettura
  (`e2e_tests/graph.rs:316`).

### I3. *Drop Stash* può eliminare uno stash diverso da quello scelto

- **Dove**: `app/prompt_modal.rs:40-44`, `:1769`, `:2398-2412`; `app/graph_tab.rs:453`, `:1577`; core `ops/stash.rs:1210`.
- **Git**: `stash@{N}` è una posizione, e cambia a ogni push, pop o drop.
- **Percorso 1**: aprire *Drop stash@{1}?*; un `git stash push` in un terminale; confermare. Cade lo stash vicino.
- **Percorso 2, solo nell'app**: *Fetch* (lungo qualche secondo), *Drop* di uno stash, dopo due secondi *Drop* del
  seguente: il primo drop aspetta il fetch, la lista mostra ancora le posizioni di prima, e il secondo ne elimina un
  altro. Lo stesso con un *Pop* subito dopo un *Drop*. Anche il fetch automatico tiene quel lock (letto, non provato).
  Senza un lavoro davanti, a mano, non succede nemmeno con git rallentato di 200 ms a processo.
- **Che cosa succede**: la domanda dice solo *stash@{1}*, mai il messaggio; lo stash scelto resta, un altro sparisce.
- **Che cosa dovrebbe succedere**: cade quello scelto, o niente.
- **Verifica**: lettore G in finestra vera (`drop-stash-domanda.png`, `drop-stash-resta-b.png`); contro-revisione Y
  (`flows_yy__drop_confirmed_after_a_stash_from_a_shell`, `…two_drops_behind_a_fetch`, `…a_pop_right_after_a_drop`).
- **Regressione**: no. **Recupero**: *Find dropped stashes* lo elenca (provato); Undo no.
- **Correzione proposta (S–M)**: portare l'id del commit dal clic al lavoro; sotto il lock ritrovarne la posizione
  (`listed_stash` esiste già, l'autostash la usa) e rifiutare se non c'è più. Il messaggio dello stash nella domanda.
  Vale per Drop, Pop, Apply, *Branch from Stash* e la selezione multipla.

### I4. Tornati su un file con modifiche non salvate, `Ctrl+S` non salva e Spazio mette in stage la versione vecchia

- **Dove**: `inspector/code_editor.rs:354` (`take_keyboard`, chiamata solo all'apertura), `:953-958`, `:1135`;
  `app/shortcuts.rs:235` (Spazio).
- **Percorso**: matita su `a.txt`, scrivere; clic su un altro file; clic di nuovo su `a.txt`. Anche un file raggiunto per
  la prima volta con Alt+↓ mentre si modifica.
- **Che cosa succede**: *Save (Ctrl+S)* è acceso, ma `Ctrl+S` non fa e non dice niente. Scrivendo una parola e uno
  spazio, il file va in stage senza le modifiche e la vista passa al file dopo.
- **Che cosa dovrebbe succedere**: la tastiera torna all'editor, o almeno `Ctrl+S` salva, come nello strumento di merge.
- **Verifica**: lettore G in finestra vera (`ctrl-s-non-salva.png`); contro-revisione Y
  (`flows_yy__ctrl_s_on_a_file_come_back_to`, `…typing_on_a_file_come_back_to`).
- **Regressione**: no. **Danno**: le modifiche restano nell'editor; il rischio è un commit che non le ha.
- **Correzione proposta (S)**: dare la tastiera all'editor quando un file si mostra in modifica; `Ctrl+S` valido con
  l'editor sullo schermo; Spazio non mette in stage. Attenzione alle frecce nella lista dopo un clic.

### I5. La promessa *ogni checkout è protetto* non vale per *Branch from Stash* e *Check Out Pull Request*

- **Dove**: `CHANGELOG.md:205-210`, `docs/spec/features/branch.md:35`, la guida (circa riga 194); il codice in core
  `ops/stash.rs:1243` (`git stash branch`) e core `forge.rs:2336-2360` (la CLI del servizio).
- **Git**: dove `HEAD` ha un sottomodulo e il commit d'arrivo un file allo stesso percorso, git cancella la cartella con
  il repository, il suo `.git` e il lavoro non committato, e non dice niente. La fase 1b lo rifiuta per i checkout che
  passano da `checkout_step`.
- **Che cosa succede**: questi due non ci passano: l'operazione riesce e la cartella non c'è più. Lo stesso dentro un
  sottomodulo con *Update Submodule*.
- **Verifica**: lettore E; contro-revisione X (`crates/ctrlgit-core/tests/flows_xx_x4.rs`, con un `gh` finto; `glab` e `az`
  solo letti).
- **Regressione**: no: lo fa git e la 0.33 non proteggeva nessun checkout. Falsa è la promessa nuova. **Chi lo
  incontra**: raro.
- **Correzione proposta**: il controllo contro `stash^1` prima di `git stash branch` (**S**); per le PR leggere prima il
  commit d'arrivo (**M**); per i sottomoduli il controllo nella loro cartella (**M**). Minimo per la 0.34: lo stash, e
  CHANGELOG, scheda, guida e roadmap che nominano gli altri due.

### I6 e I7. Due strade attorno a *Trust This Repository?*

Il repository di CtrlGit è pubblico: qui non c'è la ricetta. I casi, i file per rifarli e le prove sono in
`~/.cache/ctrlgit-review/rr-0340-v/RAPPORTO.md`, sul nodo Linux.

- **Dove**: core `trust.rs`, e il fetch automatico.
- **Che cosa succede**: in una cartella preparata apposta, il controllo non vede certi sottomoduli (I6) o un repository
  annidato che git raggiunge più tardi (I7), e un loro comando gira al primo fetch automatico, senza
  domanda.
- **Chi lo incontra**: nessuno nell'uso normale. Serve un archivio o una copia di chi attacca: un clone non può portarli.
- **Verifica**: lettore A; contro-revisione V con git 2.35.8, 2.39.5, 2.45.4, 2.56.0 e 2.56.1, su Linux
  (`flows_vv_trust.rs`, `flows_x_v.rs`).
- **Regressione**: no: lo stesso test sui sorgenti della 0.33 dà lo stesso risultato.
- **Gravità**: alla lettera sono bloccanti (un comando eseguito in un repository non ancora fidato). Li metto
  importanti, come la contro-revisione: servono una cartella costruita, e la 0.34 non li peggiora. Rompono però una frase
  della guida e il *Mitigated* di T1 in `docs/spec/security.md`.
- **Correzione proposta**: una riga per il fetch automatico (**S**) li chiude tutti e due su quella strada, provata su
  tutte e cinque le versioni di git; costo: i commit dei sottomoduli non arrivano più in background. I percorsi che il
  controllo non vede (I6) **S–M**. *Fetch* e *Pull* premuti dall'utente vogliono un controllo sui sottomoduli appena
  arrivati (**M**), con la voce di roadmap sul repository annidato che diventa sottomodulo.

### I8. Passando da una 0.32 direttamente alla 0.34, il modello di OpenAI scelto si cancella a ogni avvio

- **Dove**: core `config.rs:2014`, `:2262`, core `config_merge.rs:126`: il merge a tre del file (fase 3) non registra mai che
  la scelta del modello vecchio è già stata fatta.
- **Percorso**: un `config.json` della 0.32 con OpenAI e nessuna chiave (rispondono le CLI); aprire la 0.34, scrivere un
  modello in *Settings → AI Assistant*, uscire, riaprire.
- **Che cosa succede**: il campo è vuoto, a ogni avvio, senza dirlo. Nell'app non c'è un modo sicuro di uscirne.
- **Verifica**: lettore E; contro-revisione Z: dall'interfaccia
  (`flows_zz__the_ai_model_typed_after_an_update_from_0_32_is_kept`), in tre avvii veri su Xvfb, e nel core su 8 casi: la 0.33
  li passa tutti, la 0.34 ne perde 5. Di 27 file vecchi riletti chiave per chiave, nessun'altra impostazione si perde.
- **Regressione**: **sì**, della fase 3. **Chi lo incontra**: chi salta la 0.33, usa OpenAI senza chiave e sceglie un
  modello. Su Linux è il caso normale, con o senza portachiavi; Windows e macOS non provati.
- **Correzione proposta (S)**: `normalized_file` usa lo stato del portachiavi della configurazione che salva. Provata su
  una copia: 8 casi su 8, 27 file senza differenze, 82 test esistenti passati. Le due strade da evitare sono nel rapporto
  di Z.

### I9. Undo di un reset misto rifiutato con un motivo falso, se il commit aggiungeva un link o un sottomodulo

- **Dove**: core `ops/undo.rs:112` (`files_have_their_content_at`) e `:430`: un percorso che non è un file normale conta
  come cambiato, il reset passa per hard e `git reset --keep` rifiuta.
- **Percorso**: un commit che aggiunge un link simbolico (o un `git submodule add`); *Mixed Reset* al commit prima; *Undo*.
  Anche in uno sparse checkout, se il commit tocca file dentro e fuori dal cono.
- **Che cosa succede**: *Undo failed: Your uncommitted changes touch files the branch would change back…*, ma modifiche
  non ce ne sono. Non si muove niente; seguire il consiglio (stash, poi Undo) funziona.
- **Che cosa dovrebbe succedere**: il ramo e l'indice tornano dov'erano, come promettono CHANGELOG e guida.
- **Verifica**: lettore B (git 2.56.0 e 2.39.5); contro-revisione W: 6 casi su 13 e l'e2e falliscono sulla 0.34, tutti
  passano sui sorgenti della 0.33 (12 su 12 e l'e2e). Un link cambiato o cancellato va bene; su Windows con
  `core.symlinks=false` anche quello aggiunto.
- **Regressione**: **sì**, della fase 1.
- **Correzione proposta**: link e sottomoduli **S**; sparse checkout **M**. Rischio: scambiare un reset hard per un misto;
  serve un test per ogni caso con `--hard`.

### I10. Con `log.showSignature=true`, la firma finisce nel messaggio del commit, e *Drop* e il rebase non si possono usare

- **Dove**: core `ops/reword.rs:6-14`, `:140`, `interactive_rebase.rs:194`, `:291`, `:403`, `:809`: leggono `git log` senza
  spegnere quell'opzione.
- **Percorso**: `git config log.showSignature true`, commit firmati; *Amend*, oppure *Edit commit message…*.
- **Che cosa succede**: il campo si apre con *Good "git" signature for …* al posto dell'oggetto; confermando, quella riga
  entra nel commit. *Drop Commit…* dice *Commit … is not part of 'main'*; *Start Rebase* dice *The branch changed since
  this plan was made*. Motivi falsi, sempre.
- **Verifica**: lettore B; contro-revisione W (`flows_ww__w2_*`, quattro e2e con una firma ssh).
- **Regressione**: no, i quattro falliscono uguali sulla 0.33. **Chi lo incontra**: solo chi ha acceso l'opzione, che è
  naturale per chi firma. Il testo si vede prima di confermare.
- **Correzione proposta (S)**: `-c log.showSignature=false` in un punto solo (core `git/exec.rs:2092`, accanto a
  `core.fsmonitor=false`). Chiude anche metà del minore 8.

### I11. Un checkout con modifiche locali in un grande sparse checkout lancia centinaia di processi git

- **Dove**: core `ops/branch.rs:674` (`marked_changes_the_target_changes`): un `git diff` ogni circa 300 percorsi fuori dal
  cono.
- **Percorso**: sparse checkout con 100.000 file fuori dal cono, un file modificato che anche l'altro ramo cambia,
  l'autostash acceso (di fabbrica); checkout di quel ramo.
- **Che cosa succede**: 359 processi git contro i 17 della 0.33; su Linux 4,7 s contro 2,8 (W; il lettore B ha misurato
  3,65 s). La finestra non si blocca. Con 5.000 file fuori dal cono 38 contro 17. Un checkout che git accetta: 2 processi.
- **Verifica**: lettore B; contro-revisione W (`flows_ww__w3`, processi contati).
- **Regressione**: **sì**, della fase 1c. Su Windows non misurato, ma centinaia di avvii con l'antivirus sono ciò che le
  regole del progetto vietano.
- **Correzione proposta (S)**: un solo `git diff --name-only` senza percorsi e l'intersezione in memoria: 5 ms sullo
  stesso repository, stessa risposta.

### I12. Dopo un cherry-pick di più commit il pannello mostra i file di altri commit

- **Dove**: `app/graph_tab.rs:89-101` (`select_picked_commits`), `app.rs:5654`, `app/refresh.rs:205`: i dettagli si calcolano
  sulle righe del grafo di prima del refresh.
- **Percorso**: tre commit scelti nel grafo, *Cherry-pick*; oppure lo stesso con un conflitto e *Continue Cherry-pick*.
- **Che cosa succede**: i tre commit nuovi sono selezionati, ma il pannello confronta quelli di partenza (con file mai
  portati); dopo una fermata dice *3 Commits Selected* e mostra i file del solo primo, come se due mancassero. Un altro
  refresh non lo corregge, e un clic su un file apre quel confronto.
- **Verifica**: lettore F in finestra vera (`cherry-pick-pannello-sbagliato.png`) e lettore C; contro-revisione W
  (`flows_ww__w5_*`).
- **Regressione**: **sì** dopo una fermata (fase 8); senza fermata era così nella 0.33. Nessuna perdita.
- **Correzione proposta (S)**: rifare i dettagli quando arriva il refresh con le righe nuove; i test guardino anche i due
  commit confrontati, non solo la selezione. Da guardare insieme il minore 14 della
  0.31, nella roadmap, che parla della stessa selezione.

## Contro-revisione

Cinque agenti nuovi, ognuno nel suo worktree, con la tesi del lettore ma non i suoi test: ogni punto rifatto da capo
per smentirlo, con gravità e regressione giudicate di nuovo. Nessun punto è stato smentito; molti sono stati ristretti o
allargati, e sei sono scesi a minori.

| Punto | Lettore | Contro-revisione | Esito |
| :--- | :--- | :--- | :--- |
| B1 (frecce) | C e D, importante | X: confermato e **peggiore**: bastano ↓ o ↑ | bloccante |
| B2 (già risolto sul disco) | D e F, importante | Y: confermato; si apre da solo; la parte di rerere si recupera | bloccante |
| I1 (file cambiato fuori) | D, importante | Y: confermato | importante |
| I2 (stesso repository) | C, bloccante | X: confermato; cinque strade; serve cliccare il repository in cui si è già | importante |
| I3 (*Drop Stash*) | G, importante | Y: confermato; a mano serve un terminale accanto o un fetch davanti | importante |
| I4 (tastiera dell'editor) | G, importante | Y: confermato, più largo; le modifiche non si perdono | importante |
| I5 (promessa sui checkout) | E, importante | X: confermato; un terzo caso, *Update Submodule* | importante |
| I6, I7 (fiducia) | A, bloccanti per definizione | V: confermati; I7 più largo; non regressioni | importanti |
| I8 (modello dell'AI) | E, importante | Z: confermato, regressione provata; nessun'altra impostazione | importante |
| I9 (Undo misto) | B, importante | W: confermato; solo link e sottomoduli **aggiunti** | importante |
| I10 (firma) | B, importante | W: confermato, anche nella finestra | importante |
| I11 (`git diff` a centinaia) | B, importante | W: confermato; solo quando git rifiuta il checkout | importante |
| I12 (pannello) | F importante, C minore | W: confermato | importante |
| 33 (*Force Delete* spento) | B, importante | W: confermato; solo senza commit-graph | minore |
| 24 (avviso coperto) | F, importante | W: confermato; resta in *Messages* | minore |
| 23 (*Retry*) | E importante, F minore | Z: confermato; raro | minore |
| 10 (immagine e disco) | C, importante | X: confermato | minore |
| 1 (strumento esterno) | D, importante | Y: confermato; solo se salva dopo lo *Skip* | minore |
| 9 (immagini e matita) | G, importante | Y: confermato | minore |

I minori dei lettori, salvo questi sei, non sono stati contro-revisionati.

## Minori

Ognuno con chi l'ha trovato e la correzione proposta. Nessuno perde lavoro, tranne il 13, che ne può perdere in una
finestra di tempo molto breve. "Regressione" è detto solo dove lo è.

### Conflitti, rebase, cherry-pick

1. **Uno strumento esterno salvato dopo *Skip commit* risolve il conflitto del passo dopo** (D3; Y lo porta a minore).
   `app/conflicts.rs:1126-1160`. Il testo del passo 1 finisce in stage come risoluzione del passo 2. Chiuso senza
   salvare, il conflitto resta. **S**: ricordare gli stadi all'avvio dello strumento e confrontarli alla fine.
2. **Un file rinominato dai due lati dice solo *No conflict markers detected*** (D5).
   `inspector/conflict_merge/render.rs:126`. Se ne esce con *Mark resolved*. **S**.
3. **Un `exec` fallito nel rebase si presenta come *Rebase Conflicts*, *All conflicts resolved*** (D6).
   `inspector/operation_panel.rs:142`, `:746`, `app/conflicts.rs:360`. **S**.
4. ***Merge failed* in rosso quando rerere ha risolto i file** (D7, F4). `app/conflicts.rs:1637`. **S**.
5. **A un cherry-pick fermo il lato B dice *from main*, ma il commit viene da un altro ramo** (F5). Core
   `ops/operation.rs`, `merge_side_labels`. **S**.
6. ***Continue without hooks* offerto dove non ci sono hook** (F8). `inspector/operation_panel.rs`, circa riga 595. **S**.
7. **Selezione sbagliata dopo un rebase fermo, se nel frattempo si è passati in un altro repository** (C5).
   `app/repo_tabs.rs`, `forget_follow_from`. Caso che la fase 8 non copre. **M**.
8. ***Continue* a uno stop `edit` riscrive un commit non toccato** (B5) con `log.showSignature=true` o un
   `i18n.logOutputEncoding` non UTF-8: id nuovo e firma persa. Core `ops/operation.rs:1166`. **Regressione** della fase 1,
   configurazioni rare. **S**, in parte con I10.

### Viste, editor, grafo

9. **Dopo la matita su un file di testo, le immagini dicono *is not UTF-8 text*** (G2; Y lo porta a minore).
   `app/graph_tab.rs:717-719`; `immagine-dopo-la-matita.png`. Manca anche la matita per uscirne; basta *File History*
   premuto due volte. **S**.
10. **L'immagine e la vista esadecimale aperte non seguono il file sul disco** (C3; X lo porta a minore).
    `app/diffs.rs:289`, `:313`, `:372`. Chi fa *Stage* guardando la vecchia immagine mette in stage la nuova. **S–M**.
11. ***Show the File as Committed* resta su *Reading…* se il thread non parte** (C7). `app/diffs.rs:226`. **S**.
12. **Un file di un commit letto in ritardo si riapre sopra il grafo** (C8). `app/file_reads.rs:198`. **S**.
13. **Ciò che si scrive mentre si controlla la fiducia del repository cliccato si perde** (C6). `app/repo_tabs.rs:599`. **S**.
14. ***Copy N Commit Hashes* spento se nella selezione c'è uno stash** (G4). `graph/canvas.rs:2304-2312`, `:2408-2412`.
    **Regressione** della fase 8: la scheda promette spenti solo *Cherry-Pick* e *Revert*. **S**.
15. **I numeri di riga si sovrappongono da 100.000 righe in su** (G8). `inspector/diff_view.rs:2789`, `:3294`;
    `numeri-di-riga.png`. **S**.
16. ***Discard Hunk* e *Stage Hunk* più larghi del pulsante** (F9, G9). `inspector/diff_view.rs:2029-2042`. **S**.
17. ***Combine Commits* esce dalla finestra con un oggetto di 230 caratteri** (G7). `app/prompt_modal.rs:5478-5500`;
    `combine-commits-fuori.png`. **S**.
18. ***Delete All N Local Branches…* con *Force delete (-D)* non dice che cosa si perde** (G6).
    `app/prompt_modal.rs:6116`. Il *Force Delete* singolo lo dice dalla fase 8. **S–M**.
19. **Un sottomodulo sostituito da un file compare in due righe** (A3). Core `git/inproc.rs:2517-2526`; git ne dà una. **S**.
20. **Sottomoduli in una cartella dal nome lungo: tutte le righe si leggono *modules/t…*** (F10). **S**.

### Barra di stato

21. ***Staging… (in views)* resta scritto a lavoro finito** (G5), dopo un cambio di repository. `app/repo_windows.rs:573`,
    `app/messages.rs`. **Regressione** della fase 2c. **S**.
22. **La barra riserva 210 px a un pulsante che non c'è** durante merge, rebase e `am` (F7): i messaggi si tagliano con lo
    spazio vuoto accanto. `app/status_bar.rs:86`. Su Windows si taglia così il motivo di un *Discard* rifiutato
    (`win-discard-file-aperto.png`). **S**.

### Impostazioni e cronologia

23. ***Retry* su un `config.json` illeggibile all'avvio non riporta le colonne del grafo, le sezioni della barra laterale e
    le schede** (E1, F6; Z lo porta a minore). `app/config_file.rs:33`, `app.rs:6582-6606`. Le colonne tornano a quelle di
    partenza anche nel file; le schede salvate si perdono aprendone o chiudendone una. Serve un file che c'è ma non si legge
    per 0,4 s (permessi, disco di rete): raro, e la 0.33 riscriveva tutto il file. Rompe una frase della guida (`:665`) e
    della scheda `settings.read`. Colonne e sezioni **S**, schede **M**.
24. **L'avviso di un `config.json` o di una cronologia dei messaggi rovinati sparisce in meno di mezzo secondo** (F3; W lo
    porta a minore): lo copre *Repository refreshed*. `app.rs:1404`, circa `:1960`; `config-rovinato-messaggio-coperto.png`.
    La scheda promette 15 secondi. La copia datata c'è, e il messaggio resta in *Git Console → Messages*. **S**: passare da
    `status_after_refresh`.
25. **`config.json.tmp` resta sul disco pieno** (E4). Core `config.rs:2474`; la scheda `settings.save` dice il contrario.
    Il file vero resta intatto. **S**.
26. **Un repository tolto in un'altra finestra e riaperto qui non torna fra i recenti né nella sua categoria** (E5). Core
    `config_merge.rs:308`. **S–M**.
27. **Un messaggio riscritto uguale dopo *Clear History* di un'altra finestra non è tenuto** (E6). Core
    `commit_message/history.rs:410`. **S**.
28. **Un `config.json` salvato con il BOM è letto come rovinato** (E7): impostazioni di partenza, con la copia datata. **S**.
29. **Su Linux un `config.json` di sola lettura è sostituito, e un collegamento simbolico diventa un file** (E8), contro la
    scheda `settings.save`. **S**.
30. **Un file importato può cambiare l'indirizzo dell'AI, spegnere la domanda prima di inviare e scegliere l'eseguibile
    di git, e la domanda dell'import non lo dice** (E3). Core `config.rs:2744`. Serve importare un file altrui. **S–M**
    (domanda D4).

### Git e test

31. ***Push Tag* non guarda i commit dei sottomoduli non pubblicati** (B6). Core `ops/tag.rs:253`; la guida dice *before any
    push*. Testo **S**, controllo **M**.
32. **LFS: il `.gitattributes` di una cartella vince su `.git/info/attributes`** (B7), al contrario di git. Core
    `ops/lfs.rs:296`. **S–M**.
33. ***Confirm Force Delete Branch* tiene il pulsante spento per minuti su un repository enorme senza commit-graph** (B4; W lo
    porta a minore). Core `ops/branch.rs:1111-1122`, `app/prompt_modal.rs:5135`. Sul kernel 2–6 minuti, con il commit-graph
    0,2 s; solo se i commit del ramo sono anche altrove. *Cancel* funziona. **Regressione** della fase 8. **S**: chiedere
    prima ai rami, e non cercare il tag.
34. **Il test `commit_reword__latin1_commits_are_written_again_in_utf8_as_git_rebase_writes_them` fallisce con git 2.39.5**
    (B8), nella sua preparazione (`reword_encodings.rs:165`). **S**.
35. **Il test `diff_file_view__e2e_a_file_closed_frees_its_text` fallisce a caso** (`e2e_tests/file_views.rs:447`): è il rosso
    della CI di `main` su Windows (*Suite e CI*). **S**: aspettare il thread dei colori.

### Documenti

36. **Frasi del CHANGELOG da correggere prima che diventino le note** (E9, E12, E14): riga 39 (il backtrace *only with
    `RUST_BACKTRACE=1`*) contraddice le righe 130-131; nomi vecchi alle righe 67, 96 e 277; le righe 47-49 dicono rifiutato
    solo l'Undo di un reset hard; i numeri del blame alle righe 65-66 non hanno una riga QA. **S**.
37. **README e guide per sviluppatori dicono che Actions è ferma** (E13): `README.md:354` e `:289-292`,
    `docs/ARCHITECTURE.md:779`, `docs/DEVELOPMENT.md:129` e `:322`. **S**.
38. **Specifica e architettura rimaste indietro** (E10, E15, E16): `docs/ARCHITECTURE.md:625`, `:767`, `:910`, `:986`;
    `docs/spec/quality.md:55`, `product.md:75`, `decisions.md:353`, `data.md:161`; tre messaggi della scheda `repo`; 31 dei
    34 riferimenti `file:riga` di `docs/spec` puntano a una riga cambiata. **S**.

## Domande per Matteo

- **D1. La 9b così com'è proposta?** **Sì, tutta (20/12/2026).** Il minimo, secondo me, sono i gruppi 1, 2 e 3 e il test della CI; i gruppi 4 e 5 sono
  tutti S e toccano promesse scritte. Consiglio la proposta intera.
- **D2. Il fetch automatico e i sottomoduli (I6, I7).** **Si fa: è nel gruppo 4 della proposta scelta.** La riga che chiude le due strade ha un costo: i commit dei
  sottomoduli non arrivano più in background, e nemmeno con il *Fetch* dopo, se il ramo del repository esterno era già
  aggiornato. Consiglio di farla: è un comando eseguito senza domanda. L'altra scelta è lasciare tutto alla voce di
  roadmap, e dirlo nei *Known issues*. La roadmap pubblica ha già una voce vicina (*Un repository annidato che diventa
  sottomodulo…*) con i passi per rifarla: la lascio com'è, ma conviene chiuderla presto.
- **D3. B2, che cosa si vede.** **Lo apre (Matteo, 20/12/2026).** Con un file già risolto sul disco, l'Output mostra il testo del disco, senza lati scelti,
  e *Save* lo tiene. Lo strumento deve aprirsi lo stesso da solo, o saltare il file e lasciarlo a *Mark resolved*?
  Consiglio di aprirlo: la guida dice *look at the result*.
- **D4. L'import e l'AI (minore 30).** **Aperta, non serve alla 9b.** Un file importato può cambiare indirizzo dell'AI ed eseguibile di git: la domanda
  deve nominarli, o restano quelli di qui? Consiglio di nominarli; non serve per questa release.

## Nota per la release: *Known issues* della 0.34.0

**Dopo la 9b (21/12/2026)**: tutta la proposta è entrata, B1 e B2 compresi; restano questi tre, il testo da mettere nelle
note così com'è:
- *Check Out Pull Request through `gh`, `glab` or `az`, and Update Submodule, do not check for a submodule's folder that the
  incoming commit replaces with a file: Git deletes the folder, with the work in it.*
- *In a sparse checkout, Undo of a mixed reset can be refused although there are no changes. Stash, then Undo.*
- *Open a repository that came as an archive or a copy only if you trust where it comes from: the question before opening
  does not find every command that a Fetch or a Pull can run in a nested repository.*

Se B1 o B2 non entrassero, andrebbero in cima:
- *In the merge tool, ↑ and ↓ discard picks that are not saved yet. Save first, or use the mouse wheel to scroll.*
- *A conflicted file already resolved in another editor, or by `rerere`, opens in the merge tool with side A picked, and Save
  replaces your resolution. Use Mark resolved instead.*

E, per ciò che si togliesse dalla 9b: I1 (*Save replaces a file changed by another program meanwhile*), I2 (*Opening again
the repository already open discards unsaved edits*), I3 (*Drop Stash goes by position: after a stash made in a terminal it
can drop another one; Find dropped stashes brings it back*), I8 (*Updating from 0.32 or older with OpenAI and no key, the
model must be typed again at every start*).

## Suite e CI

- **Linux** (`417e4fb1`, macchina libera, una volta): 3602 passati, 0 falliti, 51 ignorati.
- **Windows** (`win.sh test`, una volta, 42 minuti): 3488 passati, 0 falliti, 52 ignorati.
- **CI di `main`** su `417e4fb1` ([run 50594331314](https://github.com/MatteoDM/ctrlgit/actions/runs/50594331314)): **rossa**.
  macOS, Ubuntu e Lint passano; `windows-latest` ha un test fallito, `diff_file_view__e2e_a_file_closed_frees_its_text`
  (`file_views.rs:447`, `left: 1, right: 0`; 1617 passati).
  - **Causa, provata**: il thread che colora la sintassi (`syntax.rs`, `run_job`) tiene ancora il testo del file chiuso, e
    il test non lo aspetta. Qui passa 5 volte su 5; con quel thread rallentato di 300 ms fallisce con lo stesso messaggio.
  - È un fallimento solo, non due: ogni e2e gira in un processo figlio suo (`run_isolated!`), e il log ne stampa l'esito due
    volte.
  - **È un difetto del test, non dell'app**: il testo è lasciato quando quel lavoro finisce. È la stessa famiglia dei tre che
    la fase 8 ha corretto (`Driver::settle` che non aspettava le letture sui thread), con un thread che `settle` ancora non
    aspetta. Non l'ho corretto (minore 35), ed è nella proposta per la 9b: finché resta, la CI di Windows può tornare rossa.
- `docs/spec/check.sh`: *no problems*, 335 schede. Clippy e `fmt` non li ho rilanciati: nessun codice è cambiato dalla
  fase 8, e il Lint della CI passa.

## Percorsi nella finestra vera

Binario di debug di `417e4fb1`, impostazioni e repository usa e getta. Schermate scelte in
[`REVISIONE_MIRATA_0.34_schermate/`](REVISIONE_MIRATA_0.34_schermate/) (8 bit; quelle di Windows senza la barra delle
applicazioni); le altre e le tracce git fuori dal repository.

| N | Che cosa | Esito | Schermate |
| :--- | :--- | :--- | :--- |
| L1 | 600 sottomoduli | regge: 4 comandi git, grafo presente dopo circa 3 s; minore 20 | |
| L2 | *Trust This Repository?*, anche con la configurazione cambiata dopo | regge: niente gira prima della risposta | |
| L3 | Conflitti, *Mark resolved*, lato intero, rerere | **B2**, minore 4 | `b2-rerere-aperto` |
| L4 | Rebase con due fermate, *Skip*, *Abort*, `--continue` da terminale | regge; minori 6 e 22 | |
| L5 | Scelte non salvate: cambio scheda, chiusura della scheda e della finestra | regge: chiede | |
| L6 | Cherry-pick di tre commit con una fermata | commit, selezione e conteggio giusti; **I12**, minore 5 | `cherry-pick-pannello-sbagliato` |
| L7 | Tre finestre sulle stesse impostazioni | regge: niente si perde | |
| L8 | Export, import, `config.json` rovinato o illeggibile | regge il file; minori 23 e 24 | `config-rovinato-messaggio-coperto` |
| L9 | *Force Delete*, uno e più rami | regge il singolo (il comando detto riporta il ramo); minore 18 | |
| L10 | Stash nel grafo e *Drop* | menu giusto; **I3**, minore 14 | `drop-stash-domanda`, `drop-stash-resta-b` |
| L11 | Trascinamento e *Delete* di un intervallo sotto carico | regge: selezione e *Undo* giusti; minore 17 | `combine-commits-fuori` |
| L12 | Blame di 100.000 righe, dopo una modifica e un commit da terminale | regge: si rilegge e tiene la posizione; minore 16 | |
| L13 | File da 67,5 MB, immagini, BMP, ICO, TIFF, *Hex* | regge *Show Anyway*; minori 9 e 15 | `immagine-dopo-la-matita`, `numeri-di-riga` |
| L14 | Le 14 pagine di Settings a 1000x700, colori, LFS, portachiavi | regge | |
| L15 | Copie; push rifiutato con un tag; ramo trascinato sul remoto | regge: dice che il tag è partito | |
| L16 | Cambi rapidi di repository, schede chiuse a metà lavoro | regge; minore 21 | |
| L17 | Editor interno | **I4**; il resto regge | `ctrl-s-non-salva` |
| W1 | Windows: domanda di fiducia, poi apertura | regge: solo `git config` prima della risposta | `win-fiducia` |
| W2 | Windows: merge di tre file, *Save* e `Ctrl+S` | regge: si apre il file dopo | |
| W3 | Windows: file risolto a mano | **B2** | `win-b2-risolto-a-mano-aperto` |
| W4 | Windows: ↓ con una scelta fatta | **B1** | `win-b1-scelte-prima`, `win-b1-dopo-freccia-giu` |
| W5 | Windows: 600 sottomoduli | regge: grafo a schermo nello scatto a 3 s, 5 processi git | `win-600-sottomoduli` |
| W6 | Windows: *Force Delete* con e senza commit solo suoi | regge: dice 2 commit e il comando; o *only the branch's name goes* | `win-force-delete-lonely`, `win-force-delete-dup` |
| W7 | Windows: *Discard* con il file aperto in un altro programma | regge: rifiutato, niente scartato; messaggio tagliato (minore 22) | `win-discard-file-aperto` |
| W8 | Windows: blame lungo e file grande | regge: 100.000 righe fra 9 e 15 s (debug); oltre 50 MB chiede *Show Anyway* | |
| W9 | Windows: menu di uno stash nel grafo | regge: niente cherry-pick, revert, merge, rebase, reset | `win-menu-stash` |
| W10 | Windows: immagine, blame spento con il motivo, Settings | regge | |

## Non controllato

- **macOS**: solo i test della CI, nessuna finestra.
- **Windows**: dieci percorsi con un binario di debug; i tempi di I11 e del minore 33 non misurati lì; il seguito di B2 dopo *Save* lì (il file non riletto).
- **La 0.33 in esecuzione**: salvo dove è detto, il confronto è letto nel codice.
- **Servizi veri**: provider di AI, `gh`, `glab`, `az`, portachiavi con un token. Solo stub o niente.
- **Il blame di un file di 1,2 milioni di righe** fino in fondo: dopo 16–25 s leggeva ancora.
- **Solo letti, non riprodotti**: un errore nel thread della vista esadecimale (`inspector/hex_diff.rs:70`) che la lascerebbe
  in lettura; un thread di refresh che non parte; *Mark resolved anyway* dopo un cambio di passo da terminale; un commit
  e subito la chiusura della finestra; un `config.json.lock` di un altro utente.
- **Temi**: provati Dark+ e GitHub Light.
- **`--continue`, `am` e revert con git diversi da 2.56 e 2.39.5**: no.

## Test esplorativi

Fuori dal repository, nei worktree dei lettori (`.claude/worktrees/rr-0340-*`, staccati a `417e4fb1`) e in
`~/.cache/ctrlgit-review/rr-0340-*/`. Ogni test di un difetto fallisce sul codice di oggi; la 9b può partire da lì.

- Lettori: A `flows_a_{trust,normal,fuzz,status,fileplace}.rs`, `flows_x_a.rs`; B
  `flows_b_{undo,subpush,lfs,reword,autostash,stash,force_delete}.rs`; C `flows_x_c.rs`; D `flows_x_d.rs`; E `flows_e_config.rs`,
  `flows_e_docs.rs`, `flows_x_e.rs`.
- Contro-revisioni: X `flows_x_x.rs`, `flows_xx_x4.rs`; Y `flows_x_y.rs`, `flows_y_resolved_on_disk.rs`; V `flows_vv_trust.rs`,
  `flows_x_v.rs`; W `flows_ww_core.rs`, `flows_ww_sparse.rs`, `flows_x_w.rs`; Z
  `flows_zz_model.rs`, `flows_zz_migrations.rs`, `flows_x_z.rs`.
- F e G: nessun test; script di clic in `rr-0340-f/scripts/` e `rr-0340-g/scripts/`.

I worktree e le copie di build (`~/.cache/ctrlgit-wt/fase9*`, `rr-0340-*`) restano fino alla pulizia dopo la release.
