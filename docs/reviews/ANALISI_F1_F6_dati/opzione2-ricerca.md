# Opzione 2, la ricerca nel grafo: che cosa succede oggi, quattro forme, rischi

Dati di [`ANALISI_F1_F6.md`](../ANALISI_F1_F6.md), scritti **prima** delle misure sull'opzione 2. Le misure fatte dopo (documento, sezione 3) danno i tempi veri della forma B, corpo e camminata compresi: è più veloce di git.

Codice di `3efb703d`, 23/12/2026, git 2.56.0 su Linux. Sola lettura, nessuna build, nessuna misura di tempo mia.

Certezza accanto a ogni voce: **[P]** provato con git in repository usa e getta · **[L]** letto nel codice · **[M]** misurato
dalla sessione, non da me · **[S]** stimato, con il conto · **[?]** da provare, con il modo.
Nessuna prova mia passa dall'app: dove scrivo [P] sul comportamento di CtrlGit, ho eseguito gli stessi comandi git del codice e
letto il resto.

Percorsi abbreviati: `ui/` = `crates/ctrlgit-ui/src/`, `core/` = `crates/ctrlgit-core/src/`.

---

## Parte 1. Che cosa succede oggi

### 1.1 Le due ricerche non fanno la stessa domanda [L]

| | *Find* | Imbuto senza filtri | Imbuto con un filtro (`author:`, `since:`, `regex:`, `/…/`) |
|---|---|---|---|
| Dove | righe caricate (1 000 all'apertura) | tutta la storia delle ref mostrate | i 2 050 commit più recenti **dopo** il solo filtro autore/data di git |
| Parole | tutte, in qualunque ordine | la **frase intera**, com'è scritta | tutte, in qualunque ordine |
| Campi | oggetto, autore, email, hash (**in qualunque punto**) | messaggio intero; oppure autore; nomi di ref; stash; inizio dell'hash | come *Find* |
| Corpo del messaggio | no | sì | no |
| Ordine | quello del grafo | data d'**autore** | data d'autore |
| Codice | `ui/app/graph_search.rs:414`, `core/repo.rs:2460` | `core/repo.rs:2584-2740` | `core/repo.rs:2521-2590` |

Se nella domanda c'è un filtro valido, l'imbuto passa quindi alle regole di *Find*: smette di guardare nel corpo e nei nomi di ref.

### 1.2 Domanda per domanda

«git» = `git log -i --fixed-strings --grep=<domanda>` oppure `--author=<domanda>`.

| Domanda | *Find* | Imbuto | git | Sbagliato o parziale senza dirlo |
|---|---|---|---|---|
| Una parola, `zebra` | oggetto, autore, email, hash delle righe caricate | messaggio intero, autore, nomi di ref | messaggio intero [P] | *Find*: *No results* in rosso anche se il commit esiste più in basso o ha la parola nel corpo. L'imbuto trova per il corpo o per `Signed-off-by:` senza che la riga dica perché [P] |
| Parola breve fatta di cifre `0-9a-f`: `add`, `bad`, `123`, `12` | anche ogni commit il cui hash la contiene **ovunque** | solo hash che cominciano così, da 3 caratteri | no | *Find*: falsi trovati. Nel repository di CtrlGit, 1 115 commit: `12` ne trova 141 solo per l'hash, `add` 12 oltre ai 49 veri, `123` 5 su 5 falsi [P]. In tutta la storia il conto diventa inutile: `add` circa 2 800 falsi su 300 000 commit, 14 000 sul kernel [S: 0,92 % degli hash] |
| Due parole, `usb fix` | tutte e due, in ogni ordine | solo la frase `usb fix` | come l'imbuto | l'imbuto **non** trova `fix usb hub` [P] e *Find* sì: accendere «tutta la storia» fa trovare **meno** |
| Frase, `oggetto uno` | le due parole, anche lontane | la frase | la frase [P] | *Find* più largo del previsto |
| Frase fra virgolette, `"oggetto uno"` | la frase esatta | cerca **anche le virgolette**: 0 risultati | 0 [P] | imbuto: *0* per una frase che c'è |
| Frase a cavallo di un a capo | trovata se l'oggetto è su due righe | no | no: `--grep` lavora riga per riga [P] | imbuto: non trovata |
| Maiuscole | ignorate | ignorate | ignorate con `-i` | nessuno |
| Accenti, `perché` / `PERCHÉ` | uguali (minuscole Unicode in Rust) | uguali **solo se** la lingua di sistema è UTF-8 | con `LANG=C`, o una lingua non installata, `perché` non trova `PERCHÉ` [P] | imbuto: dipende dalla macchina. Windows e macOS [?]: `perché` contro un commit `PERCHÉ` sui due sistemi |
| `perche`, `elodie` senza accento | no | no | no [P] | coerente; da scrivere in guida |
| Accento composto di due caratteri (nomi da macOS) | non uguale a quello semplice [L] | non uguale [P] | non uguale | raro, muto |
| `[WIP]`, `a.b*c` | testo | testo | testo [P] | nessuno |
| Hash intero o 7 caratteri | trovato solo se caricato | trovato ovunque, **anche fuori dalle ref mostrate** e perso [P per i comandi] | `rev-parse --disambiguate` | *Find*: *No results* per un hash incollato che esiste. Imbuto: può mostrare un commit che nel grafo non c'è, senza dirlo |
| Hash di 3 caratteri | sì | sì: `--disambiguate` accetta anche 2 e 3 caratteri [P] | `--verify` ne vuole 4 [P] | nessuno |
| Hash di un file o di una cartella | no | niente: `git log --no-walk` li salta, uscita 0 [P] | niente | *0* e basta |
| Hash e una parola, `d631450 fix` | tutti e due | la frase | la frase | imbuto: 0 |
| Nome di ramo o tag, `main` | **no** | la punta di ogni ref che lo contiene, anche di rami nascosti o fuori dal *solo* (`repo.rs:2586-2607` non guarda lo scope) | no | *Find* non lo dice; l'imbuto mostra punte nascoste |
| `author:rossi` | nome o email **come sono nel commit** | git con `.mailmap`, poi filtro sul nome grezzo | con `.mailmap` da sé (`log.mailmap` acceso) | **con un `.mailmap`** `author:vecchio` dà 0 e `author:nuovo` perde i commit col nome vecchio, anche se nel grafo si legge *Vecchio Nome* [P per git, L per il filtro dopo] |
| Nome senza prefisso, `nuovo`, con `.mailmap` | nome grezzo | commit che mostrano l'altro nome | come l'imbuto; `%an` resta il nome grezzo [P] | la riga trovata mostra un nome che non contiene la domanda |
| `author:rossi login` | esatto fra i caricati | gli ultimi 2 050 commit di Rossi, poi `login` | `--author` + `--grep`: tutta la storia, tutti e due [P] | imbuto: **parziale, contatore senza «+»** |
| Due `author:` | tutti e due sulla stessa persona | come *Find* | uno **o** l'altro [P] | diverso da git, non scritto |
| `since:` / `after:` | data d'autore | data di commit in git **e** poi data d'autore | data di commit; e si **ferma** al primo commit vecchio, perdendo quelli sotto un orologio storto [P] | imbuto: perde commit che *Find* trova [P] |
| `until:` / `before:` | data d'autore | come sopra | data di commit | `until:` perde i commit scritti prima e ribasati dopo; git ne dà altri [P] |
| `since:20260101`, `since:2026` | letti come secondi dal 1970: agosto 1970, gennaio 1970 | uguale | formati liberi | **tutto** passa, senza avviso [L; date P] |
| `since:ieri`, `since:"2 weeks ago"` | filtro **ignorato**: trova tutto | se è l'unico filtro cerca il testo `since:ieri`: 0; con altri filtri lo ignora | li capisce | *Find*: «1 of 1000»; muto in tutti e due |
| `author:`, `since:` appena scritti | trova **tutto** e seleziona la prima riga | cerca il testo `author:` | — | si vede a ogni lettera, prima di finire |
| `Author:Ana` | è un filtro (la domanda è messa in minuscolo) | **non** è un filtro: testo, 0 | — | diverso fra le due [L] |
| `regex:foo`, `/foo/` | oggetto, autore, hash; **non** l'email | solo i 2 050 commit più recenti | `--grep` con espressione, tutta la storia | imbuto: **parziale, senza «+»**. Il limite è sui commit letti, non sui trovati [P] |
| `regex:\S+`, `\W`, `\D`, `\B` | la domanda è messa in minuscolo **prima**: `\S` diventa `\s`, il contrario (`graph_search.rs:204`, `:415`) | giusta | — | *Find*: risultato **opposto** [L; effetto P con la stessa espressione] |
| `/fix bug/` con uno spazio | spezzata in `/fix` e `bug/` | uguale: testo `/fix bug/` | — | 0 senza motivo; `regex:"fix bug"` funziona [L] |
| Regex non valida, `regex:[` | ignorata: trova **tutto** | cerca il testo `regex:[`: 0 | errore | nessuna delle due dice che è sbagliata (`repo.rs:2432`, `:2441`) |
| Combinazione valida | giusta fra i caricati | tetto di 2 050 prima delle parole | — | come `author:` + parola |
| `path:src` prima di Invio | cerca il testo: *No results* | una ricerca a lettera del testo `path:s…` | — | rosso mentre si scrive una domanda valida; Invio poi va bene |
| Imbuto con un filtro per percorso già acceso | — | **ignorato**: resta il filtro (`graph_search.rs:116-122`) e il contatore mostra le sue righe | — | un numero che non c'entra con la domanda [L] |

### 1.3 Le parti che dipendono da git

| Domanda | Risposta | Certezza |
|---|---|---|
| `--max-count` con `--author`, `--grep`, `--until` | git conta **dopo** il suo filtro: `--max-count=2 --author=rossi` dà due commit di Rossi, anche lontani | P |
| `--max-count` e il filtro di CtrlGit dopo | il limite viene **prima**: con `--max-count=5 --author=ana` e poi «lavoro 3», 0 trovati contro 1 vero | P |
| `log.mailmap` vale per `--author`? | sì, ed è acceso da sé; `%an` resta il nome grezzo, `%aN` quello mappato | P |
| `--grep` | messaggio intero, riga per riga; non le note, non l'intestazione | P |
| Codifiche: ISO-8859-1, Shift_JIS, nome sconosciuto | git converte prima di cercare: trovati con `--encoding=UTF-8` | P |
| Byte latin1 **senza** intestazione | non trovati con `perché`, trovati con la parte senza accenti | P |
| Replace refs | cerca il testo sostituito, mostra l'hash originale | P |
| Grafts, shallow | ciò che è tagliato non è cercato; niente lo dice | P |
| Oggetto mancante | git stampa i primi trovati ed esce con 128; CtrlGit butta tutto (`if let Ok`, `repo.rs:2710`, `:2729`; `unwrap_or_default`, `:2583`): **0 risultati senza errore** | P per git, L per CtrlGit |
| Repository senza commit | uscita 0, niente | P |
| Ordine | git dà la data di commit; CtrlGit riordina per data d'autore (`%at`), ma il commento dice «commit date» (`repo.rs:2737`). Un commit del 2020 ribasato oggi finisce in fondo | P + L |

### 1.4 I difetti già segnalati, ricontrollati [L]

| Difetto | Esito | Dove |
|---|---|---|
| Ogni aggiornamento riseleziona la prima riga | **confermato**, e la vista ci scorre. Non solo una fetch con novità: anche dopo ogni azione di CtrlGit, uno stage compreso, perché `refresh_after_git_action` rilegge tutto | `ui/app/messages.rs:1061-1118`, `ui/app.rs:5698` |
| Una ricerca a ogni lettera | **confermato, attenuato**: mentre una gira le altre si accorpano in una. Ma ognuna è un aggiornamento intero, non si annulla, e **ferma ogni altro aggiornamento periodico** finché dura (24 s sul kernel [M]) | `graph_search.rs:299`, `refresh.rs:356` |
| La chiusura non porta al commit | **confermato**: nessuno scorrimento né caricamento. In più la selezione può **passare a un altro commit**: se un risultato successivo nell'elenco è fra le righe caricate e quello scelto no, è dato per sparito e viene preso il commit che nel grafo ha lo stesso numero di riga. Succede quando data d'autore e di commit non concordano | `graph_search.rs:402`; `refresh.rs:161-193`, `:990` |
| Tetto di 2 000 e contatore | **confermato, più preciso**: il tetto è `max(commit_limit, 2 000)`. «2000+» è giusto senza filtri; con parole o regex dopo un filtro il «+» manca | `repo.rs:823-829` |

**Nuovi**
1. **Il contatore mente mentre cerca**: appena acceso l'imbuto mostra le righe del grafo («1000+»), poi quelle della domanda precedente. Nessun segno che stia cercando (`graph_search.rs:316`).
2. **Arrivare in fondo ai risultati** alza `commit_limit` di 500 e rifà tutta la ricerca. Partendo da 1 000, le prime due volte non aggiungono **nessuna** riga (il tetto resta 2 000), e ogni volta si torna in cima.
3. **Invio con l'imbuto acceso** rifà la ricerca invece di andare al prossimo.
4. **Spegnere l'imbuto dal suo bottone** seleziona il primo trovato, al posto di quello scelto.
5. **Esc durante una ricerca**: l'elenco filtrato arriva comunque e resta fino alla lettura dopo.
6. *Find* a ogni lettera seleziona il primo trovato e ne carica i dettagli.

---

## Parte 2. Le quattro forme

### 2.0 Prima di scegliere: una semantica sola

Con *Find* e imbuto che rispondono in modo diverso, ogni forma che li avvicina rende il difetto più visibile. Proposta:

- tutte le parole, in qualunque ordine; fra virgolette, la frase;
- in: oggetto **e corpo**, autore ed email (grezzi, e mappati dal `.mailmap` se c'è), nomi di ref;
- hash **solo dall'inizio**, da 4 caratteri;
- maiuscole ignorate in Rust, quindi uguali su ogni sistema; regex dal testo com'è scritto;
- date: quella d'autore, che è quella mostrata nella colonna;
- filtro non capito: detto («*since:* wants YYYY-MM-DD»), mai ignorato.

**Che cosa cambia per chi è abituato**

| Cambiamento | Chi se ne accorge |
|---|---|
| Nell'imbuto `usb fix` trova di più | chi contava sulla frase esatta: ora servono le virgolette |
| *Find* non trova più pezzi interni di hash | chi incolla la **fine** di un hash: raro |
| *Find* accende righe per una parola nel corpo, che la riga può non mostrare | tutti: serve un segno («in the message body») |
| Le righe caricate non hanno il corpo intero: ne tengono 200 byte, senza le righe `…-by:` (`core/git/parse.rs:48-70`) | *Find* sul corpo va fatto rileggendo gli oggetti, non dalle righe |

### 2.1 Forma A: solo onestà

**L'utente vede.** Scrive: «2 of 7 · in the 1,000 commits loaded». Non trova: «Not in the 1,000 loaded · Search the whole history» (un clic accende l'imbuto). Con l'imbuto: «Searching…», poi il numero giusto. Regex sbagliata: lo dice.

| # | Punto | Muto? |
|---|---|---|
| 1 | `graph_search.rs:314-339` etichetta | no |
| 2 | `graph_search.rs:316` numero di righe di un'altra domanda: confrontare con `repo.filter` | **sì** |
| 3 | `repo.rs:2521-2590` tetto prima del filtro: leggere git a flusso e fermarsi ai **trovati** | **sì** |
| 4 | `repo.rs:825-829` «ce ne sono altri» | **sì** |
| 5 | `exec.rs:1341` `git_exec_stream` non ha input: le ref (anche migliaia) passano da lì (`repo.rs:1804`) | no |
| 6 | `repo.rs:2583`, `:2652`, `:2710`, `:2729` errori di git buttati | **sì** |
| 7 | `repo.rs:2393-2450` filtri non validi ignorati | **sì** |
| 8 | `graph_search.rs:204` minuscole prima di leggere la regex | **sì** |
| 9 | `repo.rs:2567-2573` `.mailmap` con `author:` | **sì** |

**9 punti, 7 muti** (muto = se la correzione sbaglia, nessuno se ne accorge).
A cui conviene unire i difetti di movimento, che non dipendono dalla forma scelta: **4 punti** (`messages.rs:1061`, `graph_search.rs:299`, `:402`, `refresh.rs:452`).

- **Pro**: nessun modello nuovo; toglie quasi tutte le risposte sbagliate; serve comunque prima di B, C e D.
- **Contro**: resta git (2,2 s a 300 000 commit, 24 sul kernel [M]); resta la doppia semantica se non si fa 2.0; il commit trovato va ancora raggiunto a mano.
- **Rischi**

| Rischio | Come si vede |
|---|---|
| Togliere il tetto senza leggere a flusso | tutta la storia in una stringa: memoria a centinaia di MB [S], finestra viva ma lettura lunghissima |
| `regex:` su tutta la storia non annullabile | ogni aggiornamento fermo finché dura, a ogni lettera |
| Numero giusto in un posto solo | «2000» nel contatore, «2000+» nell'elenco |

- **Test**: `graph_find__no_match_says_it_looked_in_the_loaded_commits_only`, `graph_filter_search__a_regex_match_older_than_the_newest_2050_commits_is_found`, `graph_filter_search__an_author_and_a_word_are_searched_in_all_the_authors_commits`, `graph_find__an_invalid_regex_is_said_and_selects_nothing`, `graph_find__a_capital_class_in_a_regex_keeps_its_meaning`, `graph_filter_search__a_name_from_the_mailmap_and_the_one_in_the_commit_both_match`, `graph_filter_search__the_counter_says_searching_until_the_rows_are_the_querys`, `graph_filter_search__a_git_that_fails_is_said_not_zero_results`.
- **Taglia**: S–M [S]. Solo l'etichetta e gli avvisi: S.

### 2.2 Forma B: l'imbuto legge in process

**L'utente vede.** Accende l'imbuto e scrive: dopo una pausa breve l'elenco si riempie dall'alto, «37 found · 120,000 searched». Una lettera nuova ferma e riparte. Sceglie una riga: i dettagli si aprono subito. *Show in Graph* chiude l'imbuto e va al commit. Esc chiude.

| # | Punto | Muto? |
|---|---|---|
| 1 | `repo.rs:822-830` ramo `Filter::Message` | no |
| 2 | `repo.rs:2507-2740` la ricerca, rifatta | **sì** |
| 3 | `repo.rs:1735` ogni filtro va a git | **sì**: lento, giusto, nessuno lo nota |
| 4 | `inproc_state.rs:142-157` il messaggio c'è solo qui, poi è tagliato: il confronto va fatto dentro | **sì** |
| 5 | `commit_text.rs:103` commit in codifiche lasciate a git: il corpo torna tagliato (`parse.rs:31`) | **sì** |
| 6 | `repo.rs:825-827` commit interni agli stash | **sì** |
| 7 | `repo.rs:1732-1784` stesse punte della vista (solo, nascosti, tag, stash) | **sì** |
| 8 | `inproc_state.rs:337` + `exec.rs:1341` ripiego su git, a flusso e con input | no |
| 9 | `refresh.rs:352-408` ricerca fuori dal thread dell'aggiornamento | no |
| 10 | `refresh.rs:384`, `:484`; `messages.rs:906` risposte di una domanda o di una storia vecchia | **sì** |
| 11 | `messages.rs:1061-1118` prima riga | **sì** |
| 12 | `refresh.rs:423-590` righe aggiunte a mano a mano, «ce ne sono altre» | **sì** |
| 13 | `graph_search.rs:249-380` avanzamento, ferma, Invio e frecce | no |
| 14 | `graph_search.rs:402` chiusura, *Show in Graph* | no |
| 15 | `refresh.rs:109-215` selezione data per sparita | **sì** |
| 16 | `repo_tabs.rs:933`, `:1136`; `repo_view.rs:235`, `:306` cambio di scheda | **sì** |
| 17 | `app.rs:5747-5787` salto al commit | **sì** |

**17 punti, 12 muti.** Il modello da copiare c'è già: *Search Code* (`ui/app/code_search.rs:12-45`, `:124-165`) ha thread, risultati a mano a mano, *Stop* e chiusura che annulla.

- **Pro**: il primo risultato arriva prima della fine e una lettera nuova ferma tutto; nessuna riga in più nel grafo, quindi **le azioni dopo non rallentano**; niente differenze di lingua fra sistemi; niente processi git, che con un antivirus costano; resta valida se un giorno il grafo cambia modello.
- **Velocità: il vantaggio su git non è dimostrato.** I numeri della sessione (0,8 s su tre thread a 300 000 commit, 7,2 sul kernel) partono **dopo** aver messo in ordine tutti i commit e confrontano solo oggetto, autore ed hash, **non il corpo** [L, prototipo `bench.rs`, ricerca «F4»]. I 2,2 e 24 s dell'imbuto comprendono invece la camminata, fatta due volte. Conto onesto [S]:

| | 300 000 commit | kernel |
|---|---|---|
| git, due passate, corpo compreso [M] | 2,2 s | 24 s |
| in process, ordine dal commit-graph + 3 thread | 0,12 + 0,81 = circa 0,9 s | 0,9 + 7,2 = circa 8 s |
| in process, senza commit-graph, ordine e poi 3 thread | 0,85 + 0,81 = circa 1,7 s | 18,4 + 7,2 = circa 26 s |
| in process, una camminata sola, come il grafo di oggi | almeno 1,5 s | almeno 16,5–19 s |

  A tutte le righe in process manca il confronto del corpo. Senza commit-graph sul kernel B può essere **pari o più lenta** di git.
- **Contro**: non si vede il commit nel suo contesto finché non si salta; la strada con git va tenuta per i casi sotto, quindi due motori da tenere uguali.
- **Da non dimenticare**: `a` o `fix` trovano gran parte della storia. L'elenco va limitato, il **conto** no.
- **Rischi**

| Rischio | Come si vede | Come si evita |
|---|---|---|
| Corpo già tagliato | una parola oltre i primi 200 byte dà *0* | test con la parola in fondo a un corpo lungo |
| Due motori diversi | la stessa parola trova 12 commit qui e 9 in un clone shallow | la stessa funzione di confronto anche sui testi di git; test a coppie |
| Risultati della domanda di prima | righe di `fi` sotto `fix` | ogni messaggio porta domanda, storia e scheda |
| Ricerca che non si ferma | ventola accesa a scheda chiusa | annullo nel `Drop`, come *Search Code* |
| Commit interni agli stash | `index on main: …` fra i risultati | filtro già presente, da non perdere [P: git li dà] |
| Oggetto rotto | elenco che finisce prima | dire «stopped at …», non *0* |

- **Test**: `graph_filter_search__in_process_and_git_find_the_same_commits`, `graph_filter_search__a_word_at_the_end_of_a_long_body_is_found`, `graph_filter_search__a_commit_in_shift_jis_is_found_by_its_text`, `graph_filter_search__a_new_letter_stops_the_search_before`, `graph_filter_search__a_refresh_keeps_the_commit_selected`, `graph_filter_search__the_stash_snapshots_are_never_listed`, `graph_filter_search__a_search_left_with_its_tab_stops_and_starts_again_on_return`, `graph_filter_search__show_in_graph_reaches_the_commit_from_its_place_in_the_walk`, `graph_filter_search__a_query_that_matches_everything_counts_all_and_lists_a_page`.
- **Taglia**: M [S]. Una versione ridotta (motore nuovo, risultati tutti insieme nell'aggiornamento di oggi) è S–M, ma tiene il blocco degli aggiornamenti: sconsigliata sopra 50 000 commit.

### 2.3 Forma C: *Find* che prosegue

**L'utente vede.** All'ultimo trovato, Invio: «Looking further… 12,000 commits» e il grafo cresce sotto. Trova: ci va, con le sue linee. Esc ferma e tiene ciò che è caricato. Fine: «No more in the whole history».

| # | Punto | Muto? |
|---|---|---|
| 1 | `graph_search.rs:230-243` oggi Invio all'ultimo torna al primo | no |
| 2 | `graph_search.rs:299-311` tasti; ↑ dal primo oggi va all'ultimo **caricato** | no |
| 3 | `graph_search.rs:314-339` etichetta, avanzamento | no |
| 4 | stato nuovo: `app.rs:714`, `repo_view.rs:235`/`:306`, `repo_windows.rs:266` | no |
| 5 | `refresh.rs:423-480` pagine in catena | no |
| 6 | `refresh.rs:488` pagina scartata: la catena resta ferma | **sì** |
| 7 | `refresh.rs:536` pagina da rileggere tutta: la catena deve riprendere | **sì** |
| 8 | `messages.rs:930` un aggiornamento arriva in mezzo | **sì** |
| 9 | `graph_search.rs:155-180`, `:209` trovati aggiunti e posizione corrente | **sì** |
| 10 | `shortcuts.rs:625` Esc oggi chiude: prima deve fermare | no |
| 11 | `refresh.rs:529` `commit_limit` sale e non scende | **sì** |
| 12 | `repo_tabs.rs:934` scheda profonda non più tenuta | **sì** |

**12 punti, 6 muti.**

- **Pro**: il più naturale; il commit si vede con rami e merge; semantica di *Find*, nessun motore nuovo; vale in ogni vista, anche filtro per percorso, shallow e codifiche, perché usa le righe del grafo; di una pagina cerca già solo le righe nuove.
- **Contro**: niente corpo del messaggio; niente totale; una parola sbagliata carica **tutto**: a 50 000 commit circa 0,5 s con le pagine che crescono, a 300 000 circa 3,6 s, sul kernel 3 minuti e oltre 1,5 GB [M per il caricamento; S che la ricerca aggiunga poco]. Dopo, ogni azione costa 0,4 s, 3,1 s (1,7 con R) e 36 s [M].
- **Senza le pagine che crescono (G) non va fatta**: 3,4 e 21,6 s [M]. Conviene insieme a R.
- **Rischi**

| Rischio | Come si vede | Come si evita |
|---|---|---|
| Catena ferma | «Looking further…» per sempre | ogni uscita di `apply_more_commits` continua o chiude; test con una fetch in mezzo |
| Rileggere tutto a metà | l'avanzamento torna indietro | contare i commit, non le pagine |
| Rallenta tutto dopo | uno stage che prima era immediato ora aspetta secondi | riabbassare `commit_limit` alla chiusura; tetto con domanda |
| La vista salta | scorri mentre cerca e ti riporta altrove | muovere la vista solo al trovato chiesto |

- **Test**: `graph_find__enter_past_the_last_match_loads_pages_until_one_is_found`, `graph_find__escape_stops_the_loading_and_keeps_the_rows`, `graph_find__a_fetch_during_the_loading_goes_on_from_the_new_history`, `graph_find__the_end_of_the_history_is_said_once`, `graph_find__closing_brings_the_commit_limit_back`, `graph_find__previous_from_the_first_match_loads_nothing`.
- **Taglia**: S–M con G già fatta [S].

### 2.4 Forma D: *Find* conta in tutta la storia

**L'utente vede.** «3 of 240…» che cresce, poi «3 of 812». Invio oltre i caricati: «Loading 41,000 commits…», poi il commit nel grafo.

| # | Punto | Muto? |
|---|---|---|
| 1 | motore: `inproc_state.rs:117`, più il **posto** di ogni commit nella camminata | **sì**: l'ordine finale mette i figli prima dei genitori (`repo.rs:1608`) |
| 2 | `repo.rs:833-990` stessa vista del grafo: solo e i suoi stash, nascosti, first-parent, percorso | **sì** |
| 3 | `repo.rs:2460` un confronto solo per righe caricate e lette | **sì** |
| 4 | `commit_text.rs:103` codifiche lasciate a git | **sì** |
| 5 | `exec.rs:1341` ripiego su git con input | no |
| 6 | `repo.rs:1651` stash interni, anche nel conto delle posizioni | **sì** |
| 7 | `refresh.rs:484`, `messages.rs:945` storia cambiata | **sì** |
| 8 | `graph_search.rs:140-215` trovati caricati e non caricati insieme | **sì** |
| 9 | `graph_search.rs:209` numero corrente | **sì** |
| 10 | `graph_search.rs:230` avanti e indietro | no |
| 11 | `app.rs:5747-5787` caricare fino al trovato | **sì** |
| 12 | `graph_search.rs:314` etichetta provvisoria e finale | no |
| 13 | `canvas.rs:4414` righe attenuate perché non ancora cercate | **sì** |
| 14 | `refresh.rs:392`, `:877` ricerca nell'aggiornamento | **sì** |
| 15 | `repo_view.rs:235`, `:306`, `:314` cambio di scheda | no |
| 16 | `graph_search.rs:402`, `shortcuts.rs:625` annullo | no |
| 17 | `refresh.rs:529` righe caricate che restano | **sì** |

**17 punti, 12 muti.** L'inventario della sessione ne conta 15 (8 muti) per F4, ma solo fra i punti esistenti e senza il salto.

- **Pro**: la risposta più completa: totale, posizione, contesto. È dove si arriva se un giorno il grafo tiene l'indice di tutta la storia.
- **Contro**: ha i costi di B (motore, due strade) **e** quelli di C (righe caricate dopo il salto). Il conto riparte a ogni fetch. Con i falsi dell'hash di oggi il totale sarebbe assurdo: 2.0 è obbligatoria.
- **Rischi**

| Rischio | Come si vede |
|---|---|
| Numero di una storia già cambiata | «3 of 812» e Invio porta al quarto |
| Posto sbagliato | carica 41 000 righe e il commit non c'è; nessun messaggio |
| Vista diversa fra conto e grafo | conta commit che in *solo* non si vedranno mai |
| Rifare a ogni fetch | il totale torna a zero ogni pochi minuti; CPU |

- **Test**: `graph_find__the_count_is_the_one_of_a_full_load`, `graph_find__a_match_not_loaded_is_reached_at_its_place`, `graph_find__the_count_follows_solo_hidden_branches_and_first_parent`, `graph_find__a_fetch_during_the_count_starts_it_again_and_keeps_the_current`, `graph_find__a_row_not_searched_yet_is_not_dimmed`.
- **Taglia**: M–L [S].

### 2.5 I casi particolari, per B, C e D

| Caso | B | C | D |
|---|---|---|---|
| Semantica | quella di 2.0, corpo compreso | quella di *Find*: le righe non hanno il corpo | 2.0; col corpo le righe accese vanno prese dalla scansione |
| Ramo solo | cerca solo lì, come oggi per il messaggio; oggi le punte dei nomi escono anche da fuori: decidere | giusto da sé | deve includere gli stash che *solo* aggiunge (`repo.rs:965-985`) |
| Rami nascosti | come sopra; **oggi** con qualcosa di nascosto l'imbuto non cammina gli stash | giusto da sé | stesse punte del grafo |
| First-parent | oggi lo ignora (scritto nella scheda): il trovato può non essere nel grafo → dirlo e offrire *Show the whole history* | giusto da sé | deve seguirlo |
| Filtro per percorso | oggi vince il filtro, muto: vietare o dire | giusto da sé, con git | solo con git |
| Stash e commit interni | stash sì, interni no | già così | già così, ma contano nelle posizioni |
| Shallow, grafts, replace | git (`inproc_state.rs:337`); con shallow dire che la storia è tagliata | come il grafo | git |
| Letture in process spente | git: 2,2 s a 300 000 [M] | come il grafo | git |
| SHA-256, reftable | git: gix non li apre (`inproc.rs:2797`) [L]; prefissi giusti [P] | come il grafo | git |
| Codifiche lasciate a git | un solo `git log --no-walk --stdin` per blocco, col messaggio **intero** | già così | come B |
| Commit nuovi durante la ricerca | l'elenco è di quando è partita; all'aggiornamento riparte tenendo la selezione | la catena riparte dalla storia nuova | il conto riparte |
| Cambio di scheda | si ferma; al ritorno riparte. Una vista filtrata non è tenuta in memoria (`repo_tabs.rs:933`) | si ferma; la scheda profonda si rilegge | si ferma e riparte |
| Chiusura | annulla | annulla, tiene le righe | annulla |

### 2.6 Trovato un commit lontano: come ci si arriva

`select_commit_internal` apre i dettagli **subito**, senza le righe [L]. Per il grafo conta con `git rev-list --count --all ^X`, aggiunge 150 e carica fin lì (`app.rs:5747-5787`). Il conto è «quanti commit non sono antenati di X», non «a che riga sta X».

| Che cosa va storto | Prova | Come si vede |
|---|---|---|
| Conta troppo: ramo nato da una base vecchia | riga vera 11, conto 58 su 61 [P] | carica quasi tutta la storia per un commit vicino: secondi, memoria, azioni lente dopo |
| Conta troppo poco: orologio storto | riga vera 10, conto 0 [P] | se il limite è già a 150 o più non carica niente (`saturating_sub`), nessun messaggio. Raro: 396 coppie nel kernel (commento in `repo.rs:1172`) |
| X fuori dalla vista (first-parent, solo, nascosto, percorso) | non è fra le righe [P] | può caricare tutto, non lo trova, e non lo dice |
| `--all` conta altro | note e ref private in più [P]; gli stash dopo il primo in meno [P] | errori piccoli, coperti dai 150 |
| Una pagina o un aggiornamento in corso | `refresh.rs:431` [L] | rilegge tutto da capo con il limite più grande |
| Un solo tentativo | `load_up_to` non riprova [L] | se il conto non basta, la vista resta dov'è; la richiesta di scorrimento resta accesa e può spostare la vista più tardi, quando la riga arriva (`canvas.rs:2880-2906`) |
| Dopo il salto | `commit_limit` non scende [L] | ogni azione più lenta per il resto della sessione |

**Rimedio che B e D regalano**: la camminata sa già a che posto ha trovato X. Si carica fino a quel posto, senza `rev-list`, se la vista è la stessa. Se non lo è, si dice perché.

---

## Parte 3. Che cosa fanno di solito, e la raccomandazione

**Client grafici** (conoscenza generale e qualche pagina di documentazione pubblica letta oggi; non provati in funzione; nomi e indirizzi omessi per la regola del repository):
- si cerca per messaggio, autore e hash in un campo solo; almeno uno scrive che «messaggio» vuol dire oggetto **e corpo**, e «autore» nome **ed email**;
- due disegni diffusi: evidenziare nel grafo con precedente e successivo, oppure un elenco dei trovati. CtrlGit li ha tutti e due;
- lo strumento grafico distribuito con git evidenzia nel grafo e carica tutta la storia da sé; limitare i commit è una scelta di chi lo avvia;
- un client a terminale ha aggiunto la ricerca in tutta la storia come novità a sé, in sottofondo: segno che cercare solo nel caricato non bastava.

**Editor** (conoscenza generale): il conto «3 of 812» riguarda **tutto** il documento, e Invio all'ultimo torna al primo. Un conto parziale non è atteso: per questo «2 of 7» senza altro, oggi, inganna.

### Raccomandazione

1. **A, con la semantica unica (2.0) e i difetti di movimento, nella 0.36.** Toglie le risposte sbagliate, che sono il danno vero. Con l'etichetta che offre l'imbuto, chi incolla un hash vecchio lo trova già.
2. **Poi B, se la misura la conferma.** Risponde in tutta la storia senza appesantire il grafo, e il salto usa il posto trovato dalla camminata. Prima va misurata per intero: la sua velocità oggi è una stima. Se non batte git, si dà ad A lo stesso comportamento (risultati a mano a mano, *Stop*) leggendo git a flusso.
3. **C no come strada principale.** Paga con le righe caricate un «non trovato», e non cerca nel corpo. È accettabile **solo** se G e R entrano e i repository sono sotto i 50 000 commit.
4. **D dopo**, insieme all'opzione 4: finché ogni salto carica tutte le righe sopra, è il più costoso e il più esposto a errori muti.

L'ordine conta: B prima di 2.0 renderebbe solo più veloci due ricerche che si contraddicono.

**Che cosa mi farebbe cambiare idea**

| Se… | allora |
|---|---|
| a Matteo serve soprattutto **vedere il contesto** (rami e merge attorno), più che trovare | C con G e R, oppure B con *Show in Graph* reso molto comodo |
| i repository veri stanno sotto i 50 000 commit | C costa mezzo secondo ed è la più naturale |
| B col corpo, senza commit-graph, non batte git in modo chiaro (sui due nodi, meglio con antivirus) | basta A con git **a flusso e annullabile**: dà già risultati a mano a mano e *Stop*, con un motore solo |
| rompere la frase esatta nell'imbuto dà fastidio | tenere la frase come prima scelta e le parole sciolte dopo |
| si decide presto per l'opzione 4 | saltare C, fare B in modo che il motore serva a D |

## Dubbi e prove da fare

| Dubbio | Prova |
|---|---|
| Accenti con l'imbuto su Windows e macOS | `perché` contro `PERCHÉ` sui due sistemi |
| **Tempi veri di B**: camminata e corpo compresi, semantica unica. Le misure di oggi non li contano | banco sul confronto vero, 50 000 e 300 000, con e senza commit-graph, due nodi. Va fatto **prima** di scegliere B |
| Quanto pesa la rilettura mentre si scrive | contare le ricerche per una parola di otto lettere nella finestra vera |
| La selezione che passa a un altro commit alla chiusura | test nell'app con date d'autore invertite |
| Le parole sciolte trovano troppo su storie grandi | contare i trovati di dieci domande vere, frase contro parole |

Gli script degli esperimenti non sono conservati.
