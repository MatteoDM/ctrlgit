# Difetti segnalati dagli utenti di altri client: li abbiamo anche noi?

24 dicembre 2026, su `main` a `4ff03e2a`. **Tutto letto, niente provato**: nessuna build, nessun test, nessuna finestra
aperta. `main` nel frattempo è andato avanti con il passo 5b: i casi 9 e 15, che tocca, ci sono ancora a `5afaa25b`. Dove
c'è scritto «provato con git» si intende il solo comando git, in un repository usa e getta, non CtrlGit.

Percorsi abbreviati: `core/` = `crates/ctrlgit-core/src/`, `core-tests/` = `crates/ctrlgit-core/tests/`, `ui/` =
`crates/ctrlgit-ui/src/`. Gli identificativi come `A3-07` servono a ritrovare le segnalazioni di partenza, che stanno fuori
dal repository in `~/.cache/ctrlgit-review/difetti-altrui/CORRISPONDENZE.md`.

Parole usate. **S, M, L**: stima della correzione (piccola, media, grande). **Imbuto**: il filtro del grafo sulla ricerca.
**Impronta**: ciò che CtrlGit confronta per sapere se la storia è cambiata. **e2e**: un test che guida tutta la finestra.
**D1–D33**: i difetti dell'inventario della 0.36; **D5, D19 e D28**, dove sono decisioni, stanno in `docs/spec/decisions.md`.
**Delicato**: riguarda un repository preparato apposta, e il come non è scritto qui.

## Il conto

| | |
| :--- | :--- |
| Client N | tutte le 318 segnalazioni, aperte e chiuse, con i commenti, e 511 delle 531 correzioni unite (tolte quelle su pacchetti e documenti) |
| Client F e Client I | 1 679 testi aperti (879 e 800), scelti fra 2 649 segnalazioni di difetto e le note di rilascio |
| Cause grezze, con i doppioni | 982, di cui 25 tolte: funzioni che CtrlGit non ha, o difetti possibili solo nella libreria dell'altro client |
| **Cause distinte** | **337** |
| CtrlGit **ce l'ha** | **265**: 9 gravi, 135 medie, 121 basse |
| **Sospetti** | **15** |
| **Non ce l'ha** | **57** |

Come leggere «ce l'ha». Una causa raccoglie più inneschi e prende l'esito del peggiore: basta uno. Sugli inneschi il quadro
è diverso: su 1 689 controllati, 1 007 non ci sono, 551 sì, 41 sono sospetti, 90 non ci riguardano. Le 121 cause basse sono
quasi tutte testi inesatti o casi rari. Le 135 medie comprendono molti messaggi falsi senza perdita di lavoro.

Ogni «ce l'ha» e ogni sospetto non basso è passato a un secondo agente, che ha riletto il codice da capo per smentirlo: su
528 difetti ne ha smentiti 3 e corretti in parte 80. È una percentuale bassa, quindi prima di correggere conviene comunque
una prova che fallisce. I «non ce l'ha» hanno avuto un solo lettore.

**Come sono stati scelti i testi di F e I.** Undici agenti, uno per categoria, hanno cercato nei titoli delle segnalazioni
di difetto, nelle note di rilascio e nelle correzioni unite, preferendo ciò che è stato corretto o riprodotto, e si sono
fermati quando le ricerche nuove ridavano gli stessi meccanismi. Limiti: molti testi sono stati letti in parte
(descrizione, primi commenti, correzione collegata); le segnalazioni senza etichetta di difetto non sono state cercate;
restano fuori titoli senza diagnosi, soprattutto crash. Su *rerere*, checkout parziale, nomi Unicode di macOS e nomi
riservati di Windows non è uscito quasi niente: vuol dire solo che lì non se ne parla. Fra parentesi i testi aperti,
contati dagli agenti: la somma supera i 1 679 perché molti li hanno aperti in più d'uno.

| Categoria | Parole cercate, le principali |
| :--- | :--- |
| Lavoro perso (205) | discard, stash, undo, amend, reset, checkout, remove, trash, untracked, ignored, lost |
| Riscritture e conflitti (225) | rebas(e), cherry, revert, squash, fixup, merge, conflict, continue, abort, skip, rerere |
| Diff e stage parziale (234) | hunk, patch, renam(e), binary, newline, crlf, line ending, encoding, bom, whitespace, untracked, chmod |
| Storia, grafo, rami, ricerca (170) | graph, log, history, ahead, behind, detached, tag, reflog, search, filter, blame, date |
| Sincronizzazione (180) | fetch, pull, push, force, upstream, remote, clone, prune, shallow, partial, diverge |
| Credenziali, SSH, firme, rete, servizi (167) | askpass, credential, token, host key, passphrase, gpg, sign, proxy, certificate, checks |
| Hook, LFS, sottomoduli, worktree, configurazione (225) | hook, lfs, submodule, worktree, sparse, bare, safe.directory, includeIf, pager, color |
| Windows, file e percorsi (205) | path, unc, wsl, symlink, junction, lock, permission, case, cmd, antivirus, code page |
| Blocchi, crash, prestazioni (247) | hang, freeze, deadlock, crash, panic, cpu, memory, slow, large, refresh, watch, race |
| Finestra, tastiera, testo (245) | ime, layout, altgr, tasti morti, dpi, monitor, gpu, sleep, appunti, font, emoji, focus |
| Programmi esterni, impostazioni, messaggi (250) | editor, terminal, difftool, temp, config, session, template, comment, trailer |

**Per la 0.35.** Un caso va deciso prima di pubblicare gli installer macOS: `⌘Q` esce senza chiedere (caso 3). Il caso 1 è
dello stesso tipo di B1, che fermò la 0.34: se fermi anche la 0.35 lo decide Matteo. Altri due sono piccoli e varrebbero
la pena (l'11 e la prima parte del 5). Nessuno di questi nasce nella 0.35.

## Già provati dalla sessione «Caccia alle perdite di dati»

Otto dei nove difetti gravi letti qui li ha trovati e provati, negli stessi giorni, anche quella sessione (il nono è il
caso 1; la riga A8-10, pure grave, viene solo da lei). Correzione e gravità si decidono sul suo rapporto, che dà *medio*
al primo e al quinto; qui solo il rimando, perché non si contino due volte.

| Difetto | Suo identificativo |
| :--- | :--- |
| *Unstage All* durante un merge, un cherry-pick o un revert lo chiude senza dirlo | STAGELINES-5 |
| Una risoluzione fatta a mano con un marcatore dimenticato è sostituita dal lato A | CONFLICT-1 |
| *Abort* di un rebase butta le modifiche fatte durante la fermata senza nominarle | OPERATION-1, OPERATION-2, UIRACE-7 |
| Il messaggio di commit che si sta scrivendo si perde chiudendo scheda o finestra | SETTINGS-1, UIRACE-4 |
| «Your changes are both in the stash and in the files» è falso | CHECKOUT-6, STASHSAVE-2 |
| Togliere un worktree cancella i commit dei suoi sottomoduli mai pubblicati | WORKTREE-1 |
| *Undo* verso un ramo che non c'è più scarta la cartella con lo stesso nome | CHECKOUT-1, UNDO-1 |
| File non UTF-8: stage e scarto di righe scrivono `�` | STAGELINES-1 |

Lo stesso vale per molti difetti medi (*Skip* a una fermata *Edit*, *Continue Revert* che salta un commit, *Amend* rimasto
spuntato, il messaggio del merge perso): nella tabella finale sono segnati «caccia». *Commit and push* che pubblica un
altro ramo (UIRACE-1) per quella sessione è grave; qui se ne è vista solo la parte media (A5-06).

## I quindici casi

In ordine di gravità, quelli che la caccia non aveva, o aveva solo in parte (casi 5 e 8). I casi 4, 5 e 12 sono delicati:
qui c'è solo che esistono, il come è in `~/.cache/ctrlgit-review/difetti-altrui/DELICATI.md`. I casi 1, 2, 5, 6 e 14 sono
passati alla caccia: per 2, 5, 6 e 14 le sue prime prove li riproducono già, e la contro-verifica è in corso.

### 1. *Open in …* (lo strumento esterno) butta le scelte non salvate del merge tool — grave, S, 0.35

- **L'utente vede**: ha scelto dei lati o scritto nell'*Output*, apre lo strumento esterno per guardare un conflitto e lo
  chiude senza salvare. Il merge tool riparte dal disco: le sue scelte non ci sono più, e nessuna domanda lo ha detto.
- **Quanto è probabile**: medio-basso. Serve passare allo strumento esterno a metà lavoro; basta anche uno strumento che
  torna subito.
- **Dove**: `ui/app/conflicts.rs:1142` lancia lo strumento senza guardare le scelte non salvate, che le altre strade
  proteggono rifiutando e dicendolo nella barra (`merge_picks_stay`). Ci si arriva dal pulsante
  (`ui/app/graph_tab.rs:616`), dal menu del file e dalla palette. Alla chiusura `ui/app/conflicts.rs:1267` riapre il file
  al posto dell'editor.
- **Correzione**: chiedere prima del lancio (il solo rifiuto toglierebbe il pulsante a chi ha già scelto); alla chiusura,
  se il file sul disco non è cambiato, lasciare l'editor com'è.
- **Come provarlo**: e2e con `merge_tool_command` che torna subito: scelto un lato di uno di due conflitti, dopo *Open in*
  le scelte ci devono essere ancora.

### 2. Sparito il `.git` di un repository aperto dentro un altro, le azioni vanno a quello sopra — medio, M, prima della 1.0

- **L'utente vede**: la stessa scheda, con lo stesso nome, mostra ramo, storia e modifiche del repository della cartella
  sopra. *Commit* finisce sul suo ramo. *Hard Reset* dice *Nothing uncommitted is thrown away* e butta le modifiche non in
  stage del repository sopra, senza Cestino.
- **Quanto è probabile**: basso. Serve un `.git` che sparisce con la scheda aperta. La strada più comune è un sottomodulo
  aperto e `git submodule deinit` nel terminale, o un worktree annidato tolto a metà.
- **Dove**: `core/repo.rs:680` controlla solo che la cartella esista; `core/git/exec.rs:2202` mette il limite alla ricerca
  verso l'alto solo se il `.git` c'è ma non è preso; `core/ops/working_tree_guard.rs:5189` guarda solo sotto la cartella
  aperta; la frase è in `ui/app/prompt_modal.rs:298`.
- **Correzione**: se la radice aperta non ha più un `.git` suo, l'aggiornamento e ogni scrittura si fermano e lo dicono.
  Il limite va messo solo per la radice aperta: altrove risalire è voluto.
- **Come provarlo**: test core con un repository e uno annidato, `.git` dell'annidato rinominato: `refresh_repo_state` e
  `commit` devono dare un errore, e il repository sopra restare com'era.

### 3. Uscite che saltano la domanda sul lavoro non salvato — medio, S per macOS nella 0.35, M il resto prima della 1.0

- **L'utente vede**: su macOS `⌘Q` e *Quit* dal menu dell'applicazione chiudono subito, benché la scheda `app.quit` e il
  `CHANGELOG.md` promettano la domanda. Lo stesso allo spegnimento o al riavvio di Windows, con `SIGTERM`, e su Linux e
  macOS chiudendo il terminale da cui si è avviato `ctrlgit`. Vanno persi i file in modifica, le scelte del merge tool e
  il piano del rebase.
- **Quanto è probabile**: su macOS alto, è il modo normale di uscire (sarebbe grave, ma macOS è fuori dalla 1.0, D19).
  Basso altrove.
- **Dove**: `apps/ctrlgit/src/main.rs:166` non tocca il menu predefinito di winit, che lega `⌘Q` alla chiusura immediata;
  la domanda sta solo in `ui/app/repo_tabs.rs:466`. Nessun codice tratta la fine della sessione o i segnali.
- **Correzione**: togliere il menu predefinito **e** far valere `⌘Q` anche con il cursore in un testo o un dialogo aperto:
  oggi `ui/app/shortcuts.rs:283` lì lo ignora, proprio quando c'è un file in modifica. *Quit* dal Dock resta scoperto.
  Poi: su Windows rispondere alla fine della sessione con un motivo se c'è lavoro aperto; su Linux e macOS staccarsi dal
  terminale all'avvio.
- **Come provarlo**: un file in modifica, poi `⌘Q` su un Mac vero, perché il runner non basta. Se non si può, scriverlo
  nei *Known issues* della 0.35.

### 4. Una cartella o un testo preparati possono far partire un programma — medio, S ciascuno, prima della 1.0

- **L'utente vede**: con un'azione che sembra innocua può partire un programma che non ha scelto.
- **Quanto è probabile**: molto basso per caso; serve un repository o un testo ostile. Quattro strade: una per macOS, due per
  Windows (**sospette**, da provare sul nodo Windows), una per tutti.
- **Correzione**: in `DELICATI.md`, piccola per ciascuna strada.
- **Come provarlo**: i passi sono in `DELICATI.md`. Il controllo di fiducia non copre queste strade: va detto in
  `docs/spec/security.md`.

### 5. Scritture fuori dal repository con contenuti preparati — medio, S ciascuna; la prima nella 0.35

- **L'utente vede**: in un caso basta aprire una vista perché un altro file, anche fuori dal repository, resti vuoto;
  negli altri un'azione agisce altrove, e l'esito non lo dice.
- **Quanto è probabile**: basso. Per il primo un clone non basta: serve una cartella ricevuta in altro modo (un archivio,
  un disco condiviso).
- **Correzione**: piccola per ciascuna, in `DELICATI.md`; quella del primo è una riga, provata con git.
- **Come provarlo**: un test core per strada. Una è EDITOR-2 della caccia.

### 6. Vista affiancata: le righe scelte finiscono in un ordine diverso da quello mostrato — medio, M, prima della 1.0

- **L'utente vede**: in un blocco con una riga nuova fra due righe modificate, mette in stage solo quella: l'indice la
  registra dopo l'altra. Se invece si scarta la riga modificata che le sta sotto, è il file sul disco a cambiare ordine.
  L'esito dice che è andato tutto bene, e la guida promette che ciò che si prende *lands where its row is*.
- **Quanto è probabile**: medio per chi fa stage parziale: una riga aggiunta fra righe modificate è comune nel codice.
- **Dove**: la vista allinea per somiglianza (`ui/inspector/diff_view.rs:1135`), la patch accoppia per posizione
  (`core/ops/patch.rs:359`).
- **Correzione**: usare nella patch lo stesso allineamento della vista (`inline_block_diff` è già nel core); correggere
  anche la regola in `docs/spec/features/changes.md:423`.
- **Come provarlo**: aggiungere a `core-tests/ops_workflows_e2e.rs:3221` il blocco di `ui/inspector/diff_view.rs:4377`. Le
  patch ricavate dal codice, date a git, danno già l'ordine sbagliato.

### 7. Un fetch automatico che non risponde blocca *Stage*, *Commit* e ogni scrittura — medio, M, 0.36

- **L'utente vede**: *Staging…* per decine di secondi, a volte senza fine. Non è detto che si aspetta il fetch, e *Cancel*
  ferma anche lo stage.
- **Quanto è probabile**: medio. Portatile fuori dalla rete aziendale o VPN spenta, con le impostazioni di partenza: il
  fetch parte all'apertura e ogni 5 minuti. Un server che rifiuta subito non dà il problema, uno che tace sì.
- **Dove**: `ui/app/refresh.rs:601` tiene il lucchetto di scrittura per tutto il fetch, senza limite di tempo. La fila
  unica è voluta (D5), l'attesa di ciò che l'utente ha chiesto no.
- **Correzione**: una scrittura chiesta dall'utente ferma il fetch automatico, che si rifà dopo; un limite di connessione
  solo per quel fetch; intanto dire che cosa si aspetta.
- **Come provarlo**: e2e con un remoto che accetta e tace: lo stage deve finire entro il suo tempo normale.

### 8. Una lettura fallita è mostrata come «vuoto» — medio, M, 0.36

- **L'utente vede**: *Working tree clean* con delle modifiche, *No commits to show* con la spiegazione per un repository
  nuovo, o una storia che sembra finita lì. L'errore di git sta solo nella *Git Console*. Se falliscono i rami, sono
  dimenticati anche quelli nascosti nel grafo. Il peggio: con il ref del ramo vuoto *Discard all changes* prende ogni file
  per nuovo e lo toglie (nel Cestino, se acceso); a metà di un merge il merge tool si chiude con le scelte non salvate.
- **Quanto è probabile**: basso. Indice rovinato, un ref vuoto dopo un'interruzione di corrente, un oggetto mancante, un
  filtro che fallisce. Il *Discard all* è riprodotto dalle prime prove della caccia: se la contro-verifica regge, la
  gravità va rivista.
- **Dove**: `core/repo.rs:768` (stato), `core/repo.rs:730` (rami), `core/repo.rs:1465` e `1498` (storia): l'errore diventa
  un elenco vuoto; `core/ops/working_tree_guard.rs:3820` prende ogni errore per «nessun commit». Lo stato è anche
  STATUSREAD-2 della caccia; già in roadmap solo per un `.git` rotto.
- **Correzione**: portare l'errore fino alla finestra, come si fa per i worktree (`core/repo.rs:748`), tenere le righe di
  prima e non spostare la selezione.
- **Come provarlo**: un test in `core-tests/refresh_ops.rs` con l'indice rovinato, uno con un ref vuoto, uno con un
  antenato cancellato.

### 9. *Publish* di un ramo che ha già un upstream ne crea un altro — medio, M, prima della 1.0

- **L'utente vede**: un ramo segnato *LOCAL* con il pulsante *Publish*, benché l'upstream ci sia. Se il ramo remoto ha un
  altro nome, il push ne crea uno nuovo con il nome locale e riscrive l'upstream, e quello di una pull request da un fork
  non si muove. Con lo stesso nome va al posto giusto, ma il ramo resta *LOCAL*.
- **Quanto è probabile**: medio-basso. Rami di pull request da fork, cloni *Shallow* con un ramo solo.
- **Dove**: `core/ops/remote.rs:1146` legge solo l'upstream che ha un riferimento locale; `core/ops/remote.rs:1230` fa
  `--set-upstream`. In questa strada `branch.<nome>.merge` non è letto. Git, da solo, rifiuterebbe (provato).
- **Correzione**: distinguere «upstream configurato ma non scaricato» da «nessun upstream»; nel primo caso mandare lì o
  aprire *Where to Push?*.
- **Come provarlo**: test core con `branch.X.merge` di nome diverso: configurazione e rami del remoto non devono cambiare.

### 10. Conflitto su un file Git LFS risolto riga per riga nel puntatore — medio, M, prima della 1.0

- **L'utente vede**: nel merge tool `oid sha256` e `size` invece del file. Può comporre un puntatore che non corrisponde a
  niente e leggere *Resolved*. Anche scegliendo bene, sul disco resta il puntatore, con lo stato pulito.
- **Quanto è probabile**: medio per chi usa LFS in squadra, nullo per gli altri.
- **Dove**: `core/ops/conflict.rs:811` scrive il testo scelto; il merge tool non guarda se le versioni in conflitto sono
  puntatori LFS, benché la funzione ci sia (`core/repo.rs:2835`).
- **Correzione**: trattarlo come un file binario: dirlo, e offrire le versioni intere, che passano dai filtri.
- **Come provarlo**: due rami che cambiano lo stesso puntatore; dopo la scelta il file sul disco deve essere quello vero.

### 11. Segreti: un controllo prima dell'AI che a volte non vede niente, e il token di un clone a schermo — medio, S, 0.35

- **L'utente vede**: niente, ed è il problema. Con un `diff.external` o `color.ui=always` suoi il controllo «può contenere
  una password» non trova mai niente, e con *Ask before sending* spento (di partenza è acceso) le modifiche partono senza
  domanda. I segreti di forma certa sono ancora cercati. Un `.env` in una cartella dal nome accentato non è riconosciuto.
  Un clone da `https://utente:token@…` scrive il token nella barra e nella scheda *Messages*, che *Copy Log* copia.
- **Quanto è probabile**: basso per l'AI, medio per il token del clone.
- **Dove**: `core/ai.rs:867` lancia `git diff` senza le opzioni neutre che gli altri diff hanno; `core/ai.rs:742` divide
  un testo che non c'è; `ui/app.rs:6620` mostra l'indirizzo com'è, mentre la maschera esiste per la *Git Console*
  (`core/git/exec.rs:156`).
- **Correzione**: le opzioni neutre e l'elenco dei nomi con `-z`; la maschera anche per i messaggi.
  `docs/spec/security.md` dice coperti tutti e due i rischi (righe 49 e 51).
- **Come provarlo**: due casi in `core-tests/ai_recipient.rs`; un e2e che cerca il token in *Messages*.

### 12. Una firma mostrata valida quando non lo è — medio, S, prima della 1.0

- **L'utente vede**: in certe condizioni *Verified* su un commit non firmato, preparato apposta. In più, senza malizia, un
  **tag** firmato con una chiave appena importata è detto *Cryptographically Verified (Good Signature)*, mentre per un
  commit con la stessa chiave CtrlGit dice *Signed (untrusted key)*.
- **Quanto è probabile**: basso il primo; medio il secondo per chi verifica i tag.
- **Dove**: per il tag `core/ops/tag.rs:131`, che guarda solo l'uscita di git. Per il commit, `DELICATI.md`.
- **Correzione**: per i tag leggere l'esito in forma grezza; per i commit in `DELICATI.md`.
- **Come provarlo**: un test core per ciascuno, con una chiave usa e getta non fidata.

### 13. Un'immagine molto lunga o una riga enorme chiudono l'app — medio, S e M, prima della 1.0

- **L'utente vede**: clicca un PNG o un JPEG con un lato oltre il limite della scheda grafica (16 384 pixel su molte, mai
  meno di 8 192) e CtrlGit si chiude, ogni volta. Un file con una riga di circa 1,7 milioni di caratteri fa lo stesso; già
  prima la finestra va a scatti.
- **Quanto è probabile**: basso. Schermate molto lunghe, fogli di sprite, file generati su una riga sola.
- **Dove**: `ui/inspector/image_diff.rs:456` carica l'immagine intera, mentre SVG e anteprima Markdown hanno un tetto;
  `ui/inspector/code_view.rs:172` impagina tutta la riga anche se se ne vede un pezzo.
- **Correzione**: ridurre l'immagine prima di caricarla (S); impaginare solo le colonne in vista (M).
- **Come provarlo**: test con `max_texture_side` 8 192 e un PNG 20 000 × 10; la riga lunga nella finestra vera.

### 14. Un doppio clic esegue due volte — medio, S, prima della 1.0

- **L'utente vede**: doppio clic su *Pop* con due stash: li applica e li toglie tutti e due, e la barra dice solo *Pop
  stash completed*. Con *Stage Hunk* il secondo clic di solito dà *patch does not apply*; in un testo ripetitivo può
  mettere in stage due volte la stessa aggiunta.
- **Quanto è probabile**: medio-basso. Il primo comando deve finire prima del secondo clic, cosa normale su un repository
  piccolo.
- **Dove**: `ui/app.rs:3646` chiede sempre `stash@{0}`; `ui/app/graph_tab.rs:1171` costruisce la patch dal diff mostrato,
  non ancora riletto. Lo stash si ritrova con *Find dropped stashes*.
- **Correzione**: legare *Pop* allo stash visto, come fanno già i menu, e spegnere i pulsanti dello stage fino alla
  rilettura.
- **Come provarlo**: e2e con due stash e due clic, il secondo prima della rilettura: deve restarne uno.

### 15. Viste che restano vecchie senza dirlo: worktree e *Compare* — medio, S e M, 0.36 e prima della 1.0

- **L'utente vede**: un worktree aggiunto, tolto o passato a un altro ramo nel terminale non cambia nella barra laterale,
  nelle etichette e nei menu finché non si muove un ref o non si preme F5. *Compare* fra due rami resta ai commit di
  quando è stato aperto, e F5 non lo aggiorna; il pulsante **Compare** sì, ma niente dice che serve.
- **Quanto è probabile**: medio per chi lavora con più worktree o con agenti; alto per chi rivede un ramo mentre ci
  lavora.
- **Dove**: `core/git/gitdir.rs:503`, l'impronta che decide se rileggere, non guarda `worktrees/`;
  `ui/app/compare_view.rs:787` ricorda la coppia per nome.
- **Correzione**: i worktree nell'impronta (S), insieme a D21 nel passo 4 della 0.36; *Compare* rilegge, o dice che i rami
  si sono mossi, senza buttare un file in modifica (M).
- **Come provarlo**: in `core-tests/refresh_ops.rs`, un checkout in un worktree collegato non deve più dare *Unchanged*.

## Che cosa insegna alla 0.36

Problemi che la voce *La 0.36* e i documenti che cita non prevedono, o prevedono solo in parte (2 e 5). Per ognuno, la
frase da aggiungere al «Fatto quando» del passo.

1. **Passo 1: con l'imbuto acceso uno stage porta via dalle modifiche.** D13 parla del commit scelto; anche un diff aperto
   viene chiuso, perché ogni lettura completa sceglie il primo trovato (`ui/app/messages.rs:1068`). *Aggiungere*: con
   l'imbuto acceso e il diff di una modifica aperto, uno stage e un commit dal terminale li lasciano aperti.
2. **Passo 2: la ricerca riparte a ogni azione, anche a storia ferma** (`ui/app/refresh.rs:355`). Sul kernel oggi sono 24
   s, con il prototipo 5–12; con i ref che si muovono spesso può non finire mai. `opzione2-ricerca.md` dice che
   all'aggiornamento riparte: va cambiato. *Aggiungere*: uno stage non la fa ripartire; con commit nuovi si cerca solo fra
   quelli; due aggiornamenti non le impediscono di finire.
3. **Passo 2: l'ordine dei trovati non è deciso.** Oggi è per data d'autore, la camminata è per data di commit: arrivando
   a mano a mano, le righe si sposterebbero sotto il clic. E un confronto fra due trovati prende come più vecchio la riga
   più bassa (`ui/app.rs:5898`), che dopo un rebase può essere il discendente. *Aggiungere*: i nuovi trovati vanno solo in
   fondo, e il verso di un confronto viene dalla parentela.
4. **Passo 2: tolto l'imbuto e cambiata subito scheda, al ritorno l'elenco è ancora filtrato**
   (`ui/app/repo_tabs.rs:1028`), e la barra dice storia intera. Con il grafo «da un commit» sarà più frequente.
   *Aggiungere*: un test per vista (imbuto, *First-Parent*, da un commit).
5. **Passo 4: una lettura fallita sostituisce le righe buone con un grafo vuoto** (caso 8). Che con il riuso il guasto
   resti nascosto è già scritto in `opzione2-punti.md`; di nuovo c'è che F5 svuota tutto. *Aggiungere*: con un antenato
   cancellato o un ref vuoto le righe restano e l'errore è detto.
6. **Passo 4: avanti e indietro di ogni ramo si ricontano a ogni lettura completa, e la storia li aspetta**
   (`core/git/inproc_state.rs:517`, `core/repo.rs:827`). Già misurato: 478 s sul kernel con 43 rami senza commit-graph.
   *Aggiungere*: a punte ferme nessun conto si rifà, e le soglie valgono anche con 20 rami lontani dal loro upstream.
7. **Passo 4: i worktree cambiati dal terminale** (caso 15). La voce prevede solo quello staccato. *Aggiungere*: `worktree
   add` di un ramo esistente, `remove` e un checkout in un worktree collegato si vedono al primo aggiornamento leggero.
8. **Passo 4: molti commit scelti in fondo fermano la finestra.** Per ogni commit scelto si scorrono tutte le righe
   (`ui/app/refresh.rs:153`): con 1 000 scelti a 300 000 righe sono circa 300 milioni di confronti (stimato).
   *Aggiungere*: con quella selezione nessun fotogramma oltre 50 ms.
9. **Passo 6: la pagina seguente aspetta la lettura dei file** (`ui/app/graph_tab.rs:1821`), che non c'entra con la
   storia. Con uno stato lento *Fine* avanza di una pagina per lettura, e pagine più grandi non bastano. *Aggiungere*: la
   pagina arriva anche con una lettura dello stato in corso.

## Voci proposte per la roadmap

Da decidere con Matteo; ognuna è «fatta» quando passa la prova scritta nel suo caso.

- **0.35**: caso 3 (solo `⌘Q`, o il *Known issue*), 1, 11 e la prima strada del 5. Tutti S.
- **0.36**: casi 7 e 8, i worktree del 15, le nove aggiunte qui sopra.
- **Prima della 1.0**: casi 2, 4, 6, 9, 10, 12, 13, 14, il resto del 3, del 5 e del 15.
- **Piccole e frequenti**, una voce sola (S ciascuna): *Reword Commit* con un messaggio lungo spinge i pulsanti fuori
  dallo schermo (`ui/app/prompt_modal.rs:4466`); dopo un primo push rifiutato il *Pull* proposto fallisce sempre perché
  manca l'upstream; con più di cento verifiche il segno della CI può essere verde con una fallita
  (`core/ci_status.rs:492`).
- Il resto della tabella non chiede una voce: si corregge quando si tocca il suo codice.

## Tutte le altre cause

Una riga per causa, con la stima della correzione in fondo. *Grave*, *medio* e *basso* vogliono dire che CtrlGit ce l'ha.
«caso N» rimanda ai quindici, «caccia» al rapporto di quella sessione. Un asterisco dopo il codice (11 righe) vuol dire
che la causa in senso stretto non c'è, ma c'è un difetto vicino.

### Modifiche, stage, scarto

| | Causa | Esito | Dove, o perché | |
| :--- | :--- | :--- | :--- | :--- |
| A1-01 | Lo stato resta vecchio se git riscrive l'indice nello stesso istante di orologio | medio | Un indice riscritto con la stessa data, o con una più vecchia, non è riletto: `core/git/inproc.rs:2271`; caccia: STATUSREAD-4, che lo dà basso | M |
| A1-03 | Lo stage di una sola riga in un blocco modificato mette le righe in ordine sbagliato | medio | Se nel blocco c'è una riga inserita, la patch accoppia le righe per posizione e non come le mostra la vista affiancata: caso 6 |  |
| A1-06 | Stage, scarto o clic destro chiudono o cambiano il diff aperto senza motivo | medio | Scartare un altro file, o eliminare un tag o uno stash, chiude il diff aperto; se è aperto il merge tool, le scelte non salvate non si raggiungono più: `ui/app.rs:3340` | S |
| A1-07 | Un'azione su un file rinominato tratta solo uno dei due nomi | medio | Lo stash di un file rinominato mette via solo il nome nuovo: la cancellazione del vecchio resta in stage. `ui/app/graph_tab.rs:368`, `core/ops/stash.rs:14`; caccia: STASHSAVE-6 | M |
| A1-10 | L'ultima riga senza a capo finale non si seleziona, o va in stage male | medio | In un file senza a capo finale, stage, unstage o scarto di alcune righe può incollare due righe in una: `core/ops/patch.rs:370`; caccia: STAGELINES-3 | S |
| A1-11 | La patch di poche righe porta con sé l'intestazione del diff intero | medio | Qui è l'opposto: la patch perde i permessi, e *Stage Hunk* di un file nuovo toglie il bit di esecuzione o fa di un collegamento un file. `core/ops/patch.rs:434`; caccia: STAGELINES-9 | S |
| A1-12 | Chiudere una scheda non attiva perde le modifiche non salvate dell'editor | medio | I file dell'editor sono protetti, ma uscendo si perdono senza domanda il messaggio di commit e quello di un'operazione in un'altra scheda: `ui/app/repo_tabs.rs:437`; caccia: SETTINGS-1, SETTINGS-2 | S |
| A1-14 | Lo scarto toglie il file dal disco e, se il ripristino fallisce, il file resta cancellato | medio | Un hook `post-checkout` che fallisce fa dire fallito uno scarto riuscito e, a Cestino spento, lascia i file non tracciati: `core/ops/index.rs:1099`, `core/ops/working_tree_guard.rs:2289` | M |
| A1-15 | `HEAD` o un nome di ramo si confonde con un file che ha lo stesso nome | medio | Con un file o una cartella `HEAD` nella radice, *Discard all*, Hard Reset e la vista Bisect falliscono, e Undo dà un motivo falso: `core/ops/working_tree_guard.rs:3816`, `core/ops/undo.rs:31` | S |
| A1-17 | La conferma dello scarto promette qualcosa di diverso da ciò che accade | medio | Il testo segue l'azione e si rilegge al clic, ma in due casi promette il Cestino o nomina file che non corrispondono: caccia: DISCARD-3, DISCARD-8 |  |
| A1-24 | Lo stage di tutto prende file che l'utente non ha visto né scelto | medio | Con `status.showUntrackedFiles=no`, *Stage All Changes* mette in stage anche i file non tracciati che la lista nasconde: `ui/app/working_changes.rs:84`, `core/ops/index.rs:233` | S |
| A1-25 | L'azione sulle righe non fa nulla e non lo dice | medio | Gli esiti vuoti sono detti, ma in un file non UTF-8 stage e scarto di righe scrivono `�` al posto delle lettere accentate: `ui/app/graph_tab.rs:1118`; caccia: STAGELINES-1 | S |
| A1-27 | L'uscita di git è letta male con le copie o con nomi di file insoliti | medio | Il controllo dei segreti prima dell'AI non riconosce i nomi che git mette fra virgolette, per esempio con un accento nel percorso: caso 11 |  |
| A1-04 | L'azione colpisce un file diverso da quello indicato, o solo uno dei selezionati | basso | Dopo un Ctrl+clic che toglie un file dalla selezione, Space agisce solo su quel file e non sui selezionati: `ui/app/working_changes.rs:483` | S |
| A1-05 | Un tasto premuto per sbaglio unisce le righe già in stage a quelle ancora da rivedere | basso | Space, + e *Stage File* mettono in stage il file intero e la scelta fatta riga per riga si perde, senza Undo; il contenuto resta: `ui/app/working_changes.rs:13`. Già detto in parte nella scheda | M |
| A1-08 | Stage o scarto di un file cancellato tocca la cartella che ne ha preso il posto | basso | Lo stage del file cancellato `foo` aggiunge anche i file nuovi della cartella `foo/`: `core/ops/index.rs:213`. Lo scarto invece li manda nel Cestino o si ferma | S |
| A1-09 | Un nome di file con caratteri speciali è preso da git come modello e colpisce altri file | basso | Stage e scarto sono letterali, ma il diff letto da git di un file con `[ ] * ?` nel nome mostra anche le modifiche di altri file: `core/ops/diff.rs:237` e `:356` | S |
| A1-13 | Il salvataggio copre le modifiche fatte da un altro programma | basso | L'editor chiede. Nel merge tool un file cresciuto oltre 50 MiB passa il controllo ed è sovrascritto senza domanda: `core/ops/conflict.rs:65`; caccia: CONFLICT-13 | S |
| A1-20* | Un percorso che è insieme file eliminato e cartella nuova rompe l'albero dei file | basso | L'albero li mostra come due voci, ma lo stage del file eliminato prende anche i file nuovi della cartella, e il messaggio ne conta uno: `core/ops/index.rs:213`. Stesso difetto di A1-08 | S |
| A1-28 | Le combinazioni insolite tra indice e disco sono mostrate male o fanno fallire lo stage | basso | Un solo file non tracciato sparito dopo l'ultima lettura fa fallire lo stage di tutti gli altri; l'errore è detto e basta riprovare: `core/ops/index.rs:213` | S |
| A1-29 | La regola scritta in `.gitignore` non vale per il file scelto, o vale anche per altri | basso | *Add to .gitignore* su un file già tracciato scrive la regola ma non avvisa che non ha effetto: il file resta in lista. `ui/app/graph_tab.rs:299`, `core/ops/gitignore.rs:84` | S |
| A1-02 | Nella vista affiancata lo stage di righe prende anche il lato non selezionato | non ce l'ha | È voluto e si vede: la riga accanto è evidenziata e contata (`ui/inspector/diff_view.rs:1291`, test `side_by_side_a_selection_on_one_side_takes_the_whole_rows`). In Unified si prende un lato solo |  |
| A1-16 | Se il Cestino rifiuta il file, lo scarto sembra riuscito senza fare nulla, o resta bloccato | non ce l'ha | Su Windows il Cestino che non terrebbe i file è riconosciuto prima (`core/trash.rs:103`); un suo errore ferma lo scarto. Due casi vicini sì: caccia: DISCARD-2, DISCARD-6 |  |
| A1-18 | Un errore nella lettura dei sottomoduli blocca lo scarto di qualsiasi file | non ce l'ha | I sottomoduli si guardano dopo lo scarto e solo fra i percorsi scelti; un `.gitmodules` illeggibile vale come elenco vuoto: `core/ops/submodule.rs:2331` |  |
| A1-19 | Un file è creduto dentro una cartella solo perché il nome comincia allo stesso modo | non ce l'ha | Ogni percorso va a git intero e letterale (`core/ops/index.rs:113`); le cartelle si confrontano con la `/` finale. Test `in_folder_needs_a_whole_folder_name` |  |
| A1-21 | Prendere un file da un commit sovrascrive le modifiche locali senza dirlo | non ce l'ha | Se c'è lavoro non registrato chiede prima, e la versione sostituita va nel Cestino: `ui/app/restore_file.rs:43`, test `e2e_restoring_a_file_with_uncommitted_changes_asks_first` |  |
| A1-22 | Il lavoro si ferma a metà quando la finestra non viene ridisegnata | non ce l'ha | Ogni operazione gira intera su un thread del repository (`ui/app/repo_work.rs:140`) e i risultati si raccolgono anche a finestra nascosta (`ui/app/messages.rs:8`) |  |
| A1-23 | Il commit rifà l'indice dai file su disco e perde ciò che era stato preparato a mano | non ce l'ha | Il commit lancia solo `git commit -m` sull'indice com'è, senza `add`, `-a` o percorsi: `core/ops/index.rs:1366` |  |
| A1-30 | Un sottomodulo è trattato come un file qualsiasi nello stage e nello scarto | non ce l'ha | È riconosciuto dal modo 160000 (`core/ops/index.rs:803`); lo scarto lo riporta al commit registrato o lo lascia e dice perché. Test in `core-tests/submodule_management.rs:636` |  |

### Diff, testo, codifiche, fini riga

| | Causa | Esito | Dove, o perché | |
| :--- | :--- | :--- | :--- | :--- |
| A2-04 | File non UTF-8 o binari: errore o testo illeggibile invece del contenuto | **grave** | In un file Latin-1 lo stage di righe mette nell'indice `U+FFFD` al posto delle lettere accentate; lo scarto lo scrive nel file (`ui/app/graph_tab.rs:1118`, `core/ops/patch.rs:214`). caccia: STAGELINES-1 | S |
| A2-05 | File cifrati o filtrati mostrati come sono memorizzati, o convertiti da un lato solo | medio | Con un `textconv` lo stage di righe mette nell'indice il testo convertito, con un file cifrato il segreto in chiaro (`core/ops/diff.rs:227`, `ui/app/graph_tab.rs:1118`). caccia: STAGELINES-2 | M |
| A2-06 | La configurazione diff dell'utente cambia il testo che il programma interpreta | medio | Il diff per il messaggio AI eredita colori e `diff.external`, e il controllo dei segreti non li riconosce: caso 11. Le viste sono protette, salvo il `textconv` nello stage di righe (caccia: STAGELINES-2) |  |
| A2-09 | Stage di alcune righe rifiutato o sbagliato perché la patch parziale è composta male | medio | *Discard Hunk* e *Unstage Hunk* possono colpire un altro punto uguale (`core/ops/patch.rs:398`; caccia: STAGELINES-4). Senza a capo finale due righe si incollano (STAGELINES-3); byte non UTF-8: STAGELINES-1 | S |
| A2-11 | Diff vuoto senza spiegazione, o con una spiegazione falsa | medio | Con gli spazi nascosti, un cambio di permessi, una rinomina pura o un binario sono detti «solo spazi»: il diff senza blocchi diventa testo vuoto (`core/text_diff.rs:175`, `ui/app/graph_tab.rs:1138`) | S |
| A2-13 | Lettura o colori del diff mancanti che nessuno richiede di nuovo | medio | In Compare una lettura fallita è detta «Binary file or no differences.» e non è ripetuta (`ui/app/compare_view.rs:215`). Medio anche: un'immagine non letta è detta «File deleted» (`ui/app/diffs.rs:311`) | S |
| A2-16 | Chiusura improvvisa se il diff cambia mentre si seleziona con il mouse | medio | In Compare, `Ctrl+C` con una selezione rimasta da un diff riletto può chiudere il programma o copiare altre righe (`ui/app/compare_view.rs:2030`, `ui/inspector/diff_view.rs:1320`). Letto, non provato | S |
| A2-19 | Diff enormi letti e disegnati sul thread dell'interfaccia | medio | Una riga di uno o più MB è impaginata tutta sul thread della finestra, che si blocca (`ui/inspector/code_view.rs:175`); la possibile chiusura è il caso 13 | M |
| A2-26 | File nuovo mostrato come vuoto quando il confronto va storto | medio | Gli errori di git sono mostrati, non presi per file vuoto. Resta un caso delicato: caso 5 |  |
| A2-02 | Un file scritto dal programma prende il fine riga sbagliato | basso | *Overwrite* di un conflitto cambiato su disco sposta il file nel Cestino prima di leggerne i fini riga: esce misto o in LF (`ui/app/conflicts.rs:771`, `core/ops/conflict.rs:808`) | S |
| A2-08 | Diff in un formato non previsto: file in conflitto o cambio di tipo | basso | Se un file diventa un link o un sottomodulo, *Stage Hunk* è offerto ma git lo rifiuta sempre, con un errore che non spiega (`core/ops/patch.rs:252`, `ui/app/graph_tab.rs:1217`). In parte già in roadmap | S |
| A2-10 | File rinominato mostrato come tutto nuovo, tutto tolto o senza modifiche | basso | Le rinomine in stage sono giuste; una copia riconosciuta da git (`diff.renames=copies`) appare tutta nuova, perché il diff è chiesto con `-M` e non `-C` (`core/ops/diff.rs:350`) | S |
| A2-12 | Sotto la voce scelta resta il diff di un altro file, commit o momento | basso | Se dopo uno stage di righe si apre subito lo stesso file in un commit, sotto il commit appare il diff della cartella di lavoro (`ui/app.rs:5008`). Immagini ed esadecimale non seguono il disco: già in roadmap | S |
| A2-14 | Il diff salta o torna all'inizio perdendo il punto di lettura | basso | `F7` parte dall'ultima modifica attiva, non da quella in vista, e dopo uno stage può saltarne una (`ui/inspector/diff_view.rs:3076`); uno stage parziale può anche ricentrare la vista (:3007) | S |
| A2-15 | A capo automatico e tabulazioni calcolati con misure diverse da quelle disegnate | basso | Con *Word Wrap* acceso le righe con caratteri larghi (cinese, emoji) escono dal bordo e sono tagliate: ogni carattere conta una colonna (`ui/inspector/code_view.rs:55`) | M |
| A2-20 | Colori del codice calcolati su un testo diverso dalla riga mostrata, o su una riga isolata | basso | I blocchi di un diff PHP senza `<?php` restano senza colori, perché ogni blocco ricomincia la grammatica (`ui/inspector/diff_view.rs:1381`, `ui/syntax.rs:142`); lo stesso nei blocchi `php` del Markdown | S |
| A2-21 | Parola allungata o accorciata evidenziata da un solo lato | basso | Da `30` a `300` il lato tolto non ha evidenza sulla parola: l'intervallo vuoto è scartato (`core/inline_diff.rs:461` e 1144). La riga resta colorata come tolta | S |
| A2-23 | Nomi di file con virgolette, tab o a capo letti o scritti senza la quotatura di git | basso | *File History* di un file con virgolette, tab o barra inversa nel nome mostra diff vuoti e non ripristina le versioni: il nome resta quotato (`core/ops/history.rs:433` e 526) | S |
| A2-24 | Byte e caratteri confusi nel testo con caratteri di più byte | basso | *Clean Up Branches* non riconosce come unito un ramo il cui nome finisce con uno spazio Unicode (`U+3000`): `trim` lo toglie da un solo lato del confronto (`core/ops/branch.rs:1337` e 1370) | S |
| A2-27 | File temporaneo già presente preso per buono senza controllarlo | basso | Un oggetto Git LFS troncato o guasto nella cache locale è mostrato come contenuto della versione, senza confrontarlo con dimensione e `oid` del puntatore (`core/repo.rs:2867`) | S |
| A2-28 | File precedente e successivo non funzionano nel diff di un commit | basso | Nei commit funziona; dopo uno stash in conflitto *Next conflicted file* scorre l'elenco sbagliato, perché quello dei conflitti è usato solo con un'operazione in corso (`ui/app.rs:5603`) | S |
| A2-18 | I colori del codice chiudono o bloccano il programma su file insoliti | sospetto | Non abbiamo trovato un file che blocchi i colori. Se ci fosse, sparirebbero fino al riavvio: il loro thread non ha limite di tempo (`ui/syntax.rs:957`). La finestra resterebbe viva | S |
| A2-01 | File con CRLF mostrato come tutto cambiato per i soli fini riga | non ce l'ha | Il lato su disco è convertito nella forma che git memorizza prima del confronto (`core/git/inproc.rs:1591`); `worktree_diffs_match_git_test` lo confronta con git, anche con `autocrlf` |  |
| A2-03 | Il ritorno a capo CR crea righe in più o rompe la selezione | non ce l'ha | Le righe si dividono solo su `\n` e il CR in coda è tolto solo dal testo disegnato (`ui/inspector/diff_view.rs:504` e 534); la patch lo tiene: `selected_lines_keep_their_line_endings_and_whitespace` |  |
| A2-07 | Una riga del file scambiata per intestazione del diff | non ce l'ha | Le intestazioni si leggono solo fuori da un blocco (`ui/inspector/diff_view.rs:527`, `core/ops/patch.rs:251`); test `lines_that_look_like_file_headers_are_staged_and_discarded_like_the_others` |  |
| A2-17 | Si seleziona o si copia dal diff un testo diverso da quello indicato | non ce l'ha | La selezione è in riga e byte del testo senza segno, non sullo schermo (`ui/inspector/code_view.rs:745` e 1065); test `e2e_compare_selects_and_copies_the_text_of_a_diff`. Resta il caso di Compare in A2-16 |  |
| A2-22 | Righe sfasate di una: blame sulla riga sbagliata o contenuto falso nel diff espanso | non ce l'ha | Testo e autori del blame vengono dalla stessa uscita di git (`core/ops/history.rs:96`); il file intero è un diff riletto: `expanded_diffs_show_the_whole_file_in_process_and_with_git` |  |

### Rebase, riscritture, conflitti

| | Causa | Esito | Dove, o perché | |
| :--- | :--- | :--- | :--- | :--- |
| A3-02 | Togliere tutto dallo stage cancella lo stato dei conflitti di un merge in corso | **grave** | *Git: Unstage All Changes* durante un merge o un revert lancia `git reset`: l'operazione finisce e i conflitti escono dall'indice, senza dirlo. `core/ops/index.rs:248`; caccia: STAGELINES-5 | S |
| A3-07 | Il lavoro nel merge tool va perso, o copre ciò che è cambiato intanto sul disco | **grave** | Un file risolto in un altro editor con un marcatore dimenticato si apre con A scelto e *Save* cancella la risoluzione: `ui/inspector/conflict_merge/state.rs:43`; caccia: CONFLICT-1. Grave anche il caso 1 | S |
| A3-12 | Annullare un rebase butta le modifiche fatte durante la sosta senza dirlo | **grave** | *Abort* butta le modifiche fatte alla sosta senza elencarle né usare il Cestino: `core/ops/operation.rs:1283`; caccia: OPERATION-1, OPERATION-2. Medio anche *Skip* a una sosta edit: caccia: OPERATION-3 | M |
| A3-01 | Un file con i marcatori di conflitto ancora dentro va in stage senza avviso | medio | *Git: Stage All Changes* e la voce uguale nel menu del grafo segnano risolti i file in conflitto, marcatori compresi, senza domanda: `ui/app/working_changes.rs:69`, `core/ops/index.rs:233`; caccia: STAGELINES-6 | S |
| A3-03 | Il testo in conflitto è letto o ricomposto male: marcatori, antenato, ultima riga | medio | Un titolo sottolineato con `=======` nel lato A sposta in B il resto di A: `core/conflict_text.rs:47`; caccia: CONFLICT-3. Medio anche: una riga `=======` nell'Output tiene spento *Save* | M |
| A3-04 | Che un file in conflitto sia risolto è dedotto dal testo o dai clic, non dall'indice di git | medio | Lo strumento esterno chiuso senza fare nulla su un binario, o su un file cancellato da un lato, lo segna risolto: `ui/app/conflicts.rs:1221`; caccia: CONFLICT-5. Medio anche il conflitto LFS: caso 10 | S |
| A3-05 | Scelto un lato intero del conflitto, nel file o nell'indice finisce un contenuto diverso | medio | Se A è testo e B è binario o UTF-16, scegliere B salva e mette in stage un file con i byte rovinati: `core/git/inproc.rs:1041`, `core/ops/conflict.rs:811`; caccia: CONFLICT-2. Per i file LFS: caso 10 | S |
| A3-08 | Con molti conflitti o file in conflitto enormi l'interfaccia si blocca | medio | Il pannello dell'operazione disegna a ogni fotogramma tutte le righe dei file, anche fuori vista: `ui/inspector/operation_panel.rs:753`, 816. Il costo è letto nel codice, non misurato | S |
| A3-09 | Dati calcolati su uno stato vecchio mostrati o usati per quello attuale | medio | Merge e rebase chiesti per un ramo agiscono su quello attivo quando il lavoro parte, e il messaggio può nominare l'altro: `ui/app/actions.rs:955`, 2728, `core/ops/replay.rs:11`; caccia: UIRACE-2 | M |
| A3-10 | Una lettura fallita o non ancora arrivata è presa per "il file non esisteva" | medio | *Restore* è a posto. Drop e rebase interattivo prendono ogni errore sul genitore per «primo commit»: `core/interactive_rebase.rs:279`; caccia: REBASE-9 | S |
| A3-11 | Sosta voluta e conflitto di un rebase confusi: amend sul commit sbagliato o vietato | medio | A un conflitto risolto di un rebase, l'amend dalla palette fonde due commit: `ui/modals/command_palette.rs:1210`; caccia: COMMIT-6. Medio anche: a una sosta edit manca il riquadro per un commit nuovo | S |
| A3-13 | Operazione ferma senza conflitti né modifiche: commit saltato in silenzio o blocco | medio | Dopo un `exec` fallito o a un `break`, *Continue Rebase* resta spento finché non si scrive un titolo, che poi è buttato: `ui/inspector/operation_panel.rs:659`, `core/ops/operation.rs:638` | S |
| A3-15 | Genitore, base del rebase o commit scelto ricavati dalla posizione nella lista | medio | Con il grafo filtrato per file, *Squash N Commits…* accetta commit non vicini e li fonde in quello nascosto in mezzo: `ui/graph/canvas.rs:2341`, `ui/rebase_editor.rs:218`. L'editor però lo mostra prima di *Start* | S |
| A3-16 | Una riscrittura parte dai commit mostrati anche se il ramo è stato cambiato da fuori | medio | *Amend* resta spuntato con il messaggio vecchio quando `HEAD` cambia e riscrive l'ultimo commit di un altro ramo: `ui/app.rs:4864`, `core/ops/index.rs:1366`; caccia: UIRACE-3 | S |
| A3-19 | Lo stato "sto lavorando" non si annulla se il comando fallisce o viene ripetuto | medio | Rotelle e conti si chiudono sempre, ma se un hook o un lock ferma *Commit and Merge* il messaggio scritto si perde: `ui/app/conflicts.rs:519`; caccia: OPERATION-5 | S |
| A3-20 | L'operazione in corso e il suo avanzamento sono riconosciuti da segni incompleti | medio | Una cartella `rebase-merge` incompleta passa per un rebase che non si può continuare, saltare né annullare: `core/git/gitdir.rs:858`; caccia: CANCEL-1, che lo dà grave | S |
| A3-23 | Un rebase o cherry-pick fallito per `index.lock` è rilanciato da capo | medio | Nessun rilancio, ma se un revert di più commit si ferma prima di un passo, *Git: Continue Revert* salta quel commit e dice *completed*: `core/ops/operation.rs:731`; caccia: OPERATION-4 | M |
| A3-29 | Durante un revert in conflitto il diff del commit è mostrato nel verso sbagliato | medio | Il diff non è mostrato, ma nel merge tool il lato B porta il nome del commit annullato e contiene il testo di prima di quel commit: `core/ops/operation.rs:499`, `ui/inspector/conflict_merge/render.rs:118` | S |
| A3-18 | Operazione conclusa o annullata da un altro programma, che qui risulta ancora in corso | basso | Lo stato è riletto da git, ma la domanda *Skip Commit* rimasta aperta salta il passo di adesso, non quello che nomina: `ui/app/dialog_runs.rs:94`, `core/ops/operation.rs:1483`; caccia: UIRACE-6 | S |
| A3-21 | L'elenco dei passi del rebase è letto presumendo una sola forma | basso | La lettura regge ogni forma. Con `core.commentChar=auto`, però, lo squash lascia i commenti di git nel messaggio: `core/interactive_rebase.rs:1231`. In roadmap c'è lo stesso effetto con `commit.cleanup` | S |
| A3-22 | Ambiente e configurazione dell'utente cambiano il rebase lanciato dal programma | basso | Il rebase interattivo è protetto; merge e pull aprono l'editor dell'utente se la configurazione lo chiede, e il lavoro aspetta fino a *Cancel*: `core/ops/replay.rs:13`, `core/ops/remote.rs:246` | S |
| A3-24 | Le riscritture non reggono commit di fusione e storie senza antenati comuni | basso | Con `rebase.rebaseMerges=true` il rebase su un ramo senza antenati comuni è detto riuscito ma non sposta nulla; il rebase semplice appiattisce le fusioni senza dirlo: `core/ops/replay.rs:196` | S |
| A3-25 | "Già aggiornato" e "riuscito" detti quando non è vero | basso | Merge e rebase su un ramo già contenuto, scelti dalla palette, dicono *Merged* o *Rebased* anche se non è cambiato nulla: `ui/app/actions.rs:2741`, `core/ops/replay.rs:11` | S |
| A3-26 | L'anteprima dei conflitti annuncia conflitti diversi da quelli della fusione vera | basso | Il motore è quello del merge vero (`core/ops/preview.rs:44`). L'anteprima del rebase dà però errore se il ramo contiene il suo commit radice (`core/ops/preview.rs:157`), e la lettura non si può annullare | S |
| A3-06 | Un aggiornamento in sottofondo o il disegno mette in stage da solo i file in conflitto | non ce l'ha | Refresh, apertura e disegno leggono soltanto (`ui/app/refresh.rs:650`, `core/ops/conflict.rs:328`); un file in conflitto va in stage solo per un gesto dell'utente (`ui/app/conflicts.rs:596`, 735, 933) |  |
| A3-14 | Riscrivere a mano i passi di un rebase in corso può far cancellare un ramo impilato | non ce l'ha | Le due scritture a rebase avviato (`core/ops/operation.rs:807`, `core/interactive_rebase.rs:669`) non toccano le righe `update-ref`; rami impilati provati in `core-tests/stacked_branches.rs:105`, 123 |  |
| A3-17 | Un'azione sui file resta attiva in un contesto per cui non è pensata | non ce l'ha | Nessuna azione toglie un file da un commit; stage e scarto nel diff chiedono `is_working_tree`, falso per commit e stash: `ui/app/graph_tab.rs:138`, 799, 1118 |  |
| A3-27 | Concludendo una fusione o continuando un rebase entrano modifiche estranee | non ce l'ha | Il merge si chiude con `git commit` senza `-a` né percorsi (`core/ops/operation.rs:649`) e *Mark resolved* aggiunge solo i file in conflitto indicati (`core/ops/conflict.rs:663`) |  |

### Stash, undo, commit, messaggio

| | Causa | Esito | Dove, o perché | |
| :--- | :--- | :--- | :--- | :--- |
| A4-04 | La bozza del messaggio di commit è salvata o cancellata nel momento sbagliato | **grave** | Chiudere CtrlGit o la scheda butta il messaggio che si sta scrivendo, senza domanda: `unsaved_work` non lo conta, `ui/app/repo_tabs.rs:393`; caccia: SETTINGS-1, UIRACE-4 | M |
| A4-15 | L'esito dello stash è giudicato dal codice di uscita e non dallo stash creato davvero | **grave** | Se git salva lo stash ma non ripulisce tutti i file, CtrlGit dice che le modifiche sono anche nei file: per molti è falso. `core/ops/partial.rs:505`; caccia: STASHSAVE-2, CHECKOUT-6 | M |
| A4-01 | Il messaggio di commit scritto va perso quando il commit fallisce | medio | Il messaggio del merge scritto nel pannello sparisce se git rifiuta il commit: `ui/app/conflicts.rs:519`, caccia: OPERATION-5. Medio anche il rifiuto per un sottomodulo a metà operazione: caccia: COMMIT-4 | S |
| A4-02 | La fine di un commit agisce sullo stato del momento, non sul commit che si è concluso | medio | Se il commit finisce mentre è mostrato un altro repository, *Amend* resta acceso e il push chiesto non parte: `ui/app/messages.rs:352`, `ui/app.rs:5003`; caccia: COMMIT-2, COMMIT-3 | M |
| A4-03 | Attivare l'amend o annullare un commit copre il testo scritto o carica il messaggio sbagliato | medio | Con *Amend* acceso, se `HEAD` cambia il messaggio del vecchio commit resta nella casella e finisce su un altro: `ui/app.rs:4904`, `ui/app/graph_tab.rs:1982`; caccia: UIRACE-3 | M |
| A4-05 | Titolo e descrizione cambiano quando vengono uniti e poi ridivisi | medio | Un titolo su più righe è spezzato da una riga vuota con *Amend* o continuando un rebase, cherry-pick o revert fermo, anche senza toccare il testo: `ui/inspector/panel_kit.rs:308` e :317 | S |
| A4-08 | Il nuovo messaggio di uno squash o reword si perde se l'operazione si ferma per un conflitto | medio | Con un *Reword* fermo su un conflitto, il messaggio corretto nel pannello è sostituito da quello scritto prima di partire: `core/interactive_rebase.rs:1091`; caccia: REBASE-8. Lo squash è a posto | S |
| A4-10 | La generazione automatica del messaggio tace gli errori o in amend descrive solo una parte | medio | Con *Amend* acceso, *AI Generate* descrive solo le modifiche nuove, o quelle non in stage che nel commit non entrano: `ui/app.rs:2161`, `core/ai.rs:864` | S |
| A4-12 | Un messaggio di più righe incollato nel titolo viene schiacciato | medio | Un messaggio intero incollato nel titolo del commit diventa una riga sola: `ui/inspector/panel_kit.rs:237`. Resta un caso delicato: caso 4 |  |
| A4-13 | Un limite dell'operazione è detto solo dopo che l'utente ha scritto il messaggio | medio | Il reword di un commit che non è l'ultimo toglie le firme ai commit riscritti, anche con `commit.gpgSign`, e la finestra non lo dice: `ui/app/prompt_modal.rs:4445`, `core/ops/reword.rs:470` | M |
| A4-19 | Un ramo chiamato «stash» rompe le operazioni sugli stash | medio | Con un ramo o un tag `stash`, Apply, Pop e Drop falliscono e lo stash automatico del cambio di ramo non torna: `stash@{n}` è ambiguo per git. `core/ops/stash.rs:204`, `core/ops/branch.rs:807` | S |
| A4-26 | Annulla e Ripeti leggono male il reflog e portano al commit sbagliato | medio | Undo dopo l'*Abort* di un revert dice «Undid the reset» e non fa niente: `core/ops/undo.rs:42`, caccia: UNDO-5. Medio: Redo dopo uno stash mette in stage l'inverso del commit, `core/ops/undo.rs:603` | S |
| A4-06 | Le righe che iniziano con # spariscono dal messaggio, o vi restano i commenti di git | basso | Merge concluso dalla palette con la casella vuota: `# Conflicts:` resta nel commit, `core/ops/operation.rs:658`. Lo squash del rebase interattivo perde le righe con #, come git: già in roadmap | S |
| A4-09 | I commit con messaggio vuoto non si possono modificare | basso | *Amend* di un commit senza messaggio è bloccato finché non si scrive un titolo: `ui/inspector/mod.rs:3301`. Anche *Continue Rebase* resta spento, dove git andrebbe avanti | S |
| A4-14 | L'identità mostrata o usata ignora le inclusioni condizionali della configurazione | basso | In un worktree collegato, con un `includeIf` sulla cartella `.git` esatta, Settings può mostrare un'identità diversa da quella del commit, che è giusta: `core/git/inproc_state.rs:673` | S |
| A4-18 | Gli stash sono indicati per posizione, e la posizione è vecchia o sbagliata | basso | *Clear All Stashes* toglie anche uno stash arrivato a domanda aperta, e non dice quanti sono: `core/ops/stash.rs:1329`; caccia: STASHAPPLY-10. Gli stash scelti uno a uno vanno per hash | S |
| A4-11 | Il messaggio generato contiene un co-autore non richiesto | sospetto | Una riga `Co-authored-by` nella risposta dell'AI passerebbe nel commit: `core/ai.rs:940` non la toglie. Manca sapere se un modello o una CLI la aggiunge davvero con il prompt di CtrlGit | S |
| A4-20 | Le azioni sullo stash restano attive mentre cambia il ramo | sospetto | *Pop* resta attivo durante il cambio di ramo e aspetta lo stesso blocco (`ui/app.rs:4571`). Manca una prova che, con un'altra scrittura in corso, possa passare avanti e agire sul ramo vecchio | S |
| A4-07 | Il testo della verifica della firma finisce nel messaggio o nella cronologia | non ce l'ha | Ogni comando git, tranne `git config`, riceve `-c log.showSignature=false`: `core/git/exec.rs:1279` e :2157. Lo prova `core-tests/log_show_signature.rs` |  |
| A4-16 | Dopo il cambio di ramo le modifiche restano in uno stash che non si riapre, senza dirlo | non ce l'ha | Se le modifiche non tornano, il messaggio nomina lo stash con il suo hash: `core/ops/branch.rs:548`. Test `an_autostash_that_conflicts_with_the_branch_is_left_in_conflict_and_kept` |  |
| A4-17 | «Metti da parte e continua» mette da parte le modifiche ma non continua | non ce l'ha | La domanda porta con sé l'operazione intera (`ui/app/git_autostash.rs:681`); nel rebase interattivo stash e rebase sono un solo comando con `--autostash` (`core/interactive_rebase.rs:1231`) |  |
| A4-21 | La conferma prima di un'azione distruttiva sugli stash c'è in un ingresso ma non negli altri | non ce l'ha | Per gli stash, grafo, pannello, barra laterale e palette passano tutti da `request_destructive`, che chiede secondo le impostazioni: `ui/app.rs:3184` |  |
| A4-22 | Lo stash dei soli file in stage è fatto con una catena di comandi non controllata | non ce l'ha | È un solo `git stash push --staged` (`core/ops/stash.rs:32`), detto riuscito solo se nasce uno stash nuovo. Con git prima della 2.35 è rifiutato e il messaggio dice la versione che serve (:67) |  |
| A4-23 | I percorsi presi dal testo d'errore di git sono usati senza controllo | non ce l'ha | I nomi letti dagli errori servono solo a comporre messaggi o a una lettura con `ls-files`. L'unico file che si cancella è un lock, controllato da `is_lock_of`: `core/ops/operation.rs:1379` |  |
| A4-24 | Il triplo clic ripete l'azione del doppio clic | non ce l'ha | Le azioni usano `double_clicked()` di egui, vero solo al secondo clic: per esempio `ui/graph/canvas.rs:3431`. Le righe degli stash non hanno azioni sul doppio clic |  |
| A4-25 | Annullare più commit di fila può cancellare le modifiche senza avviso | non ce l'ha | Undo rifiuta un secondo annulla di fila (`core/ops/undo.rs:741`) e toglie un commit con `reset --soft`, che non tocca i file. Test `undo_of_a_commit_keeps_the_staging_area` |  |
| A4-27 | L'indice è creduto cambiato perché è confrontato byte per byte | non ce l'ha | CtrlGit non salva e rimette l'indice. Per *Undo Stash Apply…* confronta modo e hash di ogni file, non i byte dell'indice: `file_states`, `core/ops/stash.rs:326` |  |
| A4-28 | Nel reflog si evidenziano più righe invece di quella scelta | non ce l'ha | La riga scelta è riconosciuta dal suo selettore `HEAD@{n}`, unico per ogni voce, e non dal commit: `ui/app/reflog_view.rs:688` |  |

### Rami, tag, checkout, push, pull

| | Causa | Esito | Dove, o perché | |
| :--- | :--- | :--- | :--- | :--- |
| A5-03 | Un confronto col remoto sconosciuto, o fatto col ramo sbagliato, è letto come divergenza | medio | Un upstream senza riferimento locale è letto come assente: caso 9. Inoltre, se la configurazione manda il push altrove, barra e menu nominano comunque l'upstream (`ui/app.rs:3503`, `ui/branch_menu.rs:2092`) |  |
| A5-06 | Il push o l'azione sull'upstream va a un ramo remoto diverso da quello che l'utente crede | medio | *Push To…* e *Publish* spingono il ramo attivo quando il lavoro parte, non quello mostrato: con un checkout in coda parte l'altro (`ui/app/prompt_modal.rs:4948`, `core/ops/remote.rs:952`); parente di caccia: UIRACE-1 | S |
| A5-08 | L'azione parte su un bersaglio preso da uno stato ormai vecchio | medio | *Merge* e *Rebase* da menu o trascinamento agiscono sul ramo attivo all'avvio, non su quello scelto (`ui/app/actions.rs:968`; caccia: UIRACE-2). Lo stesso fa *Push To…* (`ui/app/prompt_modal.rs:4948`) | S |
| A5-12 | Due fetch insieme, o un fetch e un pull, si ostacolano e il pull fallisce | medio | Il blocco è per percorso, non per cartella git comune: il fetch automatico di un worktree può far fallire il pull di un altro con `cannot lock ref` (`ui/app/repo_work.rs:30`). Riprovando riesce | M |
| A5-13 | Un'operazione di rete resta «in corso» per sempre e blocca tutte le altre | medio | Il fetch automatico non ha limite di tempo: caso 7. Inoltre un hook che lascia un programma in sottofondo tiene l'azione in corso, e *Cancel* non la ferma (`core/git/exec.rs:1595`, 1609) |  |
| A5-16 | Un riferimento rotto o una voce insolita di configurazione svuota tutto l'elenco dei rami | medio | Un solo riferimento a un oggetto mancante svuota rami, tag e storia senza messaggio: caso 8. Le voci insolite di configurazione provate non svuotano l'elenco |  |
| A5-21 | L'esito mostrato non è quello vero dell'operazione | medio | Un pull che scarica commit e si ferma sui conflitti è detto «Pull failed» con l'uscita del fetch (`core/git/exec.rs:1761`, `ui/app/conflicts.rs:1673`; caccia: MERGEPULL-6) | S |
| A5-25 | Un ramo ancora senza commit è trattato come un guasto o spegne le azioni di rete | medio | Nel clone di un repository vuoto *Pull* resta spento con «HEAD is not on a branch», falso, anche dopo il primo push di un collega (`ui/app/actions.rs:1119`, `ui/modals/command_palette.rs:1180`) | S |
| A5-28 | Git rifiuta un pull o un primo push e il programma non offre una via d'uscita | medio | Dopo un primo push rifiutato, il *Pull* proposto dal dialogo fallisce sempre: il ramo non ha upstream e il comando non dice da dove scaricare (`ui/app/push_refusal.rs:258-271`) | S |
| A5-04 | Il nome corto di un ramo o di un tag è ambiguo e git sceglie il riferimento sbagliato | basso | Con un ramo o un tag chiamato `stash`, git rifiuta `stash@{N}`: nessuno stash si può applicare o togliere (`core/ops/stash.rs:204`). Rami e tag omonimi sono invece distinti | S |
| A5-07 | Il primo push scritto con HEAD collega l'upstream al ramo sbagliato se intanto si cambia ramo | basso | L'upstream è collegato bene. Ma dopo un push rifiutato il ramo attivo è riletto: se è cambiato da fuori, la spiegazione riguarda un altro ramo (`ui/app/push_refusal.rs:35`) | S |
| A5-09 | Un ramo avanza mentre è aperto, qui o in un altro worktree, e i suoi file restano vecchi | basso | Solo nel pull a passi (repository annidato con comandi propri) e con una refspec che scrive in `refs/heads`: il ramo avanza, file e stage restano vecchi (`core/ops/pull_steps.rs:103-117`) | S |
| A5-10 | Il pull di un ramo scarica tutti i rami, oppure lascia vecchi gli altri senza dirlo | basso | Il pull scarica tutti i rami, come git, e nell'attesa si vede solo «Pull…», senza comando né avanzamento (`ui/app.rs:3703`); la console lo riceve alla fine (`core/git/exec.rs:1549`) | M |
| A5-11 | Lavori accessori dopo fetch o pull allungano l'attesa e sembrano un blocco | basso | Dopo il fetch parte un `git ls-remote --tags` per ogni remoto, in fila e col repository bloccato; dopo il pull uno solo (`core/ops/remote.rs:33`, `core/remote_tags.rs:188`) | M |
| A5-14 | Il fetch automatico insiste dopo un errore di accesso e fa bandire l'utente dal server | basso | Dopo un accesso rifiutato riprova a ogni intervallo (5 minuti) e 3 s dopo ogni cambio di scheda, senza sospendersi (`ui/app/refresh.rs:601-621`, `ui/app/repo_tabs.rs:1197`). Il bando è improbabile | M |
| A5-15 | Il ramo principale o predefinito viene determinato una volta e non più aggiornato | basso | `origin/HEAD` non è mai aggiornato: se il predefinito cambia sul server, *Clean Up Branches* può spuntare da eliminare il ramo nuovo, se già unito (`core/ops/branch.rs:1353`, `ui/app/branch_tools.rs:118`) | M |
| A5-17 | La pulizia dei rami elimina rami ancora in uso | basso | *Clean Up Branches* spunta da solo i rami uniti di lunga durata, come `dev` o `release/`, e quelli appena creati (`core/ops/branch.rs:1312`, `ui/app/branch_tools.rs:118`). Chiede conferma; nessun commit perso | S |
| A5-18 | Un ramo remoto già sparito dal server resta in elenco e non si riesce a togliere | basso | I rami di un remoto tolto a mano dalla configurazione restano in elenco e nessuna azione li toglie (`core/ops/branch.rs:1184`). Con `/` nel nome del remoto l'eliminazione fallisce (caccia: PUSH-11) | S |
| A5-19 | Un tag spostato o cancellato sul remoto resta quello vecchio, senza dirlo | basso | Il tag spostato è segnalato, ma con `tagOpt=--tags` il fetch fallisce e il segno non si aggiorna (`core/ops/remote.rs:39`). Manca un comando per portare il tag locale su quello remoto | S |
| A5-20 | Dopo un'azione su un tag l'interfaccia non dice che cosa è successo davvero | basso | Il push del ramo dice solo «Push completed» e non che i tag creati qui non sono partiti (`core/ops/remote.rs:1123`, `ui/app/messages.rs:1250`). È il comportamento di git: manca l'avviso | M |
| A5-23 | Una decisione è presa cercando parole in un testo tradotto o con nomi dell'utente | basso | Se un hook ferma un rebase su un ramo con `cherry-pick` nel nome e il ramo attivo cambia, il rifiuto della riprova dice «cherry-picked» (`ui/app/hooks.rs:165`). La lingua di git è fissata | S |
| A5-26 | Il controllo dei nomi di ramo ignora regole di git e dischi che non distinguono le maiuscole | basso | Accetta rami chiamati `FETCH_HEAD` o `ORIG_HEAD`; merge e rebase usano poi il commit del file omonimo di git (`core/ops/branch.rs:36`, 1230). Da provare la rinomina di sole maiuscole | S |
| A5-27 | Riferimenti letti a mano da file o testo grezzo danno nomi sbagliati | basso | In un repository *reftable* il ramo di un sottomodulo appare come `.invalid` e aggiornare una pull request già estratta può essere rifiutato (`core/git/gitdir.rs:638`, `core/forge.rs:2582`) | S |
| A5-01 | Il push forzato protetto usa il commit remoto letto all'invio, non quello visto nella conferma | non ce l'ha | Il push passa sempre un commit atteso esplicito, mostrato o già passato dal ramo (`core/ops/remote.rs:1316`, 2234). Test `force_with_lease_refuses_after_a_background_fetch` |  |
| A5-02 | Il push forzato è proposto quando serve scaricare, o non è più proposto quando serve ancora | non ce l'ha | *Force Push* solo se i commit del solo remoto sono dell'utente (`core/git/inproc_push.rs:601`); un push rifiutato prima scarica (`ui/app/push_refusal.rs:42`). Test `e2e_a_rejected_push_offers_pull_before_force` |  |
| A5-22 | File nascosti a git impediscono il cambio di ramo e il programma riprova senza fine | non ce l'ha | Un solo nuovo tentativo; i file *Skip Worktree* e *Assume Unchanged* sono rifiutati prima dello stash, e se lo stash non salva nulla torna il rifiuto di git (`core/ops/branch.rs:506-531`) |  |

### Remoti, clone, credenziali, firma, servizi

| | Causa | Esito | Dove, o perché | |
| :--- | :--- | :--- | :--- | :--- |
| A6-01 | Il nome del remoto è preso per un gruppo, o è tagliato alla prima barra | medio | Con i remoti `team` e `team/fork`, *Delete Remote Branch* cancella sul remoto sbagliato: `core/ops/branch.rs:1191`, caccia: PUSH-11 | S |
| A6-05 | Git avviato dall'app non trova gpg, agente SSH o programmi che nel terminale funzionano | medio | Aperto dal menu, CtrlGit non vede gpg e programmi degli hook messi nel PATH solo dalla shell: `apps/ctrlgit/src/main.rs:66`, `core/launch_env.rs:117`. Già in roadmap solo per gli hook su macOS | M |
| A6-07 | Un repository valido ma insolito (SHA-256, reftable) non si apre o è letto male | medio | In un repository reftable il grafo è vuoto e gli stash non si vedono, senza errore: la lettura interna non trova i riferimenti e git non è chiamato (`core/git/inproc.rs:134`, `core/git/inproc_state.rs:67`) | S |
| A6-08 | La firma vuole una passphrase o un messaggio, ma nessuno può rispondere | medio | Con `tag.gpgSign` attivo un tag senza messaggio fa aprire a git un editor: se è da terminale non si vede e il lavoro resta fermo fino a *Cancel*; altrimenti può dare errore (`core/ops/tag.rs:16`) | S |
| A6-10 | Risposte del servizio incomplete o fallite presentate come un esito certo | medio | Su GitHub, oltre 100 verifiche, il segno può essere verde con una fallita non letta: `core/ci_status.rs:492`. Inoltre *Pull Requests* dice che non ce ne sono se la lettura fallisce, e ne legge solo 50 in tutto | S |
| A6-11 | Un indirizzo, percorso o riferimento arriva a git senza controllo né pulizia | medio | Esiste un caso delicato che riguarda la finestra della password; i dettagli non sono pubblicati. Trattini iniziali e spazi ai bordi, invece, sono gestiti | S |
| A6-13 | Password o token contenuti nell'indirizzo mostrati a schermo e nei registri | medio | Il clone scrive l'indirizzo con il token nella barra di stato e in *Messages*: caso 11. Lo mostrano anche l'errore di un sottomodulo non clonato e i suggerimenti sui remoti |  |
| A6-16 | La cartella di destinazione di clone e nuovo repository è controllata male | medio | Con un percorso relativo in *Clone into* il clone finisce in un'altra cartella (`Work/Work/proj`) e poi non si apre: `ui/modals/clone_repo.rs:273`, `core/ops/clone.rs:194` | S |
| A6-17 | I dati di firma rompono la lettura dei commit o finiscono sul commit sbagliato | medio | Un commit non firmato può comparire come *Verified*, e un tag firmato con una chiave non fidata è detto valido: caso 12 |  |
| A6-19 | L'indirizzo del remoto è riconosciuto solo in forme comuni, o perde host e porta | medio | Un alias SSH come `github-work` è preso per il sito: collegamenti e CI vanno a un host inesistente (`core/forge.rs:645`). Azure DevOps via SSH: anche le pull request vanno all'host SSH | M |
| A6-20 | Le richieste web dell'app falliscono in reti aziendali dove git funziona | medio | Pull request, CI, account e controllo aggiornamenti non usano il proxy impostato in git (`http.proxy`): in quelle reti non funzionano, mentre fetch e push sì | M |
| A6-21 | La richiesta di unione è letta o creata sul repository o sul ramo sbagliato | medio | Per un ramo nato da un ramo condiviso come `staging`, *Publish and Create* spinge i commit su quello: `ui/app/create_pull_request.rs:61`. In un fork, senza `gh`, l'elenco è del fork: `core/forge.rs:739` | S |
| A6-23 | Un sottomodulo non accessibile fa dichiarare fallito un clone riuscito | medio | Dice *Clone failed* e non apre il repository, che è completo su disco; riprovare nella stessa cartella è rifiutato perché è piena: `core/ops/clone.rs:306`, `ui/app/messages.rs:1442` | M |
| A6-26 | Il segreto salvato è tenuto, sostituito o cancellato senza guardare il vero esito | medio | La finestra della password dice che CtrlGit non la salva, ma di norma va nel portachiavi: `ui/askpass_dialog.rs:239`. Inoltre pull request e CI riusano un token scaduto di GCM: `core/forge.rs:864` | S |
| A6-27 | Un guasto nel canale delle credenziali o nell'agente dà attesa senza fine o chiude l'app | medio | `gh`, `glab` e `az` girano senza limite di tempo e *Cancel* non li ferma: elenco delle pull request (`core/forge.rs:2189`) e checkout (`core/forge.rs:2381`) | M |
| A6-02 | Un'operazione non chiesta fa domande, o resta ferma su una domanda che nessuno vede | basso | Alcuni avvisi e domande inutili, uno già in roadmap. Sospetto più serio, da provare su Windows con SSH *System*: il fetch automatico può restare fermo su una domanda nascosta (`core/ssh/mod.rs:133`) |  |
| A6-09 | Il motivo di un accesso rifiutato è nascosto, o l'errore non porta a dare le credenziali | basso | Con un indirizzo HTTPS sbagliato CtrlGit chiede nome e password e non dice che il repository può non esistere: `ui/askpass_dialog.rs:374` | S |
| A6-15 | La credenziale salvata non si ritrova o ne sovrascrive un'altra | basso | Due organizzazioni dello stesso host con token diversi ricevono sempre l'ultimo salvato, se manca `credential.useHttpPath`: `core/credential_cache.rs:381`. Con gli account di Settings vale il primo dell'host | M |
| A6-22 | Configurazione insolita o altra versione di git: remoti spariti o esiti falsati | basso | Un remoto con spazi nel percorso perde l'indirizzo; se li ha solo quello di push, *Save Changes* lo toglie dalla configurazione senza dirlo: `core/git/parse.rs:370`, `ui/app.rs:2779` | S |
| A6-24* | Annullare un clone toglie la voce ma non ferma git | basso | Git è fermato, ma *Cancel clone* premuto durante la lettura finale dei tag del remoto è ignorato e la cartella resta: `core/ops/clone.rs:325` | S |
| A6-25 | Domande di ssh, LFS o chiavi hardware con un testo diverso non sono riconosciute | basso | Con OpenSSH recente (visto con 10.6) l'impronta di un host nuovo non è più in evidenza, resta solo nei dettagli: `core/askpass.rs:154` | S |
| A6-28 | Token e richieste di unione tenuti in memoria restano quelli di prima | basso | Cambiato l'indirizzo del remoto resta l'elenco vecchio. Sospetto, da provare in un fork con `origin` e `upstream`: quale repository elenca `gh` (`core/forge.rs:2167`) | M |
| A6-29 | Riaprire la richiesta di un fork fallisce, o il ramo locale perde il suo remoto | basso | Se l'autore ha riscritto la pull request, *Check Out Pull Request* senza CLI è rifiutato finché non si cancella o rinomina `pr-<n>`, anche senza commit propri: `core/forge.rs:2594` | M |
| A6-18 | La verifica delle firme esegue un programma scelto dal repository | sospetto | Il programma non parte senza *Trust and Open*. Resta un sospetto vicino, delicato, sulle chiavi fidate: va provato con una firma vera | S |
| A6-03 | L'avviso di errore resta anche se il nuovo tentativo con la passphrase è riuscito | non ce l'ha | La passphrase è chiesta mentre il comando gira, quindi non c'è un primo errore da togliere: `core/askpass.rs:921`, test `ssh_asks_the_passphrase_of_a_key_in_ctrlgit` |  |
| A6-04 | Negli indirizzi web il nome del ramo non è codificato, o lo è due volte | non ce l'ha | Rami di testa e di base passano una sola volta dalla codifica, che trasforma anche # e %: `core/forge.rs:965` e 1583. Mancano test con questi caratteri |  |
| A6-06 | Nella finestra della passphrase Invio non conferma ed Esc non chiude | non ce l'ha | La finestra prende Invio ed Esc prima del resto dell'app: `ui/askpass_dialog.rs:99` e 106, test `e2e_git_and_ssh_questions_are_answered_in_a_dialog` |  |
| A6-12 | Windows: l'aiutante che risponde a git si rompe o esegue comandi con caratteri speciali | non ce l'ha | Alla domanda risponde direttamente l'eseguibile di CtrlGit, senza script né `cmd.exe`, e il testo arriva come un solo argomento: `core/askpass.rs:921` |  |
| A6-14 | Credenziali e conferme date per un server sono usate per un altro | non ce l'ha | Ogni credenziale vale solo per il protocollo e l'host richiesti: `core/credential_cache.rs:73`, test `a_token_goes_only_to_its_own_server_and_protocol`. Ogni host SSH nuovo ha la sua domanda |  |

### Grafo, storia, ricerca

| | Causa | Esito | Dove, o perché | |
| :--- | :--- | :--- | :--- | :--- |
| A7-02 | Il grafo mostrato è calcolato per un filtro, un ambito o uno stato del repository diverso | medio | Tolto un filtro del grafo e cambiata scheda prima che la lettura finisca, al ritorno l'elenco è ancora filtrato e resta così: `ui/app/repo_tabs.rs:1028`, `core/repo.rs:170` | S |
| A7-05 | Una lettura della storia interrotta a metà è consegnata come pagina completa | medio | Una lettura superata è scartata intera (`ui/app/refresh.rs:488`), ma una lettura fallita vale come storia finita o elenco vuoto, senza errore nella finestra: caso 8; caccia: STATUSREAD-2 |  |
| A7-07* | La pagina successiva della storia riparte dal punto sbagliato e perde commit | medio | La pagina riparte dal punto giusto (`core/repo.rs:1169`), ma se `git log` fallisce la storia risulta finita, o il grafo si svuota, senza dirlo: caso 8 |  |
| A7-08 | Dopo un ricarico la selezione passa a un altro commit o si perde, e la vista salta | medio | Con l'imbuto della ricerca acceso ogni lettura completa seleziona il primo trovato e chiude il diff aperto, anche dopo uno stage: `ui/app/messages.rs:1068` e 1123; già in roadmap | S |
| A7-09 | Tempo e memoria crescono con tutta la storia caricata, a ogni aggiornamento e ricerca | medio | Ogni commit o fetch con novità rilegge tutte le righe caricate: 3,1 s a 300 000, in sottofondo; rifare le linee ferma la finestra 1,1 s: `ui/app/refresh.rs:355`, `ui/graph/canvas.rs:2019`; già in roadmap | L |
| A7-11 | La storia di un file si ferma prima dell'inizio senza dirlo, o tarda a mostrare qualcosa | medio | *File History* non ha limite, ma il Reflog si ferma a 1 000 voci senza dirlo, e *Lost Commits* non elenca i commit che stanno solo oltre: `ui/app/reflog_view.rs:188`, `core/ops/lost.rs:23` | S |
| A7-12 | Nella storia di un file rinominato si usa il nome sbagliato per il commit guardato | medio | *File History* di un file con `git mv` in stage e non committato dice «No commit has this file yet»: cerca in `HEAD` il nome nuovo; `ui/app/graph_tab.rs:842`, `core/ops/history.rs:331` | S |
| A7-15 | Le impostazioni di git dell'utente cambiano l'uscita che il programma legge | medio | Con `diff.external` o `color.ui=always` il controllo delle possibili password prima dell'invio all'AI non trova niente: caso 11. La firma nei log è invece esclusa (`core/git/exec.rs:1279`) |  |
| A7-16 | Un commit con campi insoliti rompe la lettura dell'uscita di git | medio | Un ref rovinato o un oggetto mancante svuota il grafo senza dirlo: caso 8. In più, un messaggio di commit con un carattere di controllo insolito blocca rebase interattivo e *Drop* |  |
| A7-18 | L'azione colpisce una riga diversa da quella scelta dall'utente | medio | Con l'imbuto acceso ogni lettura completa sposta la selezione sul primo trovato, e Canc propone il *Drop* di quello (chiede conferma): `ui/app/messages.rs:1123`, `ui/app/graph_tab.rs:1499`; già in roadmap | S |
| A7-20 | Il confronto fra più commit scelti è vuoto, al contrario o dice il falso | medio | Con tre o più commit non in catena il pannello somma anche commit non scelti, o ne omette, senza avviso: `ui/app.rs:5909`, `ui/inspector/mod.rs:731`. Inoltre Compare resta vecchio se il ramo si muove: caso 15 | M |
| A7-21 | Un commit di merge sembra vuoto o un commit normale | medio | Un merge con tre o più genitori è letto come uno stash: tutto l'albero del terzo genitore appare sotto *Untracked Files*; `core/git/inproc.rs:815`, `core/repo.rs:2306` | S |
| A7-25 | La lettura interna resta su pacchetti o riferimenti vecchi dopo una manutenzione di git | medio | Se la lettura interna fallisce risponde git (`core/repo.rs:1450`); se fallisce anche git, il grafo è vuoto e dice *No commits to show* al posto dell'errore: caso 8 |  |
| A7-29 | Hash e riferimenti letti senza guardare il formato del repository o l'ambiguità | medio | Un sottomodulo in formato reftable può mostrare `.invalid` come ramo, perché il nome è letto dal file `HEAD`: `core/git/gitdir.rs:638`. In SHA-256 i file del primo commit non hanno diff | S |
| A7-01* | La storia è ordinata solo per data e un genitore appare sopra un suo figlio | basso | I figli stanno sempre sopra i genitori (`core/repo.rs:1632`), ma un commit datato prima del 1970 finisce in fondo al grafo, non in cima come in `git log`: `core/git/inproc_state.rs:190`; già in roadmap | S |
| A7-06 | Un risultato arrivato tardi copre dati più nuovi o finisce sotto un'altra selezione | basso | Se la lettura di un commit fallisce, il pannello tiene i dettagli del commit di prima; l'errore è solo nella barra di stato: `ui/app/messages.rs:643`. Il filtro che ritorna cambiando scheda è in A7-02 | S |
| A7-10 | La barra di scorrimento della storia conta solo le righe già caricate | basso | Il totale della barra è fatto dalle righe caricate, che crescono di 500 alla volta: non si arriva in un colpo a un punto lontano; `ui/graph/canvas.rs:2839` e 3111; già in roadmap | L |
| A7-13 | Il filtro per percorso è riferito alla cartella sbagliata | basso | I menu passano percorsi giusti; un percorso assoluto scritto dopo `path:` perde la barra iniziale e dà un grafo vuoto: `ui/app/graph_search.rs:383`, `core/repo.rs:870` | S |
| A7-17 | Filtro e ricerca ricordano posizioni che non valgono più per la lista mostrata | basso | In Compare la voce evidenziata è un numero di riga: se i ref cambiano con l'elenco aperto, Invio sceglie un'altra revisione; `ui/app/ref_picker.rs:261` | S |
| A7-19 | Un commit che non è tra le righe caricate o filtrate non si può mostrare bene | basso | Il salto a un commit nascosto da un filtro o non caricato può non muovere la vista, senza dirlo: `ui/app.rs:5765`, `ui/graph/canvas.rs:2904`; già in roadmap, che non nomina filtro per percorso e imbuto | M |
| A7-22 | La ricerca nel testo aperto non tiene il punto o non ci arriva | basso | Nel diff, dopo uno stage di righe o passando a un altro file, il punto resta il numero d'ordine del testo di prima e Invio salta altrove: `ui/inspector/code_view.rs:1371` | S |
| A7-24 | Date fuori scala o nel futuro fanno cadere il programma o danno età assurde | basso | Nessuna chiusura, ma il blame di un commit datato nel futuro scrive un'età negativa, per esempio `-7200s ago`: `ui/inspector/blame_view.rs:1357` | S |
| A7-04 | Le linee del grafo tremano o fanno scalini di un pixel | sospetto | Scorrendo non tremano: la x non dipende dalla riga (`ui/graph/canvas.rs:4037`). Da vedere a occhio, con scala dello schermo non intera, se la curva si stacca di mezzo pixel dal tratto diritto | S |
| A7-03 | Un pezzo di linea resta staccato accanto a un merge nel grafo | non ce l'ha | Una corsia che entra nel nodo viene chiusa (`ui/graph/lanes.rs:119`) e ogni altro genitore ha sempre il suo raccordo dal nodo (`ui/graph/lanes.rs:164`); letto nel codice, nessun test con questo caso preciso |  |
| A7-27 | Il contesto della storia di un repository resta attivo passando a un altro | non ce l'ha | Filtro, ricerca e selezione sono tenuti per repository (`ui/app/repo_view.rs:141`) e la storia del file si chiude (`ui/app/repo_tabs.rs:1134`); test `ui/app/e2e_tests/repos.rs:945` e 1049 |  |
| A7-28 | Si dice inviato o unito un commit che non lo è, o il contrario | non ce l'ha | Nessun segno «inviato» sui commit; gli avvisi lo chiedono a git senza tetto (`core/ops/reword.rs:30`), «già unito» usa `--merged=HEAD` (`core/ops/branch.rs:1330`) |  |

### Hook, LFS, sottomoduli, worktree

| | Causa | Esito | Dove, o perché | |
| :--- | :--- | :--- | :--- | :--- |
| A8-10 | Cambio di ramo con sottomoduli fallito a metà, o configurazione del sottomodulo rovinata | **grave** | Con le impostazioni di git di partenza no; con `submodule.recurse=true` il checkout cancella il lavoro non committato nel sottomodulo. Non visto da noi, provato dalla caccia: CHECKOUT-2 |  |
| A8-12 | Un worktree con sottomoduli, o guasto, non si riesce a rimuovere | **grave** | Si rimuove, ma con *--force* git cancella i commit mai pubblicati dei suoi sottomoduli e la domanda non lo dice (caccia: WORKTREE-1; `ui/app/submodules.rs:2175`, `core/ops/worktree.rs:251`) | M |
| A8-04 | Un'azione su altro riporta indietro sottomoduli che l'utente non ha scelto | medio | *Update* e *Update all* staccano il sottomodulo dai commit su nessun ramo, senza dirlo (caccia: SUBMODULE-1); con l'aggiornamento dopo il checkout acceso basta creare un ramo (`ui/app.rs:5491`) | M |
| A8-05 | Nome o percorso in `.gitmodules` usato per cancellare cartelle fuori dal repository | medio | La cancellazione dei cloni è protetta; resta un caso delicato: caso 5 |  |
| A8-11 | Dati di worktree e sottomoduli non riletti quando cambiano da fuori | medio | La lista dei worktree resta vecchia se un altro worktree cambia ramo, è bloccato o è tolto da terminale: caso 15 |  |
| A8-13* | Rimuovere un worktree elimina anche il suo ramo senza una scelta esplicita | medio | Il ramo va via solo se chiesto. Ma senza *--force* spariscono, non detti, i file ignorati e i commit su nessun ramo (caccia: WORKTREE-3, WORKTREE-2; `ui/app/submodules.rs:2145`) | M |
| A8-15* | Su Windows git è lanciato dentro la cartella che deve spostare o eliminare | medio | git parte da un'altra cartella, ma una rimozione fermata a metà è detta «Could not remove» (caccia: WORKTREE-5). Da provare su Windows se la causa il terminale integrato aperto lì (`ui/terminal.rs:280`) | S |
| A8-16 | La cartella aperta sparisce: repository dato per perso o programma che si chiude | medio | Nessuna chiusura trovata, ma sparito il `.git` di un repository dentro un altro si agisce su quello sopra: caso 2 |  |
| A8-21 | La storia non si carica dopo un pull lungo e il messaggio non dice perché | medio | Se `git log` fallisce, il grafo dice «No commits to show» senza la causa: caso 8 |  |
| A8-22 | Hook e filtri LFS partono con un ambiente diverso dal terminale e non trovano i programmi | medio | Se un filtro obbligatorio non si trova e `git status` fallisce, il pannello dice «Working tree clean»: caso 8. Su macOS, dal Dock, non si trovano i programmi di nvm, mise e asdf (già in roadmap) |  |
| A8-24 | Un hook o la firma in attesa di risposta bloccano l'operazione senza via d'uscita | medio | Un hook che lascia un programma in sottofondo blocca il repository e *Cancel* non serve più (`core/git/exec.rs:1609`). *Cancel* durante un hook può lasciare modifiche fuori dalla cartella: in prova alla caccia | M |
| A8-26 | Un push senza hook pubblica puntatori LFS senza il loro contenuto | medio | *Push without hooks* con `push.recurseSubmodules=on-demand` spinge i sottomoduli senza oggetti LFS (`ui/app/submodule_push.rs:309`); idem il padre con regole LFS solo in una cartella (`core/hooks.rs:726`) | M |
| A8-27 | Conflitto tra file LFS risolto riga per riga come testo | medio | Il merge tool offre le righe del puntatore LFS e può registrarne uno rotto: caso 10 |  |
| A8-28 | File registrati prima della regola LFS che risultano modificati per sempre | medio | Lo scarto non ha effetto e CtrlGit ne incolpa un altro programma, senza dire che la regola LFS è arrivata dopo e che bastano stage e commit (`ui/app/action_check.rs:115`) | S |
| A8-02 | Azioni e viste pensate per i file sbagliano sulle righe dei sottomoduli | basso | Le voci *Restore* di un commit sono offerte anche sui sottomoduli estratti, poi rifiutate, e in un caso con una ragione falsa (`ui/inspector/file_tree.rs:805`, `core/ops/working_tree_guard.rs:1228`) | S |
| A8-03 | Dopo scarto, checkout, pull o reset il sottomodulo non è dove l'utente crede | basso | *Discard Submodule Changes* con soli file non tracciati e casella spenta non fa niente ma dice «is back at its recorded commit» (`ui/app/submodules.rs:1524`) | S |
| A8-06 | Rimuovere un sottomodulo in un worktree collegato rovina quello del worktree principale | basso | Clone e commit restano, ma eliminarlo dove è estratto toglie da `.git/config` le impostazioni che servono al principale; la guida promette il contrario (`core/ops/submodule.rs:3208`) | S |
| A8-07 | Un `.gitmodules` illeggibile o in conflitto blocca operazioni che non lo riguardano | basso | In un repository fidato *Fetch* fallisce finché `.gitmodules` ha i segni di conflitto; il fetch automatico e lo scarto invece funzionano (`core/ops/submodule_fetch.rs:135`) | S |
| A8-08 | Permettere i sottomoduli locali vieta quelli da https e ssh | basso | https e ssh non sono vietati: il permesso aggiunge solo i percorsi locali (`core/ops/submodule.rs:324`). Resta un caso vicino e delicato sui sottomoduli locali, senza perdita di dati | S |
| A8-09 | Push riuscito con un puntatore a un commit di sottomodulo mai pubblicato | basso | Il push di un ramo chiede prima, *Push Tag* no: il tag può puntare a commit di sottomodulo che nessun remoto ha (`ui/app/hooks.rs:1013`, `core/ops/tag.rs:253`); già in roadmap | M |
| A8-14 | Eliminazioni in corso interrotte dalla chiusura, o fallite senza dirlo | basso | L'uscita aspetta i lavori in coda. Ma di due rimozioni di worktree accodate, l'esito della seconda copre nella barra il rifiuto della prima, che resta solo in *Messages* (`ui/app.rs:2310`) | S |
| A8-17 | Percorsi composti a mano supponendo che `.git` sia una cartella del repository principale | basso | In un sottomodulo con un worktree collegato, il principale è mostrato come `.git/modules/<nome>`, e da lì viene la cartella proposta da *Add Worktree* (`core/git/parse.rs:458`, `ui/app.rs:5423`) | S |
| A8-20 | Nomi lunghi di ramo o cartella rendono illeggibile la riga o il dialogo del worktree | basso | Nella barra laterale ramo e cartella sono un solo testo tagliato in fondo, e il suggerimento mostra il percorso ma non il ramo (`ui/sidebar/mod.rs:5189` e 4917). Il dialogo va a capo | S |
| A8-23 | Non si vede quale hook è girato, che cosa ha detto o che è fallito | basso | Un hook `post-merge`, `post-rewrite` o `post-commit` che fallisce non è detto: la barra scrive «completed» e il testo resta nella Git Console (`ui/app/messages.rs:1250`) | M |
| A8-29 | Un comando che sembra locale scarica file LFS senza credenziali | basso | Checkout, reset e stash hanno le credenziali. *Open in Diff Tool* no: un file LFS non ancora scaricato fallisce, e il messaggio non nomina *Fetch All LFS Objects* (`core/difftool.rs:507`) | S |
| A8-31 | Ricarichi doppi e conteggio delle righe rilanciano i filtri LFS su file enormi | basso | Un file LFS grande con la sola data cambiata ripassa dal filtro a ogni refresh, ogni 5 secondi, perché l'indice non è mai riscritto (`core/git/inproc.rs:2485`); già in roadmap, senza il caso LFS | M |
| A8-01 | Un sottomodulo non è riconosciuto, o un file è preso per sottomodulo: azione sbagliata | sospetto | Da provare nella finestra: un sottomodulo aggiunto e tolto dallo stage sarebbe detto repository annidato, «not a submodule», senza guardare `.gitmodules` (`core/repo.rs:505`, `ui/app/nested_repos.rs:551`) | S |
| A8-18 | Ramo spostato o eliminato mentre è attivo in un altro worktree | non ce l'ha | Decide git al momento: `git fetch .` e `git branch -d` o `-D` rifiutano un ramo attivo altrove (`core/ops/branch.rs:400`). Test `the_clean_up_lists_merged_and_gone_branches_and_keeps_the_rest` |  |
| A8-19 | L'azione su un file di un worktree colpisce un altro file se la lista cambia | non ce l'ha | Il menu è legato al percorso della riga, non al posto (`ui/popup.rs:52`). Test `e2e_a_changed_file_menu_acts_on_its_file_when_the_list_changes_under_it` |  |
| A8-25 | Un controllo in secondo piano fa partire gli hook dell'utente | non ce l'ha | Nessun push di prova: il ritorno alla finestra rilegge solo dati locali (`ui/app/messages.rs:126`) e i tag del remoto vengono da `git ls-remote` (`core/remote_tags.rs:188`) |  |
| A8-30 | Il controllo se il repository usa LFS è sbagliato, lento o modifica il repository | non ce l'ha | Legge gli attributi da sé, solo `filter=lfs`, su un thread e senza scrivere (`core/ops/lfs.rs:124`). Limite già in roadmap: non vede LFS dato da una macro |  |

### Processi git, Windows, file e percorsi

| | Causa | Esito | Dove, o perché | |
| :--- | :--- | :--- | :--- | :--- |
| A9-10 | Nomi di rami, remoti o file presi da git per opzioni o per qualcos'altro | **grave** | *Undo* verso un ramo cancellato butta le modifiche della cartella omonima: `core/ops/undo.rs:72`, caccia: UNDO-1. Medio: un file `HEAD` alla radice blocca *Discard all*, *Hard Reset* e *Undo* | S |
| A9-03 | L'uscita di git non è letta fino in fondo e l'operazione resta ferma | medio | Un hook che lascia un programma in sottofondo tiene occupato il repository anche a git finito, e *Cancel* non ha effetto: `core/git/exec.rs:1609` aspetta la chiusura delle pipe | M |
| A9-09 | Guardare un repository esegue programmi della configurazione (diff esterno, textconv) | medio | Con un `textconv` dell'utente, *Stage Hunk* mette nell'indice il testo convertito al posto di quello vero: `core/ops/diff.rs:227`, caccia: STAGELINES-2. Il diff esterno nel messaggio con l'AI: caso 11 | M |
| A9-11 | Una scrittura finisce fuori dal posto scelto | medio | Resta un caso delicato: caso 5. L'editor e il merge tool interno rifiutano (`ui/inspector/code_editor.rs:431`) |  |
| A9-13 | Repository di WSL aperto da Windows: stato che non si carica o file modificati per finta | medio | Gli eseguibili risultano modificati senza esserlo e ogni aggiornamento rilegge tutti i file, senza un avviso che riconosca WSL: `core/repo.rs:2131`. Dedotto dal codice, da provare su Windows | M |
| A9-15 | L'ambiente passato a git e ai programmi avviati non è quello giusto | medio | L'editor usato come diff tool riceve `GIT_DIR` e `GIT_WORK_TREE` e li tiene finché è aperto: il git dei suoi terminali può agire sul repository sbagliato. `core/difftool.rs:507` | M |
| A9-17 | La manutenzione automatica di git blocca fetch e commit per minuti su Windows | medio | Su Windows fetch, pull, commit e merge aspettano la manutenzione senza dirlo: `core/ops/remote.rs:9`, `core/ops/index.rs:1387`. Medio: *Cancel* in quel momento dice annullato un commit già fatto | M |
| A9-21 | Dopo una chiusura anomala manca un rapporto utile, o ne compare uno falso | medio | Nessun rapporto falso, ma spegnimento di Windows e SIGTERM chiudono senza domanda: caso 3. Il rapporto di crash su Windows non ha simboli, versione né data (`core/crash_log.rs:18`) |  |
| A9-22 | Console e terminale trattati male all'avvio del programma o dei suoi processi | medio | Avviata da un terminale, l'app muore quando lo si chiude, senza chiedere del lavoro non salvato: caso 3. Su Windows `--help` e `--version` non mostrano nulla (`apps/ctrlgit/src/main.rs:83`) |  |
| A9-23 | I repository in formato SHA-256 non si aprono o sono letti male | medio | Si aprono, ma il diff del primo commit fallisce: è confrontato con l'albero vuoto SHA-1, che lì non esiste. `core/ops/diff.rs:315`; lo stesso nel diff tool, `core/difftool.rs:471` | S |
| A9-24 | Un repository valido è rifiutato o letto male: cartelle dedotte dal nome o dal testo | medio | La cartella con un bare in `.bare` e i worktree accanto si apre come copia di lavoro e dice *Working tree clean*: `core/git/discover.rs:100`, `core/repo.rs:768`. Stato illeggibile detto pulito: caso 8 | M |
| A9-01 | Un git di sola lettura ucciso a metà lascia `index.lock` e blocca le azioni seguenti | basso | Su Windows *Cancel* durante un `git diff` dei controlli prima di un'azione lascia `index.lock`: `diff` manca dall'elenco dei comandi da ripulire (`core/git/left_locks.rs:41`). Già in roadmap | S |
| A9-02 | L'azione dell'utente trova l'indice bloccato da una lettura lanciata dal programma stesso | basso | Un `git diff` in sottofondo (domanda di scarto chiusa, *Compare*) può tenere `index.lock` e far fallire l'azione che parte: `ui/app/click_reads.rs:47`, `ui/app/compare_view.rs:817` | S |
| A9-04 | Fermare un comando lascia processi orfani o, su Windows, uccide programmi estranei | basso | Fermare una lettura lunga (*Search Code*, *File History*, commit persi) chiude solo il primo git: i processi che ha avviato vanno avanti fino alla loro fine. `core/git/exec.rs:1406` | S |
| A9-06 | Se git o uno strumento non parte, il programma si chiude o nasconde il vero errore | basso | Uno strumento di diff che non si avvia dà un errore senza nome né motivo, e su Windows con un `.cmd` nessun errore: `core/difftool.rs:407`. Per git il motivo è detto (`core/git/exec.rs:1663`) | S |
| A9-08 | Firme, avvisi e tracce di git presi per dati | basso | Con `GIT_TRACE=1` nell'ambiente le righe `trace:` finiscono nei messaggi d'errore: la variabile non è tolta (`core/launch_env.rs:148`) e l'errore è tutto lo stderr (`core/git/exec.rs:1753`) | S |
| A9-16* | Opzioni che il git installato non conosce, o strade di riserva mai provate | basso | Con git sotto la 2.29 il fetch automatico fallisce sempre (`core/ops/remote.rs:141`); sotto la 2.32 `fixup -C` ferma il rebase (`core/interactive_rebase.rs:1083`). CtrlGit non dice quale versione serve | S |
| A9-19 | L'interfaccia aspetta git o la rete prima di mostrare che ha risposto al clic | basso | *Pull* e *Stash* possono leggere i file con git prima di mostrare che sono partiti; un secondo clic dà *already running*: `ui/app/git_autostash.rs:582`, `ui/app/hooks.rs:507` | S |
| A9-25* | Percorsi scambiati fra git e il sistema senza convertirne il formato | basso | Aggiungendo un sottomodulo da un percorso Windows con `\`, la cartella proposta è il percorso intero; digitando un indirizzo a mano resta la prima lettera. `ui/app/prompt_modal.rs:5388` | S |
| A9-26 | Salvataggi e file temporanei falliscono se il file system non offre ciò che si aspetta | basso | Se la cartella temporanea non esiste, CtrlGit dice che git non è stato trovato anche se c'è: `git --version` parte da quella cartella. `core/ops/tools.rs:49` | S |
| A9-28 | Il percorso o il nome dato dall'utente è usato alla lettera o cambiato di nascosto | basso | Un worktree in `~/x` crea una cartella `~` dentro il repository (`ui/modals/add_worktree.rs:80`). I percorsi incollati fra virgolette non sono riconosciuti (`ui/modals/clone_repo.rs:151`) | S |
| A9-14 | Viene cercato, salvato o avviato l'eseguibile sbagliato | sospetto | La ricerca di git è sana: il percorso scelto resta com'è scritto e il PATH è letto una volta sola (`core/git/exec.rs:916`). Resta un caso delicato: caso 4 |  |
| A9-20 | Il repository resta occupato perché un'operazione finita non è segnata come tale | sospetto | Errori, *Cancel* e panici dell'azione liberano il repository. Non provato: se un panico nella lettura dei conflitti subito dopo, fuori dalla protezione, lo lascia occupato (`ui/app.rs:4578`) | S |
| A9-29 | Il testo dell'utente finisce in una riga di shell e viene interpretato | sospetto | Il messaggio di commit è un argomento di git senza shell (`core/ops/index.rs:1374`); editor e merge tool ricevono argomenti separati. Resta un caso delicato: caso 4 |  |
| A9-05 | Troppi percorsi sulla riga di comando: l'operazione fallisce a metà | non ce l'ha | I percorsi vanno a git in lotti che stanno in una riga di comando (`core/ops/index.rs:31`). Test `discarding_many_files_runs_a_few_git_commands` e `staging_thousands_of_long_paths_fits_the_command_line` |  |
| A9-18 | A ogni pezzo di uscita si riesamina tutto il testo già ricevuto | non ce l'ha | L'uscita di git è letta per intero e guardata solo alla fine (`core/git/exec.rs:1556`); le richieste di password arrivano da un canale a parte (`core/askpass.rs`), non cercandole nel testo |  |

### Aggiornamento, prestazioni, memoria

| | Causa | Esito | Dove, o perché | |
| :--- | :--- | :--- | :--- | :--- |
| B1-02 | Un cambiamento arrivato durante una lettura va perso, o si mostra uno stato a metà | medio | Uno stato che non si legge appare come albero pulito: caso 8. In più la rilettura chiesta mentre un'altra è in corso si perde fino al giro dopo, entro 5 s (`ui/app/refresh.rs:356`) |  |
| B1-05 | Alcune cose cambiate da fuori non sono sorvegliate e restano vecchie a schermo | medio | caso 15: worktree aggiunti, tolti o spostati da terminale non si vedono finché non si muove un ref, e Compare resta al confronto di prima quando i rami avanzano |  |
| B1-08 | Un aggiornamento automatico cambia selezione, scorrimento o dialogo mentre li si usa | medio | Con il filtro del grafo acceso ogni lettura completa sceglie il primo commit trovato e chiude il diff (`ui/app/messages.rs:1067`), già in roadmap. Il merge tool perde scelte non salvate: caccia: CONFLICT-9 | S |
| B1-09 | Un comando parte da dati di prima dell'ultima azione, o non ancora caricati | medio | caso 14: due clic ravvicinati su *Stage Hunk* partono dallo stesso diff; il secondo di solito fallisce, di rado mette in stage le righe due volte. Uno stato non letto è mostrato come pulito: caso 8 |  |
| B1-10 | La chiave che decide se rileggere un contenuto è sbagliata: lavoro rifatto, o mai rifatto | medio | Immagine ed esadecimale aperti non seguono il file sul disco: la chiave non ha data né dimensione (`ui/app/diffs.rs:301` e 384), già in roadmap. Un diff lento riparte da capo (`ui/app/diffs.rs:671`) | S |
| B1-11 | I lavori in sottofondo non hanno tetto, precedenza né annullamento | medio | caso 7: un fetch automatico verso un remoto che non risponde ferma Stage, Commit e ogni scrittura. Inoltre un diff abbandonato non si ferma e quello nuovo aspetta (`ui/app/latest.rs:40`) |  |
| B1-13 | Un processo git, o una chiamata di sistema, per ogni elemento invece di una per tutti | medio | Avanti/indietro di ogni ramo è ricontato a ogni lettura completa, senza tetto, e il grafo aspetta (`core/git/inproc_state.rs:517`, `core/repo.rs:827`): 478 s sul kernel Linux, 43 rami, senza commit-graph | M |
| B1-14 | Un'azione semplice aspetta un controllo accessorio che costa quanto tutto il repository | medio | caso 7: Stage, Commit e scarto aspettano il fetch automatico e la rilettura dei tag dal server. Inoltre *Unstage* di un file è lento su Windows con 100 000 file (`core/ops/index.rs:246`), già in roadmap |  |
| B1-15 | A ogni fotogramma si lavora su tutto il dato, non solo sulla parte visibile | medio | caso 13: una riga di quasi 2 MB è impaginata intera e può chiudere l'app. Inoltre l'Output del merge tool, fino a 50 MB, è copiato a ogni fotogramma (`ui/inspector/conflict_merge/render.rs:1697`) |  |
| B1-22 | Uscita di git troppo grande scambiata per «repository non trovato» | medio | caso 8 (anche caccia: STATUSREAD-2): lo stato che non si legge diventa «nessuna modifica». L'uscita grande invece non ha tetto, e il repository si riconosce dal `.git` su disco (`core/git/discover.rs:186`) |  |
| B1-01 | La sorveglianza dei file non parte e l'app non lo dice | basso | Se la registrazione fallisce l'errore è scartato, senza una riga nel log (`core/watcher.rs:61`, `ui/app/repo_tabs.rs:1201`). I dati restano giusti: un timer rilegge ogni 5 s (`ui/app/messages.rs:123`) | S |
| B1-04 | Ogni evento, ritorno del fuoco o azione rilegge molto più di ciò che è cambiato | basso | Se leggere lo stato dura quasi quanto l'intervallo (5 s), le letture si seguono quasi senza pausa (`ui/app/messages.rs:123`). Il diff aperto è riletto anche se cambia un altro file (`ui/app/refresh.rs:760`) | S |
| B1-06 | Dopo un'azione, riuscita o no, qualche vista non si aggiorna | basso | Un repository cancellato mentre è aperto resta tutto a schermo (`core/repo.rs:680`), già in roadmap. Le schede dietro mostrano ramo e asterisco di quando furono lasciate (`ui/app/repo_tab_bar.rs:149`) | S |
| B1-12 | A riposo l'app consuma processore per animazioni e cicli periodici | basso | Finché dura un lavoro, anche un fetch automatico senza scadenza, l'indicatore ridisegna tutta la finestra a piena frequenza, pure senza fuoco se è visibile (`ui/app.rs:3721`). Finito il lavoro smette | S |
| B1-16 | Il thread della finestra resta fermo su un lavoro lento o su una coda piena | basso | L'editor di un file apre, ricontrolla e salva sul thread della finestra, al più 1 MB per clic (`ui/app/diffs.rs:23`, 83 e 107), già in roadmap. Le code verso la finestra non hanno limite e non si bloccano | S |
| B1-19* | Scorrere la storia la ripercorre da capo o tiene in memoria visite enormi | basso | Con un filtro per cartella la storia la legge git, e ogni nuova lettura riparte dall'inizio con `git log --skip` (`core/repo.rs:1490`). Senza filtro la visita prosegue da dove era. Già in roadmap in parte | M |
| B1-24 | Costi quadratici che bloccano la finestra con liste o testi lunghi | basso | Con molti commit scelti in fondo alla storia, ogni lettura completa cerca ciascuno in tutte le righe, sul thread della finestra (`ui/app/refresh.rs:154`). Un titolo enorme è disposto intero (`ui/fit.rs:33`) | S |
| B1-25 | Liste altissime: in fondo le righe spariscono o lo scorrimento perde precisione | basso | Nessuna riga sparisce, ma oltre circa 600 000 righe caricate il grafo scorre a passi di 2 punti e gli spostamenti piccoli si perdono (`ui/graph/canvas.rs:3107`), già in roadmap | L |
| B1-27 | Descrittori di file e memoria esauriti con molti repository aperti | basso | I sottomoduli letti restano aperti in memoria dopo aver chiuso il repository: si toglie solo il padre (`core/git/inproc.rs:214`). Se mancano i descrittori, lo stato appare pulito: caso 8 | S |
| B1-29 | Chiedere sempre tutti i file non tracciati rende lento ogni aggiornamento | basso | Ogni lettura ripercorre tutte le cartelle ed elenca ogni file non tracciato, senza una soglia (`core/git/inproc.rs:2269`). È una scelta scritta nella guida; `status.showUntrackedFiles=no` è rispettato | L |
| B1-03 | Le letture dell'app svegliano la sua stessa sorveglianza: aggiornamento senza fine | sospetto | Il circolo non c'è: `index` e lock sono ignorati (`core/watcher.rs:146`). Da misurare: file LFS solo toccati possono far ripartire il filtro a ogni lettura (`core/repo.rs:220`); già in roadmap, ma senza LFS | M |
| B1-17 | Avvio lento su Windows per lavoro non necessario prima della finestra | sospetto | Manca il tempo fra lancio e prima finestra su Windows, mai misurato: la grafica si prepara a ogni avvio (`apps/ctrlgit/src/main.rs:228`) e le schede salvate sono controllate in fila (`ui/app/repo_tabs.rs:1361`) | S |
| B1-18 | L'app non parte su macOS ARM per l'allocatore di memoria alternativo | sospetto | mimalloc è l'allocatore anche su macOS (`apps/ctrlgit/src/main.rs:21`). La CI lo esegue su Mac ARM senza finestra; manca una prova della finestra su un Mac vero, per esempio M2 o M4 | S |
| B1-26 | L'app cade se il disco del repository smette di rispondere | sospetto | Indice e pacchetti sono mappati in memoria (`core/git/inproc.rs:2271`): un errore del disco a metà lettura chiuderebbe l'app senza rapporto. Mai riprodotto: manca la prova con un disco che dà errori | M |

### Finestra, grafica, immagini, Markdown

| | Causa | Esito | Dove, o perché | |
| :--- | :--- | :--- | :--- | :--- |
| B2-01 | L'app non si apre se la scheda grafica non si inizializza al primo tentativo | medio | Se la grafica dà errore all'avvio l'app esce senza finestra né crash log, e non prova un'altra scheda o motore: `apps/ctrlgit/src/main.rs:166`. Più probabile su Linux; il testo va solo su stderr | M |
| B2-02 | Se la grafica si guasta a finestra aperta non c'è una strada di riserva | medio | Se il driver perde la scheda, il disegno seguente va in panico e l'app si chiude: persi i testi non salvati. Nessun recupero in `apps/ctrlgit/src/main.rs:166`; `core/crash_log.rs:30` scrive solo il rapporto | L |
| B2-18 | Con scala, zoom o testo grandi i pulsanti dei dialoghi restano fuori schermo | medio | *Reword Commit* con un messaggio lungo spinge i pulsanti fuori dallo schermo: il campo cresce senza limite e il dialogo non scorre. `Esc` chiude ma butta il testo. `ui/app/prompt_modal.rs:4466` | S |
| B2-22 | Un doppio clic su un pulsante avvia due operazioni git insieme | medio | Il doppio clic su *Pop* può togliere due stash, uno dopo l'altro: caso 14. Due operazioni insieme invece non partono: la guardia è in `ui/app.rs:4552` |  |
| B2-24 | Un'immagine enorme o animata nell'anteprima Markdown esaurisce la memoria | medio | L'anteprima Markdown ha i suoi limiti (`ui/markdown/images.rs:326`); la vista delle immagini no, e una troppo lunga chiude l'app: caso 13. Decodifica anche fino a 512 MB per lato del confronto |  |
| B2-04 | Un panico dentro una funzione chiamata da Windows chiude l'app e nasconde la causa vera | basso | Ogni panico riscrive il crash log, quindi il secondo cancella il primo, che è la causa: `core/crash_log.rs:39`. Su Windows la traccia non ha i nomi delle funzioni di CtrlGit: manca il `.pdb` | S |
| B2-06 | Su Windows il thread principale può finire la pila | basso | Un percorso con moltissime cartelle annidate chiude l'app: l'albero dei file si richiama per ogni livello, `ui/inspector/file_tree.rs:882` e 987. Su Windows la pila è di 1 MB: stimati circa 150 livelli | S |
| B2-09 | Righe, colonne e testi disposti su una larghezza sbagliata o vecchia | basso | Il bordo di *Date*, *Commit*, *Author* e *Graph* non segue il puntatore se la colonna è disegnata con una larghezza diversa da quella salvata: `ui/graph/canvas.rs:2554` e 4507 | S |
| B2-11 | Righe vuote in una lista perché la posizione di scorrimento è tenuta in due copie | basso | Saltando a un commit in fondo al grafo la parte bassa resta vuota fino al ridisegno seguente: `ui/graph/canvas.rs:2894`. Inoltre il clic su un commit padre non porta il grafo su di lui: `ui/app/graph_tab.rs:444` | S |
| B2-12 | Il puntatore agisce attraverso menu e suggerimenti, o resta segnato dove non è più | basso | L'elenco delle etichette si apre al solo passaggio, copre le righe sotto e ne prende i clic: `ui/graph/canvas.rs:4152`. Con un menu aperto sul diff, le righe sotto si illuminano: `ui/inspector/diff_view.rs:2547` | S |
| B2-13 | Un clic va perso se il mouse si muove o se la finestra non era attiva | basso | Se la lista cambia fra pressione e rilascio, il clic va alla riga che ha preso quel numero: `ui/graph/canvas.rs:3410`, `ui/inspector/mod.rs:1757`. Oltre 0,8 s o 6 punti il clic è ignorato: `ui/theme.rs:1153` | M |
| B2-14 | I menu lunghi sono tagliati senza far capire che continuano | basso | Nei menu che scorrono le frecce portano su voci fuori vista: `ui/popup.rs:97`. I menu *Repository* e *View* e la lista *Stashes* non scorrono affatto, e nelle finestre basse sono tagliati: `ui/app/top_bar.rs:230` | S |
| B2-16 | La finestra si riapre fuori dallo schermo o con una dimensione sbagliata | basso | Su Windows la finestra riaperta non è adattata all'area utile: il fondo può uscire, o il titolo restare sotto una barra delle applicazioni in alto. `apps/ctrlgit/src/windows_window.rs:135` | S |
| B2-20 | L'app usa sempre la scheda grafica dedicata ignorando la scelta dell'utente | basso | Chiede sempre la scheda ad alte prestazioni, anche se in Windows si è scelta l'integrata: `apps/ctrlgit/src/main.rs:144` non cambia la preferenza. `WGPU_POWER_PREF=low` rimedia, ma non è documentata | S |
| B2-23 | I tag HTML nel Markdown e nei diagrammi si vedono come testo grezzo | basso | Un blocco HTML con `<table>`, `<details>` o un altro tag non previsto si vede come sorgente: `ui/markdown/html.rs:32`, `ui/markdown/parse.rs:861`. Limite dichiarato nella guida. I diagrammi sono a posto | M |
| B2-25 | La scelta tra vista immagine e vista testo dipende solo dall'estensione | basso | Le righe cambiate di un SVG non si possono mettere in stage una per una: `ui/app/graph_tab.rs:719` e 1077. Un testo chiamato `.png` mostra solo un errore: `ui/inspector/image_diff.rs:17` | M |
| B2-26 | Nelle anteprime la selezione del testo parte dal punto sbagliato | basso | Nell'anteprima Markdown la selezione non parte da un vuoto e si annulla se l'inizio esce dalla vista: `ui/markdown/render.rs:1234` e 1586. In Compare, trascinando oltre il bordo, la vista non scorre | M |
| B2-27 | Parole e numeri qualsiasi diventano link nei messaggi di commit | basso | Colori di sole cifre (`#333333`) ed entità (`&#39;`) diventano riferimenti nella riga *Links*: `core/autolinks.rs:184`. Nell'anteprima Markdown la zona di un link è spostata di mezza lettera | S |
| B2-05 | Un rifiuto normale del sistema (appunti, posizione del mouse) è trattato come un crash | sospetto | Da sapere se sotto WSLg una copia (`ui/buttons.rs:242`) può far chiudere la connessione Wayland, e quindi l'app: serve una prova lì. Gli altri errori degli appunti vanno solo nel log | S |
| B2-07 | Un carattere tipografico mancante o illeggibile fa cadere l'app | sospetto | Da sapere se Windows può negare l'elenco dei caratteri: la libreria che lo legge andrebbe in panico al primo carattere non incluso. Un singolo font rotto è saltato; quelli dell'interfaccia sono inclusi | S |
| B2-03 | Crash perché un evento della finestra rientra nel codice mentre lo stato è già in uso | non ce l'ha | I dialoghi di sistema girano su un thread loro (`ui/dialog.rs:133`) e la chiusura è un comando accodato, eseguito dopo il disegno (`ui/app/repo_tabs.rs:475` e 502) |  |
| B2-10 | Rotella e trackpad interpretati nel modo sbagliato | non ce l'ha | Il gesto orizzontale muove solo le corsie del grafo (`ui/graph/canvas.rs:3077`, test `e2e_graph_lanes_past_the_column_scroll_sideways`) e nessun codice porta la rotella allo zoom |  |
| B2-15 | Linee e fessure di un pixel tra righe vicine con zoom o scorrimento frazionario | non ce l'ha | Le righe vicine hanno lo stesso bordo, arrotondato allo stesso pixel (`ui/graph/canvas.rs:67` e 2866); quelle del codice passano da `fill_crisp` (`ui/inspector/code_view.rs:200`) |  |
| B2-17 | L'app comanda stato e posizione della finestra senza guardare quelli reali | non ce l'ha | Lo stato è riletto dal sistema a ogni fotogramma (`ui/window_state.rs:117`); l'unica massimizzazione chiesta a finestra aperta parte una volta, al primo avvio su Linux (`ui/window_state.rs:110`) |  |
| B2-28 | La finestra accetta una cartella trascinata ma il rilascio non fa nulla | non ce l'ha | Il rilascio vale su tutta la finestra e ogni rifiuto è detto nella barra di stato: `ui/app/repo_tabs.rs:775`, test `e2e_a_folder_dropped_on_the_window_opens_its_repository` |  |

### Tastiera, testo, programmi esterni, impostazioni

| | Causa | Esito | Dove, o perché | |
| :--- | :--- | :--- | :--- | :--- |
| B3-06 | AltGr, Option o Alt letti male: partono comandi non voluti o si perdono caratteri | medio | Nel terminale integrato Alt+lettera manda sia Esc+lettera sia il carattere; su macOS Option+lettera aggiunge così una sequenza Esc al simbolo: `ui/terminal.rs:533` e :880 | S |
| B3-07 | L'interfaccia mostra scorciatoie che non esistono o fanno altro | medio | Su macOS ⌘Q, mostrato come uscita con domanda, chiude senza chiedere del lavoro non salvato: caso 3 |  |
| B3-09 | Un testo incollato con a capo conferma il campo o fa cadere l'app | medio | Se l'ultima lettera e Invio arrivano nello stesso fotogramma, la palette esegue il comando della ricerca precedente: `ui/modals/command_palette.rs:2045`. Resta un caso delicato: caso 4 | S |
| B3-12 | Emoji composte, caratteri larghi e simboli senza glifo misurati o disegnati male | medio | Con *Word Wrap* le righe in cinese, giapponese o coreano sono tagliate a destra (circa il 40% se tutte di ideogrammi): ogni carattere conta una colonna, `ui/inspector/code_view.rs:55` | M |
| B3-17* | Il terminale integrato non gestisce la fine o l'interruzione della shell | medio | Fine e uccisione sono gestite, ma su Linux incollare più di circa 8-12 KB a più righe mentre gira un comando che non legge blocca la finestra: `ui/terminal.rs:359` e :957 | S |
| B3-19* | File e indirizzi non si aprono con il programma predefinito | medio | File e indirizzi si aprono bene. Resta un caso delicato: caso 4 |  |
| B3-20 | Aprire o mostrare un elemento del repository fa più di ciò che dice | medio | Un caso delicato: caso 4 |  |
| B3-22 | I programmi esterni ereditano GIT_DIR e agiscono sul repository sbagliato | medio | Lo strumento di diff eredita `GIT_DIR` e `GIT_WORK_TREE` da `git difftool`: i git lanciati da lì in un altro progetto usano indice e storia del primo. `core/difftool.rs:405` e :442 | S |
| B3-23 | Un programma esterno che non parte fa cadere l'app o non dice nulla | medio | Su Linux senza un terminale riconosciuto, *Open in Terminal* apre il gestore dei file senza dirlo e può bloccare la finestra finché resta aperto: `core/ops/tools.rs:189` | S |
| B3-26 | Un dato illeggibile o non ancora caricato vale come vuoto e cancella ciò che era salvato | medio | Se la lettura dei rami fallisce, rami e tag nascosti sono dimenticati per sempre: caso 8. Un repository su un disco staccato perde scheda e voce nell'elenco: caccia: SETTINGS-5 |  |
| B3-31 | Configurazione di git errata o cartella non fidata raccontate come errore interno | medio | Con un errore di sintassi nella configurazione di git il repository appare senza rami e senza modifiche, e nessun avviso ne dice la causa: caso 8 |  |
| B3-32 | Un repository spostato, cancellato o scollegato blocca l'avvio o dà errori senza fine | medio | Sparito il `.git` di un repository dentro un altro: caso 2. Sospetto medio: un disco di rete che non risponde può fermare l'avvio prima della finestra, `ui/app/repo_tabs.rs:1274` |  |
| B3-35 | L'app avviata da terminale o script resta legata a chi l'ha lanciata | medio | Avviata da un terminale lo tiene occupato, e se il terminale si chiude finisce senza chiedere del lavoro non salvato: caso 3 |  |
| B3-37 | Il lettore di schermo dice che una riga è selezionata ma non quale | medio | File nella vista ad albero, repository, tag locali e commit del grafo non hanno nome per il lettore di schermo: `ui/inspector/file_tree.rs:1012`, `ui/graph/canvas.rs:3412` | M |
| B3-01 | Nelle finestre di richiesta Invio, Esc o il fuoco iniziale non fanno ciò che ci si aspetta | basso | Nelle finestre di credenziali, worktree e clone Invio conferma anche con il fuoco su *Cancel*: `ui/askpass_dialog.rs:106`, `ui/modals/add_worktree.rs:369` | S |
| B3-02 | Tab resta chiuso nel campo o porta il fuoco dietro la finestra di dialogo | basso | Nella domanda di password o passphrase Tab, dopo l'ultimo pulsante, passa ai controlli della finestra dietro: manca `modal_layer` in `ui/askpass_dialog.rs:113` | S |
| B3-03 | Una scorciatoia non parte perché il fuoco è su un altro controllo | basso | Con Tab su una casella o un pulsante del riquadro di commit, Ctrl+Invio preme quel controllo e non fa il commit: `ui/inspector/mod.rs:2602` | S |
| B3-04 | Un tasto è preso da chi non dovrebbe, o da due gestori insieme | basso | Aprire Clone dalla palette con Invio può avviare subito un clone compilato e lasciato lì: lo stesso Invio è letto due volte, `ui/modals/command_palette.rs:2045` e `ui/modals/clone_repo.rs:327` | S |
| B3-05 | La lista perde il fuoco della tastiera dopo un'azione o scorrendo | basso | Confermato lo scarto di un file, la selezione è azzerata e la freccia dopo può muovere il grafo invece di passare al file seguente: `ui/app.rs:3340`, `ui/graph/canvas.rs:2975` | S |
| B3-08 | Riscrivere il campo a ogni modifica rompe la composizione IME e sposta il cursore | basso | Nel nome del tema personalizzato lo spazio finale sparisce mentre si scrive: `ui/theme_picker.rs:432`. Inoltre il terminale integrato non accetta metodi di scrittura IME | S |
| B3-13 | Il testo copiato da diff o terminale non è quello selezionato | basso | Nel terminale integrato non si seleziona più di una schermata, e se arrivano altre righe la selezione copre un testo diverso: `ui/terminal.rs:854` e :934. Diff e file copiano giusto | M |
| B3-14 | Appunti o tastiera di sistema assenti fanno cadere l'app, o il valore copiato è alterato | basso | Su Wayland una mappa della tastiera non valida chiude l'app al primo tasto, per un `unwrap` nella libreria winit 0.30.13. Inoltre `Copied` appare anche se la copia fallisce: `ui/buttons.rs:241` | S |
| B3-15 | Altezza e scorrimento di campi e barre non seguono il contenuto | basso | Una descrizione di commit lunga cresce senza limite e spinge il pulsante *Commit* fuori dalla finestra: `ui/inspector/panel_kit.rs:259`, `ui/inspector/mod.rs:1448` | S |
| B3-18 | Editor o terminale non partono per virgolette o caratteri speciali nel comando | basso | Un editor da terminale come `nvim` su Linux parte invisibile e l'app dice `Opened`: `core/ops/tools.rs:496`. Resta un sospetto delicato: caso 4 | S |
| B3-21 | Editor o terminale aperti sulla copia o nella cartella sbagliata | basso | Se la cartella chiesta non c'è più, il terminale si apre in un'altra senza dirlo: `core/ops/tools.rs:77` (quello di sistema), `ui/terminal.rs:279` (quello integrato) | S |
| B3-24 | Editor e terminali installati non trovati o rifiutati su Windows | basso | Le variabili `%...%` (e `~`) nel comando di editor, diff e merge scritto in Settings non sono espanse, e il programma risulta assente: `core/ops/tools.rs:286`, `core/mergetool.rs:87` | S |
| B3-27 | Due finestre dell'app si sovrascrivono impostazioni e stato | basso | Al riavvio tornano solo le schede della finestra che ha salvato per ultima: `core/config_merge.rs:23`. Scelta voluta (D28), già in roadmap. Le altre impostazioni si fondono | M |
| B3-29 | Cartelle di dati o temporanee non scrivibili bloccano l'app, o restano piene di resti | basso | Se la preparazione del merge tool esterno fallisce, resta sul disco la cartella temporanea con le versioni del file: `core/mergetool.rs:291`. Con TEMP inesistente dice `Git was not found` | S |
| B3-30 | Scrittura fragile dei file di configurazione, di git o dell'app | basso | Se `user.name` o `user.email` è scritto due volte nella configurazione di git, da Settings l'identità non si cambia, o si cambia solo il nome: `ui/app.rs:4818` | S |
| B3-33 | Un percorso incollato a mano è rifiutato perché controllato prima di essere ripulito | basso | In *Add Worktree* un percorso che inizia con `~` crea una cartella di nome `~` nel repository: `ui/modals/add_worktree.rs:80`. Per patch e archivio già in roadmap. Virgolette mai tolte | S |
| B3-10 | Una selezione trascinata fuori dal dialogo lo chiude e perde il testo | non ce l'ha | Nessun dialogo si chiude con un clic fuori: lo sfondo assorbe clic e trascinamenti, `ui/theme.rs:1043`; test `e2e_nothing_behind_a_dialog_answers_a_click` |  |
| B3-11 | Tagli e confronti di testo escono dai limiti o spezzano un carattere | non ce l'ha | I tagli lavorano per carattere e con larghezza mai negativa: `ui/fit.rs:54`, `core/fuzzy.rs:22`; test `e2e_layout_survives_very_long_names` e `paths_in_any_script_match_by_characters` |  |
| B3-16 | Lavoro inutile a ogni fotogramma: cursore che lampeggia senza fuoco, terminale colorato lento | non ce l'ha | egui ridisegna il cursore dei campi solo se la finestra ha il fuoco; quello del terminale non lampeggia, e la griglia è disegnata in un solo passaggio: `ui/terminal.rs:992` (letto, non misurato) |  |
| B3-25 | Uno strumento esterno scelto dal repository parte senza conferma | non ce l'ha | Lo strumento di merge non è mai letto da git (`core/mergetool.rs:120`); per il diff le chiavi che eseguono passano da *Trust This Repository?*: `core/trust_keys.rs:323` e :614 |  |
| B3-28 | Una preferenza o le schede aperte non vengono salvate da una delle strade | non ce l'ha | C'è una sola configurazione, salvata a ogni cambio e in uscita: `ui/app/config_file.rs:15`, `ui/app/diffs.rs:819` (stile del diff), `ui/app/repo_tabs.rs:1258` (schede) |  |
| B3-34 | L'app salva il proprio percorso, che in un AppImage sparisce alla chiusura | non ce l'ha | Il percorso dell'eseguibile è riletto a ogni avvio (`ui/app.rs:1457`) e passa solo nell'ambiente dei git avviati (`core/askpass.rs:951`): nessun file lo conserva |  |
| B3-36 | Lo stesso errore compare due volte e va chiuso due volte | non ce l'ha | L'errore ha una sola riga di stato, che scade da sola (`ui/app.rs:2310`); la nota di un hook sta nel pannello o sopra il grafo, mai in entrambi: `ui/app/hooks.rs:725` |  |
| B3-38 | Il controllo degli aggiornamenti annuncia una versione non ancora pubblicata | non ce l'ha | Chiede solo `/releases/latest`, che GitHub risponde senza bozze né versioni di prova: `core/update_check.rs:31`. Nessun test copre una bozza |  |
