# Piano della 0.33

Stato: in corso (approvato da Matteo il 13/12/2026, da `main` a `f2ca2248`, la v0.32.0).

La 0.33 è la **candidata alla 1.0** del percorso in [`PROPOSTA_CRITERI_1_0.md`](PROPOSTA_CRITERI_1_0.md)
(passo 3). La prima voce di quel passo, le git di Debian 12 e Ubuntu 24.04, l'ha già fatta la fase 7 della
0.32. Qui entrano:
- quattro richieste di Matteo del 13/12/2026:
  - i modelli dell'AI che invecchiano: nomi scritti nel codice, e quelli scritti a mano che Antigravity non
    accetta;
  - il menu del commit che sfarfalla sulle etichette tagliate;
  - il *Clear Selections* dello strumento di merge, che pulisce solo il conflitto scelto;
  - ciò che la 0.32 ha lasciato in roadmap;
- le altre voci del passo 3:
  - la revisione dell'interfaccia (menu, palette, impostazioni);
  - gli account veri (criterio 5);
  - le prove dal vivo su Windows (criterio 4);
  - la guida per SmartScreen (criterio 9);
- la revisione mirata e la release. **Dopo la 0.33 non entrano più funzionalità nuove**: parte il periodo
  d'uso di 4 settimane (criterio 7), in cui entrano solo correzioni, la documentazione e l'archivio di
  `docs/reviews/` (criterio 10).

**Come si lavora** (come nella 0.32):
- una fase alla volta, ognuna in una sessione sua, in un worktree tagliato da `main` dopo il merge della
  fase prima;
- ogni fase ha una contro-revisione indipendente;
- **ogni fase lancia la suite completa sul nodo Linux e quella sul nodo Windows** (skill `verify`,
  `windows-node`), anche quando cambia poco codice; una fase di soli documenti non lancia suite
  (memoria `no-redundant-full-suites`), e lo dice;
- una fase che cambia ciò che fa una funzione **prima fa la ricerca** sui client di riferimento (nomi con
  i pseudonimi nei documenti) e propone la regola a Matteo, poi cambia il codice;
- un cambiamento che si vede aggiorna la sua scheda in `docs/spec/features/`, la guida e il
  `CHANGELOG.md` nello stesso commit (R2.7), e `docs/spec/check.sh` dice *no problems*;
- niente si lascia fuori in silenzio: ciò che una fase non fa va chiesto a Matteo o scritto in
  `docs/ROADMAP.md` nello stesso commit;
- il commit si fa sul sì di Matteo; la regia fa il merge `--no-ff`, confronta l'albero del merge con
  quello del ramo e chiede il push.

## Fasi

| Fase | Che cosa | Taglia | Stato |
| :--- | :--- | :--- | :--- |
| 1 | Il menu del commit che sfarfalla sulle etichette tagliate, e i menu larghi quanto la finestra | S–M | fatta: una sola lista di etichette aperta; i menu che nominano qualcosa larghi al massimo 420 punti, le voci intere al passaggio |
| 2 | I modelli dell'AI chiesti al servizio, mai scritti nel codice; il nome scritto a mano passa com'è | M | fatta: ogni nome va com'è a ogni API e CLI (Codex e Copilot compresi); l'elenco accanto al campo lo chiede al servizio (API, `agy models`, `codex debug models`) alla prima apertura; nessun nome nel codice tranne l'alias `gemini-flash-latest`; campo vuoto = modello della CLI, OpenAI/Anthropic/Ollama lo chiedono prima di inviare; i modelli che la 0.32 aveva scelto al posto dell'utente si svuotano una volta (schema 4) |
| 3 | Lo strumento di merge e la fermata: i minori della 0.32, il *Clear* del file intero (prima la ricerca) | M | fatta: *Reset Output* (pulsante e palette, chiede prima); il file aggiunto da un lato solo e il binario cancellato con i loro pulsanti; *Delete the file* 1 processo, *Keep modified version* al più 2; una linea fra numeri e testo dell'*Output*; l'intestazione dell'*Output* senza fascia vuota; il trascinamento dal margine non seleziona; B dice lo stash; la fermata del `--continue` rifiutato da un hook nel terminale; *Continue* senza sommario tiene il diff; *Skip Patch*; il file dopo quello risolto; D3 (la scheda torna com'era) e D6 (limite scritto); lo scorrimento verticale provato da un test |
| 4 | Il trascinamento e lo stato aperto/chiuso: i minori della 0.32, il residuo di I1, le domande D3–D7 | M | fatta: i tag con il remoto (nuvoletta sul tag pubblicato, avviso su quello che il remoto ha su un altro commit, liste lette dopo clone, pull e fetch anche con un remoto che fallisce; *Delete Tag* dice che cosa hanno i remoti); il residuo di I1 (git chiesto su un thread oltre i commit caricati); `merge.ff=false`; il menu senza merge/rebase durante un'operazione; il push e il lease rifiutati dicono *Nothing pushed…* in rosso; il merge rifiutato dopo il checkout lo dice; il tooltip non copre più il menu; *Fast-forward Branch to Its Upstream* (palette e menu); *Force (--force)* legato al repository chiesto; la cartella cliccata col filtro vale per il filtro; D4 resta, D5 la scheda chiusa riparte da capo, D7 la riga del remoto vale per l'upstream (decisioni del 14/12/2026) |
| 5 | I minori tecnici e le misure della 0.32: *Performance Report*, lettura dello stato, git dalla 2.39, tre misure sul nodo Windows | M | fatta: la finestra del *Performance Report* alta quanto lo schermo lascia, con la barra; `scrub` dei percorsi con le barre raddoppiate; i decimali al bordo del 90 %; NaN dà *FAIL*; nessun thread di ricerca per un indice piccolo (60 sottomoduli: 66–69 → 49–51 ms, 0.31.0 47–49); la causa nel log del ripiego; il tag di un tag con ogni git; la costante della 2.54; `ctrlgit-ui` nella matrice con la 2.39.5; il minore 29 nei *Limiti noti*. Misure ([`MISURA_FASE5_0.33.md`](MISURA_FASE5_0.33.md)): 0.31.0 contro 0.30.1 era disposizione (allineati, 2–6 ms), voce chiusa; la finestra durante il refresh resta (varianti misurate, Matteo lascia com'è); l'Hard Reset resta, con la causa dell'albero toccato trovata. La contro-revisione ha trovato un *panic* del walk riportato come *Interrupted* (corretto, con il suo test), il commento della costante 2.54 che si prendeva quello della funzione e una frase della scheda del tag (corretti) |
| 6 | La revisione dell'interfaccia: il documento con le proposte (sola lettura) | L | fatta: [`REVISIONE_INTERFACCIA_0.33.md`](REVISIONE_INTERFACCIA_0.33.md), 52 punti (1 alto, 21 medi, 30 bassi) dalla finestra vera su Linux e Windows, due inventari dal codice e una contro-revisione; l'alto è X1 (la conferma del ramo remoto dal grafo dice *origin* per ogni remote); 29 punti in 6b, 18 in 6c, 5 in roadmap (più il resto di B1, B2 e M4) (decisioni del 14/12/2026) |
| 6b | Le correzioni dell'interfaccia, prima parte: vicoli ciechi e verità, barra, palette e disposizione (29 punti) | L | fatta: i 29 punti, ognuno con un suo test (esiti in [`REVISIONE_INTERFACCIA_0.33.md`](REVISIONE_INTERFACCIA_0.33.md), *Esiti della 6b*); in più la palette riaperta dopo una scelta (il cursore prima del `> `); due contro-revisioni, i loro rilievi corretti; suite Linux 3242 test e Windows 3131, nessuno fallito, clippy pulito su tutti e due; 5 voci in roadmap (decisioni del 14/12/2026) |
| 6c | Le correzioni dell'interfaccia, seconda parte: un'azione, un nome; Impostazioni, glossario e documenti (18 punti) | L | fatta: i 18 punti, ognuno con un suo test (esiti in [`REVISIONE_INTERFACCIA_0.33.md`](REVISIONE_INTERFACCIA_0.33.md), *Esiti della 6c*); i nomi in `labels.rs` con la tabella del glossario, le parole da evitare controllate anche nelle stringhe del codice; due contro-revisioni (codice, 13 rilievi; documenti, 11), tutti corretti; suite Linux 3263 test e Windows 3152, nessuno fallito, clippy pulito su tutti e due; 5 voci in roadmap (decisioni del 15/12/2026) |
| 7 | Gli account veri: GitHub e GitLab.com; Azure DevOps e Bitbucket in *Preview* (criterio 5) | M | fatta: provati nella finestra vera, con un repository e un progetto usa e getta ([`ACCOUNT_VERI_0.33.md`](ACCOUNT_VERI_0.33.md)), *Test Connection*, clone dalla lista, elenco e filtri, checkout, *Create Pull Request…* (bozza e già aperta compresi) e CI su GitHub (con e senza `gh`) e GitLab.com (dalla REST); organizzazioni non provate (l'account non ne ha), `glab` non provato; un difetto trovato e corretto (la palette non trovava i comandi con *merge request*); Bitbucket e Azure DevOps marcati *Preview* dove si sceglie il servizio, con la nota, e nel README; una contro-revisione (1 medio, 8 minori, corretti tranne uno di solo stile); suite Linux 3266 test e Windows 3155, nessuno fallito, clippy pulito su tutti e due; 4 voci di roadmap aggiornate, 2 nuove (decisioni del 15/12/2026) |
| 8 | Le prove dal vivo su Windows dei flussi di tutti i giorni (criterio 4), con ciò che resta del Cestino | M–L | fatta: provati nella finestra vera sul nodo Windows ([`PROVE_WINDOWS_0.33.md`](PROVE_WINDOWS_0.33.md), 28 schermate) il Cestino vero con discard, Hard Reset, stash, pull con autostash, conflitti e restore (anche con il Cestino a 1 MB), l'aggiornamento dell'installer da 0.32.0 con e senza *Open in CtrlGit*, la scala al 125% e al 150%, il portachiavi con un token finto, le prove delle review 2026-11-25/26 e 2026-12-01 (600 sottomoduli, kill dopo 10 s con una condivisione UNC); restore, *Undo Stash Apply* e dialoghi dei sottomoduli dicono il rifiuto del Cestino prima del clic; corretti due difetti trovati qui (lo stash perdeva per sempre una cartella ignorata nominata dal `.gitignore`; lo stato di un clone al posto di un file); due contro-revisioni (6 e 4 rilievi, corretti; uno di gitoxide in roadmap); suite Linux 3281 test e Windows 3170, nessuno fallito, clippy pulito su tutti e due; non provati W7 (un mouse vero), le PR con il portachiavi lento e alla finestra minima, Windows 10 (decisione); 2 voci di roadmap nuove, 9 aggiornate o chiuse; nodo ripulito (decisioni del 15/12/2026) |
| 9 | SmartScreen e `SHA256SUMS.txt` nella guida e nella pagina della release (criterio 9) | S | fatta: la guida (*Installing and First Launch*, nuova sezione in testa), il README (*First launch warnings* e *Check the download*) e la pagina della release (`packaging/release-notes.md`, aggiunto alle note dalla skill `release` e dal workflow) dicono *Windows protected your PC*, *More info → Run anyway* e la verifica con `SHA256SUMS.txt` (`Get-FileHash` o `certutil -hashfile`; `sha256sum -c --ignore-missing`; `shasum -a 256 -c --ignore-missing`), con gli stessi nomi; i comandi Linux provati su file finti; *Smart App Control* e *no file was verified* dalla contro-revisione (1 medio, 4 minori, corretti); `check.sh` *no problems*; fase di soli documenti, niente suite; Gatekeeper, l'avviso di Edge al download e il workflow mai girato in Actions nella voce *Firma del codice* della roadmap (decisioni del 15/12/2026) |
| 10 | La revisione mirata `v0.32.0..main`, poi `/release` lanciata da Matteo | M | revisione fatta, correzioni da scegliere: [`REVISIONE_MIRATA_0.33.md`](REVISIONE_MIRATA_0.33.md), nessun bloccante, 4 importanti (I1–I3 S o S/M, I4 M o S come ripiego; tre regressioni, delle fasi 4, 8 e 6c), 28 minori, 5 punti che c'erano già nella 0.32.0; 5 lettori, 25 percorsi nella finestra vera (22 su Linux, 3 su Windows), due contro-revisioni che hanno riprodotto ogni importante (due punti portati a minori); suite non rilanciate (codice uguale a quello delle suite verdi); le correzioni scelte da Matteo fatte nella 10b, il resto nella voce di roadmap *Correzioni della revisione mirata della 0.33* (decisioni del 16/12/2026) |
| 10b | Le correzioni della revisione mirata scelte da Matteo: I1–I4, D4 e 13 minori | M | fatta: I1 (il push rifiutato con `push.followTags` dice il tag mandato e lo segna fra quelli del remoto, *Push To…* compreso, un `git rev-parse` per tutti i tag), I2 (un clone al posto di un file committato chiede prima, senza il consiglio del `.gitignore` né *Add as Submodule…*; un link non conta), I3 (`` Ctrl+` `` dal tasto fisico, provato a mano su Xvfb con la tastiera italiana), I4 (*Lock LFS File* legge gli attributi con gix come `git check-attr`: 1,3 ms per 1 file, 3,9 ms per 1000, prima lettura fino a 25 ms, sul kernel in release), D4 (la riga di stash senza fast-forward, merge, rebase e reset) e i minori 1, 3, 5, 7, 11, 14, 16, 20, 22, 24, 25, 27, 28, ognuno con il suo test; nuovo controllo `settings_refs.py` in `check.sh`; due contro-revisioni (1 importante e 7 minori, poi 2 minori; tutti corretti); suite Linux 3303 superati, 1 fallito, 44 ignorati, e Windows 3191, 3 falliti (2 test), 45 ignorati: il test della migrazione dei segreti rotto dal minore 27 (corretto dopo, la lib di `ctrlgit-core` 607 superati) e un test del deinit dei sottomoduli instabile su Windows (in roadmap); clippy pulito su Linux e Windows, fmt e `check.sh` puliti; il resto nella voce di roadmap *Correzioni della revisione mirata della 0.33* (decisioni del 16/12/2026) |
| 10c | Rifiniture prima della release: i minori 2, 15, 17 e 19 della revisione mirata, il test del deinit instabile su Windows, la prova nella finestra vera della 10b | S–M | fatta: 17 (tornati a una scheda lasciata con lo strumento aperto su un file risolto altrove, si apre il conflitto dopo, letto dall'indice una volta, senza errori), 19 (il Discard col rifiuto noto prima del clic dice *This discard can't run as things are, and nothing is changed.* e il motivo al presente; i non tracciati col Cestino acceso sono *removed*), 15 (*Restart Conflicts* legge il Cestino su un thread all'apertura e spegne *Put markers back* se rifiuterebbe), 2 (il menu del trascinamento resta nei 420 punti e dentro una finestra stretta), il test del deinit aspetta anche i job; test `conflict_resolve__e2e_a_tab_left_at_a_stop_comes_back_on_the_next_conflict_if_its_file_was_resolved`, `changes_discard__e2e_a_refusal_known_before_the_click_is_said_in_the_present`, `changes_discard__untracked_files_are_not_said_deleted_beside_the_bin`, `changes_discard__a_refused_read_says_it_cannot_run_and_promises_no_bin`, `changes_discard__a_refusal_is_said_before_the_click_in_the_present`, `conflict_restart__e2e_a_bin_that_would_not_keep_the_files_is_said_before_the_click`, `branch_drag_and_drop__the_menu_keeps_to_the_menu_width_inside_a_narrow_window`, tutti falliti prima della correzione; finestra vera su Xvfb (I1, I2, I4, D4, minori 2, 17, 19, sottomenu del commit, tooltip dei tag, palette, *AI Assistant*, *Diff, Blame & Merge*, *Hide/Show Branch*, *Local Ignore*: tutto regge) e su Windows col Cestino di `C:` a 1 MB e poi rimesso a 14 202 (15 e 19 reggono), 25 schermate `10c-` in `REVISIONE_MIRATA_0.33_schermate/`; due contro-revisioni (1 importante, un test unitario non aggiornato, e 3 minori, poi 2 minori: corretti; due residui in roadmap); suite Linux 3310 superati, 0 falliti, 44 ignorati, Windows 3199, 0, 45; clippy pulito su Linux, Windows e macOS, fmt e `check.sh` puliti |

### Fase 1: il menu del commit che sfarfalla

Riprodotto da Matteo il 13/12/2026. Si apre il menu del tasto destro su un commit del grafo, si passa sopra
un'etichetta tagliata con "…" (un ramo con il nome lungo), e l'etichetta si allarga; si va su un'altra
etichetta tagliata, e lì si allarga e si ritaglia così in fretta che quasi non si vede: la riga sembra solo
più scura.

Quale menu sia va stabilito per primo:
- il menu della riga del commit (`graph/canvas.rs`, `popup::context_menu`) non taglia le voci;
- le voci le taglia con "…" solo `window_sized_context_menu` (`popup.rs`, `TextWrapMode::Truncate` alla
  larghezza della finestra). Nel grafo lo usano i menu delle **etichette dei rami** sul commit (ramo
  locale e remoto, `canvas.rs`); nella sidebar, quelli dei rami.

Molto probabilmente Matteo ha aperto il menu di un'etichetta di ramo.

- Prima si riproduce nella finestra vera (skill `run-app`), con un ramo dal nome lungo, e si trova la causa
  fotogramma per fotogramma. Per esempio:
  - il testo intero mostrato al passaggio che cambia la larghezza del menu, e il puntatore che finisce su
    un'altra voce;
  - un sottomenu che si apre e si chiude a ogni fotogramma.
- Entra il **minore 18 della revisione della 0.31** (voce *Revisione dell'interfaccia*): il menu dei rami
  remoti e "Filter Graph by …" con un percorso lungo sono larghi quanto la finestra. Il menu dei rami
  remoti è lo stesso `window_sized_context_menu`. "Filter Graph by …" sta invece in menu
  `popup::context_menu` semplici (`app/compare_view.rs`).
- Skill `performance`: il menu non chiede un ridisegno a ogni fotogramma quando niente cambia.

**Fatto quando:**
- un test e2e, fotogramma per fotogramma, mostra che passando da un'etichetta tagliata all'altra ogni voce
  ha un solo aspetto stabile;
- il testo intero si legge al passaggio del mouse (tooltip), come promette la scheda;
- il menu di `origin/feature` e quello di un file con un percorso di 150 caratteri non superano circa 420
  punti;
- la scheda del menu e il `CHANGELOG.md` lo dicono.

### Fase 2: i modelli dell'AI chiesti al servizio

Segnalato da Matteo il 13/12/2026: Antigravity ha tutti i modelli sbagliati, e anche scrivendo il nome a
mano non funziona.

**La causa**, letta nel codice:
- `normalize_agy_model` (`ctrlgit-core/src/ai.rs`) trasforma **qualunque** nome in uno di 13 nomi scritti
  nel codice, che cerca per parole ("pro", "high", "sonnet"…). Il nome scritto a mano quindi non arriva mai
  ad `agy`.
- Non è solo Antigravity: anche gli altri provider riscrivono o scartano il nome.
  - `claude_cli_model` fa di ogni nome con haiku, opus o sonnet l'alias `haiku`/`opus`/`sonnet`. Alla CLI
    `claude` quindi non si può chiedere una versione precisa.
  - `gemini_cli_model` scarta in silenzio un nome con "argon" o "3.8".
  - `gemini_api_model` riscrive anche per l'API Gemini: "argon", "3.8", "medium", "pro" o "flash" senza
    `gemini-` diventano `gemini-2.5-pro` o `gemini-2.5-flash`. `describe` mostra il nome riscritto.
  - Codex e Copilot non prendono un modello: `takes_model` è falso, il campo è nascosto e `cli_command` non
    passa niente.
  - `AiConfig::sanitize` riscrive un `claude-3*` salvato con il valore di partenza. La migrazione confronta
    `gpt-4o-mini`, `llama3` e `llama3.2`.
- Sotto c'è lo stesso difetto di fondo. `default_model`, `conflict_default_model` e `preset_models` sono
  nomi fissi (per OpenAI `gpt-4o-mini`, `gpt-4.5-preview`; per Gemini `gemini-1.5-pro`…), come gli esempi
  del testo d'aiuto di *Model Identifier* (`settings/ai.rs`). Tutti invecchiano a ogni uscita di un
  provider.

**La strada proposta**, comune a tutti i provider; la ricerca della fase la conferma prima del codice:
1. **Il nome scelto passa com'è.** Niente traduzioni né "normalizzazioni": spariscono
   `normalize_agy_model` e `gemini_api_model`, e la riscrittura di `claude_cli_model` e `gemini_cli_model`.
   Un nome che il provider rifiuta dà il suo messaggio d'errore, non un altro modello.
2. **La lista dei modelli si chiede al servizio**, che è la via standard. Sono le API pubbliche dei
   provider, da confermare nella ricerca con la loro documentazione:
   - OpenAI e i servizi compatibili (*Custom*): `GET /v1/models`;
   - Anthropic: `GET /v1/models`;
   - Gemini: `models.list`;
   - Ollama: `GET /api/tags`.

   La lista si legge in background quando si apre la pagina *AI Assistant* o con un pulsante *Refresh
   Models*, si tiene in memoria per la sessione e riempie un campo a scelta. Resta sempre possibile
   scrivere un nome a mano. Che cosa deve dire la ricerca:
   - OpenAI dà anche modelli che non scrivono testo (embedding, voce, immagini), senza un campo che lo
     dica: la lista va filtrata;
   - Anthropic e Gemini rispondono a pagine;
   - Gemini dà i nomi con il prefisso `models/`, e va tenuto solo ciò che supporta `generateContent`;
   - Ollama elenca solo i modelli scaricati;
   - l'indirizzo della lista si ricava da un endpoint salvato che può finire in `/chat/completions` o in
     `/api/generate`.
3. **Le CLI** (`agy`, `claude`, `copilot`, `gemini`, `codex`): il valore di partenza è **il modello di
   partenza della CLI stessa** (nessun `--model`), che si aggiorna con la CLI. Un nome scelto
   dall'utente passa con `--model` (o l'opzione di quella CLI). Per Codex e Copilot, che oggi non
   prendono un modello, è un comportamento nuovo, quindi è una domanda per Matteo (sotto). La lista si
   chiede alla CLI se ha un comando non interattivo per elencarli (`claude`, `gemini` e `codex`
   sembrano non averlo); altrimenti c'è il campo libero.
4. **Nessun nome fisso nel codice**: niente `preset_models`, e nessun valore di partenza che sia un modello
   preciso. Dove un'API vuole per forza un nome, si usa un alias del provider che segue l'ultima versione,
   se c'è, o il primo della lista letta. *Model for Conflicts* vuoto vuol dire "come il modello dei
   messaggi".
5. **Le configurazioni salvate** con un nome di prima restano come sono: `sanitize` non le riscrive più
   (oggi lo fa con `claude-3*`). Se il provider rifiuta il nome, il messaggio dice di scegliere dalla
   lista. La migrazione dei vecchi valori di partenza (`gpt-4o-mini`, `llama3`) si rivede insieme.

Che cosa non è: non è la revisione dell'AI della roadmap (*AI, da ripensare per ultima*: limiti di
contesto, controllo dei segreti, finestra dei conflitti), né una funzione AI nuova. È la correzione di
un'impostazione che non funziona.

Skill `add-setting` (se cambiano campi di `config.json`), `performance` (niente rete né processi nel
thread della finestra: la lista si legge su un worker), `feature-completeness`. **La lista di `agy`**:
`agy` non è sui nodi. La fase chiede a Matteo l'output di `agy --help` (e di un comando che elenchi i
modelli, se c'è) dal suo portatile, oppure lo installa sul nodo Linux se Matteo vuole farci il login.
Sul portatile non si costruisce né si lancia niente.

**Fatto quando:**
- un nome scritto a mano arriva identico a ogni provider e a ogni CLI che prende un modello (test che
  legge gli argomenti del processo e il corpo della richiesta, con un server finto). Per Codex e Copilot
  vale come decide Matteo;
- la lista dei modelli viene dal servizio per ognuna delle API, con un server finto nei test, e si
  legge fuori dal thread della finestra;
- nel codice nessun nome di modello resta come valore di partenza, come preset, come confronto della
  migrazione o come esempio del testo d'aiuto, salvo un alias documentato del provider;
- `sanitize` non riscrive più un modello scelto;
- la scheda dell'AI, la riga delle impostazioni in `settings.md`, la guida e il `CHANGELOG.md` lo dicono.

### Fase 3: lo strumento di merge e la fermata

Le voci della roadmap nate dalla 0.32 sullo strumento di merge, e la domanda di Matteo del 13/12/2026.

- **Il *Clear* del file intero.** Oggi **Clear Selections** toglie le righe scelte del solo conflitto
  attivo, ed è giusto: è ciò che dice il suo tooltip. Per il file intero oggi ci sono tre cose, nessuna
  delle quali è "togli tutte le scelte di questo file":
  - **Discard edits** torna alle scelte, ma compare solo dopo una modifica a mano;
  - la spunta nel titolo del pannello A o B (*Take all of A/B*) mette o toglie quel lato in tutti i
    conflitti del file;
  - **Restart Conflicts** (con la sua domanda) è troppo: rimette in conflitto **tutti** i file del commit,
    non solo questo, e manda nel Cestino le risoluzioni già salvate.

  **Prima la ricerca**: che cosa
  offrono gli strumenti a tre vie di riferimento (Client A, Client K e gli strumenti di merge esterni più
  usati), con le fonti. Poi una proposta a Matteo: un comando del file intero, con quale nome, se chiede
  conferma o si annulla con `Ctrl+Z`; oppure nessun comando, con il motivo. Il codice cambia solo se
  Matteo lo approva (richiesta di Matteo: "non voglio fare casini").
- I **minori 2–6 della revisione mirata della 0.32**:
  - 2: "added by us/them" detto come cancellato/modificato;
  - 3: il binario cancellato/modificato;
  - 4: processi in più nei pulsanti;
  - 5: il margine fra numeri e testo;
  - 6: la fascia vuota a 1000x700.
- La voce *Minori dello strumento a tre vie* (fase 5 della 0.32):
  - il trascinamento dal margine;
  - B che non nomina lo stash;
  - i tre casi della contro-revisione;
  - il dialogo di *Skip this patch*;
  - il messaggio di *Keep modified version*;
  - il file aperto dopo un lato tenuto.
- La voce *Lo scorrimento verticale dei pannelli del merge chiesto oltre i limiti*.
- Le domande **D3** (lo strumento si riapre a tutta finestra a ogni ritorno) e **D6** (un `exec` fallito
  in un rebase da terminale) della revisione mirata: la fase le porta a Matteo.
- La voce *La vista dei conflitti che non si apriva nel video di Matteo*: se Matteo, con la 0.32.0, ha
  mandato i passi che lasciano la vista chiusa, la fase li riproduce con un e2e e corregge; se la vista
  si apre, la voce esce.

**Fatto quando** sono veri i *Fatto quando* di quelle voci, il *Clear* del file intero ha la decisione di
Matteo (ed è fatto, se lo vuole), e D3 e D6 hanno una risposta.

### Fase 4: il trascinamento e lo stato aperto/chiuso

Le voci della roadmap nate dalle fasi 3 e 4 della 0.32:
- i **minori 8–10 della revisione mirata** (lo stato aperto/chiuso e il tooltip sul menu del
  trascinamento);
- i **minori 18–23 della revisione mirata** (il trascinamento);
- il **residuo di I1** (anche nei *Known issues* della 0.32.0);
- le domande **D4**, **D5** e **D7** della revisione mirata;
- dalla *Bassa priorità*: *Confirm Force Push … offre ancora Force (--force)* (il pulsante che agisce sul
  repository mostrato, non su quello della domanda) e *Il trascinamento con `merge.ff=false`*.
- **I tag e il remoto** (richiesta di Matteo del 14/12/2026). Sono due cose.
  - **Un tag locale non dice se il remoto ce l'ha.** Un ramo con l'upstream sullo stesso commit ha la
    nuvoletta sull'etichetta; un tag no. Eppure l'elenco dei tag del remoto è già letto (`ls-remote --tags`
    dopo ogni fetch, in `<git dir>/ctrlgit/remote-tags`, `crates/ctrlgit-core/src/remote_tags.rs`), ma
    serve solo per i tag che mancano qui (`remote_only_tags`).
    - **Proposta**: la nuvoletta sull'etichetta del tag, nel grafo e in TAGS, quando un remoto ha lo
      stesso tag sullo stesso commit.
    - Il tag che il remoto ha su un altro commit si dice in modo diverso, e la fase propone come.
    - Nessuna chiamata a git in più: legge la stessa cache.
  - **Un tag cancellato qui sparisce anche se il remoto ce l'ha.** La scheda `tag.delete` promette che resti
    come tag remoto (tratteggiato, con la nuvoletta). Però l'elenco del remoto si legge solo dopo un *Fetch*
    o un fetch in background riusciti del tutto. Non si legge dopo un clone o un pull, e nemmeno quando il
    fetch in background si ferma su un remoto che chiede la password (`fetch_in_background` esce con `?`
    prima di leggerlo). Con la cache vuota o vecchia, il tag cancellato non ha niente che lo mostri.
    - La fase riproduce il caso di Matteo con un e2e;
    - poi legge l'elenco anche dopo clone e pull, e anche quando il fetch in background è fallito per un
      remoto;
    - se l'elenco non c'è, la domanda di *Delete Tag* lo dice invece di promettere che il tag resta sul
      remoto.

  Prima la ricerca su che cosa mostrano Client A e Client K per i tag pubblicati (skill `git-semantics`),
  poi la proposta a Matteo e poi il codice. Le schede `tag.remote-tags` e `tag.delete` vanno aggiornate.
  Si misura che nessuna lettura avvenga a ogni fotogramma (skill `performance`).

Restano fuori, perché sono funzioni nuove e la candidata non ne prende:
- *Un ramo trascinato su un commit o su un tag*;
- *Una cartella chiusa si apre su ciò che si è appena creato*.

Restano in roadmap per dopo la 1.0, salvo che Matteo dica altro.

Skill `git-semantics`, `feature-completeness`.

**Fatto quando** sono veri i *Fatto quando* di quelle voci, D4, D5 e D7 hanno una risposta di Matteo, e per i
tag: un tag che il remoto ha porta la nuvoletta, e un tag cancellato qui che il remoto ha resta visibile come tag
remoto anche dopo un clone, un pull o un fetch in background fallito (o la domanda dice che non si sa).

### Fase 5: i minori tecnici e le misure della 0.32

I minori della revisione mirata della 0.32 che non si vedono nei flussi:
- *Performance Report*: minori 11–14 (l'altezza della finestra, `scrub` dei percorsi Windows, il bordo
  del *near*, `NaN`);
- lettura dello stato: minori 15–17 (i thread di ricerca con molti sottomoduli piccoli, il commento della
  priorità, la causa nel log del ripiego);
- git dalla 2.39: minori 24, 27, 28 e 29.

E, sul nodo Windows, le misure che la 0.32 ha lasciato e quella che il criterio 3 chiede nella stessa
sessione:
- *La lettura in processo dello stato è più lenta nella 0.31.0 che nella 0.30.1*: il confronto dei due
  binari allineati;
- *Durante un refresh di 100 000 file la finestra si ferma un po' di più su Windows*;
- *Hard Reset: ciò che resta del costo del guard* (criterio 3, *Da misurare nella stessa sessione*).

Skill `performance` (il minore 15 e le misure, con i numeri prima/dopo).

**Fatto quando:**
- sono veri i *Fatto quando* di quei minori; la voce *Dalla revisione mirata della 0.32* esce dalla
  roadmap, con le fasi 3 e 4;
- le tre misure hanno i numeri nel commit, e ogni voce è chiusa o dice che cosa resta.

### Fase 6: la revisione dell'interfaccia

È la voce di *Media priorità* *Revisione dell'interfaccia: menu, palette e impostazioni con gli occhi di un
utente nuovo* (Matteo, 08/12/2026: "fondamentale nessuna dead road e correttezza del tutto"). Va prima
del blocco delle funzionalità, perché cambia cose che si vedono.

- Sola lettura, nella finestra vera sui due nodi:
  - la barra dei menu e i menu contestuali (commit, file, rami, sidebar, schede);
  - la palette e le scorciatoie;
  - le pagine delle **Impostazioni** (sono 14, non 12 come diceva il piano).
- Cerca ciò che la voce elenca:
  - doppioni e voci nel posto sbagliato;
  - nomi diversi fra menu, palette, guida e impostazioni;
  - scorciatoie doppie;
  - strade senza uscita;
  - voci che non dicono il vero.

  Entrano gli esempi già nella voce: *View* e *Help* dentro *File* con la barra stretta, le righe di testo
  che coprono i pulsanti (la barra dei rami nascosti, il piede della palette), il minore 14 della 0.31. Il
  minore 18 lo fa la fase 1. Entrano anche le milestone **M4** e **M5** della
  specifica, che sono lo stesso tema (comandi che mancano nella palette, palette che non dice perché),
  come punti del documento.
- Il risultato è un documento in `docs/reviews/` (`REVISIONE_INTERFACCIA_0.33.md`) con ogni punto, la
  prova e una proposta. Matteo decide punto per punto.

È una fase di documenti: niente suite.

**Fatto quando** il documento elenca ogni punto con la sua proposta, con una contro-revisione, e Matteo ha
deciso quali entrano nella 6b.

### Fase 6b: le correzioni dell'interfaccia, prima parte

Le correzioni che Matteo ha scelto dalla fase 6 (14/12/2026), con i test di `feature-completeness`
aggiornati, la guida e il `CHANGELOG.md`. Sono 52 punti in tutto, troppi per una fase: la 6b si divide in
6b e 6c. La 6b prende i gruppi 1 e 2 di
[`REVISIONE_INTERFACCIA_0.33.md`](REVISIONE_INTERFACCIA_0.33.md) (sezione *Le decisioni*), 25 S e 4 M:

- **vicoli ciechi e verità**:
  - X1, la conferma del ramo remoto dal grafo passa da `request_destructive`;
  - F1, la prima schermata senza git;
  - A5 e X5, *Pull/Push* nei menu con il motivo della palette, anche senza upstream;
  - A7, ogni voce spenta dice perché;
  - C5, la palette vuota mostra anche i comandi spenti;
  - E1, il testo di Undo;
  - B3, le voci che fanno un'altra cosa;
  - B5, il menu di più commit;
  - F3, la selezione dopo il cherry-pick (minore 14 della 0.31);
  - X2, il pericolo segnato e confermato con una regola;
  - X6, `` Ctrl+` `` al terminale;
  - X7, Ctrl+W con una scheda;
  - X8, il clic sul nome del repository;
- **barra, palette e disposizione**:
  - A1, *View* e *Help* sulla barra;
  - C1 in parte: drop dello stash, delete del tag e i tre *Preferences:* che mancano;
  - A2, A4, A6;
  - B4;
  - C2, C3, C4, C7, C8;
  - F2;
  - X10, X11, X12.

**Fatto quando** ognuno di questi punti è corretto con il suo test (e2e dove si vede), la guida e il
`CHANGELOG.md` dicono ciò che cambia, e la contro-revisione non trova un punto aperto.

### Fase 6c: le correzioni dell'interfaccia, seconda parte

Il gruppo 3 del documento, 12 S e 4 M:

- **un'azione, un nome**:
  - B1 e B2 per i gruppi più visti (checkout, force push, stash, reset, file manager, merge tool), con la
    tabella dei nomi nel glossario, le costanti dei nomi e il test della voce di roadmap (due voci di menu o
    della palette che chiamano la stessa azione con nomi diversi lo fanno fallire);
  - X3 e B6, l'ordine dei menu;
- **Impostazioni**: D1–D6;
- **testi e documenti**:
  - E2 e X16, il glossario controllato anche sulle stringhe;
  - E3, E4;
  - X13, X14, X15;
  - B8.

**Fatto quando** è vero il *Fatto quando* della voce di roadmap per ciò che la 6c prende, ed esce. Il
resto di B1 e B2 (tutte le voci) e di M4 resta in roadmap.

### Fase 7: gli account veri

Il criterio 5. Con un account reale, su GitHub (anche con organizzazioni) e su GitLab.com, questi passi
devono funzionare:
- *Test Connection*;
- il clone dalla lista;
- l'elenco delle PR e delle MR, con i filtri;
- il checkout;
- *Create Pull Request…*;
- lo stato della CI.

- **GitHub**: `gh` autenticato sui due nodi; un repository privato usa e getta, creato **con l'OK di
  Matteo**, perché agisce sul suo account. CtrlGit gira con `CTRLGIT_CONFIG_DIR` di prova.
- **GitLab.com**: Matteo crea un token personale di 7 giorni (scope `api`) su un progetto usa e getta e
  lo dà alla sessione. Va solo nella configurazione di prova e si revoca alla fine.
- **Azure DevOps e Bitbucket** (Cloud e Data Center): marcati **Preview** nell'app (dove si sceglie il
  servizio) e nel README.
- Le voci di *Account e servizi veri* (sezione 2 della roadmap) che queste prove chiudono escono; le altre
  restano, con quello che si è visto.

**Fatto quando** quei passi sono provati e scritti in un documento della fase, con i difetti trovati
corretti o in roadmap, e *Preview* si vede nell'app e nel README.

### Fase 8: le prove dal vivo su Windows

Il criterio 4, nella finestra vera:
- l'aggiornamento dell'installer;
- la scala al 125 % e al 150 %;
- Gestione credenziali;
- il Cestino vero con discard, Hard Reset e stash. Ci va la voce di codice *Windows: Discard con il
  Cestino, ciò che resta* (sezione 1, *Media*), che ha ancora lavoro: il restore, *Undo Stash Apply*, i
  dialoghi dei sottomoduli. La fase la corregge e poi la prova;
- le correzioni delle review 2026-11-25, 2026-11-26 e 2026-12-01.

Le prove si fanno sul nodo Windows (Windows 11), con l'ordine della sezione 6 di
[`PULIZIA_ROADMAP_2026-12-05.md`](PULIZIA_ROADMAP_2026-12-05.md).

**Windows 10** (decisione di Matteo del 15/12/2026): nessuna macchina lo ha, quindi la fase non lo prova.
Windows 10 resta il minimo dichiarato (`MinVersion=10.0` dell'installer, `docs/spec/platform.md`), supportato
ma non provato dal vivo. La voce *Windows 10* della sezione 2 della roadmap (l'ssh 8.1 con `DISPLAY=:0`)
resta, con scritto perché. Non si alza il minimo a Windows 11.

**Fatto quando:**
- ogni voce del criterio 4 è provata e tolta dalla sezione 2 della roadmap, o resta con ciò che manca e
  perché;
- la voce *Windows: Discard con il Cestino, ciò che resta* è corretta ed esce dalla sezione 1, o resta con
  ciò che manca.

### Fase 9: SmartScreen

Il criterio 9: la guida e la pagina della release dicono che cosa mostra SmartScreen e come andare avanti
(*More info → Run anyway*), e che il file si verifica con `SHA256SUMS.txt`. Il README dice già *More info
→ Run anyway* (*First launch warnings*); mancano `SHA256SUMS.txt`, la guida e le note della release (la
pagina della release è nella skill `release`). Fase di documenti: niente suite.

**Fatto quando** la guida, il README e il modello delle note della release lo dicono.

### Fase 10: la revisione mirata e la release

La revisione mirata `v0.32.0..main` con i percorsi della finestra vera (memoria
`targeted-review-before-release`), le correzioni che Matteo sceglie (una fase 10b se servono), poi
`/release` lanciata da Matteo. Con la 0.33.0 inizia il periodo d'uso (criterio 7).

## Che cosa serve da Matteo

Cose che una sessione non può fare da sola. Ognuna dice la fase che l'aspetta:
- **Il *Performance Report* del PC di lavoro** con la 0.32.0 (la voce di *Alta priorità*, criterio 3):
  basta incollare il testo in una sessione; può arrivare in qualunque momento.
- **La vista dei conflitti del video del 12/12** (voce di *Media priorità*): sul repository grande, con
  la 0.32.0, vedere se la vista si apre; se no, i passi.
- **`agy`** (fase 2): l'output di `agy --help` dal portatile, o il login sul nodo Linux.
- **GitHub** (fase 7): l'OK al repository privato usa e getta. **GitLab** (fase 7): il token di 7 giorni.
- Le risposte alle domande D3–D7 della revisione mirata della 0.32 (fasi 3 e 4).

## Che cosa resta fuori, e perché

- **M2** (impostazioni che non si perdono) aspetta le risposte a Q4–Q6 di `docs/spec/decisions.md`;
  **M3** (la finestra non aspetta mai, L) e **M6** (la guida dice il vero) sono correzioni e testi. M6 va
  con la documentazione del periodo d'uso (criterio 10). Per M2 e M3 vedi la domanda 2.
- *Il confronto di tutte le 330 schede con il codice*: dopo, quando Matteo lo decide (13/12/2026).
- *Le git più vecchie della 2.39*: fuori dalla 1.0 (fase 7 della 0.32).
- *Un ramo trascinato su un commit o su un tag* e *Una cartella chiusa si apre su ciò che si è appena
  creato*: funzioni nuove (fase 4).
- La revisione dell'AI (*AI, da ripensare per ultima*): la fase 2 corregge solo i modelli.

## Domande per Matteo, prima di approvare (risposte nelle *Decisioni prese*)

1. **L'ordine**: le correzioni (fasi 1–5) prima della revisione dell'interfaccia (6), così la revisione
   guarda l'interfaccia già corretta. Va bene, o vuoi la revisione per prima (è in sola lettura, potrebbe
   partire subito)?
2. **M1 della specifica (niente si perde senza chiedere)**, che è il criterio 1, e M2–M3: sono
   correzioni, quindi possono entrare anche durante il periodo d'uso. Nella 0.33 o nel periodo d'uso?
3. **Le due funzioni nuove** della fase 4 (*ramo su un commit o un tag*, *cartella che si apre su ciò che
   si è creato*): dopo la 1.0, come proposto?
4. **La fase 2**: la strada proposta (lista chiesta al servizio, nome che passa com'è, nessun nome fisso nel
   codice) va bene prima della ricerca, o la ricerca deve prima portarti le alternative?
5. **Codex e Copilot** (fase 2): oggi usano sempre il loro modello di partenza. Si offre anche lì la
   scelta del modello, o restano così?

## Decisioni prese

- 13/12/2026, Matteo: piano approvato com'è, con le proposte delle domande:
  1. **l'ordine** resta questo: le correzioni (fasi 1–5) prima della revisione dell'interfaccia (6);
  2. **M1, M2 e M3** della specifica non sono fasi della 0.33: entrano nel periodo d'uso, che prende
     correzioni;
  3. *Un ramo trascinato su un commit o su un tag* e *Una cartella chiusa si apre su ciò che si è appena
     creato* restano in roadmap per **dopo la 1.0**;
  4. **la strada della fase 2** va bene così: lista chiesta al servizio, nome che passa com'è, nessun nome
     fisso nel codice. La ricerca la conferma e porta a Matteo solo ciò che la contraddice;
  5. **Codex e Copilot**: il piano non aveva una proposta, quindi la domanda resta aperta. La fase 2 la
     porta a Matteo con ciò che le due CLI accettano.
- 13/12/2026, fase 1 (il menu del commit l'ha deciso Matteo; il resto è della fase, da confermare):
  - **la causa** non era nel menu: era la lista delle etichette della colonna *Branch / Tag*, che restava
    aperta finché un popup qualunque era aperto (anche il menu del commit). Con due liste aperte, il posto
    che ricorda la lista aperta prendeva l'ultima riga disegnata, e quella sotto il puntatore si apriva e
    si chiudeva a ogni fotogramma (circa il 314 % di CPU sul nodo Linux, contro lo 0 % dopo). Ora la lista
    resta solo per il puntatore o per il menu di una delle sue etichette, ed è una sola;
  - **il menu del commit** segue la stessa regola degli altri menu che nominano qualcosa (larghezza di
    circa 420 punti, voci tagliate con "…" e intere nel tooltip, scorrimento dentro la finestra): Matteo ha
    scelto così invece di tenere i nomi a capo, perché con molti rami il menu usciva dalla finestra;
  - **la larghezza è quella della voce più lunga, fino a 420 punti** (al carattere di partenza, in
    proporzione con *Interface Font Size*, meno sulla finestra stretta): un menu di voci corte resta
    stretto. La prima versione li faceva tutti larghi 420; la contro-revisione l'ha notato e la fase
    l'ha corretto. Anche i menu del pulsante "…" di submodule e worktree seguono la regola.
- 14/12/2026, fase 2 (Matteo, sulle domande della fase):
  - **la ricerca** (documentazione ufficiale dei provider) conferma la strada. La corregge in due punti:
    - Anthropic non ha un alias che segua l'ultima versione: dalla 4.6 i nomi sono versioni fisse.
      Gemini sì: `gemini-flash-latest`, documentato;
    - Codex (`codex debug models`, JSON) e Antigravity (`agy models`, testo) hanno un comando non
      interattivo che elenca i modelli. `claude`, `gemini` e `copilot` non ne hanno.
  - **Codex e Copilot** prendono un modello come le altre CLI: campo vuoto vuol dire il loro modello di
    partenza (nessun `--model`); un nome scritto passa com'è, con `-m` (Codex) o `--model` (Copilot).
    La lista di Codex viene da `codex debug models` (solo quelli con `visibility` `list`); Copilot ha
    solo il campo libero, perché l'elenco di `copilot help config` è testo d'aiuto fisso del programma.
  - **`agy models`**: Matteo ha mandato l'output dal portatile (una riga per modello, il nome e poi la
    descrizione, per esempio `gemini-4-neon-high  Gemini 4 Neon (High)`). Nessuno dei nomi che
    CtrlGit aveva nel codice c'è più. Sul nodo Linux `agy` 1.5.30 c'è (lo shim di mise l'ha scaricato),
    senza login.
  - **Il campo vuoto**: per le CLI, il loro modello; per Gemini API, `gemini-flash-latest`; per
    *Custom*, il campo `model` non si manda e decide il server. OpenAI, Anthropic e Ollama via API
    vogliono un nome: **CtrlGit lo dice prima di inviare** (Impostazioni, palette, *AI Generate*), e non
    parte niente.
  - **La lista si legge la prima volta che si apre l'elenco** accanto al modello, e con *Refresh
    Models*, non all'apertura della pagina: aprire le Impostazioni non contatta nessuno.
  - **La migrazione dei vecchi valori di partenza** (`gpt-4o-mini`, `llama3`) si toglie: una
    configurazione vecchia resta com'è.
  - **Chi aggiorna dalla 0.32** (domanda nata dalla contro-revisione): al primo avvio, una volta sola e solo
    per un `config.json` scritto prima della 0.33 (schema 3 → 4), il modello si svuota per Copilot,
    Antigravity e OpenAI senza chiave (che va a Codex o Copilot). Lì il nome salvato non l'aveva scelto
    l'utente: per Codex e Copilot il campo era nascosto, e i nomi di Antigravity non esistono più. Nessun
    confronto con nomi di modello; ogni altra configurazione resta com'è.
- 14/12/2026, fase 3 (Matteo, sulle domande della fase):
  - **il *Clear* del file intero** diventa **Reset Output**: pulsante accanto a *Clear Selections*, comando
    *Git: Reset the Merge Tool's Output…* e tooltip; rimette l'*Output* come all'apertura del file (le
    scelte fatte allora da *Auto-resolve trivial conflicts* restano, le scelte e il testo scritto dopo
    vanno), non tocca il file su disco, è attivo solo se qualcosa è cambiato e chiede *Reset the Output of
    <file>?* con **Keep** e **Reset**, perché le scelte non hanno annulla. La ricerca prima di decidere:
    Client K ha *Reset Result* nella barra del risultato e nella palette, senza domanda e annullabile;
    Client L ha *Revert Conflict Resolution* nella barra, con una domanda; KDiff3, Meld e lo strumento di merge di Client M
    ricaricano e chiedono quando ci sono modifiche; Beyond Compare, P4Merge, WinMerge e Client C non hanno
    un reset documentato; Client A ha solo il ritorno al merge manuale dopo l'AI;
  - **D3, come l'avevi lasciato**: CtrlGit ricorda per ogni repository aperto la fermata e se lo strumento
    era aperto. Tornando sulla scheda alla stessa fermata, chiuso resta chiuso, aperto si riapre sullo
    stesso file (se è ancora in conflitto); una fermata nuova si mostra come sempre. Chiudere la scheda lo
    dimentica (il caso della riapertura nella stessa sessione è D5, fase 4);
  - **D6, resta e si scrive**: un `exec` fallito in un rebase avviato dal terminale non apre la vista, perché
    git lascia gli stessi file di un `exec` in corso. Scritto nella scheda `operation.panel` e nei *Limiti
    noti* della roadmap;
  - **il video**: Matteo vede la vista aprirsi sul suo repository grande con la 0.32: la voce lascia la
    roadmap;
  - della fase: B di uno stash applicato dal terminale resta *Incoming (theirs)* (git non dice quale stash),
    scritto nei *Limiti noti*; lo scorrimento verticale oltre i limiti non salta già (il test lo prova, niente
    da correggere); con uno strumento aperto una fermata su `edit` lo chiudeva già dalla fase 8b della 0.32
    (il test lo prova).
- 14/12/2026, fase 4 (Matteo, sulle domande della fase):
  - **la ricerca sui tag pubblicati**: né Client A né Client K dicono se un tag locale è sul remoto (Client A ha una
    richiesta aperta dal 2021, "si capisce dal menu"; Client K legge `ls-remote --tags` solo per cancellare un tag dal
    remoto); nemmeno Client B, C, D ed E. Solo Client F segna con una freccia il tag non mandato. Nessuno
    documenta il tag che il remoto ha su un altro commit;
  - **il tag che il remoto ha su un altro commit**: un'icona d'avviso al posto della nuvoletta, sull'etichetta del
    grafo e sulla riga di TAGS, con il commit del remoto nel tooltip;
  - **D4, resta così**: dal trascinamento nessun force push per un ramo solo indietro (il gesto vuol dire
    "aggiornalo"); il force push resta nella barra per il ramo attivo. Client A lo offre solo dopo un push rifiutato;
  - **D5, riparte da capo**: chiudere una scheda, attiva o no, dimentica tutto ciò che vive solo nella sessione
    (messaggio, filtri, selezione, cartelle e sezioni aperte/chiuse), come dopo un riavvio, coerente con D3;
  - **D7, come sul suo upstream**: un ramo lasciato sulla riga di un remoto da cui traccia un ramo con un altro nome
    agisce come lasciato su quel ramo (Client H manda all'upstream così); pubblicare col suo nome resta per i remoti
    che non traccia;
  - **minore 22, palette e menu**: *Git: Fast-forward Branch to Its Upstream…* e la voce *Fast-forward 'b' to
    'origin/b'* nel menu di un ramo indietro senza commit propri (come il *Pull* di Client H sulle righe dei rami;
    Client A ha solo il menu).
- 14/12/2026, fase 5 (Matteo, sulle domande della fase):
  - **minore 13, il bordo del *near***: più decimali, come al bordo della soglia (minore 25 della 0.31): un valore
    che arrotondato cadrebbe sul 90 % si scrive con i decimali che lo mostrano (*89.96 ms … pass*); l'esito resta
    quello della misura vera;
  - **la finestra ferma durante il refresh di 100 000 file** (misura 2): resta com'è. Delle varianti misurate
    (il confronto di gix su metà dei processori, il thread della finestra *above normal*, le due insieme) nessuna
    entra; la voce di roadmap resta con i numeri;
  - della fase: **minore 14**, NaN dà *FAIL* (nessuna misura oggi può esserlo); **minore 27**, `ctrlgit-ui` gira
    nella matrice solo con la git minima (2.39.5: 3 185 test, nessuno fallito); **minore 29**, resta come limite
    (*Limiti noti*), perché distinguere il passo da `end` con la 2.39 rischierebbe di saltarne uno vero;
    **misura 3**, l'albero toccato non si corregge qui: rinfrescare l'indice prima aggiunge un processo che scrive
    l'indice a ogni Hard Reset; la voce dice la causa e la strada.
- 14/12/2026, fase 6 (Matteo, sulla tabella della revisione dell'interfaccia, tutte le proposte confermate):
  - **gruppo 1, vicoli ciechi e verità** (14 punti, con l'alto X1): tutti nella **6b**;
  - **gruppo 2, barra, palette e disposizione** (15 punti): tutti nella **6b**;
  - **gruppo 3, nomi e coerenza** (18 punti): una fase **6c** dopo la 6b;
  - **gruppo 4** in roadmap:
    - A3, *Help* con About, guida e segnala un problema;
    - B7, il menu delle schede dei repository;
    - C6, ⌘H e ⌘Tab su macOS, da provare su un Mac;
    - X4, Undo che dice che cosa annulla;
    - X9, un menu *Branch* e le azioni di stash, tag e remote in *Repository*;
    - il resto di B1, B2 e M4;
  - della fase: le pagine delle Impostazioni sono 14, non 12 (corretto qui e in roadmap).
- 14/12/2026, fase 6b (Matteo, sulle scelte che le proposte lasciavano aperte, tutte le consigliate):
  - **X2**: eliminare un ramo solo chiede, in rosso, con una riga nuova in *Confirmations* accesa all'inizio;
  - **B5**: con più commit selezionati le voci da un commit solo spariscono;
  - **F3**: dopo il cherry-pick la selezione va sui commit nuovi;
  - **C5**: a palette vuota i comandi che non possono partire stanno in fondo, spenti, con il motivo;
  - **B3**: la voce si chiama *Reset Columns*; l'archivio dalla palette prende il commit selezionato;
  - **C8**: il prefisso *Repository:* solo per *Reveal*, *System Terminal* ed *External Editor*;
  - **C4**: `Ctrl+T` apre una scheda vuota *New Tab* con la prima schermata (misura M);
  - della fase (scelte mie, dette nel rapporto): *Repair Git's File Status* senza "…", perché parte subito; *Push*
    del menu diventa *Publish* per un ramo senza upstream, come la barra.
- 15/12/2026, fase 6c (Matteo, sulle scelte che le proposte lasciavano aperte, tutte le consigliate):
  - **B1**: la tabella dei nomi del glossario (*Action names*): *Check Out* in due parole ovunque, *Force Push…*,
    *Apply / Pop / Drop Stash*, *Soft / Mixed / Hard Reset* sotto *Reset 'x' to Here*, *Reveal in File Manager*,
    *Open in Merge Tool* (lo strumento di CtrlGit) e *Open in External Merge Tool* (il programma), *Lock / Unlock
    LFS File* e *Manage LFS Locks…*; le parole vecchie restano parole di ricerca della palette;
  - **B6**: *Local Ignore* e *Git LFS* agiscono su tutta la selezione, e il menu dice quanti file;
  - **D1**: la colonna delle Impostazioni è larga quanto il nome più lungo, misurato;
  - **D4**: la chiave in un tooltip su ogni riga, con un test che nessuna resti senza;
  - della fase (scelte mie, dette nel rapporto): l'editor esterno resta in *External Tools*; il terminale dice
    "Could not open the terminal: …"; i sottomenu del commit si chiamano *Branches on This Commit* e *Tags on This
    Commit*; i rimandi "Settings → Pagina → Sezione" li controlla un test contro ciò che le pagine disegnano, non
    delle costanti (il core non vede le costanti della UI); la colonna delle Impostazioni non supera un terzo della
    finestra.
- 15/12/2026, fase 7 (Matteo):
  - **GitHub**: un repository privato usa e getta, `ctrlgit-prova-account-033`, creato con `gh` sul suo account,
    con PR, branch, status e un workflow banale;
  - **organizzazioni**: non provate; l'account non ne ha e non se ne crea una apposta (in roadmap, con il suo
    *Fatto quando*);
  - **GitLab.com**: un progetto privato usa e getta, con un token di progetto (scope `api`, scadenza 14/01/2027)
    da revocare alla fine;
  - della fase (scelte mie, dette nel rapporto): *Preview* solo per Bitbucket e Azure DevOps (Cloud e server),
    come la decisione dell'08/12/2026; GitHub Enterprise e GitLab Self-Managed restano senza segno, nella voce di
    roadmap dei servizi mai provati. Il segno è un'etichetta *Preview* accanto al servizio (finestra del clone,
    schede e tipi di server nelle Impostazioni) e una nota nel modulo; i comandi restano *Pull Request* come vuole
    il glossario, e la palette li trova anche con *merge request*.
- 15/12/2026, fase 8 (Matteo):
  - **Windows 10**: non si prova; il minimo resta Windows 10 e la voce resta in roadmap con il perché;
  - **installer**: installare la 0.32.0 sul nodo Windows, aggiornarla al setup di prova (`win.sh package --dry-run`)
    con e senza *Open in CtrlGit*, poi disinstallare;
  - **scala**: cambiarla nel registro dell'utente del nodo; dopo un logoff Windows non rientrava da solo, e Matteo ha
    scelto di riavviare il nodo (una volta per scala, e una per tornare al 100%);
  - **Cestino**: portare la capienza del Cestino di `C:` a 1 MB per pochi minuti, poi rimetterla; alla fine togliere
    dal Cestino solo gli elementi delle cartelle di prova;
  - **credenziali**: solo il portachiavi, con un token finto (salvato, *Test Connection*, *Clear Token*); le PR con
    il portachiavi lento restano in roadmap;
  - della fase (scelte mie, dette nel rapporto): le due correzioni trovate qui (lo stash che perdeva una cartella
    ignorata nominata dal `.gitignore`, lo stato di un clone al posto di un file) entrano in questa fase, perché sono
    del Cestino e del criterio 4; le altre cose viste (l'apertura lenta con 600 sottomoduli, sei piccole cose della
    finestra) vanno in roadmap.
- 15/12/2026, fase 9 (scelte mie, dette nel rapporto):
  - **la guida** ha una sezione nuova non numerata in testa, *Installing and First Launch*, invece di una sezione
    numerata: le altre tengono numeri e ancore, a cui rimandano README, schede e codice;
  - **`--ignore-missing`** nei comandi di Linux e macOS: `SHA256SUMS.txt` elenca tutti i file della release, e
    senza l'opzione ogni file non scaricato dà *FAILED open or read* ed esce con errore (provato con
    `sha256sum` 9.12 e `shasum` 6.04 su file finti). `shasum` ha l'opzione da Digest::SHA 6.01 (2017), che il Perl
    del macOS 11, il minimo, già porta;
  - **Windows**: `Get-FileHash` (PowerShell) e `certutil -hashfile … SHA256` (Prompt dei comandi) stampano
    l'hash, che si confronta con la riga del file; nessun comando che confronti da solo, per non scrivere uno
    script mai provato su Windows (i nodi erano occupati);
  - **le note della release** prendono la loro parte da un file, `packaging/release-notes.md`, con `{version}`
    sostituito: lo usano la skill `release` (*Release without Actions*) e il workflow, così le due strade fanno
    la stessa pagina; la riga del workflow è provata a mano sul nodo Linux, non in Actions;
  - **le parole di SmartScreen** vengono da quelle di Microsoft, non da una schermata dell'installer di CtrlGit
    (la fase 8 ha copiato i file via SSH, senza il segno del download): la prova è nella voce di roadmap;
  - **Gatekeeper** non è scritto: le release non hanno un `.dmg`; e **l'avviso di Edge al download** nemmeno,
    perché non visto. Tutti e due nella voce *Firma del codice* della roadmap, con il loro *quando*.
- 16/12/2026, fase 10b (Matteo, sulle domande della revisione mirata; le scelte della fase sono dette nel rapporto):
  - **D1, I2**: resta *importante*; un clone messo al posto di un file committato (le righe ` T`) riceve la solita
    domanda *StageNestedRepositories*, che dice che il suo commit prenderebbe il posto del file;
  - **D2, I3**: `` Ctrl+` `` si legge anche dal tasto fisico (`physical_key == Backtick`) con Ctrl, senza Shift né
    Alt; Matteo accetta che sulle tastiere italiane Ctrl più il tasto a sinistra di 1 resti alla finestra e non arrivi
    più alla shell;
  - **D3, I4**: la correzione vera, gli attributi letti con gix come `git check-attr`; il ripiego della 0.32 solo se M
    fosse venuto molto più grande (non è servito);
  - **D4**: dal menu di una riga di stash nel grafo si tolgono fast-forward, merge, rebase e reset, con un test;
  - **D5**: si correggono i minori 1, 3, 5, 7, 11, 14, 16, 20, 22, 24, 25, 27 e 28; gli altri minori e i punti *Fuori
    dal diff* restano nella voce di roadmap *Correzioni della revisione mirata della 0.33*.
