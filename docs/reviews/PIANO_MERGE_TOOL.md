# Piano: portare il merge tool al livello di GitKraken

Stato al 2026-11-05, ramo `feat/terminal-tabs-all-stashes`. Fatti da aggiornare spuntando i punti.

## Già fatto

| Commit | Cosa |
| --- | --- |
| `b22b894` | Le righe vuote del lato più corto hanno l'altezza piena. |
| `a6dc7ca` | A, B e Output scorrono insieme, ancorati (`OutputSync`, `scroll_anchors`). |
| `635fd87` | `Ctrl+F` in A, B o Output (`MergeFind`, `render_find`). |

## Decisioni già prese dall'utente

- L'Output irrisolto **tiene i marcatori** `<<<<<<<`, non mostra la base come GitKraken: non si può
  salvare per sbaglio.
- A e B **tengono le righe vuote di allineamento**: GitKraken mostra due file interi che si
  sfasano, le nostre si leggono meglio.

Non riaprire questi due punti.

## Come lavorare

1. Un punto alla volta, nell'ordine sotto. Ogni punto è una modifica a sé.
2. Prima di scrivere: skill `add-setting` se serve una preferenza, `git-semantics` se tocca git o
   una scorciatoia, `add-git-operation` per una nuova operazione, `performance` per ciò che gira
   a ogni frame.
3. Per ogni punto: test prima (uno che fallisce senza la modifica), poi il codice, poi prova nella
   finestra reale. Senza display: Xvfb, vedi la memoria `gui-testing-xvfb`. Repo di prova sempre
   nello scratchpad, mai uno reale.
4. Prima del commit: skill `verify`, cioè `cargo test --workspace --locked --no-fail-fast` e clippy
   limitato ai file toccati. `CHANGELOG.md` sotto `[Unreleased]`, `docs/USER_GUIDE.md`; una
   scorciatoia va anche in `SHORTCUTS` di `settings.rs` e nella tabella di `README.md`.
5. **Commit solo dopo averlo chiesto all'utente.** Niente push.
6. Fermarsi e chiedere quando un punto ha una scelta dell'utente: sono segnate con **Chiedere**.

## Punti da fare

### [x] 1. Scorciatoie per i conflitti

Fatto: l'utente ha scelto `F7` / `Shift+F7`, gli stessi tasti di Diff e Compare.

Oggi si passa da un conflitto all'altro solo con i pulsanti (`step_conflict`). `Alt+Su/Giù` cambia
file. La guida di GitKraken parla di tasti freccia, ma le frecce semplici muovono il cursore
nell'Output, quindi servono altri tasti.

**Chiedere** quali tasti; proposta: `F8` / `Shift+F8` come VS Code, oppure `Ctrl+Su/Giù`.

Fatto quando: i tasti funzionano con il cursore nell'Output e nella barra di ricerca, senza toccare
il testo, e fanno lo stesso giro delle frecce ▲▼.

### [x] 2. Scroll orizzontale dell'Output

A e B sono agganciati in orizzontale, l'Output no. `sync.output_x` c'è già. Va gestita la colonna
numeri, che ha larghezza diversa nei pannelli e nell'Output: agganciare il testo, non il bordo.

Fatto quando: scorrendo di lato una zona si muove il testo nelle altre due, senza rimbalzi.

### [x] 3. Divisore trascinabile tra pannelli e Output

Fatto: `ctrlgit.conflicts.panesShare` salva la quota, non i pixel, quindi segue l'altezza della
finestra; il limite di 560 px non c'è più. Un doppio clic rimette il divisore a metà.

Fatto quando: l'altezza scelta resta dopo un riavvio, e lo scroll sincronizzato continua a funzionare
mentre si trascina.

### [x] 4. Righello dei conflitti

Una striscia accanto ai pannelli con i conflitti e i risultati di ricerca, cliccabile. Riusare
`overview_ruler` e `RulerMark` di `code_view.rs`; oggi `render_find` passa a `find_all` un `span`
vuoto, quindi `MatchList.marks` è vuota: va dato il rettangolo reale. I segni si calcolano una
volta, non a ogni frame.

Fatto quando: un clic porta tutte e tre le zone in quel punto. Costo per pixel, non per riga.

### [x] 5. Scelta "tieni la base"

Fatto: `ops::resolve_conflict_with_base`, con `git checkout-index --stage=1` e `git add`, così
filtri, CRLF e permessi sono quelli di un checkout.

Quando un lato cancella il file GitKraken offre: tieni la versione modificata, cancella il file,
tieni la base. Da noi ci sono solo le prime due (`synthetic_conflict`, `ConflictMergeAction::UseSide`,
gestita in `app.rs`). Controllare con `git-semantics` cosa farebbe git prima di scrivere.

Fatto quando: scegliere la base scrive e mette in stage il contenuto di stage 1, testato in
`crates/ctrlgit-core/tests/test_conflict_ops.rs` e in un e2e.

### [x] 6. Autocompletamento nell'Output

Fatto, su richiesta dell'utente dopo la misura: 4 ms per tasto su 22 000 righe (583 KB), solo
quando si digita una parola. Il codice dell'editor di file è ora in `inspector/word_completion.rs`.

### [x] 7. Risoluzione con AI

Fatto. Scelta dell'utente: una conferma per ogni file, che dice cosa si invia e a chi, mai
automatico. Escono al massimo 100 KB: i due lati, la base e 5 righe attorno a ogni conflitto; i
conflitti già scelti o scritti a mano restano sulla macchina.

Rivista contro GitKraken e gli altri, fasi 1 e 2 fatte. Il destinatario è uno solo, deciso e
mostrato prima di chiedere, senza ripieghi su un altro fornitore; il testo mostrato è quello che
parte. Le CLI ricevono il prompt su stdin, senza strumenti, in una cartella vuota e con un timeout;
Antigravity, se scelto, resta con gli strumenti accesi e la conferma lo dice. Restano sulla macchina lockfile, file generati, file di credenziali e
conflitti con segreti. Le risposte si accettano o scartano una per una, le righe sono marcate fino
alla revisione, e salvare con risposte a bassa fiducia non riviste chiede conferma.

Fase 3 fatta: richieste a lotti, una risposta illeggibile si richiede a metà e ciò che è arrivato
resta; un modello per i conflitti, per default più forte di quello dei commit; `num_ctx` per Ollama;
istruzioni per tutti i repository e per ciascuno, tenute nelle impostazioni e mai nel repository,
perché un branch potrebbe cambiarle; *Ask again…* con un suggerimento, dopo la stessa conferma.

Fase 4 fatta: `ai::check_resolution` guarda solo il testo, senza modello e senza che esca nulla.
Parole che non stanno nel file, parentesi che non tornano su nessun lato, una riga della base
ripetuta, la riga prima o dopo il conflitto ripetuta, nulla di un lato o di entrambi. Abbassa la
fiducia mostrata, conservando quella dichiarata dall'AI. Il JSON intero si controlla al salvataggio.

Tarato su 383 conflitti risolti a mano in flask ed express, ripresi dalla loro storia: il 94% passa
pulito, e nessun falso allarme sulle parentesi. Ne vengono due scelte. Prendere un solo lato non
abbassa la fiducia, perché le persone lo fanno nel 46% dei casi: si mostra soltanto. Una riga ripetuta
conta solo se era nella base, perché un changelog tiene l'intestazione di ciascun lato.

Limite: non c'è un parser di linguaggio, quindi la sintassi è controllata solo su parentesi e JSON.

In GitKraken: pulsante *Auto-resolve with AI*, riassunto per conflitto con livello di fiducia,
*Reset*. `crates/ctrlgit-core/src/ai.rs` ha già i fornitori (Claude, Gemini, Codex, Copilot, Ollama e
altri) ma non tratta i conflitti.

**Chiedere prima di iniziare**: il contenuto dei file conflittuali esce dalla macchina verso il
fornitore scelto. Conferma esplicita, e quale comportamento di default.

Vincoli: il risultato va nell'Output come proposta da rivedere, i conflitti toccati si comportano
come modifiche a mano, il salvataggio resta sempre all'utente, e l'AI non gira mai sul thread della
UI.

## Fonti su GitKraken

Il comportamento è ricavato dai fotogrammi, non dai testi, che non lo descrivono. `yt-dlp` funziona
per scaricare i video.

- [Merge tool con Monaco, v6.2](https://www.youtube.com/watch?v=krqYoXmzj1k): scroll, ricerca.
- [Cos'è un conflitto e come risolverlo](https://www.youtube.com/watch?v=MzpW-k66XE8): flusso,
  Output con la base, le tre scelte quando un file è cancellato.
- [AI Merge Conflict Resolution](https://www.youtube.com/watch?v=EgNZ6elfbWg): pannello AI.
- [Pagina del merge tool](https://www.gitkraken.com/features/merge-conflict-resolution-tool)
