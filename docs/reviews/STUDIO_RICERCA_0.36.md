# Studio della ricerca corretta (0.36, passo 6)

Stato: **fatta il 28/12/2026**; [com'è andata](#comè-andata) è in fondo. È il passo 1 della voce *La storia lunga* in [`docs/ROADMAP.md`](../ROADMAP.md); le decisioni di Matteo sono lì e qui non si riaprono.
La tabella di partenza è la 1.2 di [`opzione2-ricerca.md`](ANALISI_F1_F6_dati/opzione2-ricerca.md). Codice letto e provato su `e6c40f7a`, git 2.56.0, Linux.

## In una pagina

**Il problema.** Nella casella di ricerca del grafo ci sono due ricerche, *Find* e l'imbuto, e alla stessa domanda rispondono in modo diverso. Tutte e due sbagliano senza dirlo: *No results* per un commit che
c'è, un filtro scritto male ignorato, un conteggio che è di un'altra domanda.

**Che cosa ho trovato.** I difetti della tabella ci sono ancora tutti: li ho riprovati con 33 test scritti prima del codice, e 31 cadono sul codice di oggi.

**La strada.** Una regola sola, scritta in un posto solo del nucleo. *Find* la applica alle righe caricate; l'imbuto a tutti i commit che il grafo può mostrare. git non cerca più: elenca i commit, e CtrlGit li guarda
mentre arrivano. Così spariscono insieme le differenze fra le due ricerche, il tetto sui commit letti, le date sbagliate, il `.mailmap` e la lingua del sistema.

**Il costo.** Un solo `git log` per ricerca invece di due (tre o quattro con un codice): su Windows circa 50–150 ms in meno. Il tempo resta quello di oggi, perché git legge comunque ogni commit ([misure](#misure)).

## La regola

- **Parole** in qualunque ordine, ognuna dove capita; **fra virgolette** la frase, anche se nel messaggio va a capo. Maiuscole e minuscole uguali, anche con gli accenti, su ogni sistema.
- **Dove**: oggetto, autore, email (del commit e del `.mailmap`), inizio del codice da 4 caratteri. L'imbuto guarda anche nel corpo e nei nomi di rami, tag e stash.
- **Filtri**: `author:`, `since:`/`after:`, `until:`/`before:`, `regex:` e `/…/`, in maiuscolo o minuscolo. Le date sono quelle d'autore, come nella colonna. Le espressioni guardano una riga per volta, come `git log --grep`, e
  non guardano nel codice del commit.
- **Un filtro non capito è detto** e non trova niente: grigio se non è finito (`author:`, `since:2026-0`), rosso se è sbagliato (`since:20260101`, `regex:[`).

## Riga per riga

«Oggi» è riprovato; il test è quello che cade adesso. `find__` sta per `graph_find__`, `filter__` per `graph_filter_search__`.

| Domanda | Oggi | Dopo | Test |
| :--- | :--- | :--- | :--- |
| Una parola | *Find*: *No results* anche se il commit è più in basso o ha la parola nel corpo. Imbuto: la riga non dice perché è stata trovata | *Find* dice dove ha guardato (*None in 1,000 loaded*) e offre *Search the whole history*. Nell'imbuto la riga mostra il pezzo di messaggio, il ramo o il nome che ha risposto | `find__no_match_says_it_looked_in_the_loaded_commits_only`, `filter__a_commit_found_by_another_name_or_its_body_says_why` |
| `add`, `123` | *Find* accende ogni commit che li ha in mezzo al codice; l'imbuto quelli che cominciano così | solo dall'inizio e da 4 caratteri | `find__` e `filter__a_short_word_of_hex_digits_is_no_hash` |
| `usb fix` | l'imbuto cerca solo la frase | tutte e due le parole | `filter__several_words_are_found_in_any_order` |
| `"oggetto uno"` | l'imbuto cerca anche le virgolette: 0 | la frase | `filter__a_phrase_in_quotes_is_found_as_written` |
| Frase a cavallo di un a capo | l'imbuto non la trova | trovata | lo stesso |
| `perché` / `PERCHÉ` | l'imbuto dipende dalla lingua di sistema | uguali ovunque | `filter__letters_with_accents_match_whatever_the_system_s_language` |
| `perche` per `perché`, accento composto | non trovati | **resta così** | frase nella guida |
| Codice che esiste ma non è nel grafo | *Find*: *No results*. Imbuto: lo mostra senza dirlo | l'imbuto lo mostra e dice *not in the graph* (da 7 caratteri: più corti sono parole) | `filter__a_hash_outside_the_graph_is_found_and_said` |
| Codice di un file | 0 | **resta così** | frase nella guida |
| Codice e una parola | imbuto: 0 | tutti e due | `filter__a_hash_and_a_word_find_the_commit_with_both` |
| Nome di ramo o tag | l'imbuto mostra anche la punta di rami nascosti o fuori dal *solo* | solo i nomi che il grafo mostra, anche quando il commit è di un altro ramo | `filter__the_name_of_a_ref_not_shown_finds_nothing` |
| `author:` con un `.mailmap`, e il nome senza prefisso | il nome vecchio dà 0, quello nuovo ne perde | tutti e due i nomi, in tutte e due le ricerche | `find__a_name_of_the_mailmap…`, `filter__a_name_from_the_mailmap…` |
| `author:rossi login`, `regex:foo` | l'imbuto guarda solo i 2 050 commit più recenti, e non dice che è parziale | tutta la storia | `filter__an_author_and_a_word…`, `filter__a_regex_match_older…` |
| Due `author:` | la stessa persona deve averli tutti e due; git ne vuole uno | **resta così** | frase nella guida |
| `since:`, `until:` | l'imbuto passa prima da git, che usa la data di commit e si ferma al primo orologio storto | data d'autore, tutta la storia | `filter__dates_are_the_author_s` |
| `since:20260101`, `since:ieri`, `author:` appena scritto, `regex:[` | ignorati: *Find* trova tutto e sceglie la prima riga | detto; niente si accende, niente si sposta | `find__a_filter_not_understood_is_said_and_selects_nothing` |
| `Author:Ana` | per l'imbuto è testo | è un filtro | `filter__a_filter_s_name_is_read_in_any_case` |
| `regex:\S+` | *Find* fa il contrario; non guarda l'email | come scritta, email compresa | `find__a_regex_is_read_as_typed_and_sees_the_email` |
| `/fix bug/` | spezzata allo spazio | un'espressione sola | `filter__a_regex_between_slashes_may_hold_spaces` |
| `usb path:src` | cercato come testo: 0 | detto: *path: goes alone, then Enter* | `a_question_that_cannot_be_asked_says_why` |
| Storia tagliata (*shallow*), byte latin1 senza intestazione | non cercati, senza dirlo | **resta così** | frase nella guida |
| `path:src` prima di Invio | rosso, e una ricerca a lettera | *Enter shows only this path*, nessuna ricerca | `find__a_filter_not_understood…` |
| Imbuto con un filtro per percorso acceso | ignorato; il numero è quello del percorso | cerca fra i commit di quel percorso | `filter__with_a_path_filter_it_searches_the_commits_of_the_path` |
| Corpo del messaggio accanto a un filtro | non guardato | guardato | `filter__a_word_of_the_body_is_found_beside_a_filter` |

E i difetti di movimento:

| Difetto | Dopo | Test |
| :--- | :--- | :--- |
| D13: ogni aggiornamento con l'imbuto rimette la prima riga, e chiude il diff aperto | si sceglie la prima riga solo per una domanda nuova, e solo se intanto non hai scelto altro | `filter__a_refresh_keeps_the_commit_selected_and_closing_stays_on_it`, `filter__a_stage_and_a_commit_of_the_terminal_leave_the_diff_open` |
| Con l'imbuto acceso, un commit scelto che **non** è fra i trovati (un clic su un ramo) è dato per sparito, anche tornando sulla scheda o con un rebase fermo | «non trovato» non vuol dire «sparito»: resta scelto | `filter__a_commit_not_among_the_found_stays_selected` |
| Arrivare in fondo ai trovati rifà la ricerca, e le prime due volte non aggiunge righe | ogni volta ne aggiunge 500; la ricerca intera resta fino al passo 2 | `filter__the_end_of_the_found_brings_more_of_them` |
| Chiudere l'imbuto può passare a un altro commit, e non ci porta | resta su quel commit e il grafo ci scorre; se non è caricato carica fino a lì. Se nel frattempo è stato riscritto o tolto, non si sceglie un altro commit | gli stessi, e `filter__closing_on_a_commit_not_loaded_reaches_it` |
| Il bottone dell'imbuto, spento, sceglie il primo trovato | resta sul commit scelto | `filter__turning_the_funnel_off_keeps_the_commit_selected` |
| Invio con l'imbuto rifà la ricerca | va al trovato dopo, come in *Find* | `filter__enter_goes_to_the_next_found` |
| Il contatore è di un'altra domanda | *Searching…* finché le righe non sono di quella scritta | `filter__the_counter_says_searching…` |
| git che fallisce dà 0 | ciò che ha trovato resta, e l'errore è detto | `filter__a_git_that_fails_is_said_not_zero_results` |
| Esc durante la ricerca lascia l'elenco filtrato | ferma git e riporta la storia intera | `filter__esc_during_a_search_brings_the_whole_history_back` |
| Una ricerca superata continua fino in fondo | fermata a una lettera nuova, a Esc, al cambio di scheda, all'aggiornamento dopo un'azione, alla chiusura | `filter__a_search_nobody_waits_for_is_stopped` |

## Il disegno

1. **`ctrlgit-core/src/commit_search.rs`**, nuovo: legge la domanda e confronta un commit. Lo usano tutte e due le ricerche, quindi non possono divergere.
2. **La ricerca a flusso**, nello stesso file: un `git log` con il messaggio intero, dagli stessi punti di partenza del grafo (una funzione sola per i due). Un commit alla volta: in memoria c'è solo ciò che è stato trovato. Al
   tetto (2 000 trovati) git viene fermato, ed è detto con il *+*.
   **A storia ferma non si rifà**: un aggiornamento tiene la risposta che c'è se rami, tag, stash, `HEAD`, configurazione e `.mailmap` non si sono mossi. Senza, con `author:` o `regex:` accesi ogni stage sul kernel passerebbe da 2 a 16 s,
   perché l'elenco delle modifiche aspetta la ricerca.
3. **`git/mailmap.rs`**, nuovo: *Find* ha solo i nomi grezzi delle righe. Il `.mailmap` si legge una volta per lettura completa, con le regole di git e senza avviarlo (tranne `mailmap.blob`, se è impostato); un test a casi generati lo confronta con `%aN`. L'imbuto usa i nomi che
   dà git.
4. **Fermare davvero.** La lettura a flusso ora ferma git **con ciò che ha avviato**: su Windows `git.exe` può essere un lanciatore, e fermare solo lui lascia vivo quello vero.
5. **La domanda parte dopo 200 ms senza lettere**, o con Invio: una parola scritta di seguito è una ricerca, non sette.
6. **Una lettura alla volta**: la ricerca superata si ferma, poi parte la nuova. Non si accumulano letture dello stato.

**Processi git**: uno per ricerca. Due in più solo per un codice di almeno 7 caratteri che non è nel grafo; uno in più in *solo*, se c'è uno stash fatto lì.
**Disco**: per lettura completa, un'occhiata al `.mailmap`. Niente per fotogramma o per lettera.

## Scelte mie, da dire e non da chiedere

- **Imbuto e filtro per percorso insieme**: si combinano. L'alternativa era dire «prima togli il filtro».
- **Chiudere su un commit molto lontano**: oltre 50 000 commit più in basso (il massimo di *Initial Commits to Load*) non si carica tutto. Il commit resta scelto con i suoi dettagli, e la barra dice quanto è lontano. Il salto vero è il passo 2.
- **Le espressioni non guardano nel codice del commit**: `regex:[0-9]{4}` accenderebbe quasi tutto.
- **Un commit perso si trova dal codice solo da 7 caratteri** (oggi da 3): `dead` o `2026` sono parole. Dentro il grafo ne bastano 4.
- **Due `author:`** restano «tutti e due»: git ne vuole uno. È la regola delle parole.
- **L'imbuto non segue *First-Parent***, com'è oggi: cerca in tutta la storia dei rami mostrati.

## Che cosa resta fuori

È dei passi 2–6: quando la storia si muove la ricerca riparte da capo, e intanto l'elenco delle modifiche aspetta; i risultati a mano a mano; il conto oltre 2 000; i salti a un commit lontano.

## I passi

| Passo | Che cosa | Taglia |
| :--- | :--- | :--- |
| 1 | la regola, `.mailmap`, *Find* | S–M |
| 2 | l'imbuto a flusso, errori, codice fuori dal grafo, percorso | S–M |
| 3 | fermare, contatore, Invio, selezione, chiusura | S–M |
| 4 | misure, contro-revisione, suite | S |

## Misure

Prima, sul codice di `e6c40f7a`, in release, sul nodo Linux. I tempi comprendono la lettura dello stato. Banco: `crates/ctrlgit-core/tests/bench_commit_search.rs`. Il «dopo» è in [com'è andata](#comè-andata).

| Domanda nell'imbuto | 300 000 commit | Kernel, 1,5 milioni | Che cosa guardava |
| :--- | ---: | ---: | :--- |
| `usb` (più di 2 000 trovati) | 1,2 s | 14,5 s | tutto |
| `zzzqq` (niente) | 1,9 s | 25,2 s | tutto, due volte |
| `usb fix` | 1,9 s | 25,2 s | solo la frase |
| `author:torvalds usb` | 0,2 s | 2,0 s | **solo** 2 050 commit di Torvalds |
| `regex:^usb.*hub` | 0,1 s | 1,3 s | **solo** gli ultimi 2 050 commit |

Un solo `git log` con tutti i messaggi, senza filtri: 1,6 s e 16,5 s. Quindi le prime tre righe scendono, o si fermano prima al tetto; le ultime due **salgono a tutta la storia**, che è il punto. *Find* su 300 000 righe caricate: 35–79 ms
a lettera, sul filo della finestra.

## Le prove prima del codice

Sul codice di oggi cadono 14 test su 16 in `crates/ctrlgit-core/tests/commit_search.rs` e 17 su 17 in `crates/ctrlgit-ui/src/app/e2e_tests/commit_search.rs`. I due che passano descrivono ciò che già va bene (due `author:`, e il *+*
quando i trovati di un filtro superano il tetto).

## Che cosa ha cambiato la contro-revisione dello studio

Un lettore indipendente ha provato a smentirlo, con git 2.56.0 e 2.39.5. Ha trovato, ed è già corretto qui sopra:

- la selezione si perdeva ancora se il commit scelto non era fra i trovati (tre strade: un ramo, il ritorno su una scheda, un rebase fermo);
- i nomi dei rami nascosti rispondevano ancora, se il loro commit era anche di un ramo mostrato;
- una ricerca fermata sarebbe sembrata una lettura fallita (*Failed to refresh repository*): ora è un esito a parte;
- arrivare in fondo ai trovati non era né corretto né detto;
- `usb path:src` era ancora ignorato;
- con `author:` acceso ogni stage sarebbe diventato più lento: da qui la risposta tenuta a storia ferma;
- il codice di un tag annotato non trovava più il suo commit; `author:"Rossi <ana@"` non trovava; due spazi che git non toglie nel `.mailmap`;
- il test dell'oggetto mancante chiedeva troppo: git perde anche il commit **sopra** il buco, perché legge i genitori prima di scriverlo.

## Com'è andata

| Domanda nell'imbuto | 300 000 commit: prima → dopo | Kernel: prima → dopo |
| :--- | ---: | ---: |
| `usb` (più di 2 000 trovati) | 1,2 → 0,3 s | 14,5 → 2,0 s |
| `zzzqq` (niente) | 1,95 → 1,6 s | 25,2 → 16,7 s |
| `usb fix` | 1,9 → 0,7 s | 25,2 → 2,7 s |
| `author:torvalds usb` | 0,2 → 1,6 s (24 → 758 trovati) | 2,0 → 14,7 s (16 → più di 2 000) |
| `regex:^usb.*hub` | 0,1 → 1,6 s (2 → 132) | 1,3 → 16,5 s (2 → 523) |

*Find* su 300 000 righe: 74 → 50 ms, 35 → 19 con `author:`. Memoria uguale. Processi git per ricerca: 2 → 1.

**La prima versione passava i test e aveva ancora undici difetti**, trovati da un lettore indipendente: un falso *Failed to refresh repository* tornando su una scheda, la ricerca che falliva con un ramo senza commit e uno
nascosto, quella che non si fermava cambiando percorso o *solo*, un commit corretto che restava scelto. Correggendoli ne ho portati cinque nuovi, trovati dal secondo lettore: il peggiore seguiva un commit riscritto alla sua «nuova
versione», e con due commit dello stesso autore nello stesso secondo sceglieva quello sbagliato. Ora non sceglie mai un altro commit, e la distanza si misura nel grafo vero, nel suo ordine.
Una terza lettura delle sole ultime correzioni ha trovato ancora una regressione (con *First-Parent History* Esc toglieva la scelta) e casi rari, chiusi con i loro test.
La quarta, sull'ultimo commit, ne ha trovati sei: oltre i 50 000 commit uno riscritto era creduto «troppo in basso», e quello che *First-Parent* o un ramo nascosto non mostrano si perdeva a F5. Ora la domanda è una sola, posta a
git: un ramo, un tag, uno stash o `HEAD` ha ancora quel commit? Se nessuno, si lascia; altrimenti resta scelto, e lo si richiede quando i riferimenti si muovono. La mia prima correzione cambiava la regola per ogni commit scelto, e la
quinta lettura l'ha fermata: lasciava scelti commit spariti davvero. L'eccezione vale solo per il commit con cui si chiude la ricerca.

Quella domanda sul Kernel, per un commit del 2009, costa 2,8 s con il commit-graph e 10 senza; gira su un suo filo, la finestra non aspetta, ma non si interrompe. Per un commit recente 0,04 s.

**Windows** ha trovato subito una cosa che su Linux non si vede: il codice non compilava.

**Suite** sul codice finale (`b155e162`, 28/12/2026): Linux 4 277 passati, 0 caduti, 57 ignorati; Windows 4 103 passati, 0 caduti, 58 ignorati; clippy pulito su tutti e due. **Non verificato**: macOS, dove la
suite gira sulla CI dopo il push; la finestra vera su Windows. Su Linux la finestra vera è stata guardata prima delle correzioni delle letture, che hanno solo i test.

**Resta fuori**, nel passo 2 della storia lunga in [`docs/ROADMAP.md`](../ROADMAP.md): quando la storia si muove la ricerca riparte da capo e l'elenco delle modifiche la aspetta; altri 500 trovati si cercano da capo; il commit
sopra un oggetto mancante; due casi rari con *First-Parent*, trovati dall'ultima lettura, in cui il commit scelto fra i trovati perde la scelta. Il pezzo di messaggio che dice perché una riga è stata trovata sta dopo il titolo: in una finestra stretta può non vedersi.

