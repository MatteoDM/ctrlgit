# Opzione 2: G, R e R0, punto per punto (23/12/2026)

Dati di [`ANALISI_F1_F6.md`](../ANALISI_F1_F6.md), scritti **prima** delle misure sull'opzione 2. Le misure fatte dopo (documento, sezione 3) confermano il blocco alla prima modifica e tolgono il dubbio 2.4: nel prototipo le righe
le tiene il core, quindi il thread della finestra non copia niente.

Codice di `3efb703d`, solo letto: niente compilato, nessuna prova eseguita. Percorsi: `core/` = `crates/ctrlgit-core/src/`,
`ui/` = `crates/ctrlgit-ui/src/`, `e2e/` = `crates/ctrlgit-ui/src/app/e2e_tests/`.

Certezza: **[L]** letto nel codice; **[S]** stimato, con il conto; **[M]** misurato prima di oggi (documento o log); **[P]** da provare, con la prova.
Colonna *Comp.*: **sì** = se si sbaglia non compila; **SIL** = compila e può sbagliare senza dire niente; **no** = compila e resta giusto così com'è.

## 0. Conteggi

| | Punti di produzione | li segnala il compilatore | possono sbagliare in silenzio | restano giusti da soli |
|---|---|---|---|---|
| G | 24 | 1 | 12 | 11 |
| R | 66 | 54 | 12 | (più le 89 sole letture sotto) |
| R0 | 18 | 2 | 13 | 3 |

**R, il conto delle righe** [L], cercate con grep su tutto il repository ed esaminate una per una:

- **Costruiscono una `Row`**: 1 in produzione (`core/repo.rs:1084`, `Names::rows`). Nei test 17: `ui/graph/lanes.rs:438, 447, 473`,
  `ui/graph/lane_store.rs:643`, `ui/graph/full_layout.rs:263`, `ui/graph/canvas.rs:4706, 4737, 5070, 5132`, `ui/inspector/mod.rs:4202, 4252`,
  `ui/branch_menu.rs:2373`, `ui/app/refresh.rs:1126, 1145, 1239, 1362`, `ui/app.rs:7823`. Un campo nuovo ne rompe 14 (tre usano `..row()`).
  A monte, il testo nasce in due punti: `core/git/inproc_state.rs:135` e `core/git/parse.rs:33` (tipo `Commit`).
- **Modificano una riga sul posto**: **0 in produzione**. Nei test 3 (`branch_menu.rs:2528`, `full_layout.rs:546`, `inspector/mod.rs:4237`), più 3 che
  clonano e poi modificano (`branch_menu.rs:2558, 2612, 2827`). Con `Arc` non compilano: `Arc::make_mut` o una riga nuova.
- **Clonano righe in produzione**: 1, nascosto: `ui/app.rs:5601` clona **tutto** `RepoState` sul thread della finestra (*file precedente / seguente* delle
  modifiche). Il resto clona solo hash e soggetti.
- **Spostano o allungano il vettore**: 2 (`ui/app/refresh.rs:288`, `mem::take` + `into_iter().take().collect()`; `:513`, `extend`). Vanno bene con `Arc`.
- **Leggono il campo `rows`** in produzione: 91 righe di codice, tre delle quali solo nelle tracce dei test (`branch_menu` 5, `app.rs` 10, `messages` 3, `graph_tab` 6, `ref_picker` 2, `code_search` 2,
  `graph_search` 2, `refresh` 24, `repo_view` 1, `perf_report` 1, `canvas` 28, `full_layout` 6, `inspector` 1; meno i 2 spostamenti qui sopra = 89 sole letture).
  La deriferenziazione automatica copre `row.hash`, `row.parents.len()`, il passaggio di `&Arc<Row>` a chi vuole `&Row`, `.iter().any/find/position`.
- **Non la copre** dove il tipo è scritto: 25 firme `&[Row]` e 6 annotazioni (elenco in 1.R).
- **Confronti**: `Row` non ha `PartialEq`, nessuno confronta righe intere; si confrontano campi (`refresh.rs:1067-1099`) o tuple (`full_layout.rs:242`).
- **Serializzazione**: `serde` ha già `rc` (`Cargo.toml:34`), quindi `Vec<Arc<Row>>` si serializza. In produzione `RepoState` non viene serializzato; lo fa un
  test, `core/tests/inproc_setting.rs:255, 316`, che confronta in process e git campo per campo.
- **Pattern matching su `Row { .. }`**: nessuno. `iter_mut`, `drain`, `sort`, `retain` su `rows` in produzione: nessuno (il `drain` di `repo.rs:1505` è su `pending`).
- **Test da toccare per compilare**: 44 righe in 10 file (17 costruttori, 5 funzioni che restituiscono una `Row`, 10 `Vec<Row>`, 5 firme, 6 modifiche, 1 che estrae un campo:
  `core/tests/test_repo.rs:341`). In silenzio 1: `e2e/bench.rs:234` moltiplica per `size_of::<Row>()` e darebbe una memoria falsa.

## 1. I punti

### 1.G Pagine che crescono

| # | file:riga | che cosa fa | che cosa cambia | Comp. | test di oggi |
|---|---|---|---|---|---|
| G1 | `ui/app.rs:129` | `MORE_COMMITS_PAGE` = 500 | resta il primo passo; si aggiunge il massimo | no | `e2e_scrolling_to_the_end…` |
| G2 | `ui/app/graph_tab.rs:1819` | chiede una pagina | la misura cresce se la richiesta segue a ruota | no | lo stesso |
| G3 | `ui/app/refresh.rs:423-478` | avvia il thread; con una pagina in volo o un aggiornamento alza il limite e rilegge | sveglia (`self.repaint`, `app.rs:1108`, già usato in `messages.rs:857`); ricorda quante righe sono in volo | no | `e2e_a_panic_reading_a_page…` |
| G4 | `ui/app/refresh.rs:488-498` | butta la pagina di righe superate | la butta **sul thread della finestra**: 16 000 righe invece di 500 | SIL | nessuno |
| G5 | `ui/app/refresh.rs:350-410` + `:513` | aggiornamento partito con una pagina in volo | la pagina arriva, poi l'aggiornamento letto col limite vecchio **accorcia** le righe | SIL | nessuno |
| G6 | `ui/app.rs:5785-5786` | quante righe mancano = servono − `commit_limit` | con il limite sopra le righe il conto fa 0 e non parte niente | SIL | `e2e_selecting_a_commit_past…` (caso buono) |
| G7 | `ui/graph/canvas.rs:3111` | vicino alla fine chiede altro | niente | no | lo stesso di G1 |
| G8 | `ui/graph/canvas.rs:2928-2946` | cerca il commit che era in cima, fino a `pending_top_rows` | richieste in fila: raddoppierebbero | SIL | `e2e_back_on_a_repository_whose_top_commit_is_gone…` (`loaded + 500`) |
| G9 | `ui/graph/canvas.rs:3384` | clic su *Load more commits...* | un clic isolato resta 500 | no | — |
| G10 | `ui/app/repo_tabs.rs:966-978, 1070-1075` | la scheda ritrova il limite di prima | la crescita va azzerata; il ritorno rilegge fino a 16 000 righe in più | SIL | `e2e_back_on_a_repository_deep…` |
| G11 | `ui/app/repo_tabs.rs:931-946` | tiene la scheda solo al limite iniziale; altrimenti libera le righe **sul thread della finestra** | più schede profonde: più riletture e più scatti all'uscita | SIL | `e2e_returning_to_a_repository…` |
| G12 | `ui/app/perf_report.rs:435, 576, 1108-1112` | il rapporto apre a 1 000 righe e poi rimette il limite di prima | limite alto con poche righe: vedi G6; poi le pagine lo gonfiano ancora | SIL | `e2e_the_performance_report_measures…` |
| G13 | `ui/app/perf_report.rs:560` | aspetta che nessuna pagina sia in volo | attesa più lunga, limite di 60 s | no | — |
| G14 | `ui/app/perf_report.rs:602-612` | scorre 180 × 120 punti = 771 righe | con 1 000 righe iniziali non chiede pagine; sotto le ~800 sì | no | — |
| G15 | `ui/app/graph_search.rs:382, 367, 402` | filtro per percorso e imbuto rileggono con `commit_limit` | il limite va abbassato all'ingresso e rimesso all'uscita | SIL | `e2e_graph_path_filter…` (non il limite) |
| G16 | `core/repo.rs:823`, `:2558`, `:2695` | l'imbuto chiede a git `max(limite, 2000) + 50` commit | dopo uno scorrimento ne chiede decine di migliaia | SIL | — |
| G17 | `core/repo.rs:1454-1511` | legge pagina + anticipo (2 000-10 000) | una risposta di git da 26 000 commit in memoria | no | `pages_give_the_rows…` |
| G18 | `core/repo.rs:1145`, `:1573` | `misplaced` → si rilegge tutto | meno confini, quindi meno riletture; ognuna uguale a oggi | no | `pages_of_a_history_full_of…` |
| G19 | `ui/graph/canvas.rs:2046-2091` | sul thread della finestra: confronto della pagina, corsie, mappa hash → riga | 32 volte le righe per volta | SIL (tempo) | conteggi, non tempi |
| G20 | `ui/app/graph_search.rs:155-180` | con *Find* aperto cerca nella pagina **sul thread della finestra** | 16 000 righe per volta | SIL (tempo) | `e2e_the_graph_search_searches_only…` |
| G21 | `ui/app/messages.rs:1535` | giro ogni 100 ms con una pagina in volo | resta come rete, la sveglia arriva prima | no | — |
| G22 | `core/git/inproc.rs:214` | uscendo dalla scheda butta i lettori | una pagina lunga in volo li riapre dopo | SIL (memoria) | `tests/inproc_pool.rs` |
| G23 | `ui/app/repo_windows.rs:284, 401` | elenco obbligato dei campi dell'app | i campi nuovi vanno classificati | sì | compilazione |
| G24 | `ui/inspector/mod.rs:436`, `ui/branch_menu.rs:532` | «è nel ramo di HEAD?» prosegue sulla pagina | 16 000 righe per volta | no | `e2e_whether_a_commit_off_head…` |

### 1.R Righe condivise

**Segnalati dal compilatore: 54** [L]
- Tipi, 2: `core/types.rs:82` (campo nuovo), `:784`.
- Lettura, 16: `core/repo.rs:829` (imbuto, resta `Commit`), `980`, `1069`, `1084`, `1132`, `1229`, `1259`, `1271`, `1358`, `1386`, `1426`, `1454`, `1573`, `1588`, `1608-1649`, `1827`.
- Camminata, 5: `core/git/inproc_state.rs:36`, `117`, `135`, `168`, `186`.
- Firme `&[Row]`, 25: `ui/branch_menu.rs:392, 413, 440, 500, 511, 532, 565, 728, 740, 830, 865`; `ui/graph/full_layout.rs:142, 195, 242`;
  `ui/graph/lanes.rs:236, 258, 268, 283, 300, 333, 345, 360`; `ui/graph/canvas.rs:2427, 2447`; `ui/app/graph_search.rs:414`.
- Annotazioni, 6: `ui/graph/full_layout.rs:47`, `ui/app/ref_picker.rs:139`, `ui/app/refresh.rs:1045, 1071, 1072`, `ui/graph/canvas.rs:2430`.

La conferma è un `cargo check` sul ramo di prova [P]: dalla lettura non escono altri punti, ma le chiusure del canvas sono molte.

**In silenzio: 12**

| # | file:riga | che cosa può sbagliare | rimedio | test che lo coprirebbe oggi |
|---|---|---|---|---|
| R1 | `ui/app/refresh.rs:350-410`, `core/repo.rs:1720` | riusare righe lette da **git** (percorso, shallow, grafts, replace) in una camminata in process: genitori sbagliati, quindi **storia sbagliata** | solo righe nate in process sono riusabili | nessuno: il prototipo riempiva la sua tabella solo in process, quindi le 960 prove **non** toccano questo caso |
| R2 | `core/git/inproc_state.rs:186-198` | la coda va ordinata per data del **committer**; `Row::date` è quella dell'**autore** | campo separato, mai un ripiego su `date` | `inproc_vs_cli`, `history_pages`, se i dati hanno date diverse |
| R3 | `ui/app/refresh.rs:350` | copiare il vettore di `Arc` sul thread della finestra tocca ogni riga | non copiare lì (vedi 2.4) | nessuno |
| R4 | `core/repo.rs:1271-1291` | il conto degli 8 MiB conta due volte ciò che è condiviso | rifare il conto: puntatori + insiemi + solo le righe non mostrate | `a_full_refresh_of_an_unchanged…` guarda solo «meno di 8 MiB» |
| R5 | `core/repo.rs:976-980`, `1051-1090` | `Names` riparte vuoto: gli autori delle righe nuove si duplicano e `Names::bytes` conta poco | seminarlo, o passarlo da una lettura all'altra | nessuno |
| R6 | `ui/app/repo_tabs.rs:931-946`, `174`, `235` | l'ultimo proprietario libera le righe dove capita, anche sul thread della finestra | `free_on_thread` | nessuno |
| R7 | `core/types.rs:82` | la data in più non deve entrare nella serializzazione se manca nelle letture di git | `#[serde(skip)]` | **sì**: `inproc_setting.rs:255, 316` |
| R8 | `ui/graph/full_layout.rs:58` | le righe sono riconosciute dall'**indirizzo del vettore**: chi riusasse il vettore cambiando le righe terrebbe corsie vecchie | sempre un vettore nuovo | `a_layout_made_for_other_rows…` |
| R9 | tabella di riuso (nuova) | una cache senza limite né proprietario (regola R3.5): i commit cancellati restano vivi | la fonte sono le righe mostrate, la tabella muore a fine lettura | nessuno |
| R10 | `core/repo.rs:1200-1212` | `COMMITS_WALKED` conta i commit camminati, non gli oggetti letti: i test direbbero «riletto» | contatore nuovo degli oggetti letti | `a_full_refresh_of_an_unchanged…` |
| R11 | `core/types.rs:82` | la misura della riga: `i64` in più = 160 byte con `Arc`, `Option<i64>` = 168, che mimalloc arrotonda a 192 [S] | `i64`, e la provenienza una volta sola nello stato | nessuno |
| R12 | `ui/graph/canvas.rs:2884`, `3692`, `ui/app.rs:5731` | scansioni di tutte le righe: un salto di memoria in più a riga | misurare, poi usare la mappa hash → riga | nessuno |

### 1.R0 Storia ferma

| # | file:riga | che cosa fa | che cosa cambia o si rompe | Comp. | test di oggi |
|---|---|---|---|---|---|
| Z1 | `core/repo.rs:86`, `RefreshOutcome` | gli esiti di una lettura | un esito nuovo: «tutto, righe escluse» | sì | — |
| Z2 | `ui/app/messages.rs:913-1018` | applica l'esito | un ramo nuovo | sì | — |
| Z3 | `core/repo.rs:823-981` | cammina e fa le righe | si salta | no | — |
| Z4 | `core/git/gitdir.rs:452-470` | l'impronta | **non vede** `shallow`, `info/grafts`, `reftable/`: con R0 il grafo resta fermo | SIL | nessuno nella finestra |
| Z5 | `ui/app/refresh.rs:122-216` | segue la selezione sulle righe nuove | con righe vuote nello stato nuovo, il commit selezionato risulta sparito | SIL | in parte `graph_select_commit__…` |
| Z6 | `ui/app/refresh.rs:270-298` | durante un rebase tiene le righe di prima | se le righe sono state spostate, tiene **zero righe**: dopo *Continue* la selezione non segue il commit | SIL | `graph_select_commit__one_selected_while…` non fa uno stage in mezzo |
| Z7 | `ui/app/refresh.rs:845-918` | corsie, *Find* e ramo di HEAD calcolati prima | su righe vuote: *No results* e «non si sa» per righe che ci sono | SIL | nessuno |
| Z8 | `ui/app/messages.rs:941` | `invalidate_cache` | se non si chiama, restano corsie **e** etichette | SIL | — |
| Z9 | `ui/graph/canvas.rs:2122-2160` | la chiave delle etichette | non comprende `wt.hash`: l'etichetta di un worktree staccato resta sul commit vecchio | SIL | nessuno |
| Z10 | `ui/graph/canvas.rs:2025-2032` | la riga delle modifiche fa parte della chiave | quando compare o sparisce si rifanno **tutte** le corsie sul thread della finestra | SIL (tempo) | `full_layouts_here` esiste, non per questo caso |
| Z11 | `ui/app/messages.rs:945` | epoca delle righe | non va alzata, o la pagina in volo si butta senza motivo | SIL | — |
| Z12 | `ui/app/refresh.rs:434`, `:524` | il cursore è fuori dallo stato mentre una pagina è in volo | va lasciato com'è (anche `None`), mai sostituito | SIL | nessuno |
| Z13 | `ui/app/refresh.rs:454`, `:548` | alza il limite e rilegge | R0 deve rinunciare se `has_more` e le righe sono meno del limite | SIL | `e2e_a_panic_reading…` |
| Z14 | `ui/app/perf_report.rs:571-577` | misura l'apertura con una lettura completa | con R0 non legge la storia: **tempo di apertura falso** | SIL | controlla che misuri, non che cosa |
| Z15 | `ui/app/shortcuts.rs:554`, *Refresh Repository* | F5 | con R0 non rimedia più a niente: va forzato | SIL | nessuno |
| Z16 | `ui/app/messages.rs:1061, 1116` | con l'imbuto riseleziona la prima riga | l'imbuto resta fuori da R0 | SIL se dimenticato | `e2e_graph_search_highlights…` |
| Z17 | `core/repo.rs:1386` | prima pagina tenuta | non serve più in questo caso; resta per gli altri | no | `a_full_refresh_of_an_unchanged…` |
| Z18 | `ui/graph/full_layout.rs:45-65` | che cosa decide le corsie | invariato | no | `a_layout_made_for_other_rows…` |

## 2. R: quando lo stesso hash può dare una riga diversa

La data e il testo di un commit non cambiano mai; **i genitori mostrati sì**, perché git li riscrive in quattro casi. E in R i genitori sbagliati non sono un
difetto di una riga: la camminata li segue, quindi mancherebbero commit.

| Caso | Oggi [L] | Con R, senza cautele | Succede davvero? |
|---|---|---|---|
| **Filtro per percorso** (`--parents`, `repo.rs:845`) | legge git, genitori riscritti | tolto il filtro, le righe mostrate sono quelle filtrate: la camminata salta i commit in mezzo | **sì, il caso più comune** |
| **shallow → unshallow** | shallow legge git, che dà ai commit di confine zero genitori | dopo *Fetch Full History* i commit di confine restano senza genitori: storia tronca | **sì**, con l'azione dell'app |
| **replace refs, grafts** aggiunti | `walk_supported` (`inproc_state.rs:337`) passa a git | niente: git non riusa | no |
| **replace refs, grafts** tolti | torna in process | righe con i genitori finti riusate | sì, raro |
| **interruttore delle letture in process** | da spento legge git, testi uguali (test `turning_in_process_reads_off…`) | stesse righe, ma manca la data del committer | sì: basta non riusare |
| **imbuto** | `git log --grep`, genitori veri | come sopra | sì: basta non riusare |
| **codifiche lasciate a git** | un `git log --no-walk --encoding=UTF-8` per lettura (`commit_text.rs:104`) | la riga tenuta è uguale, e si risparmia quel processo | nessun danno, salvo cambiare il `git` in Settings (iconv diverso) [S] |
| **`i18n.logOutputEncoding`** | ignorata: `--encoding=UTF-8` ovunque | niente | no (test `graph_show__rows_are_utf8…`) |
| **mailmap** | il formato usa `%an`/`%ae`, non `%aN`/`%aE` (`parse.rs:5`) | niente | no |
| **primo genitore** | la riga elenca tutti i genitori; la camminata ne segue uno (`inproc_state.rs:155`) | niente, se il taglio resta nella camminata | no |
| **solo, rami nascosti** | cambiano le punte, non le righe | niente | no |
| **oggetto sparito o rovinato** | la lettura fallisce e passa a git | il guasto resta nascosto finché la riga è tenuta | raro; F5 forzato lo rivela |
| **SHA-256, reftable** | gix non apre, legge git | non si riusa | no |

**La condizione minima, una sola**: *si riusa solo una riga che la camminata in process ha letto dal suo oggetto, in questo repository, mai una data da git*.
Il segno va tenuto **nello stato** (`RepoState`), non nel cursore: a fine storia il cursore è `None` (`repo.rs:973`) e non direbbe da dove vengono le righe [L].
La condizione copre tutti i casi della tabella.

**2.4 Come passare le righe al thread.** Copiare `Vec<Arc<Row>>` costa un incremento atomico a riga, ognuno su una riga di cache diversa: a 300 000 righe
3-15 ms, sul kernel 15-75 ms, sul thread della finestra e a ogni aggiornamento [S: 10-50 ns a riga] [P: `bench_graph_navigation` con un aggiornamento]. Vie d'uscita:
`rows: Arc<Vec<Arc<Row>>>` (ma allora `extend` durante un aggiornamento copia tutto), o blocchi di righe condivisi, o la tabella nel core con il repository come
proprietario. **Va deciso prima di scrivere R.** La tabella hash → riga costa a parte: circa 15 MB a 300 000 righe, 60 sul kernel, solo durante la lettura [S].

## 3. R0: che cosa può cambiare a impronta uguale

L'impronta è: testo di `HEAD`; data e dimensione di `packed-refs`, `logs/refs/stash`, `config`, `ctrlgit/remote-tags`; i file di `refs/` [L, `gitdir.rs:452`].

| Che cosa | Può cambiare a impronta uguale? | Conseguenza |
|---|---|---|
| HEAD, rami, tag, stash, tag remoti, config locale, upstream | no, sono dentro | R0 non parte |
| replace refs | no: stanno in `refs/` o `packed-refs` | — |
| **`shallow`, `info/grafts`** | **sì** | già oggi l'aggiornamento periodico non se ne accorge (difetto D21); con R0 neanche quello completo |
| **reftable** | **sì, sempre**: i ref sono in `reftable/`, che l'impronta non legge | con R0 un commit appena fatto **non comparirebbe**. Oggi compare perché dopo un'azione si rilegge tutto |
| due scritture nello stesso istante su dischi con orologio grosso (FAT, reti) | sì | il confronto delle punte lo copre: va fatto |
| riga delle modifiche | sì, è lo stato dei file | cambia le corsie: vedi sotto |
| worktree collegati (HEAD staccato altrove) | sì | cambia un'etichetta, non le righe (Z9) |
| config globale, hook, identità, firma | sì | non toccano le righe; si rileggono come oggi |
| limite, filtro, solo, rami nascosti, primo genitore | sì, sono dell'app | vanno confrontati uno per uno |

**Condizione**: righe nate in process **e** `walk_supported` vero adesso **e** stessa impronta **e** stesse punte **e** stessa vista **e** righe ≥ limite (o storia finita)
**e** stessa presenza della riga delle modifiche. Le prime due chiudono shallow, grafts e reftable.

**Che cosa usa oggi il canvas** [L]: dopo ogni lettura completa **niente è mai riconosciuto uguale**: `messages.rs:941` azzera le chiavi, l'epoca sale (`:945`) e si prende
la disposizione calcolata sul thread, valida solo se `LayoutInputs` coincide, indirizzo del vettore compreso (`full_layout.rs:58`). Fuori da lì `update_cache` confronta radice, HEAD,
primo hash, numero di righe, riga delle modifiche, percorso, primo genitore e ricerca (`canvas.rs:2025`). R0 deve quindi **non** azzerare le corsie ma **azzerare la chiave delle
etichette** (`last_refs_hash = 0`): rifarle costa quanto i ref, non quanto le righe.

**Un limite di R0 che il documento non dice**: *stage* e *discard* di **alcuni** file sì; *Discard All*, l'ultimo file scartato e la prima modifica no, perché la riga delle modifiche
compare o sparisce e le corsie cambiano davvero. Lì resta il tempo di oggi, o circa 1 s a 300 000 righe se si rifanno solo le corsie.

**Difetto che c'è già e pesa di più con G** [L]: se la riga delle modifiche compare per un aggiornamento leggero (si salva un file nell'editor, `messages.rs:959`), nessuno
ha preparato le corsie e `update_cache` le rifà tutte **sul thread della finestra**: 57 ms a 51 000 righe, 1 s a 300 000, 15 s sul kernel tutto caricato [M per i tempi delle
corsie, L per il percorso]. [P: con 5 000 righe, salvare un file in un albero pulito, `refresh_incremental`, e controllare `full_layouts_here == 0`.]

## 4. G: i casi

| Caso | Oggi | Con pagine da 16 000 | Rimedio |
|---|---|---|---|
| Clic su un commit lontano con una pagina in volo | `busy`: alza il limite, rilegge **tutto**, la pagina si butta (`refresh.rs:424, 454`) | la finestra di tempo in cui succede passa da circa 30 ms a 0,1-0,5 s [S]; la rilettura costa 0,4 s a 50 000 righe, 3,1 a 300 000 [M] | tenere la richiesta e farla partire quando la pagina arriva |
| Un ref si muove | la pagina risponde *Reload* o si butta | uguale, si perde più lavoro | niente |
| **Aggiornamento e pagina insieme** | se la pagina arriva prima, l'aggiornamento letto col limite vecchio toglie 500 righe | ne toglie **16 000**: la vista salta verso l'alto | leggere con limite + righe in volo |
| **Limite sopra le righe** (dopo il caso qui sopra, o dopo il rapporto prestazioni) | un clic su un commit fra le righe e il limite non carica niente | intervallo da 500 a 16 000 righe | contare da `rows.len()`, non da `commit_limit` |
| Cambio di scheda | il risultato si butta, ma il thread finisce il lavoro | 32 volte più lungo; può riaprire i lettori appena lasciati (fino a 96 MB, `inproc.rs`) | controllare a metà lettura, o lasciare i lettori alla fine |
| Chiusura | nessuna attesa: il processo esce | uguale; un `git log` in corso muore con la pipe [S] | niente |
| Filtro per percorso | chiede a git tante righe quante il limite | 0,13 → 1,7 s su `drivers/net` a 300 000 [M] | limite iniziale nel filtro, quello di prima all'uscita |
| Solo, primo genitore, rami nascosti | come sopra, in process | come sopra | **non** abbassarlo: la selezione profonda andrebbe oltre le righe caricate |
| Imbuto | niente cursore: ogni richiesta rifà la ricerca intera; tetto = max(limite, 2 000) | meno ricerche, ma ognuna più lunga; sul kernel fino a 24 s [M] | limite proprio dell'imbuto |
| Letture affidate a git | `--skip=N`: ogni pagina ricammina da capo | **migliora**: 5 → 0,67 s a 51 000 commit [M] | — |
| `misplaced` / *Reload* | una rilettura intera ogni confine sbagliato | meno confini (21 pagine contro 410 a 300 000 [M]), stesso costo ognuna | — |
| Rapporto prestazioni | scorre 771 righe | stessi numeri con 1 000 righe iniziali [S] | azzerare la crescita alla fine |
| Memoria | cresce di 500 righe | tenere *Fine* o la barra per 3 s carica 300 000 righe e 260 MB [M], e non si torna indietro | un comando o una regola per ridurre |

**`commit_limit`, tutti gli usi** [L]: nasce in `app.rs:1643`; si alza in `refresh.rs:454, 529, 548`; si rimette in `repo_tabs.rs:1073` e `perf_report.rs:576, 1108`; si legge in
`refresh.rs:369`, `app.rs:5786`, `repo_tabs.rs:934, 1075, 1133`, `repo_view.rs:243`, `perf_report.rs:435, 1112`. **Nessuno lo abbassa**, tranne aprire un repository o il rapporto. `refresh.rs:529`
somma al limite, non alle righe: se il limite è già sopra, ogni pagina lo allontana ancora.

**Il fotogramma quando arriva una pagina**: 28 ms su Linux, 35-38 su Windows a 300 000 righe [M]. Quella misura **non** ha *Find* aperto: cercare 16 000 righe sul thread della
finestra aggiunge circa 9 ms [S: 80-160 ms per 120 000-285 000 righe, `refresh.rs:838`], quindi 45-47 su Windows, a ridosso del limite di 50. [P: lo stesso benchmark con *Find* aperto.]

**«Solo mentre le richieste si susseguono»** va definito senza orologio nei test: la crescita continua se la richiesta nasce entro 1 s dall'arrivo della pagina precedente, e si azzera
con cambio di scheda, di vista e di ricerca. Con un lettore lento il tempo si conta dall'arrivo, non dalla richiesta.

**Test di oggi che G rompe di sicuro** [L]: `e2e/graph.rs:440` (limite 1 050 → 1 550) e `e2e/graph.rs:2165, 2175` (lunghezze `[50, 550, 1050, …]` e 1 000 righe cercate).

## 5. Interazioni, ordine, taglia, ritorno

- **G rende R e R0 necessari**: porta in 3 secondi dove ogni azione costa 3 secondi.
- **G + R0**: R0 toglie il caso «aggiornamento e pagina insieme» quando la storia è ferma, a patto di Z11-Z13. Quando un ref si muove il caso resta: il rimedio in G serve comunque.
- **R + R0**: indipendenti. R0 si può fare senza `Arc` spostando le righe da uno stato all'altro, ma allora nascono Z5, Z6, Z7. Con le righe condivise la disposizione si può rifare sul
  thread quando cambia la riga delle modifiche: è anche la cura del difetto della sezione 3.
- **G + R**: più righe tenute, più peso alla scelta 2.4.

| Passo | File e righe [S] | Test nuovi | Tornare indietro |
|---|---|---|---|
| 0. Difetti che G ingrandisce: conto da `rows.len()`; aggiornamento con pagina in volo; corsie sul thread della finestra alla prima modifica | 4 file, 60-120 righe | `graph_load_more__a_commit_between_the_rows_and_the_limit_is_loaded`, `graph_load_more__a_refresh_with_a_page_in_flight_keeps_every_row`, `graph_lanes__the_first_change_lays_nothing_out_on_the_window_thread` | un commit |
| 1. **G** | 7 file, 100-160 righe | `graph_load_more__pages_grow_only_while_the_requests_follow_one_another`, `…__a_far_commit_waits_for_the_page_in_flight`, `…__a_path_filter_starts_from_the_first_rows_and_gives_them_back`, `…__a_page_read_wakes_the_window` | massimo = 500 |
| 2. **R, solo il tipo**: `Vec<Arc<Row>>`, nessun riuso, nessun cambio visibile | 12 file di produzione, 10 di test, 200-300 righe quasi tutte meccaniche | nessuno: tutta la suite deve restare uguale; memoria e scansioni misurate prima e dopo | annullare il commit (grande ma meccanico) |
| 3. **R0** | 6 file, 180-280 righe | `repo_refresh__staging_keeps_the_rows_and_the_lanes`, `…__a_history_no_longer_shallow_is_read_again`, `…__a_reftable_repository_shows_a_new_commit`, `…__a_detached_worktree_moves_its_label`, `graph_select_commit__a_stage_in_a_stopped_rebase_still_follows_the_commit`, `large_repo_performance_report__opening_reads_the_history` | condizione sempre falsa |
| 4. **R, il riuso** | 4 file, 150-250 righe | `repo_refresh__leaving_a_path_filter_reads_the_real_parents`, `…__rows_read_by_git_are_never_reused`, `…__a_refresh_reads_only_the_new_commits_from_their_objects`, `…__reused_rows_are_those_of_a_read_from_the_objects` (storie generate, tutte le viste) | non passare le righe vecchie |

**Ordine più sicuro: 0, 1, 2, 3, 4**, ogni passo un commit che sta in piedi da solo. Il passo 4 è l'unico che può mostrare una storia sbagliata: va per ultimo e si spegne con
una condizione. R0 si può anticipare al 2 se si accetta che, quando la riga delle modifiche compare o sparisce, si faccia come oggi.
Documenti da aggiornare: `docs/spec/features/graph.md` (`graph.load-more`: «500 more rows», accettazione), scheda `repo.refresh`, `docs/ARCHITECTURE.md:541, 759`, `CHANGELOG.md`.

## 6. Che cosa migliora gratis

1. **Il picco durante un aggiornamento**: oggi convivono righe vecchie e nuove, testi compresi. Con R le nuove sono puntatori: 150-200 MB in meno a 300 000 righe [S: il prototipo aggiunge 200 MB
   per una copia]. Di contro ogni riga pesa 32 byte in più: 10 MB a 300 000, 48 sul kernel [S].
2. **File precedente / seguente** (`app.rs:5601`): oggi copia tutte le righe e i loro testi sul thread della finestra, a ogni pressione. Con R diventa una copia di puntatori. Si può anche correggere subito,
   clonando solo `working`: due righe.
3. **Liberare le righe vecchie**: oggi 20-110 ms di lavoro su un thread (`worker.rs:39`); con R si libera solo ciò che è sparito.
4. **La prima pagina tenuta**: oggi copia tutti i commit due volte, una nel tenerla e una nel darla, con il lucchetto preso (`repo.rs:1259-1300`). Condivisa costa quasi niente, e gli 8 MiB coprono più righe.
5. **Codifiche lasciate a git**: un processo in meno a ogni aggiornamento, che su Windows con antivirus si sente.
6. **La pagina disposta in anticipo** (`full_layout.rs:211`) può tenere gli `Arc` invece di copiare hash e genitori, e confrontarli per indirizzo: meno lavoro nel fotogramma peggiore di G.
7. **Allungare il vettore**: con `Arc` si spostano 8 byte a riga invece di 136.
8. **Il commit seguito durante un rebase** (`FollowFrom`, 2 000 righe) non costa più una copia viva dei testi.
9. **Con G**, meno riletture intere sulle storie con date invertite, e meno pagine rifatte da git.

## 7. Che cosa peggiora di sicuro

1. Tenere giù *Fine* o la barra carica molto di più in pochi secondi, e da lì **ogni commit, fetch o cambio di ramo costa di più** (1,7-3,1 s a 300 000 righe) finché non si chiude la scheda.
2. Una scheda con anche una sola pagina caricata non resta pronta (`repo_tabs.rs:934`): al ritorno si rilegge tutto. Con G succede con più righe.
3. Il fotogramma in cui arriva una pagina: 35-38 ms su Windows contro 28-32 [M].
4. Chi scorre fino alla riga 4 000 ne ha 8 000 circa.
5. 32 byte in più a riga, e un salto di memoria in più in ogni scansione.
6. Il codice ha una distinzione in più da ricordare: righe riusabili e no.

## 8. Dubbi

| Dubbio | Prova |
|---|---|
| Quanto costa passare le righe al thread (2.4) | misurare la copia di 300 000 e 1 510 633 `Arc` a freddo, sui due nodi |
| Se le 54 segnalazioni sono tutte | `cargo check --all-targets` sul ramo del passo 2 |
| Se le corsie alla prima modifica fermano davvero la finestra | il test del passo 0, poi la finestra vera a 300 000 righe |
| Quanto rende R0: il resto dell'aggiornamento è stimato in 0,04-0,1 s a 300 000 righe | stage di un file con tutto caricato, prima e dopo |
| Il fotogramma con *Find* aperto e una pagina da 16 000 | `bench_graph_navigation` con `CTRLGIT_BENCH_SEARCH`, su Windows |
| La soglia di 1 s per «si susseguono» con la rotella e il trackpad | finestra vera, scorrimento simulato |
| Se un repository reftable oggi si aggiorna da solo dopo un commit nel terminale (l'impronta non lo vede) | `git init --ref-format=reftable`, commit nel terminale, aspettare l'aggiornamento periodico |
