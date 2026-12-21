# Piano della 0.34: meno difetti

Stato: concluso il 21/12/2026 con la v0.34.0 (approvato da Matteo il 16/12/2026; Q4, Q5, Q5b e Q6 risposte il 18/12/2026). Parte da `main` a `35161536` (la v0.33.0 e la fase dei documenti
allineati).

**Perché.** La 0.33 doveva essere la candidata alla 1.0 ([`PROPOSTA_CRITERI_1_0.md`](PROPOSTA_CRITERI_1_0.md)), con
il periodo d'uso di 4 settimane subito dopo. Il 16/12/2026 Matteo ha deciso che non è ancora il momento: prima una
versione che riduca i difetti noti. Il percorso verso la 1.0 cambia così: **0.34 = meno difetti**, poi il periodo
d'uso (criterio 7) e la revisione completa (criterio 8).

**Dove stanno i difetti oggi** (16/12/2026):
- **66 schede *Differs***, dove il codice non mantiene ciò che la scheda promette: M1 9, M2 3, M3 14, M4 18, M5 17,
  M6 5 (le milestone di [`docs/spec/roadmap.md`](../spec/roadmap.md));
- i rischi RS1–RS15 di [`docs/spec/risks.md`](../spec/risks.md);
- le voci di [`docs/ROADMAP.md`](../ROADMAP.md) con difetti che non hanno una scheda: quelle del criterio 1 (perdita
  di dati), *Difetti del codice trovati dalla passata sui documenti*, *Correzioni della revisione mirata della 0.33*,
  il test del drop instabile su Windows, i sottomoduli che aprono lenti, e altre sparse nelle sezioni *Media
  priorità* e *Bassa priorità* (ogni fase sotto le nomina per titolo).

**L'ordine.** Prima ciò che fa perdere lavoro o impostazioni (criterio 1 della 1.0: fasi 1–3b), poi ciò che rompe
l'app (fase 4), poi ciò che la guida promette e il codice non fa (fase 5), poi la finestra che aspetta, cioè Windows
con l'antivirus e i repository grandi (fasi 6–7), infine i minori visibili (fase 8). **Non entrano funzionalità
nuove.** Restano fuori M4 e M5, che sono completezza della palette e non difetti, tranne una scheda di M5 che dice il
falso (`diff.hex-diff`, fase 8).

**Obiettivo misurabile.** Alla fine della 0.34:
- le schede *Differs* scendono **da 66 a 34**: restano le 18 di M4 e 16 di M5;
- da `risks.md` escono **RS1, RS2, RS3, RS4, RS5, RS9, RS11 e RS13**, e da RS14 le righe QA che ricevono un test
  (QA15–QA19 e QA48);
- **il criterio 1 della 1.0 non ha più voci aperte**: ognuna è corretta, oppure Matteo ha deciso che resta ed è
  scritta nei *Limiti noti* della guida, cioè detta prima all'utente;
- in roadmap si chiudono le voci nominate dalle fasi.

**Come si lavora** (come nella 0.33):
- una fase alla volta, ognuna in una sessione sua e in un worktree tagliato da `main` dopo il merge della fase prima;
- **ogni difetto corretto ha un test che fallisce sul codice di oggi e passa dopo**, con il nome della scheda
  (R11.1); il test si scrive e si vede fallire prima di correggere;
- una scheda esce da *Differs* solo quando **tutta** la sua riga **Differs** è tolta, comprese le mezze righe sulla
  palette o sulla guida (domanda D-C), o quando Matteo decide che il codice è giusto e la scheda cambia; l'indice si
  aggiorna (`catalog.py --index`); `check.sh` dice *no problems*;
- un cambiamento che si vede aggiorna nello stesso commit scheda, guida e `CHANGELOG.md` (R2.7, R2.9);
- una fase che cambia ciò che fa un'azione git segue la skill `git-semantics` e propone la regola a Matteo prima del
  codice;
- ogni fase ha una contro-revisione indipendente e lancia la suite completa sul nodo Linux e sul nodo Windows e
  clippy sui tre sistemi, una volta sola, sul codice finale (eccezione: la fase 8 ne chiede cinque su Windows per il
  test instabile);
- le fasi che toccano il thread della finestra (3, 4, 6a–6c, 7) danno i numeri prima e dopo (skill `performance`);
- niente si lascia fuori in silenzio: ciò che una fase non fa va chiesto a Matteo o scritto in `docs/ROADMAP.md`;
- il commit si fa sul sì di Matteo, nella sessione della fase; la regia fa il merge `--no-ff`, confronta l'albero e
  chiede il push.

## Fasi

| Fase | Che cosa | Taglia | Stato |
| :--- | :--- | :--- | :--- |
| 1 | Niente si perde, prima parte: Undo del reset, temi personalizzati, scelte del merge tool, *Stash Anyway*, il messaggio perso a un `edit` del rebase | M | fatta: 16/12/2026, le tre schede *Documented*, RS1 tolto, il minore 18 e il messaggio all'`edit` corretti, ognuno con il suo test |
| 1b | Niente si perde, seconda parte: i repository annidati (checkout sopra un gitlink, *Deinitialize* con un `.git` rotto, discard dentro un clone in stage, *Discard all* che dice "Nothing was discarded") | M | fatta: 16/12/2026, le quattro voci corrette, ognuna con il suo test; due voci nuove in roadmap (merge, pull, rebase, cherry-pick e bisect sopra un gitlink; il sottomodulo con un embedded che git non toglie) |
| 1c | Niente si perde, terza parte: il generatore di invarianti (classi 4 e 5, "and N more", molti casi), i minori dell'autostash, il resolve-undo, l'Hard Reset su Windows | M–L | fatta: 16/12/2026, classi 4 e 5 e "and N more" corrette (test fissi, fuori da `KNOWN`), minori 7 e 8 della 0.31 e 5 della 0.30.1 chiusi con un test, l'Hard Reset e i discard su Windows rifiutano un file tenuto aperto (QA8 con test); `KNOWN` tiene la classe 3 e l'elenco dell'app; 24 000 casi su Linux sul codice finale (solo la classe 3 nota, 8 volte, e la classe nuova, 1 volta); i 24 000 su Windows rimandati da Matteo (voce in roadmap); una voce nuova in roadmap (la classe *Discarded the other changes*) |
| 1d | La CI di GitHub verde: i 16 test che falliscono sui runner (macOS, Windows, Linux), divisi in 5 gruppi | S–M | fatta: 16/12/2026, cause verificate: 1) la manutenzione automatica di git dopo i commit della preparazione (trace2 di ogni processo: CtrlGit non lancia git nell'annidato), spenta negli helper dei test e nei bare che ricevono push; 2) B non canonico nel test (l'app apre B, l'ipotesi della fiducia era sbagliata); 3) tasti scritti a mano nei test, ora da `keys.rs`; 4) il filtro LFS sta nella configurazione **di sistema** dei runner (`git lfs install --system`), quindi il figlio dei test e2e legge solo il `.gitconfig` dell'area (`GIT_CONFIG_GLOBAL`) e niente di sistema (`GIT_CONFIG_NOSYSTEM`); il resto di RS13 (i comandi di CtrlGit nei test di `ctrlgit-core`) resta nella 3b; 5) causa nell'app, decisa con Matteo: su macOS `realpath` rifiuta oltre 1024 caratteri e la domanda di fiducia tagliava dove lavora git, ora `trust.rs` segue il percorso una parte alla volta come git (una cache per nome e al più 4096 nomi cercati), con un test; due voci nuove in roadmap (*Next Match (Enter)* su macOS; un `core.worktree` relativo risolto a testo su Windows, dalla contro-revisione); la CI sul ramo la conferma la regia |
| 2 | M1: messaggi falsi e bersagli sbagliati delle schede (stash in conflitto, commit persi, cherry-pick, `pushurl`, archivio, il test di `tag.delete-remote`) | M | fatta: 17/12/2026, le cinque schede *Documented*, ognuna con i suoi test che falliscono prima, e `tag.delete-remote` col suo; *Git: Edit Remote URL…* nella palette e la sezione dell'archivio nella guida (D-C); RS9 tolto, RS2 tiene solo `settings.import` e passa a M2; M1 chiusa; una voce nuova in roadmap (*Edit Remote URL e un `pushInsteadOf`*) |
| 2b | Bersagli sbagliati senza scheda: lo stato che sopravvive al cambio di repository (cursore della sidebar, bisect, il *Save* in coda e tre messaggi), *Cancel* che non ferma un lato in coda, i nomi ambigui ramo/tag, il drop di un ramo tenuto da un altro worktree, `.gitmodules` letto dalla working tree prima del push | M–L | fatta: 18/12/2026, le cinque voci di roadmap chiuse (minori 14 e 21, i 9 nomi ambigui, tutta la voce di `--update-refs`, il `.gitmodules` del commit spinto) e i sei casi del cambio di repository, ognuno con un test che fallisce prima (i sei con un e2e A → cambio → B, in `e2e_tests/switched.rs`); nel registro di `repo_windows.rs` la frase generica è tolta, ogni gruppo di campi dice il suo perché e il cursore della sidebar è fra ciò che il cambio azzera; una voce nuova in roadmap (i nomi oscurati da altri `refs/<x>` in *Compare*, più una nota sulle pieghe di *Compare*); i quattro stati che parlano del repository sbagliato, trovati dalla verifica del registro, sono la fase 2c |
| 2c | Lo stato che resta dal repository precedente, i casi trovati dalla verifica del registro nella 2b: il fetch in background di A che fa B occupato (`auto_fetch_running`), lo spinner del blame che non finisce in B (`diff_blame_source`), l'ultima frase di A nella barra di B (`status_message`), i job di A che tengono aperto il merge tool di B (`local_jobs_pending`), i commit di un cherry-pick di A selezionati in ritardo (`picked_commits`) | S–M | fatta: 18/12/2026, i cinque casi corretti, ognuno con un e2e A → cambio → B in `e2e_tests/switched.rs` che fallisce prima: il fetch porta la sua radice, la fonte del blame si azzera, la frase della barra di A è ridetta nominando A (una frase che nomina già il suo repository non è nominata di nuovo), i job contati per radice, i commit di un cherry-pick selezionati solo sopra la selezione da cui è partito (anche al ritorno, mai dopo); nel registro di `repo_windows.rs` il gruppo a parte non c'è più; dalla contro-revisione anche `half_done_due` non più azzerato dalla fine di un lavoro di un altro repository, il Performance Report che non parte durante un fetch di qualsiasi repository, un cherry-pick ricordato per repository; una voce nuova in roadmap (il fallimento del fetch di un repository non mostrato) |
| 3 | M2, prima parte: `config.json` letto e salvato senza perdite (Q4, Q5, Q5b) | M | fatta: 18/12/2026, `settings.read` e `settings.save` *Documented* (D28, D29); ogni salvataggio rilegge il file sotto un lock fra processi e fa un merge a tre (liste voce per voce, chiavi della finestra di chi salva); un file che c'è ma non si legge è riletto 5 volte e poi mai scritto, uscita compresa, con la barra *Settings are not being saved*, **Retry**, **Show in Folder** e il comando della palette; backup datati, i 10 più recenti; i valori di una versione più nuova riscritti com'erano; niente più scrittura sul posto quando il rename fallisce; gli errori dei salvataggi detti nella barra di stato; il cursore salva al rilascio (prima 26 salvataggi in un trascinamento, dopo 1: Linux, e Windows dove il trascinamento intero passa da 74,2 a 43,9 ms); i due criteri d'uscita di M2 su `config.json` con i loro test, che falliscono senza la correzione; RS3 tiene solo `commit-messages.json`, il cursore esce da RS4, T12 mitigato; tre contro-revisioni, 16 punti corretti (7, 6 e 3), quelli di comportamento con un test; una voce nuova in roadmap (ciò che la fase lascia fuori su `config.json`) |
| 3b | M2, seconda parte: l'import, `ctrlgit.ai` letto a metà, `commit-messages.json` (Q6), i test isolati (RS13) | M | fatta: 18/12/2026, `settings.import` *Documented*: chiede in fondo a Settings, copia `config.json` in un backup datato (senza copia non importa), tiene ciò che *Reset Defaults* tiene e aggiunge dal file solo ciò che manca, mai un token; *Preferences: Import Settings…* nella palette; `ctrlgit.ai` letto campo per campo (un `enabled`, `provider` o `endpoint` illeggibile tiene l'AI spenta); `commit-messages.json` alla versione 2 con il test sul file registrato dalla 0.33, copie datate, taglio invece della sostituzione, lock e merge per repository fra istanze, *Clear History* che vale anche per i messaggi dell'altra finestra (D30, era Q6); la lista del portachiavi riletta prima di scriverla; i test di `ctrlgit-core` senza la configurazione git di chi li lancia (`src/test_isolation.rs` prima di `main`) e l'helper unico del flag `inproc`; `CTRLGIT_CONFIG_DIR` con un servizio del portachiavi suo; RS2, RS3 e RS13 tolti, M2 chiusa; `inproc_setting` senza causa provata (40 giri sotto carico passati, resta la regola delle tre suite); una contro-revisione, 9 punti: 3 di comportamento corretti con un test (l'AI con un provider illeggibile, *Clear History* fra finestre, la cartella dei test in `/tmp` condivisa), 5 di documenti corretti, 2 nella voce nuova in roadmap (il lock della lista del portachiavi, la lettura all'avvio; con ciò che la fase 3b lascia fuori) |
| 4 | Ciò che rompe l'app: crash log senza backtrace, worktree con `-z`, thread senza `run_caught`, immagini, reword a metà operazione | M | fatta: 18/12/2026, i sei punti corretti, ognuno con il suo test che fallisce prima: il crash log con il backtrace anche senza `RUST_BACKTRACE` (QA48 con test, fuori da RS14), le worktree con `-z` da git 2.36 (provato con 2.56 e 2.35.8), i due thread con `run_caught` e in più il thread del visore delle immagini, BMP, ICO e TIFF accesi (D-A, +713 KiB), il reword dell'ultimo commit solo a un `edit` (D-B), il reword di un commit vecchio scritto in UTF-8 come `git rebase` (byte per byte); i testi e i colori della voce restano alla fase 8, `⌘H` con la voce C6. Contro-revisione: un secondo reword a un `edit` dopo un amend era rifiutato (corretto, con test), gli avatar dalla rete decodificavano anche BMP/ICO/TIFF (tornati ai quattro formati, con test), il CRLF del vecchio formato delle worktree (corretto); tre punti minori scritti in roadmap. Verify: suite Linux 3456 passati, 1 fallito (`tests/crash_log.rs` senza `mod common;`), Windows 3347 passati, 2 falliti (lo stesso e `worktree_list` col prefisso `\\?\`): corretti, i tre binari verdi su Linux e su Windows; clippy Linux, Windows e macOS in cross, fmt, `check.sh` puliti |
| 4b | I quattro test instabili della CI (run `50316049401`): `status_choice`, il discard con il cestino, le pull request spente a metà lettura, il drag and drop su macOS | S | fatta: 18/12/2026, due cause provate e corrette, due test non riprodotti resi diagnostici (decisione di Matteo): se falliscono di nuovo, dicono chi ha avviato la lettura in più; tentativi e ipotesi in roadmap. `status_choice`: un difetto dell'app, le voci della console numerate prima del lock del log, così una voce di un altro thread con un id più basso entrava dopo il segno del test (riprodotto 20 su 20 con ritardi iniettati, 0 su 20 dopo); ora numerate sotto il lock (`join_log`), con il test `app_git_console__entries_are_kept_in_the_order_of_their_ids` su un log suo, che fallisce 5 su 5 senza la correzione. Discard: il test finiva mentre il job (prima il cestino, poi `git restore` che scrive `.git/index.lock`) girava ancora (20 su 20 con il job pendente, 11 con il lock); i tre test di `changes.rs` ora aspettano il job e il suo refresh (20 su 20 puliti). Pull request e drag and drop: non riprodotti (tentativi e ipotesi in roadmap). La 3b non li ha resi più fragili: test e codice sono di prima. Trovato in più un terzo test instabile (`submodules.rs`), in roadmap con la classe dei test che finiscono con un job ancora in corso e un commento fuori posto in `inproc.rs`. Contro-revisione: il test nuovo riempiva il log condiviso da 120 voci (ora su un log suo), l'allow del lint era su un singolo test (spostato sul `mod tests`, R11.1); la suite Linux aveva un fallito, `working_tree_rewrites` che non riconosceva più il modulo di test di `exec.rs` (corretto). Verify: suite Linux 3458 passati, 0 falliti, 46 ignorati; Windows 3350 passati, 0 falliti, 47 ignorati; sotto carico su Windows, due copie in parallelo, `status_choice` 50 giri, `git::exec` 50, i 42 test discard 24, nessun fallimento; clippy Linux, Windows e macOS in cross, fmt, `check.sh` puliti; macOS solo sulla CI dopo il push. Poi, su richiesta di Matteo, i due test non riprodotti resi diagnostici (`ctrlgit-ui/src/test_trace.rs`, solo nei test, con due test suoi): messaggi provati facendo fallire apposta le asserzioni, i due test 60 giri in quattro copie parallele senza fallimenti su Linux, una volta su Windows. Contro-revisione: i simboli letti per ogni nota rallentavano i test (ora solo per il messaggio), l'errore di una risposta, la storia riletta e le pagine scartate senza nota, il motivo che restava a un'altra lettura: corretti. `ctrlgit-ui --lib` sul codice finale: Linux 1559 passati, 0 falliti, 12 ignorati; Windows 1537 passati, 0 falliti, 12 ignorati; un giro Windows precedente (simboli letti subito) aveva un fallito estraneo alle note, `stop_view::operation_panel__a_rebase_stopped_at_an_edit_or_a_break_says_no_conflict`, scritto in roadmap; clippy Linux, Windows e macOS in cross, fmt, `check.sh` puliti |
| 5 | M6: la guida dice il vero (5 schede: per ognuna si sceglie se cambia il codice o la guida) | S–M | fatta: 18/12/2026, cambia il codice per quattro schede (`Esc` in modifica da Compare, `Ctrl+S` nel merge tool, la storia delle righe nella vista del file di un commit, la lista *Files* riletta quando cambia l'indice) e il testo di Settings per i fine riga dell'editor; RS11 tolto, M6 chiusa |
| 6a | M3, prima parte: il conteggio per thread; le letture di `git config` e del disco di Settings, apertura, storia (il kernel fino in fondo: ISO-8859-1, righe più leggere), AI | M–L | fatta: 18/12/2026. Il conteggio per thread in `git/exec.rs` (`take_window_thread_work`: i processi git, e le letture del disco di `inproc::open` e di `find_cli_binary`); `settings.open`, `settings.autocrlf`, `repo.open`, `graph.load-more`, `ai.commit-message` e anche `rebase.update-refs` e la parte di Settings di `submodule.push-first` (decisione di Matteo, 18/12: un solo percorso per le tre schede di Settings) senza git sul thread della finestra, *Documented*, con sei test in `e2e_tests/window_thread.rs` che falliscono sul codice di prima. La storia del kernel fino all'ultima riga: **1 510 633 righe in 279 s**, 1,67 GB vivi alla fine, picco 3,26 GB, un fotogramma da 109 ms (prima: ferma a 1 464 729 dopo 600 s); un milione di righe 1 286 MB (prima 1 379); i 300 000 della navigazione e `bench_history_pages` (700 459 righe, 2 letture complete, 23,6 s; prima 23,4) uguali entro il rumore. QA12 col numero, QA9 con le fixture Latin-1, RS4 ridotto, la regola nuova *A commit's text* nella skill `git-semantics` e nell'audit (61). Decisioni del 18/12: `--encoding=UTF-8` su tutte le letture di testo dei commit con git (Matteo), non su quelle che lo riscrivono a git (`operation.rs:749`), che confrontano testo letto allo stesso modo (`operation.rs:1141`, `interactive_rebase.rs:625`) o leggono un soggetto ASCII interno (`stash.rs:531`, `patch.rs:553`, la firma in `inproc.rs`); *Sign* della casella del commit segue la lettura dell'identità di ogni refresh (una lettura fallita lo spegne finché non torna: senza un clic, `-S` non si passa comunque); la scritta *Preparing a commit message with AI...* mentre si cerca la CLI; il test della lettura in-process fallita per altro usa un file `grafts`; `git_subject` taglia solo gli spazi ASCII come git; l'interner dei nomi (`Names`) sta in `HistoryWalk`, mai statico, la sua crescita dopo la prima pagina tenuta non è contata nel limite di 8 MB (al più circa 4 MB sul kernel, detto nel codice). La contro-revisione ha trovato: tre righe non formattate, una lettura di Settings partita prima di una scrittura che mostrava il valore vecchio (corretto con un contatore delle scritture e il test `settings_autocrlf__e2e_a_read_from_before_a_write_is_not_shown_after_it`), un numero del CHANGELOG senza riga QA, la scheda `sync.push-refused` non aggiornata, un commento spostato, `rewritten_here` che chiedeva a git prima di guardare gli autori letti in-process: tutto corretto. Verifica: suite Linux 3 485 passati, 0 falliti; suite Windows 3 376 passati e 1 fallito, `graph_ref_labels__with_the_commit_menu_open_a_second_cut_label_opens_once_and_stays` (la risposta di `tool_probe` per lo strumento di diff del menu arrivata dopo il `settle` finale, sotto l'antivirus): il test ora aspetta `tool_probe::settle()` come gli altri che usano quel probe (decisione di Matteo, 18/12), i 6 test dei menu verdi su Windows e Linux; clippy pulito su Linux, Windows e in cross per macOS. Fuori, in roadmap (M3): la prima ricerca delle CLI dell'AI dalla pagina di Settings e da *Auto-resolve with AI*, e del `git` di sistema, ancora sul thread della finestra (una per processo); le 6 riletture complete del kernel restano a F1 |
| 6b | M3, seconda parte: i `git add` dei conflitti in coda, rerere, pannello dell'operazione, `update-refs`, push dei sottomoduli | M | fatta: 19/12/2026. `conflict.save`, `conflict.mark-resolved`, `conflict.open-in-merge-tool`, `conflict.rerere-run`, `operation.panel` e `submodule.push-first` *Documented* (`rebase.update-refs` e la parte di Settings dei sottomoduli già con la 6a): zero processi git e zero letture contate sul thread della finestra per ogni azione, con i test di `e2e_tests/window_thread.rs`. Decisioni di Matteo del 19/12: mentre *Save* o una versione tenuta gira, il merge tool resta sul file in sola lettura e il conflitto seguente si apre alla fine (se git rifiuta, il file resta aperto con le scelte); *Mark resolved* e la chiusura dello strumento esterno si accodano come *Stage*; tutte le aperture di un conflitto leggono su un thread (`app/conflict_opening.rs`) e non riportano indietro chi è andato altrove; il push controlla ogni gitlink che i commit spinti cambiano, anche di un sottomodulo aggiunto e poi tolto. Numeri (`bench_conflict_writes`, mediane di tre giri, quanto si ferma la finestra prima → dopo): Windows *Save* 71–77 → 2,7–2,9 ms, *Mark resolved* 65–66 → 2,0–2,6, strumento esterno 68 → 1,8–2,7, apertura di un conflitto 5,7–6,4 → 1,1–1,6, *Mark resolved* col pannello e 2 000 risoluzioni registrate 77–78 → 2,0–2,6; Linux 6,1–6,3 → 1,9, 4,5–4,6 → 1,0–1,1, 5,2–5,3 → 1,1, 1,3 → 0,8, 5,0–5,2 → 1,0–1,1. Il prezzo del thread: il risultato sullo schermo arriva 2–3 ms dopo su Linux (un conflitto aperto 1,3 → 4,1 ms) e su Windows 2–5 ms dopo per l'apertura, 9–17 per *Mark resolved*; col pannello e le 2 000 risoluzioni arriva prima (218 → 147–150 ms). Il controllo dei sottomoduli sul kernel, sul thread del push: 70, 235 e 1 999 commit in 82, 102 e 480 ms. Contro-revisione (due, più una sulle correzioni), tutto corretto con un test che fallisce senza la correzione: un *Save* o un *Mark resolved* in coda dietro uno *Skip* risolveva, senza che nessuno lo avesse visto, il conflitto del passo dopo (ora si confrontano le voci dell'indice e il passo, per `git am` il numero della patch, che il pannello prima non diceva); il conflitto del passo prima restava aperto; la fine di un lavoro scavalcava il conflitto appena cliccato o riportava su uno lasciato; un file risolto mentre lo si leggeva restava aperto; un file in coda si poteva modificare; un clic sul file che si stava salvando ne perdeva le scelte; in un clone *Treeless* il controllo del push scaricava gli alberi un commit alla volta; `.gitmodules` assente sul disco; sette punti dei documenti. Regola nuova nella skill `git-semantics` e nell'audit (62 e 63). Fuori, in roadmap (M3): la memoria del controllo dei sottomoduli con migliaia di commit (620 MB con 9 166 sul kernel), il clone *Treeless* con sottomoduli, i percorsi non UTF-8 o con `:`. Verifica: suite Linux 3 516 passati, 1 fallito, 47 ignorati; Windows 3 408 passati, 1 fallito, 48 ignorati: lo stesso su entrambi, `dialog_actions_root` (*Mark resolved anyway* leggeva il passo del repository mostrato e non di quello del dialogo; protetto da una condizione, ora riceve la radice); corretto. Ripetendo su Windows i test dei conflitti, `e2e_leaving_a_repository_with_unsaved_merge_tool_picks_asks_first` è fallito: non aspettava la lettura, ora su un thread. Rallentandola apposta di 400 ms sono usciti quattro test: tre con la stessa attesa mancante, corretti, e un difetto (annullato il rebase in un terminale mentre il file si leggeva, *Could not open conflict* copriva il messaggio), corretto con un test. Sul codice finale, con `ctrlgit-core` invariato dalle suite complete, tutto `ctrlgit-ui`: Linux 1 620 passati, 0 falliti, 13 ignorati; Windows 1 598 passati, 0 falliti, 13 ignorati; clippy pulito su Linux, Windows e in cross per macOS, fmt, `check.sh` puliti; macOS solo sulla CI dopo il push |
| 6c | M3, terza parte: il blame (tutta la scheda), la vista di un file, gli attributi di LFS, i budget | M | fatta: 19/12/2026. `history.blame` e `diff.file-view` *Documented*, RS4 e RS5 tolti, M3 chiusa: zero processi git e zero letture contate sul thread della finestra per ogni azione, con i test di `e2e_tests/file_views.rs` e `e2e_tests/budgets.rs`. Decisioni di Matteo del 19/12: la riga di Settings è *Show the blame button* (il blame in linea non c'era; la chiave non cambia); mentre si legge, la vista è pronta e dice *Reading the file…* o *Reading the blame…* al centro, solo dopo 150 ms; un blame che non si può fare dice perché al suo posto e resta acceso per il file dopo; oltre 50 MB un file si apre con *Show Anyway*, come un diff; dopo un refresh il blame si rilegge da solo se il file o `HEAD` è cambiato; *View: Toggle Git Blame* nella palette, senza scorciatoia; le voci di Git LFS di un menu arrivano appena si sanno; i residui della 6a (la CLI dell'AI in Settings e per i conflitti, il `git` di sistema) qui, i tre punti dei sottomoduli della 6b in roadmap. Numeri (`bench_file_views`, mediane di tre giri, quanto si ferma la finestra prima → dopo): Windows un file di 100 000 righe 15,9 → 8,9 ms, di 45 MB 98 → 48,5, uno cancellato dal disco 57 → 1,1, il menu LFS di un file su 100 000 31,6 → 0,1; un frame del blame di 100 000 righe 818 → 0,7 ms (scorrendo 813 → 1,4), memoria 1,6 GB → 63 MB; Linux 9,1 → 6,4 ms, 65 → 39,5, 3,7 → 0,8, 20,4 → 0,1, 692 → 0,5 (691 → 1,1), 1,6 GB → 63 MB. Quello che resta sulla finestra è l'impaginazione del testo. Il prezzo del thread: il testo arriva 1–2 ms dopo (Windows, file breve 1,5 → 3,1 ms; 100 000 righe 16,7 → 17,6). Budget (`bench_budgets` e `bench_status`, che falliscono se uno è superato; 100 000 file), Linux / Windows: QA15 0,8 / 1,1–1,4 ms su 4; QA16 132–135 ms / 332–344 ms su 3 s; QA17 0,78–0,79 / 1,01–1,08 × `git status` su 1,2; QA18 1,8 / 2,5 ms su 50; QA19 la finestra si ferma al più 10 / 32 ms su 100. La riga QA19 chiedeva anche il risultato entro 100 ms: vale per il diff (7 ms), non per uno *Stage* (0,15–0,17 s su Linux, 0,35 su Windows, quasi tutto di git) e ora lo dice. Contro-revisione (due, più una sulle correzioni), tutto corretto con un test che fallisce senza la correzione: i conflitti preparati per un'AI andavano a un'altra scelta nel frattempo in Settings, senza la ricerca dei segreti; un blame fallito non si ritentava, e quello di un file appena messo in stage restava *not committed*; il testo di un file chiuso restava in memoria; il salvataggio da un diff rileggeva il file sbagliato nella vista dietro; *Show Anyway* lasciato a metà restava su *Reading the file…*; il blame di un'immagine o di un file binario si rifaceva a ogni refresh; la pagina Git LFS aspettava il server del repository lasciato; *Auto-resolve with AI* poteva finire in silenzio. Fuori, in roadmap: le letture piccole rimaste, la fila unica delle ricerche dei programmi, le voci LFS che spostano il menu, l'*Unstage* di un file su Windows con 100 000 file (2,2 s di `git reset`). Provata nella finestra vera su Linux. Verifica: suite Linux 3 545 passati, 0 falliti, 49 ignorati; Windows 3 437 passati, 0 falliti, 50 ignorati; clippy Linux, Windows e macOS (da Linux), fmt e `check.sh` puliti. |
| 7 | I repository con centinaia di sottomoduli: l'apertura e le scansioni a ogni refresh | M | fatta: 19/12/2026. Con 600 sottomoduli il grafo è a schermo entro 3 s sul nodo Windows (QA66, `bench_open_submodules`) e i processi git dell'apertura non crescono con i sottomoduli: Windows **28,5–28,9 → 1,8–1,9 s, 1 804 → 4 processi**; quando si guardano anche i file dentro i sottomoduli 29,2–30,1 → 2,5–2,6 s (3,2 la prima volta); 20 sottomoduli 1,15–1,23 → 0,33–0,35 s; Linux 0,90–0,93 → 0,27–0,29 s, 1 802 → 3 processi. Refresh senza cambiamenti su Windows 2,2 s → 262–263 ms e nessun processo; con 300 sottomoduli e 200 000 modifiche, su Linux, 739–749 → 565–572 ms: l'elenco delle modifiche non si ripassa più per ogni sottomodulo. Il controllo di fiducia resta prima di ogni git nel sottomodulo e legge le impostazioni di tutti insieme (`trust_batch.rs`; Windows 9,5–9,6 → 0,73–0,77 s); avanti e indietro, i gitlink e il lavoro dentro si leggono in process, al più 8 thread (`worker_pool.rs`). Le prove sono contatori (`tests/many_submodules.rs`, `budgets.rs`), che falliscono sul codice di prima. Le due voci di roadmap chiuse, audit 64. Contro-revisione (una, più tre sulle correzioni), tutto corretto, i comportamenti con un test che fallisce senza la correzione: un sottomodulo ostile nascondeva il suo comando al controllo con un `[include]` di `/dev/stdout` (89 volte su 100), o con un `.git` che è un link a `/proc/self/cwd`; un sottomodulo su un ramo simbolico spostato non era elencato, e altri erano elencati dove git non elenca niente (id nulli, nomi rifiutati, configurazioni che git non legge); una cartella Git rimasta che punta fuori dal repository non chiedeva più; il controllo non finiva mai con un `.gitmodules` che è un link all'uscita di git; su una cartella di rete di Windows ogni sottomodulo sarebbe tornato ad avere un git suo (trovato leggendo, il test è sulle stringhe, non su una cartella di rete vera). Una voce nuova in roadmap: un `.git` che passa per `/proc/self/cwd`, riprodotto, c'era già prima. Verify: suite Linux 3562 passati, 0 falliti, 51 ignorati; Windows 3452 passati, 0 falliti, 52 ignorati (un primo avvio si è fermato alla compilazione, nessun test eseguito: errore interno di `rustc` sull'eseguibile `ctrlgit`, passato cancellando i file compilati di quel crate); clippy Linux, Windows sul nodo e in cross, macOS in cross, fmt, `check.sh` puliti; macOS solo sulla CI dopo il push |
| 8 | I minori: della revisione mirata della 0.33, lasciati dalla 10b e 10c, testi e colori, la selezione dopo un drop sotto carico, `diff.hex-diff` | L | fatta: 19/12/2026. `diff.hex-diff` *Documented* (il comando è spento su un'immagine, con il motivo: le schede che differiscono restano 34, tutte M4 e M5); i minori 4, 6, 8, 9, 10, 12, 13, 23 e 26 della revisione della 0.33, i *Fuori dal diff*, i lasciati della 10b, i due residui della 10c e i difetti trovati dalla passata sui documenti, ognuno con un test che fallisce senza la correzione; le 12 proposte della sessione, tutte sì da Matteo. **La selezione dopo un drop** era un difetto dell'app: un refresh a metà del rebase diventava il "prima" di quello dopo; ora si segue dallo stato di prima dell'operazione (`refresh::FollowFrom`), e lo stesso vale per la selezione dopo un commit. Cinque suite intere sul nodo Windows (19 e 20/12/2026, le ultime tre sul codice definitivo) senza questo fallimento né altri: 3481, 3487 e tre volte 3488 passati. I due test della CI macOS e quello del blame della CI Windows erano difetti dei test (un "prima" letto dopo il clic; letture su thread che `Driver::settle` non aspettava), riprodotti qui con ritardi artificiali. CI verde sui tre sistemi sul codice definitivo (PR 19 in bozza, run 50548511027), con quei tre test passati. Contro-revisione (due lettori, poi altre cinque passate sulle correzioni), tutto corretto con test: altri modi di nascondere un comando dietro `/proc` (un link `./x`, un solo hook, `remotes/`, un sottomodulo, la risposta ricordata per un'altra cartella), la ricerca dei pattern di LFS che scaricava in un clone parziale, *Untrack* di un pattern tra virgolette che non faceva niente, il force delete di un branch con un altro nome simbolico o con un `HEAD` staccato; `commondir` e `core.worktree` attraverso `/proc`, un `include` dietro un link; una regressione della seconda passata (un commit scelto durante un rebase fermo non era seguito nella sua nuova versione). La terza passata ha trovato: ciò che un checkout può cambiare dopo la domanda di fiducia (un link della cartella Git, o `.git` stesso, verso l'albero di lavoro o verso niente; ogni `include.path` del repository), la stessa selezione con più commit scelti, tre casi minori di Git LFS. Le ultime due hanno trovato errori delle correzioni stesse: l'eccezione per i cloni bare con le worktree accanto, troppo larga, e falsi allarmi sugli stessi cloni. Corretti, ognuno con il suo test. Il controllo di fiducia con 600 sottomoduli: su Linux (release) da 70 a 59 ms, su Windows (debug) da 0,68 a 0,85 s, circa 0,3 ms in più per sottomodulo. Tre voci nuove in roadmap: il punto di uno stash trascinato su un commit, i pattern di LFS dati da una macro, un repository annidato che diventa sottomodulo su un altro ramo. Verify: Linux 3602 passati, 0 falliti, 51 ignorati; Windows 3488, 0, 52; CI macOS 3583, 0, 51; clippy Linux, Windows e macOS senza avvisi, fmt e `check.sh` a posto. |
| 9 | La revisione mirata `v0.33.0..main`, le correzioni scelte (9b), poi la release | M | revisione fatta: 20/12/2026, [`REVISIONE_MIRATA_0.34.md`](REVISIONE_MIRATA_0.34.md) sul diff `v0.33.0..417e4fb1`: cinque lettori, 27 percorsi nella finestra vera (10 su Windows), cinque contro-revisioni. **2 bloccanti, 12 importanti, 38 minori**. I bloccanti c'erano già nella 0.33 e sono nello strumento di merge: ↓ e ↑ buttano le scelte non salvate (B1); un file già risolto sul disco si apre con A scelto e *Save* ci scrive sopra (B2). Regressioni fra gli importanti: il modello di OpenAI da una 0.32 (I8), l'Undo di un reset misto (I9), centinaia di `git diff` in uno sparse checkout (I11), il pannello dopo un cherry-pick (I12). Suite: Linux 3602 passati, Windows 3488, 0 falliti; la CI di `main` è rossa su Windows per un difetto di un test, con la causa provata (minore 35). **Da fare**: la 9b, tutta la proposta del documento (scelta di Matteo, 20/12/2026; per B2, D3: lo strumento di merge si apre sul file già risolto e mostra il testo del disco, senza lati scelti); poi `/release`. **9b fatta: 21/12/2026**, tutta la proposta, ognuno con un test che fallisce senza la correzione (provato togliendo la correzione e rimettendola). Decisioni di Matteo del 20/12: B2 con la riga che dice da dove viene l'Output; I1 con il dialogo a tre (*Cancel*, *Overwrite*, *Reload from Disk*); I3 trovando lo stash per il suo commit; minori 14, 21 e I2 come proposti. Decisioni della sessione: il minore 21 dice l'esito con *(in <nome>)* invece dell'esempio *Staged 3 file(s) in views*; il messaggio delle scelte non salvate è più corto (*Your picks for '<file>' are not saved: save them, or close the merge tool to drop them*) perché nella finestra vera su Windows era tagliato, e ha tre quarti della barra; I5 solo per *Branch from Stash*, *Check Out Pull Request* e *Update Submodule* restano nelle *Known issues*; il fetch automatico ha `-c fetch.recurseSubmodules=false`, senza processi in più. I11: un solo `git diff` invece di uno ogni poche centinaia di nomi (4 → 1 su 2000 file fuori dal cono; su 100 000 file misurati 359 → 17 processi). B1 e B2 riprovati su Windows nella build finale (`REVISIONE_MIRATA_0.34_schermate/9b-*`). Contro-revisione: 1 importante (I11 senza `--`, un ramo che si chiama come una cartella) e 9 minori, corretti con un test ciascuno (selezione automatica col filtro del grafo, *Edit File*, Save dopo un `git add` rifiutato, *Drop Stash* della palette per commit, `conflict-marker-size`, link in un repository SHA-256, avvisi dell'avvio durante il controllo di fiducia, messaggio *git -c exited*); seconda revisione: nessun bloccante né importante; la suite ha trovato due violazioni delle regole del codice (il cestino di *Overwrite* fuori dalla guardia, le risposte dei dialoghi sul repository mostrato), corrette; terza revisione: 1 importante (la risposta a *File Changed on Disk* ferma fuori dalla scheda Graph), corretta con un test; quarta: nessun bloccante né importante. Le note minori rimaste sono nella roadmap (*Note minori delle due contro-revisioni della 9b*). Verifica sul codice finale: Linux 3644 passati, 0 falliti, 51 ignorati; Windows 3528 passati, 0 falliti, 52 ignorati; clippy pulito su Linux, Windows e macOS (incrociato); `cargo fmt --check` pulito; `docs/spec/check.sh` *no problems*. *Known issues* aggiornate in fondo a [`REVISIONE_MIRATA_0.34.md`](REVISIONE_MIRATA_0.34.md). Commit `ed1fef86`, in `main` con la 9 (`79b56b38`); CI di `main` verde sui tre sistemi. **Release fatta: 21/12/2026**, v0.34.0 (`b84078ea`), pacchetti Linux e Windows costruiti in locale (`release`, *Release without Actions*). Le due prove manuali della CI (`50782036004` sul commit della release, `50804198445` su `3b8e54a0`, con la prima correzione del `.dmg`): test verdi, 11 pacchetti su 12, il `.dmg` macOS arm64 fallito (roadmap, *CI e release di nuovo su GitHub Actions*). Una correzione trovata durante la release, la selezione dopo il drop di più stash, è fuori dalla 0.34.0 |

Stima: le fasi della 0.33 sono durate da 1 a 3 ore ciascuna; queste 16 fasi (la 1d aggiunta il 16/12) sono **4–6 giorni di lavoro**, più il
tempo delle risposte di Matteo. È una stima, non una promessa.

### Fase 1: niente si perde, prima parte

- [`undo.undo`](../spec/features/undo.md) (RS1): quando `git reset --keep` rifiuta, Undo ripiega su `--mixed` e dice
  comunque *Undid the reset*. Deve rifiutare ciò che non può rimettere esattamente, o dirlo (prima la regola).
- [`settings.theme`](../spec/features/settings.md): *Customize*, *Save to*, *Copy →* e *Start from* scrivono sopra uno
  slot personalizzato senza chiedere.
- [`app.show-working-changes`](../spec/features/app.md): il comando della palette butta le scelte non salvate del
  merge tool.
- **Minore 18 della revisione mirata della 0.33**: *Stash Anyway* manda nel Cestino file non tracciati che
  `git stash -u` salverebbe (una cartella al posto di un file).
- La voce *A un `edit` del rebase senza nulla in stage, il messaggio cambiato nel pannello va perso* (S).

**Fatto quando:** le tre schede sono *Documented*, ognuna con il suo test; le due voci senza scheda sono corrette con
un test; RS1 esce da `risks.md`.

### Fase 1b: niente si perde, i repository annidati

Le voci di roadmap:
- *Il checkout verso un ramo dove un gitlink di `HEAD` è un file cancella il repository* (con il suo lavoro non
  committato, e dice solo *Checked out*);
- *Delete e Deinitialize di un sottomodulo con un `.git` rotto in una cartella tracciata* (il `.git` cancellato senza
  nominarlo e senza Cestino);
- *Un repository al percorso di un file: ciò che resta*, il terzo punto (il discard scrive il file di `HEAD` dentro un
  clone in stage, con una conferma che si contraddice);
- *Discard all changes e i file in stage di un repository rotto* (può dire "Nothing was discarded").

**Fatto quando:** ognuna è corretta con un test che fallisce prima, o Matteo ha deciso che resta ed è nei *Limiti
noti*; le voci sono chiuse.

### Fase 1c: niente si perde, il generatore e l'autostash

- *Classi del generatore di invarianti non prese dalla fase 4* (le classi 4 e 5) e *Generatore: un repository tenuto
  riassunto in "and N more" non è detto*: sono classi già note, quindi si correggono o Matteo decide, non tornano in
  roadmap.
- **Il generatore a molti casi**: almeno 24 000 casi su Linux e su Windows con `CTRLGIT_INVARIANT_KNOWN=fail`; `KNOWN`
  tiene solo classi che fanno come git e lo dicono.
- *L'autostash della configurazione: ciò che la revisione mirata della 0.31 ha lasciato*, i minori 7 e 8 (un file
  perso senza domanda: `onbranch:` del ramo sbagliato, `gitdir:` in un worktree collegato).
- *L'autostash della configurazione e I3: ciò che la revisione della 0.30.1 ha lasciato*, il minore 5 (il resolve-undo
  tolto prima di un `--3way` che poi rifiuta).
- *Hard Reset su Windows con un file tenuto aperto* (QA8): la working tree resta a metà. Domanda D-E.

**Fatto quando:** le classi 4 e 5 e "and N more" sono corrette o decise; il generatore ha girato con i casi detti
sopra e il rapporto elenca `KNOWN`; i minori dell'autostash e il resolve-undo sono corretti con un test; l'Hard Reset
ha la decisione di Matteo, e se resta è nei *Limiti noti*.

### Fase 1d: la CI di GitHub verde

Aggiunta il 16/12/2026 (decisione di Matteo). Il repository è pubblico da quel giorno e GitHub Actions gira di nuovo,
anche su macOS, che non era più provato da inizio dicembre. Il primo run completo (`49901199056`, commit `8339278f`)
ha 16 test che falliscono, in 5 gruppi; nessuno sembra una perdita di dati, ma i gruppi 1 e 2 sono ipotesi da
verificare:
1. **macOS, repository annidati** (4 test di `discard_invariants` e `hard_reset`): l'unica differenza è
   `<annidato>/.git/objects/maintenance.lock`, comparso dopo la prima fotografia. Ipotesi: `git maintenance run --auto
   --detach` dopo i commit della preparazione del test. Va verificato che non sia CtrlGit a lanciare git
   nell'annidato.
2. **Windows e macOS**: `sync_force_push__the_plain_force_of_a_question_about_another_repository_pushes_nothing`,
   *timed out waiting for B*. Ipotesi: il test segna come fidato B con un percorso non canonico (sul runner Windows
   `C:\Users\RUNNER~1\…`, su macOS `/var` invece di `/private/var`), l'app mostra la domanda di fiducia e B non si apre.
3. **macOS, scorciatoie** (7 test e2e): i test cercano `Shift+F7`, `Ctrl+Z`, `Shift+Enter`; su macOS l'app scrive
   `⇧F7`, `⌘Z`, `⇧↩`.
4. **Linux e macOS, LFS** (`lfs_lock__a_file_a_folders_gitattributes_tracks_can_be_locked_from_changes`): la
   configurazione globale del runner ha il filtro di LFS e lo stub `git-lfs` non ne parla il protocollo. È RS13: si
   anticipa dalla fase 3b la parte sulla configurazione globale nei test.
5. **macOS, percorso lungo** (`e2e_the_trust_question_says_where_a_long_core_worktree_leads_in_full`): il valore supera
   i 1024 caratteri di `PATH_MAX` di macOS, la canonicalizzazione fallisce e la domanda mostra il valore grezzo tagliato.

**Fatto quando:** un push su `main` fa girare *CI and Release* verde sui tre sistemi; ogni gruppo ha la causa
verificata (con il trace dei comandi git per il gruppo 1) e la correzione nel test o, se la causa è nell'app, una
correzione decisa con Matteo prima del codice; la voce *CI e release di nuovo su GitHub Actions* della roadmap ha la
parte della CI fatta (la release da Actions resta per la prossima release).

### Fase 2: M1, messaggi falsi e bersagli sbagliati

- [`stash.apply`](../spec/features/stash.md) e [`stash.pop`](../spec/features/stash.md): uno stash applicato in
  conflitto dice *continue, or abort*, ma non c'è niente da continuare o interrompere;
- [`reflog.lost-commits`](../spec/features/reflog.md): dopo *Cancel* dice *No lost commits*, e cambiando scheda la
  ricerca non si ferma;
- [`pick.cherry-pick`](../spec/features/pick.md): D27, la fermata si chiama *Rebase* nella finestra; più la frase
  della guida;
- [`remote.edit-url`](../spec/features/remote.md): togliere *Use separate Push URL* lascia il vecchio `pushurl`, e i
  push continuano ad andare al vecchio indirizzo; più il comando della palette che la scheda chiede;
- [`patch.export-archive`](../spec/features/patch.md): una destinazione relativa crea la cartella dove è partita l'app;
  più la sezione della guida;
- il test di [`tag.delete-remote`](../spec/features/tag.md), che è *Documented* ma senza un test col suo nome, e
  M1 lo chiede per ogni scheda.

**Fatto quando:** le cinque schede sono *Documented*, ognuna con il suo test, e `tag.delete-remote` ha il suo; RS9
esce da `risks.md`; M1 è chiusa in `docs/spec/roadmap.md` e in `docs/ROADMAP.md`. RS2 esce nella fase 3b, perché
comprende anche `settings.import` (e la riga di RS2 che nomina `branch.delete-remote`, già *Documented*, si corregge
qui).

### Fase 2b: bersagli sbagliati senza scheda

Le voci di roadmap:
- il minore 21 della revisione del 07/12 (`merge_save_queued` non porta la radice): un *Save* confermato in A mentre un
  lato gira, dopo un cambio di repository, salva e segna risolto un file con lo stesso percorso **in B** (con le scelte
  fatte in B), e in A non salva niente senza dirlo. Servono quattro condizioni insieme (risposte dell'AI a bassa
  confidenza, un lato in corso, un cambio di repository, lo stesso percorso aperto e risolto in B): raro, nessun file
  perso (S);
- il minore 14 della stessa revisione: *Cancel* non ferma un lato o un *Restart* in coda, mentre la barra dice
  *Cancelled*;
- *Nomi ambigui rimasti fuori*: *Pull From…* prende il tag invece del ramo e dice di aver fatto, *Create Branch Here*
  prende il tag;
- *Rami tenuti da un rebase con `--update-refs` in un altro worktree*: un drop sposta un ramo che un altro worktree
  tiene;
- *Il controllo dei sottomoduli prima del push legge `.gitmodules` dalla working tree*.

**Lo stato che sopravvive al cambio di repository** (verifica in sola lettura del 16/12/2026 sul registro di
`app/repo_windows.rs`, chiesta da Matteo dopo il minore 21; aggiunti alla fase lo stesso giorno). Su più di 100 campi,
oltre a `merge_save_queued` cinque portano un'azione o un messaggio senza il repository a cui si riferiscono; tutti
stanno dove il registro dice di non vedere: sotto la frase generica *kept with the repository it is about and checked
against it*, o dentro uno stato nominato intero. In ordine:
1. **Il cursore della tastiera della sidebar** (`SidebarState.keys`, `sidebar/keys.rs`): legato al solo nome della
   riga (`Id::unique(("sidebar-local", name))`), non azzerato al cambio (`repo_tabs.rs:899` azzera `picks`, non `keys`).
   Clic su `main` in A, Ctrl+Tab a B, Enter: checkout di `main` in B. Anche rami remoti, tag, worktree, stash.
   Correzione: azzerarlo accanto a `picks`.
2. **La vista del bisect** (`bisect_view`, `app/bisect.rs:119-122`): con A e B entrambi in un bisect, passando a B il
   pannello mostra i candidati di A finché arriva la lettura di B, e un *Good*/*Bad* in quel momento registra in B un
   commit di A. Correzione: togliere la vista quando cambia la chiave, o legarla alla radice.
3. **Il *Save* in coda** (sopra, minore 21).
4. **`status_after_refresh`**: il messaggio di un'azione di A (per esempio *Push completed*) detto dalla barra di stato
   di B, se il cambio arriva prima del refresh di A; A non lo dice mai. Correzione: dirlo subito nominando A, o tenerlo
   con la vista di A.
5. **`open_first_file_on_detail`**: il doppio clic su un commit apre il primo file di un altro commit se i dettagli
   arrivano dopo un cambio di repository o dopo un clic su un altro commit (anche nello stesso repository).
   Correzione: aspettare l'id della richiesta o l'hash, non un flag.
6. **Il riscontro di Settings** (`messages.rs:303-308`): l'esito di un'azione LFS o dell'identità finita in A compare
   nella pagina Settings di B senza nominare A. Correzione: nominare A, o non mostrarlo.

E nel registro: la frase generica sparisce, ogni campo che resta dice il suo motivo, e il cursore della sidebar entra
fra ciò che il cambio azzera.

**Fatto quando:** ognuna è corretta con un test che fallisce prima, o Matteo ha deciso di lasciarla; le voci sono
chiuse; i sei casi dello stato che sopravvive al cambio hanno ognuno un e2e (A → cambio → B) e il registro non ha più
la frase generica.

### Fase 2c: lo stato che resta dal repository precedente

Trovati dalla verifica in sola lettura del registro di `app/repo_windows.rs` nella fase 2b (17/12/2026): campi che
restano al cambio di repository e parlano o agiscono come se fossero del repository mostrato. Il registro li nomina in
un gruppo a parte (*Not yet tied to their repository*). Decisione di Matteo (18/12/2026): una fase subito dopo la 2b,
prima della 3. In ordine:
1. **`auto_fetch_running`** è un `bool` senza radice (`app.rs:4184` e `:4200`, `repo_busy` / `running_in`): con il fetch
   in background di A in corso, passati a B, la barra di B dice *Background fetch… Cancel*, e *Cancel* ferma il lavoro
   di B, non il fetch di A, che continua; in B la palette segna git occupato, *Run without hooks* e il Performance
   Report rifiutano, l'offerta del lock vecchio e il ritorno dei file messi da parte aspettano. Al contrario A non
   risulta più occupato (`writes_ended(A)` toglie i `before_writes` di A mentre il fetch tiene il lock). Correzione:
   la radice nel campo (`Option<String>`). **S.** Test: un e2e A (fetch lento) → cambio → B, B non occupato e A sì.
2. **`diff_blame_source`** non è azzerato dal cambio (lo è `diff_blame_result`): con il blame acceso sul diff di
   `README.md` in A, il `README.md` di B si apre in modo blame, `keep_diff_blame_on` vede la stessa fonte e non
   chiede niente, lo spinner resta per sempre (anche per un file di un commit con lo stesso hash, worktree o fork).
   Correzione: azzerarlo con `diff_blame_result`. **S.** Test: un e2e A (blame acceso) → cambio → B, il blame di B
   arriva.
3. **`status_message`** resta: l'ultima frase di A (*Push failed: …*, *Staged 3 files*) resta nella barra di B senza
   nominare A per 5–15 s, e oltre tornando a un repository in cache (`refresh_incremental` con `announce = false` non
   dice *Repository refreshed*). Correzione: toglierla al cambio, o nominare A come per i messaggi in attesa
   (*… (in alpha)*). **S.** Test: un e2e A (un'azione che lascia la frase) → cambio → B, la barra di B non la dice
   come sua.
4. **`local_jobs_pending`** conta i job di tutti i repository, ma `refresh_selected_working_diff` (`refresh.rs:453`)
   lo usa come del repository mostrato: un job di A in coda o in corso tiene aperto il merge tool di B su un file non
   più in conflitto, fino a un refresh di B che la fine del job di A non chiede. Correzione: contare per radice. **S.**
   Test: un e2e A (un job lento) → cambio → B, il merge tool di B si chiude quando il file non è più in conflitto.
5. **`picked_commits`** (spostato dalle note della roadmap): un cherry-pick di A che finisce mentre è mostrato B lascia
   `(A, …)` perché `select_picked_commits` gira solo per il repository mostrato (`messages.rs:411`); tornati in A, il
   primo job di A che finisce seleziona quei commit vecchi al posto della selezione dell'utente. Nel repository giusto,
   ma in ritardo. Correzione: selezionarli al ritorno su A solo se la selezione non è cambiata, o lasciarli. **S.**
   Test: un e2e A (cherry-pick lento) → cambio → B → ritorno ad A, la selezione resta quella dell'utente.

E nel registro: il gruppo *Not yet tied to their repository* sparisce, ogni campo va nel gruppo del suo perché.

**Fatto quando:** ognuno è corretto con un e2e A → cambio → B in `e2e_tests/switched.rs` che fallisce prima, o
Matteo ha deciso di lasciarlo; il registro non ha più il gruppo a parte.

### Fase 3: M2, `config.json` senza perdite

Q4, Q5 e Q5b hanno la risposta di Matteo (18/12/2026, nelle *Decisioni prese*): le tre proposte, come sono scritte.
- [`settings.read`](../spec/features/settings.md): un file che c'è ma non si legge dà i valori di partenza e il
  salvataggio dopo li scrive sopra; un solo `config.json.bak`, sovrascritto da una riparazione dopo; un file di una
  versione più nuova, con le chiavi che non conosce rimesse ai valori di partenza e riscritte.
- [`settings.save`](../spec/features/settings.md): più istanze senza coordinamento (l'ultima che salva vince); la
  scrittura sul posto quando il rename fallisce; il cursore che scrive `config.json` a ogni fotogramma sul thread della
  finestra (anche RS4); gli errori di `let _ = save_config(…)` buttati.

**Fatto quando:** le due schede sono *Documented*; i criteri d'uscita di M2 per questi casi sono veri (un
`config.json` che non si legge è ancora lì, uguale, dopo ogni salvataggio, uscita compresa; due istanze che cambiano
le stesse liste, per esempio i repository recenti o fidati, tengono le modifiche di tutte e due); i numeri prima e
dopo del cursore.

### Fase 3b: M2, il resto

- [`settings.import`](../spec/features/settings.md): l'import non chiede e sostituisce ciò che *Reset Defaults* tiene
  (repository fidati, ciò che ogni repository nasconde, istruzioni dell'AI, account e server); **cancella dal
  portachiavi i token dei server che il file non ha** (`secrets.rs:252-263`); manca il comando della palette che la
  scheda chiede.
- **`ctrlgit.ai` letto a metà si azzera e accende l'AI**: `AiConfig` (`ai.rs:172`) non ha `#[serde(default)]`, e
  `AiConfig::default()` ha `enabled: true`.
- `commit-messages.json` (Q6) e la sua unione fra istanze (Q4).
- `secrets::save` che ricostruisce le voci `forge:` dagli account che conosce: va controllato se cancella un token
  aggiunto da un'altra istanza.
- RS13: i test di `ctrlgit-core` non leggono la configurazione git di chi li lancia; con lo stesso tema, i test
  instabili `inproc_setting` e del flag `inproc` spento senza lock, e `CTRLGIT_CONFIG_DIR` che non isola il
  portachiavi (sezione 4 della roadmap).

**Fatto quando:** `settings.read`, `settings.save` e `settings.import` sono *Documented*; `ctrlgit.ai` parziale ha un
test; un `commit-messages.json` rovinato o oltre 4 MB non perde niente, con una migrazione e un test che legge un file
vecchio registrato (come chiede `data.md`); RS2, RS3 e RS13 escono da `risks.md`; M2 è chiusa.

### Fase 4: ciò che rompe l'app

Dalla voce *Difetti del codice trovati dalla passata sui documenti*:
- il crash log senza backtrace (`Backtrace::capture` in `apps/ctrlgit/src/main.rs:78`; `force_capture`), con un test:
  QA48 esce da RS14 e da *senza test* in `quality.md`;
- le worktree lette senza `-z` (da git 2.36; prima, il formato di oggi), con un test su un percorso con spazi agli
  estremi;
- i due thread senza `run_caught` (la lista dei file di Compare, la pagina della storia), con un test di un panic;
- le immagini BMP, ICO e TIFF mandate al visore che non le legge: su Linux falliscono tutte e tre; su Windows BMP si
  legge e su macOS TIFF, perché altri crate accendono quei formati (domanda D-A); il test che fallisce prima usa ICO,
  o gira su Linux;
- riformulare l'ultimo commit durante un'operazione ferma (domanda D-B), legato alla fase 1 (il messaggio a un `edit`);
- **il reword di un commit vecchio in un'altra codifica** (trovato dall'analisi d'impatto del 17/12/2026, c'era già):
  `rewrite_commit_object` (`ops/reword.rs:182-228`) sul commit riformulato toglie l'intestazione `encoding` ma copia la
  riga `author` con i byte Latin-1 grezzi (il nuovo commit, ora UTF-8, ha un nome d'autore non valido), e sui
  discendenti tiene `encoding ISO-8859-1` ma scrive il committer UTF-8 di `git var`. git (amend, rebase) converte con
  `repo_logmsg_reencode`. Il test di oggi (`ops/tests.rs:206`) usa solo nomi ASCII: uno nuovo con un autore Latin-1, che
  fallisce prima.

**Fatto quando:** ognuno è corretto con il suo test; i punti di questa voce che vanno nella fase 8 (testi e colori)
sono detti lì.

### Fase 4b: i quattro test instabili della CI

Dopo la 3b (`697c1479`) la CI (*CI and Release*, run `50316049401`) è fallita a caso con quattro test diversi in tre
tentativi, che passano in locale: `status_choice.rs:120` (Linux), il discard di `changes.rs` con `index.lock` rimasto
nell'area (macOS), le pull request spente a metà lettura (`remotes.rs:3170`, Linux), le 305 righe di
`branch_drag_and_drop.rs:694` (macOS). Per ognuno: la causa vera (la corsa o il tempo da cui dipende), riprodotta, e
corretta la causa, non la soglia; un test che non si riproduce va in roadmap con ciò che si è provato, e Matteo decide.

**Fatto quando:** i quattro hanno la causa trovata e corretta con la prova sotto carico, oppure Matteo ha deciso.

### Fase 5: la guida dice il vero

M6, 5 schede (RS11): [`compare.edit-file`](../spec/features/compare.md) (`Esc`),
[`conflict.resolve`](../spec/features/conflict.md) (`Ctrl+S` nel merge tool, compresa la riga della pagina
*Keyboard Shortcuts*), [`diff.edit-file`](../spec/features/diff.md) (`ctrlgit.editor.lineEnding` ignorato
dall'editor), [`history.line-history`](../spec/features/history.md) (le righe del file com'era in un commit),
[`history.files-tab`](../spec/features/history.md) (la lista non riletta). Per ognuna si propone a Matteo se cambiare
il codice (di solito: la guida promette la cosa giusta) o la guida.

**Fatto quando:** nessuna delle cinque ha più la riga **Differs**; RS11 esce da `risks.md`; M6 è chiusa.

### Fasi 6a, 6b, 6c: la finestra non aspetta mai

M3, 14 schede (RS4, RS5, e RS14 per QA15–QA19), divise in tre fasi:
- **6a**: prima di tutto **il conteggio per thread**. Oggi niente conta i processi git o le letture del disco per
  thread: si mette un segno del thread della finestra in `git/exec.rs` per i processi git, e un involucro per le letture
  del disco che contano (si dice quali sono contate). Poi [`settings.autocrlf`](../spec/features/settings.md) e
  [`settings.open`](../spec/features/settings.md) (le letture di `git config` di Settings, un solo percorso),
  [`repo.open`](../spec/features/repo.md) (`commit.gpgSign` a ogni apertura e cambio di scheda),
  [`graph.load-more`](../spec/features/graph.md) (`rev-list --count`), [`ai.commit-message`](../spec/features/ai.md)
  (la ricerca della CLI).
  - **In `graph.load-more`, subito dopo il conteggio per thread: la storia che si ferma** (dall'analisi dei due client sul kernel Linux, 17/12/2026;
    aggiunto al piano da Matteo lo stesso giorno). Il kernel (1 510 630 commit nella storia di `HEAD`, 1 510 633 righe nel grafo) oggi non si scorre fino in fondo: 1 000
    righe in 193 ms, un milione in 85 s, poi dopo 600 s si è fermi a 1 255 075 righe (2,0 GB di heap, picco 5,5 GB). La
    causa: 212 commit dell'agosto 2011 con `encoding ISO-8859-1`. La camminata in-process li rifiuta
    (`git/inproc_state.rs:129-132`), la lettura completa che segue (`Reload`) ricammina fino allo stesso commit e fallisce
    di nuovo, e da lì CtrlGit passa per sempre a `git log --skip=N` (`repo.rs:1343-1395`): ogni pagina da 500 rilegge
    1,2 milioni di commit. Correzione (S, rischio basso), con la regola stretta che l'analisi d'impatto del 17/12 ha
    verificato contro il codice di git (`pretty.c`, `utf8.c`):
    - un solo aiuto, usato dai **tre** lettori che oggi rinunciano (la camminata `LogWalk::next` e `range_commits` in
      `git/inproc_state.rs`, `commit_detail` in `git/inproc.rs`) e da `inproc_push::rewritten_here`, che oggi non controlla la codifica e mostra
      U+FFFD dove git mostra il testo (senza farlo fallire: un errore lì toglie *Force Push* dalla toolbar);
    - git converte **tutti** i campi (autore, committer, messaggio), non solo il messaggio: si convertono i campi che gix
      ha già separato dai byte grezzi, mai il buffer intero riletto (gix toglie gli spazi Unicode, git no);
    - si decodifica **solo** ISO-8859-1 e i suoi nomi (`ISO-8859-1`, `ISO8859-1`, `ISO_8859-1`, `LATIN1`, `LATIN-1`,
      maiuscole indifferenti), byte per carattere (`b as char`), come fa iconv: **non** con `encoding_rs`, che lo
      tratta come windows-1252 e cambierebbe i byte 0x80–0x9F; un commit con un byte NUL resta a git (git lo tronca);
    - ogni altra codifica (Shift_JIS, cp1252, ISO-8859-2, un nome sconosciuto o vuoto) la converte git, ma **solo per quel
      commit**: la camminata in-process gli chiede quei commit della pagina (`git log --no-walk --stdin
      --encoding=UTF-8` con il formato della storia) e va avanti, senza passare a git per tutto il resto; le tabelle di
      iconv e di `encoding_rs` differiscono, e un byte non valido fa uscire grezzo l'intero commit, quindi il testo di
      quei commit lo dà git com'è. Il kernel ne ha bisogno: dei suoi 212 commit non UTF-8, 191 sono `ISO-8859-1`
      (righe 1 244 905–1 245 505, 2011) e **21 `ISO-8859-2`** (righe 1 339 112–1 340 329, 2009; conteggio del 17/12/2026
      con `git log --all --format=%e`): con il solo ISO-8859-1 la camminata si fermerebbe di nuovo a 1,34 milioni di
      righe;
    - l'intestazione `encoding` si cerca anche fra le intestazioni extra (gix la riconosce solo subito dopo
      `committer`, git ovunque): oggi i tre controlli non la vedono e mostrano testo sbagliato.

    Niente scrive indietro il testo letto in-process (reword, amend e rebase leggono con git): nessun messaggio può
    essere riscritto nella codifica sbagliata per colpa di questo passo.

    I test (fixture scritte con `git hash-object -t commit`, perché su Windows le variabili d'ambiente non portano byte
    Latin-1): in `inproc_vs_cli.rs` il commit Latin-1 dentro `graph_log_matches_git`,
    `graph_show__a_latin1_commit_reads_in_process_as_git_log_reencodes_it`,
    `graph_select_commit__the_detail_of_a_latin1_commit_is_what_git_show_gives`,
    `pr_proposal__a_latin1_commit_gives_the_title_and_body_git_gives` (riscrive il test di oggi che si aspetta un
    errore, righe 2399-2413), `graph_show__a_commit_in_an_encoding_not_decoded_here_is_left_to_git` (Shift_JIS, ISO-8859-2,
    nome sconosciuto, vuoto, intestazione fuori posto, NUL: il testo è quello di git); in `history_pages.rs`
    `graph_load_more__a_latin1_commit_past_the_first_page_is_read_in_process_without_a_full_read` e
    `graph_load_more__a_failed_in_process_read_past_the_first_page_reads_on_with_git` (un errore che non è di codifica:
    resta il `Reload` e poi `--skip`, come oggi);
    (`history_pages.rs` riceve `#![allow(non_snake_case)]`, come `inproc_vs_cli.rs`, per i nomi della regola R11.1);
    in `test_push_ops.rs` `sync_push_refused__a_rewritten_latin1_commit_is_named_as_git_names_it`; un test unitario sui
    byte 0x80–0x9F.
    Un test in più: `graph_load_more__a_commit_in_another_encoding_is_read_by_git_alone_and_the_walk_goes_on` (un commit
    ISO-8859-2 dopo la prima pagina: nessun `Reload`, un solo `git log --no-walk` per quel commit, le righe uguali a
    git). Poi il benchmark sul kernel fino all'ultima riga del grafo (1 510 633 righe: tutte le ref; atteso circa 3
    minuti, stima): comprende ancora 6 riletture complete (dalla riga 672 814, date invertite oltre `MAX_LOOKAHEAD`) con
    pause di 13–30 s e picchi di memoria, che toglie la milestone F1 della roadmap, non questa fase; il numero misurato
    va in QA12 (oggi
    cita 700 000 righe); QA9 (l'equivalenza con git) nomina le fixture Latin-1 di `inproc_vs_cli.rs`;
    `ARCHITECTURE.md:364` (oggi: "commits in another encoding are left to git") e `:420` (fra ciò che passa a git), le
    schede `graph.load-more`, `graph.show`, `pr.proposal`, il `CHANGELOG`.
  - **Righe più leggere, la parte sicura** (dall'analisi d'impatto del 17/12/2026, scelta da Matteo lo stesso giorno;
    nessun comportamento cambia, le righe non sono mai scritte su disco):
    1. prima, il test che manca: il grafo di un repository `--object-format=sha256` uguale a `git log` (oggi un test fa
       un reword in un repository SHA-256, ma nessuno ne confronta il grafo con `git log`; le letture in-process lo
       lasciano a git, e gix è compilato solo con `sha1`);
    2. via `Row.graph` e i tipi `GraphRow`/`GraphLine` del core, mai letti (S; circa −56 byte a riga);
    3. autore ed email condivisi fra le righe come `Arc<str>` (M, rischio basso): l'interner sta in `HistoryWalk` (viaggia
       con il cursore e con la prima pagina tenuta, si libera con l'ultima scheda che lo usa; mai uno statico globale),
       uno per chiamata nella ricerca e in `get_commits`; byte esatti, senza normalizzare; i confronti fra stati
       (`refresh.rs` `replacements`, la selezione dopo un reword) restano sul contenuto; `Serialize` con
       `serialize_with` (il test `inproc_setting.rs` confronta lo stato in JSON); da riscrivere la stima in byte di
       `keep_first_page` (il limite di 8 MB) e la riga CHECK del benchmark (`e2e_tests/bench.rs:200-240`).

    Numeri prima e dopo con `bench_graph_navigation` sul kernel (MB vivi, byte a riga, fotogrammi) e
    `bench_history_pages`. **Non** in questa fase: gli hash e i genitori come tipo compatto (L, rischio medio: SHA-256,
    hash abbreviati, percorsi a ogni fotogramma, le camminate degli antenati), da decidere con i passi 3 e 4
    dell'analisi (commit-graph nella camminata, il modello a indice).
  - **Con la correzione della codifica, se Matteo lo vuole (piccolo, solo letture):** `--encoding=UTF-8` sulle letture
    del testo dei commit che non lo passano: il grafo, la ricerca, i dettagli e il push rifiutato (`repo.rs:1386,
    1756, 2427, 2515, 2573, 2591`, `git show` a `repo.rs:2109`, `ops/remote.rs:1972`), e anche bisect (`bisect.rs:200`),
    la storia di un file (`ops/history.rs:332`, `ops/line_history.rs:48`), i commit persi (`ops/lost.rs:86`), gli stash
    (`ops/stash.rs:531`), il piano del rebase interattivo (`interactive_rebase.rs:193, 284, 787`) e `ops/remote.rs:2045`. Oggi con
    `i18n.logOutputEncoding` diverso da UTF-8 le righe lette da git mostrano U+FFFD per ogni commit non ASCII, quelle
    lette in-process no. Test: `graph_show__rows_are_utf8_whatever_i18n_log_output_encoding_says`.
  - Nelle schede `graph.load-more` e [`graph.select-commit`](../spec/features/graph.md), due righe già sbagliate oggi:
    `graph.select-commit` nomina `oldest_first`, che non esiste più, e il **Differs** di `graph.load-more` cita
    `app.rs:5189-5192`, ora `5325-5333`. *(Corrette nella 6a: `selected_rows` al posto di `oldest_first`, e il Differs tolto perché il conteggio va su un thread.)*
- **6b**: [`conflict.save`](../spec/features/conflict.md), [`conflict.mark-resolved`](../spec/features/conflict.md),
  [`conflict.open-in-merge-tool`](../spec/features/conflict.md) (i `git add` in coda),
  [`conflict.rerere-run`](../spec/features/conflict.md) (più la guida, che non nomina rerere),
  [`operation.panel`](../spec/features/operation.md), [`rebase.update-refs`](../spec/features/rebase.md),
  [`submodule.push-first`](../spec/features/submodule.md). *(Fatta il 19/12/2026: la riga 6b della tabella.)*
- **6c**: [`history.blame`](../spec/features/history.md), tutta la scheda: disegnato per intero (RS5), lo spazio bianco
  cambiato sul file di un commit che legge il blame della working tree, *Loading…* che resta passando a un altro
  file, la riga di Settings che promette un blame in linea che non c'è, il comando della palette che manca;
  [`diff.file-view`](../spec/features/diff.md) (il file letto per intero e `git show`); il residuo della 10b, senza
  scheda (la prima lettura degli attributi di LFS, fino a 25 ms); i budget di QA15–QA19. *(Fatta il 19/12/2026: la riga
  6c della tabella.)*

**I budget si provano con conteggi**, non con tempi nella suite (i test a tempo sono instabili, `AGENTS.md`): zero
processi git e zero letture contate sul thread della finestra per l'azione di ogni scheda; i tempi si misurano con i
benchmark, fuori da `cargo test`, con le soglie.

**Fatto quando:** ogni fase ha le sue schede *Documented*, con i numeri prima e dopo su Linux e Windows; alla fine
della 6c i criteri d'uscita di M3 sono veri (il blame di un file di 100 000 righe disegna solo le righe a schermo);
RS4 e RS5 escono da `risks.md`; M3 è chiusa.

### Fase 7: centinaia di sottomoduli

- *Un repository con centinaia di sottomoduli si apre lento*: con 600 sottomoduli la finestra resta su *Loading* 25–30
  s sul nodo Windows, con circa 1 800 processi git all'apertura, tre per sottomodulo.
- *Scansioni O(modifiche × submoduli) a ogni refresh*.

Spostare le letture per sottomodulo più tardi deve tenere il **controllo di fiducia** (`config --list --show-scope`)
prima di qualsiasi git in quel sottomodulo.

**Fatto quando:** quel repository (sezione 4 delle prove Windows della 0.33) mostra il grafo **entro 3 s** sul nodo
Windows (QA16), con un numero di processi git all'apertura che non cresce con i sottomoduli; il refresh non fa più
scansioni per ogni coppia modifica × sottomodulo; numeri prima e dopo; le due voci sono chiuse.

### Fase 8: i minori

Taglia L: se la sessione la trova troppo grande, si divide in 8 e 8b e lo dice prima di cominciare.
- La voce *Correzioni della revisione mirata della 0.33*: i minori 4, 6, 8, 9, 10, 12, 13, 23, 26 (il **21** resta
  con la voce dei nomi B1/B2, che è L da sola); i punti *Fuori dal diff* (la conferma del force delete che dice
  "permanently discard", la PR del ramo verso sé stesso, `recentRepos` dalla riga di comando, *Saved in the system
  keychain* con *No token set*); i lasciati della 10b (cherry-pick e revert sul commit di uno stash, prima
  `git-semantics`; il dialogo del push rifiutato che non nomina il tag; le virgolette di `tracked_patterns`; il
  modello della 0.32 che riconosce il portachiavi bloccato solo dalla parola `locked`; `uses_lfs` e *Track/Untrack*
  che in *Git only* leggono solo il `.gitattributes` della radice); i due residui della 10c.
- Dalla voce *Difetti del codice trovati dalla passata sui documenti*: i testi dell'interfaccia sbagliati (non la riga
  `Ctrl+S`, che è della fase 5), i colori di pericolo mancanti, i colori scritti a mano (R10.6).
- **La selezione dopo un drop sotto carico** (la voce del test `rewrite::fd_drop_a_shift_click_range_with_delete`
  instabile su Windows): un difetto visibile, la selezione finisce una riga più giù.
- [`diff.hex-diff`](../spec/features/diff.md) (M5): dice *Hex diff viewer enabled* e non fa niente; è un messaggio
  falso, quindi entra qui.

**Fatto quando:** ogni punto è corretto con un test che fallisce senza la correzione, o Matteo ha deciso di
lasciarlo; la selezione dopo un drop si calcola sullo stato di prima, con un test che fa cadere un refresh a metà del
rebase, e 5 suite complete sul nodo Windows senza quel fallimento; le voci di roadmap sono chiuse.

### Fase 9: la revisione mirata e la release

Come la fase 10 della 0.33: lettori in parallelo su `v0.33.0..main`, percorsi nella finestra vera su Linux e Windows,
contro-revisione di ogni importante, il documento `REVISIONE_MIRATA_0.34.md`, le correzioni scelte da Matteo in una
fase 9b, poi `/release`, che lancia Matteo (o la regia, se lui lo chiede).

## Che cosa resta fuori, e perché

- **M4 e M5** tranne `diff.hex-diff` (34 schede, RS6, RS7, RS8, RS10): comandi che mancano nella palette, o che sono
  offerti quando non possono girare. Sono completezza: niente si perde e niente si rompe. Vanno in una versione dopo,
  quando Matteo lo decide.
- **Il confronto delle 330 schede con il codice** (L): trova difetti, non li corregge; meglio dopo questa versione.
- **Un SVG costruito apposta può ancora chiudere l'app**: la correzione è decodificare in un processo figlio (L).
  Domanda D-F.
- **I limiti dove git cancella file ignorati senza dirlo** (il rebase che mette da parte, `gc` che pota le copie messe
  da parte): il criterio 1 vuole che si dicano prima. Domanda D-D.
- **Limiti misurati su Windows, senza perdita di dati**: QA46 (`index.lock` lasciato dopo *Cancel*), QA63 (il difftool
  oltre 834 percorsi), l'albero toccato riletto a ogni refresh (1,1–1,2 s), `GIT_NO_LAZY_FETCH`, l'editor del rebase
  rifiutato che non tiene il piano modificato. Restano in roadmap per una versione dopo, salvo diversa decisione.
- **La misura della lettura dello stato sul PC di lavoro** e **la memoria dell'app** su Windows con una GPU vera:
  servono il PC di Matteo o il suo Task Manager, non i nodi.
- **macOS** (RS15): non prima della 1.0 (D19).
- **Le regole *Target*** (RS12): si rispettano nel codice toccato comunque.

## Che cosa serve da Matteo

- **Prima di approvare il piano**: le domande D-C, D-D, D-E e D-F, che cambiano che cosa entra.
- **Prima della fase 3**: Q4, Q5 e Q5b. **Prima della 3b**: Q6.
- D-A e D-B, al più tardi quando la fase 4 le chiede.
- Le regole proposte dalle fasi che cambiano ciò che fa un'azione git.
- Il sì al commit di ogni fase, nella sua sessione.

## Domande per Matteo (risposte nelle *Decisioni prese*)

- **Q4 — Più istanze di CtrlGit e lo stesso `config.json`.** Oggi ognuna salva tutta la sua copia e l'ultima vince, e
  le due finestre spesso cambiano **le stesse** chiavi (repository recenti, fidati, nascosti, gruppi). **Proposta**:
  al salvataggio si rilegge il file e si fa un merge a tre (la base che questa istanza aveva letto, il file di adesso,
  la copia di questa istanza), elemento per elemento per le liste e le mappe per repository; le chiavi della finestra
  (`openRepoTabs`, `lastOpenedRepo`) restano di chi salva; un lock solo per la durata della scrittura. Per
  `commit-messages.json`, l'unione per repository. La finestra sola (la seconda apertura passa il repository alla
  prima) è un cambiamento di prodotto, da decidere a parte.
- **Q5 — Un `config.json` che c'è ma non si legge.** **Proposta**: si riprova a leggerlo qualche volta (su Windows il
  caso tipico è un file che un'altra istanza sta rinominando); se ancora non si legge, l'app parte con i valori di
  partenza ma **non scrive più `config.json`**, uscita compresa, e lo dice con il percorso e un pulsante *Retry*; i
  salvataggi riprendono dopo una lettura riuscita. I backup diventano datati e con un numero massimo, invece del solo
  `config.json.bak`.
- **Q5b — Un `config.json` di una versione più nuova.** Oggi le chiavi che questa versione non conosce tornano ai
  valori di partenza e vengono riscritte. **Proposta**: le chiavi sconosciute si tengono e si riscrivono come sono.
- **Q6 — `commit-messages.json` rovinato o troppo grande.** Oggi si legge vuoto e si sostituisce al commit dopo; oltre
  4 MB si sostituisce. **Proposta**: una versione nel file; se non si legge, se ne fa una copia da parte e si parte
  vuoti; oltre il limite si tolgono i messaggi più vecchi invece di sostituire tutto.
- **D-A — Le immagini BMP, ICO e TIFF.** **Proposta**: accendere quei formati nel crate `image` (qualche centinaio di
  KB in più), `ico` compreso, con il limite di pixel e i panic presi che il visore ha già; il decoder TIFF aggiunge
  superficie d'attacco su un file del repository, e il limite la tiene.
- **D-B — Riformulare l'ultimo commit durante un'operazione ferma.** Oggi fa `commit --amend --only` sul commit appena
  riapplicato, senza dirlo. **Proposta**, come git: a un `edit` del rebase lo si permette e si nomina il commit (git
  dice "You can amend the commit now"); a una fermata su un conflitto lo si rifiuta con il motivo (`HEAD` è il commit
  prima); durante un cherry-pick lo si rifiuta, come `git cherry-pick` ("cannot amend").
- **D-C — Le mezze righe sulla palette e sulla guida dentro le schede di M1, M2, M3.** Sei schede (`remote.edit-url`,
  `settings.import`, `history.blame`, `patch.export-archive`, `conflict.rerere-run`, `pick.cherry-pick`) hanno nella
  riga **Differs** anche un comando della palette che manca o una sezione della guida. **Proposta**: farle nella loro
  fase, perché sono piccole e la scheda si chiude intera; l'alternativa è spostarle su schede di M4.
- **D-D — I limiti dove git cancella file ignorati senza dirlo.** Il criterio 1 vuole che siano detti prima.
  **Proposta**: nella 0.34 la domanda prima dell'azione dice che cosa git cancellerà (S–M); il cambiamento di
  comportamento, se serve, dopo.
- **D-E — Hard Reset su Windows con un file tenuto aperto.** La working tree resta a metà. **Proposta**: la fase 1c
  prova la correzione (la lettura dei file tenuti aperti prima del reset, che lo rifiuta con il nome del file); se non
  si può, resta come limite nella guida.
- **D-F — L'SVG che chiude l'app.** **Proposta**: resta un limite nella 0.34 (la correzione è L), scritto nei *Limiti
  noti*; si fa in una versione dopo.

## Decisioni prese

### 16/12/2026

- **Il piano** è approvato com'è, con le 15 fasi e l'ordine scritto sopra.
- **D-C**: le mezze righe sulla palette e sulla guida si fanno nella fase della loro scheda, che così si chiude intera.
- **D-D**: nella 0.34 la domanda prima dell'azione dice quali file ignorati git cancellerà; un cambiamento di
  comportamento, se serve, dopo.
- **D-E**: la fase 1c prova a rifiutare l'Hard Reset su Windows quando un file è tenuto aperto, con il nome del file;
  se non si può, resta come limite nella guida.
- **D-F**: l'SVG che può chiudere l'app resta un limite nella 0.34, scritto nei *Limiti noti*.
- Restano da rispondere Q4, Q5 e Q5b (prima della fase 3), Q6 (prima della 3b), D-A e D-B (nella fase 4).

### 16/12/2026, fase 1

- **Undo di un reset**: il modo si legge dai file che il reset cambia. L'indice li ha come prima (un `--soft`) →
  `reset --soft`; altrimenti la working tree li ha come prima (un `--mixed` con i file intatti) → le loro voci
  dell'indice come prima, poi `reset --soft`; altrimenti `reset --keep`, e se git rifiuta Undo rifiuta con il motivo
  e i file, senza toccare niente. Mai più il ripiego su `--mixed`. Undo scrive nel reflog quale dei tre ha fatto e
  Redo rifà lo stesso. Limite accettato: dopo un `--mixed` seguito da modifiche agli stessi file Undo rifiuta (non si
  distingue da un `--hard`); la guida lo dice.
- **Reset fatto a mano**: si annulla con la stessa regola; si corregge la skill `git-semantics`, che lo metteva fra
  i rifiutati.
- ***Stash Anyway*** (minore 18): come `git stash -u`, nel Cestino vanno solo i file ignorati della cartella che sta
  dove l'ultimo commit ha un file, uno per uno; i non tracciati vanno nello stash.
- **Temi**: prima di scrivere sopra uno slot personalizzato con colori suoi (non vuoto e diverso da ciò che si
  scrive) si chiede sul posto, *Replace the colors of '<slot>'?*, con **Cancel** e **Replace**.
- Il messaggio a un `edit` del rebase senza nulla in stage si fa con `git commit --amend` prima del continue (la
  prima delle due correzioni che la voce di roadmap proponeva), come D-B propone per un `edit`. Con `-n`, come il
  continue di git e i reword di CtrlGit: gira solo `prepare-commit-msg`. Non con modifiche fuori stage, che git
  rifiuta di continuare (altrimenti il commit veniva rinominato e un messaggio corretto dopo il rifiuto si perdeva).
- Dalla contro-revisione: Undo e Redo di un reset rifiutano subito con file in conflitto (uno stash applicato in
  conflitto); la domanda dei temi se ne va con la pagina (altra scheda, altra pagina di Settings, *Reset Defaults*);
  *Show Working Changes* con scelte non salvate mostra comunque il grafo; *Stash Anyway* mette nel Cestino come
  una sola una cartella tutta ignorata.

### 16/12/2026, fase 1b

Il principio, per tutte: un repository annidato, con il suo lavoro, non sparisce mai senza che la domanda prima
dell'azione lo nomini; se git lo rifiuterebbe, CtrlGit rifiuta.
- **Checkout sopra un gitlink**: prima di ogni checkout (di un ramo o di un commit, *Create Branch Here…* con il
  checkout, il fast-forward del checkout di un ramo remoto, Undo e Redo di un checkout) e di ogni `reset --keep` (drop,
  Undo di un reset, *Reset Local to Here*), dove `HEAD` ha un gitlink e la destinazione un file o un link (a quel
  percorso o in una cartella sopra; il ramo di quel nome prima di un tag dello stesso nome, come fa `git checkout`),
  se la cartella contiene un repository a qualsiasi profondità CtrlGit rifiuta
  senza toccare niente, come l'*Hard Reset*, e dice di fare *Deinitialize* (un sottomodulo) o di spostarlo. Sempre,
  anche per un sottomodulo assorbito e pulito. Restano fuori merge, pull, rebase, cherry-pick e bisect (voce di
  roadmap).
- ***Delete* e *Deinitialize***: la lettura cerca anche i repository nelle cartelle dei file tracciati del sottomodulo,
  rotti e validi, e un embedded con il `.git` cartella; li nomina come cartelle e, a Cestino acceso, li mette nel
  Cestino prima del `deinit`. Non rifiuta. Deciso nel codice: di un repository in una cartella tracciata va nel
  Cestino solo il `.git` (i file sono nei commit del sottomodulo, e prenderli faceva rifiutare `deinit` senza
  *Force*); un embedded va intero.
- **Discard verso `HEAD` dentro un clone in stage**: rifiuta tutto, prima di toccare qualcosa, come l'*Hard Reset*;
  la conferma lo dice all'apertura, con il pulsante spento. Precisato dopo la contro-revisione: rifiuta quando nella
  cartella del repository ci sono file di `HEAD` che l'indice non ha più lì (cancellati dall'indice, o di un altro
  tipo: il gitlink). Una modifica in stage di un file che questo repository tiene in quella cartella è sua, e il
  discard la scarta come scarta la stessa modifica non in stage.
- **Lo stage tolto conta**: *Discard all changes* che toglie dall'indice i file di un repository tenuto lo dice
  (*Unstaged the files of …*), mai *Nothing was discarded* quando l'indice è cambiato, anche prima del primo commit. Il discard dei file lascia
  quei file in stage, e lì *Nothing was discarded* è vero.

### 16/12/2026, fase 1c

Le otto regole proposte da questa fase, approvate da Matteo tutte insieme ("Sì, tutte"):
- **Classe 4**: una cartella data a un discard i cui file dell'indice sono tutti *Skip Worktree* (e la domanda li
  nomina tenuti) esce dal `git restore`; il resto si scarta, il file marcato resta. Il filtro esce da `KNOWN`; il seme
  del 01/12 non riproduce più il caso (il generatore è cambiato), quindi il caso è un test scritto a mano in
  `discard_invariants.rs`, non un seme di `the_seeds_of_the_classes_fixed_stay_fixed`.
- **Classe 5**: prima dello stash, se il rifiuto di git nomina un file *Skip Worktree*, l'autostash non parte; il
  messaggio nomina il file e dice di togliere il segno (*Locally Ignored Files*). Un checkout con autostash che fallisce
  dopo lo stash e non riesce a rimettere le modifiche è *fatto in parte* (lo stash nominato), non un errore.
- **"and N more"**: il messaggio resta riassunto, ma mai "and 1 more" (cinque nomi si dicono tutti); l'invariante
  accetta "and N more" quando i nomi detti più N contano tutti i repository tenuti.
- **Minore 7 della 0.31**: già corretto dalla 0.32 (I9); un test lo fissa e si chiude.
- **Minore 8 della 0.31**: in un worktree collegato `includeIf "gitdir:…"` si valuta con la Git directory del
  worktree, come git; chiude anche la parte `gitdir:` del minore 13 della 0.30.1.
- **Minore 5 della 0.30.1**: le condizioni si leggono prima del `--3way`, il resolve-undo si toglie dopo e solo se il
  3-way ha applicato (pulito o con conflitti); allineato anche il minore 8 della 0.30.1 (in `patch.rs` un errore di
  lettura non toglie niente).
- **Hard Reset su Windows (D-E)**: prima del Cestino e di git, i file che il reset sposta, scrive o cancella si
  provano aperti senza condivisione della cancellazione (un'apertura `DELETE` per file, solo Windows); se uno è
  tenuto, rifiuto con il nome. Lo stesso controllo nel passo del Cestino di ogni discard (*Discard*, *Discard all*,
  *Stash Anyway*, *Undo Stash Apply* e gli altri). Restano due limiti, detti nella guida: un programma che apre il
  file dopo il controllo, e un `.exe` del repository in esecuzione (Windows lo lascia aprire ma non cancellare).
  Costo misurato sul nodo Windows: circa 34 µs a file (100 file 3,6 ms, 1000 file 37 ms, 5000 file 171 ms).
- **`KNOWN`**: la classe 3 resta (decisione del 05/12: fa come git) e la guida lo dice nel paragrafo del checkout con
  modifiche; il filtro dell'elenco dell'app per un repository al posto di un file resta, con la sua voce di roadmap.
  La classe nuova trovata qui (*Discarded the other changes, but …* quando niente è cambiato) va in roadmap con il
  suo seme.

Dalla contro-revisione (16/12/2026), corretti prima delle suite: la cartella della classe 4 resta nel restore
quando git vi scrive qualcosa (un file cancellato dall'indice, un file marcato con una modifica in stage), che prima
finiva nel Cestino e non tornava; il controllo dei file aperti non entra nei sottomoduli né nei repository (git e il
Cestino non li toccano lì); la classe 5 vale anche per *Reset Local to Here* (il rifiuto di `git reset --keep`,
*Entry '…' not uptodate*); il generatore conta "and N more" solo nella frase che nomina i repository. Un secondo controllo indipendente delle
correzioni ha trovato altri due casi, corretti con un test ciascuno: un file aggiunto all'indice e marcato *Skip
Worktree* teneva la cartella nel restore (git lo lascia, e il restore falliva come prima); `git reset --keep` nomina
solo il primo file che rifiuta, quindi su quel rifiuto CtrlGit cerca tutti i file marcati con modifiche locali che il
ramo cambia. Le 24 000 prove finali su Linux hanno trovato un'altra forma della classe 5 (il primo rifiuto di git
nomina solo i file non tracciati d'intralcio, il file marcato arriva dopo lo stash): il controllo ora cerca i file
marcati con modifiche locali che il ramo cambia su ogni rifiuto, e legge tutti gli elenchi del messaggio di git; il
seme `0xaf7fdfebb54bcfb3` è un test fisso. Restano, minori:
con il Cestino acceso l'Hard Reset prova due volte i file che il Cestino prende (circa 34 µs l'uno); una cartella
non tracciata molto grande verso il Cestino costa un'apertura per file, senza tetto.

Il generatore: 24 000 casi su Linux sul codice finale (8 processi da 3 000, semi `0xF1C0E001`–`0xF1C0E008`, `KNOWN=fail`,
11 minuti): la classe 3 nota 8 volte, la classe nuova *Discarded the other changes* 1 volta, nient'altro. Su Windows
un caso costa circa 4 s (60 casi in 242 s con un processo): i 24 000 casi chiederebbero 3–5 ore con 10 processi, e
Matteo il 16/12/2026 li ha rimandati per non fermare il nodo prima della fase successiva; la suite Windows completa è
passata sul codice finale. La corsa rimandata è una voce della roadmap.

Deciso nel codice: la `PartlyDone` del checkout fallito dopo lo stash non cambia il messaggio nella finestra (la UI
riconosce un *fatto in parte* dal testo, e il testo resta *Checkout failed: …* con lo stash nominato); cambia il tipo
per chi chiama dal core e per il generatore.

### 17/12/2026, fase 2

Le tre regole proposte da questa fase, approvate da Matteo:
- **Stash applicato in conflitto**: niente è in corso, quindi niente *continue, or abort*. Apply: *Applied the stash
  with N conflicted file(s): resolve it (them) (Resolve Conflicts); the stash stays in the list*; Pop: *Applied the
  stash with N conflicted file(s) and kept it, as git does: resolve it (them) (Resolve Conflicts), then drop the
  stash*; in un altro repository: *'<repo>': the stash was applied with N conflicted file(s): switch to it to resolve
  it (them)* (prima diceva *Apply stash failed in …* con l'errore di git).
- **`pushurl`**: spunta tolta, o Push URL uguale alla Fetch URL → `git config --local --unset-all
  remote.<nome>.pushurl` (tutti, quando ce ne sono), così il push va alla Fetch URL come per git senza `pushurl`.
- **Cherry-pick (D27)**: un marcatore `rebase-merge/ctrlgit-cherry-pick` (come quello del drop, scritto quando il
  rebase su `HEAD` si ferma, se ne va con la cartella di git) e la finestra dice cherry-pick ovunque diceva rebase per
  quella fermata: barra, pannello (*Picking commit <hash> onto <ramo>*), **Continue Cherry-pick**, le domande di Abort,
  Skip e *Discard All Changes* (che lascia il cherry-pick in corso, come un rebase), i comandi della palette e il
  messaggio di fine (*Continue cherry-pick completed*). Il reflog resta *rebase*; la guida dice che da terminale si continua con `git rebase --continue`.

Deciso nel codice, seguendo git:
- **Più `pushurl` e un indirizzo di push nuovo**: git rifiuta `git remote set-url --push` sopra più valori (*multiple
  values*, e CtrlGit falliva così anche quando si cambiava solo la Fetch URL). Ora un indirizzo di push già fra quelli
  configurati lascia tutto com'è (più restano più); un indirizzo nuovo li sostituisce tutti (il dialogo ne mostra uno
  solo). Si leggono solo quelli del repository (`--local`): un `pushurl` del file dell'utente non è del dialogo.
- **Il *Continue* e lo *Skip* del cherry-pick fatto come rebase** hanno un'etichetta loro (*Continue the cherry-pick*,
  *Skipping commit … of the commits picked*): per git sono un rebase, e la nota di un hook che li ferma deve dire gli
  hook di un `rebase --continue` (solo `prepare-commit-msg`), non quelli di un `cherry-pick --continue`.
- **La ricerca dei commit persi** si ferma quando si mostra un altro repository (anche in un'altra scheda), come con
  **Cancel**; tornando, la lista si cerca di nuovo. Una ricerca che fallisce dice anch'essa *stopped*, mai *No lost commits*.
- **L'archivio** con destinazione relativa va sotto la cartella principale del repository, come una patch; il
  percorso scritto è quello che il messaggio nomina.
- **Il test instabile su Windows** (`e2e_a_first_start_outside_a_repository_shows_the_first_screen_and_runs_no_git`,
  CI rossa sul main a `6b9cd990`, aggiunto da Matteo alla fase): la scheda *Init* legge i valori di partenza di git su
  un thread (`git config` nella cartella temporanea), e un comando prende il suo id quando finisce; sul runner lento
  finiva dopo il `before` della seconda partenza e contava come suo. Il test ora aspetta quella lettura prima di
  prendere il `before` (con `run_until`, nessuna attesa fissa); l'app non cambia.

Resta fuori, scritto in `docs/ROADMAP.md` (*Bassa priorità*): *Edit Remote URL e un `pushInsteadOf`* (la finestra legge
gli indirizzi da `git remote -v`, già riscritti, e salvando scrive quello di push come `pushurl`; com'era prima). E
*I casi rari lasciati dalla fase 2* (un `~` nella destinazione dell'archivio; un `pushurl` in un file incluso o in
`config.worktree`, che il dialogo non toglie): la guida li dice.

### 17/12/2026, fase 2b

Risposte di Matteo (tutte le opzioni raccomandate):
- **Nomi ambigui**: tutti i 9 casi, e la voce *Nomi ambigui rimasti fuori* si chiude. Dove un ramo e un tag hanno lo
  stesso nome si nomina `refs/heads/…` o `refs/tags/…`; *Pull From…* scarica `refs/heads/<b>`.
- **`--update-refs`**: tutta la voce. `rebase-merge/update-refs` letto per ogni worktree; il drop non sposta quei rami,
  *Clean Up* non li offre, il trascinamento non offre il fast-forward; i rami tenuti sono un insieme per worktree; la
  riga del worktree nella sidebar nomina il ramo tenuto invece di "detached"; un worktree *prunable* è letto dal
  refresh.
- **`.gitmodules` prima del push**: dal commit in cima al ramo spinto più quello della working tree; la cartella per
  nome come git (il nome dal `.gitmodules` del commit, la cartella dal `.gitmodules` della working tree con quel nome,
  altrimenti il percorso). Il limite va nella guida: un sottomodulo aggiunto e tolto dentro i commit spinti resta
  fuori.
- **Messaggi in attesa del repository lasciato** (`status_after_refresh`, la riga di Settings): detti subito, nominando
  il repository: *Push completed (in alpha)*.

Deciso nel codice, seguendo git:
- **Il nome nel core** (`ops::named_revision`): nell'ordine di git un nome nudo è prima `refs/<n>`, poi un tag, poi
  un ramo; il core nomina `refs/heads/<n>` quando un ramo ha il nome e un tag o `refs/<n>` lo oscurano (anche lo
  stash: `refs/stash`). Passano come sono un nome pieno, un id, una revisione con `^ ~ : @{` (dalla contro-revisione:
  risolvere il prefisso di `@{` rompeva `b@{u}` e faceva di `stash@{0}` la cima di un ramo `stash`). Un tag accanto a un ramo o allo stash del suo nome lo nomina la UI (`refs/tags/<t>`), perché
  `git checkout t` prende il ramo. *Add Worktree* senza ramo nuovo lascia nudo un ramo locale esistente: `git worktree
  add p b` prende il ramo, e con `refs/heads/b` staccherebbe HEAD.
- **Un ramo che un rebase sposta alla fine** (*being moved by a rebase*): git rifiuta `branch -f`, `branch -D` e un
  fetch dentro, non checkout, `worktree add`, `branch -m` né rebase (Git 2.56). Quindi dal menu del trascinamento va
  via solo il fast-forward, *Add Worktree* e il rebase interattivo non lo rifiutano, il todo interattivo non gli
  scrive `update-ref`.
- **Il cursore della sidebar, la vista del bisect e il *Save* in coda** si azzerano al cambio; il doppio clic su un
  commit apre il primo file solo dei dettagli che ha chiesto (l'id della richiesta).
- ***Cancel* su un job in coda**: un lato o un *Restart* ancora in coda quando arriva *Cancel* fallisce con
  `GIT_CANCELLED` senza fare niente; una volta partito, *Cancel* non lo ferma a metà (come prima).

Resta fuori, scritto in `docs/ROADMAP.md`: *Nomi oscurati da altri `refs/<x>` nelle letture di Compare*, e la nota
sulle pieghe di *Compare* ridate senza effetto. I quattro stati che parlano del repository sbagliato dopo un cambio
(`auto_fetch_running`, `diff_blame_source`, `status_message`, `local_jobs_pending`), trovati dalla verifica del
registro, e la nota su `picked_commits` sono la fase 2c (decisione di Matteo, 18/12/2026).

### 18/12/2026, fase 2c

Risposte di Matteo (le opzioni raccomandate):
- **`status_message`** (caso 3): l'ultima frase di A ancora sulla barra al cambio è ridetta nominando A, *Staged 3
  files (in alpha)*, come i messaggi in attesa della 2b; un fallimento di A appena detto non sparisce senza essere
  letto (resta anche nella console).
- **`picked_commits`** (caso 5): i commit fatti da un cherry-pick sono selezionati solo se la selezione è ancora quella
  da cui è partito; la stessa regola restando in A (un commit cliccato mentre gira resta selezionato) e al ritorno su A
  (subito, come se A fosse rimasto mostrato, mai al job dopo).

Deciso nel codice:
- **Di quale repository parla la frase della barra**: `status_about`, la radice mostrata quando `set_status` la dice;
  vuota per le frasi che nominano già il loro repository, per quelle che non parlano di un repository (le
  impostazioni, il controllo degli aggiornamenti) e per *Repository refreshed* (`set_status_named`). `AfterRead` ha
  `named` per le stesse frasi ridette dopo la lettura. Una frase in attesa di A sostituisce quella mostrata (non si
  dicono tutte e due), e lo stop del Performance Report sostituisce le sue frasi di avanzamento.
- **Una frase nominata resta un fallimento**: `is_failure_status` e `is_warning_status` guardano anche ogni parte
  della frase (unite da `; `) senza il *(in …)* finale, senza allocare (la barra lo chiede a ogni fotogramma).
- **La frase di un repository che si apre** (*Initialized …*, un clone) parla di quel repository anche mentre aspetta
  il controllo di fiducia: `status_about` è la sua radice.
- **Il fetch in background**: uno alla volta in tutti i repository, come prima; tiene occupato solo il suo
  repository, e la sua fine chiude il giro di scritture lì (`writes_ended`). Il Performance Report non parte mentre
  gira, in qualsiasi repository (i suoi processi finirebbero nei tempi misurati).
- **Dalla contro-revisione**: `writes_ended` di un repository non azzera più `half_done_due` di un altro (lo alza solo
  per il suo); un cherry-pick ricordato per repository (`picked_commits` per radice), così uno avviato in B non
  cancella quello di A.
- **Dalla suite completa e dal suo controllo**: la frase del cambio aspetta la lettura di B per essere ridetta, e una
  notizia di A arrivata durante quella lettura (un Restore rifiutato) veniva coperta dalla frase vecchia.
  `say_from_elsewhere` dice ciò che finisce in un repository non mostrato (job, azioni git, merge tool, diff tool, le
  frasi *Nothing was done: … about A*): la lettura in corso non dice niente sopra, né *Repository refreshed* né la
  frase del cambio che ripeteva lo schermo. La frase sullo schermo ricopiata in attesa della lettura tiene il suo
  `named` (`screen_after_read`). Restano come sono: una frase già in attesa di B prima del cambio (*… opens once the
  dialog is closed*) vince ancora su una notizia di A, caso raro; un rifiuto rimasto un fotogramma, uguale alla frase
  in attesa, non torna dopo la lettura se una notizia più nuova lo sostituisce.

Resta fuori, scritto in `docs/ROADMAP.md`: *Il fetch in background di un repository non mostrato che fallisce non è
mai detto*. Un cherry-pick fermato su un conflitto lascia il suo ricordo finché il prossimo cherry-pick dello stesso
repository lo sostituisce: non seleziona niente (serve la lista dei commit fatti), quindi resta così.

### 18/12/2026, Q4, Q5 e Q5b (prima della fase 3)

- **Q4**: il merge al salvataggio, come la proposta. Al salvataggio si rilegge `config.json` e si fa un merge a tre (la
  base che questa istanza aveva letto, il file di adesso, la copia di questa istanza), elemento per elemento per le
  liste e le mappe per repository; le chiavi della finestra (`openRepoTabs`, `lastOpenedRepo`) restano di chi salva;
  un lock solo per la durata della scrittura. Per `commit-messages.json` l'unione per repository (fase 3b). La
  finestra sola non entra: un cambiamento di prodotto, da decidere a parte.
- **Q5**: un `config.json` che c'è ma non si legge si riprova a leggere qualche volta; se ancora non si legge l'app
  parte con i valori di partenza e **non scrive più `config.json`**, uscita compresa, e lo dice con il percorso e un
  pulsante *Retry*; i salvataggi riprendono dopo una lettura riuscita. I backup diventano datati e con un numero
  massimo, invece del solo `config.json.bak`.
- **Q5b**: le chiavi che questa versione non conosce si tengono e si riscrivono come sono.

### 18/12/2026, fase 3 (le proposte della sessione, tutte e sei sì)

- **Backup**: datati, `config.<AAAAMMGG-HHMMSS>.json.bak` accanto a `config.json`, i 10 più recenti; i
  `config.v<N>.json.bak` delle migrazioni restano uno per versione; il vecchio `config.json.bak` non si tocca.
- **Riprove**: 5 letture a 100 ms l'una dall'altra, solo quando la lettura fallisce (al più 0,4 s all'avvio), e le
  stesse quando il salvataggio rilegge il file per il merge. Un file che non si apre: valori di partenza e
  `config.json` mai scritto, uscita compresa. Un file che si apre ma non è JSON: backup datato, poi si salva come
  oggi; se il backup non si scrive, come un file che non si apre.
- **Il messaggio**: una barra nello stesso posto e stile di *Git was not found* (sopra il grafo e la prima
  schermata), titolo *Settings are not being saved*, con il percorso e l'errore, pulsanti **Retry** e **Show in
  Folder**; nella palette *Settings: Retry Reading the Settings File*, solo in quel caso. *Retry* riuscito: le
  impostazioni lette prendono il posto di quelle di partenza, con sopra (lo stesso merge) ciò che si è cambiato nel
  frattempo; la barra sparisce e i salvataggi riprendono.
- **Chiavi della finestra**, di chi salva: `openRepoTabs`, `lastOpenedRepo`, `sidebarWidth`, `inspectorWidth`,
  `inspector.commitMessageHeight`, le larghezze delle colonne del grafo (`graph.graphWidth`, `refsWidth`,
  `authorWidth`, `dateWidth`, `shaWidth`), `showSidebar`, `showInspector`, `sidebar.openSections`,
  `conflicts.panesShare`.
- **Lo stesso elemento cambiato in modi diversi**: vince l'istanza che salva; tolto da una e cambiato dall'altra,
  resta con la modifica. Un repository in due gruppi resta in quello di chi salva; un tema personalizzato è
  un'unità intera.
- **Cosa si unisce**: voce per voce `recentRepos`, `repoGroups` (i gruppi e i loro repository),
  `security.trustedRepositories`, `repo.speedupNoteDismissed`, `graph.hiddenRefs` (per repository, e dentro rami, tag
  e stash), `graph.firstParent`, `ai.repositoryInstructions` (per repository), `worktrees.linkFolders`,
  `worktrees.copyFiles`, `forge.autolinks`, i server di `integrations.custom_hosts`; le altre impostazioni una per
  una (una chiave cambiata solo dall'altra finestra resta). L'istanza che salva non carica in memoria le modifiche
  dell'altra: le scrive nel file, e le vede al prossimo avvio o con *Retry*. Con il merge anche il valore di una
  chiave nota che una versione più nuova ha cambiato di tipo si riscrive com'era, se non lo si cambia qui (Q5b).

### 18/12/2026, fase 3 (decisioni della sessione e della contro-revisione)

- **Il comando della palette** si chiama *Preferences: Retry Reading the Settings File*, non *Settings: …*: la regola
  dei prefissi della palette (`TITLE_PREFIXES`) non ha *Settings:*, e le impostazioni stanno sotto *Preferences:*. È
  elencato in grigio, con il perché, quando il file è stato letto (la convenzione della palette, C5 della 0.33), non
  nascosto.
- **Retry unisce anche le chiavi della finestra**: con *Retry* le schede aperte, le larghezze e i pannelli sono quelli
  del file, salvo quelli cambiati nel frattempo (al salvataggio normale restano di chi salva). Dalla contro-revisione:
  prima *Retry* scriveva le schede e le larghezze di partenza sopra quelle del file.
- **Una lista cambiata da una parte sola** si prende com'è, con il suo ordine (il repository riaperto dall'altra
  finestra resta in cima); voce per voce solo quando l'hanno cambiata tutte e due. **Una voce che manca** in
  `graph.hiddenRefs` è vuota (CtrlGit non scrive le voci vuote): un ramo rimostrato qui e un altro nascosto là lasciano
  nascosto solo il secondo. **I gruppi** si riconoscono per nome senza spazi ai lati e senza maiuscole, come li
  confronta l'app. **I server di una versione più nuova** (un `ctrlgit.integrations` che questa versione non legge)
  tengono i loro token nel keychain, ma uno che le impostazioni nominano perde il token tolto qui (un'uscita resta
  un'uscita). Tutti dalla contro-revisione, ognuno con un test.
- **Dalla seconda contro-revisione** (sulle correzioni): *nascondi tutti i tag* (e *tutti gli stash*) con la sua
  lista di eccezioni si uniscono come una cosa sola, dalla parte che ha cambiato l'interruttore (prima un `tags` di
  eccezioni poteva diventare un `tags` di nascosti); una lista che una versione più nuova ha cambiato di forma è un
  valore solo (mai una lista mista); i token scritti mentre il file non si leggeva restano dopo *Retry*; una voce
  vuota di `graph.hiddenRefs` non si scrive; l'errore di un salvataggio si dice senza il prefisso *Error:*.
- **Dalla terza contro-revisione**: anche un token o la chiave dell'AI **tolti** mentre il file non si leggeva restano
  tolti dopo *Retry* (prima il keychain li rimetteva); due server sullo stesso host prendono il token del primo, come
  al salvataggio; i server di `integrations.custom_hosts` cambiati da una parte sola si prendono interi.
- **Il costo del salvataggio**: con il merge ogni salvataggio rilegge il file; quando il file è ancora il testo che
  questa istanza ha scritto, il merge usa le impostazioni già in memoria invece di rileggerle e controllarle. Su un
  `config.json` di 144 KB (500 repository recenti e 500 fidati, 20 gruppi, 200 repository con rami nascosti) un
  salvataggio costa (mediana di 50, release) 1,6 ms su Linux contro 0,5 ms prima, 3,7 ms sul nodo Windows con
  l'antivirus contro 2,0 ms (`bench_settings_save_large_config`); senza la scorciatoia era 3,5 ms su Linux. I campi
  di testo che salvano a ogni tasto restano in roadmap.

### 18/12/2026, Q6 (prima della fase 3b)

- **Q6**: la proposta del piano, con un avviso. `commit-messages.json` ha un numero di versione, con migrazione, e un
  test legge un file vecchio registrato (come chiede `data.md`). Un file che non si legge si mette da parte come copia
  datata, sullo stesso modello dei backup di `config.json`, e si riparte da una cronologia vuota; **lo si dice una
  volta nella barra di stato, con il percorso della copia**. Un file oltre il limite non si sostituisce più: si legge
  e si tolgono i messaggi più vecchi. Q4 vale anche qui: con più istanze la cronologia si unisce repository per
  repository, con il lock e l'idea del merge della fase 3.

### 18/12/2026, fase 3b (le proposte della sessione, tutte e quattro sì)

- **L'import chiede e tiene**: dopo aver scelto il file (letto e controllato prima: un file non valido dà l'errore
  senza domanda) chiede, nello stesso posto di *Reset Defaults*, *Import the settings of <file>? …* con **Cancel** e
  **Import settings**; prima di sostituire scrive un backup datato di `config.json` (`config.<data>.json.bak`, i 10
  più recenti) e ne dice il percorso. Dal file prende le preferenze (ciò che *Reset Defaults* rimette ai valori di
  partenza); il resto resta quello di qui e dal file si aggiunge solo ciò che manca: i repository recenti e le
  categorie in coda; lo stato per repository (rami nascosti, first-parent, istruzioni dell'AI, nota della
  velocità) solo per i repository che qui non ne hanno; i repository fidati **mai** dal file (la fiducia si decide
  su ogni macchina); account e server di qui, più i server del file che mancano, senza token; nessun token cancellato
  dal portachiavi; schede aperte, ultimo repository e controllo degli aggiornamenti di qui. Nella palette
  *Preferences: Import Settings…*, che apre Settings e il selettore.
- **I backup di `commit-messages.json`**: `commit-messages.<AAAAMMGG-HHMMSS>.json.bak` accanto al file, i 10 più
  recenti. Il formato `{"version": 2, "repositories": […]}`; il file senza versione è la 1 e si legge com'è. Oltre
  4 MB: copia datata, poi letto e senza i messaggi più vecchi; oltre 64 MB non si legge: spostato da parte come copia
  datata e cronologia vuota. Un file di una versione più nuova: copia datata, poi si legge ciò che questa versione
  capisce. Con più istanze un lock (`commit-messages.json.lock`) e un merge a tre per repository e per messaggio; un
  *Clear History* resta, i messaggi dell'altra finestra restano.
- **L'avviso nella barra di stato**, una volta all'avvio: *Could not read commit-messages.json: the previous commit
  messages start empty. The file as it was is in <percorso>.*; oltre il limite: *commit-messages.json was over 4 MB:
  the oldest messages were left out. The file as it was is in <percorso>.*
- **Il portachiavi con `CTRLGIT_CONFIG_DIR`**: con la variabile il servizio è `CtrlGit (<cartella assoluta>)`, per i
  segreti delle impostazioni e per le credenziali git; senza, niente cambia. Chi usa già la variabile reinserisce i
  token una volta (CHANGELOG, README e guida lo dicono).
- **`ctrlgit.ai` letto a metà**: i campi che mancano prendono il valore di partenza, un campo illeggibile torna al suo
  valore di partenza da solo; se è `enabled` a non leggersi, l'AI resta spenta.

### 18/12/2026, fase 3b (decisioni prese durante la fase)

- **Il messaggio del taglio** dice *over 4 MB* per un file oltre 4 MB e *over its limits* per uno fra 1 e 4 MB (oltre
  i 64 KB per repository o 1 MB in tutto): tutti e due copiati prima del taglio.
- **L'import rifiutato** mentre `config.json` non si è potuto leggere, anche dal bottone **Import…** (la palette lo
  diceva già): niente di importato si salverebbe.
- **I test di `ctrlgit-core`** usano `GIT_CONFIG_GLOBAL` e `GIT_CONFIG_SYSTEM` su file vuoti del processo, non
  `GIT_CONFIG_NOSYSTEM` come il figlio degli e2e: con quella variabile gitoxide non legge nessun file di sistema,
  nemmeno quello di un `git` scelto in Settings, e il test dell'altra installazione (`inproc_setting.rs`) cadeva. I file
  stanno in una cartella per utente, `0700`, nel temporaneo.
- **Un `provider` o un `endpoint` illeggibile** in `ctrlgit.ai` spegne l'AI come un `enabled` illeggibile (dalla
  contro-revisione: con un provider di una versione più nuova il diff andava, senza chiedere, a un provider scelto da
  CtrlGit); nel file di una versione più nuova l'interruttore e il campo restano com'erano.
- **Clear History** dimentica nel file anche i messaggi che l'altra finestra aveva scritto per quel repository
  (`save_clearing`), dalla contro-revisione: prima tornavano al riavvio.

### 18/12/2026, fase 4 (D-A, D-B e la regola del punto 6: le tre proposte, tutte e tre sì)

- **D-A, le immagini BMP, ICO e TIFF**: accese nel crate `image` su tutti e tre i sistemi. Misurato sul nodo Linux: il
  binario release senza simboli passa da 77,5 a 78,2 MB (+713 KiB, +0,9 %); nessun crate nuovo nel `Cargo.lock`
  (macOS compilava già il decoder TIFF per `arboard`, Windows quello BMP). Il decoder TIFF è Rust puro (LZW, Deflate,
  fax CCITT, JPEG nel TIFF); lo tengono il limite di allocazione di `image` (512 MiB), i 64 Mpixel dell'anteprima e,
  aggiunto in questa fase, il panic preso nel thread del visore, che non l'aveva (lo spinner restava).
  Gli avatar, che vengono dalla rete, decodificano solo PNG, JPEG, GIF e WebP come prima (`PICTURE_FORMATS`; trovato
  dalla contro-revisione).
- **D-B, riformulare l'ultimo commit con un'operazione ferma**: permesso solo a un `edit` del rebase dell'ultimo commit
  (`rebase-merge/amend` uguale a `HEAD`, la condizione della fase 1, o un commit con i suoi stessi genitori: un amend
  allo stop lascia `amend` com'era e git ne permette un altro; un `reset HEAD^` resta rifiutato), con il dialogo che
  dice *The rebase stopped at
  this commit to edit it: the new message is part of the rebase, and Abort drops it with the rest.*; rifiutato con il
  motivo nella barra di stato, prima del dialogo, a ogni altra fermata (conflitto, `break`, `exec`, merge,
  cherry-pick, revert, bisect, `git am`). Provato con Git 2.56: git permette l'amend anche a `break` ed `exec`, e a un
  conflitto già risolto riformula il commit prima del passo (al primo passo un commit di `main`); durante un revert lo
  permette e cancella il revert. Matteo ha scelto la regola più stretta di git.
- **Il punto 6, il reword in un'altra codifica**: i commit riscritti in UTF-8 come `git rebase` (provato con Git 2.56,
  uguali byte per byte a parte il committer): ISO-8859-1 e i suoi nomi convertiti byte per carattere come iconv,
  l'intestazione tolta; i byte non UTF-8 di un commit senza intestazione letti come ISO-8859-1 come fa `verify_utf8`;
  un'altra codifica, un ISO-8859-1 con un NUL o `i18n.commitEncoding` diverso da UTF-8 rifiutati prima di scrivere,
  con il rebase interattivo come via.

### 18/12/2026, fase 4 (decisioni prese durante la fase)

- **Il crash log** sta in `ctrlgit_core::crash_log` (`install`, `install_at`, `report`), installato da `main`: il test
  riparte come figlio di sé stesso senza `RUST_BACKTRACE`, perché l'aggancio dei panic e la lettura della variabile
  valgono per tutto il processo. Il backtrace è scritto con `{}` invece di `{:?}`: lo stesso formato del terminale.
- **La versione di git per `-z`** è quella di `ops::git_version` (una volta per eseguibile, o dal controllo di git
  della finestra), come `--update-refs`; senza una versione letta si usa il formato senza `-z`. La lettura in-process
  (nessun worktree collegato) scrive lo stesso formato con `-z`, e `parse_worktrees` legge i due. Anche
  `checked_out_in_another_worktree` (`ops/submodule.rs`), che usava `-z` sempre e su un git prima della 2.36 falliva
  (il sottomodulo contava come estratto altrove), passa di lì. Nessun processo in più per refresh.
- **La pagina della storia dopo un panic**: detto nella barra di stato dopo la rilettura (*Loading more commits failed:
  CtrlGit hit an internal error …*), e la storia riletta intera con il limite più grande, come per una pagina che non
  si può aggiungere.

### 18/12/2026, fase 4b (decisione di Matteo)

- **Una fase 4b prima della 5**: dopo la 3b la CI è fallita a caso con quattro test (run `50316049401`), che passano in
  locale. Matteo ha deciso di renderli stabili in una piccola fase sua, prima della fase 5: per ognuno la causa vera,
  dimostrata e corretta, senza alzare timeout o soglie né aggiungere riprove; un test che non si riproduce va in
  roadmap con ciò che si è provato, e decide lui prima che lo si tocchi.

### 18/12/2026, fase 4b (decisioni prese durante la fase)

- **Il log dei comandi git numera ogni voce sotto il suo lucchetto** (`git/exec.rs`): prima l'id si prendeva prima del
  lucchetto, e una voce di un altro thread finita nello stesso istante entrava nel log dopo una con l'id più alto. Chi
  prende l'ultima voce come segno per contare ciò che viene dopo (`status_choice.rs` e una decina di test del core)
  contava un comando di prima. È codice dell'app, quindi il commit è un `fix:`; non si vede (la console mostra le voci
  nell'ordine in cui entrano), quindi niente `CHANGELOG`, solo il test nella scheda `app.git-console`.
- **I test del discard aspettano il job e il suo refresh**, non solo i file spariti: con il cestino i file vanno nel
  cestino prima di `git restore`, che poi scrive `.git/index.lock`. Corretti i tre test di `changes.rs` con questa
  forma; gli altri test che chiudono su una condizione del disco restano in roadmap.
- **I due test non riprodotti diventano diagnostici** (Matteo, 18/12/2026, alla regia dopo un primo commit della fase:
  *"sì, aggiungi il messaggio"*, al posto di lasciarli come sono):
  `e2e_pull_requests_turned_off_mid_read_ignore_the_late_answer` dice, se fallisce, ogni lettura delle pull request
  partita, chi l'ha avviata e se la sua risposta è stata presa o scartata;
  `branch_drag_and_drop__branches_diverged_atop_a_history_longer_than_the_page_are_said_diverged` dice ogni lettura
  completa applicata e ogni richiesta di altre righe, con il motivo dato dal grafico e chi l'ha avviata. Le note sono
  in `src/test_trace.rs` di `ctrlgit-ui`, compilato solo nei test: l'app non paga niente. Tentativi e ipotesi restano
  in `docs/ROADMAP.md`, sezione 4.

### 18/12/2026, fase 5 (le proposte della sessione, tutte e cinque sì)

Matteo: *"Sì, tutte e cinque"*, alle proposte presentate scheda per scheda (che cosa promette la guida, che cosa fa il
codice, che cosa fanno git e i client professionali, il costo).

- **`compare.edit-file`, `Esc`**: cambia il codice. `Esc` in modifica fa quello che fanno *Back to the Comparison* e
  la scheda *Comparison (Esc)*: torna al confronto alla riga che l'editor aveva in alto (`compare_leave_editor`, un
  solo metodo per i tre). Prima chiudeva l'editor e lasciava il confronto dov'era.
- **`conflict.resolve`, `Ctrl+S` nel merge tool**: cambia il codice. `Ctrl+S` è *Save and mark resolved*, anche
  dall'Output e dalla barra di ricerca (un tasto che non scrive niente e appartiene a quella vista, come `F7`), con le
  stesse domande del pulsante; mai sotto un dialogo, la palette o un menu. Quando il pulsante è spento non scrive
  niente e la barra di stato dice il perché del pulsante (`save_refusal`, lo stesso testo del suo tooltip). I client
  professionali salvano il risultato con `Ctrl+S` nel loro merge tool a tre vie.
- **`diff.edit-file`, fine riga**: cambia il testo, non il codice. L'editor tiene i fine riga di ogni file (lo faceva
  già, come gli editor professionali); `ctrlgit.editor.lineEnding` vale solo per l'Output del merge tool, e Settings,
  la riga della scheda delle impostazioni e la guida ora lo dicono. Il test fissa il comportamento (passava già prima).
- **`history.line-history`, la vista del file di un commit**: cambia il codice. Il menu offre *Show History of
  Selected Lines* e la blame *Show History of Line N*, con le righe come le ha quel commit; la vista del file del
  working tree dice le frasi che già esistevano.
- **`history.files-tab`, la lista non riletta**: cambia il codice. La lista si rilegge su un thread quando un refresh
  vede l'indice cambiato (`WorkingState::index_stamp`, la dimensione e l'ora che il refresh già leggeva: nessuna
  lettura in più), mentre la scheda è mostrata o appena torna a esserlo; l'albero resta sullo schermo e cambia solo se
  la lista è diversa (hash confrontato sul thread). Misure: sul kernel Linux (97 371 file) un `git ls-files` di 31 ms
  (mediana di 7) sul thread per ogni cambio dell'indice; sul nodo Windows (`files100k`, 100 001 file, con l'antivirus)
  168–174 ms (7 prove); mai due insieme; per frame solo il confronto di due timbri.

### 19/12/2026, fase 7 (decisioni prese durante la fase)

Decisioni della sessione, non di Matteo: nessuna cambia ciò che si vede, quindi niente domande prima del codice.

- **Lo stato dentro i sottomoduli arriva ancora con il grafo.** Mostrarlo un momento dopo avrebbe cambiato lo schermo, e
  non serve: senza processi git l'apertura sta nei 3 s anche leggendolo (2,5–2,6 s; la prima volta, con i file mai letti
  dal sistema, 3,2).
- **Il controllo di fiducia resta prima di qualsiasi git nel sottomodulo, e legge insieme le impostazioni di tutti.** Un
  solo `git config` per livello, con un `[include]` per file (`trust_batch.rs`); chi git potrebbe leggere in un altro
  modo da solo si chiede da solo, e così un file che ne include altri o a cui si arriva da un link: la contro-revisione
  ha mostrato che un `[include]` di `/dev/stdout` nascondeva un comando. Non con gix: la sintassi, gli `include` e gli errori restano quelli di git, perché un
  comando che il controllo non vede è un comando che gira. Il modo di prima resta (`commands_run_by_asked_one_by_one`)
  e un test confronta i due.
- **La cartella Git rimasta di un sottomodulo la cui cartella non c'è più si legge** invece di essere *(could not be
  read)*: la guida lo prometteva già, e la domanda *Trust This Repository?* compariva dopo un semplice cambio di ramo.
- **Lo stato confronta da sé i gitlink con i loro `HEAD`** e spegne lo sguardo di gitoxide ai sottomoduli, che in una
  cartella profonda su Windows faceva finire ogni refresh a `git status`.
- **Al più 8 thread alla volta** (`worker_pool.rs`): prima la lettura del lavoro dentro i sottomoduli ne apriva uno per
  sottomodulo.
- **Restano com'erano**, trovati dalla contro-revisione e non di questa fase: un `.git` che passa per `/proc/self/cwd`
  (voce in roadmap); un `.gitmodules` che è un link all'uscita di git costa 10 s ogni 8 sottomoduli così (prima non
  finiva mai); le cartelle Git rimaste si leggono una per una quando il `.git` del repository, o `.git/modules`, è un
  link.
- **QA66** in [`quality.md`](../spec/quality.md): l'apertura con 600 sottomoduli entro 3 s, con il benchmark
  `bench_open_submodules` che fallisce se li supera.

### 19/12/2026, fase 8 (le proposte della sessione, tutte e dodici sì)

1. **Il commit di uno stash nel grafo**: *Cherry-Pick* e *Revert* escono dal suo menu (git li rifiuta senza `-m`, e con
   `-m 1` il cherry-pick perde i file non tracciati); in una selezione che contiene uno stash sono spenti, con il
   motivo.
2. **Il force delete di un branch** dice che cosa se ne va: solo il nome, se i commit sono anche altrove, o quanti commit
   restano senza nome, con il comando che rimette il branch.
3. **Un push rifiutato che ha mandato altro** lo dice: *The tag 'v1' was sent: only the branch was refused.*
4. **Un branch trascinato sul proprio upstream** non offre più una pull request verso sé stesso.
5. **Un repository aperto dalla riga di comando** entra fra i recenti.
6. **Il portachiavi senza token**: Settings dice dove andrà ciò che si scrive, non *Saved*; una chiave presa da
   `OPENAI_API_KEY` è detta così.
7. **La vista esadecimale su un'immagine** è spenta nella palette, con il motivo.
8. **I colori**: il force push della palette in colore di avviso, *Deinitialize Submodule…* in rosso, i colori scritti a
   mano presi dal tema.
9. **Ogni copia lo dice** nella barra di stato, nella stessa forma (*Copied the commit hash: …*).
10. **Un cherry-pick fermato e ripreso** finisce come uno che non si è fermato: i commit fatti selezionati e contati.
11. **Un `.git` che passa per `/proc`** (residuo della fase 7) conta come non letto, e il repository chiede.
12. **Commit provvisori, push del branch della fase e PR in bozza**, per avere la CI macOS prima del merge.

### 19/12/2026, fase 8 (decisioni prese durante la fase)

- **Una fase sola**, senza dividerla in 8 e 8b.
- **L'impostazione del cestino cambiata a domanda aperta** (residuo della 10c) non si può dare: Settings non si apre
  sopra un dialogo. Niente codice.
- **Un commit letto a metà da un refresh completo**: la selezione passa dalle modifiche al nuovo commit solo alla fine
  dei job in coda, e mai se l'utente ha scelto un'altra riga nel frattempo.
- ***Untrack* toglie da sé la riga** che Git LFS lascia (3.8.1: un pattern tra virgolette, uscita 0 e nessuna
  parola), solo nel `.gitattributes` della radice e mai attraverso un link.
- **Un fotogramma con i pulsanti fuori posto** (trovato da un test fallito, 19/12/2026): quando arrivava la lettura dei
  commit, *Force Delete* stava per un fotogramma a y 610,8 invece di 565,4, perché la finestra è centrata con l'altezza
  del fotogramma prima, e un clic lì andava a vuoto. Corretto per tutti i dialoghi di larghezza fissa
  (`request_discard` quando l'altezza cambia).
- **Le macro di `.gitattributes`** non contano come Git LFS: voce in roadmap.
- **`settle` dei test aspetta tutte le letture su thread** del dettaglio, del diff e dell'editor: la correzione sta nel
  modo di aspettare di tutti i test, non nei tre che fallivano.
